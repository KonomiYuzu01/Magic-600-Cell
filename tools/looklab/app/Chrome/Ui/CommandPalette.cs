using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// An overlay inside the window: a dimmed ground that closes it and one panel near the top. Floating tool
// windows are not part of the frame (ADR-D01.37), so the palette and the shortcut sheet are drawn in the window.
public abstract partial class ChromeOverlay : Control
{
    protected PanelContainer Panel { get; } = new() { ThemeTypeVariation = "OverlayBox" };
    protected Func<TokenSet> Tokens { get; }
    public bool IsOpen => Visible;
    // K2 P2: whether the pointer is this overlay's there: everywhere, or on its panel alone while it is docked in the frame.
    public bool Covers(Vector2 at) => IsOpen && (MouseFilter != MouseFilterEnum.Ignore || Panel.GetGlobalRect().HasPoint(at));
    public MotionTable? Motions { get; set; }
    public event Action? Closed;
    // K2 P4-02: raised as it opens.
    public event Action? Opening;
    private Tween? fade;

    protected ChromeOverlay(Func<TokenSet> tokens, float widthShare, float top)
    {
        Tokens = tokens; Visible = false; SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); MouseFilter = MouseFilterEnum.Stop;
        this.widthShare = widthShare; this.top = top;
        ground = new ColorRect { Color = tokens().C("text", .3f), MouseFilter = MouseFilterEnum.Stop }; AddChild(ground);
        ground.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        ground.GuiInput += e => { if (e is InputEventMouseButton { Pressed: true }) Close(); };
        AddChild(Panel);
        Panel.AnchorLeft = (1 - widthShare) / 2; Panel.AnchorRight = 1 - (1 - widthShare) / 2; Panel.AnchorTop = top; Panel.AnchorBottom = top;
        Panel.GrowVertical = GrowDirection.End;
    }

    private readonly ColorRect ground; private readonly float widthShare, top;

    protected static bool CanAnswer(Container row) => row.IsVisibleInTree() && row.HasMeta("drawn");

    // Only the body gives way. The answer row keeps its natural height and stays in the Tab order.
    // Replacing the body retires its sizing callbacks as well as its buttons.
    protected void Sheet(VBoxContainer body, Container? answers = null)
    {
        Panel.SetAnchorsAndOffsetsPreset(LayoutPreset.TopLeft);
        var stack = new VBoxContainer();
        var scroll = new ScrollContainer { FollowFocus = true, SizeFlagsVertical = SizeFlags.ExpandFill };
        body.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        scroll.AddChild(body);
        stack.AddChild(scroll);
        if (answers != null)
        {
            foreach (var button in answers.GetChildren().OfType<Button>()) button.FocusMode = FocusModeEnum.All;
            answers.Draw += () => answers.SetMeta("drawn", true);
            stack.AddChild(answers);
        }
        Panel.AddChild(stack);
        void Place()
        {
            if (!IsOpen || !stack.IsInsideTree()) return;
            Vector2 least = Panel.GetCombinedMinimumSize(), content = body.GetCombinedMinimumSize();
            var (y, height) = FrameFit.Sheet((int)Size.Y, (int)Math.Ceiling(least.Y + content.Y), top);
            float pad = Panel.GetThemeStylebox("panel").GetMinimumSize().X + scroll.GetVScrollBar().GetCombinedMinimumSize().X;
            float width = Math.Max(Size.X * widthShare, Math.Max(15 * Tokens().Px("row.height"), content.X + pad));
            Panel.Size = new Vector2(Math.Min(Size.X, width), height);
            Panel.Position = new Vector2(Math.Max(0, (Size.X - Panel.Size.X) / 2), y);
        }
        body.MinimumSizeChanged += Place;
        stack.MinimumSizeChanged += Place;
        Resized += Place;
        Opening += Place;
        stack.TreeExiting += () => { Resized -= Place; Opening -= Place; };
        Place();
    }

    // ADR-D03 D6 (ADR-D03.36): an overlay may open in a place of the frame instead of over it. With a rectangle (in this
    // overlay's own coordinates) the panel takes its width and grows upward from its bottom edge, the dimming ground is
    // not drawn and the pointer reaches the frame around the panel. With none the overlay is as it was built.
    protected void Dock(Rect2? at)
    {
        ground.Visible = at == null; MouseFilter = at == null ? MouseFilterEnum.Stop : MouseFilterEnum.Ignore;
        if (at is { } place)
        {
            Panel.AnchorLeft = 0; Panel.AnchorRight = 0; Panel.AnchorTop = 0; Panel.AnchorBottom = 0;
            Panel.OffsetLeft = place.Position.X; Panel.OffsetRight = place.End.X; Panel.OffsetTop = place.End.Y; Panel.OffsetBottom = place.End.Y;
            Panel.GrowVertical = GrowDirection.Begin;
        }
        else
        {
            Panel.AnchorLeft = (1 - widthShare) / 2; Panel.AnchorRight = 1 - (1 - widthShare) / 2; Panel.AnchorTop = top; Panel.AnchorBottom = top;
            Panel.OffsetLeft = 0; Panel.OffsetRight = 0; Panel.OffsetTop = 0; Panel.OffsetBottom = 0;
            Panel.GrowVertical = GrowDirection.End;
        }
    }

    // One overlay at a time: opening one closes the others.
    public virtual void Open()
    {
        bool opening = !Visible;
        if (GetParent() is { } parent) foreach (ChromeOverlay other in parent.GetChildren().OfType<ChromeOverlay>()) if (other != this) other.Close();
        Visible = true; MoveToFront();
        FinishOpen(opening, false);
    }
    public virtual void Open(bool byKeyboard)
    {
        bool opening = !Visible;
        if (GetParent() is { } parent) foreach (ChromeOverlay other in parent.GetChildren().OfType<ChromeOverlay>()) if (other != this) other.Close();
        Visible = true; MoveToFront();
        FinishOpen(opening, byKeyboard);
    }
    private void FinishOpen(bool opening, bool byKeyboard)
    {
        if (opening) TipWatch.Open(this);
        if (opening) Safe.Raise(Opening);
        if (!opening || !IsInsideTree()) return;
        TokenSet t = Tokens();
        (double seconds, double[] curve) = Motions?.Resolve(MotionUses.DockOpen, t.System, t.ReducedMotion, byKeyboard)
            ?? (t.ReducedMotion || byKeyboard ? 0 : t.Duration("fast") / 1000, t.System.Curves["linear"]);
        if (seconds <= 0) return;
        Modulate = Modulate with { A = 0 };
        fade = CreateTween();
        fade.TweenMethod(Callable.From<float>(phase =>
            Modulate = Modulate with { A = phase >= 1 ? 1 : (float)MotionTable.Ease(curve, phase) }), 0f, 1f, seconds);
    }
    internal void FinishOpening() { fade?.Kill(); fade = null; Modulate = Modulate with { A = 1 }; }
    // K2 P4-02: what an open menu shows is from now on what stands after an act of its own, so its next press is for that.
    protected void SeeAgain() => Safe.Raise(Opening);
    // A key pressed while the overlay is open and no text field holds the focus; true when the overlay used it.
    public virtual bool Key(string key) => false;
    public void Close()
    {
        if (!Visible) return;
        FinishOpening(); Visible = false;
        Control? had = behind; behind = null;
        if (had != null && IsInstanceValid(had) && had.IsVisibleInTree() && GetViewport().GuiGetFocusOwner() == null) had.GrabFocus();
        Safe.Raise(Closed);
    }

    // ----- the keyboard while it is open -----

    private static readonly (string Action, Side Side)[] Arrows = { ("ui_left", Side.Left), ("ui_right", Side.Right), ("ui_up", Side.Top), ("ui_down", Side.Bottom) };
    // What had the keyboard behind this overlay when a key came. It has it again when the overlay closes, unless something else does.
    private Control? behind;
    private bool Holds(Control control) => control == this || IsAncestorOf(control);

    // What an overlay itself hears of the window's input, before its keyboard is kept.
    protected virtual void Heard(InputEvent input) { }

    // K2: the keyboard is the overlay's while it is open. Tab and Shift+Tab go round inside it, no arrow key leaves it, and what has the
    // keyboard behind it gets no key: the key is then the frame's, which asks the overlay first (ChromeFrame.Press). Sealed, so that no
    // sheet, question or menu can be without it. Around an overlay that is docked the frame is in use, and keeps its own keys.
    public sealed override void _Input(InputEvent input)
    {
        Heard(input);
        if (!IsOpen || input is not InputEventKey { Pressed: true } || !IsInsideTree() || GetViewport().IsInputHandled()) return;
        Control? owner = GetViewport().GuiGetFocusOwner();
        if (owner != null && !Holds(owner))
        {
            if (MouseFilter == MouseFilterEnum.Ignore) return;
            behind = owner; owner.ReleaseFocus(); owner = null;
        }
        bool back = input.IsActionPressed("ui_focus_prev", true, true);
        if (back || input.IsActionPressed("ui_focus_next", true, true))
        {
            if (owner is TextEdit { Editable: true }) return; // it writes a tab
            Round(owner, back); GetViewport().SetInputAsHandled();
            return;
        }
        if (owner == null) return;
        foreach ((string action, Side side) in Arrows)
        {
            if (!input.IsActionPressed(action, true, true)) continue;
            // The engine looks for the nearest control of the window. Where that one lies outside, the arrow stays where it is.
            owner.SetFocusNeighbor(side, new NodePath());
            if (owner.FindValidFocusNeighbor(side) is { } next && !Holds(next)) owner.SetFocusNeighbor(side, owner.GetPathTo(owner));
        }
    }

    private void Round(Control? from, bool back)
    {
        Control? next = from == null ? null : back ? from.FindPrevValidFocus() : from.FindNextValidFocus();
        if (next == null || !IsAncestorOf(next)) next = End(this, back);
        next?.GrabFocus();
    }

    // The first or the last control of a part that takes the keyboard, in the engine's own order; null where it has none.
    private static Control? End(Control of, bool last)
    {
        var seen = new List<Control>();
        for (Control? next = of.FindNextValidFocus(); next != null && of.IsAncestorOf(next) && !seen.Contains(next); next = next.FindNextValidFocus()) seen.Add(next);
        return last ? seen.LastOrDefault() : seen.FirstOrDefault();
    }
}

// The command palette (ADR-D01.18): every command of the registry, filtered by what is typed and ordered only
// by the solver's own pins, recency and frequency. Each row shows label, location, binding and an unavailable
// tag; the highlighted row shows its help and the full reason it is unavailable. A line that starts with ">"
// is the typed mode: a command id and its argument (ADR-D01.21).
public sealed partial class CommandPalette : ChromeOverlay
{
    public const int Shown = 12;
    // A host's draft rows (ADR-D02's command-rows-d02.json): each row shows the words "draft row".
    public ISet<string> DraftRows { get; } = new HashSet<string>(StringComparer.Ordinal);
    public PaletteModel Model { get; }
    public LineEdit Query { get; } = new PlainField { PlaceholderText = "Find commands, pieces, caps, scripts, help, or > to type", ClearButtonEnabled = true, Name = "PaletteQuery" };
    public Label Help { get; } = new() { ThemeTypeVariation = "DimLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart, Name = "PaletteHelp" };
    // The acceptance run of 8 December 2026 (A5, A7): the palette's own notice: why Enter ran nothing, or the refusal of
    // a run, under the rows and in the dumps' text while it shows. The next typing in the query takes it away.
    public const string NoticeName = "PaletteNotice";
    public const string NoScripts = "No command has this id, and a script runs in the editor";
    public Label Notice { get; } = new() { AutowrapMode = TextServer.AutowrapMode.WordSmart, Name = NoticeName, Visible = false };
    // What the frame said last (ChromeFrame.Said, Message, MessageWarns): a run whose handler refuses it says
    // "<label>: <why>" as a warning. With none given a run closes the palette whatever its handler says.
    public Func<(int Said, string? Message, bool Warns)>? Notices { get; set; }
    public IReadOnlyList<PaletteRow> Rows { get; private set; } = Array.Empty<PaletteRow>();
    public int Selected { get; private set; }
    public event Action<PaletteRow>? Run;
    // Typed mode also takes a whole 600 Cell Script line (ADR-D01.59) and keeps its own history.
    public event Action<string>? TypedLine;
    // The row menu (ADR-D01.18): a right click, the Menu key or Shift+F10 opens it on a row; it pins, aliases or binds.
    public int MenuRow { get; private set; } = -1;
    public PaletteRow? AliasFor { get; private set; }
    // Q3.3: active in-place argument form for a command that lacks inputs, and optional file chooser/resolver.
    public PaletteForm? ActiveForm { get; private set; }
    public FileChoice? Files { get; set; }
    public Func<string, bool, (string? Path, string? Why)>? ResolveFile { get; set; }
    private readonly List<Control> formControls = new();
    public event Action<PaletteRow>? Bind;
    public void OpenMenu(int index)
    {
        bool row = index >= 0 && index < Rows.Count;
        MenuRow = row && HasMenu(Rows[index]) ? index : -1;
        if (MenuRow >= 0) { PutAway(); Selected = MenuRow; } else if (row) Tell(NoMenu);
        Refresh(false);
    }
    // What a search found is found by its name again, so it takes a key and a place in a radial menu, and no pin or alias. The row
    // that lists more takes nothing.
    public const string NoMenu = "This row has no menu", NotKept = "What a search found takes no pin and no alias";
    private bool HasMenu(PaletteRow row) => row.Keeps || !row.IsMore && (Bindable(row) || RadialTargets?.Invoke().Any() == true);
    private bool MenuKeeps() { if (MenuRow < 0 || MenuRow >= Rows.Count) return false; if (!Rows[MenuRow].Keeps) Tell(NotKept); return Rows[MenuRow].Keeps; }
    public void MenuPin() { if (!MenuKeeps()) return; int at = MenuRow; MenuRow = -1; TogglePin(at); }
    public void MenuAlias()
    {
        if (!MenuKeeps()) return;
        AliasFor = Rows[MenuRow]; MenuRow = -1; Query.Text = "=" + (AliasFor.Alias ?? ""); Query.CaretColumn = Query.Text.Length; Selected = 0; Refresh(); Query.GrabFocus();
    }
    public bool Bindable(PaletteRow row) => Bind != null && Model.CanBind(row.Command);
    public void MenuBind() { if (MenuRow < 0 || MenuRow >= Rows.Count || !Bindable(Rows[MenuRow])) return; PaletteRow row = Rows[MenuRow]; MenuRow = -1; Close(); Safe.Raise(Bind, row); }
    // ADR-D03.49 (A17): where the host edits radial menus, the row menu also adds its row to one of them. The host
    // gives the menus that take a row; with none given the row menu is as it was. The host runs radial.edit.
    public Func<IEnumerable<RadialMenu>>? RadialTargets { get; set; }
    public event Action<PaletteRow, string>? Radial;
    public void MenuRadial(string radial)
    {
        if (MenuRow < 0 || MenuRow >= Rows.Count) return;
        PaletteRow row = Rows[MenuRow]; MenuRow = -1; Refresh(false); Safe.Raise(Radial, row, radial);
    }
    private void Leave() { MenuRow = -1; AliasFor = null; PutAway(); Query.Text = ""; Selected = 0; Refresh(); }
    // The form goes and what was typed in it stays with its row, until the palette closes or runs.
    private void PutAway() { if (ActiveForm is not { } form) return; Model.Keep(form); ActiveForm = null; }
    public LineHistory History { get; } = new();
    private readonly VBoxContainer list = new() { Name = "PaletteRows" };
    private readonly Label count = new() { ThemeTypeVariation = "MicroLabel" };

    // ADR-D03 A22 (ADR-D01.18; D03-L-08): opened over a selection, the palette lists the rows valid for it. A line
    // under the query names the selection and carries the "Show all" switch, which lists every row again. The host
    // gives what the palette is opened over (Over), read at each opening; with none the palette is as it was. The
    // switch raises its row (PaletteSelection.ShowAllRow) where a host takes it, and the host calls SetShowAll: a
    // key the solver binds to the row is the "one key" ADR-D01.18 asks for and does not name.
    public Func<PaletteSelection?>? Over { get; set; }
    public event Action<string, string?>? Command;
    public const string OverName = "PaletteOver", OverLabel = "PaletteOverName", ShowAllName = "PaletteShowAll";
    private readonly HBoxContainer over = new() { Name = OverName, Visible = false };
    private readonly Label overLabel = ChromeWidgets.Text("", "DimLabel", true);
    private readonly Button showAll = ChromeWidgets.Tool("Show all", "", true);
    public static string OverLine(PaletteSelection selection) => "For " + selection.Name;
    public void OpenOver(PaletteSelection? selection) { Model.Over(selection); Opened(); }
    public void OpenOver(PaletteSelection? selection, bool byKeyboard) { Model.Over(selection); Opened(byKeyboard); }
    public void SetShowAll(bool all) { PutAway(); Model.SetShowAll(all); Selected = 0; Refresh(); if (Visible) Query.GrabFocus(); }
    private void ShowOver()
    {
        over.Visible = Model.Selection != null && AliasFor == null;
        if (Model.Selection is not { } selection) return;
        overLabel.Text = OverLine(selection); showAll.SetPressedNoSignal(Model.ShowAll);
        ChromeIcons.Apply(showAll, PaletteSelection.ShowAllRow, Tokens(), Tokens().Px("icon.small"));
        showAll.TooltipText = Model.ShowAll ? $"Every command is listed. Press for the commands of {selection.Name}" : $"Lists every command, not only those of {selection.Name}";
    }

    public CommandPalette(PaletteModel model, Func<TokenSet> tokens) : base(tokens, .5f, .08f)
    {
        Model = model; Name = "CommandPalette";
        var column = new VBoxContainer(); Panel.AddChild(column);
        column.AddChild(Query); column.AddChild(over); column.AddChild(list); column.AddChild(Notice); column.AddChild(new HSeparator()); column.AddChild(Help); column.AddChild(count);
        overLabel.Name = OverLabel; overLabel.SizeFlagsHorizontal = SizeFlags.ExpandFill; showAll.Name = ShowAllName; showAll.FocusMode = FocusModeEnum.All;
        over.AddChild(overLabel); over.AddChild(showAll);
        // The switch is the row's press: a host that takes rows runs it, and with none the switch turns by itself.
        showAll.Pressed += () => { if (Command != null) Safe.Raise(Command, PaletteSelection.ShowAllRow, null); else SetShowAll(!Model.ShowAll); };
        // The selection is the opening's: it goes when the palette closes.
        Closed += () => Model.Over(null);
        Closed += () => { Model.Ask(null); ActiveForm = null; Model.ForgetForms(); Model.ResetExpanded(); };
        list.AddThemeConstantOverride("separation", 0);
        PlainField.Search(Query);
        Query.TextChanged += _ => { PutAway(); Selected = 0; Tell(null); Refresh(); };
        Query.GuiInput += Typed;
        // ADR-D03 A6 (D03-E-04): backslash input in the typed line, by D2's one expansion for one-line fields (SymbolKeys).
        SymbolKeys.Attach(Query);
    }

    // An opening reads what it is over from the host. A second press while the palette is open keeps its selection:
    // the pointer is then on the palette, and nothing new is under it. It keeps the query and a form as well, and gives the keys back
    // to them.
    public override void Open() => Open(false);
    public override void Open(bool byKeyboard)
    {
        if (IsOpen) { if (ActiveForm != null) FocusActiveField(); else Query.GrabFocus(); return; }
        Model.Over(Over?.Invoke()); Opened(byKeyboard);
    }
    // Where the keys go now, which the open list does not have any more.
    public Func<IReadOnlyList<string>>? Contexts { get; set; }
    private void Opened(bool byKeyboard = false) { if (!IsOpen) Model.From = Contexts?.Invoke(); base.Open(byKeyboard); Model.Ask(null); Model.ResetExpanded(); MenuRow = -1; AliasFor = null; PutAway(); Query.Text = ""; Selected = 0; Tell(null); Refresh(); Query.GrabFocus(); }

    // Q3.2: opens the unified finder pre-filled with text (used by the old Find field).
    public void OpenWith(string text, bool byKeyboard = false)
    {
        Open(byKeyboard);
        if (!string.IsNullOrEmpty(text)) Type(text);
    }

    // K2, run 1 (F1): opens at a row's own line, where its path is typed.
    public void Open(TypedPath asks)
    {
        base.Open(); MenuRow = -1; AliasFor = null; PutAway(); Model.Ask(asks);
        Query.Text = asks.Line; Query.CaretColumn = Query.Text.Length; Selected = 0; Refresh(); Tell($"{Model.Label(asks.Command)}: {FileChoice.NoDialog}"); Query.GrabFocus();
    }

    public void Type(string text) { PutAway(); Query.Text = text; Query.CaretColumn = text.Length; Selected = 0; Tell(null); Refresh(); }

    // The acceptance run of 8 December 2026 (A5, A7): the notice line, in the warning colour; null hides it.
    private void Tell(string? text)
    {
        Notice.Text = text ?? ""; Notice.Visible = text != null;
        if (text != null) Notice.AddThemeColorOverride("font_color", Tokens().C("severity.warning"));
    }

    // The acceptance run of 8 December 2026 (A5): the refusal the frame said for this command during a run, or null. A run that
    // opened a panel of its own did not end there.
    private string? Refusal(string command, int before) =>
        Notices?.Invoke() is { } now && now.Said != before && now.Warns && now.Message is { } message
            && message.StartsWith(Model.Label(command) + ": ", StringComparison.Ordinal)
            && GetParent()?.GetChildren().OfType<ChromeOverlay>().Any(other => other != this && other.IsOpen) != true ? message : null;

    // Runs a row: the palette closes first. The acceptance run of 8 December 2026 (A5): where its handler refuses it, the palette
    // is as it was before the run, with the refusal at the form's field, or under the rows and the query focused, so that the next
    // typing goes to the query and not to a key of the frame. The run ranked the rows anew, so the row that `stands` is found by its id.
    private bool Send(PaletteRow row, PaletteRow stands, PaletteForm? form = null)
    {
        string query = form?.QueryKept ?? Query.Text; PaletteSelection? selection = Model.Selection; bool all = Model.ShowAll; var typed = Model.Kept;
        int said = Notices?.Invoke().Said ?? 0;
        Model.Used(row); Close(); Safe.Raise(Run, row);
        if (Refusal(row.Command, said) is not { } refusal) return true;
        Model.Over(selection); Model.SetShowAll(all); Model.KeepAll(typed);
        base.Open(); MenuRow = -1; AliasFor = null; ActiveForm = form;
        form?.ApplyRefusal(Model.Label(row.Command), refusal);
        Query.Text = query; Query.CaretColumn = query.Length; Stand(stands);
        if (form != null) { Tell(null); FocusActiveField(); }
        else { Tell(refusal); Query.GrabFocus(); }
        return false;
    }

    // Searches again and keeps the highlight on this row, wherever it is now.
    private void Stand(PaletteRow row) { (Rows, Selected) = PaletteModel.Standing(Find(), row); Refresh(false); }

    public void CloseForm()
    {
        if (ActiveForm is not { } form) return;
        PutAway(); Tell(null);
        if (Query.Text != form.QueryKept) { Query.Text = form.QueryKept; Query.CaretColumn = Query.Text.Length; }
        Refresh(false); Query.GrabFocus();
    }

    public bool SubmitForm()
    {
        if (ActiveForm is not { } form) return false;
        var (arg, ok) = form.Validate(ResolveFile);
        if (!ok) { Refresh(false); FocusActiveField(); return false; }
        return Send(Model.Typed(form.Row.Command, arg) ?? form.Row with { Argument = arg }, form.Row, form);
    }

    public bool RunPrerequisite(PalettePrerequisite pre)
    {
        if (Command != null) Safe.Raise(Command, pre.Command, pre.Argument);
        else if (Model.Typed(pre.Command, pre.Argument) is { } preRow) Safe.Raise(Run, preRow);
        else return false;
        if (!Visible) return true;
        SeeAgain(); Tell(null);
        if (Rows.Count > 0) Stand(Rows[Selected]); else Refresh();
        Query.GrabFocus();
        return true;
    }

    // Escape on a control beside the form, such as "Show all", leaves the form as it does in it, and not the whole palette.
    public override bool Key(string key)
    {
        if (key != "Escape" || ActiveForm == null) return false;
        CloseForm();
        return true;
    }

    private void FocusActiveField()
    {
        if (ActiveForm == null || formControls.Count == 0) return;
        Control target = formControls[Math.Clamp(ActiveForm.ActiveField, 0, formControls.Count - 1)];
        if (IsInstanceValid(target)) target.GrabFocus();
    }

    private void Typed(InputEvent e)
    {
        if (e is not InputEventKey { Pressed: true } key) return;
        // A key that is held runs once: its repeats would fill in the form that it opened, and send it again after a refusal.
        if (key.Echo && key.Keycode is Godot.Key.Enter or Godot.Key.KpEnter) { Query.AcceptEvent(); return; }
        if (key.Keycode == Godot.Key.Escape && ActiveForm != null) { CloseForm(); Query.AcceptEvent(); return; }
        if (key.Keycode == Godot.Key.Menu || (key.Keycode == Godot.Key.F10 && key.ShiftPressed)) { if (AliasFor == null && ActiveForm == null) OpenMenu(MenuRow == Selected ? -1 : Selected); Query.AcceptEvent(); return; }
        if (key.Keycode == Godot.Key.Escape && (MenuRow >= 0 || AliasFor != null)) { Leave(); Query.AcceptEvent(); return; }
        if (MenuRow >= 0 && key.Keycode is Godot.Key.P or Godot.Key.A or Godot.Key.B)
        {
            if (key.Keycode == Godot.Key.P) MenuPin(); else if (key.Keycode == Godot.Key.A) MenuAlias(); else MenuBind();
            Query.AcceptEvent(); return;
        }
        if (Query.Text.StartsWith('>') && Rows.Count == 0 && key.Keycode is Godot.Key.Up or Godot.Key.Down)
        {
            Type("> " + History.Step(key.Keycode == Godot.Key.Up ? -1 : 1)); Query.CaretColumn = Query.Text.Length; Query.AcceptEvent();
            return;
        }
        if (key.Keycode == Godot.Key.Down) Move(1);
        else if (key.Keycode == Godot.Key.Up) Move(-1);
        // With Shift the key means the preview of the draft: it never runs the row that happens to be highlighted.
        else if (key.Keycode is Godot.Key.Enter or Godot.Key.KpEnter) { if (!key.ShiftPressed) Accept(); }
        else if (key.Keycode == Godot.Key.Escape) Close();
        else return;
        Query.AcceptEvent();
    }

    public void Move(int by) { if (Rows.Count > 0) { PutAway(); Selected = Math.Clamp(Selected + by, 0, Rows.Count - 1); Refresh(false); } }

    // A click on a row runs it, as Enter does. While a form is open it stands under its own row, where a click does nothing; a click
    // on another row is for that row, and never sends the form.
    private void Click(PaletteRow row)
    {
        if (ActiveForm?.Row.Id == row.Id) return;
        CloseForm();
        (Rows, Selected) = PaletteModel.Standing(Rows, row); Refresh(false); Accept();
    }

    // Runs the highlighted row. A row that lacks inputs opens in place as a form; a prerequisite offers its action button.
    public bool Accept()
    {
        if (ActiveForm != null) return SubmitForm();
        if (AliasFor != null) { Model.Alias(AliasFor, Query.Text.TrimStart('=')); Leave(); return true; }
        if (Model.Enter(Query.Text) is var (does, bad))
        {
            if (does == null) { Tell(bad); return false; }
            Close(); Safe.Raise(does);
            return true;
        }
        bool scripts = TypedLine != null;
        if (Query.Text.StartsWith('>') && Query.Text.Substring(1).Trim() is { Length: > 0 } line && (Rows.Count == 0 || line.Contains('(') && (scripts || !Model.Calls(line))))
        {
            // K2, run 1 (F23): nobody runs a script line here, so the line stays.
            if (!scripts) { Tell(NoScripts); return false; }
            // The acceptance run of 8 December 2026 (A4): a typed call of a row that needs its argument, with none
            // ("> target.current.set();"), is refused with the argument's form; it never runs and never picks one.
            if (Model.Lacking(line) is { } lacking) { Tell(Model.Needs(lacking.Command, lacking.Argument)); return false; }
            History.Add(line); Close(); Safe.Raise(TypedLine, line);
            return true;
        }
        if (Selected >= Rows.Count) return false;
        PaletteRow row = Rows[Selected];
        if (row.IsMore && row.Argument != null) { Model.ExpandKind(row.Argument); Refresh(); Query.GrabFocus(); return true; }
        if (Model.Why(row) is { } why)
        {
            if (Model.NeedsFirst(row, why) is { } pre)
            {
                if (why != row.Unavailable) Refresh();
                Describe(); Tell($"{row.Label}: {pre.Reason}");
                if (list.FindChild("PalettePrerequisite", true, false) is Button firstBtn && IsInstanceValid(firstBtn)) firstBtn.GrabFocus();
                return false;
            }
            if (Model.OpensForm(row, why) && Model.OpenForm(row, Query.Text) is { } form)
            {
                ActiveForm = form; MenuRow = -1; Tell(null); Refresh(false); FocusActiveField();
                return false;
            }
            if (why != row.Unavailable) Refresh(); Describe(); Tell($"{row.Label}: {why}"); Query.SelectAll(); return false;
        }
        if (Model.OpensForm(row, null) && Model.OpenForm(row, Query.Text) is { } openForm)
        {
            ActiveForm = openForm; MenuRow = -1; Tell(null); Refresh(false); FocusActiveField();
            return false;
        }
        Send(row, row);
        return true;
    }

    public void TogglePin(int index) { if (index < Rows.Count && Rows[index].Keeps) { Model.Pin(Rows[index], !Rows[index].Pinned); Refresh(); } }

    private IReadOnlyList<PaletteRow> Find()
    {
        if (AliasFor != null) return new[] { AliasFor };
        // A search, typed mode, or a "<row id> <argument>" filter read as typed mode (PaletteModel.Find, fix 5).
        return Model.Find(Query.Text);
    }

    private void Describe()
    {
        if (AliasFor != null) { Help.Text = $"Alias for \"{AliasFor.Label}\": type it after = and press Enter. An empty alias takes it away. Esc leaves."; return; }
        if (Model.Waits(Query.Text)) { Help.Text = Model.Asks!.Words; return; }
        if (Rows.Count == 0)
        {
            Help.Text = !Query.Text.StartsWith('>') ? "No command matches." : TypedLine == null ? "Type a command's id and what it takes. Scripts run in the editor." : "Type a command or a script line. Up recalls. A run never commits.";
            return;
        }
        PaletteRow row = Rows[Math.Min(Selected, Rows.Count - 1)];
        string help = string.IsNullOrWhiteSpace(row.Help) ? row.Command : row.Help;
        // The acceptance run of 8 December 2026 (A1 c): a row with no argument whose host gives its form names the
        // argument before any try; in argument entry the line asks for it.
        if ((row.Argument == null || Model.Lacks(row)) && Model.Form(row.Command) is { } form)
        {
            string? given = Model.Given(Query.Text, row);
            help = (Query.Text == PaletteModel.Entry(row.Command, given) ? $"Type {form.Missing(given)}, then Enter."
                : $"{(form.Needed ? "Needs" : "Takes")} {form.Missing(given)}, {Model.AsIn(row.Command, given)}") + "\n" + help;
        }
        Help.Text = row.Unavailable == null ? help : $"Unavailable: {row.Unavailable}\n{help}";
    }

    // The acceptance run of 8 December 2026 (A15): the footer read "1 commands"; a count takes the plural only when not one.
    internal static string Plural(int n, string noun) => n == 1 ? $"1 {noun}" : $"{n} {noun}s";

    private void SyncIme()
    {
        if (Query is PlainField plain) plain.OwnWords = PaletteModel.TakesOwnWords(Query.Text, AliasFor != null, Model.Waits(Query.Text));
    }

    private void Refresh(bool search = true)
    {
        SyncIme();
        if (search) Rows = Find();
        if (ActiveForm is { } open) (Rows, Selected) = PaletteModel.Standing(Rows, open.Row);
        ShowOver();
        Selected = Rows.Count == 0 ? 0 : Math.Clamp(Selected, 0, Rows.Count - 1);
        formControls.Clear(); Query.FocusPrevious = new NodePath();
        foreach (Node child in list.GetChildren()) { list.RemoveChild(child); child.QueueFree(); }
        TokenSet tokens = Tokens();
        // ADR-D03 A6: only the window of Shown rows around the highlighted row is built (LongLists); fewer while a form is open so it fits 960x600 at 1.5x.
        int first = LongLists.PaletteFirst(Selected, Rows.Count, Shown);
        int shown = ActiveForm != null ? Math.Min(Shown, 4) : Shown;
        if (ActiveForm != null) first = LongLists.PaletteFirst(Selected, Rows.Count, shown);
        // ADR-D03.9 (A19): the "Settings" group follows the commands, under its heading.
        int group = -1;
        for (int i = 0; i < Rows.Count && group < 0; i++) if (!Rows[i].Pinned && SettingsList.IsRow(Rows[i])) group = i;
        for (int i = first; i < Math.Min(Rows.Count, first + shown); i++)
        {
            PaletteRow row = Rows[i]; int index = i;
            if (i == group) { Label heading = ChromeWidgets.Text(SettingsList.Group.ToUpperInvariant(), "MicroLabel"); heading.Name = "PaletteSettingsHead"; list.AddChild(heading); }
            var holder = new PanelContainer { ThemeTypeVariation = i == Selected ? "RowSelected" : "Row", CustomMinimumSize = new Vector2(0, tokens.Px("row.height")) };
            holder.SetMeta("row", row.Id);
            var line = new HBoxContainer(); holder.AddChild(line);
            Label pin = ChromeWidgets.Text("", "MicroLabel"); pin.CustomMinimumSize = new Vector2(tokens.Px("icon.medium"), 0);
            if (row.Pinned) { ChromeIcons.Apply(pin, "palette.pin", tokens.Px("icon.small")); pin.AddThemeColorOverride("font_color", tokens.C("accent.strong")); }
            line.AddChild(pin);
            Label kindTag = ChromeWidgets.Text(row.KindTag, "MicroLabel"); kindTag.Name = "RowKind"; line.AddChild(kindTag);
            PalettePrerequisite? pre = Model.NeedsFirst(row, row.Unavailable);
            bool opensForm = pre == null && Model.OpensForm(row, row.Unavailable);
            Label label = ChromeWidgets.Text(row.Label, row.Unavailable == null || opensForm ? "" : "DimLabel", true); line.AddChild(label);
            if (row.Alias != null) { Label alias = ChromeWidgets.Text("= " + row.Alias, "AccentLabel"); alias.TooltipText = "Your alias for this row"; line.AddChild(alias); }
            if (row.Changed) { Label changed = ChromeWidgets.Text(SettingsList.Mark, "AccentLabel"); changed.Name = "PaletteChanged"; changed.TooltipText = "Differs from its default"; line.AddChild(changed); }
            if (opensForm) { Label need = ChromeWidgets.Text("needs input", "MicroLabel"); need.Name = "RowNeedsInput"; line.AddChild(need); }
            else if (row.Unavailable != null && pre == null) { Label tag = ChromeWidgets.Text("unavailable", "MicroLabel"); tag.AddThemeColorOverride("font_color", tokens.C("severity.warning")); line.AddChild(tag); }
            if (DraftRows.Contains(row.Command)) { Label draft = ChromeWidgets.Text("draft row", "MicroLabel"); draft.TooltipText = "Not in the command table yet: a row this build asks for"; line.AddChild(draft); }
            if (!row.IsMore) line.AddChild(ChromeWidgets.Text(row.Location, "MicroLabel"));
            if (row.Keys.Length > 0)
            {
                var chip = new PanelContainer { ThemeTypeVariation = "Chip" }; chip.AddChild(ChromeWidgets.Text(row.Keys, "CodeLabel")); line.AddChild(chip);
            }
            holder.GuiInput += e =>
            {
                if (e is not InputEventMouseButton { Pressed: true } click) return;
                if (click.ButtonIndex == MouseButton.Right) OpenMenu(MenuRow == index ? -1 : index);
                else if (click.ButtonIndex == MouseButton.Left) Click(row);
            };
            list.AddChild(holder);
            if (pre != null && i == Selected && ActiveForm == null)
            {
                var bar = new HBoxContainer { Name = "PalettePrerequisiteBar" };
                Label whyLabel = ChromeWidgets.Text(pre.Reason, "DimLabel", true);
                Button act = ChromeWidgets.Tool(pre.ButtonLabel, pre.Reason); act.Name = "PalettePrerequisite"; act.FocusMode = FocusModeEnum.All;
                PalettePrerequisite captured = pre;
                act.Pressed += () => RunPrerequisite(captured);
                bar.AddChild(whyLabel); bar.AddChild(act);
                list.AddChild(bar);
            }
            if (ActiveForm != null && i == Selected) BuildForm(ActiveForm, tokens);
            if (i != MenuRow || AliasFor != null || ActiveForm != null) continue;
            var menu = new HBoxContainer { Name = "PaletteRowMenu", Alignment = BoxContainer.AlignmentMode.End };
            // ADR-D03 A3 (D03-P-07): the row menu's buttons take keyboard focus; after a press the typed line has it again.
            void Item(string name, string text, string tip, Action act) { Button b = ChromeWidgets.Tool(text, tip); b.Name = name; b.FocusMode = FocusModeEnum.All; b.Pressed += () => { act(); if (Visible) Query.GrabFocus(); }; menu.AddChild(b); }
            if (row.Keeps)
            {
                Item("RowPin", row.Pinned ? "Unpin (P)" : "Pin (P)", "A pinned row stays at the top", MenuPin);
                Item("RowAlias", "Alias (A)", "Give the row a second name of your own", MenuAlias);
            }
            if (Bindable(row)) Item("RowBind", "Bind a key (B)", "The next key you press runs this command", MenuBind);
            if (RadialTargets?.Invoke() is { } targets)
                foreach (RadialMenu target in targets)
                {
                    string radial = target.Id;
                    // A18: on a radial's own row the item opens that menu's editor.
                    bool own = row.Command == radial;
                    Item("RowRadial" + radial.Substring(radial.LastIndexOf('.') + 1), (own ? "Edit " : "To ") + target.Label,
                        own ? "Opens the radial menu's editor" : "Adds this row to the radial menu, as one layout step", () => MenuRadial(radial));
                }
            list.AddChild(menu);
        }
        int settingRows = Rows.Count(SettingsList.IsRow);
        int otherRows = Rows.Count(r => r.KindTag != "Command" && r.KindTag != "Setting" && !r.IsMore);
        string summary = otherRows > 0 ? Plural(Rows.Count, "result")
            : (settingRows == 0 ? Plural(Rows.Count, "command") : Plural(Rows.Count - settingRows, "command") + ", " + Plural(settingRows, "setting"));
        count.Text = summary + "   \u2191\u2193 choose   Enter run   right-click or Shift+F10: pin, alias, bind   Esc close";
        Describe();
    }

    // Q3.3: builds the in-place argument form under the highlighted row. Tab goes through its controls in their order and from the
    // last one back to the query, and stays in the palette. Enter in a field runs the form; on a button it is that button's press.
    private void BuildForm(PaletteForm form, TokenSet tokens)
    {
        var box = new PanelContainer { Name = "PaletteForm", ThemeTypeVariation = "RowSelected" };
        list.AddChild(box);
        var body = new VBoxContainer(); box.AddChild(body);
        Label callPreview = ChromeWidgets.Text(form.CallPreview(), "CodeLabel"); callPreview.Name = "PaletteFormCall"; body.AddChild(callPreview);
        // Every control of the form answers the keys alike; one that belongs to a field makes it the active one.
        void Part(Control control, int idx = -1)
        {
            control.FocusMode = FocusModeEnum.All;
            if (idx >= 0) control.FocusEntered += () => form.ActiveField = idx;
            control.GuiInput += e =>
            {
                if (e is not InputEventKey { Pressed: true } key) return;
                bool enter = key.Keycode is Godot.Key.Enter or Godot.Key.KpEnter;
                if (key.Keycode == Godot.Key.Escape) CloseForm();
                else if (enter && key.Echo) { }
                else if (enter && control is LineEdit) { if (!key.ShiftPressed) SubmitForm(); }
                else return;
                control.AcceptEvent();
            };
        }
        for (int f = 0; f < form.Fields.Count; f++)
        {
            int idx = f; FormFieldSpec spec = form.Fields[f];
            Label cap = ChromeWidgets.Text(spec.Name + (spec.Optional ? " (optional)" : ""), "MicroLabel"); cap.Name = "FormLabel_" + idx; body.AddChild(cap);
            Label err = ChromeWidgets.Text(form.Errors[idx] ?? "", "MicroLabel"); err.Name = "FormError_" + idx; err.Visible = form.Errors[idx] != null;
            err.AutowrapMode = TextServer.AutowrapMode.WordSmart; err.AddThemeColorOverride("font_color", tokens.C("severity.warning"));
            if (spec.FieldKind == ArgumentFieldKind.Choice && spec.Choices.Count > 0)
            {
                var row = new HFlowContainer { Name = "FormChoices_" + idx };
                bool Chosen(string pick) => string.Equals(form.Values[idx], pick, StringComparison.OrdinalIgnoreCase);
                var choices = new List<(Button Button, string Pick)>();
                foreach (string pick in spec.Choices)
                {
                    Button btn = ChromeWidgets.Tool(pick, "Choose " + pick, true);
                    btn.Name = "FormChoice_" + idx + "_" + pick;
                    btn.SetPressedNoSignal(Chosen(pick));
                    btn.Pressed += () =>
                    {
                        // A field that may stay empty is emptied again by a second press.
                        form.SetValue(idx, spec.Optional && Chosen(pick) ? "" : pick); callPreview.Text = form.CallPreview(); err.Visible = false;
                        foreach (var one in choices) one.Button.SetPressedNoSignal(Chosen(one.Pick));
                        formControls[idx] = btn;
                    };
                    Part(btn, idx); choices.Add((btn, pick)); row.AddChild(btn);
                }
                formControls.Add(choices.FirstOrDefault(one => Chosen(one.Pick)).Button ?? choices[0].Button);
                body.AddChild(row);
            }
            else
            {
                var field = new PlainField
                {
                    Name = "FormField_" + idx, Text = form.Values[idx], PlaceholderText = spec.Placeholder,
                    OwnWords = spec.FieldKind is ArgumentFieldKind.Text or ArgumentFieldKind.File,
                    SizeFlagsHorizontal = SizeFlags.ExpandFill,
                };
                var completions = new HFlowContainer { Name = "FormCompletions_" + idx, Visible = false };
                void FillCompletions()
                {
                    foreach (Node c in completions.GetChildren()) { completions.RemoveChild(c); c.QueueFree(); }
                    if (spec.FieldKind is not (ArgumentFieldKind.Piece or ArgumentFieldKind.Cap or ArgumentFieldKind.Orbit or ArgumentFieldKind.File)) { completions.Visible = false; return; }
                    IReadOnlyList<string> items = form.Completions(idx, Model.Complete);
                    completions.Visible = items.Count > 0;
                    foreach (string item in items)
                    {
                        string chosen = item;
                        Button opt = ChromeWidgets.Tool(chosen, "Use " + chosen); Part(opt, idx);
                        opt.Pressed += () => { form.SetValue(idx, chosen); field.Text = chosen; field.CaretColumn = chosen.Length; callPreview.Text = form.CallPreview(); err.Visible = false; FillCompletions(); field.GrabFocus(); };
                        completions.AddChild(opt);
                    }
                }
                field.TextChanged += text => { form.SetValue(idx, text); callPreview.Text = form.CallPreview(); err.Visible = false; FillCompletions(); };
                Part(field, idx);
                if (spec.FieldKind == ArgumentFieldKind.File)
                {
                    var row = new HBoxContainer(); row.AddChild(field);
                    Button browse = ChromeWidgets.Tool("Browse...", "Choose a file"); browse.Name = "FormBrowse_" + idx; Part(browse, idx);
                    browse.Pressed += () =>
                    {
                        if (Files == null) { err.Text = FileChoice.NoDialog; err.Visible = true; field.GrabFocus(); return; }
                        string? no = Files.Ask(new FileQuestion(PaletteForm.Writes(spec) ? FileAsk.Save : FileAsk.Open, Model.Label(form.Row.Command)), paths =>
                        {
                            // The form may have been built again while the dialog was open.
                            if (paths.Count == 0 || ActiveForm != form) return;
                            form.SetValue(idx, paths[0]); form.ActiveField = idx; Refresh(false); FocusActiveField();
                        });
                        if (no != null) { err.Text = no; err.Visible = true; field.GrabFocus(); }
                    };
                    row.AddChild(browse); body.AddChild(row);
                }
                else body.AddChild(field);
                FillCompletions();
                body.AddChild(completions);
                formControls.Add(field);
            }
            body.AddChild(err);
        }
        if (form.GeneralError != null)
        {
            Label gen = ChromeWidgets.Text(form.GeneralError, "MicroLabel"); gen.Name = "FormGeneralError";
            gen.AddThemeColorOverride("font_color", tokens.C("severity.warning")); body.AddChild(gen);
        }
        var actions = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.End };
        Button runBtn = ChromeWidgets.Tool("Run", "Run this command (Enter)"); runBtn.Name = "PaletteFormRun"; Part(runBtn);
        runBtn.Pressed += () => SubmitForm();
        Button cancelBtn = ChromeWidgets.Tool("Cancel", "Close the form and keep the query (Esc)"); cancelBtn.Name = "PaletteFormCancel"; Part(cancelBtn);
        cancelBtn.Pressed += CloseForm;
        actions.AddChild(runBtn); actions.AddChild(cancelBtn); body.AddChild(actions);
        cancelBtn.FocusNext = cancelBtn.GetPathTo(Query); Query.FocusPrevious = Query.GetPathTo(cancelBtn);
    }
}
