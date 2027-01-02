using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D02 build step B28 (ADR-D02.44 to .46): the research pane `pane.research`, a centre peer of the pair in Analyse.
// Ported from the Library dock (LibraryPanel): a head over a list the model fills, where every control sends its row
// (Command) and the host runs it as the palette does, so the pane is reachable from the keyboard and from scripts.
// The list builds only the lines in view (VirtualRows, ADR-D01.33) and scrolls by whole lines, since a verdict line
// wraps and is never cut. Every verdict takes the one body weight and no colour role (ADR-D02.46).
// B29 (ADR-D02.4, .45): the Runs tab's declaration line (seed, depth and budget fields and Start), and controls that are
// unavailable (a start before its budget, the two CR-17 rows) drawn disabled with their reason.
// K2, gap 16: with a ResearchDesk the pane has the session's own controls above its list (Asked), and shows the model of
// the session that is open, or none.
public sealed partial class ResearchPane : VBoxContainer
{
    public const string PaneId = "research", Title = "Research";
    // Without a research source the pane says what opens it (six words at most, ADR-D01.6).
    public const string Waiting = "Research opens with a solve";
    public ResearchModel? Model { get; private set; }
    public event Action<string, string?>? Command;
    // A control of the live session itself, by its action (ResearchDesk): the window's dialogs answer it, no row does.
    public event Action<string>? Asked;
    private const string NoSession = "No research folder open";
    private readonly VBoxContainer session = new() { Name = "ResearchSession", Visible = false };
    private readonly HFlowContainer acts = new() { Name = "ResearchSessionActions" };
    private readonly Label state = Wrapped("", "MicroLabel");
    private readonly HFlowContainer folderFiles = new() { Name = "ResearchFolderFiles", Visible = false };
    private readonly VBoxContainer content = new() { Name = "ResearchContent", Visible = false, SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill };
    private Control empty = ChromeWidgets.Empty("workspace.analyse", Waiting);
    private ResearchDesk? desk;
    private IReadOnlyList<DeskControl> drawn = Array.Empty<DeskControl>();
    private IReadOnlyList<FolderFile> drawnFiles = Array.Empty<FolderFile>();
    public HBoxContainer Tabs { get; } = new() { Name = "ResearchTabs" };
    public Control SessionBar => session;
    public Label Head { get; } = ChromeWidgets.Text("", "MicroLabel");
    public Label Carried { get; } = ChromeWidgets.Text("", "MicroLabel");
    public VBoxContainer List { get; } = new() { Name = "ResearchRows" };
    // The list's window: a plain control, so the lines' wrapped heights never reach the layout (a container that held the
    // list grew with each rebuild of fresh, zero-width labels, and the rebuild on its resize never settled: the shell hung
    // when Analyse first showed the pane). The list hangs from its top and the window clips it.
    private readonly Control view = new() { Name = "ResearchView", ClipContents = true, SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill };
    // The line of a box that is typed in while its place is scrolled out of sight (Lay). It has no size and shows nothing.
    private readonly Control aside = new() { Name = "ResearchAside", ClipContents = true, MouseFilter = MouseFilterEnum.Ignore };
    // The first line in view, and the lines the list holds now.
    public int First { get; private set; }
    public int Built => List.GetChildCount();
    public IReadOnlyList<ResearchLine> Shown => lines;
    private readonly VScrollBar bar = new() { Name = "ResearchScroll", Step = 1 };
    private readonly Func<TokenSet> tokens;
    private IReadOnlyList<ResearchLine> lines = Array.Empty<ResearchLine>();
    private string? opened;
    private bool laying;

    public ResearchPane(Func<TokenSet> tokens)
    {
        this.tokens = tokens; Name = "ResearchPane";
        SizeFlagsHorizontal = SizeFlags.ExpandFill; SizeFlagsVertical = SizeFlags.ExpandFill;
        state.Name = "ResearchState"; session.AddChild(acts); session.AddChild(state); session.AddChild(folderFiles); AddChild(session); AddChild(empty); AddChild(content);
        Head.Name = "ResearchHead"; Head.AutowrapMode = TextServer.AutowrapMode.WordSmart; Head.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        Carried.Name = "ResearchCarried"; Carried.AutowrapMode = TextServer.AutowrapMode.WordSmart; Carried.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        content.AddChild(Tabs); content.AddChild(Head); content.AddChild(Carried);
        var body = new HBoxContainer { Name = "ResearchBody", SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill };
        List.AddThemeConstantOverride("separation", 0);
        view.AddChild(List); List.SetAnchorsAndOffsetsPreset(LayoutPreset.TopWide); view.AddChild(aside);
        body.AddChild(view); body.AddChild(bar); content.AddChild(body);
        bar.ValueChanged += value => { if (!laying) { First = (int)value; Lay(); } };
        view.Resized += Lay;
        view.GuiInput += Wheel;
        List.GuiInput += Wheel;
    }

    // Shows a research model: the tabs, the head and the list. The model's rows are run by the host, never here. Without
    // one nothing of the earlier model stays.
    public void Show(ResearchModel? model)
    {
        if (Model != null) Model.Changed -= Refresh;
        Model = model; lines = Array.Empty<ResearchLine>(); opened = null; First = 0;
        SessionWidgets.Clear(Tabs); SessionWidgets.Clear(List); SessionWidgets.Clear(aside); Head.Text = Carried.Text = "";
        content.Visible = model != null; empty.Visible = model == null;
        if (model == null) return;
        model.Changed += Refresh;
        Refresh();
    }

    // The live session: its state and its controls, and the model of the opening that stands.
    public void Take(ResearchDesk given)
    {
        desk = given; session.Visible = true;
        RemoveChild(empty); empty.QueueFree();
        AddChild(empty = ChromeWidgets.Empty("workspace.analyse", NoSession));
        given.Changed += Renew;
        Renew();
    }

    private void Renew()
    {
        if (!IsInstanceValid(this) || desk is not { } live) return;
        state.Text = live.Line; state.Visible = state.Text.Length > 0;
        IReadOnlyList<DeskControl> controls = live.Controls();
        // A button stays the same while it is pressed: they are made anew only when they are others.
        if (!controls.SequenceEqual(drawn))
        {
            drawn = controls; SessionWidgets.Clear(acts);
            foreach (DeskControl control in controls)
            {
                Button button = ChromeWidgets.Tool(control.Label, control.Why ?? control.Tip);
                button.Disabled = control.Why != null; button.SetMeta("research_action", control.Action);
                if (ResearchDesk.RowOfAction(control.Action) is { } actionRow) button.SetMeta(ChromeIcons.RowMeta, actionRow);
                button.Pressed += () => Safe.Raise(Asked, control.Action);
                acts.AddChild(button);
            }
        }
        IReadOnlyList<FolderFile> files = live.Phase == DeskPhase.Open ? live.FolderFiles : Array.Empty<FolderFile>();
        if (!files.SequenceEqual(drawnFiles))
        {
            drawnFiles = files; SessionWidgets.Clear(folderFiles);
            if (files.Count > 0)
            {
                folderFiles.AddChild(ChromeWidgets.Text("Folder:", "MicroLabel"));
                Button all = ChromeWidgets.Tool(ResearchDesk.All.Label, ResearchDesk.All.Tip);
                all.Name = "ResearchFolderAll"; all.SetMeta(ChromeIcons.RowMeta, ResearchDesk.FilesRow);
                all.Pressed += () => Safe.Raise(Asked, ResearchDesk.AllAction);
                folderFiles.AddChild(all);
            }
            foreach (FolderFile file in files)
            {
                Button pick = ChromeWidgets.Tool(file.Name, "Add " + file.Name);
                pick.SetMeta("research_folder_file", file.Name);
                pick.SetMeta(ChromeIcons.RowMeta, ResearchDesk.FilesRow);
                pick.Pressed += () => Send(ResearchDesk.FilesRow, file.Relative);
                folderFiles.AddChild(pick);
            }
        }
        // The list goes as a whole once nothing is left of it: a list that shrank with every file would move under the pointer.
        folderFiles.Visible = files.Count > 0 && !live.FolderTaken;
        if (!ReferenceEquals(Model, live.Model)) Show(live.Model);
    }

    private void Send(string command, string? argument) => Safe.Raise(Command, command, argument);

    private void Wheel(InputEvent e)
    {
        if (e is not InputEventMouseButton { Pressed: true } mouse) return;
        if (mouse.ButtonIndex == MouseButton.WheelDown) ScrollTo(First + 3);
        else if (mouse.ButtonIndex == MouseButton.WheelUp) ScrollTo(First - 3);
        else return;
        List.AcceptEvent();
    }

    public void ScrollTo(int line) { First = Math.Clamp(line, 0, Math.Max(0, lines.Count - 1)); Lay(); }

    public void Refresh()
    {
        if (!IsInstanceValid(this) || Model is not { } model) return;
        TokenSet t = tokens();
        SessionWidgets.Clear(Tabs);
        foreach (ResearchControl control in ResearchModel.TabControls())
        {
            Button tab = ChromeWidgets.Tool(control.Label, $"{control.Label}: the row {control.Row}", true);
            tab.Name = "ResearchTab" + control.Label; tab.ButtonPressed = model.Tab.ToString() == control.Label;
            tab.SetMeta("research_row", control.Row); tab.SetMeta(ChromeIcons.RowMeta, control.Row);
            tab.Pressed += () => Send(control.Row, control.Argument);
            Tabs.AddChild(tab);
        }
        Head.Text = model.HeadLine();
        Carried.Text = model.TransferLine(); Carried.Visible = Carried.Text.Length > 0;
        lines = model.Lines();
        // A row opened by its row (a click, the palette or a script) comes into view with what it opened.
        if (model.Open != opened)
        {
            opened = model.Open;
            int at = lines.Select((line, i) => (line, i)).Where(x => x.line.Kind == ResearchLineKind.Row && x.line.Ref == model.Open).Select(x => x.i).DefaultIfEmpty(-1).First();
            if (at >= 0 && (at < First || at > First + Math.Max(1, Window(t) - 4))) First = at;
        }
        First = Math.Clamp(First, 0, Math.Max(0, lines.Count - 1));
        Lay();
    }

    private int Window(TokenSet t) => VirtualRows.Range(lines.Count, t.Px("row.height"), First * (double)t.Px("row.height"), Math.Max(view.Size.Y, t.Px("row.height") * 8), 0).Count;

    // Builds the lines from First that the list's height can show; a wrapped line may push the last ones out of view.
    private void Lay()
    {
        if (!IsInstanceValid(this) || Model is not { } model) return;
        TokenSet t = tokens();
        int count = Window(t);
        laying = true;
        bar.MaxValue = lines.Count; bar.Page = Math.Max(1, count - 1); bar.Value = First;
        laying = false;
        // A box that is typed in while the lines are made anew keeps the keys: they would go to the puzzle otherwise.
        var typing = GetViewport()?.GuiGetFocusOwner() as LineEdit;
        var (at, caret) = typing != null && view.IsAncestorOf(typing) ? (typing.GetMeta("research_box", "").AsString(), typing.CaretColumn) : ("", 0);
        SessionWidgets.Clear(List); SessionWidgets.Clear(aside);
        for (int i = First; i < Math.Min(lines.Count, First + count); i++) List.AddChild(Line(t, model, lines[i]));
        if (lines.Count == 0) List.AddChild(ChromeWidgets.Text(model.Nothing, "DimLabel"));
        int? away = model.Aside(lines, at, First, count);
        if (away is { } line)
        {
            aside.AddChild(Line(t, model, lines[line]));
            // Nobody sees this line, so Tab stops at nothing of it, and at its box no more once the keys have left that.
            foreach (Control hidden in aside.FindChildren("*", "Control", true, false).OfType<Control>())
            {
                void Passed() => hidden.FocusMode = FocusModeEnum.None;
                if (hidden.GetMeta("research_box", "").AsString() != at) Passed(); else hidden.FocusExited += Passed;
            }
        }
        if (at.Length == 0 || view.FindChildren("*", "LineEdit", true, false).OfType<LineEdit>().FirstOrDefault(b => b.GetMeta("research_box", "").AsString() == at) is not { } box) return;
        box.GrabFocus(); box.CaretColumn = caret;
        // The next stroke in a box out of sight brings its line back.
        if (away != null) box.TextChanged += _ => Callable.From(() => { if (IsInstanceValid(this) && IsInstanceValid(box) && aside.IsAncestorOf(box) && Model?.Aside(lines, at, First, 0) is { } back) ScrollTo(back); }).CallDeferred();
    }

    // A form's box with the button that sends it. What stands in it is the value: the model has every stroke, so the box may
    // be made anew at any time; changed is what else of the form a stroke changes.
    private LineEdit Box(TokenSet t, ResearchModel model, ResearchLine line, ResearchControl control, string name, int width, string tip, Button set, Action? changed = null)
    {
        var box = new PlainField { OwnWords = name == "ResearchNameBox" || name is "ResearchFieldCertificate" or "ResearchFieldInputs", Name = name, Text = model.Text(line, control), PlaceholderText = control.Hint ?? "", CustomMinimumSize = new Vector2(t.Px("space.4") * width, 0), TooltipText = tip };
        box.SetMeta("research_box", ResearchModel.BoxOf(line, control));
        // The inputs that nobody has named yet stand last, and a box shows where its caret is.
        if (control.Argument == LiveResearch.InputsField) box.CaretColumn = box.Text.Length;
        box.TextChanged += text => { model.Type(line, control, text); changed?.Invoke(); };
        box.TextSubmitted += text => { box.ReleaseFocus(); Send(control.Row, control.Argument + text); };
        set.Pressed += () => Send(control.Row, control.Argument + box.Text);
        return box;
    }

    private static Label Wrapped(string text, string variation = "")
    {
        Label label = ChromeWidgets.Text(text, variation);
        label.AutowrapMode = TextServer.AutowrapMode.WordSmart; label.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        return label;
    }

    private static MarginContainer Indent(TokenSet t, int depth, Control content)
    {
        var margin = new MarginContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
        margin.AddThemeConstantOverride("margin_left", depth * t.Px("space.4"));
        margin.AddChild(content);
        return margin;
    }

    // A control's button: it sends its row, or, with a reason, is drawn unavailable with the reason as its tooltip.
    private Button Act(ResearchControl control, string tip)
    {
        Button button = ChromeWidgets.Tool(control.Label, control.Why is { } why ? $"{control.Label}: {why}" : tip);
        button.Name = "Research" + string.Concat(control.Label.Split(' ').Select(w => w.Length > 0 ? char.ToUpperInvariant(w[0]) + w[1..] : w));
        button.SetMeta("research_row", control.Row); button.SetMeta(ChromeIcons.RowMeta, control.Row);
        button.Disabled = control.Why != null;
        if (!control.TakesText) button.Pressed += () => Send(control.Row, control.Argument);
        return button;
    }

    private Control Line(TokenSet t, ResearchModel model, ResearchLine line)
    {
        IReadOnlyList<ResearchControl> controls = model.Controls(line);
        switch (line.Kind)
        {
            case ResearchLineKind.Stage: return Wrapped(line.Text, "DimLabel");
            case ResearchLineKind.Family: return Indent(t, 1, Wrapped(line.Text, "DimLabel"));
            case ResearchLineKind.Row:
            {
                bool open = model.Open == line.Ref;
                var holder = new PanelContainer { ThemeTypeVariation = open ? "RowSelected" : "Row", SizeFlagsHorizontal = SizeFlags.ExpandFill };
                holder.SetMeta("research_ref", line.Ref!);
                var column = new VBoxContainer(); holder.AddChild(column);
                ResearchControl control = controls[0];
                Button name = ChromeWidgets.Tool(control.Label, $"{control.Label.TrimStart('▸', '▾', ' ')}: {(open ? "fold it" : "open it in place")} (the row {control.Row})");
                name.Name = "ResearchRowName"; name.Alignment = HorizontalAlignment.Left; name.ClipText = true; name.SizeFlagsHorizontal = SizeFlags.ExpandFill;
                name.SetMeta("research_row", control.Row); name.SetMeta(ChromeIcons.RowMeta, control.Row);
                name.Pressed += () => Send(control.Row, control.Argument);
                column.AddChild(name);
                // The verdict and its scope: one line, wrapping, never cut; one weight, no colour role.
                Label verdict = Wrapped(line.Verdict ?? "");
                verdict.Name = "ResearchVerdict";
                column.AddChild(Indent(t, 1, line.Status is { } status ? ErrorOverlays.WithState(verdict, t, status) : verdict));
                return holder;
            }
            case ResearchLineKind.Part:
            {
                ResearchControl control = controls[0];
                Button part = ChromeWidgets.Tool(control.Label, $"{control.Label.TrimStart('▸', '▾', '·', ' ')} (the row {control.Row})");
                part.Name = "ResearchPart"; part.Alignment = HorizontalAlignment.Left; part.ClipText = true; part.SizeFlagsHorizontal = SizeFlags.ExpandFill;
                part.SetMeta("research_row", control.Row); part.SetMeta(ChromeIcons.RowMeta, control.Row);
                part.Pressed += () => Send(control.Row, control.Argument);
                return Indent(t, line.Depth + 1, part);
            }
            case ResearchLineKind.Actions:
            {
                var row = new HFlowContainer { Name = "ResearchActions", SizeFlagsHorizontal = SizeFlags.ExpandFill };
                foreach (ResearchControl control in controls)
                {
                    if (control.TakesText)
                    {
                        Button set = ChromeWidgets.Tool(control.Label, $"Name it (the row {control.Row}, the record {ResearchRows.NamesRecord})");
                        set.SetMeta("research_row", control.Row); set.SetMeta(ChromeIcons.RowMeta, control.Row);
                        row.AddChild(Box(t, model, line, control, "ResearchNameBox", 8, "Your own name for this record or part: it changes no digest and no row (ADR-D02.3)", set)); row.AddChild(set);
                        continue;
                    }
                    row.AddChild(Act(control, control.Row is ResearchRows.Copy or ResearchRows.Save
                        ? $"{control.Label} (the row {control.Row}): origin Research; {ResearchWords.CopyNote}" : $"{control.Label} (the row {control.Row})"));
                }
                return Indent(t, line.Depth, row);
            }
            case ResearchLineKind.Declare:
            {
                // B29: the next run's declaration: seed, depth and budget fields, each sending research.run.declare,
                // and Start, unavailable with its reason until the budget (then the seed and the depth) is declared.
                var column = new VBoxContainer { Name = "ResearchDeclare", SizeFlagsHorizontal = SizeFlags.ExpandFill };
                Label head = Wrapped(line.Text), state = Wrapped(line.Verdict ?? "", "DimLabel"); state.Name = "ResearchDeclareState";
                column.AddChild(head);
                ResearchControl go = controls.First(c => !c.TakesText);
                string Tip(ResearchControl of) => of.Why is { } why ? $"{of.Label}: {why}" : model.Live ? $"{of.Label} (the row {of.Row})" : $"Start the declared run (the row {of.Row})";
                Button start = Act(go, Tip(go));
                // A stroke changes the form's words and its last button where they stand: the box keeps the caret.
                void Typed()
                {
                    lines = model.Lines();
                    if (lines.FirstOrDefault(l => l.Kind == line.Kind && l.Ref == line.Ref) is not { } now) return;
                    ResearchControl can = model.Controls(now).First(c => !c.TakesText);
                    head.Text = now.Text; state.Text = now.Verdict ?? ""; start.Disabled = can.Why != null; start.TooltipText = Tip(can);
                }
                var fields = new HFlowContainer { Name = "ResearchDeclareFields", SizeFlagsHorizontal = SizeFlags.ExpandFill };
                foreach (ResearchControl control in controls.Where(c => c.TakesText))
                {
                    Button set = Act(control, $"Declare the {control.Label.ToLowerInvariant()} (the row {control.Row})");
                    fields.AddChild(Box(t, model, line, control, "ResearchField" + control.Label, control.Argument == LiveResearch.InputsField ? 17 : 5, $"{control.Label}: declared before the run starts (the row {control.Row})", set, Typed)); fields.AddChild(set);
                }
                fields.AddChild(start);
                column.AddChild(fields);
                column.AddChild(state);
                return column;
            }
            case ResearchLineKind.Note: return Wrapped(line.Text, "DimLabel");
            case ResearchLineKind.Detail when line.Status is { } state:
                return Indent(t, line.Depth, ErrorOverlays.WithState(Wrapped(line.Text), t, state));
            default: return Indent(t, line.Depth, Wrapped(line.Text));
        }
    }
}
