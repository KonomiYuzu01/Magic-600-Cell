using System;
using Godot;

namespace Magic600.Chrome;

// ADR-D03.24, .25 (C10): the state arrow over one main view. It draws the case StateArrow gives for that view's own
// two points: the placeholder arrow of ADR-D01.77 (`arrow.state`) with a dashed shaft where the Wanted piece is
// derived, and the overlap and outside marks as the plain placeholders of the art hooks list (a ring; a short bar),
// in the arrow's role colour, until the art line draws them. A change of case is a cut: the layer draws what the case
// is now, and nothing moves between two cases. The layer takes no input and changes nothing.
public sealed partial class ArrowLayer : Control
{
    private readonly Func<TokenSet> tokens; private readonly Func<ArrowDrawing?> drawing; private readonly Func<Rect2>? pane;
    private string drawn = "";

    // `drawing` gives the case in the pane's own places (0 to 1, y down); `pane` is the part of this layer the view
    // draws in, in pixels, or null where the view fills the layer.
    public ArrowLayer(Func<TokenSet> tokens, Func<ArrowDrawing?> drawing, Func<Rect2>? pane = null)
    {
        this.tokens = tokens; this.drawing = drawing; this.pane = pane; Name = "ArrowLayer"; MouseFilter = MouseFilterEnum.Ignore;
        SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
    }

    // L_min at the present density (ADR-D03.25): the shortest length at which the shaft and the head's square both
    // draw. A tuned value; it reads the density and nothing of the state.
    public static float MinLength(TokenSet tokens) => GripMarks.Radius(tokens) * 4f;

    // The part of the layer the view draws in, in pixels.
    public Rect2 Pane() => pane?.Invoke() is { } named && named.Size.X > 0 && named.Size.Y > 0 ? named : new Rect2(Vector2.Zero, Size);

    // What the layer draws now, its places as shares of the layer as the anchors' are; null with nothing to judge by.
    public ArrowDrawing? Shown()
    {
        if (Size.X <= 0 || Size.Y <= 0 || drawing() is not { } now) return null;
        Rect2 inside = Pane();
        double wide = Size.X, high = Size.Y;
        return StateArrow.In(now, inside.Position.X / wide, inside.Position.Y / high, inside.Size.X / wide, inside.Size.Y / high);
    }

    public void Again() { if (IsInstanceValid(this)) QueueRedraw(); }

    // The camera turns and the tuple changes without a signal to this layer: the case is read again each frame and
    // drawn again when it has changed or an end has moved by half a pixel.
    private string Placed()
    {
        if (Shown() is not { } now) return "";
        string At((double X, double Y)? p) => p is { } at ? $"{Mathf.Round((float)at.X * Size.X * 2)},{Mathf.Round((float)at.Y * Size.Y * 2)}" : "-";
        return $"{now.Case}:{now.Mark}:{(now.Derived ? 1 : 0)}:{At(now.Tail)}:{At(now.Head)}:{At(now.MarkAt)}";
    }
    public override void _Process(double delta) { if (IsVisibleInTree() && Placed() != drawn) QueueRedraw(); }

    public override void _Draw()
    {
        drawn = Placed();
        if (Shown() is not { } now) return;
        TokenSet t = tokens();
        Vector2 At((double X, double Y) p) => new((float)p.X * Size.X, (float)p.Y * Size.Y);
        // An outside end carries the outside mark in place of an anchor, so the arrow's own square stands only at a
        // head that is placed.
        if (now.Tail is { } tail && now.Head is { } head) InstrumentGlyphs.State(this, At(tail), At(head), now.Derived, now.MarkAt != now.Head, t);
        if (now.MarkAt is not { } at) return;
        if (StateArrow.OverlapSign(now.Mark) is int sign) InstrumentGlyphs.Overlap(this, At(at), sign, t);
        else if (StateArrow.OutsideHasDirection(now.Mark) is bool directed) InstrumentGlyphs.Outside(this, At(at), directed ? Outward(At(at)) : null, t);
    }

    // The way out of the pane at a point on its edge: across the nearest edge.
    private Vector2 Outward(Vector2 at)
    {
        Rect2 inside = Pane();
        float left = at.X - inside.Position.X, right = inside.End.X - at.X, top = at.Y - inside.Position.Y, bottom = inside.End.Y - at.Y;
        float least = Mathf.Min(Mathf.Min(left, right), Mathf.Min(top, bottom));
        return least == left ? Vector2.Left : least == right ? Vector2.Right : least == top ? Vector2.Up : Vector2.Down;
    }
}
