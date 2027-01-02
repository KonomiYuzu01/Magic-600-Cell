using System;
using System.Collections.Generic;
using System.Globalization;
using Godot;

namespace Magic600.Chrome;

// The setup slot under the Target cell (ADR-D01.68): the tool slot and its word, the target it was named for, two
// buttons that name the target (the Target, or Wanted's present place), the rows in their neutral order with their
// lengths, each with "Row n around Core" (Prepare and Cleanup around Core) and "Row n alone" (the setup alone as the preview), then the
// coverage line, the minimal or empty line and the tool's declaration. Nothing here picks, orders or stages a row:
// each button asks for its command, and the host carries it out.
public sealed partial class SetupSlotView : VBoxContainer
{
    // At most this much of the rows shows at once, about four rows of two lines; the rest scroll.
    internal const int ShownRows = 4, RowHeight = 26, RowsShown = ShownRows * RowHeight * 2;
    public const string RowLineName = "SetupRowLine";
    public SetupSearch Search { get; }
    // A button asks for its command: (command, argument).
    public event Action<string, string?>? Command;
    private readonly Func<TokenSet> tokens;
    private readonly Label named, coverage, verdict, declaration;
    private readonly VBoxContainer rows = new() { Name = "SetupRows" };
    private readonly ScrollContainer scroll = new() { Name = "SetupRowsScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
    private readonly Action changed, follow;
    // The acceptance run of 8 December 2026 (A8): each row's fill button is off, with the reason as its tooltip, while
    // the draft cannot take a row (SetupSearch.FillReason), and it follows the draft's changes before any press.
    private readonly List<(Button Fill, int Row)> fills = new();
    private OperationDraft? draft;
    public OperationDraft? Draft
    {
        get => draft;
        set
        {
            if (draft != null) draft.Changed -= follow;
            draft = value;
            if (draft != null) draft.Changed += follow;
            FollowDraft();
        }
    }

    public SetupSlotView(SetupSearch search, Func<TokenSet> tokens)
    {
        Search = search; this.tokens = tokens; Name = "SetupSlot";
        AddThemeConstantOverride("separation", 1);
        AddChild(new ToolSlotBox(search.Slot, "Setup", null, tokens, search.Word));
        named = Line("SetupNamed", "MicroLabel"); AddChild(named);
        var buttons = new HBoxContainer { Name = "SetupButtons" };
        Button run = SessionWidgets.RowTool(SetupSearch.Search, "Setup search for the Target you named (setup.search)", tokens(), (c, a) => Safe.Raise(Command, c, a)); run.Name = "SetupRun";
        Button wanted = ChromeWidgets.Tool("Wanted's place", "Setup search for the Wanted piece's present place (setup.search wanted)", false, ControlSlots.SmallKey); wanted.Name = "SetupWanted";
        wanted.Pressed += () => Safe.Raise(Command, SetupSearch.Search, SetupSearch.WantedArgument);
        buttons.AddChild(run); buttons.AddChild(wanted); AddChild(buttons);
        rows.AddThemeConstantOverride("separation", 0); scroll.AddChild(rows); AddChild(scroll);
        rows.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        // The rows' height follows what they hold at the slot's width, up to RowsShown.
        rows.MinimumSizeChanged += Fit;
        verdict = Line("SetupVerdict", "MicroLabel"); AddChild(verdict);
        coverage = Line("SetupCoverage", "MicroLabel"); AddChild(coverage);
        declaration = Line("SetupDeclaration", "MicroLabel"); AddChild(declaration);
        changed = () => { if (IsInstanceValid(this)) Refresh(); };
        follow = () => { if (IsInstanceValid(this)) FollowDraft(); };
        search.Changed += changed;
        Refresh();
    }

    public override void _ExitTree()
    {
        Search.Changed -= changed;
        if (draft != null) draft.Changed -= follow;
    }

    // The buttons change in place: a press that changes the draft keeps its own button in the tree.
    private void FollowDraft()
    {
        string? why = draft is { } d ? Search.FillReason(d) : null;
        foreach ((Button fill, int row) in fills)
        {
            if (!IsInstanceValid(fill)) continue;
            fill.Disabled = why != null; fill.TooltipText = SetupSearch.FillTip(row, why);
        }
    }

    private static Label Line(string name, string variation)
    {
        Label label = ChromeWidgets.Text("", variation); label.Name = name; label.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        label.SizeFlagsHorizontal = SizeFlags.ExpandFill; return label;
    }

    private static void Set(Label label, string? text) { label.Text = text ?? ""; label.Visible = text != null; }

    private void Fit()
    {
        if (!IsInstanceValid(scroll) || !IsInstanceValid(rows)) return;
        var room = new Vector2(0, Math.Min(RowsShown, (float)Math.Ceiling(rows.GetCombinedMinimumSize().Y)));
        if (scroll.CustomMinimumSize != room) scroll.CustomMinimumSize = room;
    }

    public void Refresh()
    {
        TokenSet t = tokens();
        Set(named, Search.NamedLine());
        foreach (Node child in rows.GetChildren()) { rows.RemoveChild(child); child.QueueFree(); }
        fills.Clear();
        IReadOnlyList<string> lines = Search.RowLines();
        for (int i = 0; i < lines.Count; i++)
        {
            string n = (i + 1).ToString(CultureInfo.InvariantCulture);
            // The outside review's U-6: beside its two buttons in the slot's width the line was cut to "1  len …" and
            // named no twist. It wraps on its own line, and the buttons sit under it.
            var row = new VBoxContainer { Name = "SetupRow" + n }; row.AddThemeConstantOverride("separation", 0);
            Label line = ChromeWidgets.Text(lines[i], "ReadoutLabel"); line.Name = RowLineName;
            line.AutowrapMode = TextServer.AutowrapMode.WordSmart; line.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            var act = new HBoxContainer { Name = "SetupRowButtons", Alignment = BoxContainer.AlignmentMode.End };
            row.AddChild(line); row.AddChild(act);
            Button fill = ChromeWidgets.Tool(SetupSearch.FillTitle(i + 1), SetupSearch.FillTip(i + 1, null)); fill.Name = "Fill"; fill.ThemeTypeVariation = ControlSlots.SmallKey;
            fill.Pressed += () => Safe.Raise(Command, SetupSearch.Use, n);
            fills.Add((fill, i + 1));
            Button alone = ChromeWidgets.Tool(SetupSearch.AloneTitle(i + 1), "Row " + n + "'s setup alone as the preview (operation.preview " + SetupSearch.PreviewArgument + n + ")", false, ControlSlots.SmallKey); alone.Name = "Alone";
            alone.Pressed += () => Safe.Raise(Command, "operation.preview", SetupSearch.PreviewArgument + n);
            act.AddChild(fill); act.AddChild(alone); rows.AddChild(row);
        }
        FollowDraft();
        scroll.Visible = lines.Count > 0;
        Fit();
        Set(verdict, Search.MinimalLine() ?? Search.EmptyLine());
        // T-3: the short coverage on the slot, with the caps left out by the buffer each moves; the whole sentence on hover.
        Set(coverage, Search.CoverageShort()); coverage.TooltipText = Search.CoverageLine() ?? ""; coverage.MouseFilter = MouseFilterEnum.Pass;
        Set(declaration, Search.Tool.Line());
        coverage.AddThemeColorOverride("font_color", t.C("text.dim"));
        declaration.AddThemeColorOverride("font_color", t.C("text.dim"));
    }
}

// K2 gap package 8: the ways under the Target of an open solve, for the Target or for the place where the wanted piece is
// (ISetupSource). The solver's press asks for them. They stand as the host gave them: the turns and their number, with no
// number of the line, no mark and none chosen. A press on a line previews this way alone, and Use puts it around Core. From
// the first press on the list has one room, whatever is in it, so nothing under it moves with the length of a list: few lines
// in a low window, where the phases must stay in sight under it.
public sealed partial class SetupWaysView : VBoxContainer
{
    public const string ScrollName = "WaysScroll", ReasonName = "WaysReason", UseName = "WayUse", NeedsName = "WaysNeed";
    private const int FewLines = 3, ManyLines = 8, HighWindow = 900;
    // What a list covers, in short. The host's whole sentence is its tip.
    public const string CoversShort = "the program's table, in its order; other ways exist", UseNeeds = "Use: ";
    public const string WaysHint = "Click a way to preview it alone";
    private readonly ISetupSource source; private readonly Func<TokenSet> tokens;
    private readonly Label head, hint, reason, covers, needs;
    private readonly VBoxContainer rows = new() { Name = "Ways", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly ScrollContainer scroll = new() { Name = ScrollName, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
    private readonly List<Button> uses = new();
    private readonly List<(Button Button, string Tip)> searches = new();
    private StripWays? drawn;

    public SetupWaysView(ISetupSource source, Func<TokenSet> tokens)
    {
        this.source = source; this.tokens = tokens; Name = "SetupWays";
        AddThemeConstantOverride("separation", 1);
        var buttons = new HFlowContainer { Name = "WaysButtons" }; AddChild(buttons);
        foreach ((string name, string text, string tip) in new[] { (SolveStrip.ToTarget, "Ways", "Ways to the Target that keep A and B"), (SolveStrip.ToWanted, "From where the piece is", "Ways to the place where the wanted piece is now") })
        {
            Button search = ChromeWidgets.Tool(text, tip, false, ControlSlots.SmallKey); search.Name = "Ways_" + name; search.Pressed += () => source.Search(name); buttons.AddChild(search); searches.Add((search, tip));
        }
        head = ChromeWidgets.Text("", "MicroLabel", true); AddChild(head);
        hint = ChromeWidgets.Text(WaysHint, "MicroLabel", true); AddChild(hint);
        reason = Wrapped("", "MicroLabel"); reason.Name = ReasonName;
        var room = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; room.AddChild(reason); room.AddChild(rows); scroll.AddChild(room);
        AddChild(scroll);
        needs = ChromeWidgets.Text("", "AccentLabel", true); needs.Name = NeedsName; AddChild(needs);
        covers = ChromeWidgets.Text("", "MicroLabel", true); covers.MouseFilter = MouseFilterEnum.Pass; AddChild(covers);
        Refresh();
    }

    private static Label Wrapped(string text, string variation)
    {
        Label line = ChromeWidgets.Text(text, variation); line.AutowrapMode = TextServer.AutowrapMode.WordSmart; line.SizeFlagsHorizontal = SizeFlags.ExpandFill; line.CustomMinimumSize = new Vector2(1, 0);
        return line;
    }

    public void Refresh()
    {
        StripWays? list = source.Ways; string? why = source.NoUse;
        foreach ((Button search, string tip) in searches) { search.Disabled = source.NoSearch != null; search.TooltipText = source.NoSearch ?? tip; }
        head.Visible = scroll.Visible = covers.Visible = source.Opened; hint.Visible = source.Opened && list is { Ways.Count: > 0 };
        // Why Use is off stands under the list, in the list's own room: neither the lines nor what is below them move for it.
        needs.Visible = source.Opened && list is { Ways.Count: > 0 } && why != null; needs.Text = needs.TooltipText = UseNeeds + why;
        scroll.CustomMinimumSize = new Vector2(0, (IsInsideTree() && GetViewportRect().Size.Y >= HighWindow ? ManyLines : FewLines) * SetupSlotView.RowHeight);
        if (needs.Visible) scroll.CustomMinimumSize -= new Vector2(0, needs.GetCombinedMinimumSize().Y + 1);
        head.Text = head.TooltipText = source.Head ?? " "; reason.Text = source.Reason ?? ""; reason.Visible = source.Reason != null; covers.Text = list != null ? CoversShort : " "; covers.TooltipText = list?.Covers ?? "";
        // The same list stays as it is drawn, with its place in the scroll.
        if (list == null || !list.Same(drawn))
        {
            foreach (Node child in rows.GetChildren()) { rows.RemoveChild(child); child.QueueFree(); }
            uses.Clear(); scroll.ScrollVertical = 0;
            foreach (StripWay way in list?.Ways ?? Array.Empty<StripWay>())
            {
                var row = new HBoxContainer(); rows.AddChild(row);
                row.AddChild(new WayLine(Wrapped(way.Text, "ReadoutLabel"), tokens, () => source.Preview(way)));
                row.AddChild(ChromeWidgets.Text(SolveHistory.Counted(way.Word.Count, "turn"), "MicroLabel"));
                Button use = ChromeWidgets.Tool("Use", "", false, ControlSlots.SmallKey); use.Name = UseName; use.SizeFlagsVertical = SizeFlags.ShrinkCenter; use.Pressed += () => source.Use(way); row.AddChild(use); uses.Add(use);
            }
        }
        drawn = list;
        foreach (Button use in uses) { use.Disabled = why != null; use.TooltipText = why ?? "Around your Core: this way into Cleanup, the way undone into Prepare"; }
    }

    // The turns of one way. The whole line takes the press, and wraps in the column's width.
    private sealed partial class WayLine : PanelContainer
    {
        private readonly Func<TokenSet> tokens; private readonly Action pressed; private bool hovered;

        public WayLine(Label turns, Func<TokenSet> tokens, Action pressed)
        {
            this.tokens = tokens; this.pressed = pressed; Name = "WayLine"; SizeFlagsHorizontal = SizeFlags.ExpandFill; TooltipText = turns.Text;
            AddThemeStyleboxOverride("panel", new StyleBoxEmpty()); turns.MouseFilter = MouseFilterEnum.Ignore; AddChild(turns);
            MouseEntered += () => { hovered = true; QueueRedraw(); }; MouseExited += () => { hovered = false; QueueRedraw(); };
        }

        public override void _Draw() { if (hovered) DrawRect(new Rect2(Vector2.Zero, Size).Grow(-1), tokens().C("strip.link"), false, 1); }
        public override void _GuiInput(InputEvent @event) { if (@event is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) { AcceptEvent(); pressed(); } }
    }
}
