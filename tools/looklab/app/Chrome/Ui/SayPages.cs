using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Window package P6, P6.22 to P6.25 and P6.27: what the engine says of the solver's macros when they ask, and the constructions of the last buffer. An answer
// stands as the engine gave it. Nothing here is one sign for all, and nothing is put before another for what it does.
internal sealed class SayPages
{
    private readonly MacroDesk desk; private readonly IMacroWindow window; private readonly Action mark; private readonly PageField place;
    public SayPages(MacroDesk desk, IMacroWindow window, Action mark)
    {
        (this.desk, this.window, this.mark) = (desk, window, mark);
        place = new("LastPlace", "Place", "O33.C64.d", "The name of a place of this orbit (Enter takes it)", 24); place.Left += () => { place.Text = ""; desk.Last.Show(null); };
        place.Entered += text => { if (desk.Last.Open is { } open && desk.Last.Put(open, text) == null) { place.Text = ""; desk.Last.Show(null); } mark(); };
    }
    public void Free() => place.QueueFreeIfFree();
    public void Forget() => place.Text = "";
    private static PageText Dim(string words) => new(words, PartCell.Dim, TextRole.Hint);
    private static PageText Warn(string words) => new(words, PartCell.Warning, TextRole.Hint);
    private PagePress Does(string name, string word, string tip, Func<UserEvent, string?> does, string? off = null) => new(name, word, tip, by => { does(by); mark(); }, RowWords.Plain(off));
    private static IEnumerable<PageRow> Beside(string? says, bool runs) => says == null ? [] : [runs ? Dim(says) : Warn(says)];

    // ----- compare, check, reference, certificate -----

    public IReadOnlyList<PageRow> Checking()
    {
        MacroChecks checks = desk.Checks; SolveMacro? macro = desk.Shelf.At?.Macro; string? none = macro == null ? SolveMacroWords.NoneChosen : null; var rows = new List<PageRow>();
        rows.Add(PagePresses.Of(Does("CheckCompare", "Compare", "What the chosen macro and the marked one do, side by side", desk.Compare, desk.NoCompare), Does("CheckThis", "Check this macro", "Whether its word still has the effect that its record names", desk.Check, none),
            Does("CheckShelf", "Check the shelf", "The same question for every macro", desk.CheckShelf, desk.Macros.List.Whole ? null : SolveMacros.NamesUnread),
            macro?.Origin?.Transform == null ? null : Does("CheckHold", "Check against its source", "Whether this copy still is what its source and its change give", desk.HoldAgainst)));
        rows.AddRange(Beside(checks.Compared.Says, checks.Compared.Runs)); if (checks.Compared.Answer is { } two) { rows.Add(new PageText(two.Effect)); rows.AddRange(two.Lines.Skip(1).Select(Dim)); }
        rows.AddRange(Beside(checks.Checked.Says, checks.Checked.Runs)); if (checks.Checked.Answer is { } shelf) rows.AddRange(Shelf(shelf));
        rows.AddRange(Beside(checks.Held.Says, checks.Held.Runs)); if (checks.Held.Answer is { } held) rows.AddRange(held.Lines.Select((line, i) => i == 0 ? Verdict(held.Of, line) : Dim(line)));
        rows.Add(Dim(checks.Reference is { } kept ? "Kept reference: " + kept.Words : checks.ReferenceWhy is { } why ? RowWords.Plain(why)! : "No reference is kept"));
        rows.Add(PagePresses.Of(Does("CheckRefer", "Use as reference", "Keep the chosen macro as the reference word R, which Keep offers first. It changes no macro", desk.Refer, none),
            new PagePress("CheckCertificate", "Save certificate", MacroChecks.ProvesNot, by => window.Run(MacroChecks.CertificateRow, null, by), RowWords.Plain(none ?? window.Why(MacroChecks.CertificateRow, null)))));
        rows.Add(Dim(MacroChecks.ProvesNot));
        return rows;
    }
    private static PageText Verdict(MacroVerdict one, string words) => one.Status == MacroStatus.Passed ? Dim(words) : Warn(words);
    // Of more than one macro the three numbers, then those that did not pass, each with its reason. None is left out without a word.
    private const int Named = 40;
    private static IEnumerable<PageRow> Shelf(ShelfVerdict shelf)
    {
        if (shelf.Macros is [var only]) { yield return Verdict(only, only.Words); yield break; }
        yield return new PageText(shelf.Counts); MacroVerdict[] rest = shelf.Macros.Where(one => one.Status != MacroStatus.Passed).ToArray();
        foreach (MacroVerdict one in rest.Take(Named)) yield return Warn(one.Words);
        if (rest.Length > Named) yield return Dim($"{SolveMacroWords.Number(rest.Length - Named)} more did not pass; check them one by one");
    }

    // ----- the last buffer -----

    public IReadOnlyList<PageRow> Last()
    {
        LastBuffer last = desk.Last; var rows = new List<PageRow> { new PagePresses([.. LastBuffer.Families.Select(one => new PagePress("Last" + one.Id.Replace("-", ""), one.Name, one.Does, _ => { last.Choose(one.Id); mark(); }, On: last.Family == one))]) };
        if (last.Family is not { } family) { rows.Add(Dim("Choose a construction, then name its values. You name each of them.")); return rows; }
        rows.Add(Dim(family.Does));
        rows.Add(new PagePresses([.. family.Values.Select(value => new PagePress("LastValue" + value, $"{value}: {last.Says(value) ?? "not named"}", LastBuffer.IsPlace(value) ? $"The place {value}" : $"The turning {value}, from every one that a piece there has", _ => { last.Show(value); mark(); },
            LastBuffer.IsPlace(value) || last.Choices != null ? null : "name the place x first", last.Open == value))]));
        if (last.ChoicesWhy is { } none) rows.Add(Warn(RowWords.Plain(none)!));
        if (last.Open is { } open)
        {
            if (LastBuffer.IsPlace(open)) { place.Label = "Place " + open; rows.Add(new PageKeeps(place)); rows.Add(PagePresses.Of(Does("LastChosen", "The chosen piece's place", "The place of the piece that you chose last", _ => { string? why = last.PutChosen(open); if (why == null) last.Show(null); return why; }))); }
            else if (last.Choices is { } of) rows.Add(new PagePresses([.. of.Elements.Select((turn, i) => new PagePress("LastTurn" + i, LastBuffer.Named(turn), LastBuffer.Rounds(turn), _ => { last.Turned(open, i); mark(); }, On: last.Turn(open) is { } at && at.SequenceEqual(turn)))]));
        }
        if (last.Why is { } not) rows.Add(Warn(not));
        foreach (string value in family.Values.Where(value => !LastBuffer.IsPlace(value))) if (last.Turn(value) is { } turn) rows.Add(Dim($"{value} carries the stickers of a place in rounds: {LastBuffer.Rounds(turn)}"));
        if (last.Choices is { } there) rows.Add(Dim(string.Join(", ", there.Buffers.Select((at, i) => $"Buffer {"AB"[i]} {PlaceNames.Place(at)}: {(last.Home(at) is { } home ? home ? "home" : "not home" : "not known")}"))));
        if (last.WordWhy is { } bad) rows.Add(Warn(RowWords.Plain(bad)!)); else if (last.WordText is { } word) rows.Add(new PageText(word));
        rows.AddRange(Beside(last.CheckSays, last.Checked == null && last.CheckSays?.EndsWith('\u2026') == true)); if (last.Checked is { } check) rows.AddRange(check.Lines.Select(Dim));
        string? unready = last.Whole ? last.WordWhy : LastBuffer.NotNamed;
        rows.Add(PagePresses.Of(Does("LastCheck", "Check", "The engine plays the whole word and says what it does in the whole puzzle", desk.CheckLast, unready), Does("LastPreview", "Preview", "Show these turns in the views; nothing is committed", desk.PreviewLast, unready ?? (last.Recipe == null ? LastBuffer.CheckFirst : null)),
            Does("LastKeep", "Keep the values", "Keep these values for the next time; one step back of the desk takes it back", desk.KeepLast, unready), last.Keeps ? Does("LastTake", "Take the kept values", "Name the values that you kept for this construction", _ => { last.TakeKept(); return null; }) : null));
        return rows;
    }
}
