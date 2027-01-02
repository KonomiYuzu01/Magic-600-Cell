using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Window package P6 (ADR-D01.69): the part `shelf`. Above stand the tiles (ShelfTiles), below them what is asked and said, and one page for the chosen macro or
// for a new one. MacroDesk has the rules and every act; nothing here chooses a macro, orders one before another or says that one fits.
public sealed partial class ShelfView : VBoxContainer, IPartControl
{
    public const string Kept = "A macro is neither removed nor renamed in this version; save a new version under the same name to take its place.";
    public enum Page { None, Sockets, Turns, Picture, Keep, Combine, Check, More, Last }
    private static readonly (Page Of, string Word, string Tip)[] Pages =
    {
        (Page.Sockets, "Sockets", "The places and values that the chosen macro takes"), (Page.Turns, "Turns", "The turns of the chosen macro, one by one"), (Page.Picture, "Picture", "The picture on its tile, and a note"), (Page.Keep, "Keep", "Keep a copy of a macro, what undoes it, or the macro after a reference word"),
        (Page.Combine, "Combine", "The chosen macro and the marked ones as one word in the steps"), (Page.Check, "Check", "Compare, check, keep a reference, and save a certificate"), (Page.More, "New", "Record a macro, save the steps as one, or bring macros from a file"),
    };
    // The page that a row of the command table opens when it is run without an argument, and Find for the field.
    private static readonly IReadOnlyDictionary<string, Page> OfRows = new Dictionary<string, Page>(StringComparer.Ordinal)
    {
        ["macro.socket.set"] = Page.Sockets, ["macro.metadata.set"] = Page.Picture, ["macro.variant.create"] = Page.Keep, ["macro.compose"] = Page.Combine, ["macro.operand.set"] = Page.Combine, ["macro.filter"] = Page.None, ["macro.compare"] = Page.Check,
        ["macro.library.check"] = Page.Check, ["macro.reference.check"] = Page.Check, ["reference.set"] = Page.Check, [LastBuffer.ConfigureRow] = Page.Last, [LastBuffer.ChoicesRow] = Page.Last, [LastBuffer.CheckRow] = Page.Last,
    };
    public static bool Shows(string row) => OfRows.ContainsKey(row);
    private readonly MacroDesk desk; private readonly IMacroWindow window; private readonly Func<TokenSet> tokens;
    private readonly HFlowContainer head = new() { Name = "ShelfHead" }; private readonly DeskBack back = new(); private Button add = null!, preview = null!, lay = null!;
    private readonly PageField find = new("ShelfFind", "", "name, orbit or note", "Show the macros that have this in their name or note, or that move this orbit (Esc empties it, then leaves)", 64) { Visible = false };
    private readonly ScrollContainer lower = new() { Name = "ShelfLower", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, FollowFocus = true }; private readonly VBoxContainer below = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly PageRows note, asks, tabs, page; private readonly ShelfPages pages; private readonly PageField naming;
    private bool on, due = true, anew = true; private (string Title, bool Filled) told = ("", false); private string? kept; private (string Key, string Word)? asked; private string? namedIn;
    // What takes the keyboard as soon as it can be seen.
    private Control? takes;

    public ShelfView(MacroDesk desk, IMacroWindow window, Func<TokenSet> tokens)
    {
        (this.desk, this.window, this.tokens) = (desk, window, tokens); Name = "ShelfPart"; (SizeFlagsVertical, SizeFlagsHorizontal) = (SizeFlags.ExpandFill, SizeFlags.ExpandFill);
        Tiles = new ShelfTiles(desk.Shelf, desk.Macros, tokens); note = new(Parts.Shelf, "ShelfNote", tokens); asks = new(Parts.Shelf, "ShelfAsks", tokens); tabs = new(Parts.Shelf, "ShelfPages", tokens); page = new(Parts.Shelf, "ShelfPage", tokens);
        naming = new("ShelfName", "", "name of the macro", "The macro's name: Enter saves, Esc lets go", LibraryModel.NameLength, true); pages = new(desk, window, tokens, Mark);
        AddChild(head); AddChild(find); AddChild(note); AddChild(Tiles.Scroll); AddChild(lower); lower.AddChild(below); foreach (Control one in new Control[] { asks, tabs, page }) below.AddChild(one);
        PlainField.Search(find.Field); find.Field.TextChanged += text => { desk.Shelf.Find(text); Mark(); };
        find.Left += () => { if (find.Text.Length > 0) { find.Text = ""; desk.Shelf.Find(""); } else Shut(); };
        find.Entered += _ => Tiles.GrabFocus();
        naming.Field.TextChanged += _ => Mark(); naming.Entered += Save; naming.Left += desk.Macros.Stay;
        Tiles.Chosen += key => Does(desk.Choose(key, By)); Tiles.Moves += (dx, dy) => Does(desk.Move(dx, dy, UserEvent.Key("arrows"))); Tiles.Steps += key => Does(desk.Choose(key, UserEvent.Key("arrows")));
        Tiles.Twice += key => Put(desk.Shelf.Rows.SelectMany(row => row.Tiles).FirstOrDefault(tile => tile.Key == key), By); Tiles.Menu += window.Menu; Tiles.Key += Keyed; Tiles.Opens += (kind, key) => { if (kind == ShelfKind.LastBuffer) { desk.Last.Choose(key); if (Front != Page.Last) Turn(Page.Last); } else window.Open(kind, key, By); };
        back.Pressed += () => window.TakeBack(By);
        below.MinimumSizeChanged += Fit; Resized += Fit;
        desk.Changed += Mark; PartStyles.Changed += Dress;
        Dress();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) { desk.Changed -= Mark; PartStyles.Changed -= Dress; naming.QueueFreeIfFree(); pages.Free(); } }
    private static UserEvent By => UserEvent.Click("shelf");

    public ShelfTiles Tiles { get; }
    public LineEdit NameField => naming.Field;
    public Control Body => this;
    public string Id => Parts.Shelf;
    public string Title => "Macros";
    public bool Filled => desk.Shelf.Any || Front == Page.Last || desk.Macros.Asked != null || desk.Macros.Recordings.Capturing != null;
    public PartNeed Need { get; } = PartNeed.UntilReached("The first macro stands on the shelf");
    public bool MayLeave => false;
    public event Action? Changed;
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public void Shown(bool now) => on = now;
    // Whether the solver can see it. What is read only for the eyes is read only then.
    public bool Seen => IsInstanceValid(this) && IsVisibleInTree();
    public Page Front { get; private set; } = Page.None;

    // Another solve: nothing that was typed goes along.
    public void Forget() { kept = null; asked = null; naming.Text = ""; find.Text = ""; find.Visible = false; desk.Shelf.Find(""); pages.Forget(); Mark(); }

    private void Mark() => due = true;
    // Something else that it shows has other words, such as the change that "Back" takes back.
    public void Again() => Mark();
    private void Fit() { float most = Size.Y * (Front == Page.None ? .5f : .62f), high = Math.Min(below.GetCombinedMinimumSize().Y, most); if (!Mathf.IsEqualApprox(lower.CustomMinimumSize.Y, high)) lower.CustomMinimumSize = new Vector2(0, high); }

    public void Dress()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens(); ChromeWidgets.Detach(back); SessionWidgets.Clear(head);
        Button Made(string name, string icon, string word, string tip, Action press)
        {
            var button = new OwnedButton(name, "", tip); ChromeIcons.Named(button, icon, t, t.Px("icon.small"), icon, word);
            button.Pressed += () => { t.ButtonNames.Use(icon); press(); }; head.AddChild(button); return button;
        }
        add = Made("ShelfAdd", "command.bar", "Add", "Put the chosen macro at the end of the steps (Enter)", () => Put(desk.Shelf.At, By));
        preview = Made("ShelfPreview", "glyph.preview", "Preview", "Show the chosen macro alone; the steps stay as they are (Shift+Enter)", () => Does(desk.Alone(By)));
        lay = Made("ShelfLay", "library.template", "Lay", "Take the chosen macro in hand and lay it at a place of the puzzle (L)", () => Does(desk.Lay(By)));
        Made("ShelfSearch", "search", "Find", "Find a macro by its name, an orbit or its note (/)", Search);
        head.AddChild(back);
        (due, anew) = (true, true);
    }

    // Once a frame, after the desk's own step.
    public void Step()
    {
        if (!IsInstanceValid(this)) return;
        if (due && Seen) Fill();
        if (told != (Title, Filled)) { told = (Title, Filled); Safe.Raise(Changed); }
        if (takes is not { } one) return;
        if (!IsInstanceValid(one)) { takes = null; return; }
        if (!one.IsVisibleInTree()) return;
        takes = null; one.GrabFocus(); if (one is LineEdit field) { field.Edit(); field.SelectAll(); }
    }

    private void Fill()
    {
        bool fresh = anew; (due, anew) = (false, false); SolveMacros macros = desk.Macros;
        Tiles.Refresh();
        var (can, change) = window.Back; back.Show(can, change);
        add.Disabled = preview.Disabled = lay.Disabled = desk.Shelf.At == null;
        note.Show(desk.Shelf.Note is not { } words ? [] : macros.List.Untold == null ? [new PageText(words, PartCell.Dim, TextRole.Hint)]
            : [new PageText(words, PartCell.Warning, TextRole.Hint), PagePresses.Of(new PagePress("ShelfReadAgain", SolveMacroWords.ReadAgain, "Ask for the macros once more", _ => macros.ReadAgain()))], fresh);
        Ask(fresh);
        tabs.Show([new PagePresses(Pages.Select(one => new PagePress("ShelfPage" + one.Of, one.Word, one.Tip, _ => Turn(Front == one.Of ? Page.None : one.Of), On: Front == one.Of)).Concat(Front == Page.Last ? [new PagePress("ShelfPageLast", "Last buffer", "Close the constructions of the last buffer", _ => Turn(Page.None), On: true)] : Array.Empty<PagePress>()).ToArray())], fresh);
        page.Show(pages.Of(Front), fresh); page.Visible = Front != Page.None; pages.Dress(Front);
    }

    // The row of the table, run from the palette or a menu: the page on which it is done, for the solver's press there.
    public void Show(string row) { if (!OfRows.TryGetValue(row, out Page to)) return; if (to == Page.None) Search(); else { if (Front != to) Turn(to); Tiles.GrabFocus(); } }
    public void Turn(Page to) { Front = to; kept = null; Mark(); Fit(); }

    // ----- what is asked and said -----

    private void Ask(bool fresh)
    {
        SolveMacros macros = desk.Macros; var rows = new List<PageRow>();
        if (namedIn != macros.Present?.Opening) (namedIn, naming.Text) = (macros.Present?.Opening, "");
        (string, string)? next = macros.Asked is { } now ? (now.Key, now.Word) : null; bool begins = next != null && next != asked;
        if (next == null && asked != null && macros.Refused == null) naming.Text = "";
        asked = next;
        if (macros.Asked is { } ask)
        {
            if (begins) { if (naming.Text.Trim().Length == 0) naming.Text = ask.Name; takes = naming.Field; }
            MacroNaming shown = ask.For(naming.Text);
            rows.Add(new PageText(shown.Text)); rows.Add(new PageKeeps(naming));
            rows.Add(PagePresses.Of(new PagePress("MacroStay", SolveMacroWords.Stay, "Save nothing", _ => macros.Stay()), new PagePress("MacroSave", shown.Yes, shown.Text, _ => Save(naming.Text))));
        }
        else if (macros.Blocks.Asked is { } copy)
        {
            rows.Add(new PageText(copy.Text));
            rows.Add(PagePresses.Of(new PagePress("CopyStay", SolveMacroWords.Stay, "Leave the steps as they are", _ => macros.Stay()), new PagePress("CopyYes", "Put it there", copy.Text, by => window.Run(MacroBlocks.CopyRow, copy.Argument, by))));
        }
        if (desk.Asked is { } combine)
        {
            rows.Add(new PageText(combine.Text));
            rows.Add(PagePresses.Of(new PagePress("CombineStay", SolveMacroWords.Stay, "Leave the steps as they are", _ => desk.Stay()), new PagePress("CombineYes", "Put it there", combine.Offer.Words, by => desk.Agree(combine, by))));
        }
        // What a socket refused stands at the socket.
        string? not = Front == Page.Sockets && desk.Sockets.Rows.Any(row => row.Why == desk.Why) ? null : desk.Why;
        foreach (string why in new[] { RowWords.Plain(macros.Refused), not, kept }.OfType<string>().Distinct()) rows.Add(new PageText(why, PartCell.Warning, TextRole.Hint));
        foreach (string said in new[] { desk.Told, desk.Keeps.Words }.OfType<string>()) rows.Add(new PageText(said, PartCell.Dim, TextRole.Hint));
        asks.Show(rows, fresh);
    }

    private void Save(string typed) { if (desk.Macros.Asked is { } ask) window.Run(LibraryModel.SaveRow, ask.Argument(typed), By); Mark(); }

    // ----- the acts -----

    private void Does(string? _) { kept = null; Mark(); }

    private void Put(ShelfTile? tile, UserEvent by) { kept = tile == null ? SolveMacroWords.NoneChosen : window.Add(tile.Macro, by); Mark(); }

    private void Keyed(string key)
    {
        UserEvent by = UserEvent.Key(key);
        switch (key)
        {
            case "Enter" or "Kp Enter": Put(desk.Shelf.At, by); break;
            case "Shift+Enter" or "Shift+Kp Enter": Does(desk.Alone(by)); break;
            case "L": Does(desk.Lay(by)); break;
            case "Space": Does(desk.Mark()); break;
            case "Slash": Search(); break;
            case "Delete" or "F2": (kept, due) = (Kept, true); break;
        }
    }

    // "/" opens the field, Esc empties it and then leaves it. The second Esc is the tiles' again.
    public void Search() { find.Visible = true; takes = find.Field; }
    private void Shut() { find.Visible = false; if (Seen) Tiles.GrabFocus(); }

    // The keyboard goes to the tiles, or to the question that stands.
    public void Take() => takes = desk.Macros.Asked != null ? naming.Field : Tiles;
}

internal static class FreeLoose { public static void QueueFreeIfFree(this Node node) { if (GodotObject.IsInstanceValid(node) && !node.IsInsideTree() && node.GetParent() == null) node.Free(); } }
