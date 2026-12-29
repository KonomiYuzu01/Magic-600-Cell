using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The draft line (ADR-D01.66): the route switch on the left cap, the three phases with the active one marked, the
// Goal slot with its own result, the check-mode chip on the right cap and the settling lamp. It draws no commit
// control: those are the host's, on the commit bar under it. The sample's draft is one line over that bar; the draft of a live
// solve stands in the column of the steps (Column), and both are drawn from the source that they give (IDraftSource).
public sealed partial class DraftLine : PanelContainer
{
    private readonly IDraftSource source;
    // The demo's draft. A live solve has none, and nothing below that asks for it runs there.
    public OperationDraft Draft => source.Sample!;
    private readonly Func<TokenSet> tokens; private readonly HBoxContainer row = new(); private double settleUntil; private Control? lamp;
    public event Action<string, string?>? Command;
    public Button RouteDraft { get; private set; } = null!;
    public Button RouteDirect { get; private set; } = null!;
    public Button GoalSlot { get; private set; } = null!;
    public Button CheckChip { get; private set; } = null!;
    public Button Preview { get; private set; } = null!;
    public bool Settling => Time.GetTicksMsec() / 1000.0 < settleUntil;
    public string PhaseText(int phase) => Draft.Twists(phase).Count == 0 ? "empty" : string.Join("; ", Draft.Twists(phase).Select(CapNaming.Beside));

    public DraftLine(OperationDraft draft, Func<TokenSet> tokens) : this(new SampleDraft(draft), tokens) { }

    public DraftLine(IDraftSource source, Func<TokenSet> tokens)
    {
        this.source = source; this.tokens = tokens; Name = "DraftLine";
        if (source.Sample != null) { ThemeTypeVariation = "BarBottom"; AddChild(row); } else Column();
        source.Changed += () => { if (IsInstanceValid(this)) Refresh(); };
        Refresh();
    }

    // The settle interval after a change of the draft: the lamp is lit while it runs.
    public void Settle(double seconds) { settleUntil = Time.GetTicksMsec() / 1000.0 + seconds; lamp?.QueueRedraw(); SetProcess(true); }
    public override void _Process(double delta) { if (!Settling) { SetProcess(false); lamp?.QueueRedraw(); } }

    public void Refresh()
    {
        TokenSet t = tokens();
        if (source.Sample == null) { Follow(t); return; }
        foreach (Node child in row.GetChildren()) { row.RemoveChild(child); child.QueueFree(); }
        CustomMinimumSize = new Vector2(0, t.Px("bar.height")); row.AddThemeConstantOverride("separation", t.Px("space.2"));
        bool draft = Draft.Route == InputRoute.Draft;
        Button Route(string word, bool on, string tip)
        {
            var b = new Button { ToggleMode = true, ButtonPressed = on, ThemeTypeVariation = "ToolButton", TooltipText = tip, FocusMode = FocusModeEnum.None, Name = "Route" + word };
            ChromeIcons.Apply(b, "input.destination.set", t, t.Px("icon.small"), word == "Draft" ? "draft" : "sample_live");
            b.AddThemeColorOverride("font_color", t.C(on ? (word == "Draft" ? "mark.route.draft" : "mark.route.direct") : "text.dim"));
            b.AddThemeColorOverride("font_pressed_color", t.C(word == "Draft" ? "mark.route.draft" : "mark.route.direct"));
            b.Pressed += () => Safe.Raise(Command, "input.destination.set", word == "Draft" ? "draft" : "live"); row.AddChild(b); return b;
        }
        row.AddChild(new Control { CustomMinimumSize = new Vector2(t.Px("space.2"), 0) });
        var mark = new Control { CustomMinimumSize = new Vector2(t.Px("icon.small"), 0), TooltipText = "The route mark: the grip marker in Local has the same pattern" };
        mark.Draw += () => RouteMark.Draw(mark, new Rect2(Vector2.Zero, mark.Size).Grow(-3), draft, t.C(draft ? "mark.route.draft" : "mark.route.direct"));
        row.AddChild(mark);
        RouteDraft = Route("Draft", draft, "Draft: grip and twist keys append to the active phase and the preview rebuilds");
        RouteDirect = Route("Direct", !draft, "Direct: a twist is one complete operation");
        row.AddChild(new VSeparator());
        for (int i = 0; i < OperationDraft.Phases.Count; i++)
        {
            int phase = i; string name = OperationDraft.Phases[i]; bool active = draft && Draft.Active == i;
            var cell = new Button { Name = "Phase" + name, ThemeTypeVariation = "ToolButton", ToggleMode = true, ButtonPressed = active, ClipText = true, Alignment = HorizontalAlignment.Left, FocusMode = FocusModeEnum.None,
                SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsStretchRatio = i == 1 ? 1.4f : 1, Disabled = !draft,
                Text = (active ? "\u25b8 " : "") + name + (draft ? "  " + PhaseText(i) : ""), TooltipText = draft ? $"{name}: {PhaseText(i)}. Click to make it the active phase." : "Direct: twists do not join a phase" };
            cell.AddThemeColorOverride("font_color", t.C("draft.phase." + name.ToLowerInvariant())); cell.AddThemeColorOverride("font_pressed_color", t.C("accent.strong"));
            cell.Pressed += () => Safe.Raise(Command, "operation.phase.select", name);
            row.AddChild(cell);
        }
        row.AddChild(new VSeparator());
        // The Goal has its own slot and its own result, apart from the commit status.
        GoalResult goal = Draft.GoalResult; string result = goal.ToString().ToLowerInvariant();
        GoalSlot = new Button { Name = "GoalSlot", ThemeTypeVariation = "ToolButton", FocusMode = FocusModeEnum.None,
            Text = Draft.Goal == null ? "Goal: unset" : $"Goal: {Draft.Goal} \u00b7 {result}",
            TooltipText = "The Goal is a predicate you declare. Its result is its own and never gates a commit. Here the result is demo data." };
        GoalSlot.AddThemeColorOverride("font_color", t.C("commit.goal." + result)); GoalSlot.Pressed += () => Safe.Raise(Command, "intent.set", null); row.AddChild(GoalSlot);
        CheckResult check = Draft.Checked; string mode = Draft.Mode.ToString(), said = check.ToString().ToLowerInvariant();
        CheckChip = new Button { Name = "CheckChip", ThemeTypeVariation = "ToolButton", FocusMode = FocusModeEnum.None, Text = $"{mode} \u00b7 {said}",
            TooltipText = $"Check mode. Net: {Draft.Result(CheckMode.Net).ToString().ToLowerInvariant()}. Strict: {Draft.Result(CheckMode.Strict).ToString().ToLowerInvariant()}. A word can pass Net and fail Strict. Click to change the mode. Demo data." };
        CheckChip.AddThemeColorOverride("font_color", t.C(check == CheckResult.Failed ? "state.invalid" : check == CheckResult.Unchecked ? "text.dim" : "chip.check_mode." + mode.ToLowerInvariant()));
        // The chip sets the policy through the command table's row (protection.policy.set), like a key would.
        CheckChip.Pressed += () => Safe.Raise(Command, "protection.policy.set", Draft.Mode == CheckMode.Net ? "strict" : "net"); row.AddChild(CheckChip);
        lamp = SessionWidgets.SettlingLamp(tokens, () => Settling, "Settling lamp: lit while the settle interval runs after a change");
        row.AddChild(lamp); row.AddChild(new Control { CustomMinimumSize = new Vector2(t.Px("space.2"), 0) });
    }

    // ----- the draft of a live solve, in a column -----

    // The controls of one phase. They are made once: what the host answers late never takes a field away from under the hand.
    // The macro of a record, for its tile beside its name.
    public Func<string, SolveMacro?>? MacroOf { get; set; }
    private sealed record PhaseBox(string Name, Button Head, HBoxContainer Tiles, Label Holds, HBoxContainer Tools, HBoxContainer Entry, LineEdit Field, Button Drop, Label Refused);
    private readonly VBoxContainer column = new();
    private readonly List<PhaseBox> boxes = new();
    private readonly HBoxContainer offer = new();
    private Label note = null!, offered = null!, undo = null!;
    private Button yes = null!, no = null!;
    private readonly List<(Button Button, string Row, string? Place)> icons = new();
    private DraftOffer? asks;
    private TokenSet? dressed;

    private void Send(string command, string? argument) => Safe.Raise(Command, command, argument);

    private static Label Words(string style)
    {
        Label words = ChromeWidgets.Text("", style); words.AutowrapMode = TextServer.AutowrapMode.WordSmart; words.CustomMinimumSize = new Vector2(1, 0);
        return words;
    }

    private Button Icon(string command, string name, string tip, string? argument, string? place = null)
    {
        Button button = SessionWidgets.RowTool(command, tip, tokens(), Send, argument, place); button.Name = name;
        icons.Add((button, command, place)); return button;
    }

    private void Column()
    {
        AddChild(column);
        var head = new HBoxContainer { Name = "DraftRoute" }; column.AddChild(head);
        Button Way(string name, string argument, string tip)
        {
            Button way = SessionWidgets.RowTool(SolveDraft.RouteRow, tip, tokens(), Send, argument, argument, variation: "TabButton", toggle: true); way.Name = "Route" + name; head.AddChild(way); return way;
        }
        RouteDirect = Way("Live", "live", "Turns go to the puzzle"); RouteDraft = Way("Draft", "draft", "Turns go to the active phase, and the puzzle stays");
        // How the phases stand has its place in this line, so that the rows below never jump for a frame.
        note = ChromeWidgets.Text("", "DimLabel", true); note.SizeFlagsHorizontal = SizeFlags.ExpandFill; note.MouseFilter = MouseFilterEnum.Stop; head.AddChild(note);
        CheckChip = ChromeWidgets.Tool("", ""); CheckChip.Name = "CheckChip"; CheckChip.Pressed += () => Send(SolveDraft.PolicyRow, null); head.AddChild(CheckChip);
        column.AddChild(offer); offered = Words("AccentLabel"); offered.SizeFlagsHorizontal = SizeFlags.ExpandFill; offer.AddChild(offered);
        yes = ChromeWidgets.Tool("", ""); yes.Name = "DraftYes"; yes.Pressed += () => Send(asks!.Row, asks.Argument); offer.AddChild(yes);
        no = ChromeWidgets.Tool("", ""); no.Name = "DraftNo"; no.Pressed += () => Send(asks!.Row, asks.NoArgument); offer.AddChild(no);
        foreach (string name in SolveDraft.Names) boxes.Add(Box(name));
        Preview = ChromeWidgets.Tool("", ""); ChromeIcons.Apply(Preview, SolveDraft.PreviewRow, tokens(), tokens().Px("icon.small"), "draft"); Preview.Name = "DraftPreview"; Preview.Pressed += () => Send(SolveDraft.PreviewRow, null); column.AddChild(Preview);
        undo = Words("MicroLabel"); undo.Name = "DraftUndo"; column.AddChild(undo);
    }

    private PhaseBox Box(string name)
    {
        var top = new HBoxContainer { Name = "Phase" + name }; column.AddChild(top);
        Button head = ChromeWidgets.Tool(name, "", true, "TabButton"); head.Name = "Choose"; head.Alignment = HorizontalAlignment.Left; head.SizeFlagsHorizontal = SizeFlags.ExpandFill; head.ClipText = true;
        head.Pressed += () => Send(SolveDraft.PhaseRow, SolveDraft.Opens + name); top.AddChild(head);
        if (name == "Cleanup") top.AddChild(Icon(SolveDraft.CleanupRow, "FromPrepare", "Fill Cleanup with Prepare undone", null));
        var tools = new HBoxContainer { Name = "Tools" }; top.AddChild(tools);
        tools.AddChild(Icon(SolveDraft.SaveRow, "Save", $"Save {name} as a macro", SolveDraft.Draws + name));
        tools.AddChild(Icon(SolveDraft.EditRow, "Empty", $"Empty {name}", SolveDraft.Clears + name));
        var held = new HBoxContainer { Name = "Holds" }; column.AddChild(held); var tiles = new HBoxContainer(); held.AddChild(tiles);
        Label holds = Words("MicroLabel"); holds.SizeFlagsHorizontal = SizeFlags.ExpandFill; held.AddChild(holds);
        var entry = new HBoxContainer { Name = "Entry" }; column.AddChild(entry);
        var field = new LineEdit { Name = "Word" + name, PlaceholderText = "word[+1, -12]", SizeFlagsHorizontal = SizeFlags.ExpandFill, TooltipText = $"Enter replaces {name}; with Shift it previews too" }; entry.AddChild(field);
        field.TextChanged += text => source.Type(name, text);
        // A word is digits, signs and plain letters. An input method, as for Chinese, would hold the letters back and take the minus signs, so
        // it is off here. The engine switches it on at each drawing of an edited field, before this signal, and when the mouse button goes up.
        field.Draw += () => { if (field.IsEditing()) field.GetWindow().SetImeActive(false); };
        field.GuiInput += e => { if (e is InputEventMouseButton) field.QueueRedraw(); };
        // With Shift the draft is previewed as soon as the word is in it.
        field.GuiInput += e => NameFieldKeys.SubmitLater(field, e, _ => Send(e is InputEventKey { ShiftPressed: true } ? SolveDraft.PreviewRow : SolveDraft.EditRow, SolveDraft.Enters + name));
        // Every key of a text but the two that leave the field is the field's. One that it does not use would go on to the window's rows,
        // and Ctrl+Z to the puzzle: so does each key where it only shows the beginning of a long word, or is not edited after Esc.
        field.GuiInput += e =>
        {
            if (e is not InputEventKey { Pressed: true, Keycode: not (Key.Tab or Key.Escape) } key) return;
            if (!field.Editable) { if (KeyMapModel.FieldKeeps(Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode)))) field.AcceptEvent(); }
            else if (!field.IsEditing()) field.Edit();
        };
        entry.AddChild(Icon(SolveDraft.EditRow, "Write", $"Write this word into {name}", SolveDraft.Enters + name, "write"));
        Button drop = Icon(SolveDraft.EditRow, "Drop", "Throw the typed word away", SolveDraft.Drops + name); entry.AddChild(drop);
        Label refused = Words("AccentLabel"); column.AddChild(refused);
        return new(name, head, tiles, holds, tools, entry, field, drop, refused);
    }

    // The key of the preview is no key while a text has the focus: a phase's own field asks for its preview itself.
    public static bool InText(ChromeFrame frame, string key) => frame.GetViewport()?.GuiGetFocusOwner() is LineEdit or TextEdit
        && frame.Keys?.Resolve(key, frame.KeyContexts()) is { Command: SolveDraft.PreviewRow, Argument: null, Context: Keymap.Global };

    // The field of the phase that a key or a press opened takes the next keys. One that is not in sight takes none.
    public void FocusField(string? phase = null) { foreach (PhaseBox box in boxes) if ((phase ?? box.Name) == box.Name && box.Entry.IsVisibleInTree()) box.Field.GrabFocus(); }

    private static void Tell(Label label, string? text) { label.Visible = text is { Length: > 0 }; label.Text = text ?? ""; }

    private void Follow(TokenSet t)
    {
        if (source.View is not { } now) return;
        if (!ReferenceEquals(t, dressed)) { dressed = t; column.AddThemeConstantOverride("separation", t.Px("space.1")); foreach ((Button button, string row, string? place) in icons) ChromeIcons.Apply(button, row, t, t.Px("icon.small"), place); }
        bool on = now.Off == null;
        RouteDraft.SetPressedNoSignal(now.Drafts == true); RouteDirect.SetPressedNoSignal(now.Drafts == false); RouteDraft.Disabled = RouteDirect.Disabled = !on || now.Drafts == null;
        RouteDraft.AddThemeColorOverride("font_pressed_color", t.C("mark.route.draft")); RouteDirect.AddThemeColorOverride("font_pressed_color", t.C("mark.route.direct"));
        CheckChip.Visible = now.Check != null;
        if (now.Check is { } check)
        {
            (CheckChip.Text, CheckChip.TooltipText) = (CheckChipWords.Text(check), CheckChipWords.Tip(check) + " Press to change the mode.");
            CheckChip.AddThemeColorOverride("font_color", t.C(CheckChipWords.Colour(check)));
        }
        note.Text = note.TooltipText = now.Off ?? now.Note ?? ""; Tell(undo, now.Undo);
        foreach ((Button button, _, _) in icons) button.Disabled = !on;
        (Preview.Disabled, Preview.TooltipText) = (now.NoPreview != null, now.NoPreview ?? "Preview the three phases; nothing is committed");
        (asks, offer.Visible) = (now.Offer, now.Offer != null); offered.Text = asks?.Words ?? ""; yes.Text = asks?.Yes ?? ""; no.Text = asks?.No ?? ""; no.Visible = asks?.No != null;
        foreach ((PhaseBox box, DraftPhaseView phase) in boxes.Zip(now.Phases))
        {
            box.Head.Text = (phase.Active ? "\u25b8 " : "") + phase.Name + (phase.Counts.Length > 0 ? "  " + phase.Counts : "") + (phase.Typed ? "  \u00b7 not entered" : "");
            box.Head.TooltipText = phase.Open ? "Press: close the field" : $"Press: work in {phase.Name}"; box.Head.Disabled = !on; box.Head.SetPressedNoSignal(phase.Active);
            box.Head.AddThemeColorOverride("font_color", t.C("draft.phase." + phase.Name.ToLowerInvariant())); box.Head.AddThemeColorOverride("font_pressed_color", t.C("accent.strong"));
            SessionWidgets.Clear(box.Tiles); MacroTile.Before(box.Tiles, phase.Macros, MacroOf, t);
            Tell(box.Holds, phase.Holds); Tell(box.Refused, on ? phase.Refusal : null); box.Tools.Visible = on && phase.Filled; box.Entry.Visible = phase.Open; box.Drop.Visible = phase.Typed;
            (string text, bool whole) = source.Field(phase.Name);
            // The text is set only where it is another one: the caret stays while the solver types.
            if (box.Field.Text != text) box.Field.Text = text;
            box.Field.Editable = whole;
        }
        // After Use the filled phase and Preview would stand below the edge of a low window.
        if (source.Filled()) InSight.Bring(this, boxes[^1].Head, Preview);
    }
}

// ADR-D03.32 (B12): the one commit bar. With OneLine on, the Draft line and the host's commit bar stand on one line and
// fold into two lines at the compact density (CommitLines). A host turns OneLine on; off, the Draft line stands over
// the commit bar, as ADR-D01.66 built it.
public sealed partial class CommitLine : BoxContainer
{
    private readonly Func<TokenSet> tokens;
    private bool oneLine;
    public bool OneLine { get => oneLine; set { oneLine = value; Arrange(); } }
    public int Lines => OneLine ? CommitLines.Of(tokens().Density) : 2;

    public CommitLine(Control draftLine, Control commitBar, Func<TokenSet> tokens)
    {
        this.tokens = tokens; Name = "DraftAndCommit"; AddThemeConstantOverride("separation", 0);
        // On one line each half takes half of the width; stacked, each takes the whole width as before.
        draftLine.SizeFlagsHorizontal = SizeFlags.ExpandFill; commitBar.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        AddChild(draftLine); AddChild(commitBar); Arrange();
    }

    // Follows the density; the host calls it when the tokens change.
    public void Arrange()
    {
        if (!IsInstanceValid(this)) return;
        Vertical = Lines == 2;
    }
}

// The route mark, one drawing for the draft line's cap and the grip marker: broken for Draft, whole for Direct.
public static class RouteMark
{
    public static void Draw(CanvasItem on, Rect2 box, bool draft, Color colour, float width = 1.5f)
    {
        Vector2 a = box.Position, b = new(box.End.X, box.Position.Y), c = box.End, d = new(box.Position.X, box.End.Y);
        foreach ((Vector2 from, Vector2 to) in new[] { (a, b), (b, c), (c, d), (d, a) })
            if (draft) on.DrawDashedLine(from, to, colour, width, Math.Max(2, box.Size.X / 5)); else on.DrawLine(from, to, colour, width, true);
    }
}
