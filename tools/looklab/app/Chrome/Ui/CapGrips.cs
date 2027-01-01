using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P1 (ADR-D03.13): the seven grips of the held cap over both views. A press on one puts its turn, and a drag leads
// it round to a stop. CapGripPlaces has where they stand, CapDrag what a drag is, and nothing here turns anything. Between the grips, and
// with Ctrl held, the view has the pointer.
public sealed partial class CapGrips : Control
{
    public sealed record Seen(string View, Rect2 Pane, IReadOnlyList<GripPlace> Grips);
    private sealed class Now : ICapStops { public IReadOnlyList<CapStop> Here = []; public IReadOnlyList<CapStop>? Stops(int cap, int grip, ulong revision) => Here; }

    // How near to a grip the pointer has it; how far from it the hand must be before it leads, and where the arc of the stops stands.
    private const float Near = 12, From = 10, Arc = 46;
    private readonly Func<TokenSet> tokens; private readonly Now now = new(); private readonly CapDrag drag;
    private IReadOnlyList<Seen> seen = []; private int cap; private ulong revision; private (int Cap, int Item)? loose; private string? sign;
    private (string View, GripPlace Grip, double Start)? held; private (string View, int Grip)? under; private Vector2 hand;

    public CapGrips(Func<TokenSet> tokens)
    {
        this.tokens = tokens; drag = new CapDrag(now); Name = "CapGrips"; MouseFilter = MouseFilterEnum.Stop; FocusMode = FocusModeEnum.None; SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        MouseExited += () => { under = null; QueueRedraw(); };
    }

    // A press on a grip: which turn of the cap. A drag that was let go on a stop: which one, and how far it was led in the turn's own sense.
    public event Action<int, int>? Put;
    public event Action<int, int, double>? Led;

    // What the hand leads now: the turn, how much of it is done, and its degrees with the sign of its way.
    public (int Cap, int Item, double Done, double Degrees, ulong Revision)? Hand => held is { } of && drag.Holds && CapGripPlaces.Led(of.Grip, drag.Turned) is { } led ? (cap, led.Item, led.Done, led.Degrees, revision) : null;
    public bool Holds => held != null;
    public IReadOnlyList<Seen> Shown => seen;

    // loose: the turn that stands as the loose step. sign: its name, while its shadow stands.
    public void Show(int cap, ulong revision, IReadOnlyList<Seen> seen, (int Cap, int Item)? loose, string? sign)
    {
        if (cap != this.cap || revision != this.revision) LetGo();
        (this.cap, this.revision, this.seen, this.loose, this.sign) = (cap, revision, seen, loose, sign);
        QueueRedraw();
    }

    // Esc, another solve, the loss of the focus: the cap goes back, and nothing follows. Whether a hand was on one.
    public bool LetGo()
    {
        bool had = held != null; held = null; drag.LetGo();
        if (had) QueueRedraw();
        return had;
    }

    // Window points, as the panes give them.
    private Vector2 Here(GripPlace grip) => new Vector2((float)grip.X, (float)grip.Y) - GlobalPosition;
    private (string View, GripPlace Grip)? At(Vector2 point) => seen.SelectMany(view => view.Grips.Select(grip => (view.View, Grip: grip, Away: Here(grip).DistanceTo(point)))).Where(one => one.Away <= Near)
        .OrderBy(one => one.Away).Select(one => ((string, GripPlace)?)(one.View, one.Grip)).FirstOrDefault();

    public override bool _HasPoint(Vector2 point) => held != null || !Input.IsKeyPressed(Key.Ctrl) && At(point) != null;
    public override string _GetTooltip(Vector2 atPosition) => held == null && At(atPosition) is { } on ? string.Join(" or ", on.Grip.Stops.Select(stop => StepTurns.Name(cap, stop.Item))) + "\nPress to show it, or drag round; Shift turns the other way" : "";

    public override void _Notification(int what) { if (what == NotificationVisibilityChanged && !IsVisibleInTree() || what == NotificationWMWindowFocusOut) LetGo(); }

    public override void _GuiInput(InputEvent @event)
    {
        switch (@event)
        {
            case InputEventMouseMotion move when held is { } of:
                AcceptEvent(); hand = move.Position; Vector2 off = hand - Here(of.Grip);
                if (off.Length() >= From)
                {
                    double angle = Mathf.RadToDeg(Mathf.Atan2(off.Y, off.X));
                    if (drag.Holds) drag.Move(angle, revision);
                    else { now.Here = of.Grip.Stops.Select(stop => new CapStop((ulong)stop.Item, stop.Degrees)).ToArray(); drag.Press(cap, of.Grip.Grip, revision, angle); held = of with { Start = angle }; }
                }
                QueueRedraw(); return;
            case InputEventMouseMotion move:
                (string, int)? on = At(move.Position) is { } at ? (at.View, at.Grip.Grip) : null;
                if (on != under) { under = on; QueueRedraw(); }
                return;
            case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true } press when held == null && At(press.Position) is { } took:
                AcceptEvent(); held = (took.View, took.Grip, 0); hand = press.Position; QueueRedraw(); return;
            case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false } up when held is { } let:
                AcceptEvent(); bool led = drag.Holds; CapDrop? drop = led ? drag.Release(revision) : null; held = null; QueueRedraw();
                if (!led) { Safe.Raise(Put, cap, CapGripPlaces.Pressed(let.Grip, loose is { } stands && stands.Cap == cap ? stands.Item : null, up.ShiftPressed)); return; }
                if (drop is { } ends && let.Grip.Stops.FirstOrDefault(stop => stop.Item == (int)ends.Stop.Item) is { } stop) Safe.Raise(() => Led?.Invoke(ends.Cap, stop.Item, ends.Stop.Degrees * stop.Sense));
                return;
            case InputEventMouseButton { Pressed: true } when held != null: AcceptEvent(); LetGo(); return;
        }
    }

    public override void _Draw()
    {
        TokenSet t = tokens(); int radius = GripMarks.Radius(t); Color ink = t.C("text.primary"), ground = t.C("window.background", .9f), accent = t.C("accent.strong");
        foreach (Seen view in seen)
        {
            foreach (GripPlace grip in view.Grips)
            {
                Vector2 at = Here(grip); bool on = held is { } of ? of.View == view.View && of.Grip.Grip == grip.Grip : under == (view.View, grip.Grip), stands = loose is { } step && step.Cap == cap && grip.Stops.Any(stop => stop.Item == step.Item);
                Color line = on || stands ? accent : ink;
                // A corner turns by thirds and is round, an edge by halves and is square, so that the two differ without their colour.
                if (grip.Grip < CapDrag.Corners) { DrawArc(at, radius + 3, 0, Mathf.Tau, 28, ground, 5, true); DrawArc(at, radius + 3, 0, Mathf.Tau, 28, line, on ? 3 : 2, true); }
                else { var box = new Rect2(at - Vector2.One * (radius * .8f), Vector2.One * (radius * 1.6f)); DrawRect(box, ground); DrawRect(box, line, false, on ? 3 : 2); }
            }
            if (held is { } hold && hold.View == view.View && drag.Holds) Stops(hold.Grip, hold.Start, line: ink, accent, ground);
            if (sign != null && view.Pane.HasArea()) Sign(view, sign, t);
        }
    }

    // The arc that the hand goes along, with a tick where a turn is.
    private void Stops(GripPlace grip, double start, Color line, Color accent, Color ground)
    {
        Vector2 at = Here(grip); DrawArc(at, Arc, 0, Mathf.Tau, 64, ground, 5, true); DrawArc(at, Arc, 0, Mathf.Tau, 64, line, 1, true);
        Vector2 Way(double degrees) => Vector2.Right.Rotated((float)Mathf.DegToRad(start + degrees));
        ulong? on = drag.On?.Item;
        foreach (GripStop stop in grip.Stops) DrawLine(at + Way(stop.Degrees) * (Arc - 8), at + Way(stop.Degrees) * (Arc + 8), on == (ulong)stop.Item ? accent : line, on == (ulong)stop.Item ? 5 : 3, true);
        DrawLine(at + Way(0) * (Arc - 4), at + Way(0) * (Arc + 4), line, 1, true); DrawLine(at, at + Way(drag.Turned) * Arc, accent, 2, true);
    }

    // The name of the turn whose shadow stands, at the foot of the view.
    private void Sign(Seen view, string words, TokenSet t)
    {
        Font font = ThemeDB.FallbackFont; int size = GripMarks.Radius(t) + 6; Vector2 room = font.GetStringSize(words, HorizontalAlignment.Left, -1, size);
        var at = new Vector2(view.Pane.Position.X + (view.Pane.Size.X - room.X) / 2, view.Pane.End.Y - room.Y - 14) - GlobalPosition;
        if (room.X + 12 > view.Pane.Size.X || !NumberKeeper.Whole(this, font, size, words, at.X)) return;
        DrawRect(new Rect2(at - new Vector2(6, 3), room + new Vector2(12, 6)), t.C("window.background", .9f)); DrawString(font, at + new Vector2(0, font.GetAscent(size)), words, HorizontalAlignment.Left, -1, size, t.C("text.primary"));
    }
}
