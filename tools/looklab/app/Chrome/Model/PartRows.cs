using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// The round of the ADR changes, P5: the rows that the page of a piece and the locks show, as words and roles of the style. PartLines
// draws them and says which was pressed. Nothing here draws, sends or asks.

// A switch as it is drawn: closed (on), open (off), or not known, which is neither of the two.
public enum SwitchSign { None, NotKnown, Off, On, Wrong }

// One piece of a row. Ink: a role of the style. Act: what a press on it does, or null. End: it stands at the right end. Label: it has the
// width of the widest label of the list, so that the values stand below each other.
public sealed record PartCell(string Text, string Ink = PartCell.Plain, TextRole Type = TextRole.Value, string? Icon = null, SwitchSign Switch = SwitchSign.None, string? Act = null, string? Tip = null, bool End = false)
{
    public const string Plain = "ink.primary", Dim = "ink.secondary", Off = "ink.off", Pending = "state.pending", Old = "state.stale", Warning = "severity.warning";
    // What can be pressed, in words or as a sign, and what the pointer is on. Not "accent.text": that is the ink on the filled accent, dark on a dark ground.
    public const string Press = "accent.line";
}

// One row. Stop: the arrows come to it. Act: what a press on the row does; Enter: what the key does, where that is another act. Of: whose
// row it is and what the act is about, for the part. Gone: it is not in the list any more, and only stands until the pointer leaves.
public sealed record PartLine(string Key, IReadOnlyList<PartCell> Cells, int Step = 0, bool Stop = false, bool Wraps = false, string? Act = null, string? Enter = null, string? Tip = null, object? Of = null, bool Gone = false)
{
    public IReadOnlyList<string> Acts => Gone ? [] : Cells.Select(cell => cell.Act).OfType<string>().ToArray();
    public string Words => string.Join(" ", Cells.Select(cell => cell.Text).Where(text => text.Length > 0));
}

public static class HeldLines
{
    // What is drawn while the pointer is on the row `under`. Nothing moves under it: the new rows come at once where that row stays at its
    // height. Otherwise the old ones stand until the pointer leaves, each with its words of now, and one that went does nothing and has
    // no switch that says anything.
    public static (IReadOnlyList<PartLine> Rows, bool Waits) Of(IReadOnlyList<PartLine> shown, IReadOnlyList<PartLine> wanted, string? under, Func<PartLine, double> high)
    {
        double? Top(IReadOnlyList<PartLine> rows)
        {
            double top = 0;
            foreach (PartLine row in rows) { if (row.Key == under) return top; top += high(row); }
            return null;
        }
        if (under == null || wanted.Count == 0 || Top(shown) is not { } was || Top(wanted) is { } now && Math.Abs(now - was) < .5) return (wanted, false);
        var by = wanted.ToDictionary(row => row.Key);
        return (shown.Select(row => by.TryGetValue(row.Key, out PartLine? of) ? of : row with { Gone = true, Cells = row.Cells.Select(cell => cell with { Ink = PartCell.Off, Act = null, Switch = cell.Switch == SwitchSign.None ? SwitchSign.None : SwitchSign.NotKnown }).ToArray() }).ToArray(), true);
    }
}
