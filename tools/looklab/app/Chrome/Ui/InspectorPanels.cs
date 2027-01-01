using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// With the keyboard on a field: Left and Right step by the ladder's rung, Up and Down change the rung, Enter
// types, = starts an expression, Delete resets. The small ladder beside the value shows the rung.
// One numeric field with the shared gesture set (ADR-D01.23): drag the value, double-click to type a number or
// "=" and an expression, Up and Down as the ladder while typing (Shift coarser, Alt one step), click the label to
// reset. The mark beside the label names where the value comes from.
public sealed partial class ValueField : HBoxContainer
{
    public static readonly IReadOnlyDictionary<Provenance, (string Icon, string Colour, string Text)> Marks = new Dictionary<Provenance, (string, string, string)>
    {
        [Provenance.Default] = ("prov.default", "text.dim", "default"), [Provenance.Theme] = ("prov.theme", "text.dim", "from the theme"),
        [Provenance.Session] = ("prov.session", "accent.strong", "set in this session"), [Provenance.Override] = ("prov.override", "severity.warning", "override"),
        [Provenance.Script] = ("prov.script", "state.preview", "bound to a script expression"),
    };
    public const float DragPixels = 6;
    public InspectField Field { get; }
    public Button Caption { get; }
    public Label Mark { get; } = ChromeWidgets.Text("", "MicroLabel");
    public Button Value { get; }
    public LineEdit? Editor { get; private set; }
    public Control Ladder { get; } = new() { Name = "Ladder", CustomMinimumSize = new Vector2(9, 0), MouseFilter = MouseFilterEnum.Pass };
    private readonly InspectorModel model;
    private readonly Func<TokenSet> tokens;
    private readonly Action<string> refuse;
    private float dragged;

    public ValueField(InspectorModel model, InspectField field, Func<TokenSet> tokens, Action<string> refuse, bool wide)
    {
        this.model = model; this.tokens = tokens; this.refuse = refuse; Field = field; Name = "Field_" + field.Id.Replace('.', '_');
        AddThemeConstantOverride("separation", tokens().Px("space.1"));
        Caption = ChromeWidgets.Tool(field.Label, field.IsFact ? field.Label : field.Label + ": click to reset to its default", false, "FieldCaption");
        Caption.Alignment = HorizontalAlignment.Left; Caption.ClipText = true;
        if (wide) { Caption.SizeFlagsHorizontal = SizeFlags.ExpandFill; }
        Caption.Pressed += () => model.Reset(field.Id);
        Value = ChromeWidgets.Tool("", "", false, field.IsFact ? "FieldFact" : "FieldValue");
        Value.Alignment = HorizontalAlignment.Right; Value.CustomMinimumSize = new Vector2(tokens().Px("control.height") * (field.IsFact ? 3f : 2.4f), 0);
        if (!field.IsFact) { Value.MouseDefaultCursorShape = CursorShape.Hsize; Value.GuiInput += Gesture; Value.FocusMode = FocusModeEnum.All; AddChild(Mark); }
        AddChild(Caption); AddChild(Value);
        if (!field.IsFact) { AddChild(Ladder); Ladder.Draw += DrawLadder; }
        Refresh();
    }

    public void Refresh()
    {
        TokenSet t = tokens();
        Value.Text = Field.Display;
        if (Field.IsFact) return;
        // ADR-D03.20 (C13): a field that says something for its value (a class amount: the state the scene draws)
        // says it beside its label, and its tooltip explains it.
        Caption.Text = Field.Note is { } note ? Field.Label + " · " + note : Field.Label;
        Caption.TooltipText = Field.Label + ": click to reset to its default" + (Field.Tip is { } tip ? ". " + tip : "");
        (string icon, string colour, string text) = Marks[Field.Provenance];
        ChromeIcons.Apply(Mark, icon, t.Px("icon.small")); Mark.AddThemeColorOverride("font_color", t.C(colour));
        Mark.TooltipText = "Value " + text; Mark.MouseFilter = MouseFilterEnum.Pass;
        Value.TooltipText = Field.Binding != null ? $"Live binding: = {Field.Binding}. Its value is derived each time and never stored."
            : Field.Choices is { } named ? $"{Field.Label}: drag, or double-click to type one of {string.Join(", ", named)}"
            : $"{Field.Label}: drag, or double-click to type a value or = and an expression ({Field.Min}..{Field.Max})";
        Value.AddThemeColorOverride("font_color", t.C(Field.Binding != null ? "state.preview" : Field.Provenance == Provenance.Default ? "text.dim" : "text"));
        Ladder.TooltipText = $"Ladder: {InspectorModel.Rungs[model.Rung(Field.Id)]:0} of its steps for each notch. Up and Down change the rung; Left and Right step.";
        Ladder.QueueRedraw();
    }

    // Three rungs, the longest the coarsest; the field's own is the bright one.
    private void DrawLadder()
    {
        TokenSet t = tokens(); int at = model.Rung(Field.Id);
        for (int i = 0; i < InspectorModel.Rungs.Count; i++)
        {
            float y = Ladder.Size.Y / 2 + (i - 1) * 5;
            Ladder.DrawLine(new Vector2(0, y), new Vector2(8 - i * 2.5f, y), t.C(i == at ? "accent.strong" : "text.off"), i == at ? 2 : 1);
        }
    }

    private void Gesture(InputEvent input)
    {
        if (input is InputEventMouseButton { ButtonIndex: MouseButton.Left } button)
        {
            if (button.Pressed) dragged = 0;
            if (button.Pressed && button.DoubleClick) BeginEdit();
        }
        else if (input is InputEventMouseMotion motion && (motion.ButtonMask & MouseButtonMask.Left) != 0)
            DragBy(motion.Relative.X, motion.ShiftPressed ? 10 : motion.AltPressed ? 1 : InspectorModel.Rungs[model.Rung(Field.Id)]);
        else if (input is InputEventKey { Pressed: true } key && Editor == null && Keyed(key.Keycode)) Value.AcceptEvent();
    }

    // The keyboard alternative to the drag and the ladder; false when the key is not the field's.
    public bool Keyed(Key key)
    {
        switch (key)
        {
            case Key.Left: model.Step(Field.Id, -1); return true;
            case Key.Right: model.Step(Field.Id, 1); return true;
            case Key.Up: model.Climb(Field.Id, -1); return true;
            case Key.Down: model.Climb(Field.Id, 1); return true;
            case Key.Enter: case Key.KpEnter: BeginEdit(); return true;
            case Key.Equal: BeginEdit("= "); return true;
            case Key.Delete: case Key.Backspace: model.Reset(Field.Id); return true;
            default: return false;
        }
    }

    public void DragBy(float pixels, double scale = 1)
    {
        dragged += pixels;
        int steps = (int)(dragged / DragPixels);
        if (steps != 0) { dragged -= steps * DragPixels; model.Nudge(Field.Id, steps, scale); }
    }

    public void BeginEdit(string? start = null)
    {
        if (Editor != null || Field.IsFact) return;
        Editor = new PlainField { Text = start ?? Field.Display, CustomMinimumSize = Value.CustomMinimumSize, SelectAllOnFocus = start == null };
        Value.Visible = false; AddChild(Editor); Editor.GrabFocus();
        if (start != null) Editor.CaretColumn = start.Length;
        Editor.TextSubmitted += text => Type(text);
        // D2: backslash input in the = field, as in the editor.
        SymbolKeys.Attach(Editor);
        Editor.FocusExited += EndEdit;
        Editor.GuiInput += input =>
        {
            if (input is not InputEventKey { Pressed: true } key) return;
            if (key.Keycode == Key.Escape) { EndEdit(); AcceptEvent(); }
            else if (key.Keycode is Key.Up or Key.Down)
            {
                model.Nudge(Field.Id, key.Keycode == Key.Up ? 1 : -1, key.ShiftPressed ? 10 : 1);
                if (Editor != null) Editor.Text = Field.Display;
                AcceptEvent();
            }
        };
    }

    // The typed value; returns why it was refused. A refused text stays in the editor with its reason shown.
    public string? Type(string text)
    {
        string? refusal = model.Enter(Field.Id, text);
        if (refusal != null) refuse($"{Field.Label}: {refusal}"); else EndEdit();
        return refusal;
    }

    private void EndEdit()
    {
        if (Editor == null) return;
        LineEdit old = Editor; Editor = null; Value.Visible = true;
        old.QueueFree();
    }
}

// Tier 1 (ADR-D01.22): a thin strip at the edge of the main views with the selection and the Essential preview
// parameters. It has no commit control.
public sealed partial class InspectorStrip : PanelContainer
{
    public InspectorModel Model { get; }
    public Label Selection { get; private set; } = null!;
    public HBoxContainer Tools { get; } = new();
    public IReadOnlyList<ValueField> Fields => fields;
    // The strip's count of what the docked inspector holds beyond it was pressed.
    public event Action? More;
    private readonly List<ValueField> fields = new();
    private readonly Func<TokenSet> tokens;
    private readonly Action<string> refuse;
    private readonly HBoxContainer row = new();

    public InspectorStrip(InspectorModel model, Func<TokenSet> tokens, Action<string> refuse)
    {
        Model = model; this.tokens = tokens; this.refuse = refuse; Name = "InspectorStrip"; ThemeTypeVariation = "BarBottom";
        AddChild(row);
        model.Changed += Refresh; model.Updated += Update;
        Refresh();
    }

    private void Update(InspectField field) { foreach (ValueField f in fields.Where(f => IsInstanceValid(f) && f.Field == field)) f.Refresh(); }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        ChromeWidgets.Detach(Tools); SessionWidgets.Clear(row); fields.Clear();
        TokenSet t = tokens();
        CustomMinimumSize = new Vector2(0, t.Px("status.height"));
        row.AddChild(new Control { CustomMinimumSize = new Vector2(t.Px("space.2"), 0) });
        Label icon = ChromeWidgets.Text("", "MicroLabel"); ChromeIcons.Apply(icon, "panel.inspector", t.Px("icon.small")); row.AddChild(icon);
        string? piece = Model.Piece?.Summary;
        Selection = ChromeWidgets.Text(piece ?? (Model.SelectionCount == 0 ? "nothing selected" : $"{Model.SelectionCount} {Model.SelectionKind}"), "DimLabel", piece != null);
        Selection.TooltipText = Model.Piece?.Tip ?? "What is selected"; Selection.MouseFilter = MouseFilterEnum.Pass; row.AddChild(Selection);
        if (Model.Piece is { Jumble: true, Sample: { } domain })
        {
            Button copy = ChromeWidgets.Tool("Copy", "Copy domain key\n" + domain.Key);
            copy.FocusMode = FocusModeEnum.All;
            copy.Pressed += () => DisplayServer.ClipboardSet(domain.Key);
            row.AddChild(copy);
        }
        foreach (InspectField field in Model.Essentials)
        {
            row.AddChild(new VSeparator());
            var value = new ValueField(Model, field, tokens, refuse, false); fields.Add(value); row.AddChild(value);
        }
        if (Model.Beyond > 0)
        {
            row.AddChild(new VSeparator());
            Button more = ChromeWidgets.Tool($"+{Model.Beyond}", $"{Model.Beyond} more fields in the Inspector dock: show or hide it"); more.Name = "InspectorMore";
            more.Pressed += () => Safe.Raise(More); row.AddChild(more);
        }
        if (piece == null) row.AddChild(new Control { SizeFlagsHorizontal = SizeFlags.ExpandFill });
        row.AddChild(Tools);
        row.AddChild(new Control { CustomMinimumSize = new Vector2(t.Px("space.2"), 0) });
    }
}

// Tier 2 (ADR-D01.22): the docked inspector with its three fixed sections. It has no commit control.
public sealed partial class InspectorPanel : ScrollContainer
{
    public static readonly IReadOnlyDictionary<string, string> Notes = new Dictionary<string, string>
    {
        [InspectorModel.Selection] = "read-only puzzle state", [InspectorModel.View] = "both views", [InspectorModel.Preview] = "from typed .6cs declarations",
    };
    public InspectorModel Model { get; }
    public IReadOnlyList<ValueField> Fields => fields;
    public ISet<string> Folded { get; } = new HashSet<string>();
    private readonly List<ValueField> fields = new();
    private readonly Func<TokenSet> tokens;
    private readonly Action<string> refuse;
    private readonly VBoxContainer column = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly Dictionary<string, (Label Away, Button Reset)> heads = new();

    public InspectorPanel(InspectorModel model, Func<TokenSet> tokens, Action<string> refuse)
    {
        Model = model; this.tokens = tokens; this.refuse = refuse; Name = "InspectorPanel";
        HorizontalScrollMode = ScrollMode.Disabled; AddChild(column);
        model.Changed += Refresh; model.Updated += Update;
        Refresh();
    }

    private void Update(InspectField field) { foreach (ValueField f in fields.Where(f => IsInstanceValid(f) && f.Field == field)) f.Refresh(); Heads(); }

    // A section's head counts the numbers away from their defaults and resets them together.
    private void Heads()
    {
        foreach ((string section, (Label away, Button reset)) in heads)
        {
            if (!IsInstanceValid(away)) continue;
            int n = Model.Away(section); away.Text = n == 0 ? "" : $"{n} changed"; away.Visible = reset.Visible = n > 0;
        }
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        SessionWidgets.Clear(column); fields.Clear(); heads.Clear();
        TokenSet t = tokens();
        foreach (string section in InspectorModel.Sections)
        {
            InspectField[] own = Model.Fields.Where(f => f.Section == section).ToArray();
            bool folded = Folded.Contains(section);
            var head = new HBoxContainer(); column.AddChild(head);
            Button fold = SessionWidgets.Tool(folded ? "fold.closed" : "fold.open", folded ? "Show " + section : "Fold " + section, t,
                () => { if (!Folded.Remove(section)) Folded.Add(section); Refresh(); });
            fold.SetMeta("section", section); head.AddChild(fold);
            head.AddChild(ChromeWidgets.Text(section.ToUpperInvariant(), "MicroLabel"));
            string said = section == InspectorModel.View ? ViewFields.Note(Model.Scope) : Notes[section];
            Label note = ChromeWidgets.Text(said, "MicroLabel", true); note.HorizontalAlignment = HorizontalAlignment.Right; head.AddChild(note);
            // The View section's scope switch (revision 6, Q3): Both, Global or Local, when the host's views keep their own values.
            if (section == InspectorModel.View && Model.Scopes.Count > 1)
                foreach (ViewScope scope in Model.Scopes)
                {
                    Button choose = ChromeWidgets.Tool(scope.ToString(), scope == ViewScope.Both ? "Edit both views" : $"Edit the {scope} view only", true);
                    choose.Name = "Scope" + scope; choose.ButtonPressed = Model.Scope == scope; choose.SetMeta("scope", scope.ToString());
                    choose.Pressed += () => { if (!Model.SetScope(scope)) Refresh(); };
                    head.AddChild(choose);
                }
            Label away = ChromeWidgets.Text("", "MicroLabel"); away.Name = "Away"; away.AddThemeColorOverride("font_color", t.C("accent.strong")); head.AddChild(away);
            Button reset = ChromeWidgets.Tool("Reset", $"Reset every {section} field to its default"); reset.Name = "ResetSection";
            reset.Pressed += () => Model.ResetSection(section); head.AddChild(reset); heads[section] = (away, reset);
            if (folded) continue;
            if (own.Length == 0) column.AddChild(ChromeWidgets.Text(section == InspectorModel.Preview ? "  No preview is staged." : "  Nothing selected.", "MicroLabel"));
            foreach (InspectField field in own)
            {
                var value = new ValueField(Model, field, tokens, refuse, true); fields.Add(value); column.AddChild(value);
            }
            column.AddChild(new HSeparator());
        }
        Heads();
    }
}

// The bottom index (ADR-D01.27): Problems with severity filters, merged repeats and Find Last Error; Console;
// Tasks with progress drawn on each item and a cancel control.
public sealed partial class FeedbackPanel : VBoxContainer
{
    public enum Kind { Problems, Console, Tasks }
    public static readonly IReadOnlyDictionary<Severity, (string Icon, string Colour)> Shapes = new Dictionary<Severity, (string, string)>
    {
        [Severity.Error] = ("severity.error", "severity.error"), [Severity.Warning] = ("severity.warning", "severity.warning"), [Severity.Info] = ("severity.info", "severity.info"),
    };
    public FeedbackModel Model { get; }
    public Kind Shows { get; }
    public HBoxContainer Tools { get; } = new();
    public VBoxContainer List { get; } = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    public int? Found { get; private set; }
    // A row was chosen: the host opens its source line and marks its puzzle element.
    public event Action<Problem>? Opened;
    // The console's typed line (ADR-D01.57): Enter sends it to the host, Up and Down step its history.
    public LineEdit Input { get; } = new() { PlaceholderText = "A 600 Cell Script line, then Enter. A line never commits.", Name = "ConsoleInput", KeepEditingOnTextSubmit = true };
    public LineHistory History { get; } = new();
    public event Action<string>? Entered;
    // Tab completes the typed word from what the host offers.
    public Func<string, IReadOnlyList<string>>? Completer { get; set; }
    // K2: copies what a run left, whole: by Copy on the first line of it, or by the key that copies on any. Null: a console without a host.
    public Action<RunLeft>? Copies { get => copies; set { copies = value; Refresh(); } }
    // k2-small: opens the Library's naming question filled with a word that a script gave back.
    public Action<RunLeft>? Saves { get => saves; set { saves = value; Refresh(); } }
    // Q9.4: wrong-name replacement offers ("did you mean ...") for live Problems rows.
    public ProblemFixes Fixes { get; set; } = ProblemFixes.Current;
    private Action<RunLeft>? copies, saves;
    private static readonly IReadOnlyDictionary<ConsoleKind, (string Icon, string Colour)> RowShapes = new Dictionary<ConsoleKind, (string, string)>
    {
        [ConsoleKind.Echo] = ("console.echo", "text.dim"), [ConsoleKind.Typed] = ("console.typed", "accent.strong"), [ConsoleKind.Result] = ("console.result", "severity.ok"),
        [ConsoleKind.Error] = ("severity.error", "severity.error"), [ConsoleKind.Lock] = ("lock", "severity.warning"),
        [ConsoleKind.Notice] = ("severity.info", "severity.info"), [ConsoleKind.Warning] = ("severity.warning", "severity.warning"),
    };
    public void Enter(string line)
    {
        if (string.IsNullOrWhiteSpace(line)) return;
        History.Add(line.Trim()); Input.Text = ""; Safe.Raise(Entered, line.Trim());
    }
    // K2: closes the box with one whole message, as its Back does; null while none is open. Esc in the box's text asks for it.
    private Action? shut;
    public bool CloseWhole() { if (shut == null || !IsVisibleInTree()) return false; shut(); return true; }
    private readonly Func<TokenSet> tokens;
    private readonly HBoxContainer bar = new();
    private readonly ScrollContainer scroll = new() { SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
    // D5 (D03-P-41): a long Problems list builds only its rows in view (FeedbackWindow); the first row built, and a
    // guard against the rebuild's own scroll changes.
    private int windowFirst = -1;
    // K2 gap package 11: the Console's first row, which says how many older lines went, and how many lines were ever logged when it was drawn last.
    private Label? gone;
    private long drawn;
    private bool refreshing;

    public FeedbackPanel(FeedbackModel model, Kind shows, Func<TokenSet> tokens)
    {
        Model = model; Shows = shows; this.tokens = tokens; Name = shows + "Panel";
        AddThemeConstantOverride("separation", 0);
        AddChild(bar);
        AddChild(scroll); scroll.AddChild(List);
        if (shows == Kind.Problems)
            scroll.GetVScrollBar().ValueChanged += _ => { if (!refreshing && scroll.Visible && Window().First != windowFirst && Model.Shown.Count() > FeedbackWindow.Built) Refresh(); };
        if (shows == Kind.Console)
        {
            AddChild(Input); Input.TextSubmitted += Enter;
            Input.GuiInput += e =>
            {
                if (e is InputEventKey { Pressed: true, Keycode: Key.Tab, ShiftPressed: false } && Completer != null)
                {
                    // A line that is whole, or that nothing begins with, lets Tab go on to the next control.
                    if (Input.Text.Length == 0 || Completer(Input.Text) is not { Count: > 0 } found || found[0] == Input.Text) return;
                    Input.Text = found[0]; Input.CaretColumn = Input.Text.Length; Input.AcceptEvent(); return;
                }
                if (e is not InputEventKey { Pressed: true } key || key.Keycode is not (Key.Up or Key.Down)) return;
                Input.Text = History.Step(key.Keycode == Key.Up ? -1 : 1); Input.CaretColumn = Input.Text.Length; Input.AcceptEvent();
            };
        }
        model.Changed += Follow;
        Refresh();
    }

    // K2 gap package 11: a new line of the Console gets its row at the end, and the oldest rows go for it. No other row is drawn again, so a turn costs
    // the same beside a long output as beside none.
    private void Follow()
    {
        long fresh = Model.Logged - drawn;
        // In another solve no older row offers its call any more.
        if (!IsInstanceValid(this) || Shows != Kind.Console || fresh >= Model.Console.Count || Registry != null && Model.Openings != openings) { Refresh(); return; }
        foreach (int at in Enumerable.Range(0, Model.Console.Count).TakeLast((int)fresh)) List.AddChild(Row(at));
        while (List.GetChildCount() > Rows + 1)
        {
            var old = (Control)List.GetChild(1); if (Read) scroll.ScrollVertical -= (int)old.Size.Y;
            List.RemoveChild(old); old.QueueFree();
        }
        if (fresh > 0) Newest();
        if (Registry == null) return;
        // The row that lost its Undo, the one that got it, and the one whose words came after it.
        if (Model.Undoable != undoable) { long before = undoable; undoable = Model.Undoable; Again(before); Again(undoable); }
        if (Model.Reworded != reworded) { reworded = Model.Reworded; Again(Model.Logged); }
    }

    // Q3.4: with the window's rows known the Console is a record in plain words (ConsoleRecord). A press on a row's button is raised here.
    public CommandRegistry? Registry { get => registry; set { registry = value; Refresh(); } }
    private CommandRegistry? registry;
    // By the number of the row's line: RecordActs has the rest.
    public event Action<long>? Repeats, Undoes;
    private readonly HashSet<long> unfolded = new();
    private long undoable;
    private int reworded, openings;
    private int Rows => Registry == null ? Model.Console.Count : Math.Min(Model.Console.Count, ConsoleRecord.Shown);
    private Control Row(int at) => Registry == null || Model.Left(at) != null || ConsoleRows.Read(Model.Console[at]).Kind == ConsoleKind.Result ? ConsoleRow(at) : RecordLine(at, Registry);

    // The row of a line by its number is made again in its place, and the keyboard stays on the button that it was on.
    private void Again(long number)
    {
        int at = (int)(number - Model.Gone) - 1, child = at - (Model.Console.Count - Rows) + 1;
        if (number <= 0 || child < 1 || child >= List.GetChildCount()) return;
        Node old = List.GetChild(child); Control row = Row(at);
        string? held = GetViewport()?.GuiGetFocusOwner() is { } focus && old.IsAncestorOf(focus) ? focus.Name : null;
        List.RemoveChild(old); old.QueueFree(); List.AddChild(row); List.MoveChild(row, child);
        if (held != null) ((row.FindChild(held, true, false) ?? row.FindChild("RecordUnfold", true, false)) as Control)?.GrabFocus();
    }

    private Control RecordLine(int at, CommandRegistry rows)
    {
        TokenSet t = tokens(); long number = Model.Gone + at + 1; string time = Model.Beside(at).Time;
        RecordRow said = ConsoleRecord.Of(Model, at, rows); ConsoleKind kind = ConsoleRows.Read(Model.Console[at]).Kind;
        var box = new VBoxContainer(); box.AddThemeConstantOverride("separation", 0); box.SetMeta("console", (int)kind);
        var line = new HBoxContainer(); box.AddChild(line);
        bool open = unfolded.Contains(number);
        var fold = new OwnedButton("RecordUnfold", open ? "▾" : "▸", open ? "Fold this row" : "Show its .6cs form", true) { Disabled = said.Form == null };
        if (said.Form == null) fold.TooltipText = "It has no .6cs form";
        fold.SetPressedNoSignal(open); fold.Pressed += () => { if (!unfolded.Remove(number)) unfolded.Add(number); Again(number); }; line.AddChild(fold);
        (string icon, string colour) = said.Worked == true ? ("task.ok", "severity.ok") : RowShapes[kind];
        Label shape = ChromeWidgets.Text("", "MicroLabel"); ChromeIcons.Apply(shape, icon, t.Px("icon.small")); shape.AddThemeColorOverride("font_color", t.C(colour));
        shape.TooltipText = said.Worked switch { true => "It worked", false => "It did not work", _ => "News" }; shape.MouseFilter = MouseFilterEnum.Pass; line.AddChild(shape);
        Label when = ChromeWidgets.Text(time, "MicroLabel"); when.AddThemeColorOverride("font_color", t.C("text.dim")); line.AddChild(when);
        Label words = ChromeWidgets.Text(said.What); (words.Name, words.AutowrapMode, words.SizeFlagsHorizontal) = ("RecordWords", TextServer.AutowrapMode.WordSmart, SizeFlags.ExpandFill); line.AddChild(words);
        if (number == Model.Undoable) { var undo = new OwnedButton("RecordUndo", ConsoleRecord.UndoWord, "Take this step back"); undo.Pressed += () => Safe.Raise(Undoes, number); line.AddChild(undo); }
        if (said.Again != null) { var again = new OwnedButton("RecordAgain", ConsoleRecord.AgainWord, "Do this again"); again.Pressed += () => Safe.Raise(Repeats, number); line.AddChild(again); }
        if (open && said.Form is { } form) box.AddChild(new PlainField { Name = "RecordForm", Text = form, Editable = false, TooltipText = form, FocusMode = FocusModeEnum.All, SizeFlagsHorizontal = SizeFlags.ExpandFill });
        return box;
    }

    // Nothing moves under the pointer or under the keyboard: the record goes to its newest row once both are elsewhere.
    private bool Read => Registry != null && IsInsideTree() && (scroll.GetGlobalRect().HasPoint(scroll.GetGlobalMousePosition()) || GetViewport().GuiGetFocusOwner() is { } focus && List.IsAncestorOf(focus));

    // The newest line stays in view, and what went is said.
    private void Newest()
    {
        drawn = Model.Logged; long went = Model.Logged - Rows; gone!.Visible = went > 0; gone.Text = "  Older lines that went: " + went.ToString(System.Globalization.CultureInfo.InvariantCulture);
        if (!Read) Callable.From(() => { if (IsInstanceValid(scroll)) scroll.ScrollVertical = (int)scroll.GetVScrollBar().MaxValue; }).CallDeferred();
    }

    private HBoxContainer ConsoleRow(int at)
    {
        string text = Model.Console[at]; RunLeft? left = copies == null ? null : Model.Left(at); bool leads = Model.Leads(at);
        TokenSet t = tokens();
        // What was typed, what the frame echoed, a result, an error and a refusal each have a shape.
        (ConsoleKind kind, string body) = ConsoleRows.Read(text); (string icon, string colour) = RowShapes[kind];
        var line = new HBoxContainer(); line.SetMeta("console", (int)kind);
        Label shape = ChromeWidgets.Text("", "MicroLabel"); ChromeIcons.Apply(shape, icon, t.Px("icon.small")); shape.AddThemeColorOverride("font_color", t.C(colour));
        shape.TooltipText = kind switch { ConsoleKind.Typed => "typed", ConsoleKind.Result => "result", ConsoleKind.Error => "error", ConsoleKind.Lock => "refused", _ => "done in the window" };
        shape.MouseFilter = MouseFilterEnum.Pass; line.AddChild(shape);
        Label words = left == null ? ChromeWidgets.Text(body, "CodeLabel", true) : ChromeWidgets.Clipped(new RunLine(copies!), body, "CodeLabel"); if (kind is ConsoleKind.Echo) words.AddThemeColorOverride("font_color", t.C("text.dim")); line.AddChild(words);
        if (left == null) return line;
        ((RunLine)words).Holds(left, leads);
        if (leads)
        {
            Button copy = ChromeWidgets.Tool(RunLeft.Word, RunLeft.Help); copy.Name = "CopyResult"; copy.Pressed += () => copies!(left); line.AddChild(copy);
            if (saves != null && left.IsWord)
            {
                Button save = ChromeWidgets.Tool("Save to Library", "Save this word as a macro in the Library"); save.Name = "SaveResult"; save.Pressed += () => saves(left); line.AddChild(save);
            }
        }
        return line;
    }

    public bool FindLastError()
    {
        if (Model.LastError is not { } last) return false;
        Model.Filter(Severity.Error, true); Found = last.Id; Refresh();
        // D5: in a long list the found row may not be built yet; scroll to it, and the window follows. After the next
        // frame's layout, so the scroll is not clamped against the content height before the rebuild.
        if (FeedbackWindow.Offset(Model.Shown.Reverse().Select(p => p.Id).ToList(), last.Id, tokens().Px("row.height")) is int offset && IsInsideTree())
            GetTree().Connect(SceneTree.SignalName.ProcessFrame, Callable.From(() => { if (IsInstanceValid(scroll)) scroll.ScrollVertical = offset; }), (uint)ConnectFlags.OneShot);
        Safe.Raise(Opened, last);
        return true;
    }

    private (int First, int Count, double Above, double Below) Window() =>
        FeedbackWindow.Of(Model.Shown.Count(), tokens().Px("row.height"), scroll.ScrollVertical, scroll.Size.Y);

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        refreshing = true;
        try { Build(); }
        finally { refreshing = false; }
    }

    private void Build()
    {
        ChromeWidgets.Detach(Tools); SessionWidgets.Clear(bar); SessionWidgets.Clear(List);
        TokenSet t = tokens();
        if (Shows == Kind.Problems)
        {
            foreach (Severity severity in Enum.GetValues<Severity>())
            {
                (string icon, string colour) = Shapes[severity];
                Button filter = ChromeWidgets.Tool("", $"Show {severity.ToString().ToLowerInvariant()} rows ({Model.Count(severity)})", true); ChromeIcons.Named(filter, icon, t, t.Px("icon.small"), icon, severity switch { Severity.Error => "Errors", Severity.Warning => "Warnings", _ => "Notes" });
                filter.AddThemeColorOverride("font_color", t.C(colour)); filter.AddThemeColorOverride("font_pressed_color", t.C(colour));
                filter.SetPressedNoSignal(!Model.Hidden.Contains(severity)); filter.SetMeta("severity", (int)severity);
                filter.Toggled += on => { t.ButtonNames.Use(icon); Model.Filter(severity, on); };
                bar.AddChild(filter); bar.AddChild(ChromeWidgets.Text(Model.Count(severity).ToString(), "MicroLabel"));
            }
            bar.AddChild(new VSeparator());
            Button last = SessionWidgets.Named("problems.last", "Last error", "Find the last error", t, () => FindLastError()); last.Name = "FindLastError"; last.Disabled = Model.LastError == null; bar.AddChild(last);
            // Outside the virtual rows so reading a whole message never changes their offsets.
            var detail = new ReadText
            {
                Name = "WholeProblem", Editable = false, Visible = false, WrapMode = TextEdit.LineWrappingMode.Boundary,
                SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill, Escaped = () => CloseWhole(),
            };
            if (GetNodeOrNull<ReadText>("WholeProblem") is { } previous) { RemoveChild(previous); previous.QueueFree(); }
            AddChild(detail);
            var back = ChromeWidgets.Tool("Back", "Back to Problems"); back.FocusMode = FocusModeEnum.All;
            back.Visible = false; bar.AddChild(back); bar.MoveChild(back, 0); scroll.Visible = true; shut = null;
            back.Pressed += () => CloseWhole();
            Problem[] shown = Model.Shown.Reverse().ToArray();
            var (first, count, above, below) = Window();
            bool windowed = shown.Length > FeedbackWindow.Built;
            windowFirst = first;
            float rowHeight = t.Px("row.height");
            if (above > 0) List.AddChild(new Control { Name = "ProblemsAbove", CustomMinimumSize = new Vector2(0, (float)above), MouseFilter = MouseFilterEnum.Ignore });
            foreach (Problem p in shown.Skip(first).Take(count))
            {
                var row = new PanelContainer { ThemeTypeVariation = p.Id == Found ? "RowSelected" : "Row", MouseFilter = MouseFilterEnum.Stop };
                if (windowed) { row.CustomMinimumSize = new Vector2(0, rowHeight); row.ClipContents = true; }
                row.SetMeta("problem", p.Id);
                ProblemFix? fix = Fixes.For(p);
                var line = new HBoxContainer();
                void AddOffers(Container target)
                {
                    target.AddChild(ChromeWidgets.Text("did you mean", "MicroLabel"));
                    foreach (string name in fix!.Candidates.Take(NameSuggestions.MaxOffers))
                    {
                        string pick = name; Button offerBtn = ChromeWidgets.Tool(pick, $"Replace `{fix.Wrong}` with `{pick}`");
                        offerBtn.Name = "Offer_" + pick; offerBtn.FocusMode = FocusModeEnum.All; offerBtn.Pressed += () => fix.Apply?.Invoke(pick); target.AddChild(offerBtn);
                    }
                }
                if (fix is { Candidates.Count: > 0 } && !windowed) { var stack = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; var offer = new HFlowContainer { Name = "DidYouMean" }; stack.AddChild(line); AddOffers(offer); stack.AddChild(offer); row.AddChild(stack); }
                else row.AddChild(line);
                (string icon, string colour) = Shapes[p.Severity];
                // K2 gap package 11: a row of a text that changed since is dim, in the words of its check (DocumentSet.Rows).
                bool dim = p.At is { Dim: true }; if (dim) colour = "text.dim";
                Label shape = ChromeWidgets.Text("", "MicroLabel"); ChromeIcons.Apply(shape, icon, t.Px("icon.small")); shape.AddThemeColorOverride("font_color", t.C(colour)); line.AddChild(shape);
                Label words = ChromeWidgets.Text(p.Text, "", true); if (dim) words.AddThemeColorOverride("font_color", t.C(colour)); if (p.At?.Code is { } code) words.TooltipText = $"{p.Text}\n{code}"; line.AddChild(words);
                if (fix is { Candidates.Count: > 0 } && windowed) AddOffers(line);
                if (p.Count > 1) line.AddChild(SessionWidgets.Chip("×" + p.Count, t.C("text.dim"), $"Reported {p.Count} times"));
                if (p.Element != null) line.AddChild(SessionWidgets.Chip(p.Element, t.C(colour), "The puzzle element this is about"));
                Button all = ChromeWidgets.Tool("Show all", "Read or copy the whole message");
                all.FocusMode = FocusModeEnum.All;
                all.Pressed += () =>
                {
                    detail.Text = TextWords.Place(p) + "\n" + p.Text + (p.At?.Code is { } source ? "\n" + source : "");
                    detail.Visible = back.Visible = true; scroll.Visible = false;
                    detail.GrabFocus();
                    shut = () =>
                    {
                        // The keyboard goes back to the row that it came from.
                        bool had = detail.HasFocus() || back.HasFocus();
                        detail.Visible = back.Visible = false; scroll.Visible = true; shut = null;
                        if (had && IsInstanceValid(all) && all.IsVisibleInTree()) all.GrabFocus();
                    };
                };
                line.AddChild(all);
                Label place = ChromeWidgets.Text(TextWords.Place(p), "CodeLabel");
                place.ClipText = true; place.TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis;
                place.TooltipText = place.Text; place.MouseFilter = MouseFilterEnum.Pass; place.HorizontalAlignment = HorizontalAlignment.Right;
                // A clipped label has no width of its own: the place gets its part of the row.
                place.SizeFlagsHorizontal = SizeFlags.ExpandFill; place.SizeFlagsStretchRatio = 0.4f;
                line.AddChild(place);
                row.GuiInput += input => { if (input is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) { Found = p.Id; Refresh(); Safe.Raise(Opened, p); } };
                List.AddChild(row);
            }
            if (below > 0) List.AddChild(new Control { Name = "ProblemsBelow", CustomMinimumSize = new Vector2(0, (float)below), MouseFilter = MouseFilterEnum.Ignore });
            if (!Model.Shown.Any()) List.AddChild(ChromeWidgets.Text(Model.Problems.Count == 0 ? "  No problems." : "  Every row is filtered out.", "MicroLabel"));
        }
        else if (Shows == Kind.Console)
        {
            List.AddChild(gone = ChromeWidgets.Text("", "MicroLabel"));
            (undoable, reworded, openings) = (Model.Undoable, Model.Reworded, Model.Openings);
            for (int at = Model.Console.Count - Rows; at < Model.Console.Count; at++) List.AddChild(Row(at));
            if (Model.Console.Count == 0) List.AddChild(ChromeWidgets.Text("  The console is empty.", "MicroLabel"));
            Newest();
        }
        else
        {
            foreach (TaskItem task in Model.Tasks.Reverse())
            {
                var line = new HBoxContainer(); line.SetMeta("task", task.Id); List.AddChild(line);
                (string icon, string colour) = task.State switch
                {
                    TaskState.Running => ("task.running", "state.pending"), TaskState.Ok => ("task.ok", "severity.ok"),
                    TaskState.Failed => ("severity.error", "severity.error"), _ => ("task.cancelled", "text.dim"),
                };
                Label shape = ChromeWidgets.Text("", "MicroLabel"); ChromeIcons.Apply(shape, icon, t.Px("icon.small")); shape.AddThemeColorOverride("font_color", t.C(colour));
                shape.TooltipText = task.State.ToString().ToLowerInvariant(); shape.MouseFilter = MouseFilterEnum.Pass; line.AddChild(shape);
                line.AddChild(ChromeWidgets.Text(task.Name, "", true));
                line.AddChild(new ProgressBar { MinValue = 0, MaxValue = 1, Value = task.Progress, ShowPercentage = false, SizeFlagsVertical = SizeFlags.ShrinkCenter,
                    CustomMinimumSize = new Vector2(t.Px("dock.width") * .5f, t.Px("slider.height")) });
                // ADR-D03 A11 (ADR-D03.53): the job a first Esc armed says so on its row; the word stands in for the ring
                // until the panel states draw it.
                bool armed = task.State == TaskState.Running && Model.Armed == task.Id;
                Label state = ChromeWidgets.Text(armed ? EscArm.Word : task.State == TaskState.Running ? $"{task.Progress * 100:0}%" : task.State.ToString().ToLowerInvariant(), "MicroLabel");
                if (armed) { state.Name = "TaskArmed"; state.AddThemeColorOverride("font_color", t.C("severity.warning")); }
                line.AddChild(state);
                if (task.State == TaskState.Running) line.AddChild(SessionWidgets.Named("task.cancel", "Cancel", Model.ArmsFirst ? EscArm.CancelTip : "Cancel this task (Esc cancels the latest)", t, () => Model.Cancel(task.Id)));
                // ADR-D03 D7 (ADR-D03.54): a stopped job offers Rerun where its host can run it again. The glyph is the
                // restart glyph until the art line draws the row's own.
                if (Model.CanRerun(task))
                {
                    Button again = SessionWidgets.Tool("scripts.restart", FeedbackModel.RerunTip, t, () => Model.Rerun(task.Id), FeedbackModel.RerunWord);
                    again.Name = "TaskRerun"; line.AddChild(again);
                }
            }
            if (Model.Tasks.Count == 0) List.AddChild(ChromeWidgets.Text("  No task has run.", "MicroLabel"));
        }
        bar.AddChild(new Control { SizeFlagsHorizontal = SizeFlags.ExpandFill }); bar.AddChild(Tools);
    }
}
