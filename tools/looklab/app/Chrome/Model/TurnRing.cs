using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// K2 (the owner's answer Q4.1): the ring of the eleven turns of the cell that the chosen sticker lies on. The entry that is
// pointed at shows its turn on the puzzle, and a click or Enter puts it as the loose step; the same once more makes it.
public static class TurnRing
{
    public const string Row = GripFrame.TwistRadialRow;
    public const string NoCell = "Choose a sticker on a cell first; the ring turns its cell";
    public const string TurnStands = "A turn is shown already: commit or cancel it first";
    public const string NoPicture = "Not shown: blocked or locked";
    // The press of the button beside the piece (PieceAdapter.Press).
    public const string ByPointer = "piece buttons";

    // The pinned menu's items of the eleven turns with their cycles of the cell's corners, the same at every cell: the test in
    // renderer/bridge/host/src/grip.rs reads them here. In the order of ADR-D03.48: the pairs that leave corner 1 to 4, then the
    // half-turns.
    public static readonly IReadOnlyList<(int Item, string Cycle)> Turns = Array.AsReadOnly(new (int, string)[]
    {
        (7, "(234)"), (6, "(243)"), (9, "(134)"), (3, "(143)"), (4, "(124)"), (8, "(142)"), (5, "(123)"), (2, "(132)"),
        (10, "(12)(34)"), (11, "(13)(24)"), (1, "(14)(23)"),
    });

    // Which entry of the ring is this turn.
    public static int At(int item) => Turns.ToList().FindIndex(turn => turn.Item == item);

    // Which entry is marked as the ring opens, so that Enter has one. put: the turn that an entry of it put just now, and the ring stands again on
    // that one. The finder and every menu give a row as a click, also by Enter, so only the button beside the piece is the pointer's: -1, none.
    public static int First(UserEvent? asked, int? put) => put is { } item ? At(item) : asked is { Kind: "click", Input: ByPointer } ? -1 : 0;

    // The ring of `cell`. `marks` are the numbers that the views draw now at the corners 1 to 4 of the cell's first frame, or null where they draw none.
    public static RadialMenu Menu(int cell, IReadOnlyList<int>? marks = null) =>
        new(Row, "Turn " + CapNaming.Cell(cell),
            Turns.Select(turn => new RadialEntry(Row, Argument(cell, turn.Item), (turn.Cycle.Length > 5 ? "Half " : "Third ") + Cycle(turn.Cycle, marks))).ToArray(), GripFrame.TwistSectors);

    public static string Argument(int cell, int item) => FormattableString.Invariant($"{cell} {item}");

    // The cell and the item of an entry, or null for anything else: the row takes no turn that the ring does not have.
    public static (int Cell, int Item)? Read(string? argument) =>
        argument?.Split(' ') is [var cell, var item] && int.TryParse(cell, NumberStyles.None, CultureInfo.InvariantCulture, out int at) && at < CapLayout.Caps
            && int.TryParse(item, NumberStyles.None, CultureInfo.InvariantCulture, out int turn) && Turns.Any(one => one.Item == turn) ? (at, turn) : null;

    // A cycle in the numbers of `marks`: each group from its smallest, the groups by their first.
    public static string Cycle(string cycle, IReadOnlyList<int>? marks)
    {
        if (marks is not { Count: 4 }) return cycle;
        var groups = cycle.Trim('(', ')').Split(")(").Select(group =>
        {
            int[] turned = group.Select(mark => marks[mark - '1']).ToArray(); int first = Array.IndexOf(turned, turned.Min());
            return string.Concat(turned.Skip(first).Concat(turned.Take(first)));
        });
        return "(" + string.Join(")(", groups.Order(StringComparer.Ordinal)) + ")";
    }

    // The arguments of the base puzzle's row that carries a turn out: at once, or into a phase of the draft.
    public static string Args(int cell, int item, string? phase) =>
        FormattableString.Invariant($"{{\"cap\":{cell},\"rotation\":{item}") + (phase == null ? "}" : $",\"phase\":\"{phase}\"}}");

    // The centre of a ring that reaches this far to each side and up or down, inside the pane: of the places at the pane's sides
    // and corners the one that covers least of `keep`, what a person has to see, and of these the nearest to it.
    public static (double X, double Y) Centre(double reachX, double reachY, PieceBox pane, PieceBox keep)
    {
        double left = pane.X + Math.Min(reachX, pane.Width / 2), right = Math.Max(left, pane.Right - reachX), top = pane.Y + Math.Min(reachY, pane.Height / 2), bottom = Math.Max(top, pane.Bottom - reachY);
        double x = Math.Clamp(keep.X + keep.Width / 2, left, right), y = Math.Clamp(keep.Y + keep.Height / 2, top, bottom);
        double Covered((double X, double Y) at) => Math.Max(0, Math.Min(at.X + reachX, keep.Right) - Math.Max(at.X - reachX, keep.X)) * Math.Max(0, Math.Min(at.Y + reachY, keep.Bottom) - Math.Max(at.Y - reachY, keep.Y));
        return new (double X, double Y)[] { (right, y), (left, y), (x, bottom), (x, top), (right, bottom), (right, top), (left, bottom), (left, top) }
            .MinBy(at => (Math.Round(Covered(at)), Math.Abs(at.X - x) + Math.Abs(at.Y - y)));
    }
}

// The turn that is pointed at, as the views draw it: it runs to its end once and stands there. The model holds no host and no
// clock, so the console tests run it.
public sealed class TurnGhost<T> where T : class
{
    private (int Cell, int Item, ulong Revision)? of;
    private T? row;
    private double since;
    private float drawn = 1;

    public (int Cell, int Item, ulong Revision)? Of => of;

    // One step of a frame. `aimed` is the turn that is pointed at, or null; `read` gives its row and is asked once for a turn at a
    // revision; `draw` draws the row at a phase from 1, as the puzzle stands, to 0, as the turn leaves it, or clears with null. A
    // step in which nothing moves calls neither. True where the turn that is pointed at has no picture, said once.
    public bool Step((int Cell, int Item)? aimed, ulong revision, double now, double seconds, Func<double, double> curve, Func<int, int, T?> read, Action<T?, float> draw)
    {
        (int, int, ulong)? asked = aimed is { } turn ? (turn.Cell, turn.Item, revision) : null;
        bool none = false;
        if (asked != of)
        {
            bool stood = row != null;
            (of, since, drawn) = (asked, now, 1);
            row = aimed is { } next ? read(next.Cell, next.Item) : null;
            none = aimed != null && row == null;
            if (stood && row == null) draw(null, 1);
        }
        if (row == null || drawn <= 0) return none;
        double done = seconds <= 0 ? 1 : Math.Clamp((now - since) / seconds, 0, 1);
        drawn = done >= 1 ? 0 : (float)(1 - Math.Clamp(curve(done), 0, 1));
        draw(row, drawn);
        return none;
    }

    public void Clear() => (of, row, drawn) = (null, null, 1);
}

// Which way round a turn is drawn, and which steps of the history are. The picture of it is the window's.
public static class TurnWay
{
    // A turn goes the short way. A half turn has none: it goes the way that the hand led its grip (led, in degrees with their sign), and
    // with a key, which leads nothing, always the same way.
    public static double Degrees(double turn, double led)
    {
        double way = CapDrag.Signed(turn);
        return way > 180 - 1e-6 ? led < 0 ? -180 : 180 : way;
    }

    // One step back or forward is drawn as its turn. A jump over several is not, and says how many they are.
    public static (bool Drawn, string? Words) Steps(int steps) => steps == 1 ? (true, null) : (false, steps < 1 ? null : steps.ToString("N0", CultureInfo.InvariantCulture) + " steps");
}
