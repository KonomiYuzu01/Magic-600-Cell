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
    // A key pressed while the overlay is open and no text field holds the focus; true when the overlay used it.
    public virtual bool Key(string key) => false;
    public void Close() { if (!Visible) return; FinishOpening(); Visible = false; Safe.Raise(Closed); }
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
    public LineEdit Query { get; } = new PlainField { PlaceholderText = "Search commands, or > to type one", ClearButtonEnabled = true, Name = "PaletteQuery" };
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
    public event Action<PaletteRow>? Bind;
    public void OpenMenu(int index) { MenuRow = index >= 0 && index < Rows.Count ? index : -1; if (MenuRow >= 0) Selected = MenuRow; Refresh(false); }
    public void MenuPin() { if (MenuRow < 0) return; int at = MenuRow; MenuRow = -1; TogglePin(at); }
    public void MenuAlias()
    {
        if (MenuRow < 0 || MenuRow >= Rows.Count) return;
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
    private void Leave() { MenuRow = -1; AliasFor = null; Query.Text = ""; Selected = 0; Refresh(); }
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
    public void SetShowAll(bool all) { Model.SetShowAll(all); Selected = 0; Refresh(); if (Visible) Query.GrabFocus(); }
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
        Closed += () => Model.Ask(null);
        list.AddThemeConstantOverride("separation", 0);
        PlainField.Search(Query);
        Query.TextChanged += _ => { Selected = 0; Tell(null); Refresh(); };
        Query.GuiInput += Typed;
        // ADR-D03 A6 (D03-E-04): backslash input in the typed line, by D2's one expansion for one-line fields (SymbolKeys).
        SymbolKeys.Attach(Query);
    }

    // An opening reads what it is over from the host. A second press while the palette is open keeps its selection:
    // the pointer is then on the palette, and nothing new is under it.
    public override void Open() { if (!IsOpen) Model.Over(Over?.Invoke()); Opened(); }
    public override void Open(bool byKeyboard) { if (!IsOpen) Model.Over(Over?.Invoke()); Opened(byKeyboard); }
    // Where the keys go now, which the open list does not have any more.
    public Func<IReadOnlyList<string>>? Contexts { get; set; }
    private void Opened(bool byKeyboard = false) { if (!IsOpen) Model.From = Contexts?.Invoke(); base.Open(byKeyboard); Model.Ask(null); MenuRow = -1; AliasFor = null; Query.Text = ""; Selected = 0; Tell(null); Refresh(); Query.GrabFocus(); }

    // K2, run 1 (F1): opens at a row's own line, where its path is typed.
    public void Open(TypedPath asks)
    {
        base.Open(); MenuRow = -1; AliasFor = null; Model.Ask(asks);
        Query.Text = asks.Line; Query.CaretColumn = Query.Text.Length; Selected = 0; Refresh(); Tell($"{Model.Label(asks.Command)}: {FileChoice.NoDialog}"); Query.GrabFocus();
    }

    public void Type(string text) { Query.Text = text; Query.CaretColumn = text.Length; Selected = 0; Tell(null); Refresh(); }

    // The acceptance run of 8 December 2026 (A5, A7): the notice line, in the warning colour; null hides it.
    private void Tell(string? text)
    {
        Notice.Text = text ?? ""; Notice.Visible = text != null;
        if (text != null) Notice.AddThemeColorOverride("font_color", Tokens().C("severity.warning"));
    }

    // The acceptance run of 8 December 2026 (A5): the refusal the frame said for this command during a run, or null.
    private string? Refusal(string command, int before) =>
        Notices?.Invoke() is { } now && now.Said != before && now.Warns && now.Message is { } message
            && message.StartsWith(Model.Label(command) + ": ", StringComparison.Ordinal) ? message : null;

    // The acceptance run of 8 December 2026 (A5): the palette as it was before the run, with the refusal under the rows
    // and the query focused, so that the next typing goes to the query and not to a key of the frame.
    private void Reopen(string query, int selected, PaletteSelection? selection, bool all, string refusal)
    {
        Model.Over(selection); Model.SetShowAll(all);
        base.Open(); MenuRow = -1; AliasFor = null;
        Query.Text = query; Query.CaretColumn = query.Length; Selected = selected; Refresh();
        Tell(refusal); Query.GrabFocus();
    }

    private void Typed(InputEvent e)
    {
        if (e is not InputEventKey { Pressed: true } key) return;
        if (key.Keycode == Godot.Key.Menu || (key.Keycode == Godot.Key.F10 && key.ShiftPressed)) { if (AliasFor == null) OpenMenu(MenuRow == Selected ? -1 : Selected); Query.AcceptEvent(); return; }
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

    public void Move(int by) { if (Rows.Count > 0) { Selected = Math.Clamp(Selected + by, 0, Rows.Count - 1); Refresh(false); } }

    // Runs the highlighted row. An unavailable row stays on screen with its reason; nothing runs.
    public bool Accept()
    {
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
        // The acceptance run of 8 December 2026 (A7): the reason is said in the palette too, and the query is selected,
        // so that the next typing replaces it.
        // K2 P4-02: the reason is asked for anew. The list may stand since before a key on its way ended.
        if (Model.Why(row) is { } why) { if (why != row.Unavailable) Refresh(); Describe(); Tell($"{row.Label}: {why}"); Query.SelectAll(); return false; }
        // The acceptance run of 8 December 2026 (A1 a, A4): a row that needs its argument and has none enters argument
        // entry, "> <row id> " with the caret at its end, and the help line names the argument. Enter there again, with
        // no argument typed, says what it needs. The row never runs without it. K2 P0 (R5 of ADR-D03's acceptance): the
        // argument's first words that are typed already, a buffer's role, stay in the line, which asks for the rest.
        if (Model.Lacks(row))
        {
            string? given = Model.Given(Query.Text, row); string entry = PaletteModel.Entry(row.Command, given);
            if (Query.Text == entry) { Tell(Model.Needs(row.Command, given)); return false; }
            Query.Text = entry; Query.CaretColumn = entry.Length; Selected = 0; Tell(null); Refresh(); Query.GrabFocus();
            return false;
        }
        // The acceptance run of 8 December 2026 (A5): a run its handler refuses opens the palette again as it was, with
        // the refusal, so that further typing lands in the query and not on the frame's keys.
        string query = Query.Text; int selected = Selected; PaletteSelection? selection = Model.Selection; bool all = Model.ShowAll;
        int said = Notices?.Invoke().Said ?? 0;
        Model.Used(row); Close(); Safe.Raise(Run, row);
        if (Refusal(row.Command, said) is { } refusal) Reopen(query, selected, selection, all, refusal);
        return true;
    }

    public void TogglePin(int index) { if (index < Rows.Count) { Model.Pin(Rows[index], !Rows[index].Pinned); Refresh(); } }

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
        ShowOver();
        Selected = Rows.Count == 0 ? 0 : Math.Clamp(Selected, 0, Rows.Count - 1);
        foreach (Node child in list.GetChildren()) { list.RemoveChild(child); child.QueueFree(); }
        TokenSet tokens = Tokens();
        // ADR-D03 A6: only the window of Shown rows around the highlighted row is built (LongLists).
        int first = LongLists.PaletteFirst(Selected, Rows.Count, Shown);
        // ADR-D03.9 (A19): the "Settings" group follows the commands, under its heading.
        int group = -1;
        for (int i = 0; i < Rows.Count && group < 0; i++) if (!Rows[i].Pinned && SettingsList.IsRow(Rows[i])) group = i;
        for (int i = first; i < Math.Min(Rows.Count, first + Shown); i++)
        {
            PaletteRow row = Rows[i]; int index = i;
            if (i == group) { Label heading = ChromeWidgets.Text(SettingsList.Group.ToUpperInvariant(), "MicroLabel"); heading.Name = "PaletteSettingsHead"; list.AddChild(heading); }
            var holder = new PanelContainer { ThemeTypeVariation = i == Selected ? "RowSelected" : "Row", CustomMinimumSize = new Vector2(0, tokens.Px("row.height")) };
            holder.SetMeta("row", row.Id);
            var line = new HBoxContainer(); holder.AddChild(line);
            Label pin = ChromeWidgets.Text("", "MicroLabel"); pin.CustomMinimumSize = new Vector2(tokens.Px("icon.medium"), 0);
            if (row.Pinned) { ChromeIcons.Apply(pin, "palette.pin", tokens.Px("icon.small")); pin.AddThemeColorOverride("font_color", tokens.C("accent.strong")); }
            line.AddChild(pin);
            Label label = ChromeWidgets.Text(row.Label, row.Unavailable == null ? "" : "DimLabel", true); line.AddChild(label);
            if (row.Alias != null) { Label alias = ChromeWidgets.Text("= " + row.Alias, "AccentLabel"); alias.TooltipText = "Your alias for this row"; line.AddChild(alias); }
            if (row.Changed) { Label changed = ChromeWidgets.Text(SettingsList.Mark, "AccentLabel"); changed.Name = "PaletteChanged"; changed.TooltipText = "Differs from its default"; line.AddChild(changed); }
            if (row.Unavailable != null) { Label tag = ChromeWidgets.Text("unavailable", "MicroLabel"); tag.AddThemeColorOverride("font_color", tokens.C("severity.warning")); line.AddChild(tag); }
            if (DraftRows.Contains(row.Command)) { Label draft = ChromeWidgets.Text("draft row", "MicroLabel"); draft.TooltipText = "Not in the command table yet: a row this build asks for"; line.AddChild(draft); }
            line.AddChild(ChromeWidgets.Text(row.Location, "MicroLabel"));
            if (row.Keys.Length > 0)
            {
                var chip = new PanelContainer { ThemeTypeVariation = "Chip" }; chip.AddChild(ChromeWidgets.Text(row.Keys, "CodeLabel")); line.AddChild(chip);
            }
            holder.GuiInput += e =>
            {
                if (e is not InputEventMouseButton { Pressed: true } click) return;
                if (click.ButtonIndex == MouseButton.Right) { OpenMenu(MenuRow == index ? -1 : index); return; }
                Selected = index; Rows = Rows.ToArray(); Refresh(false); Accept();
            };
            list.AddChild(holder);
            if (i != MenuRow || AliasFor != null) continue;
            var menu = new HBoxContainer { Name = "PaletteRowMenu", Alignment = BoxContainer.AlignmentMode.End };
            // ADR-D03 A3 (D03-P-07): the row menu's buttons take keyboard focus; after a press the typed line has it again.
            void Item(string name, string text, string tip, Action act) { Button b = ChromeWidgets.Tool(text, tip); b.Name = name; b.FocusMode = FocusModeEnum.All; b.Pressed += () => { act(); if (Visible) Query.GrabFocus(); }; menu.AddChild(b); }
            Item("RowPin", row.Pinned ? "Unpin (P)" : "Pin (P)", "A pinned row stays at the top", MenuPin);
            Item("RowAlias", "Alias (A)", "Give the row a second name of your own", MenuAlias);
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
        count.Text = (settingRows == 0 ? Plural(Rows.Count, "command") : Plural(Rows.Count - settingRows, "command") + ", " + Plural(settingRows, "setting")) + "   \u2191\u2193 choose   Enter run   right-click or Shift+F10: pin, alias, bind   Esc close";
        Describe();
    }
}
