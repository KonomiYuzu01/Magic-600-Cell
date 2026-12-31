using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The kept twist checks under the named cap (ADR-D02.35, .36; build step B10): the columns
// `try | twist | N_c | floor | ΔN | Δn_h | Δu`, a completed row per check in release order with its session release on
// hover, and each run of superseded releases folded in its place as "not checked:" with the twists' glyphs only.
public sealed partial class TwistCheckList : VBoxContainer
{
    private static readonly int[] Widths = { 34, 128, 52, 46, 56, 132, 72 };

    public TwistCheckList(KeptChecks checks, Func<TokenSet> tokens)
    {
        Name = "TwistCheckList";
        TokenSet t = tokens();
        AddThemeConstantOverride("separation", 0);
        // One track for the seven columns. The verdict stays beside it even in a narrow Local.
        var table = new HBoxContainer();
        var data = new VBoxContainer();
        var states = new VBoxContainer();
        data.AddThemeConstantOverride("separation", 0); states.AddThemeConstantOverride("separation", 0);
        var across = new ScrollContainer { VerticalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsHorizontal = SizeFlags.ExpandFill };
        across.AddChild(data); table.AddChild(states); table.AddChild(across); AddChild(table);
        void Add(Control row, Control state)
        {
            data.AddChild(row); states.AddChild(state);
            void Align()
            {
                float high = Math.Max(state.GetMinimumSize().Y, row.GetMinimumSize().Y);
                row.CustomMinimumSize = state.CustomMinimumSize = new Vector2(0, high);
            }
            row.ThemeChanged += Align; Align();
        }
        Add(Line(KeptChecks.Columns, "MicroLabel", t.C("text.dim"), "TwistCheckColumns"), new Control());
        int i = 0;
        foreach (KeptEntry entry in checks.Entries)
        {
            Control row = entry switch
            {
                CheckRow c => Line(KeptChecks.Cells(c), "ReadoutLabel", t.C("text"), "TwistCheck" + i),
                FoldedRow f => Folded(f, t),
                _ => new Control(),
            };
            row.TooltipText = entry is CheckRow ? "session release " + entry.Release : "not checked: superseded before its check completed";
            Add(row, entry is CheckRow done ? ScriptList.StateGlyph(t, done.Check.Blocked ? "failed" : "ok", done.Check.Blocked ? "Blocked" : "OK")! : new Control());
            i++;
        }
        if (checks.Pending is long release)
            AddChild(ErrorOverlays.WithState(ChromeWidgets.Text($"Release {release}", "MicroLabel"), t, DiagnosticState.Pending));
    }

    internal static HBoxContainer Line(IReadOnlyList<string> cells, string variation, Color colour, string name)
    {
        var line = new HBoxContainer { Name = name, MouseFilter = MouseFilterEnum.Pass };
        for (int k = 0; k < cells.Count; k++)
        {
            Label cell = ChromeWidgets.Text(cells[k], variation);
            cell.AddThemeColorOverride("font_color", colour);
            cell.CustomMinimumSize = new Vector2(Widths[Math.Min(k, Widths.Length - 1)], 0);
            cell.HorizontalAlignment = k is 0 or 2 or 3 or 4 or 6 ? HorizontalAlignment.Right : HorizontalAlignment.Left;
            cell.MouseFilter = MouseFilterEnum.Pass;
            line.AddChild(cell);
        }
        return line;
    }

    private static Label Folded(FoldedRow f, TokenSet t)
    {
        Label label = ChromeWidgets.Text(KeptChecks.Line(f), "MicroLabel");
        label.Name = "TwistCheckFolded" + f.Release;
        label.AddThemeColorOverride("font_color", t.C("text.dim"));
        label.MouseFilter = MouseFilterEnum.Pass;
        return label;
    }
}

// Cap covers under the named-cap cell (ADR-D02.38; build step B11): the domain line, then "covered by", "covers" and
// "undefined" with their ids in cap-id order, and the inspect line. Hovering an id inspects that cap there; the cap map
// gets no mark. The expanded form is the table of the 80 meeting caps, both directions.
public sealed partial class CapCoversList : VBoxContainer
{
    private static readonly int[] Widths = { 46, 92, 92 };
    private readonly Label inspected;
    private readonly CoversInspect inspect;
    private readonly Func<CapMapModel> map;

    public CapCoversList(CapCovers covers, CoversInspect inspect, Func<CapMapModel> map, bool expanded, Action<bool> expand, Func<TokenSet> tokens)
    {
        Name = "CapCoversList"; this.inspect = inspect; this.map = map;
        TokenSet t = tokens();
        AddThemeConstantOverride("separation", t.Px("space.1"));
        Label domain = ChromeWidgets.Text(covers.DomainLine(), "MicroLabel"); domain.Name = "CoversDomain";
        domain.AddThemeColorOverride("font_color", t.C("text.dim")); domain.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        AddChild(domain);
        ErrorOverlays.MarkLine(domain, t, DiagnosticState.Ok);
        AddChild(Ids("CoversCoveredBy", covers.CoveredByLine(), t));
        AddChild(Ids("CoversCovers", covers.CoversLine(), t));
        foreach (var line in covers.UndefinedLines())
            AddChild(Ids(line.Direction == "covered by" ? "CoversUndefinedBy" : "CoversUndefined", (line.Head, line.Caps), t, line.Direction));
        inspected = ChromeWidgets.Text("", "ReadoutLabel"); inspected.Name = "CoversInspect";
        AddChild(inspected);
        Button table = ChromeWidgets.Tool((expanded ? "▾ " : "▸ ") + "The " + covers.Rows.Count + " meeting caps, both directions", expanded ? "Fold the table" : "Show the table of every meeting cap's answers", true);
        table.Name = "CoversTableToggle"; table.Alignment = HorizontalAlignment.Left; table.SetPressedNoSignal(expanded);
        table.Pressed += () => expand(!expanded);
        AddChild(table);
        if (expanded)
        {
            var grid = new GridContainer { Name = "CoversTable", Columns = 3 };
            foreach (string column in covers.Columns()) grid.AddChild(Cell(column, "MicroLabel", t.C("text.dim"), grid.GetChildCount()));
            foreach (var row in covers.Table())
                for (int k = 0; k < row.Count; k++)
                {
                    Label cell = Cell(row[k], "ReadoutLabel", t.C(row[k] == "undefined" ? "text.dim" : "text"), k);
                    if (k == 0 && CapNaming.Typed(row[0]) is int cap) Hoverable(cell, cap);
                    grid.AddChild(cell);
                }
            AddChild(grid);
        }
        // Subscribed while in the tree: a frame rebuild takes the view out and puts it back.
        TreeEntered += () => { inspect.Changed += Refill; Refill(); };
        TreeExiting += () => inspect.Changed -= Refill;
    }

    private void Refill()
    {
        if (!IsInstanceValid(this)) return;
        inspected.Text = inspect.Line(map());
    }

    private Control Ids(string name, (string Head, IReadOnlyList<int> Caps) line, TokenSet t, string direction = "")
    {
        var flow = new HFlowContainer { Name = name };
        flow.AddThemeConstantOverride("h_separation", t.Px("space.1"));
        Label head = ChromeWidgets.Text(CapCovers.SummaryHead(line, direction), "MicroLabel");
        head.AddThemeColorOverride("font_color", t.C("text.dim"));
        flow.AddChild(head);
        foreach (int cap in line.Caps)
        {
            Label id = ChromeWidgets.Text(CapNaming.Cell(cap), "ReadoutLabel");
            id.Name = name + "_" + cap;
            Hoverable(id, cap);
            flow.AddChild(id);
        }
        return flow;
    }

    // Hovering an id inspects it; leaving it inspects nothing. Nothing else listens.
    private void Hoverable(Label id, int cap)
    {
        id.MouseFilter = MouseFilterEnum.Pass;
        id.TooltipText = "Hover to inspect cap " + CapNaming.Cell(cap) + "; the cap map gets no mark";
        id.MouseEntered += () => inspect.Hover(cap);
        id.MouseExited += () => { if (inspect.Inspected == cap) inspect.Hover(null); };
    }

    private static Label Cell(string text, string variation, Color colour, int column)
    {
        Label cell = ChromeWidgets.Text(text, variation);
        cell.AddThemeColorOverride("font_color", colour);
        cell.CustomMinimumSize = new Vector2(Widths[Math.Min(column % 3, Widths.Length - 1)], 0);
        cell.HorizontalAlignment = column % 3 == 0 ? HorizontalAlignment.Right : HorizontalAlignment.Left;
        return cell;
    }
}

// The repair list under the named-cap cell (ADR-D02.32, .34; build step B12): the columns `# | first turn |
// neighbour's turn | last turn | ΔN` in the result's order, no row focused on open, arrow keys to focus, digits 1 to 9
// to pick in this list's focused context, Enter for the focused row, and the preview's scrub keys for the focused
// row's steps. The solver picks; the list never picks, orders or stages a row itself.
public sealed partial class RepairListControl : VBoxContainer, IOwnKeys
{
    public const string HeadHint = "Click focuses; 1-9 or Enter previews; arrows step";
    private static readonly int[] Widths = { 34, 128, 128, 128, 64 };
    private readonly RepairListModel list;
    private readonly RepairSteps steps;
    private readonly RepairScrub scrub;
    private readonly Func<TokenSet> tokens;
    private readonly bool stale;
    private readonly VBoxContainer rows = new() { Name = "RepairRows" };
    private readonly ScrollContainer scroll = new() { Name = "RepairScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
    private readonly Label step = new() { Name = "RepairStep" };
    private readonly float rowHeight;
    private (int First, int Count) built = (-1, 0);
    internal RepairListModel Model => list;
    // The solver picked a row: by a digit, Enter or its preview button, with the event that did it.
    public event Action<RepairRow, UserEvent>? Picked;

    public RepairListControl(RepairListModel list, RepairSteps steps, RepairScrub scrub, bool expanded, Action<bool> expand, Func<TokenSet> tokens, bool stale = false, Action<UserEvent>? reload = null)
    {
        Name = "RepairList"; this.list = list; this.steps = steps; this.scrub = scrub; this.tokens = tokens; this.stale = stale;
        FocusMode = FocusModeEnum.All; MouseFilter = MouseFilterEnum.Stop;
        TokenSet t = tokens();
        rowHeight = Math.Max(t.Px("icon.small") + 8, (float)(t.TypeSize("ui", "micro") + 8));
        AddThemeConstantOverride("separation", t.Px("space.1"));
        if (list.Error is string error)
        {
            AddChild(Line(error, "state.invalid", "RepairError"));
            ErrorOverlays.MarkLine(GetNode<Label>("RepairError"), t, list.CheckState);
            return;
        }
        if (stale) AddChild(StaleBar(t, reload));
        if (list.CutOffLine() is string cut) AddChild(Line(cut, "text.dim", "RepairCutOff"));
        if (GetNodeOrNull<Label>("RepairCutOff") is { } cutOff) ErrorOverlays.MarkLine(cutOff, t, list.CheckState);
        if (list.EmptyLine() is string empty)
        {
            AddChild(Line(empty, "text", "RepairEmpty"));
            ErrorOverlays.MarkLine(GetNode<Label>("RepairEmpty"), t, list.CheckState);
            AddChild(Line(list.CoverageLine() ?? "", "text.dim", "RepairCoverage"));
        }
        if (list.Rows.Count > 0)
        {
            AddChild(Line(JumbleRepairs.NeutralCaption, "text.dim", "RepairOrder"));
            AddChild(Line(HeadHint, "text.dim", "RepairHint"));
            AddChild(Row(RepairListModel.Columns, "MicroLabel", t.C("text.dim"), "RepairColumns"));
            GetNode<HBoxContainer>("RepairColumns").AddChild(ScriptList.StateGlyph(t, stale ? DiagnosticState.Pending : list.CheckState));
            scroll.AddChild(rows);
            scroll.CustomMinimumSize = new Vector2(0, Math.Min(list.Rows.Count, 10) * rowHeight);
            scroll.GetVScrollBar().ValueChanged += _ => RebuildWindow();
            scroll.Resized += () => RebuildWindow();
            AddChild(scroll);
            step.AddThemeColorOverride("font_color", t.C("text.dim"));
            AddChild(step);
            Button more = ChromeWidgets.Tool((expanded ? "▾ " : "▸ ") + "Coverage", expanded ? "Fold the coverage line" : "Show what the result ran under", true);
            more.Name = "RepairCoverageToggle"; more.Alignment = HorizontalAlignment.Left; more.SetPressedNoSignal(expanded);
            more.Pressed += () => expand(!expanded);
            AddChild(more);
            if (expanded) AddChild(Line(list.CoverageLine() ?? "", "text.dim", "RepairCoverage"));
            if (list.Evidence != null) TreeEntered += () => list.Evidence(10, list.Job, JumbleRepairs.EvidenceTag(list.Rows, list.Focused));
        }
        TreeEntered += () => { list.Changed += Refill; scrub.Changed += Refill; Refill(); };
        TreeExiting += () => { list.Changed -= Refill; scrub.Changed -= Refill; };
    }

    internal static UserEvent Click(string target) => UserEvent.Click(target);

    internal static string RunningWords(JumbleRepairs live) =>
        live.Progress is { Total: > 0 } p ? $"{p.Done} / {p.Total} pairs" : "Computing repairs…";

    internal static Control LiveState(JumbleRepairs live, string idleText, TokenSet t, Action<UserEvent> onAsk, Action<UserEvent> onStop)
    {
        var box = new HBoxContainer { Name = "LocalBody_repair_list" };
        box.AddThemeConstantOverride("separation", t.Px("space.1"));
        (string text, string colour, DiagnosticState state, bool canStop) = live.Phase switch
        {
            RepairPhase.Running => (RunningWords(live), "text.dim", DiagnosticState.Pending, true),
            RepairPhase.Stopping => ("Stopping…", "text.dim", DiagnosticState.Pending, false),
            RepairPhase.Parsing => ("Reading rows…", "text.dim", DiagnosticState.Pending, false),
            RepairPhase.Cancelled => (live.CancelReason ?? "Stopped.", "text.dim", DiagnosticState.Pending, false),
            RepairPhase.Failed => (live.Error ?? "Refused.", "state.invalid", DiagnosticState.Failed, false),
            _ => (idleText, "text.dim", DiagnosticState.Pending, false),
        };
        box.AddChild(ScriptList.StateGlyph(t, state));
        Label line = ChromeWidgets.Text(text, "MicroLabel");
        line.Name = "RepairStateText";
        line.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        line.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        line.AddThemeColorOverride("font_color", t.C(colour));
        box.AddChild(line);
        if (canStop) box.AddChild(RowTool("job.stop", "Stop repair list", t, () => onStop(UserEvent.Click("repair stop")), "RepairStop"));
        else if (live.Phase is RepairPhase.Idle or RepairPhase.Cancelled or RepairPhase.Failed)
            box.AddChild(RowTool("jumble.repair.list", "List repairs at this cap", t, () => onAsk(UserEvent.Click("repair ask")), "RepairAsk"));
        return box;
    }

    private Control StaleBar(TokenSet t, Action<UserEvent>? reload)
    {
        var bar = new HBoxContainer { Name = "RepairStale" };
        bar.AddThemeConstantOverride("separation", t.Px("space.1"));
        Label note = Line(JumbleRepairs.StaleWords, "state.stale", "RepairStaleText");
        note.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        bar.AddChild(note);
        if (reload != null) bar.AddChild(RowTool("jumble.repair.list", "Ask for a fresh repair list", t, () => reload(UserEvent.Click("repair list")), "RepairReload"));
        return bar;
    }

    private static Button RowTool(string row, string tip, TokenSet t, Action onClick, string name)
    {
        Button button = ChromeWidgets.Tool("", tip);
        button.Name = name;
        ChromeIcons.Apply(button, row, t, t.Px("icon.small"));
        button.Pressed += onClick;
        return button;
    }

    private Label Line(string text, string role, string name)
    {
        Label line = ChromeWidgets.Text(text, "MicroLabel"); line.Name = name;
        line.AddThemeColorOverride("font_color", tokens().C(role)); line.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        return line;
    }

    private static HBoxContainer Row(IReadOnlyList<string> cells, string variation, Color colour, string name)
    {
        var line = new HBoxContainer { Name = name, MouseFilter = MouseFilterEnum.Pass };
        for (int k = 0; k < cells.Count; k++)
        {
            Label cell = ChromeWidgets.Text(cells[k], variation);
            cell.AddThemeColorOverride("font_color", colour);
            cell.CustomMinimumSize = new Vector2(Widths[Math.Min(k, Widths.Length - 1)], 0);
            cell.HorizontalAlignment = k is 0 or 4 ? HorizontalAlignment.Right : HorizontalAlignment.Left;
            cell.MouseFilter = MouseFilterEnum.Pass;
            line.AddChild(cell);
        }
        return line;
    }

    // Virtual window: materialize only the rows in sight (with a small spare margin).
    private void RebuildWindow(bool force = false)
    {
        if (!IsInstanceValid(this) || list.Rows.Count == 0) return;
        double view = scroll.Size.Y > 0 ? scroll.Size.Y : scroll.CustomMinimumSize.Y;
        var window = VirtualRows.Range(list.Rows.Count, Math.Max(1, rowHeight), scroll.ScrollVertical, view, spare: 4);
        if (!force && window == built) return;
        built = window;
        TokenSet t = tokens();
        SessionWidgets.Clear(rows);
        if (window.First > 0) rows.AddChild(new Control { Name = "RepairTopPad", CustomMinimumSize = new Vector2(0, window.First * rowHeight) });
        for (int i = window.First; i < window.First + window.Count; i++)
        {
            RepairRow row = list.Rows[i];
            bool focused = list.Focused == row.Number;
            IReadOnlyList<string> cells = list.Cells(row);
            HBoxContainer line = Row(cells, "ReadoutLabel", t.C(stale ? "text.dim" : focused ? "state.selected" : "text"), "RepairRow" + row.Number);
            line.CustomMinimumSize = new Vector2(0, rowHeight);
            line.MouseFilter = MouseFilterEnum.Stop;
            line.TooltipText = RowTip(row, cells);
            int number = row.Number;
            line.GuiInput += ev =>
            {
                if (ev is InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true })
                {
                    GrabFocus();
                    if (!stale) list.Focus(number, UserEvent.Click("repair list"));
                }
            };
            bool canStage = !stale && list.End == JobEnd.Completed && list.Error == null;
            Button preview = RowTool("operation.preview", canStage ? "Preview this repair" : JumbleRepairs.StaleWords, t,
                () => { if (canStage) Picked?.Invoke(row, UserEvent.Click("repair list")); }, "RepairStage" + row.Number);
            preview.Disabled = !canStage;
            line.AddChild(preview);
            rows.AddChild(line);
        }
        int below = Math.Max(0, list.Rows.Count - window.First - window.Count);
        if (below > 0) rows.AddChild(new Control { Name = "RepairBottomPad", CustomMinimumSize = new Vector2(0, below * rowHeight) });
    }

    private static string RowTip(RepairRow row, IReadOnlyList<string> cells) =>
        $"#{row.Number}: {cells[1]} · {cells[2]}{(row.TwoTwist ? "" : " · " + cells[3])} · ΔN {cells[4]}";

    // The focused row's outline follows the state roles; its steps' label shows under the rows.
    private void Refill()
    {
        if (!IsInstanceValid(this)) return;
        if (list.Focused is int f && list.Rows.Count > 0)
        {
            double top = (f - 1) * rowHeight, view = scroll.Size.Y > 0 ? scroll.Size.Y : scroll.CustomMinimumSize.Y;
            if (top < scroll.ScrollVertical) scroll.ScrollVertical = (int)Math.Floor(top);
            else if (top + rowHeight > scroll.ScrollVertical + view) scroll.ScrollVertical = (int)Math.Ceiling(top + rowHeight - view);
        }
        RebuildWindow(force: true);
        scrub.Show(!stale && list.Focused is int focused ? list.Rows[focused - 1] : null);
        step.Text = scrub.Row is RepairRow row
            ? scrub.Label + " · " + steps.MovingWords(row, scrub.Step)
            : "";
    }

    public override void _GuiInput(InputEvent e)
    {
        if (e is InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true }) { GrabFocus(); return; }
        if (e is not InputEventKey { Pressed: true } key) return;
        // C2-2: a pick is one plain press: a held key's repeats and a chord with a modifier pick nothing.
        bool plain = !key.Echo && !key.CtrlPressed && !key.AltPressed && !key.MetaPressed && !key.ShiftPressed;
        string[] contexts = HasFocus() ? new[] { RepairListModel.Context } : Array.Empty<string>();
        int digit = key.Keycode is >= Key.Key0 and <= Key.Key9 ? (int)(key.Keycode - Key.Key0) : key.Keycode is >= Key.Kp0 and <= Key.Kp9 ? (int)(key.Keycode - Key.Kp0) : -1;
        switch (key.Keycode)
        {
            case Key.Down when !stale: list.Down(UserEvent.Key("Down")); break;
            case Key.Up when !stale: list.Up(UserEvent.Key("Up")); break;
            // The preview's step keys (view.preview.scrub: Left back, Right forward).
            case Key.Left: scrub.Scrub("back"); break;
            case Key.Right: scrub.Scrub("forward"); break;
            case Key.Escape: list.Unfocus(); break;
            case Key.Enter or Key.KpEnter when !stale && plain && list.Enter(contexts) is RepairRow focused: Picked?.Invoke(focused, UserEvent.Key("Enter")); break;
            case var _ when !stale && plain && digit >= 0 && list.Digit(digit, contexts) is RepairRow row: Picked?.Invoke(row, UserEvent.Key(digit.ToString(System.Globalization.CultureInfo.InvariantCulture))); break;
            default: return;
        }
        AcceptEvent();
    }
}

// The staged word under Local's sections (build step B13): the word with each sealed span in brackets, the bar's
// "Whole repair only" while a span is staged, and a remove control that takes the last span away whole. The product
// shell has no draft line until K2, so the sample preview shows here.
public sealed partial class RepairStageBar : HBoxContainer
{
    private readonly RepairStage stage;
    private readonly Func<TokenSet> tokens;
    private readonly Label word = new() { Name = "StageWord" };
    private readonly Label bar = new() { Name = "StageBar" };
    private readonly Button remove;

    public RepairStageBar(RepairStage stage, Func<TokenSet> tokens)
    {
        Name = "RepairStageBar"; this.stage = stage; this.tokens = tokens;
        TokenSet t = tokens();
        AddThemeConstantOverride("separation", t.Px("space.2"));
        word.ClipText = true; word.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        word.TooltipText = "The staged word (sample preview): a copied repair row is a sealed span, removed whole and never edited";
        remove = ChromeWidgets.Tool("Remove span", "Remove the last sealed span, whole");
        remove.Name = "StageRemove";
        remove.Pressed += () => { if (stage.Word.Spans.LastOrDefault() is { } span) stage.Remove(span.Start); };
        AddChild(word); AddChild(bar); AddChild(remove);
        TreeEntered += () => { stage.Changed += Refill; Refill(); };
        TreeExiting += () => stage.Changed -= Refill;
        Refill();
    }

    private void Refill()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens();
        Visible = stage.Word.Letters.Count > 0;
        word.Text = "Staged: " + stage.Word.Text();
        bar.Text = stage.Bar;
        bar.AddThemeColorOverride("font_color", t.C("state.pending"));
        remove.Disabled = stage.Word.Spans.Count == 0;
    }
}
