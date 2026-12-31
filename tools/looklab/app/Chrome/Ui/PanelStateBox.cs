using System;
using Godot;

namespace Magic600.Chrome;

// Holds a dock panel's content and shows the panel's state (ADR-D01.33): empty, loading and error take the
// content's place with a word, a glyph and the reason; stale and busy keep the content under a banner. Nothing
// here moves: a loading or busy panel has no spinner.
// ADR-D03.10, where the host turns two axes on (PanelStates.TwoAxes): the content axis draws here and the activity
// axis on the panel's tab (PanelTabs). Empty, loading and error draw whole on the ground plate: the glyph, the word,
// the reason and the action. Stale keeps its line and draws stripes over the content, which stays in use under
// them. Busy draws nothing here, so a stale panel can be busy as well.
public sealed partial class PanelStateBox : VBoxContainer
{
    public string Id { get; }
    public Control Content { get; }
    public PanelCondition Condition => states.Of(Id).Condition;
    private readonly PanelStates states; private readonly Func<TokenSet> tokens;
    private readonly PanelContainer banner = new() { Name = "PanelStateBanner", ThemeTypeVariation = "BarBottom", Visible = false };
    private readonly HBoxContainer row = new(); private readonly Control glyph; private readonly Label word, text; private readonly Button act;
    // ADR-D01.77: an empty state is a surface the art line paints, with a style of its own.
    private readonly PanelContainer place = new() { Name = "PanelStatePlace", ThemeTypeVariation = "EmptyState", Visible = false, SizeFlagsVertical = SizeFlags.ExpandFill };
    private readonly CenterContainer centre = new();
    private readonly Label placeText = new() { ThemeTypeVariation = "DimLabel", HorizontalAlignment = HorizontalAlignment.Center, AutowrapMode = TextServer.AutowrapMode.WordSmart };
    // ADR-D03.10: the plate's own glyph, word and action, and the layer that holds the stripes over the content. They
    // are made at the first refresh with two axes, so a host that never turns them on keeps the tree it had.
    private Control? plateGlyph; private Label? plateWord; private Button? plateAct; private MarginContainer? layers; private StaleStripes? stripes;
    public const string PlateSlot = "panel.plate.";

    public PanelStateBox(string id, Control content, PanelStates states, Func<TokenSet> tokens)
    {
        Id = id; Content = content; this.states = states; this.tokens = tokens; Name = "PanelState_" + id;
        SizeFlagsVertical = SizeFlags.ExpandFill; SizeFlagsHorizontal = SizeFlags.ExpandFill; AddThemeConstantOverride("separation", 0);
        glyph = new Control { CustomMinimumSize = new Vector2(18, 18), SizeFlagsVertical = SizeFlags.ShrinkCenter }; glyph.Draw += () => DrawGlyph(glyph);
        word = ChromeWidgets.Text("", "AccentLabel"); text = ChromeWidgets.Text("", "DimLabel", true); text.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        act = new Button { ThemeTypeVariation = "ToolButton", FocusMode = FocusModeEnum.None, Name = "PanelStateAction", Visible = false };
        act.Pressed += () => { if (PanelStates.Action(Condition) is { } action) states.Ask(Id, action); };
        banner.AddChild(row); row.AddChild(glyph); row.AddChild(word); row.AddChild(text); row.AddChild(act);
        placeText.CustomMinimumSize = new Vector2(160, 0); place.AddChild(centre); centre.AddChild(placeText);
        ChromeWidgets.Detach(content); AddChild(banner); AddChild(place); AddChild(content);
        states.Register(id); states.Changed += () => { if (IsInstanceValid(this)) Refresh(); };
        Refresh();
    }

    public void Refresh()
    {
        PanelState state = states.Of(Id); bool ready = state.Condition == PanelCondition.Ready, hides = PanelStates.HidesContent(state.Condition);
        bool two = states.TwoAxes, stale = state.Condition == PanelCondition.Stale;
        // ADR-D03.10: with two axes the banner is the stale line's alone, and the plate says the rest whole.
        banner.Visible = two ? stale : !ready; place.Visible = hides;
        if (IsInstanceValid(Content)) { Content.Visible = !hides; Content.Modulate = Content.Modulate with { A = stale && !two ? .55f : 1 }; }
        if (two) Layers(state, hides, stale);
        if (ready) return;
        word.Text = PanelStates.Word(state.Condition); text.Text = state.Text; text.TooltipText = state.Text; placeText.Text = state.Text;
        string? action = PanelStates.Action(state.Condition); act.Visible = action != null;
        if (action != null) { act.Text = char.ToUpperInvariant(action[0]) + action.Substring(1); act.TooltipText = action == "retry" ? "Try again" : "Bring the panel up to the committed state"; }
        glyph.QueueRedraw();
    }

    // ADR-D03.10: the plate and the stripes. The plate takes the glyph, the word and the action that the banner has in
    // the one-axis box; the content moves into a layer that lays the stripes over it. Each names its slot.
    private void Layers(PanelState state, bool hides, bool stale)
    {
        if (layers == null)
        {
            centre.RemoveChild(placeText);
            var column = new VBoxContainer { Name = "PanelPlate" };
            var head = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.Center };
            Control drawn = plateGlyph = new Control { CustomMinimumSize = new Vector2(18, 18), SizeFlagsVertical = SizeFlags.ShrinkCenter }; drawn.Draw += () => DrawGlyph(drawn);
            plateWord = ChromeWidgets.Text("", "AccentLabel"); plateWord.Name = "PanelPlateWord";
            head.AddChild(drawn); head.AddChild(plateWord);
            // The plate's action takes the keyboard focus, as every new control does (ADR-D03's focus rule).
            plateAct = new Button { ThemeTypeVariation = "ToolButton", Name = "PanelPlateAction", Visible = false, SizeFlagsHorizontal = SizeFlags.ShrinkCenter };
            plateAct.Pressed += () => { if (PanelStates.Action(Condition) is { } action) states.Ask(Id, action); };
            column.AddChild(head); column.AddChild(placeText); column.AddChild(plateAct); centre.AddChild(column);
            layers = new MarginContainer { Name = "PanelStateContent", SizeFlagsVertical = Content.SizeFlagsVertical, SizeFlagsHorizontal = Content.SizeFlagsHorizontal };
            foreach (string side in new[] { "margin_left", "margin_top", "margin_right", "margin_bottom" }) layers.AddThemeConstantOverride(side, 0);
            stripes = new StaleStripes(tokens) { Name = "PanelStale", Visible = false };
            int at = Content.GetIndex(); RemoveChild(Content); AddChild(layers); MoveChild(layers, at); layers.AddChild(Content); layers.AddChild(stripes);
        }
        layers.Visible = !hides; stripes!.Visible = stale;
        place.SetMeta("slot", hides ? PlateSlot + PanelStates.Id(state.Condition) : "");
        plateWord!.Text = PanelStates.Word(state.Condition);
        string? action = hides ? PanelStates.Action(state.Condition) : null; plateAct!.Visible = action != null;
        if (action != null) { plateAct.Text = char.ToUpperInvariant(action[0]) + action.Substring(1); plateAct.TooltipText = action == "retry" ? "Try again" : "Bring the panel up to the committed state"; }
        plateGlyph!.QueueRedraw();
    }

    // One glyph for each state, told apart by shape: a ring, three dots, a triangle, a broken ring, a filled lamp.
    private void DrawGlyph(Control glyph)
    {
        TokenSet t = tokens(); Vector2 c = glyph.Size / 2; float r = Math.Min(glyph.Size.X, glyph.Size.Y) * .34f;
        switch (Condition)
        {
            case PanelCondition.Empty: glyph.DrawArc(c, r, 0, Mathf.Tau, 20, t.C("text.dim"), 1.5f, true); break;
            case PanelCondition.Loading: for (int i = -1; i <= 1; i++) glyph.DrawCircle(c + new Vector2(i * r * .9f, 0), 1.6f, t.C("text.dim")); break;
            case PanelCondition.Error:
                Vector2 a = c + new Vector2(0, -r), b = c + new Vector2(r, r * .8f), d = c + new Vector2(-r, r * .8f); Color bad = t.C("state.invalid");
                glyph.DrawLine(a, b, bad, 1.5f, true); glyph.DrawLine(b, d, bad, 1.5f, true); glyph.DrawLine(d, a, bad, 1.5f, true); break;
            case PanelCondition.Stale: for (int i = 0; i < 4; i++) glyph.DrawArc(c, r, i * Mathf.Tau / 4, i * Mathf.Tau / 4 + Mathf.Tau / 7, 6, t.C("state.stale"), 1.5f, true); break;
            case PanelCondition.Busy: glyph.DrawCircle(c, r * .7f, t.C("commit.status.settling")); break;
        }
    }
}

// ADR-D03.10 (the slot panel.stale): the stripes a stale panel draws over the content it still shows. They take no
// input, so the content stays in use under them.
public sealed partial class StaleStripes : Control
{
    public const string Slot = "panel.stale";
    public const float Step = 14, Width = 2, Alpha = .22f;
    private readonly Func<TokenSet> tokens;

    public StaleStripes(Func<TokenSet> tokens)
    {
        this.tokens = tokens; MouseFilter = MouseFilterEnum.Ignore; ClipContents = true; SetMeta("slot", Slot);
        Resized += QueueRedraw;
    }

    // How many stripes cross a panel of this size: one every Step along the width, with the height's run before it.
    public static int Count(float width, float height) => width <= 0 || height <= 0 ? 0 : (int)Math.Ceiling((width + height) / Step);

    public override void _Draw()
    {
        Color ink = tokens().C("state.stale") with { A = Alpha };
        for (int i = 0, n = Count(Size.X, Size.Y); i < n; i++)
        {
            float x = i * Step - Size.Y;
            DrawLine(new Vector2(x, Size.Y), new Vector2(x + Size.Y, 0), ink, Width, true);
        }
    }
}

// ADR-D03.10 and .53 (the slots panel.ring.busy and panel.ring.armed): the ring on a busy panel's tab. Busy is an open
// ring; while Esc has armed the stop of the panel's job the ring closes and holds a square, so the two are told apart
// by shape. Nothing here moves.
public sealed partial class PanelRing : Control
{
    public const string BusySlot = "panel.ring.busy", ArmedSlot = "panel.ring.armed", RingName = "PanelRing";
    public bool Armed { get; }
    private readonly Func<TokenSet> tokens;

    public PanelRing(bool armed, Func<TokenSet> tokens)
    {
        Armed = armed; this.tokens = tokens; Name = RingName; MouseFilter = MouseFilterEnum.Ignore;
        SetMeta("slot", armed ? ArmedSlot : BusySlot);
        SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        Resized += QueueRedraw;
    }

    public override void _Draw()
    {
        TokenSet t = tokens(); Vector2 c = Size / 2; float r = Math.Max(3, Math.Min(Size.X, Size.Y) / 2 - 2);
        if (Armed)
        {
            Color ink = t.C("severity.warning");
            DrawArc(c, r, 0, Mathf.Tau, 28, ink, 2, true);
            DrawRect(new Rect2(c - new Vector2(r, r) * .32f, new Vector2(r, r) * .64f), ink);
        }
        else DrawArc(c, r, Mathf.Tau * .08f, Mathf.Tau * .92f, 24, t.C("commit.status.settling"), 2, true);
    }
}

// ADR-D03.10: the activity axis on the panels' tabs. A busy panel's tab carries the ring and says what works there,
// and Cancel stands beside the tab and asks the host to stop it (PanelStates.Cancel). An idle panel's tab is as the
// frame made it. With one axis nothing is added.
public static class PanelTabs
{
    public static string CancelName(string id) => "PanelCancel_" + id.Replace('.', '_');

    // What the tab says under its title while its panel is busy.
    public static string Tip(string title, PanelBusy busy, bool armed) =>
        title + "\nBusy: " + busy.Text + (armed ? "\n" + char.ToUpperInvariant(EscArm.Word[0]) + EscArm.Word.Substring(1) + ": Esc again stops it" : "");

    public static void Show(Button tab, string id, string title, PanelStates states, Func<TokenSet> tokens)
    {
        if (tab.GetNodeOrNull(PanelRing.RingName) is { } ring) { tab.RemoveChild(ring); ring.QueueFree(); }
        Node? beside = tab.GetParent();
        Button? standing = beside?.GetNodeOrNull<Button>(CancelName(id));
        PanelBusy? busy = states.TwoAxes ? states.BusyOf(id) : null;
        if (busy == null)
        {
            if (standing != null) { beside!.RemoveChild(standing); standing.QueueFree(); }
            tab.TooltipText = title; return;
        }
        bool armed = states.Armed(id);
        tab.AddChild(new PanelRing(armed, tokens)); tab.TooltipText = Tip(title, busy, armed);
        if (beside == null) return;
        string stops = "Cancel in " + title + ": " + busy.Text;
        // The Cancel that stands stays the same button while its panel is busy. A press on it lets a standing stop arm
        // go (any input but the stop key does), which shows the tab again between the press and the release: a new
        // button there has not seen the press, so the click stopped nothing (the capture lane's d03-c-panels scene,
        // 7 December 2026).
        if (standing != null) { standing.TooltipText = stops; return; }
        Button cancel = SessionWidgets.Named("task.cancel", "Cancel", stops, tokens(), () => states.Ask(id, PanelStates.Cancel));
        // Cancel takes the keyboard focus, so the keyboard reaches it beside the tab.
        cancel.Name = CancelName(id); cancel.FocusMode = Control.FocusModeEnum.All;
        beside.AddChild(cancel); beside.MoveChild(cancel, tab.GetIndex() + 1);
    }
}
