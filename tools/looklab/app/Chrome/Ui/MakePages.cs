using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Window package P6, P6.19 and P6.20: the pages below the shelf on which a macro is made of others. Each act says first what it makes and how many turns that has.
internal sealed class MakePages
{
    private readonly MacroDesk desk; private readonly Action mark; private readonly PageField word;
    private static readonly (Composition How, string Name, string Word, string Tip)[] Ways =
    {
        (Composition.InARow, "CombineRow", "In a row", "The chosen macro, then each marked one in the order of the marks"), (Composition.Around, "CombineAround", "A B, A undone", "The chosen macro, the marked one, then the chosen one undone"),
        (Composition.Commutator, "CombineCommutator", "A B, both undone", "The chosen macro, the marked one, then each undone in the same order"), (Composition.Inverse, "CombineInverse", "Inverse", "The chosen macro undone"),
    };

    public MakePages(MacroDesk desk, Action mark)
    {
        (this.desk, this.mark) = (desk, mark);
        word = new("KeepWord", "Reference", "word[+1, +8, -1]", "The reference word R. Left empty, it is the kept reference, or the one marked macro", 4000); word.Field.TextChanged += _ => mark(); word.Left += () => { word.Text = ""; mark(); };
        word.Entered += _ => Keep(KeepWay.Reference, UserEvent.Key("Enter"));
    }
    public void Free() => word.QueueFreeIfFree();
    public void Forget() => word.Text = "";
    private static PageText Dim(string words) => new(words, PartCell.Dim, TextRole.Hint);

    // ----- a copy as a macro of its own -----

    private string? Typed(KeepWay way) => way == KeepWay.Reference && word.Text.Trim().Length > 0 ? word.Text : null;
    // What the page shows at the moment of the press is what is kept.
    private void Keep(KeepWay way, UserEvent by) { if (desk.Offer(way, Typed(way)).Offer is { } offer) desk.Keep(offer, way, by, Typed(way)); mark(); }
    private IEnumerable<PageRow> Offer(KeepWay way, string name, string press, string tip)
    {
        var (offer, why) = desk.Offer(way, Typed(way));
        yield return Dim(offer?.Words ?? RowWords.Plain(why)!);
        yield return PagePresses.Of(new PagePress(name, press, tip, by => { if (offer != null) desk.Keep(offer, way, by, Typed(way)); mark(); }, desk.Keeps.Runs ? MacroKeeps.Busy : offer == null ? RowWords.Plain(why) : null));
    }

    public IReadOnlyList<PageRow> Keeping() =>
    [
        .. Offer(KeepWay.Copy, "KeepCopy", "Keep this copy", "Save the copy that was laid or shown last as a macro of its own"),
        .. Offer(KeepWay.Inverse, "KeepInverse", "Keep the inverse", "Save what undoes the chosen macro as a macro of its own"),
        new PageKeeps(word), Dim(desk.Checks.Reference is { } kept ? "Kept reference: " + kept.Words : "No reference is kept. The page Check keeps one."),
        .. Offer(KeepWay.Reference, "KeepAfter", "Keep it after R", "Save R undone, the macro, then R as a macro of its own"),
    ];

    // ----- a combination -----

    public IReadOnlyList<PageRow> Combining()
    {
        var rows = new List<PageRow>();
        foreach (var (how, name, press, tip) in Ways)
        {
            var (offer, why) = desk.Combined(how);
            rows.Add(Dim(offer == null ? RowWords.Plain(why)! : char.ToUpperInvariant(offer.Words[0]) + offer.Words[1..]));
            rows.Add(PagePresses.Of(new PagePress(name, press, tip + ". It goes into the row of steps, and nothing is saved", by => { desk.Combine(how, by); mark(); }, offer == null ? RowWords.Plain(why) : null)));
        }
        // The same reason is said once.
        return rows.Where((row, i) => row is not PageText text || !rows.Take(i).OfType<PageText>().Any(one => one == text)).ToArray();
    }
}
