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
    private const int ShownRows = 4, RowHeight = 26, RowsShown = ShownRows * RowHeight * 2;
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
        Button run = ChromeWidgets.Tool("Run", "Setup search for the Target you named (setup.search)"); run.Name = "SetupRun";
        run.Pressed += () => Safe.Raise(Command, SetupSearch.Search, null);
        Button wanted = ChromeWidgets.Tool("Wanted's place", "Setup search for the Wanted piece's present place (setup.search wanted)"); wanted.Name = "SetupWanted";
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
            Button fill = ChromeWidgets.Tool(SetupSearch.FillTitle(i + 1), SetupSearch.FillTip(i + 1, null)); fill.Name = "Fill";
            fill.Pressed += () => Safe.Raise(Command, SetupSearch.Use, n);
            fills.Add((fill, i + 1));
            Button alone = ChromeWidgets.Tool(SetupSearch.AloneTitle(i + 1), "Row " + n + "'s setup alone as the preview (operation.preview " + SetupSearch.PreviewArgument + n + ")"); alone.Name = "Alone";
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
