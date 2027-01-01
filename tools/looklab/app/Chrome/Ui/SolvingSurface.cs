using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The solving surface on the body of the locked pair (ADR-D01 revision 4, items 62 and 63): the relationship
// strip on the pair's shared edge, and the anchors it links to in the two views.

// A control on the seam between Global and Local is told which way the seam runs.
public interface IPairSeam { void Arrange(bool vertical); }

// The instruments of the strip: one glyph per item, the same in the strip and on its anchor.
public static class StripGlyphs
{
    public static string Token(string slot) => slot == "next" ? "strip.next" : "strip.cell." + slot;

    public static void Draw(CanvasItem on, string slot, Vector2 centre, float size, Color colour, float width = 1.5f)
    {
        float r = size / 2;
        switch (slot)
        {
            case "target":      // a ring with a centre: a position
                on.DrawArc(centre, r, 0, Mathf.Tau, 24, colour, width, true); on.DrawCircle(centre, r * .28f, colour); break;
            case "occupant":    // a filled cell: what sits there
                on.DrawRect(new Rect2(centre - new Vector2(r, r) * .72f, new Vector2(r, r) * 1.44f), colour); break;
            case "wanted":      // an outlined diamond: a piece that is looked for
                on.DrawPolyline(new[] { centre + new Vector2(0, -r), centre + new Vector2(r, 0), centre + new Vector2(0, r), centre + new Vector2(-r, 0), centre + new Vector2(0, -r) }, colour, width, true); break;
            case "buffer_a": case "buffer_b":   // a bracket, single for A and double for B
                Bracket(on, centre, r, colour, width);
                if (slot == "buffer_b") Bracket(on, centre, r * .5f, colour, width);
                break;
            case "target_frame":    // two axes
                on.DrawLine(centre + new Vector2(-r, r), centre + new Vector2(-r, -r), colour, width, true); on.DrawLine(centre + new Vector2(-r, r), centre + new Vector2(r, r), colour, width, true);
                on.DrawLine(centre + new Vector2(-r, r), centre + new Vector2(r * .5f, -r * .5f), colour, width, true); break;
            case "residual":    // a delta
                on.DrawPolyline(new[] { centre + new Vector2(0, -r), centre + new Vector2(r, r * .85f), centre + new Vector2(-r, r * .85f), centre + new Vector2(0, -r) }, colour, width, true); break;
            default:            // Next: a bookmark
                on.DrawPolyline(new[] { centre + new Vector2(-r * .6f, -r), centre + new Vector2(r * .6f, -r), centre + new Vector2(r * .6f, r), centre + new Vector2(0, r * .4f), centre + new Vector2(-r * .6f, r), centre + new Vector2(-r * .6f, -r) }, colour, width, true); break;
        }
    }

    // K2 gap package 8: the marks of an open solve, the same in its strip and in the views (the owner's picks): a named position
    // is a frame, a buffer's with its letter, and the wanted piece is a dot. beside: the letter stands beside the frame.
    public static void Mark(CanvasItem on, Font font, string slot, Vector2 centre, float size, Color colour, float width = 1.5f, bool beside = false)
    {
        if (slot == "wanted") { on.DrawCircle(centre, size * .25f, colour); return; }
        on.DrawRect(new Rect2(centre - new Vector2(size, size) / 2, new Vector2(size, size)), colour, false, width);
        if (slot is "buffer_a" or "buffer_b")
            on.DrawString(font, centre + new Vector2(beside ? size * .65f : -size / 2, size * .28f), slot == "buffer_a" ? "A" : "B", HorizontalAlignment.Center, size, Math.Max(8, (int)(size * .8f)), colour);
    }

    private static void Bracket(CanvasItem on, Vector2 c, float r, Color colour, float width)
    {
        on.DrawPolyline(new[] { c + new Vector2(-r * .4f, -r), c + new Vector2(-r, -r), c + new Vector2(-r, r), c + new Vector2(-r * .4f, r) }, colour, width, true);
        on.DrawPolyline(new[] { c + new Vector2(r * .4f, -r), c + new Vector2(r, -r), c + new Vector2(r, r), c + new Vector2(r * .4f, r) }, colour, width, true);
    }
}

// One item of the strip: glyph, the owner's word, the value in the code face and a fact beside it.
internal sealed partial class StripCellView : PanelContainer, IKeepsKeys
{
    public StripCell Cell { get; private set; }
    private readonly Func<TokenSet> tokens; private readonly Control glyph; private readonly Label word, value, detail;
    private float flash; private bool hovered, held, stressed;
    // ADR-D03 B8: the cell's own tooltip, and the edge and the readout of a change the last command made (StripDelta).
    public string Tip { get; set; } = "";
    public const float HeldEdge = .6f;
    // The item that the solver pressed keeps the edge of the link.
    public void Stress(bool on) { stressed = on; QueueRedraw(); }
    public void Hold(string? fact) { held = fact != null; TooltipText = fact == null ? Tip : Tip + "\n" + fact; QueueRedraw(); }
    private Tween? flashTween;
    public event Action<string, bool>? Hover;
    public event Action<string>? Chosen;
    // K2: a role of an open solve is reached by Tab and pressed by Enter; a click leaves the keyboard where it is.
    public event Action<string>? Keyed;
    public bool Keeps(string key) => key is "Enter" or "Kp Enter" or "Space";
    public void Reached() { FocusMode = FocusModeEnum.All; MouseEntered += () => { if (!HasFocus()) FocusMode = FocusModeEnum.None; }; MouseExited += () => FocusMode = FocusModeEnum.All; FocusEntered += QueueRedraw; FocusExited += QueueRedraw; }

    // live: the cell of an open solve has the mark that the views have.
    public StripCellView(StripCell cell, Func<TokenSet> tokens, bool live = false)
    {
        Cell = cell; this.tokens = tokens; Name = "Strip_" + cell.Slot; MouseFilter = MouseFilterEnum.Stop; FocusMode = FocusModeEnum.None;
        AddThemeStyleboxOverride("panel", new StyleBoxEmpty());
        TokenSet t = tokens(); int pad = t.Px("space.2");
        var margin = new MarginContainer { MouseFilter = MouseFilterEnum.Ignore };
        foreach (string side in new[] { "left", "right" }) margin.AddThemeConstantOverride("margin_" + side, pad);
        foreach (string side in new[] { "top", "bottom" }) margin.AddThemeConstantOverride("margin_" + side, Math.Max(2, pad / 2));
        AddChild(margin);
        var row = new HBoxContainer { MouseFilter = MouseFilterEnum.Ignore }; row.AddThemeConstantOverride("separation", pad); margin.AddChild(row);
        glyph = new Control { CustomMinimumSize = new Vector2(t.Px("icon.small"), t.Px("icon.small")), MouseFilter = MouseFilterEnum.Ignore, SizeFlagsVertical = SizeFlags.ShrinkCenter };
        glyph.Draw += () =>
        {
            float size = Math.Min(glyph.Size.X, glyph.Size.Y) - 3;
            if (live) StripGlyphs.Mark(glyph, glyph.GetThemeDefaultFont(), Cell.Slot, glyph.Size / 2, size, Colour());
            else StripGlyphs.Draw(glyph, Cell.Slot, glyph.Size / 2, size, Colour());
        };
        row.AddChild(glyph);
        var column = new VBoxContainer { MouseFilter = MouseFilterEnum.Ignore, SizeFlagsHorizontal = SizeFlags.ExpandFill }; column.AddThemeConstantOverride("separation", 0); row.AddChild(column);
        word = ChromeWidgets.Text("", "MicroLabel"); column.AddChild(word);
        var line = new HBoxContainer { MouseFilter = MouseFilterEnum.Ignore }; line.AddThemeConstantOverride("separation", pad); column.AddChild(line);
        value = ChromeWidgets.Text("", "ReadoutLabel"); detail = ChromeWidgets.Text("", "DimLabel"); line.AddChild(value); line.AddChild(detail);
        MouseEntered += () => { hovered = true; QueueRedraw(); Safe.Raise(Hover, Cell.Slot, true); };
        MouseExited += () => { hovered = false; QueueRedraw(); Safe.Raise(Hover, Cell.Slot, false); };
        Set(cell);
    }

    private Color Colour() => tokens().C(Cell.State == "invalid" ? "state.invalid" : StripGlyphs.Token(Cell.Slot), Cell.State == "unset" ? .45f : 1);

    // With `undefined` (ADR-D02.6) the cell's numeral is numeral.undefined, said in its word, whatever the value.
    public void Set(StripCell cell, bool undefined = false, bool readings = false)
    {
        Cell = cell; TokenSet t = tokens();
        // The state is said in words too, never by colour alone.
        string mark = StripDelta.Mark(cell.State);
        word.Text = cell.Word + (mark.Length > 0 ? " · " + mark : "");
        word.AddThemeColorOverride("font_color", t.C(cell.State == "invalid" ? "state.invalid" : "text.dim"));
        // ADR-D03 B7 (ADR-D03.28): where the host turns readings on, a cell with a reading of its own (the Residual) shows
        // that sentence, wrapped inside the strip's width, in place of its value and detail.
        bool reads = readings && !undefined && cell.Reading != null;
        value.Text = undefined ? Numeral.Undefined.Word : reads ? cell.Reading! : cell.Value;
        value.AutowrapMode = reads ? TextServer.AutowrapMode.WordSmart : TextServer.AutowrapMode.Off;
        value.SizeFlagsHorizontal = reads ? SizeFlags.ExpandFill : SizeFlags.Fill;
        value.CustomMinimumSize = reads ? new Vector2(t.Px("strip.width") * .6f, 0) : Vector2.Zero;
        value.AddThemeColorOverride("font_color", t.C(undefined ? Numeral.Undefined.Role : cell.State == "unset" ? "text.dim" : "text.primary"));
        detail.Text = undefined || reads ? "" : cell.Detail; detail.Visible = !reads;
        glyph.QueueRedraw(); QueueRedraw();
    }

    // A strip change (motion row strip.change): the cell's edge shows once and settles. No motion when reduced.
    public void Flash(double seconds, double[] curve)
    {
        if (seconds <= 0) return;
        flashTween?.Kill();
        flash = 1;
        QueueRedraw();
        flashTween = CreateTween();
        flashTween.TweenMethod(Callable.From<float>(phase =>
        {
            flash = phase >= 1 || tokens().ReducedMotion ? 0 : (float)(1 - MotionTable.Ease(curve, phase));
            QueueRedraw();
        }), 0f, 1f, seconds);
    }

    public override void _Draw()
    {
        TokenSet t = tokens(); var all = new Rect2(Vector2.Zero, Size);
        if (Cell.State == "invalid") DrawRect(all.Grow(-1), t.C("state.invalid"), false, 1);
        else if (Cell.State == "unset") DrawDashedLine(new Vector2(2, Size.Y - 1), new Vector2(Size.X - 2, Size.Y - 1), t.C("panel.border"), 1, 3);
        if (hovered || stressed) DrawRect(all.Grow(-1), t.C("strip.link"), false, stressed ? 2 : 1);
        // ADR-D03 B8: the edge of a change stays, at a fixed strength, until the next command; the motion settles onto it.
        if (flash > 0 || held) DrawRect(all.Grow(-1), t.C(StripGlyphs.Token(Cell.Slot), Math.Max(flash, held ? HeldEdge : 0f)), false, 2);
        if (HasFocus()) DrawStyleBox(GetThemeStylebox("focus", "Button"), all);
    }

    public override void _GuiInput(InputEvent @event)
    {
        if (@event is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) { Safe.Raise(Chosen, Cell.Slot); AcceptEvent(); }
        else if (HasFocus() && @event.IsActionPressed("ui_accept")) { Safe.Raise(Chosen, Cell.Slot); Safe.Raise(Keyed, Cell.Slot); AcceptEvent(); }
    }
}

// The round of the ADR changes, P5 (ADR-D01.63): Next at the end of the open solve's strip, apart from the relation: the piece that the solver
// keeps for afterwards, and its three acts. Only these fill it, move it or let it go. Of a host that has no Next it shows nothing.
public sealed partial class NextSign : VBoxContainer
{
    private readonly IStripNext next; private readonly Label words; private readonly Button go, clear; private readonly VBoxContainer asks = new() { Name = "NextAsks", Visible = false };
    private PressQuestion? question; private Control? before;

    public NextSign(IStripNext next, TokenSet t)
    {
        this.next = next; Name = "NextSign"; AddChild(new HSeparator());
        var line = new HBoxContainer(); AddChild(line);
        Label sign = ChromeWidgets.Text("", "DimLabel"); ChromeIcons.Apply(sign, "library.state", t.Px("icon.small")); sign.AddThemeColorOverride("font_color", t.C(StripGlyphs.Token("next"))); line.AddChild(sign);
        words = ChromeWidgets.Text("", "MicroLabel"); (words.Name, words.AutowrapMode, words.SizeFlagsHorizontal) = ("NextWords", TextServer.AutowrapMode.WordSmart, SizeFlags.ExpandFill); line.AddChild(words);
        var acts = new HFlowContainer { Name = "NextActs" }; AddChild(acts);
        Button Act(string name, string text, string tip, Action press) { var button = new OwnedButton(name, text, tip); button.Pressed += press; acts.AddChild(button); return button; }
        Act("NextKeep", "Keep", "Keep the chosen piece for afterwards, in place of the one before (Shift+N)", next.KeepNext);
        go = Act("NextGo", "Use", "The kept piece becomes the Target (N)", next.ActivateNext); clear = Act("NextClear", "Let go", "Keep no piece (Alt+N)", next.ClearNext);
        AddChild(asks); Refresh();
    }

    public void Refresh()
    {
        Visible = next.KeepsNext; words.Text = "Next: " + next.NextWords; go.Disabled = clear.Disabled = next.Next == null;
        if (ReferenceEquals(question, next.Question)) return;
        Control? owner = GetViewport()?.GuiGetFocusOwner(); bool held = owner != null && asks.IsAncestorOf(owner), first = question == null;
        question = next.Question; SessionWidgets.Clear(asks); asks.Visible = question != null;
        if (question is not { } ask)
        {
            Control? to = before; before = null;
            if (held) Callable.From(() => { if (to != null && IsInstanceValid(to) && to.IsVisibleInTree()) to.GrabFocus(); }).CallDeferred();
            return;
        }
        if (first) before = owner;
        Label says = ChromeWidgets.Text(ask.Words); (says.AutowrapMode, says.SizeFlagsHorizontal) = (TextServer.AutowrapMode.WordSmart, SizeFlags.ExpandFill); asks.AddChild(says);
        var line = new HFlowContainer(); asks.AddChild(line); var stay = new AnswerButton("NextStay", ask.Leave, () => next.AnswerNext(false), () => next.AnswerNext(false));
        line.AddChild(stay); line.AddChild(new AnswerButton("NextYes", ask.Answers[0], () => next.AnswerNext(true), () => next.AnswerNext(false)));
        Callable.From(() => { if (IsInstanceValid(stay) && stay.IsVisibleInTree()) stay.GrabFocus(); }).CallDeferred();
    }
}

// The relationship strip: six items and the Next bookmark at its end, on the seam of the pair.
public sealed partial class RelationStrip : PanelContainer, IPairSeam
{
    // K2 gap package 8: the sample or the open solve gives the cells and says what a press comes to.
    private readonly IStripSource source;
    // The sample's solve. A live strip has none, so nothing of the sample can stand in it.
    public SolvingDemo Demo => source.Sample ?? throw new InvalidOperationException("the strip of an open solve has no sample");
    public const string NoteName = "StripNote", AgainName = "StripNameAgain";
    private Label? note; private Button? again; private SetupWaysView? ways; private NextSign? kept;
    public MotionTable? Motions { get; set; }
    private readonly Func<TokenSet> tokens; private readonly Func<string, double> seconds;
    private readonly Dictionary<string, StripCellView> cells = new(StringComparer.Ordinal);
    private readonly Dictionary<string, RoleEntry> entries = new(StringComparer.Ordinal);
    private BoxContainer box = new VBoxContainer(); private bool vertical = true; private bool expanded; private string built = "";
    private Button? demoChip; private Label? problems; private Control? classes;
    // The item under the pointer, for the anchors' link; null when none.
    public string? Linked { get; private set; }
    public event Action? LinkChanged;
    // A click on an item asks for its command: (command, argument).
    public event Action<string, string?>? Command;
    public event Action? DemoNext;
    public IReadOnlyList<string> Slots => cells.Keys.ToArray();
    public string Said(string slot) => cells[slot].Cell.Word + " " + ((Reads ? cells[slot].Cell.Reading : null) ?? cells[slot].Cell.Value + " " + cells[slot].Cell.Detail) + " " + cells[slot].Cell.State;
    // ADR-D03 B7, B8: the cells read their sentences (the Residual's), and a changed cell keeps its edge and holds the
    // change in its hover readout. Off, the strip is ADR-D01's; a host with ADR-D03's surfaces turns it on.
    public bool Reads { get => reads; set { if (reads == value) return; reads = value; Refresh(false); } }
    private bool reads;
    public bool Expanded => expanded;
    // ADR-D02.6: with Jumble on and pieces off the lattice the strip shows numeral.undefined as a whole; the host
    // switches it on the exact lattice flag (JumbleNumerals), never on N.
    public bool Undefined { get; private set; }
    public void SetUndefined(bool on) { if (Undefined == on) return; Undefined = on; Refresh(false); }

    public RelationStrip(SolvingDemo demo, Func<TokenSet> tokens, Func<string, double> seconds) : this(new SampleStrip(demo), tokens, seconds)
    {
        demo.Settled += () => { if (IsInstanceValid(this)) Refresh(false); };
    }

    public RelationStrip(IStripSource source, Func<TokenSet> tokens, Func<string, double> seconds)
    {
        this.source = source; this.tokens = tokens; this.seconds = seconds; Name = "RelationStrip"; ThemeTypeVariation = "StripGround";
        source.Changed += () => { if (IsInstanceValid(this)) Refresh(true); };
        Refresh(false);
    }

    public void Arrange(bool vertical) { if (this.vertical != vertical) { this.vertical = vertical; built = ""; Refresh(false); } }
    public void ToggleResidual() { expanded = !expanded; built = ""; Refresh(false); }

    public void Refresh(bool changed)
    {
        TokenSet t = tokens(); IReadOnlyList<StripCell> now = source.Cells();
        if (source.Sample == null) { Live(t, now); return; }
        SolvingState state = Demo.State;
        string key = (vertical ? "v" : "h") + t.GetHashCode() + (expanded ? "x" : "");
        if (key != built) Build(t, now);
        built = key;
        foreach (StripCell cell in now)
        {
            cells[cell.Slot].Set(cell, Undefined, Reads);
            cells[cell.Slot].Hold(Reads ? Demo.Delta?.Fact(cell.Slot) : null);
            if (changed && Demo.LastChanged.Contains(cell.Slot))
            {
                (double time, double[] curve) = Motions is { } table
                    ? table.Resolve(MotionUses.StripChange, t.System, t.ReducedMotion)
                    : (seconds(MotionUses.StripChange), t.System.Curves["linear"]);
                cells[cell.Slot].Flash(time, curve);
            }
        }
        demoChip!.Text = vertical ? state.Name : SolvingDemo.Mark + " · " + state.Name;
        Wrong();
        if (classes != null)
        {
            foreach (Node child in classes.GetChildren()) { classes.RemoveChild(child); child.QueueFree(); }
            // The acceptance run of 8 December 2026 (A11): no wrong buffer occupant is counted while no buffer is set.
            foreach ((string name, string numeral) in ResidualClasses.Of(state, state.Orbit))
            {
                var row = new HBoxContainer(); Label words = ChromeWidgets.Text(name, "MicroLabel"); words.SizeFlagsHorizontal = SizeFlags.ExpandFill; row.AddChild(words);
                Label number = ChromeWidgets.Text(Undefined ? Numeral.Undefined.Word : numeral, "ReadoutLabel");
                number.AddThemeColorOverride("font_color", t.C(Undefined ? Numeral.Undefined.Role : numeral == "unknown" ? "text.dim" : "text.primary")); row.AddChild(number);
                classes.AddChild(row);
            }
        }
    }

    public void Recolour() { built = ""; Refresh(false); }

    private void Wrong()
    {
        IReadOnlyList<TupleProblem> bad = source.Problems();
        problems!.Text = string.Join("\n", bad.Select(p => "invalid: " + p.Text)); problems.Visible = bad.Count > 0;
    }

    private void AddProblems(TokenSet t, int at)
    {
        problems = ChromeWidgets.Text("", "MicroLabel"); problems.Name = "TupleProblems"; problems.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        problems.AddThemeColorOverride("font_color", t.C("state.invalid")); box.AddChild(problems); box.MoveChild(problems, at);
    }

    private void Link(string slot, bool on)
    {
        string? to = on ? slot : Linked == slot ? null : Linked;
        if (to != Linked) { Linked = to; Safe.Raise(LinkChanged); }
    }

    // The strip of an open solve: one line for what the cells are of, the four cells, and the ways under the Target.
    private void Live(TokenSet t, IReadOnlyList<StripCell> now)
    {
        string key = "live" + t.GetHashCode();
        if (key != built)
        {
            var typed = entries.ToDictionary(one => one.Key, one => one.Value.Typed);
            foreach (Node child in GetChildren()) { RemoveChild(child); child.QueueFree(); }
            cells.Clear(); entries.Clear(); box = new VBoxContainer(); box.AddThemeConstantOverride("separation", 1); AddChild(box); CustomMinimumSize = new Vector2(t.Px("strip.width"), 0);
            var line = new HBoxContainer(); box.AddChild(line);
            note = ChromeWidgets.Text("", "MicroLabel"); note.Name = NoteName; note.AutowrapMode = TextServer.AutowrapMode.WordSmart; note.SizeFlagsHorizontal = SizeFlags.ExpandFill; line.AddChild(note);
            again = ChromeWidgets.Tool("Name again", "Name the same Target for the puzzle as it is now"); again.Name = AgainName; again.Pressed += source.NameAgain; line.AddChild(again);
            // The line has its height while there is nothing to say, so no cell moves.
            line.CustomMinimumSize = new Vector2(0, t.Px("control.height"));
            foreach (StripCell cell in now)
            {
                var view = new StripCellView(cell, tokens, live: true); view.Hover += Link; view.Chosen += source.Press; cells[cell.Slot] = view; box.AddChild(view);
                if (source.Roles is { } roles && IStripRoles.Is(cell.Slot))
                {
                    var entry = entries[cell.Slot] = new RoleEntry(cell.Slot, cell.Word, roles, t) { Typed = typed.GetValueOrDefault(cell.Slot, "") }; box.AddChild(entry);
                    view.Reached(); view.Keyed += _ => entry.Edit();
                }
                if (cell.Slot == "target" && source.Setup is { } setup) box.AddChild(ways = new SetupWaysView(setup, tokens));
            }
            if (source.Roles is { } both) box.AddChild(RoleEntry.Tools(both));
            kept = null; if (source.Bookmark is { } bookmark) box.AddChild(kept = new NextSign(bookmark, t));
            AddProblems(t, 1);
        }
        built = key;
        foreach (StripCell cell in now) { cells[cell.Slot].Tip = source.Tip(cell.Slot); cells[cell.Slot].Set(cell); cells[cell.Slot].Hold(null); cells[cell.Slot].Stress(source.Pressed == cell.Slot); if (entries.TryGetValue(cell.Slot, out RoleEntry? entry)) entry.Show(cell, source.Pressed == cell.Slot); }
        note!.Text = source.Note ?? ""; again!.Visible = source.Again; Wrong(); ways?.Refresh(); kept?.Refresh();
    }

    private void Build(TokenSet t, IReadOnlyList<StripCell> now)
    {
        foreach (Node child in GetChildren()) { RemoveChild(child); child.QueueFree(); }
        cells.Clear(); classes = null;
        box = vertical ? new VBoxContainer() : new HBoxContainer(); box.AddThemeConstantOverride("separation", vertical ? 1 : t.Px("space.2")); AddChild(box);
        CustomMinimumSize = vertical ? new Vector2(t.Px("strip.width"), 0) : Vector2.Zero;
        demoChip = new Button { Name = "DemoState", ThemeTypeVariation = "ToolButton", TooltipText = "Demo data, not the engine's: switch between the three demo states (F11)", ClipText = true, Alignment = HorizontalAlignment.Left };
        demoChip.AddThemeColorOverride("font_color", t.C("state.stale")); demoChip.Pressed += () => Safe.Raise(DemoNext);
        if (vertical) { Label mark = ChromeWidgets.Text(" " + SolvingDemo.Mark, "MicroLabel"); mark.Name = "DemoMark"; mark.AddThemeColorOverride("font_color", t.C("state.stale")); box.AddChild(mark); }
        box.AddChild(demoChip);
        foreach (StripCell cell in now)
        {
            if (cell.Slot == "next")
            {
                // Next is kept apart from the relation: a quiet bookmark at the strip's end.
                box.AddChild(new Control { SizeFlagsVertical = vertical ? SizeFlags.ExpandFill : SizeFlags.Fill, SizeFlagsHorizontal = vertical ? SizeFlags.Fill : SizeFlags.ExpandFill, MouseFilter = MouseFilterEnum.Ignore });
                box.AddChild(vertical ? new HSeparator() : new VSeparator());
            }
            var view = new StripCellView(cell, tokens);
            view.Tip = view.TooltipText = cell.Slot switch
            {
                "target" => "Target: a position. Click or press the key to step through the unfinished positions.",
                "occupant" => "Occupant: the piece that sits in the Target now.",
                "wanted" => "Wanted: the piece that belongs in the Target, and where it sits now. Under Home it is derived from the Target.",
                "buffer_a" => "Buffer A: a position, with its Occupant. Click to move it to the following unfinished position.",
                "buffer_b" => "Buffer B: a position, with its Occupant. Click to move it to the following unfinished position.",
                "target_frame" => "Target frame: Home or Captured. Click to change it.",
                "residual" => "Residual of the working orbit: positions not at Home. Click for the exact classes.",
                _ => "Next: a bookmarked piece. Click to activate it.",
            };
            view.Hover += Link;
            view.Chosen += Choose;
            cells[cell.Slot] = view; box.AddChild(view);
            // ADR-D01.68: the setup slot sits under the Target cell; its buttons ask for their commands like the cells.
            if (cell.Slot == "target" && Demo.Setup is { } setup)
            {
                var slot = new SetupSlotView(setup, tokens);
                // The acceptance run of 8 December 2026 (A8): the slot reads the draft, so a row's fill button is off
                // with its reason before any press.
                slot.Draft = Demo.Draft;
                slot.Command += (command, argument) => Safe.Raise(Command, command, argument);
                box.AddChild(slot);
            }
            if (cell.Slot == "residual" && expanded)
            {
                classes = new VBoxContainer { Name = "ResidualClasses" }; var inset = new MarginContainer();
                inset.AddThemeConstantOverride("margin_left", t.Px("space.3")); inset.AddThemeConstantOverride("margin_right", t.Px("space.2")); inset.AddChild(classes); box.AddChild(inset);
            }
        }
        AddProblems(t, vertical ? 2 : 1);
    }

    private void Choose(string slot)
    {
        switch (slot)
        {
            case "target": case "occupant": case "wanted": Safe.Raise(Command, "target.current.set", "next"); break;
            case "buffer_a": Safe.Raise(Command, "buffer.assign", "A:next"); break;
            case "buffer_b": Safe.Raise(Command, "buffer.assign", "B:next"); break;
            case "target_frame": Safe.Raise(Command, "target.frame.set", null); break;
            case "residual": ToggleResidual(); break;
            default: Safe.Raise(Command, "target.next.activate", null); break;
        }
    }
}

// The anchors of the strip in one view. Position anchors (Target, A, B) stay on positions; piece anchors (Wanted,
// Next) sit where the piece sits now, so they move when it moves. Each sits where the view's own projection puts
// its point (StripAnchors), so it stays on its geometry when the camera turns; with no projection none is drawn.
public sealed partial class AnchorLayer : Control
{
    private readonly RelationStrip strip; private readonly Func<TokenSet> tokens; private readonly bool marker; private readonly Func<Vector2> seam;
    // The view's projection of a position of an orbit, as a place from 0 to 1: set by the host.
    public Func<int, int, (double X, double Y)?>? Project { get; set; }
    private string drawn = "";
    // The grip marker of the Local view takes the route's pattern: broken for Draft, whole for Direct. Null draws none.
    public Func<bool>? GripDraft { get; set; }

    // marker: the smaller marks of the Global view. seam: the point of this view's edge that lies on the seam, 0 to 1.
    public AnchorLayer(RelationStrip strip, Func<TokenSet> tokens, bool marker, Func<Vector2> seam)
    {
        this.strip = strip; this.tokens = tokens; this.marker = marker; this.seam = seam; Name = "AnchorLayer"; MouseFilter = MouseFilterEnum.Ignore;
        SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        strip.Demo.Changed += Again; strip.LinkChanged += Again;
        TreeExiting += () => { strip.Demo.Changed -= Again; strip.LinkChanged -= Again; };
    }

    private void Again() { if (IsInstanceValid(this)) QueueRedraw(); }

    // Where each anchor is, by slot: (place in the view from 0 to 1, on a piece).
    public IReadOnlyDictionary<string, (Vector2 At, bool OnPiece)> Anchors() =>
        StripAnchors.Of(strip.Demo.State, Project).ToDictionary(a => a.Key, a => (new Vector2((float)a.Value.X, (float)a.Value.Y), a.Value.OnPiece), StringComparer.Ordinal);

    // The camera turns without a change of the state: the anchors are placed again each frame and drawn again when
    // one has moved by half a pixel.
    private string Placed() => string.Join(";", Anchors().OrderBy(a => a.Key, StringComparer.Ordinal).Select(a => $"{a.Key}:{Mathf.Round(a.Value.At.X * Size.X * 2)},{Mathf.Round(a.Value.At.Y * Size.Y * 2)}"));
    public override void _Process(double delta) { if (Project != null && IsVisibleInTree() && Placed() != drawn) QueueRedraw(); }

    public override void _Draw()
    {
        drawn = Placed();
        TokenSet t = tokens(); float size = t.Px("icon.small") * (marker ? .8f : 1.2f);
        if (GripDraft is { } route)
        {
            bool draft = route(); float grip = size * 2.2f;
            RouteMark.Draw(this, new Rect2(Size / 2 - new Vector2(grip, grip) / 2, new Vector2(grip, grip)), draft, t.C(draft ? "mark.route.draft" : "mark.route.direct"), 2);
        }
        foreach (var anchor in Anchors())
        {
            Vector2 at = anchor.Value.At * Size; bool linked = strip.Linked == anchor.Key || (strip.Linked == "occupant" && anchor.Key == "target");
            Color colour = t.C("anchor." + anchor.Key);
            // A piece anchor is drawn around the position it sits on, so both stay readable in one place.
            float mine = anchor.Value.OnPiece ? size * 1.7f : size;
            if (linked) { DrawLine(seam() * Size, at, t.C("strip.link"), 1, true); DrawArc(at, mine * .95f, 0, Mathf.Tau, 32, t.C("strip.link"), 1, true); }
            DrawCircle(at, mine * .5f + 2, t.C("window.background", anchor.Value.OnPiece ? 0 : .55f));
            StripGlyphs.Draw(this, anchor.Key, at, mine, colour, linked ? 2.2f : 1.6f);
        }
    }
}
