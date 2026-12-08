using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 B8 (ADR-D03.29; T3-Q3 (A); run finding: a switch of orbit unset five cells in silence, and E moved the Target
// without saying so): a strip change says who made it. A command that changes the strip leaves a record of the cells
// it changed, each with its old and its new words, and of who asked: the key, where a key asked, and the row's label.
// The notice says the change in a few words; each changed cell keeps a static edge until the next command; a changed
// cell's hover readout holds the record's facts. The record reports a change; it chooses nothing and ranks nothing.

// One changed cell. Before and After are the cell's whole words (its reading, or its value, detail and state word);
// Was and Now are its value alone, for the notice.
public sealed record StripChange(string Slot, string Word, string Before, string After, string Was, string Now)
{
    public bool Unset => Now == StripDelta.Unset && Was != StripDelta.Unset;
}

public sealed record StripDelta(string? By, string OrbitBefore, string OrbitAfter, IReadOnlyList<StripChange> Cells)
{
    public const string Unset = "unset", Arrow = " → ", Nothing = "the strip did not change", Someone = "a command";
    public const string NoUndo = "not undoable";
    public bool OrbitChanged => OrbitBefore != OrbitAfter;

    // The state's word beside a cell's name: said in words, never by colour alone (the strip's view shows the same).
    public static string Mark(string state) => state switch
    {
        "derived" => "derived", "match" => "is Wanted", "mismatch" => "not Wanted", "invalid" => "invalid", "other_orbit" => "other orbit", _ => "",
    };

    // A cell's whole words, as the strip shows them.
    public static string Shown(StripCell cell)
    {
        string words = cell.Reading ?? (cell.Detail.Length > 0 ? cell.Value + " " + cell.Detail : cell.Value), mark = Mark(cell.State);
        return mark.Length > 0 ? words + " (" + mark + ")" : words;
    }

    // The cells whose words differ between two readings of the strip. The cells a command names come first, in its
    // order; any other cell that changed follows in the strip's order, so that no change is left out.
    public static StripDelta Between(string? by, string orbitBefore, string orbitAfter, IReadOnlyList<StripCell> was, IReadOnlyList<StripCell> now, IReadOnlyList<string> named)
    {
        var before = new Dictionary<string, StripCell>(StringComparer.Ordinal);
        foreach (StripCell cell in was) before[cell.Slot] = cell;
        int Place(string slot) { for (int i = 0; i < named.Count; i++) if (named[i] == slot) return i; return int.MaxValue; }
        var cells = new List<StripChange>();
        foreach (StripCell cell in now.OrderBy(c => Place(c.Slot)))
        {
            if (!before.TryGetValue(cell.Slot, out StripCell? old)) continue;
            string then = Shown(old), after = Shown(cell);
            if (then != after) cells.Add(new StripChange(cell.Slot, cell.Word, then, after, old.Value, cell.Value));
        }
        return new StripDelta(by, orbitBefore, orbitAfter, cells);
    }

    // The notice's words, short enough for a key's line (KeyNotice): the orbit's change and the counts, or the first
    // changed cell with its old and new value and the names of the other cells that changed.
    public string Words()
    {
        if (OrbitChanged)
        {
            int unset = Cells.Count(c => c.Unset), other = Cells.Count - unset;
            var parts = new List<string>();
            if (unset > 0) parts.Add(Cell(unset) + " unset");
            // The acceptance run of 8 December 2026 (A11): Undo read unavailable after a switch had unset roles, so the
            // notice says the switch is not undone, in place of the other cells' count, which keeps a key line's words;
            // those cells keep their edge and their hover readout.
            if (unset > 0) parts.Add(NoUndo);
            else if (other > 0) parts.Add(Cell(other) + " changed");
            return "Orbit " + OrbitBefore + Arrow + OrbitAfter + (parts.Count > 0 ? "; " + string.Join(", ", parts) : "");
        }
        if (Cells.Count == 0) return Nothing;
        StripChange first = Cells[0];
        string lead = first.Word + " " + (first.Was != first.Now ? first.Was + Arrow + first.Now : first.Before + Arrow + first.After);
        return Cells.Count == 1 ? lead : lead + "; " + string.Join(", ", Cells.Skip(1).Select(c => c.Word)) + " changed";
    }

    // A changed cell's hover readout: who asked, the old words and the new. Null for a cell the command left as it was.
    public string? Fact(string slot)
    {
        foreach (StripChange c in Cells) if (c.Slot == slot) return "Changed by " + (By ?? Someone) + ": " + c.Before + Arrow + c.After;
        return null;
    }

    // The outside review's T-7 (8 December 2026): "5 cells unset" read as cells of the 600-cell. A strip cell holds a
    // role (ADR-D03.29: the notice "names the key, the role and the change"), and one word keeps the key line's budget.
    private static string Cell(int count) => count == 1 ? "1 role" : count + " roles";
}
