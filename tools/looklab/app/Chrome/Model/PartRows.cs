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

public static class PieceRows
{
    public const string OpenAct = "open", MoreAct = "more";

    public static IReadOnlyList<PartLine> Of(PiecePages pages, PiecePage? page)
    {
        if (page == null) return [new("none", [new(PiecePages.ChooseFirst, PartCell.Dim, TextRole.Hint)], Wraps: true)];
        var rows = new List<PartLine>();
        // Why the host gave no page stands first: the lists below say "not given" and no more.
        if (page.Untold is { } why) rows.Add(new("untold", [new("", PartCell.Warning, Icon: "severity.warning"), new(RowWords.Plain(why.Why) ?? PiecePage.NotGiven, PartCell.Warning)], Wraps: true));
        foreach (var (row, field) in pages.Rows(page).Zip(page.Fields()))
        {
            rows.Add(new("field/" + row.Label, [new(row.Label, PartCell.Dim, TextRole.Label), new(row.Current, field.Known ? PartCell.Plain : PartCell.Pending)], Wraps: true, Tip: field.Known ? null : $"{row.Label}: {row.Current}"));
            if (row.Reference is { } was) rows.Add(new($"field/{row.Label}/was", [new("", PartCell.Dim, TextRole.Label), new("was " + was, row.Differs ? "accent.text" : PartCell.Dim, TextRole.Hint)], Wraps: true));
        }
        List(rows, "Filters", page.Filters, name => new("filter/" + name, [new(name)], 1));
        List(rows, "Groups", page.Groups, record => new("group/" + record, [new(record.StartsWith("block/", StringComparison.Ordinal) ? record.Replace('/', ' ') : PieceRequests.Bare(record))], 1));
        // In the host's order, which is the shelf's, and without a word on any of them.
        List(rows, "Macros", page.Macros, macro => new("macro/" + macro.Record, [new(macro.Name)], 1));
        // The steps come last, since older ones follow for as long as the solver goes down.
        List(rows, "Steps", page.Steps, step => new("step/" + step.Argument, [new(step.Words), new(step.Step.ToString(CultureInfo.InvariantCulture), PartCell.Dim, TextRole.Number, End: true)], 1, true, Act: OpenAct, Tip: "Show this step (Enter)", Of: step));
        if (page.Goes) rows.Add(new("more", [new("older steps", PartCell.Dim)], 1, true, Act: MoreAct));
        return rows;
    }

    // "Not known yet", "not given" and "none" never look the same, and a list of the state before the last change has its mark.
    private static void List<T>(List<PartLine> rows, string title, PieceList<T> list, Func<T, PartLine> one)
    {
        PartCell? note = list.Note is not { } said ? null : new(said, list.Waits ? PartCell.Pending : list.Items == null ? PartCell.Off : list.Earlier ? PartCell.Old : PartCell.Dim, TextRole.Hint, End: true);
        rows.Add(new("head/" + title, note == null ? [new(title, PartCell.Dim, TextRole.Heading)] : [new(title, PartCell.Dim, TextRole.Heading), note]));
        foreach (T item in list.Items ?? [])
        {
            PartLine row = one(item);
            rows.Add(!list.Earlier ? row : row with { Act = null, Tip = SolveRail.EarlierState, Cells = row.Cells.Select(cell => cell with { Ink = PartCell.Old }).ToArray() });
        }
    }
}

// What a row of the locks is about: the layer by its key, and the member that a press would take out.
public sealed record LockOf(string Key, bool Layer, LockHolds? Member = null);

public static class LockRows
{
    public const string NewAct = "new", SwitchAct = "switch", MembersAct = "members", OutAct = "out", AddAct = "add";

    public static IReadOnlyList<PartLine> Of(LockLayers locks)
    {
        var rows = new List<PartLine>();
        // It stands first, where no layer that comes or goes moves it.
        if (locks.Offers) rows.Add(new(NewAct, [new("", PartCell.Dim, Icon: "lock"), new("New layer", PartCell.Dim)], Stop: true, Act: NewAct, Tip: "Closed, with what is chosen (Insert)\nDrag it onto a piece to lock that one"));
        foreach (LockRow one in locks.Rows())
        {
            var (sign, ink) = one.Look switch
            {
                LockLook.Closed => (SwitchSign.On, "mark.protected"), LockLook.Open => (SwitchSign.Off, PartCell.Off),
                LockLook.Unjudged => (SwitchSign.Wrong, PartCell.Warning), _ => (SwitchSign.NotKnown, PartCell.Pending),
            };
            if (one.Touched) ink = "state.invalid";
            string press = one.Look == LockLook.NotKnown ? one.Word : one.Look == LockLook.Open ? "Close it (Space)" : "Open it: asks first (Space)";
            var cells = new List<PartCell> { new("", ink, Switch: sign, Act: SwitchAct, Tip: press), new(one.Name, one.Look == LockLook.Open && !one.Touched ? PartCell.Dim : PartCell.Plain) };
            if (one.Slots is { } slots) cells.Add(new(slots.ToString("N0", CultureInfo.InvariantCulture), PartCell.Dim, TextRole.Number, Act: one.Layer ? MembersAct : null, Tip: $"{SolveHistory.Counted(slots, "sticker")} held{(one.Layer ? "\nPress: see what it holds" : "")}", End: true));
            else if (one.Layer && one.Look != LockLook.NotKnown) cells.Add(new("what", PartCell.Dim, TextRole.Hint, Act: MembersAct, Tip: "See what it holds", End: true));
            var of = new LockOf(one.Key, one.Layer);
            rows.Add(new(one.Key, cells, Stop: true, Enter: one.Layer ? AddAct : null, Tip: one.Name, Of: of));
            // The word beside the sign, so that no colour alone says how a layer stands.
            rows.Add(new(one.Key + "/says", [new(one.Word + (one.Touched ? ", touched" : ""), ink, TextRole.Hint), new(one.Look == LockLook.NotKnown ? "" : one.Holds, PartCell.Dim, TextRole.Hint)], 1, Tip: one.Holds, Of: of));
            if (one.Why is { } why) rows.Add(new(one.Key + "/why", [new("", PartCell.Warning, Icon: "severity.warning"), new(why, PartCell.Warning, TextRole.Hint)], 1, Wraps: true, Of: of));
            if (locks.Opened == one.Key) Members(rows, locks, one);
        }
        return rows;
    }

    private static void Members(List<PartLine> rows, LockLayers locks, LockRow one)
    {
        if (locks.Detail(one.Key) is not { } detail) { rows.Add(new(one.Key + "/members", [new(locks.DetailNote(one.Key) ?? PiecePage.NotYet, PartCell.Pending, TextRole.Hint)], 2)); return; }
        LockHolds holds = detail.Holds;
        if (holds.Count == 0) rows.Add(new(one.Key + "/members", [new("nothing", PartCell.Dim, TextRole.Hint)], 2));
        void Member(string kind, string name, LockHolds member) => rows.Add(new($"{one.Key}/{kind}/{name}", [new(kind, PartCell.Dim, TextRole.Hint), new(name), new("", PartCell.Dim, Icon: "pane.close", Act: OutAct, Tip: "Take it out (Delete)", End: true)], 2, true, Tip: $"{kind} {name}", Of: new LockOf(one.Key, true, member)));
        foreach (int place in holds.Places) Member("place", PlaceNames.Place(place), LockHolds.Place(place));
        foreach (int piece in holds.Pieces) Member("piece", PlaceNames.Piece(piece), LockHolds.Piece(piece));
        foreach (string group in holds.Groups) Member(group.StartsWith("block/", StringComparison.Ordinal) ? "block" : "group", PieceRequests.Bare(group), LockHolds.Group(group));
        foreach (int orbit in holds.Orbits) Member("orbit", OrbitAtlas.Name(orbit), LockHolds.Orbit(orbit));
    }

    // What stands below the list: why an act was refused, or what the word that stands as a preview would touch.
    public static IReadOnlyList<PartCell> Below(LockLayers locks)
    {
        const int most = 3;
        IReadOnlyList<LockTouch> touched = locks.Touched; var cells = new List<PartCell>();
        if (touched.Count > 0)
        {
            cells.Add(new(locks.Refuses ? "Refused" : "Would touch", "state.invalid", TextRole.Heading));
            cells.AddRange(touched.Take(most).Select(one => new PartCell(one.Words, "state.invalid", TextRole.Hint)));
            if (touched.Count > most) cells.Add(new($"and {SolveHistory.Counted(touched.Count - most, "more lock")}", "state.invalid", TextRole.Hint));
        }
        if (locks.Note is { } note) cells.Add(new(note, PartCell.Dim, TextRole.Hint));
        return cells;
    }
}
