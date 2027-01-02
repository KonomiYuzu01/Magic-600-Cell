using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The two layers of a style (K0, step 5). They stand outside the tree that the frame rebuilds, so a play goes on and a baked picture stays. They
// take no press, and are cut out over the openings of the core; the upper one may cross an opening while a play of its own runs.

// A layer that draws: its one control, and whether a play of it runs now.
public interface IDrawnLayer : IStyleLayer
{
    Control Body { get; }
    bool Plays { get; }
    // Plays begin and end.
    event Action? Changed;
}

// A layer that draws the ring of the keyboard round a view itself: there it may lie outside of the opening, which cuts off all that the view draws.
public interface IRingedLayer : IDrawnLayer { void Ring(PaneRect? view); }

// A style that has layers: the frame asks it for them when it comes on.
public interface ILayeredStyle : IPartStyle { StyleLayers Layers { get; } }

// What a style brings besides its forms. Null for either is no layer.
public sealed record StyleLayers(IDrawnLayer? Below, IDrawnLayer? Above)
{
    public static readonly StyleLayers None = new(null, null);
    // Who draws a layer that a style's file names under `layers`. A frame makes one of each and keeps it for as long as it stands.
    public static IDictionary<string, Func<IDrawnLayer>> Makers { get; } = new Dictionary<string, Func<IDrawnLayer>>(StringComparer.Ordinal);
}

// The place of one layer: it shows the layer on the ground alone, which is the window without the openings.
internal sealed partial class LayerPlace : Control
{
    private readonly bool crosses;
    private IReadOnlyList<PaneRect> ground = Array.Empty<PaneRect>();
    public IDrawnLayer? Layer { get; private set; }
    // Where the layer may show now, or null while it may show everywhere.
    public IReadOnlyList<PaneRect>? Shows => ClipChildren == ClipChildrenMode.Disabled ? null : ground;

    public LayerPlace(string name, bool crosses) { Name = name; this.crosses = crosses; MouseFilter = MouseFilterEnum.Ignore; Visible = false; }

    public void Take(IDrawnLayer? next)
    {
        if (ReferenceEquals(next, Layer)) return;
        if (Layer is { } was) { was.Changed -= Follow; if (IsInstanceValid(was.Body)) ChromeWidgets.Detach(was.Body); }
        Layer = next; Visible = next != null; if (next == null) return;
        next.Changed += Follow; ChromeWidgets.Detach(next.Body); AddChild(next.Body); next.Body.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        // Nothing in it is a control of the window: neither a press nor the keyboard finds one there.
        foreach (Control one in next.Body.FindChildren("*", nameof(Control), true, false).OfType<Control>().Prepend(next.Body)) { one.MouseFilter = MouseFilterEnum.Ignore; one.FocusMode = FocusModeEnum.None; }
        Follow();
    }

    public void Laid(Places places, IReadOnlyList<PaneRect> free)
    {
        if (Layer == null) return;
        if (!ground.SequenceEqual(free)) { ground = free; QueueRedraw(); }
        Safe.Raise(() => Layer.Laid(places));
    }

    private void Follow() => ClipChildren = crosses && Layer?.Plays == true ? ClipChildrenMode.Disabled : ClipChildrenMode.Only;

    // What is drawn here is no picture and is never seen: where it is, the layer shows.
    public override void _Draw() { foreach (PaneRect piece in ground) DrawRect(new Rect2(piece.X, piece.Y, piece.Width, piece.Height), SelfModulate); }
}
