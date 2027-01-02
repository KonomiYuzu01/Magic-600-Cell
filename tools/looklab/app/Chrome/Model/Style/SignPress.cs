using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Signs become pixels (row S6 of docs/progress/1.0/k2-style-format.md), without Godot and without the card, so that a sign stands in the very frame in
// which it is asked for and where there is no card at all. Ui/Style/Icons/Signs.cs puts the pixels on the screen.

// What is taken from a drawing before it is pressed: all but its outline, or the free place of a lamp in one of its corners: 1 lower right, 2 lower
// left, 3 upper left, 4 upper right, and 0 for no lamp.
public readonly record struct SignCut(bool Outline, int Lamp);

// A sign in pixels: how much of each pixel each ink covers, or null for an ink that it has not. What a later stroke covers is taken from those below
// it, so the four never cover more than the whole pixel together. The picture is larger than the sign by Pad on all sides.
public sealed record SignPicture(int Size, int Pad, IReadOnlyList<byte[]?> Inks) { public int Side => Size + 2 * Pad; }

public static class SignPress
{
    // A pixel is cut into so many rows; across, its cover is exact.
    private const int Rows = 8;
    // A sign larger than this is pressed at this size and drawn out.
    public const int Most = 240;

    public static SignPicture Press(SignDrawing drawing, int size, SignCut cut = default)
    {
        size = Math.Clamp(size, 1, Most); int pad = 2 + size / 24, side = size + 2 * pad; double scale = size / drawing.Grid; var cover = new double[4][]; double[] one = new double[side * side];
        SignShape[] shapes = drawing.Shapes.Where(shape => !(cut.Outline && shape.Fill && shape.Ink == SignInk.Part && shape.Way.Count > 1)).ToArray(); if (shapes.Length == 0) shapes = drawing.Shapes.ToArray();
        Fit across = Fit.Of(drawing, shapes, scale, size, false), down = Fit.Of(drawing, shapes, scale, size, true);
        SignPoint at(SignPoint point) => new(across.At(point.X) + pad, down.At(point.Y) + pad);
        foreach (SignShape shape in shapes)
        {
            Array.Clear(one); Lay(one, side, shape.Fill ? new() { Points(shape, at).Select(point => point.At).ToArray() } : Stroke(Points(shape, at), shape.Closed, (shape.Pen ?? drawing.Pen) * scale / 2, drawing.Ends, drawing.Corner));
            int ink = cut.Outline ? 0 : (int)shape.Ink; cover[ink] ??= new double[side * side];
            for (int i = 0; i < one.Length; i++) if (one[i] > 0) { foreach (double[]? other in cover) if (other != null) other[i] *= 1 - one[i]; cover[ink][i] += one[i]; }
        }
        if (cut.Lamp > 0)
        {
            int lamp = SignLamps.Size(size); var (x, y) = SignLamps.Place(size, cut.Lamp); double middle = lamp / 2.0; Array.Clear(one);
            Lay(one, side, new() { Round(new SignPoint(x + pad + middle, y + pad + middle), middle + Math.Max(1, size / 20.0)) });
            foreach (double[]? ink in cover) if (ink != null) for (int i = 0; i < one.Length; i++) ink[i] *= 1 - one[i];
        }
        return new SignPicture(size, pad, cover.Select(ink => ink?.Select(part => (byte)Math.Round(Math.Clamp(part, 0, 1) * 255)).ToArray() is { } bytes && bytes.Any(part => part > 0) ? bytes : null).ToArray());
    }

    // ----- where the lines go -----

    // Upright and level lines stand on whole pixels, each line of a sign as sharp as the next; whatever lies between two of them is moved with them,
    // so that what met still meets. It moves no line further than it must and keeps the lines apart.
    private sealed class Fit
    {
        private readonly double scale; private readonly double[] from, to;
        private Fit(double scale, double[] from, double[] to) { this.scale = scale; this.from = from; this.to = to; }

        public double At(double v)
        {
            if (from.Length == 0) return v * scale; int next = Array.FindIndex(from, one => one >= v); if (next < 0) return to[^1] + (v - from[^1]) * scale; if (next == 0) return to[0] + (v - from[0]) * scale;
            return to[next - 1] + (to[next] - to[next - 1]) * (v - from[next - 1]) / (from[next] - from[next - 1]);
        }

        public static Fit Of(SignDrawing drawing, IReadOnlyList<SignShape> shapes, double scale, int size, bool down)
        {
            // Each place with a line across this way, and the thickest pen there.
            var lines = new SortedDictionary<double, double>(); void line(double at, double pen) => lines[at] = Math.Max(pen, lines.GetValueOrDefault(at)); double of(SignPoint point) => down ? point.Y : point.X;
            foreach (SignShape shape in shapes.Where(shape => !shape.Fill)) foreach (SignSeg seg in shape.Way)
            {
                double pen = (shape.Pen ?? drawing.Pen) * scale;
                if (seg.Radius == 0) { if (Math.Abs(of(seg.From) - of(seg.To)) < 1e-9 && seg.From.To(seg.To) > 1e-9) line(of(seg.From), pen); continue; }
                foreach (double way in down ? new[] { -90.0, 90 } : new[] { 180.0, 0 }) if (seg.Meets(way) && Math.Abs(seg.A1 - seg.A0) > 60) line(Math.Round(of(SignPoint.On(seg.Centre, seg.Radius, way)), 6), pen);
            }
            if (lines.Count == 0) return new Fit(scale, Array.Empty<double>(), Array.Empty<double>());
            double[] from = lines.Keys.ToArray(), want = from.Select(one => one * scale).ToArray(), pens = lines.Values.ToArray();
            // A line of an odd number of pixels stands on the middle of one, a line of an even number between two.
            double[][] may = want.Select((one, i) => { double off = (int)Math.Max(1, Math.Floor(pens[i] + .3)) % 2 == 1 ? .5 : 0, near = Math.Round(one - off) + off; return new[] { near - 1, near, near + 1 }; }).ToArray();
            double own(int i, double at) => (at - want[i]) * (at - want[i]) + 2 * Math.Pow(Math.Max(0, pens[i] / 2 - at) + Math.Max(0, at + pens[i] / 2 - size), 2);
            double gap(int i, double before, double at)
            {
                double wanted = want[i] - want[i - 1], got = at - before, free = got - (pens[i] + pens[i - 1]) / 2;
                return got < 1 ? 1e6 : 2 * (got - wanted) * (got - wanted) + (free < .5 && wanted - (pens[i] + pens[i - 1]) / 2 > free + .1 ? 4 : 0);
            }
            var cost = new double[from.Length, 3]; var back = new int[from.Length, 3];
            for (int i = 0; i < from.Length; i++) for (int k = 0; k < 3; k++)
            {
                cost[i, k] = own(i, may[i][k]); if (i == 0) continue; double best = double.MaxValue;
                for (int j = 0; j < 3; j++) if (cost[i - 1, j] + gap(i, may[i - 1][j], may[i][k]) is var all && all < best - 1e-9) { best = all; back[i, k] = j; }
                cost[i, k] += best;
            }
            var to = new double[from.Length]; int last = Enumerable.Range(0, 3).MinBy(k => Math.Round(cost[from.Length - 1, k], 9)); for (int i = from.Length - 1; i >= 0; i--) { to[i] = may[i][last]; last = back[i, last]; }
            return new Fit(scale, from, to);
        }
    }

    // ----- a stroke as outlines -----

    // A way as corners; Bend says that a corner belongs to an arc, where the pieces go over into each other.
    private static List<(SignPoint At, bool Bend)> Points(SignShape shape, Func<SignPoint, SignPoint> at)
    {
        var all = new List<(SignPoint At, bool Bend)>(); void add(SignPoint point, bool bend) { SignPoint to = at(point); if (all.Count == 0 || all[^1].At.To(to) > 1e-6) all.Add((to, bend)); else if (bend) all[^1] = (all[^1].At, all[^1].Bend); }
        foreach (SignSeg seg in shape.Way)
        {
            add(seg.From, false); if (seg.Radius == 0) { add(seg.To, false); continue; }
            int steps = Math.Max(4, (int)Math.Ceiling(Math.Abs(seg.A1 - seg.A0) / 7.5)); for (int i = 1; i <= steps; i++) add(SignPoint.On(seg.Centre, seg.Radius, seg.A0 + (seg.A1 - seg.A0) * i / steps), i < steps);
        }
        if (shape.Closed && all.Count > 1 && all[0].At.To(all[^1].At) < 1e-3) all.RemoveAt(all.Count - 1);
        return all;
    }

    private static List<SignPoint[]> Stroke(List<(SignPoint At, bool Bend)> way, bool closed, double half, SignEnds ends, SignCorner corner)
    {
        var all = new List<SignPoint[]>(); int count = way.Count; if (count == 1) { all.Add(Round(way[0].At, half)); return all; }
        for (int i = 0; i < (closed ? count : count - 1); i++)
        {
            SignPoint a = way[i].At, b = way[(i + 1) % count].At; double length = a.To(b), x = (b.X - a.X) / length * half, y = (b.Y - a.Y) / length * half;
            bool first = !closed && i == 0, last = !closed && i == count - 2; if (first && ends == SignEnds.Square) a = new(a.X - x, a.Y - y); if (last && ends == SignEnds.Square) b = new(b.X + x, b.Y + y);
            if (ends == SignEnds.Round) { if (first) all.Add(Round(a, half)); if (last) all.Add(Round(b, half)); }
            all.Add(new SignPoint[] { new(a.X + y, a.Y - x), new(b.X + y, b.Y - x), new(b.X - y, b.Y + x), new(a.X - y, a.Y + x) }); if (last) continue;
            // The corner at the end of this piece. A point is cut where it would be longer than four pens, as everywhere.
            var (at, bend) = way[(i + 1) % count]; SignPoint c = way[(i + 2) % count].At; double next = at.To(c), u = (c.X - at.X) / next * half, v = (c.Y - at.Y) / next * half, turn = (x * v - y * u) / (half * half), along = (x * u + y * v) / (half * half);
            if (Math.Abs(turn) < 1e-9 && along > 0) continue; if (corner == SignCorner.Round && !bend) { all.Add(Round(at, half)); continue; }
            double side = turn > 0 ? 1 : -1; SignPoint p = new(at.X + y * side, at.Y - x * side), q = new(at.X + v * side, at.Y - u * side); if (along <= -1 + 1e-9) continue;
            bool sharp = (bend || corner == SignCorner.Miter) && Math.Sqrt(2 / (1 + along)) <= 4; SignPoint tip = new(at.X + (y + v) * side / (1 + along), at.Y - (x + u) * side / (1 + along));
            all.Add(sharp ? new[] { at, p, tip, q } : new[] { at, p, q });
        }
        return all;
    }

    private static SignPoint[] Round(SignPoint centre, double radius) => Enumerable.Range(0, 32).Select(i => SignPoint.On(centre, radius, i * 11.25)).ToArray();

    // ----- outlines as pixels -----

    // Everything inside any of the outlines, once.
    private static void Lay(double[] cover, int side, List<SignPoint[]> outlines)
    {
        var edges = new List<(SignPoint A, SignPoint B)>();
        foreach (SignPoint[] line in outlines)
        {
            // All go round the same way, or two that lie on each other would take each other away.
            double area = 0; for (int i = 0; i < line.Length; i++) { SignPoint a = line[i], b = line[(i + 1) % line.Length]; area += a.X * b.Y - b.X * a.Y; }
            for (int i = 0; i < line.Length; i++) { SignPoint a = line[i], b = line[(i + 1) % line.Length]; if (a.Y != b.Y) edges.Add(area >= 0 ? (a, b) : (b, a)); }
        }
        // Each edge is asked only for the rows that it crosses.
        var rows = new List<(double X, int Turn)>?[side * Rows];
        foreach (var (a, b) in edges)
        {
            double slope = (b.X - a.X) / (b.Y - a.Y); int turn = a.Y < b.Y ? 1 : -1, first = Math.Max(0, (int)Math.Ceiling(Math.Min(a.Y, b.Y) * Rows - .5)), last = Math.Min(rows.Length, (int)Math.Ceiling(Math.Max(a.Y, b.Y) * Rows - .5));
            for (int row = first; row < last; row++) (rows[row] ??= new()).Add((a.X + slope * ((row + .5) / Rows - a.Y), turn));
        }
        for (int row = 0; row < rows.Length; row++)
        {
            if (rows[row] is not { } cuts) continue; cuts.Sort((a, b) => a.X.CompareTo(b.X)); int turns = 0, start = row / Rows * side; double from = 0;
            foreach (var (x, turn) in cuts)
            {
                if (turns == 0) from = x; turns += turn; if (turns != 0) continue;
                double left = Math.Clamp(from, 0, side), right = Math.Clamp(x, 0, side);
                for (int at = (int)left; at < side && at < right; at++) cover[start + at] += (Math.Min(right, at + 1) - Math.Max(left, at)) / Rows;
            }
        }
        for (int i = 0; i < cover.Length; i++) if (cover[i] > 1) cover[i] = 1;
    }
}

// The small light of a sign or of a control: full, open, half and crossed, each with its word for the reader of a screen.
public enum SignLamp { Off, On, Waits, Failed }
public static class SignLamps
{
    private static SignShape Arc(bool fill, double radius, double a0, double a1) => new(SignInk.Ink, fill, fill || a1 - a0 >= 360, null, fill && a1 - a0 < 360 ? new[] { SignSeg.Arc(new(6, 6), radius, a0, a1), SignSeg.Line(SignPoint.On(new(6, 6), radius, a1), SignPoint.On(new(6, 6), radius, a0)) } : new[] { SignSeg.Arc(new(6, 6), radius, a0, a1) });
    private static SignShape Line(double x0, double y0, double x1, double y1) => new(SignInk.Ink, false, false, null, new[] { SignSeg.Line(new(x0, y0), new(x1, y1)) });
    private static SignDrawing Lamp(string name, double pen, params SignShape[] shapes) => new("lamp." + name, SignKind.None, 12, pen, SignEnds.Butt, SignCorner.Miter, shapes);
    private static readonly SignDrawing[] All =
    {
        Lamp("off", 1.5, Arc(false, 5, 0, 360)), Lamp("on", 1.5, Arc(true, 5.75, 0, 360)), Lamp("waits", 1.5, Arc(false, 5, 0, 360), Arc(true, 5, 90, 270)), Lamp("failed", 2.5, Line(1.5, 1.5, 10.5, 10.5), Line(10.5, 1.5, 1.5, 10.5)),
    };
    public static SignDrawing Of(SignLamp lamp) => All[(int)lamp];
    public static string Word(SignLamp lamp) => lamp.ToString().ToLowerInvariant();
    // In pixels, for a sign of so many; and where its box begins in a corner of the sign.
    public static int Size(int sign) => Math.Max(5, (int)Math.Round(sign * .4));
    public static (int X, int Y) Place(int sign, int corner) => (corner is 1 or 4 ? sign - Size(sign) : 0, corner is 1 or 2 ? sign - Size(sign) : 0);
}

// What a state makes of a sign: which pixels, how many of them lower, each ink with its colour and its strength, and the lamp. No two states differ by
// colour alone: the ground steps forward under the pointer, a pressed sign goes down by a pixel, a chosen one has its lamp, one that is off is its
// outline in one thin ink, and while something works the lamp goes round.
public readonly record struct SignTone(SignInk Ink, Rgb Colour, double Cover);
public sealed record SignWear(SignCut Cut, int Down, IReadOnlyList<SignTone> Tones, SignLamp? Lamp)
{
    // How long the lamp of work stands in one corner, in seconds; and how strong the ground and the second ink are at rest.
    public const double Step = .25, Ground = .6, Second = .72, Off = .45;

    // on: the ink of the words beside it, in this state. ink: the colour table, for the colour of its kind; null where the sign has one colour that
    // means something, such as that of an error. dimmed: `on` is the ink of what is off already. small: below
    // the size of the full drawing, where one pixel in the second ink is too weak to carry an outline. still: reduced motion. keyed: the key
    // of the sign has the lamp of what is on. part: the style gives the colour of the kind to the one part alone, and the outline has the ink of the words.
    public static SignWear Of(SignKind kind, PartStates states, Rgb on, Func<string, Rgb>? ink = null, bool high = false, bool still = false, double since = 0, bool dimmed = false, bool small = false, bool keyed = false, bool part = false)
    {
        if ((states & PartStates.Disabled) != 0) return new SignWear(new SignCut(true, 0), 0, new[] { new SignTone(SignInk.Ink, on, dimmed ? 1 : Off) }, null);
        bool busy = (states & PartStates.Busy) != 0, chosen = (states & PartStates.Chosen) != 0 && !keyed, near = (states & (PartStates.Hover | PartStates.Pressed)) != 0; int corner = busy && !still ? 1 + (int)(Math.Max(0, since) / Step) % 4 : 1;
        Rgb tint = ink != null && kind is not (SignKind.None or SignKind.Sign or SignKind.Glyph) ? ink("kind." + kind.ToString().ToLowerInvariant()) : on;
        return new SignWear(new SignCut(false, busy || chosen ? corner : 0), (states & PartStates.Pressed) != 0 ? 1 : 0, new[]
        {
            new SignTone(SignInk.Ground, part ? on : tint, keyed || high || near ? 1 : Ground), new SignTone(SignInk.Part, tint, 1), new SignTone(SignInk.Second, on, high || small ? 1 : Second), new SignTone(SignInk.Ink, on, 1),
        }, busy ? SignLamp.Waits : chosen ? SignLamp.On : null);
    }
}

// The place of one ink of one sign on a sheet, with the sign's pad.
public readonly record struct SignCell(int Page, int X, int Y, int Side);

// All signs that were asked for, side by side, each pressed once for its size. A page is white, and each pixel has its cover as its second byte. What
// stands on a page stays where it is, since a control that was drawn with it may be on the screen for hours.
public sealed class SignSheet
{
    public const int Page = 512;
    private readonly List<byte[]> pages = new(); private readonly Dictionary<(SignDrawing Drawing, int Size, SignCut Cut), SignCell?[]> cells = new(); private int x, y, row;
    public IReadOnlyList<byte[]> Pages => pages;
    // A page has other pixels than a moment ago.
    public event Action<int>? Changed;

    public SignCell? Of(SignDrawing drawing, int size, SignCut cut, SignInk ink)
    {
        size = Math.Clamp(size, 1, SignPress.Most); if (!cells.TryGetValue((drawing, size, cut), out SignCell?[]? had)) cells[(drawing, size, cut)] = had = Put(SignPress.Press(drawing, size, cut));
        return had[(int)ink];
    }

    private SignCell?[] Put(SignPicture sign)
    {
        var all = new SignCell?[4]; var changed = new SortedSet<int>(); int side = sign.Side;
        for (int ink = 0; ink < 4; ink++)
        {
            if (sign.Inks[ink] is not { } cover) continue;
            // From left to right in rows, with a free pixel between two.
            if (pages.Count == 0 || x + side > Page) { x = 0; y += row; row = 0; } if (pages.Count == 0 || y + side > Page) { byte[] white = new byte[Page * Page * 2]; for (int i = 0; i < white.Length; i += 2) white[i] = 255; pages.Add(white); x = y = row = 0; }
            // The inks are drawn over each other, the first one last, so a lower one has to cover what the upper ones leave of its pixel.
            byte[] page = pages[^1];
            for (int i = 0; i < cover.Length; i++)
            {
                int above = 0; for (int over = 0; over < ink; over++) above += sign.Inks[over]?[i] ?? 0;
                page[((y + i / side) * Page + x + i % side) * 2 + 1] = above >= 255 ? (byte)0 : (byte)Math.Min(255, (int)Math.Round(cover[i] * 255.0 / (255 - above)));
            }
            all[ink] = new SignCell(pages.Count - 1, x, y, side); changed.Add(pages.Count - 1); x += side + 1; row = Math.Max(row, side + 1);
        }
        foreach (int page in changed) Safe.Raise(Changed, page);
        return all;
    }
}
