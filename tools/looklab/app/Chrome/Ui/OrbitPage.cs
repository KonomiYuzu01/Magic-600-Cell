using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2 gap package 6: the opened cell of the rail in an open solve (SolveOrbit has the rules). Three columns: what is left, the
// roles, and the orbit's facts with its seed as text. The orbit alone decides their height, so no view moves with the list.
public sealed partial class OrbitPageView : MarginContainer
{
    public const string LinesName = "OrbitLines", ReferenceName = "OrbitReference", CopyName = "OrbitReferenceCopy";
    // The rows of the list that are in sight, and the lines of the reference.
    private const int RowsShown = 6, ReferenceLines = 4;
    private readonly SolveOrbit page; private readonly Func<TokenSet> tokens; private readonly Action<string> copy;
    private readonly Label count, kinds, chosen; private readonly OrbitLines lines; private readonly ScrollContainer scroll;
    private readonly List<Button> named = new(); private readonly VBoxContainer roles, facts;
    // The orbit whose facts stand there, and the height of a row that they were laid out for.
    private (int? Orbit, int Row) shown;

    public OrbitPageView(SolveOrbit page, Func<TokenSet> tokens, Action<string> copy)
    {
        this.page = page; this.tokens = tokens; this.copy = copy; Name = "OrbitPage";
        // In a narrow pane the facts go below the list, so the page never widens the rail and its views.
        var row = new HFlowContainer(); AddChild(row);
        var left = new VBoxContainer(); (roles, facts) = (new VBoxContainer(), new VBoxContainer()); foreach (VBoxContainer column in new[] { left, roles, facts }) row.AddChild(column);
        facts.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        count = ChromeWidgets.Text("", "AccentLabel", true); count.Name = "OrbitCount"; left.AddChild(count);
        kinds = ChromeWidgets.Text("", "MicroLabel", true); left.AddChild(kinds);
        scroll = new ScrollContainer { Name = "OrbitScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled }; left.AddChild(scroll);
        scroll.AddChild(lines = new OrbitLines(page, tokens, scroll));
        chosen = ChromeWidgets.Text("", "ReadoutLabel", true);
        Refresh();
    }

    // The keys of the page are its list's, also of a list with no row. The page takes the keyboard when the solver opens it, unless
    // they work in a view that was chosen, in a text or under an overlay: there a press on the rail changes nothing (Q2.2).
    public void TakeKeyboard(ChromeFrame frame)
    {
        if (IsVisibleInTree() && frame.Choice.Chosen == null && frame.OpenOverlay == null && GetViewport().GuiGetFocusOwner() is not (LineEdit or TextEdit)) lines.GrabFocus();
    }

    // Whether Escape is the page's, and closes it: the keyboard is in it, or nowhere.
    public bool HasEscape(ChromeFrame frame) => IsVisibleInTree() && (GetViewport().GuiGetFocusOwner() is { } owner ? IsAncestorOf(owner) : frame.Choice.Chosen == null);

    // A press beside its list and its buttons is one on the page too.
    public override void _GuiInput(InputEvent @event)
    {
        if (@event is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) lines.GrabFocus();
    }

    // The sizes, which change with the window's text size while the page stays.
    private void Fit(TokenSet t)
    {
        foreach (string side in new[] { "left", "right", "top", "bottom" }) AddThemeConstantOverride("margin_" + side, t.Px("space.2"));
        var row = (HFlowContainer)roles.GetParent(); row.AddThemeConstantOverride("h_separation", t.Px("space.4")); row.AddThemeConstantOverride("v_separation", t.Px("space.2"));
        foreach (Node column in row.GetChildren()) { ((VBoxContainer)column).CustomMinimumSize = new Vector2(t.Px("relation.width") * 1.5f, 0); ((VBoxContainer)column).AddThemeConstantOverride("separation", t.Px("space.1")); }
        scroll.CustomMinimumSize = new Vector2(0, RowsShown * t.Px("row.height"));
    }

    private static Label Wrapped(string text)
    {
        Label line = ChromeWidgets.Text(text, "MicroLabel"); line.AutowrapMode = TextServer.AutowrapMode.WordSmart; line.CustomMinimumSize = new Vector2(1, 0);
        return line;
    }

    public void Refresh()
    {
        TokenSet t = tokens(); (int?, int) now = (page.Orbit, t.Px("row.height"));
        if (shown != now) { if (shown.Orbit != page.Orbit) scroll.ScrollVertical = 0; shown = now; Fit(t); Fill(); }
        count.Text = count.TooltipText = page.Count; kinds.Text = kinds.TooltipText = page.Kinds;
        chosen.Text = page.Chosen is { } place ? OrbitPlace.Words(place.Position, place.Piece) : "no position chosen";
        foreach (Button button in named) button.Disabled = page.Chosen == null;
        lines.Refresh();
    }

    // What is the orbit's own and no state changes: the presses for the roles, the certified buffers, the facts and the seeds.
    private void Fill()
    {
        foreach (VBoxContainer column in new[] { roles, facts }) foreach (Node child in column.GetChildren()) { column.RemoveChild(child); if (child != chosen) child.QueueFree(); }
        named.Clear(); roles.AddChild(chosen);
        HFlowContainer Row(string name) { var row = new HFlowContainer { Name = name }; roles.AddChild(row); return row; }
        void Press(Container row, string text, string tip, Action pressed, bool place) { Button button = ChromeWidgets.Tool(text, tip); button.Pressed += pressed; row.AddChild(button); if (place) named.Add(button); }
        HFlowContainer names = Row("OrbitNames");
        Press(names, "Target", "Name the chosen position as the Target, for the piece whose home it is", page.Target, true);
        foreach (string role in new[] { "A", "B" }) Press(names, "Buffer " + role, "Name the chosen position as buffer " + role, () => page.Buffer(role), true);
        if (page.Seeds is not [var fact, ..]) return;
        roles.AddChild(Wrapped("Ways are listed for these two"));
        HFlowContainer certified = Row("OrbitCertified");
        foreach ((string role, int at) in new[] { ("A", fact.A), ("B", fact.B) }) Press(certified, $"Buffer {role}: {PlaceNames.Place(at)}", $"Name the place {PlaceNames.Place(at)} as buffer {role}", () => page.Certified(role), false);
        facts.AddChild(ChromeWidgets.Text($"{OrbitAtlas.Name(fact.Orbit)} · {SolveOrbit.Counted(fact.Pieces, "piece")} · {SolveOrbit.Counted(fact.Orientations, "orientation")}{(fact.Orientations > 1 ? $" ({fact.Group})" : "")}", "AccentLabel", true));
        foreach (OrbitSeed seed in page.Seeds)
        {
            facts.AddChild(Wrapped($"Seed {seed.Formula} · {SolveOrbit.Counted(seed.Word.Count, "letter")}"));
            facts.AddChild(Wrapped(seed.Moves.Count == 0 ? "Moves no other orbit" : "Also moves " + string.Join(" ", System.Linq.Enumerable.Select(seed.Moves, OrbitAtlas.Name))));
            var head = new HBoxContainer(); facts.AddChild(head); head.AddChild(ChromeWidgets.Text("Reference", "MicroLabel", true));
            Button take = ChromeWidgets.Tool("Copy", "Copy this text"); take.Name = CopyName; take.Pressed += () => copy(seed.Text); head.AddChild(take);
            var text = new ReadText { Name = ReferenceName, Text = seed.Text, Editable = false, FocusMode = FocusModeEnum.Click }; facts.AddChild(text);
            text.CustomMinimumSize = new Vector2(1, ReferenceLines * text.GetLineHeight());
        }
    }
}

// The list, drawn as one control of which only the rows in sight are drawn. No row is marked but the one that the solver chose.
internal sealed partial class OrbitLines : Control, IKeepsKeys
{
    private readonly SolveOrbit page; private readonly Func<TokenSet> tokens; private readonly ScrollContainer scroll; private int hovered = -1;

    public OrbitLines(SolveOrbit page, Func<TokenSet> tokens, ScrollContainer scroll)
    {
        this.page = page; this.tokens = tokens; this.scroll = scroll; Name = OrbitPageView.LinesName; SizeFlagsHorizontal = SizeFlags.ExpandFill;
        // All of the list's place is the list, where no or few positions are unfinished.
        SizeFlagsVertical = SizeFlags.ExpandFill;
        FocusMode = FocusModeEnum.All;
        TooltipText = Press;
        MouseExited += () => Hover(-1); FocusEntered += QueueRedraw; FocusExited += QueueRedraw; scroll.GetVScrollBar().ValueChanged += _ => QueueRedraw(); scroll.Resized += QueueRedraw;
    }

    private IReadOnlyList<OrbitLine> Rows => page.Lines ?? Array.Empty<OrbitLine>();
    private const string Press = "Press: mark it in both views";
    private void Hover(int row)
    {
        if (hovered == row) return;
        hovered = row; QueueRedraw(); Retip();
    }
    private void Retip()
    {
        TooltipText = hovered >= 0 && hovered < Rows.Count ? Rows[hovered].Text + "\n" + Press : Press;
    }
    private void Show(int row) => scroll.ScrollVertical = (int)VirtualRows.Into(scroll.ScrollVertical, row, tokens().Px("row.height"), scroll.Size.Y);
    public void Refresh() { CustomMinimumSize = new Vector2(0, Rows.Count * tokens().Px("row.height")); Retip(); QueueRedraw(); }

    public bool Keeps(string key) => SolveOrbit.Keys.Contains(key);

    public override void _GuiInput(InputEvent @event)
    {
        if (@event is InputEventKey { Pressed: true, MetaPressed: false } key)
        {
            string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
            if (!Keeps(name)) return;
            AcceptEvent();
            if (page.Key(name, key.Echo) is { } atRow) Show(atRow);
            return;
        }
        if (@event is not InputEventMouse at) return;
        int row = (int)(at.Position.Y / tokens().Px("row.height")); bool on = row >= 0 && row < Rows.Count;
        if (@event is InputEventMouseMotion) Hover(on ? row : -1);
        else if (on && @event is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) { AcceptEvent(); page.Choose(Rows[row]); }
    }

    public override void _Draw()
    {
        TokenSet t = tokens(); IReadOnlyList<OrbitLine> rows = Rows; float high = t.Px("row.height"), pad = t.Px("space.1");
        Font font = GetThemeFont("font", "ReadoutLabel"); int size = GetThemeFontSize("font_size", "ReadoutLabel");
        (int first, int count) = VirtualRows.Range(rows.Count, high, scroll.ScrollVertical, scroll.Size.Y);
        for (int i = first; i < first + count; i++)
        {
            DrawString(font, new Vector2(pad, i * high + (high - font.GetHeight(size)) / 2 + font.GetAscent(size)), NumberKeeper.Words(this, font, size, rows[i].Text, pad, Size.X - 2 * pad),
                HorizontalAlignment.Left, -1, size, t.C(page.Earlier ? "state.stale" : "text.primary"));
            bool own = page.Chosen?.Position == rows[i].Position;
            if (own || i == hovered) DrawRect(new Rect2(1, i * high + 1, Size.X - 2, high - 2), t.C(own ? "strip.link" : "panel.border"), false, 1);
        }
        if (HasFocus())
            DrawRect(new Rect2(0, scroll.ScrollVertical, Size.X, Math.Max(high, Math.Min(Size.Y, scroll.Size.Y))), t.C("focus.ring"), false, t.Px("focus.width"));
    }
}
