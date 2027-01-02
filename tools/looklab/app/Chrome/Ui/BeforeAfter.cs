using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The slider of the preview from before to after (ADR-D01.10 and .85). Where it stands and what a press means is StopsHand's; this draws it in the
// size that it has, as an arc or as a line with the same stops, and hands it the pointer. The part `stops` is one of these (BeforeAfter), and the
// part `commit` has the other, for a window in which that part is not on the screen (SliderPlace). Only the style's inks, type and times are used.
public partial class StopsFace : Control, IKeepsKeys
{
    private readonly StopsHand hand; private readonly Func<TokenSet> tokens;
    // Held down, the views show the other end. Its words are those of the row of keys.
    private readonly Button flip = new OwnedButton("StopsFlip", "Compare", "Hold to see the other end (K)");
    // The grip goes to its next stop in the style's time; with the hand it is where the hand is.
    private double drawn, from, to, since; private bool over;
    // What plays on it now. Its number, its word and the place of the grip do not wait for that.
    private protected IReadOnlyList<PlayedCue> Cues = [];

    public StopsFace(StopsHand hand, Func<TokenSet> tokens, string name)
    {
        (this.hand, this.tokens) = (hand, tokens); Name = name; FocusMode = FocusModeEnum.All; SizeFlagsHorizontal = SizeFlags.ExpandFill; SizeFlagsVertical = SizeFlags.ExpandFill; AddChild(flip);
        flip.ButtonDown += () => hand.Hold(StopsHand.ByPart, Asked); flip.ButtonUp += () => hand.LetGo(StopsHand.ByPart);
        MouseEntered += () => { over = true; QueueRedraw(); }; MouseExited += () => { over = false; QueueRedraw(); }; FocusEntered += QueueRedraw; FocusExited += QueueRedraw; Resized += Lay;
        hand.Pair.Changed += Follow; PartStyles.Changed += Lay; SetProcess(false); drawn = from = to = hand.Share; Lay();
    }

    private static UserEvent Asked => UserEvent.Click("stops");
    protected StopsHand Hand => hand;

    public override void _Notification(int what)
    {
        if (what == NotificationPredelete) { hand.Pair.Changed -= Follow; PartStyles.Changed -= Lay; }
        // No button comes up in a window that has not the focus, nor in a part that is off the screen.
        else if (what == NotificationWMWindowFocusOut || what == NotificationApplicationFocusOut) hand.Lost();
        else if (what == NotificationVisibilityChanged && !IsVisibleInTree()) { hand.Release(); hand.LetGo(StopsHand.ByPart); }
    }

    private PartSize Whole => new((int)Size.X, (int)Size.Y);
    private static IPartForm FormOf(PairSlider slider) => PartStyles.Now.Form(Stops.Form(slider)) is IDrawnForm own ? own : new StopsShape(Stops.Ways(slider));
    private (Font Font, int Size) Face(TextRole role) => PartDress.Face(Parts.Stops, role, tokens());
    private static Color Ink(string role) => PartDress.Ink(Parts.Stops, role);

    private void Follow()
    {
        if (!IsInstanceValid(this)) return;
        flip.Disabled = hand.Pair.Slider == null;
        double now = hand.Share;
        if (now != to)
        {
            (from, to, since) = (drawn, now, 0);
            if (hand.Drags || !IsVisibleInTree() || PartStyles.Now.Move("stop.turn").Ms <= 0) drawn = from = to;
            SetProcess(drawn != to);
        }
        QueueRedraw();
    }

    public override void _Process(double delta)
    {
        since += delta; Move move = PartStyles.Now.Move("stop.turn"); double part = move.Ms <= 0 ? 1 : Math.Min(1, since * 1000 / move.Ms);
        drawn = part >= 1 ? to : from + (to - from) * MotionTable.Ease(move.Ease.ToArray(), part); if (part >= 1) SetProcess(false);
        QueueRedraw();
    }

    // The line has its words above it and the arc has them inside; the button stands where neither has anything.
    private void Lay()
    {
        if (!IsInstanceValid(this) || !PartStyles.Stands) return;
        Vector2 least = flip.GetCombinedMinimumSize(); var (font, size) = Face(TextRole.Label); float high = 2 * Math.Max(least.Y, font.GetHeight(size));
        if (!Mathf.IsEqualApprox(CustomMinimumSize.Y, high)) CustomMinimumSize = new Vector2(0, high);
        flip.Size = least; flip.Position = StopsShape.IsLine(Whole) ? new Vector2(Size.X - least.X, 0) : new Vector2((Size.X - least.X) / 2, Size.Y - least.Y);
        QueueRedraw();
    }

    public override void _Draw()
    {
        if (!PartStyles.Stands || Whole.IsNone) return;
        PartSize whole = Whole; PairSlider? stands = hand.Pair.Slider; PairSlider slider = stands ?? default; IPartForm form = FormOf(slider);
        if (form is IDrawnForm own)
            own.Draw(this, new PartLook(whole, (stands == null ? PartStates.Disabled : hand.Drags ? PartStates.Pressed : over ? PartStates.Hover : PartStates.Rest) | (HasFocus() ? PartStates.Focus : PartStates.Rest) | (hand.Pair.Waits ? PartStates.Waiting : PartStates.Rest), [drawn], 0));
        else Plain(form, whole, slider, stands != null);
        Words(form, whole, stands != null); if (Cues.Count > 0) Light(form, whole);
        if (HasFocus()) DrawRect(new Rect2(Vector2.Zero, Size), Ink("accent.line"), false, 1);
    }

    private void Plain(IPartForm form, PartSize whole, PairSlider slider, bool stands)
    {
        int gap = Math.Max(4, PartStyles.Now.Of(Parts.Stops).Gap); float line = gap / 2f, dot = gap / 4f; bool flat = StopsShape.IsLine(whole);
        void Way(double share, Color ink)
        {
            if (flat) { PartPoint a = StopsShape.At(0, whole), b = StopsShape.At(share, whole); DrawLine(new Vector2(a.X, a.Y), new Vector2(b.X, b.Y), ink, line); return; }
            var (begins, ends, radius) = StopsShape.Arc(share, whole); DrawArc(new Vector2(whole.Width / 2f, whole.Height / 2f), radius, (float)begins, (float)ends, 96, ink, line, true);
        }
        Way(1, Ink(stands ? "line.strong" : "ink.off")); if (!stands) return;
        if (drawn > 0) Way(drawn, Ink("accent.fill"));
        // Stops that would touch each other are not drawn one by one. Those that cannot be committed are weaker.
        int ways = Stops.Ways(slider); PartPoint first = form.Point(StopsShape.Stop(0), whole), second = form.Point(StopsShape.Stop(1), whole); bool apart = new Vector2(first.X - second.X, first.Y - second.Y).Length() >= 3 * dot;
        for (int i = 0; i <= ways; i += apart ? 1 : ways)
        {
            PartPoint at = form.Point(StopsShape.Stop(i), whole); bool end = i == 0 || i == ways;
            DrawCircle(new Vector2(at.X, at.Y), end ? line : dot, Ink(!end && hand.Pair.Word?.Whole != null ? "ink.off" : "ink.sign"));
        }
        PartPoint grip = StopsShape.At(drawn, whole); var on = new Vector2(grip.X, grip.Y);
        DrawCircle(on, gap, Ink("ground.control")); DrawArc(on, gap, 0, Mathf.Tau, 32, Ink(hand.Drags || over ? "accent.line" : "state.preview"), dot + 1, true);
    }

    // A play is a ring of light: out from the middle, or in to the place where the last turn ends and goes back.
    private void Light(IPartForm form, PartSize whole)
    {
        float reach = Math.Min(whole.Width, whole.Height) / 2f, thick = Math.Max(1, PartStyles.Now.Of(Parts.Stops).Gap / 2f);
        for (int i = 0; i < Cues.Count; i++)
        {
            PlayedCue cue = Cues[i]; if (cue.Share is <= 0 or >= 1) continue;
            float way = (float)cue.Eased; PartPoint at = form.Point(cue.Cue.Point, whole); string role = cue.Move.Name switch { "twist.preview" => "state.preview", "reward.mark" => "severity.ok", "cursor.rollback" => "state.committed", _ => "accent.line" };
            DrawArc(new Vector2(at.X, at.Y), Math.Max(thick, reach * (cue.Cue.Point == StopsShape.Hub ? way : 1 - way)), 0, Mathf.Tau, 64, Ink(role) with { A = 1 - way }, thick, true);
        }
    }

    private void Words(IPartForm form, PartSize whole, bool stands)
    {
        string number = hand.Number, word = stands ? hand.Word : hand.Pair.Said.Text; PaneRect room = form.Room(whole) is { Count: > 0 } free ? free[0] : new PaneRect(0, 0, whole.Width, whole.Height);
        var (big, large) = Face(TextRole.Number); var (small, size) = Face(TextRole.Label); Color ink = Ink("ink.primary"), less = Ink(stands ? "ink.secondary" : "ink.off");
        if (StopsShape.IsLine(whole))
        {
            float wide = Math.Max(1, room.Width - flip.Size.X), x = room.X, y = room.Y + (room.Height - small.GetHeight(size)) / 2 + small.GetAscent(size);
            if (number.Length > 0) { DrawString(big, new Vector2(x, y), NumberKeeper.Words(this, big, size, number, x, wide), HorizontalAlignment.Left, wide, size, ink); x += big.GetStringSize(number, fontSize: size).X + PartStyles.Now.Of(Parts.Stops).Gap; }
            if (wide > x - room.X) DrawString(small, new Vector2(x, y), NumberKeeper.Words(this, small, size, word, x, wide - (x - room.X)), HorizontalAlignment.Left, wide - (x - room.X), size, less);
            return;
        }
        float high = (number.Length > 0 ? big.GetHeight(large) : 0) + small.GetHeight(size), top = room.Y + (room.Height - high) / 2;
        if (number.Length > 0) { DrawString(big, new Vector2(room.X, top + big.GetAscent(large)), NumberKeeper.Words(this, big, large, number, room.X, room.Width), HorizontalAlignment.Center, room.Width, large, ink); top += big.GetHeight(large); }
        if (small.GetStringSize(word, fontSize: size).X <= room.Width) DrawString(small, new Vector2(room.X, top + small.GetAscent(size)), NumberKeeper.Words(this, small, size, word, room.X, room.Width), HorizontalAlignment.Center, room.Width, size, less);
        else DrawMultilineString(small, new Vector2(room.X, top + small.GetAscent(size) - small.GetHeight(size) / 2), NumberKeeper.Flow(small, size, word, room.Width, 2), HorizontalAlignment.Center, room.Width, size, 2, less);
    }

    // ----- the pointer and the keys -----

    public override string _GetTooltip(Vector2 at) => hand.Pair.Slider is { } slider && Stops.Meant(FormOf(slider), Whole, slider, at.X, at.Y, false) is { } stop ? hand.Tip(stop) ?? "" : "";

    public override void _GuiInput(InputEvent input)
    {
        switch (input)
        {
            case InputEventMouseMotion move when hand.Drags: AcceptEvent(); hand.Drag(FormOf(hand.Pair.Slider!.Value), Whole, move.Position.X, move.Position.Y, Asked); return;
            case InputEventMouseButton { ButtonIndex: MouseButton.Left } button:
                AcceptEvent();
                if (!button.Pressed) { hand.Release(); return; }
                GrabFocus(); if (hand.Pair.Slider is { } slider) hand.Press(FormOf(slider), Whole, button.Position.X, button.Position.Y, Asked);
                return;
            case InputEventMouseButton { ButtonIndex: MouseButton.WheelUp or MouseButton.WheelDown, Pressed: true } wheel when hand.Pair.Slider != null:
                AcceptEvent(); hand.Wheel(wheel.ButtonIndex == MouseButton.WheelDown, UserEvent.Click("wheel")); return;
            case InputEventKey { Pressed: true } key when Named(key) is { } name && Keeps(name): AcceptEvent(); hand.Run(StopsHand.ScrubRow, StopsHand.KeyOf(name), UserEvent.Key(name)); return;
        }
    }
    private static string Named(InputEventKey key) => Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));

    /// <summary>With the keyboard on it the arrows are the slider's, as they are everywhere while the keys are on no list.</summary>
    public bool Keeps(string key) => hand.Pair.Slider != null && StopsHand.KeyOf(key) != null;
}

/// <summary>The part `stops`. It is always there in Solve, and says where no preview stands that there is none.</summary>
public sealed partial class BeforeAfter : StopsFace, IPartControl, IPlayed
{
    public BeforeAfter(StopsHand hand, Func<TokenSet> tokens) : base(hand, tokens, "StopsPart") { }

    public Control Body => this;
    public string Id => Parts.Stops;
    public string Title => "Preview";
    public bool Filled => true;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => false;
    public event Action? Changed { add { } remove { } }
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public void Shown(bool on) { }

    public void Plays(IReadOnlyList<PlayedCue> cues) { Cues = cues; QueueRedraw(); }
    public void Moves() => QueueRedraw();
    public void Rests() { Cues = []; QueueRedraw(); }
}
