using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The host's row of one turn, without what it moves: U turns toward V by Angle, in (0, pi].
public sealed record TurnShape(int Item, IReadOnlyList<double> U, IReadOnlyList<double> V, double Angle);

// One turn that a grip leads. Degrees is where its stop stands on the screen, clockwise, from where the hand took the grip. Sense is 1 where the
// turn's own way round looks clockwise, and -1 where it looks the other way.
public sealed record GripStop(int Item, double Degrees, int Sense);

// A grip as a view draws it, in the pixels that the corners were given in. 0 to 3 stand on the cap's corners, 4 to 6 on its edges.
public sealed record GripPlace(int Grip, double X, double Y, IReadOnlyList<GripStop> Stops);

// The round of the ADR changes, P1 (ADR-D03.13): where the seven grips of a held cap stand, and which turns each one leads. A turn belongs to
// the corner that it leaves where it is, or to the edges that it turns over; that is read from the turn itself, so no table can name another
// turn than the one that the host draws. What fits no corner is no turn of this cap, and gets no stop.
public static class CapGripPlaces
{
    // A cap that is drawn smaller than this has no grips: a hand could not tell them apart.
    public const double Least = 64;

    // The four stickers of the cell that stand furthest from its middle, which are its corners.
    public static int[] CornersOf(CorePlaces places, int cell)
    {
        double[] centre = places.CellCentre(cell);
        return Enumerable.Range(cell * CorePlaces.StickersPerCell, CorePlaces.StickersPerCell)
            .Select(slot => (Slot: slot, Away: places.Home(slot, 1).Zip(centre, (a, b) => (a - b) * (a - b)).Sum())).OrderByDescending(one => one.Away).ThenBy(one => one.Slot).Take(CapDrag.Corners).Select(one => one.Slot).Order().ToArray();
    }

    public static double[] Turned(IReadOnlyList<double> point, TurnShape turn, double angle)
    {
        double u = Dot(point, turn.U), v = Dot(point, turn.V), c = Math.Cos(angle), s = Math.Sin(angle);
        return point.Select((x, i) => x + (u * c - v * s - u) * turn.U[i] + (u * s + v * c - v) * turn.V[i]).ToArray();
    }

    // The corner that each corner goes to, or null where one goes beside them all.
    public static int[]? Goes(IReadOnlyList<double[]> corners, TurnShape turn)
    {
        double near = Away(corners[0], corners[1]) * .01;
        int[] to = corners.Select(corner => { double[] at = Turned(corner, turn, turn.Angle); return Enumerable.Range(0, corners.Count).Where(i => Away(corners[i], at) < near).DefaultIfEmpty(-1).First(); }).ToArray();
        return to.Contains(-1) || to.Distinct().Count() != to.Length ? null : to;
    }

    // corners: the cap's corners in the world; drawn: the same on the screen with y down, null where the view cannot place one.
    public static IReadOnlyList<GripPlace> Of(IReadOnlyList<double[]> corners, IReadOnlyList<(double X, double Y)?> drawn, IReadOnlyList<TurnShape> turns)
    {
        if (drawn.Any(at => at == null)) return [];
        (double X, double Y)[] at = drawn.Select(one => one!.Value).ToArray();
        if (Math.Max(at.Max(p => p.X) - at.Min(p => p.X), at.Max(p => p.Y) - at.Min(p => p.Y)) < Least) return [];
        (double X, double Y) middle = (at.Average(p => p.X), at.Average(p => p.Y));
        var stops = new List<GripStop>[CapDrag.Grips]; var places = new (double X, double Y)[CapDrag.Grips];
        foreach (TurnShape turn in turns)
        {
            if (Goes(corners, turn) is not { } to) continue;
            int[] still = Enumerable.Range(0, to.Length).Where(i => to[i] == i).ToArray();
            int grip; (double X, double Y) place; double way;
            if (still.Length == 1)
            {
                grip = still[0]; place = at[grip]; int a = (grip + 1) % to.Length;
                // The three others go round: the way that they go round on the screen is the way of the turn.
                way = Cross(at[a], at[to[a]], at[to[to[a]]]);
            }
            else if (still.Length == 0 && to[to[0]] == 0)
            {
                int b = to[0]; int[] rest = Enumerable.Range(1, to.Length - 1).Where(i => i != b).ToArray(); int c = rest[0], d = rest[1];
                // A quarter of the way a corner stands beside the middle of its edge, along the other edge.
                double[] half = Turned(corners[0], turn, turn.Angle / 2); double along = 0; for (int i = 0; i < 4; i++) along += (half[i] - (corners[0][i] + corners[b][i]) / 2) * (corners[c][i] - corners[d][i]);
                (double X, double Y) first = Middle(at[0], at[b]), second = Middle(at[c], at[d]), to4 = (first.X + Math.Sign(along) * (at[c].X - at[d].X) / 2, first.Y + Math.Sign(along) * (at[c].Y - at[d].Y) / 2);
                way = Cross(first, at[0], to4);
                // Of the two edges that it turns over, the one further out, where the hand finds it.
                (grip, place) = (CapDrag.Corners + b - 1, Far(first, middle) >= Far(second, middle) ? first : second);
            }
            else continue;
            int sense = way < 0 ? -1 : 1; places[grip] = place;
            (stops[grip] ??= []).Add(new(turn.Item, TurnWay.Degrees(sense * turn.Angle * 180 / Math.PI, 0), sense));
        }
        return Enumerable.Range(0, stops.Length).Where(grip => stops[grip] != null)
            .Select(grip => new GripPlace(grip, places[grip].X, places[grip].Y, stops[grip].OrderByDescending(stop => stop.Degrees).ToArray())).ToArray();
    }

    // What a press on a grip without a drag turns: the loose step once more where it is one of this grip's, else its turn clockwise, and with
    // Shift the other one.
    public static int Pressed(GripPlace grip, int? loose, bool shift) => !shift && grip.Stops.FirstOrDefault(stop => stop.Item == loose) is { } same ? same.Item : (shift ? grip.Stops[^1] : grip.Stops[0]).Item;

    // What is drawn while the hand leads a grip: the turn that it is on the way to, how much of it is done, and how far in the turn's own sense.
    // Half a turn back is the same stop as half a turn on, and is drawn the way that the hand went.
    public static (int Item, double Done, double Degrees)? Led(GripPlace grip, double turned)
    {
        double way = CapDrag.Signed(turned);
        if (way == 0) return null;
        GripStop? to = grip.Stops.FirstOrDefault(stop => stop.Degrees > 180 - 1e-6) ?? grip.Stops.FirstOrDefault(stop => Math.Sign(stop.Degrees) == Math.Sign(way));
        return to is null ? null : (to.Item, Math.Min(1, Math.Abs(way / to.Degrees)), Math.Sign(way) * Math.Abs(to.Degrees) * to.Sense);
    }

    private static double Dot(IReadOnlyList<double> a, IReadOnlyList<double> b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    private static double Away(double[] a, double[] b) => Math.Sqrt(a.Zip(b, (x, y) => (x - y) * (x - y)).Sum());
    private static (double X, double Y) Middle((double X, double Y) a, (double X, double Y) b) => ((a.X + b.X) / 2, (a.Y + b.Y) / 2);
    private static double Far((double X, double Y) a, (double X, double Y) b) => (a.X - b.X) * (a.X - b.X) + (a.Y - b.Y) * (a.Y - b.Y);
    // Over 0 where a, b, c go round clockwise on the screen.
    private static double Cross((double X, double Y) a, (double X, double Y) b, (double X, double Y) c) => (b.X - a.X) * (c.Y - a.Y) - (b.Y - a.Y) * (c.X - a.X);
}
