using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The orbit rail on the body of the locked pair (ADR-D01.64): one cell for each of the 35 orbits, in an order that
// never depends on the state. Nothing on it moves at idle and no cell is emphasised for being unfinished.
public sealed partial class OrbitRail : PanelContainer, IPointed, IPartControl
{
    // K2 gap package 5: the sample or the open solve gives the cells and says what a press comes to. The drawing is one.
    private readonly IRailSource source;
    // The sample's solve. A live rail has none, so nothing of the sample can be drawn on it.
    public SolvingDemo Demo => source.Sample ?? throw new InvalidOperationException("the rail of an open solve has no sample");
    internal IRailSource Source => source;
    // What the opened cell of the working orbit holds in an open solve (OrbitPageView); without it a press on that cell opens
    // nothing. The control that it gives again stays where it is. The sample has its own (Expansion).
    public Func<int, Control?>? Opened { get; set; }
    public OrbitJump Jump { get; } = new();
    // ADR-D03 A23: the same jump armed by its row, with no key held. The label beside the rail's own says either.
    public const string JumpLabel = "RailJump";
    private ArmedJump? armed;
    public ArmedJump Armed => armed ??= new ArmedJump(Jump);
    public bool ByOrbitId { get; private set; }
    public int? Expanded { get; private set; }
    public int? Hovered => cells.Hover;
    // ADR-D02.6: with Jumble on and pieces off the lattice the rail shows numeral.undefined as a whole.
    public bool Undefined { get; private set; }
    public void SetUndefined(bool on)
    {
        if (Undefined == on) return;
        Undefined = on; Refresh(); cells.Retip();
    }
    private readonly Func<TokenSet> tokens; private readonly RailCells cells; private readonly Label head, typed, railWords; private readonly Button order; private readonly VBoxContainer column; private Control? expansion;
    private readonly WordsMark words;
    // K2 P0 (R1 of ADR-D03's acceptance): the question before a click that would unset roles, in a row under the cells.
    public const string QuestionName = "OrbitQuestion", ConfirmName = "OrbitConfirm", CancelName = "OrbitCancel";
    private BarRow? question; private RailQuestion? questioned; private Control? focused;
    // K2 gap package 5: the line of the orbit that became finished, with its lock, in the rail's own first row, so that no view
    // moves when it comes and goes.
    public const string FinishedName = "OrbitFinished", FinishedLockName = "OrbitFinishedLock";
    private readonly Label finished; private readonly OwnedButton finishedLock;
    public event Action<string, string?>? Command;
    // The round of the ADR changes, P4: beside the cells of an open solve stand the way to the map of the orbits and the way back in the
    // desk's history. The sample has neither.
    public const string MapName = "RailMap";
    private readonly Button? mapButton;
    public DeskBack? Back { get; }
    public event Action? Map;
    internal void AskMap() => Map?.Invoke();
    // Whether the question that stands was asked by a press in another part, which shows it there.
    public Func<bool>? Elsewhere { get; set; }

    // ----- the part `rail` (ADR-D01.85) -----

    public Control Body => this;
    public string Id => Parts.Rail;
    public string Title => "Orbits";
    public bool Filled => true;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => false;
    public new event Action? Changed { add { } remove { } }
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public void Shown(bool on) { }

    public OrbitRail(SolvingDemo demo, Func<TokenSet> tokens) : this(new SampleRail(demo), tokens) { }

    public OrbitRail(IRailSource source, Func<TokenSet> tokens)
    {
        this.source = source; this.tokens = tokens; wish = new OrbitWish(source); Name = "OrbitRail"; ThemeTypeVariation = "RailGround";
        HelpTopics.Mark(this, "orbit");
        column = new VBoxContainer(); column.AddThemeConstantOverride("separation", 0); AddChild(column);
        var top = new HBoxContainer(); column.AddChild(top);
        head = ChromeWidgets.Text("", "MicroLabel", true); head.SizeFlagsHorizontal = SizeFlags.ExpandFill; top.AddChild(head);
        typed = ChromeWidgets.Text("", "ReadoutLabel"); typed.Name = JumpLabel; top.AddChild(typed);
        finished = ChromeWidgets.Text("", "AccentLabel"); finished.Name = FinishedName; top.AddChild(finished);
        finishedLock = new OwnedButton(FinishedLockName, "Lock", "Lock this orbit"); finishedLock.Pressed += () => { if (source.Finished is { } orbit) source.Lock(orbit); }; top.AddChild(finishedLock);
        order = new Button { Name = "RailOrder", ThemeTypeVariation = "ToolButton", TooltipText = "A setting: the seed stage order, or orbit-id order. The state never changes the order." };
        order.Pressed += () => SetOrder(!ByOrbitId); top.AddChild(order);
        if (source.Sample == null)
        {
            mapButton = new OwnedButton(MapName, PlanWords.MapTitle, "Your own order of the orbits, with notes (O while the rail has the keyboard)"); mapButton.Pressed += AskMap; top.AddChild(mapButton);
            top.AddChild(Back = new DeskBack { Name = "RailBack" });
        }
        cells = new RailCells(this, tokens); column.AddChild(cells);
        // Q3.1: what the bars and the number are, in words that go away as the name of a button does.
        railWords = ChromeWidgets.Text("", "MicroLabel"); railWords.Name = "RailWords"; column.AddChild(railWords);
        words = WordsMark.Put(railWords, OrbitRailWords.Row, tokens().ButtonNames); NameGroup.On(this);
        source.Switched += () => tokens().ButtonNames.Use(OrbitRailWords.Row);
        source.Changed += () => { if (IsInstanceValid(this)) Refresh(); };
        Refresh();
    }

    // Raised when the order setting changes, so the signatures drawn elsewhere follow the rail.
    public event Action? OrderChanged;
    // D4 (D03-P-30, part): a cell was chosen; the host shows that orbit's catalogue entry in Selection facts.
    public event Action<int>? Chosen;
    public void SetOrder(bool byId) { ByOrbitId = byId; Refresh(); Safe.Raise(OrderChanged); }
    public IReadOnlyList<RailCell> Cells() => source.Cells(ByOrbitId);
    // S7: "cell.7" is the cell of that orbit, in whatever order they stand, and "cell.n" the one that the solver works at, since an act does not say its orbit.
    public Rect2? PlaceOf(string point) => point == "cell.n" ? cells.CellOf(null) : point.StartsWith("cell.", StringComparison.Ordinal) && int.TryParse(point.AsSpan(5), out int orbit) ? cells.CellOf(orbit) : null;
    // ADR-D03 D8: whether the screen text names every cell, an open one too; a host turns it on, else only the locks are spelled.
    public bool NamesAll { get; set; }
    // ADR-D03 D15 (ADR-D03.23): a host turns this on, and each cell then draws its orbit's orientation glyph, the
    // placeholder instrument, in the box of the rail's own group glyph. Off, the rail draws its own glyph.
    public bool Instruments { get => instruments; set { if (instruments == value) return; instruments = value; Refresh(); } }
    private bool instruments;
    // ADR-D03 D17 (ADR-D03.31, .63): the tick arm of the glance test's comparison. A host turns it on, and the rail
    // then draws a tick at the boundary before every fifth cell. It is off by default (ADR-D03.31: no ticks), no row
    // of the product sets it, and no layout or setting stores it.
    public bool Ticks { get => ticks; set { if (ticks == value) return; ticks = value; Refresh(); } }
    private bool ticks;
    // The instrument each cell draws, in the rail's order: null where a cell draws the rail's own glyph.
    public IReadOnlyList<string?> Glyphs => Cells().Select(cell => instruments ? InstrumentRoles.Orientation(cell.Group) : null).ToArray();
    public void Recolour() => Refresh();

    // A click selects the working orbit; a click on the working orbit opens and closes its cell in place. A click that
    // would unset a role asks first (IRailSource.Press) and switches nothing until it is confirmed; the held O and two digits,
    // and the orbit.switch row, name the orbit on the keyboard and are not asked.
    public void Choose(int orbit)
    {
        // D-F5: raised on every click, the one that only opens or closes the working orbit's cell too: the facts follow the
        // cell the solver last clicked, and that click names the same orbit, so the entry shown is the same one.
        wish.Drop(); Safe.Raise(Chosen, orbit);
        RailPress came = source.Press(orbit);
        if (came == RailPress.Open && (source.Sample != null || Opened != null)) Expanded = Expanded == orbit ? null : orbit;
        Refresh();
        if (came == RailPress.Switch) Safe.Raise(Command, "orbit.switch", OrbitAtlas.Name(orbit));
    }

    // K2 gap package 8a: a press on the map of the orbits: the same press, with the same question, and the orbit's page then opens
    // here. A page that is open stays.
    private readonly OrbitWish wish;
    public void Open(int orbit)
    {
        wish.Drop(); Safe.Raise(Chosen, orbit);
        if (source.Press(orbit) == RailPress.Switch) Safe.Raise(Command, "orbit.switch", OrbitAtlas.Name(orbit));
        wish.Ask(orbit); Refresh();
    }

    private void Decline() { source.Answer(false); Refresh(); }
    private void Confirm()
    {
        int? page = wish.Drop(), orbit = source.Answer(true); Refresh();
        if (orbit is { } to) Safe.Raise(Command, "orbit.switch", OrbitAtlas.Name(to));
        if (page is { } asked) { wish.Ask(asked); Refresh(); }
    }

    // The question's row, built when a question opens and taken away when it closes. Cancel takes the keyboard, so that a stray
    // Enter or Space loses nothing; Shift+Tab goes to Confirm, Escape declines. The control that had the keyboard before gets it back.
    private void Ask()
    {
        RailQuestion? asks = Elsewhere?.Invoke() == true ? null : source.Question;
        if (questioned == asks) return;
        if (question != null)
        {
            bool held = GetViewport()?.GuiGetFocusOwner() is { } owner && question.IsAncestorOf(owner);
            column.RemoveChild(question); question.QueueFree(); question = null;
            if (held && focused != null && IsInstanceValid(focused) && focused.IsVisibleInTree()) focused.GrabFocus();
        }
        else focused = GetViewport()?.GuiGetFocusOwner();
        questioned = asks;
        if (questioned == null) { focused = null; return; }
        question = new BarRow { Name = "OrbitQuestionRow" };
        Label words = ChromeWidgets.Text(questioned.Words, "AccentLabel"); words.Name = QuestionName; question.Says(words);
        var yes = new OwnedButton(ConfirmName, questioned.Yes, questioned.Words); var no = new OwnedButton(CancelName, questioned.No, questioned.Keep);
        yes.Pressed += Confirm; no.Pressed += Decline;
        foreach (OwnedButton button in new[] { yes, no })
        {
            button.GuiInput += e => { if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { button.AcceptEvent(); Decline(); } };
            question.AddChild(button);
        }
        column.AddChild(question); column.MoveChild(question, cells.GetIndex() + 1);
        // The question is read before it is answered: neither a tooltip nor the scroll of the rail hides it.
        TipWatch.Clear(this); InSight.Bring(this, question);
        if (no.IsVisibleInTree()) no.GrabFocus();
    }

    public void Expand(int? orbit) { Expanded = orbit; Refresh(); }
    // The orbit whose expansion lists every unfinished position, not the first 120 only; null for none.
    public int? ListedAll { get; private set; }

    // B26 (ADR-D02.28): a band drawn under the cells, in the same column, so its 35 columns align with theirs.
    public void AddBand(Control band)
    {
        band.GetParent()?.RemoveChild(band);
        column.AddChild(band); column.MoveChild(band, cells.GetIndex() + 1);
    }

    public void Refresh()
    {
        TokenSet t = tokens();
        // The outside review's T-2 (8 December 2026): the head is on every Solve frame, so it holds the order's label
        // alone (ADR-D01.64: the seed stage order is "labelled as one admissible order"). The button beside it names
        // the order ("by stage", "by id"), and the whole sentence is the head's tooltip.
        head.Text = $" Orbits · {(ByOrbitId ? "orbit-id order" : OrbitRailModel.OrderLabel)} · {SolvingDemo.Mark}";
        // An open solve's rail says there how its cells stand, where they are not as of now.
        if (source.Sample == null) head.Text = $" Orbits · {(ByOrbitId ? "orbit-id order" : OrbitRailModel.OrderLabel)}{(source.Note is { } note ? " · " + note : "")}";
        head.TooltipText = (ByOrbitId ? "Orbit-id order, a setting" : "The seed stage order: " + OrbitRailModel.OrderLabel) + ". The state never changes the order.";
        head.AddThemeColorOverride("font_color", t.C("text.dim"));
        order.Text = ByOrbitId ? "by id" : "by stage";
        typed.Text = Jump.Held ? "O" + Jump.Typed.PadRight(2, '_') : Undefined ? Numeral.Undefined.Word : "";
        typed.AddThemeColorOverride("font_color", t.C(Jump.Held || !Undefined ? "rail.cell.working" : Numeral.Undefined.Role));
        finished.Text = source.FinishedWords; finished.Visible = finishedLock.Visible = source.Finished != null;
        cells.CustomMinimumSize = new Vector2(0, t.Px("rail.height")); cells.QueueRedraw();
        if (wish.Met() is { } met && (source.Sample != null || Opened != null)) Expanded = met;
        // In an open solve the opened cell is the working orbit's, so it goes over to the next one with a switch.
        if (source.Sample == null && Expanded != null && Cells().FirstOrDefault(cell => cell.Working) is { } works) Expanded = works.Orbit;
        if (source.Off) { wish.Drop(); Expanded = null; }
        Control? next = Expanded is { } open ? source.Sample != null ? Expansion(open, t) : Opened?.Invoke(open) : null;
        if (next != expansion)
        {
            if (expansion != null) { column.RemoveChild(expansion); expansion.QueueFree(); }
            if (next != null) column.AddChild(next);
            expansion = next;
        }
        // The hover text of an open solve is of one state, so it is read again with the cells.
        if (source.Sample == null) cells.Retip();
        words.Say(OrbitRailWords.Line(source.BarSummary(), Undefined), t.ButtonNames); railWords.AddThemeColorOverride("font_color", t.C(Undefined ? Numeral.Undefined.Role : "text.dim"));
        Ask();
    }

    private static string Names(IEnumerable<int> ids) { string[] all = ids.Select(OrbitAtlas.Name).ToArray(); return all.Length == 0 ? "none" : string.Join(" ", all); }

    // The cell opened in place: the exact residual classes with exact numerals, then the unfinished positions.
    private Control Expansion(int orbit, TokenSet t)
    {
        SolvingState s = Demo.State; OrbitFacts facts = s.Atlas.Orbits[orbit];
        var inset = new MarginContainer { Name = "RailExpansion" };
        foreach (string side in new[] { "left", "right", "top", "bottom" }) inset.AddThemeConstantOverride("margin_" + side, t.Px("space.2"));
        var row = new HBoxContainer(); row.AddThemeConstantOverride("separation", t.Px("space.4")); inset.AddChild(row);
        var left = new VBoxContainer { CustomMinimumSize = new Vector2(t.Px("relation.width") * 1.5f, 0) }; left.AddThemeConstantOverride("separation", 0); row.AddChild(left);
        left.AddChild(ChromeWidgets.Text($"{OrbitAtlas.Name(orbit)} · {facts.Orientation} · {facts.Pieces} pieces · stage {facts.Stage} of {OrbitAtlas.Count}", "AccentLabel"));
        // The acceptance run of 8 December 2026 (A11): no wrong buffer occupant is counted while no buffer is set.
        foreach ((string name, string numeral) in ResidualClasses.Of(s, orbit))
        {
            var line = new HBoxContainer(); Label words = ChromeWidgets.Text(name, "MicroLabel"); words.SizeFlagsHorizontal = SizeFlags.ExpandFill; line.AddChild(words);
            Label number = ChromeWidgets.Text(Undefined ? Numeral.Undefined.Word : numeral, "ReadoutLabel");
            number.AddThemeColorOverride("font_color", t.C(Undefined ? Numeral.Undefined.Role : numeral == "unknown" ? "text.dim" : "text.primary")); line.AddChild(number);
            left.AddChild(line);
        }
        // K2 P0 (R2 of ADR-D03's acceptance): an orbit whose frame is not known says why.
        if (FrameLine(orbit) is { } unknown)
        {
            Label why = ChromeWidgets.Text(unknown, "MicroLabel"); why.Name = "RailFrame"; why.AutowrapMode = TextServer.AutowrapMode.WordSmart; left.AddChild(why);
        }
        var right = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; right.AddThemeConstantOverride("separation", 0); row.AddChild(right);
        IReadOnlyList<int> open = s.Displaced(orbit).Keys.OrderBy(p => p).ToArray();
        const int shown = 120;
        right.AddChild(ChromeWidgets.Text(s.Residuals[orbit].NotHome == null ? "Unfinished positions: unknown" : $"Unfinished positions, in position-id order: {open.Count}", "MicroLabel"));
        // The acceptance run of 8 December 2026 (A11): "… and n more" led nowhere. A button lists every unfinished
        // position in a scrolled box, and lists the first ones again.
        bool every = ListedAll == orbit && open.Count > shown;
        Label list = ChromeWidgets.Text(string.Join("  ", (every ? open : open.Take(shown)).Select(OrbitAtlas.Position)) + (!every && open.Count > shown ? $"  … and {open.Count - shown} more" : ""), "ReadoutLabel");
        list.Name = "UnfinishedPositions"; list.AutowrapMode = TextServer.AutowrapMode.WordSmart; list.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        if (every)
        {
            var scroll = new ScrollContainer { Name = "UnfinishedScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsHorizontal = SizeFlags.ExpandFill };
            scroll.CustomMinimumSize = new Vector2(0, list.GetLineHeight() * 4); scroll.AddChild(list); right.AddChild(scroll);
        }
        else { list.MaxLinesVisible = 4; right.AddChild(list); }
        if (open.Count > shown)
        {
            Button all = ChromeWidgets.Tool(every ? $"Show the first {shown}" : $"Show all {open.Count}", every ? "List the first unfinished positions only" : "List every unfinished position of " + OrbitAtlas.Name(orbit));
            all.Name = "UnfinishedAll"; all.SizeFlagsHorizontal = SizeFlags.ShrinkBegin;
            all.Pressed += () => { ListedAll = every ? null : orbit; Refresh(); };
            right.AddChild(all);
        }
        Label seeds = ChromeWidgets.Text($"Its seed touches: {Names(facts.Touches)}\nTouched by the seeds of: {Names(s.Atlas.TouchedBy(orbit))}", "MicroLabel");
        seeds.AutowrapMode = TextServer.AutowrapMode.WordSmart; seeds.AddThemeColorOverride("font_color", t.C("text.dim")); right.AddChild(seeds);
        return inset;
    }

    // A held orbit key followed by two digits selects the working orbit. While the key is held the digits are the
    // rail's, and the rail says so beside its label: no key changes meaning silently.
    // A23: the row arms the same jump with no key held. It lets go after its second digit, on Esc, before a key that
    // a text field would take, and when the rail is not on screen to say it. K2 P0 (R4 of ADR-D03's acceptance): so does
    // the held key's jump, except that Esc is not the rail's then; and the key's release ends its jump whatever modifiers
    // are down, so that no later digit is the rail's.
    public override void _Input(InputEvent @event)
    {
        if (source.Sample == null) return; // K2 gap package 5: orbit.jump is a sample's row still, and a solve's keys are the views'.
        if (@event is not InputEventKey key) return;
        if (!IsVisibleInTree()) { if (Jump.Held) { Armed.Release(); Refresh(); } return; }
        if (Jump.Held && key.Pressed)
        {
            bool escape = Armed.Armed && key.PhysicalKeycode == Key.Escape;
            if (escape || GetViewport().GuiGetFocusOwner() is LineEdit or TextEdit)
            {
                Armed.Release(); Refresh();
                if (escape) GetViewport().SetInputAsHandled();
                return;
            }
        }
        bool alone = !key.CtrlPressed && !key.AltPressed && !key.ShiftPressed && !key.MetaPressed;
        if (key.PhysicalKeycode == Key.O && (alone || (!key.Pressed && Armed.KeyDown)))
        {
            if (key.Pressed && GetViewport().GuiGetFocusOwner() is LineEdit or TextEdit) return;
            if (key.Pressed && !key.Echo) Armed.Hold(); else if (!key.Pressed) Armed.Release();
            if (!key.Echo) Refresh();
            GetViewport().SetInputAsHandled(); return;
        }
        if (!Jump.Held || !key.Pressed) return;
        int digit = key.PhysicalKeycode >= Key.Key0 && key.PhysicalKeycode <= Key.Key9 ? (int)(key.PhysicalKeycode - Key.Key0) : key.PhysicalKeycode >= Key.Kp0 && key.PhysicalKeycode <= Key.Kp9 ? (int)(key.PhysicalKeycode - Key.Kp0) : -1;
        if (digit < 0) return;
        GetViewport().SetInputAsHandled();
        if (!key.Echo) Type(digit);
    }

    // K2 P0 (R4 of ADR-D03's acceptance): a held orbit key is let go when the window loses the focus, because its release
    // then never arrives. A jump that its row armed holds no key and stays.
    public override void _Notification(int what)
    {
        if ((what == NotificationWMWindowFocusOut || what == NotificationApplicationFocusOut) && Jump.Held && !Armed.Armed) { Armed.Release(); Refresh(); }
    }

    // The same jump for a host that feeds the digits itself (a test, a key map).
    public void Type(int digit)
    {
        if (Armed.Digit(digit) is { } orbit) Safe.Raise(Command, "orbit.switch", OrbitAtlas.Name(orbit));
        Refresh();
    }

    /// <summary>A23: the jump's row. The rail shows the armed jump as it shows the held key.</summary>
    public void Arm() { Armed.Arm(); Refresh(); }

    // Why the orbit's frame is unknown, or null. The reason is a count of the solving numerals, so with them undefined the
    // rail does not give it (ADR-D02.6).
    // An open solve has no such reading (P4.10): its host names no frame that is not known, and its rail says nothing of one.
    private string? FrameLine(int orbit) => Undefined || source.Sample == null || Demo.State.Residuals[orbit].FrameUnknown is not { } reason ? null : "Frame unknown: " + reason;

    public string Tip(int orbit)
    {
        // The hover text opens right under the cells, where the question stands and is pressed.
        if (source.Question != null) return "";
        if (source.Tip(orbit, cells.OnLock) is { } own) return own;
        SolvingState s = Demo.State; OrbitFacts f = s.Atlas.Orbits[orbit]; OrbitResidual r = s.Residuals[orbit];
        // The acceptance run of 8 December 2026 (A11, A12): the residual in the strip's words ("n of N not exact"),
        // where the Inspector read "Not at Home", and the cell's state: working, Next, solved or open.
        string state = RailStates.Words(OrbitRailModel.Cells(s, ByOrbitId).Single(cell => cell.Orbit == orbit), s);
        return $"{OrbitAtlas.Name(orbit)} · {f.Orientation} · {f.Pieces} pieces\n{state} ({SolvingDemo.Mark}){(FrameLine(orbit) is { } unknown ? "\n" + unknown : "")}\nLock: {Protections.Words(r.Protection)}\nIts seed touches: {Names(f.Touches)}\nTouched by the seeds of: {Names(s.Atlas.TouchedBy(orbit))}";
    }

    // The acceptance run of 8 December 2026 (A12): every cell's state, one line a cell, for the screen's text beside
    // the lock lines, which keep their form.
    // Off the lattice the rail is undefined, and so are its cells' states.
    public string StateWords => string.Join("\n", Cells().Select(cell => source.Words(cell) ?? (Undefined ? cell.Id + " · " + Numeral.Undefined.Word : RailStates.Words(cell, Demo.State))));
}

// The 35 cells, drawn as one control.
internal sealed partial class RailCells : Control, ITipPart, IKeepsKeys
{
    private readonly OrbitRail rail; private readonly Func<TokenSet> tokens;
    // The half side of the box a cell's group glyph is drawn in.
    public const int GlyphRadius = 5;
    // The length of a tick of the tick arm (D17), at each edge of the rail.
    public const int TickLength = 4;
    public int? Hover { get; private set; }
    // K2 gap package 5: whether the pointer is over the lower part of the cell, which is its lock in an open solve.
    public bool OnLock { get; private set; }

    public RailCells(OrbitRail rail, Func<TokenSet> tokens)
    {
        this.rail = rail; this.tokens = tokens; Name = "RailCells"; MouseFilter = MouseFilterEnum.Stop; SizeFlagsHorizontal = SizeFlags.ExpandFill;
        // The keyboard comes to the cells of an open solve by F7 or Tab. A press of the pointer leaves it where it is (Q2.2).
        if (rail.Source.Sample == null)
        {
            FocusMode = FocusModeEnum.All; MouseEntered += () => { if (!HasFocus()) FocusMode = FocusModeEnum.None; }; MouseExited += () => FocusMode = FocusModeEnum.All;
            FocusEntered += () => { at = rail.Cells().FirstOrDefault(cell => cell.Working)?.Orbit ?? at ?? rail.Cells()[0].Orbit; QueueRedraw(); }; FocusExited += QueueRedraw;
        }
        MouseExited += () => { Hover = null; OnLock = false; TooltipText = ""; QueueRedraw(); };
        // D5 (D03-E-07): an orbit's cell drags into the editor as its typed reference.
        ScriptDrag.Source(this, at => At(at) is int orbit ? SixCsService.Reference("orbit", OrbitAtlas.Name(orbit)) : null);
    }

    // The hover text that is up, read again: it is set when the pointer enters a cell and would keep an older reading.
    public void Retip() { if (Hover is { } orbit) TooltipText = rail.Tip(orbit); }

    private float Step => Size.X / OrbitAtlas.Count;
    public Rect2? CellOf(int? orbit)
    {
        var all = rail.Cells(); for (int i = 0; i < all.Count; i++) if (orbit is { } one ? all[i].Orbit == one : all[i].Working) return GetGlobalTransform() * new Rect2(i * Step, 0, Step, Size.Y);
        return null;
    }
    private int? AtIndex(Vector2 at)
    {
        var all = rail.Cells(); (_, float name, int? working) = Names(all);
        return at.Y >= 0 && at.Y <= Size.Y ? RailTicks.At(at.X, at.Y < FontSize + 2, all.Count, working, name, Size.X) : null;
    }
    private int? At(Vector2 at) => AtIndex(at) is { } i ? rail.Cells()[i].Orbit : null;
    public Rect2? TipPartAt(Vector2 at) => AtIndex(at) is { } i ? new Rect2(i * Step, 0, Step, Size.Y) : null;

    // Where a cell is narrower than its name the number stands alone: "O0" twice would name no orbit. Cut: the letters left out.
    private (int Cut, float Width, int? Working) Names(IReadOnlyList<RailCell> all)
    {
        Font font = GetThemeFont("font", "MicroLabel"); int? working = null;
        float Wide(int from) => all.Count > 0 ? font.GetStringSize(all[0].Id[from..], HorizontalAlignment.Left, -1, FontSize).X : 0;
        for (int i = 0; i < all.Count; i++) if (all[i].Working) working = i;
        int cut = Wide(0) > Step ? 1 : 0;
        return (cut, Wide(cut), working);
    }

    // Where a cell's three marks begin, below its track.
    private int FontSize => Math.Max(8, GetThemeFontSize("font_size", "MicroLabel") - 1);
    // ----- the keys of an open solve's rail -----

    private static readonly string[] Keys = ["O", "L", "Left", "Right", "Home", "End", "Enter", "Kp Enter"];
    // The cell that the keys are at.
    private int? at;
    public bool Keeps(string key) => rail.Source.Sample == null && Keys.Contains(key);
    private void Keyed(string key)
    {
        int[] orbits = rail.Cells().Select(cell => cell.Orbit).ToArray(); int now = Math.Max(0, Array.IndexOf(orbits, at ?? orbits[0]));
        switch (key)
        {
            case "O": rail.AskMap(); return;
            case "L": rail.Source.Lock(orbits[now]); return;
            case "Enter" or "Kp Enter": rail.Choose(orbits[now]); return;
            default: at = orbits[key switch { "Home" => 0, "End" => orbits.Length - 1, "Left" => Math.Max(0, now - 1), _ => Math.Min(orbits.Length - 1, now + 1) }]; QueueRedraw(); return;
        }
    }

    private bool LockAt(Vector2 at) => rail.Source.Locks && at.Y >= FontSize + 2 + 21;

    public override void _GuiInput(InputEvent @event)
    {
        if (@event is InputEventKey { Pressed: true, MetaPressed: false } key)
        {
            string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
            if (!Keeps(name)) return;
            AcceptEvent(); if (!key.Echo || name is "Left" or "Right") Keyed(name);
        }
        else if (@event is InputEventMouseMotion motion)
        {
            int? now = At(motion.Position); bool onLock = now != null && LockAt(motion.Position);
            if (now != Hover || onLock != OnLock) { Hover = now; OnLock = onLock; TooltipText = now is { } o ? rail.Tip(o) : ""; QueueRedraw(); }
        }
        else if (@event is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left } click && At(click.Position) is { } orbit) { if (LockAt(click.Position)) rail.Source.Lock(orbit); else rail.Choose(orbit); AcceptEvent(); }
    }

    public override void _Draw()
    {
        using var lap = Laps.On ? Laps.In($"rail, drawn {Size.X:0}x{Size.Y:0} {Step:0.0}") : default;
        TokenSet t = tokens(); var all = rail.Cells(); float step = Step, h = Size.Y; OrbitAtlas atlas = rail.Source.Atlas;
        Font font = GetThemeFont("font", "MicroLabel"); int fontSize = FontSize;
        // What is of the state before a change is drawn as that until the next reading.
        Color Ink(string token) => t.C(rail.Source.Earlier ? "state.stale" : token);
        (int cut, float name, int? working) = Names(all);
        // Static facts of the hovered cell only: never lit from the state.
        IReadOnlyList<int> touches = Hover is { } hv ? atlas.Orbits[hv].Touches : Array.Empty<int>(), touchedBy = Hover is { } hw ? atlas.TouchedBy(hw) : Array.Empty<int>();
        for (int i = 0; i < all.Count; i++)
        {
            RailCell cell = all[i]; float x = i * step; var box = new Rect2(x + 1, 1, step - 2, h - 2); float mid = x + step / 2;
            Laps.Step("names");
            float line = fontSize + 2;
            if (RailTicks.Named(i, working, name, step) && NumberKeeper.Whole(this, font, fontSize, cell.Id[cut..], RailTicks.From(i, name, step, Size.X)))
                DrawString(font, new Vector2(RailTicks.From(i, name, step, Size.X), line - 1), cell.Id[cut..], HorizontalAlignment.Left, -1, fontSize, t.C("rail.cell.id"));
            Laps.Step("glyph");
            // D15: the orientation glyph, the placeholder instrument, in the box of the rail's own group glyph; a
            // pixel higher, so its ticks end above the track.
            if (!(rail.Instruments && InstrumentRoles.Orientation(cell.Group) is { } role && InstrumentGlyphs.Draw(this, new Vector2(mid, line + 6), role, t, GlyphRadius)))
                Group(cell.Group, new Vector2(mid, line + 7), GlyphRadius, t.C("rail.cell.group"));
            // The residual level: length carries quantity. Unknown is hatched, apart from an empty track. K2 P0 (R2), P4.10: an orbit
            // with a piece whose frame is not known has a ring of its own after the track, and its tip says why. Only the sample
            // knows of one: the host of an open solve tells none, and its hatch says that the number is not known.
            Laps.Step("track");
            bool frameless = rail.Source.Sample != null && cell.Status == "unknown_frame" && !rail.Undefined && step > 14;
            var track = new Rect2(x + 3, line + 15, step - (frameless ? 12 : 6), 4);
            if (frameless) DrawArc(new Vector2(x + step - 5, line + 17), 2, 0, Mathf.Tau, 10, t.C("rail.status.unknown_frame"), 1, true);
            DrawRect(track, t.C("panel.border"), false, 1);
            if (cell.Level is { } level && !rail.Undefined) { if (level > 0) DrawRect(new Rect2(track.Position, new Vector2(Math.Max(2, track.Size.X * (float)level), track.Size.Y)), Ink("rail.status." + (cell.Status == "permitted_residual" ? "permitted_residual" : "open"))); }
            else for (float hx = track.Position.X; hx < track.End.X - 1; hx += 4) DrawLine(new Vector2(hx, track.End.Y), new Vector2(Math.Min(hx + 4, track.End.X), track.Position.Y), t.C(rail.Undefined ? Numeral.Undefined.Role : "rail.status.unknown_frame"), 1);
            Laps.Step("marks");
            // Three separate marks in three fixed places: solved, lock, Next.
            float my = line + 27, third = (step - 4) / 3;
            if (cell.Solved) { Vector2 c = new(x + 2 + third * .5f, my); DrawPolyline(new[] { c + new Vector2(-3, 0), c + new Vector2(-1, 2.5f), c + new Vector2(3.5f, -3) }, Ink("rail.cell.solved"), 1.6f, true); }
            // An open padlock stands under the pointer only: there a press locks (rail.Source.Lock).
            if (cell.Lock != OrbitLock.None || OnLock && rail.Source.Locks && Hover == cell.Orbit) Padlock(this, new Vector2(x + 2 + third * 1.5f, my), cell.Protection,
                // ADR-D01 revision 7, section 10: in a solve a lock has the colour of the lock layers, here as in the map and the list.
                rail.Source.Sample != null ? Ink : _ => Ink(cell.Lock == OrbitLock.None ? "lock.layer.open" : "lock.layer.closed"), cell.Lock == OrbitLock.Partial);
            if (cell.Next) StripGlyphs.Draw(this, "next", new Vector2(x + 2 + third * 2.5f, my), 7, t.C("rail.cell.next"), 1.2f);
            if (cell.Working) { DrawRect(box, Ink("rail.cell.working"), false, 1); DrawRect(new Rect2(x + 1, h - 3, step - 2, 2), Ink("rail.cell.working")); }
            if (rail.Expanded == cell.Orbit) DrawLine(new Vector2(mid - 3, h - 5), new Vector2(mid + 3, h - 5), t.C("rail.cell.id"), 1);
            if (Hover == cell.Orbit) DrawRect(box, t.C("strip.link"), false, 1);
            if (HasFocus() && at == cell.Orbit) DrawRect(box, t.C("focus.ring"), false, t.Px("focus.width"));
            if (touches.Contains(cell.Orbit)) DrawLine(new Vector2(x + 3, 1), new Vector2(x + step - 3, 1), t.C("strip.link"), 2);
            if (touchedBy.Contains(cell.Orbit)) DrawLine(new Vector2(x + 3, h - 1), new Vector2(x + step - 3, h - 1), t.C("strip.link"), 2);
            // D17: the tick arm. A tick at the cell's left boundary, at the rail's top and bottom edges.
            if (rail.Ticks && RailTicks.Before(i))
            {
                DrawLine(new Vector2(x, 0), new Vector2(x, TickLength), t.C("rail.cell.id"), 1);
                DrawLine(new Vector2(x, h - TickLength), new Vector2(x, h), t.C("rail.cell.id"), 1);
            }
        }
    }

    // One glyph kind per group type: trivial, C2, C5, D5, A5.
    private void Group(string group, Vector2 c, float r, Color colour)
    {
        Vector2[] Pentagon(float radius) => Enumerable.Range(0, 6).Select(k => c + new Vector2(Mathf.Sin(k * Mathf.Tau / 5), -Mathf.Cos(k * Mathf.Tau / 5)) * radius).ToArray();
        switch (group)
        {
            case "trivial": DrawCircle(c, 1.4f, colour); break;
            case "C2": DrawLine(c + new Vector2(-r, 0), c + new Vector2(r, 0), colour, 1, true); DrawCircle(c + new Vector2(-r, 0), 1.6f, colour); DrawCircle(c + new Vector2(r, 0), 1.6f, colour); break;
            case "C5": DrawPolyline(Pentagon(r), colour, 1, true); break;
            case "D5": DrawPolyline(Pentagon(r), colour, 1, true); DrawLine(c + new Vector2(0, -r), c + new Vector2(0, r), colour, 1, true); break;
            default: Vector2[] p = Pentagon(r); DrawPolyline(p, colour, 1, true); DrawPolyline(new[] { p[0], p[2], p[4], p[1], p[3], p[0] }, colour, 1, true); break;
        }
    }

    // ADR-D01.65: a whole-orbit lock is a closed, filled padlock. A partial lock is open, a little wider, with each kind's
    // mark in its own place in the body: positions a dot on the left, identities a bar in the middle, a block a square
    // on the right. Place and shape both tell the kinds apart.
    // on: who draws it, the rail or the map. partly: layers hold a part of the orbit, of which the plan does not say the kinds.
    internal static void Padlock(CanvasItem on, Vector2 c, ProtectionKinds kinds, Func<string, Color> ink, bool partly = false)
    {
        void DrawRect(Rect2 rect, Color colour, bool filled = true, float width = -1) => on.DrawRect(rect, colour, filled, width);
        void DrawArc(Vector2 centre, float radius, float from, float to, int points, Color colour, float width, bool smooth) => on.DrawArc(centre, radius, from, to, points, colour, width, smooth);
        void DrawCircle(Vector2 centre, float radius, Color colour) => on.DrawCircle(centre, radius, colour);
        void DrawLine(Vector2 from, Vector2 to, Color colour, float width) => on.DrawLine(from, to, colour, width);
        if (kinds.HasFlag(ProtectionKinds.Orbit))
        {
            Color whole = ink("rail.lock.whole");
            DrawRect(new Rect2(c + new Vector2(-3, -.5f), new Vector2(6, 4.5f)), whole); DrawArc(c + new Vector2(0, -.5f), 2.2f, Mathf.Pi, Mathf.Tau, 8, whole, 1.2f, true);
            return;
        }
        Color colour = ink("rail.lock.partial");
        var body = new Rect2(c + new Vector2(-4, -.5f), new Vector2(8, 5));
        DrawRect(body, colour, false, 1); DrawArc(c + new Vector2(2.6f, -.5f), 2.2f, Mathf.Pi, Mathf.Tau, 8, colour, 1.2f, true);
        float y = body.Position.Y + body.Size.Y / 2;
        if (partly && kinds == ProtectionKinds.None) DrawRect(new Rect2(body.Position + new Vector2(0, body.Size.Y / 2), new Vector2(body.Size.X, body.Size.Y / 2)), colour);
        if (kinds.HasFlag(ProtectionKinds.Position)) DrawCircle(new Vector2(c.X - 2.1f, y), .9f, colour);
        if (kinds.HasFlag(ProtectionKinds.Identity)) DrawLine(new Vector2(c.X, y - 1.4f), new Vector2(c.X, y + 1.4f), colour, 1);
        if (kinds.HasFlag(ProtectionKinds.Block)) DrawRect(new Rect2(c.X + 1.3f, y - .9f, 1.8f, 1.8f), colour);
    }

    // The locks in words, cell by cell (ADR-D01.65), for the screen text: drawn marks are spelled as their tooltips are.
    public string LockWords => string.Join("\n", OrbitRailModel.Lines(rail.Cells(), rail.NamesAll));
}
