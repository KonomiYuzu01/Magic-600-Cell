using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P5 (ADR-D01.24 and .34, revision 7): the part `piece`. The page of the chosen piece is the first tab and the
// pinned ones follow. Its rows are PieceRows; what a press does to a page is PiecePages' own, and a step is shown by its row of the table.
// With Jumble on the pinned cards of the caps stand below it.
public sealed partial class PiecePageView : VBoxContainer, IPartControl
{
    public const string FollowRow = "card.track", PinRow = "card.pin", LetGoRow = "card.unpin", ReferenceRow = "card.reference.set";
    private static readonly string[] Keys = { "F", "P", "Delete", "R" };
    private readonly PiecePages pages; private readonly Func<TokenSet> tokens; private readonly Action<string, string?> run; private readonly Action<string, string> say;
    private readonly ScrollContainer along = new() { Name = "PieceTabs", VerticalScrollMode = ScrollContainer.ScrollMode.Disabled, HorizontalScrollMode = ScrollContainer.ScrollMode.ShowNever, FollowFocus = true };
    private readonly HBoxContainer tabs = new(); private readonly HFlowContainer head = new() { Name = "PieceHead" };
    private readonly Label first = new() { Name = "PieceFirst", SizeFlagsHorizontal = SizeFlags.ExpandFill, ClipText = true }, count = new() { Name = "PieceCount" };
    private readonly PartLines list; private readonly ScrollContainer under = new() { Name = "PieceCaps", Visible = false, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsVertical = SizeFlags.ExpandFill };
    private Button follow = null!, pin = null!, reference = null!, fewer = null!, more = null!;
    private List<(PiecePage Page, string Words, bool Pinned)> tabbed = new(); private PiecePage? drawn;
    private bool on, due = true; private (string Title, bool Filled) told = ("", false);

    // run: a row of the table with its argument. say: why a row did nothing.
    public PiecePageView(PiecePages pages, Func<TokenSet> tokens, Action<string, string?> run, Action<string, string> say)
    {
        (this.pages, this.tokens, this.run, this.say) = (pages, tokens, run, say); Name = "PiecePart"; SizeFlagsVertical = SizeFlags.ExpandFill;
        along.AddChild(tabs); AddChild(along); AddChild(first); AddChild(head);
        list = new PartLines(Parts.Piece, "Piece", tokens, key => Keys.Contains(key)); AddChild(list.Scroll); AddChild(under);
        list.Pressed += Press; list.Key += Keyed; list.End += () => { if (pages.Front is { } page) pages.More(page); };
        pages.Changed += Tell; PartStyles.Changed += Dress;
        Dress();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) { pages.Changed -= Tell; PartStyles.Changed -= Dress; } }

    public Control Body => this;
    public string Id => Parts.Piece;
    public string Title => pages.Front?.Title ?? "Piece";
    public bool Filled => pages.Tabs.Count > 0 || under.Visible;
    public PartNeed Need { get; } = PartNeed.UntilReached("The chosen piece has a page");
    public bool MayLeave => false;
    public event Action? Changed;
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public bool On => on;
    public void Shown(bool now) { on = now; if (on && due) Fill(); }

    // The cards of the caps, which Jumble alone has.
    public void Caps(Control? cards, bool shown)
    {
        if (cards != null && cards.GetParent() != under) { ChromeWidgets.Detach(cards); cards.SizeFlagsHorizontal = SizeFlags.ExpandFill; under.AddChild(cards); }
        if (under.Visible == shown) return;
        under.Visible = shown; Tell();
    }

    public void Dress()
    {
        if (!IsInstanceValid(this)) return;
        // The count is the one that stays: what is cleared is freed.
        TokenSet t = tokens(); ChromeWidgets.Detach(count); SessionWidgets.Clear(head);
        Button Made(string name, string icon, string word, string tip, Action press)
        {
            var button = new OwnedButton(name, "", tip); ChromeIcons.Named(button, icon, t, t.Px("icon.small"), icon, word);
            button.Pressed += () => { t.ButtonNames.Use(icon); press(); }; head.AddChild(button); return button;
        }
        follow = Made("PieceFollow", "follow.goto", "Follow", "", Turn); pin = Made("PiecePin", "palette.pin", "Pin", "", Pin); reference = Made("PieceReference", "library.state", "Reference", "", Reference);
        fewer = new OwnedButton("PieceFewer", "\u2212", "Allow one page fewer"); fewer.Pressed += () => Cap(-1); head.AddChild(fewer); head.AddChild(count);
        more = new OwnedButton("PieceMore", "+", "Allow one page more"); more.Pressed += () => Cap(1); head.AddChild(more);
        if (PartStyles.Stands) foreach (var (label, type, ink) in new[] { (first, TextRole.Title, PartCell.Plain), (count, TextRole.Number, PartCell.Dim) })
        {
            var (font, size) = PartDress.Face(Parts.Piece, type, t); if (label == first) size = RowGround.Name(Parts.Piece) ?? size; label.AddThemeFontOverride("font", font); label.AddThemeFontSizeOverride("font_size", size); label.AddThemeColorOverride("font_color", PartDress.Ink(Parts.Piece, ink));
        }
        tabbed.Clear(); due = true; Tell();
    }

    private void Tell()
    {
        if (!IsInstanceValid(this)) return;
        due = true; if (on) Fill();
        if (told == (Title, Filled)) return;
        told = (Title, Filled); Safe.Raise(Changed);
    }

    private void Fill()
    {
        due = false; PiecePage? page = pages.Front; Tabs(page);
        first.Visible = head.Visible = page != null; first.Text = first.TooltipText = page?.Head ?? "";
        if (page != null)
        {
            bool pinned = pages.IsPinned(page);
            Says(follow, page.Stays ? "follow.goto" : "follow.pause", page.Stays ? "Follow" : "Stay", page.Stays ? "Follow the piece that stands here now (F)" : "Stay with the place where the piece is now (F)");
            Says(pin, pinned ? "pane.close" : "palette.pin", pinned ? "Let go" : "Pin", pinned ? "Let the pinned page go (P or Delete)" : "Keep this page beside the chosen one (P)");
            Says(reference, "library.state", pages.HasReference ? "Forget" : "Reference", pages.HasReference ? "Forget the stored values (R)" : "Store the values of all pages, to see them beside the later ones (R)");
            count.Text = $"{pages.Pinned.Count} of {pages.Cap}"; (fewer.Disabled, more.Disabled) = (pages.Cap <= PiecePages.MinCap, pages.Cap >= PiecePages.MaxCap);
            count.TooltipText = "Pinned pages, and how many may be pinned";
        }
        list.Show(PieceRows.Of(pages, page), page != drawn); drawn = page;
    }

    private void Says(Button button, string icon, string word, string tip)
    {
        if (button.TooltipText == tip) return;
        button.TooltipText = tip; TokenSet t = tokens(); ChromeIcons.Named(button, icon, t, t.Px("icon.small"), icon, word);
    }

    // One line of tabs, which goes along where it is longer than the part: eight of them never take the page's room.
    private void Tabs(PiecePage? front)
    {
        var now = pages.Tabs.Select((page, i) => (page, page.Title, pages.Pinned.Contains(page))).ToList(); along.Visible = now.Count > 1;
        if (!now.SequenceEqual(tabbed))
        {
            PiecePage? held = tabs.GetChildren().OfType<Button>().Select((button, i) => (button, i)).Where(one => one.button.HasFocus()).Select(one => tabbed[one.i].Page).FirstOrDefault();
            SessionWidgets.Clear(tabs); tabbed = now;
            foreach (var (page, words, pinned) in now)
            {
                var tab = new OwnedButton("", words, (pinned ? "Pinned: " : "The chosen piece: ") + page.Head, true); tab.Pressed += () => { pages.Show(page); Fill(); };
                tabs.AddChild(tab); if (page == held) tab.GrabFocus();
            }
        }
        foreach (var (button, i) in tabs.GetChildren().OfType<Button>().Select((button, i) => (button, i)))
        {
            bool stands = tabbed[i].Page == front; if (stands && !button.ButtonPressed) Callable.From(() => { if (IsInstanceValid(button) && button.IsInsideTree()) along.EnsureControlVisible(button); }).CallDeferred();
            button.SetPressedNoSignal(stands);
        }
    }

    // ----- the acts -----

    private void Press(PartLine row, string act)
    {
        if (pages.Front is not { } page) return;
        if (act == PieceRows.MoreAct) { pages.More(page); return; }
        if (row.Of is not PieceStep step) return;
        if (pages.Open(page, step, out string? why) is var (to, argument)) run(to, argument); else Why("history.show", why);
    }

    private void Keyed(string key)
    {
        switch (key)
        {
            case "F": Turn(); break;
            case "P": Pin(); break;
            case "R": Reference(); break;
            case "Delete": if (pages.Front is { } page && !pages.LetGo(page)) Why(LetGoRow, "this page is not pinned"); break;
        }
    }

    private void Why(string row, string? why) { if (why != null) say(row, why); }
    private void Turn() { if (pages.Front is { } page) Why(FollowRow, pages.Turn(page)); }
    private void Pin() { if (pages.Front is { } page && !(pages.IsPinned(page) && pages.LetGo(page))) Why(FollowRow, pages.Pin(page)); }
    private void Reference() { if (pages.HasReference) pages.ClearReference(); else Why(ReferenceRow, pages.SetReference()); }
    private void Cap(int by) => Why(FollowRow, pages.SetCap(pages.Cap + by));
}
