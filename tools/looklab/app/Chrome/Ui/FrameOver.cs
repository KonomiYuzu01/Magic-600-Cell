using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Whose a point of the window is. Over: the control that lies over the picture of an opening there, or an overlay; null where the picture itself
// has the point, and where there is no opening. View: the main view that a press there is on, its foot included. On: what a press there is on.
public readonly record struct PointOwner(Control? Over, ViewFrame? View, PressOn On);

public sealed partial class ChromeFrame
{
    /// <summary>What the window draws over the pictures of the views: marks, signs, the buttons beside a piece. It lies above the views and below all
    /// that lies over them, a drawer, the band, an overlay, and it is as large as the frame.</summary>
    public Control OnViews { get; } = new() { Name = "OnViews", MouseFilter = MouseFilterEnum.Ignore };
    private Container PictureLayer()
    {
        ChromeWidgets.Detach(OnViews);
        var place = new Container { Name = "OnViewsPlace", MouseFilter = MouseFilterEnum.Ignore }; place.AddChild(OnViews); place.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        place.SortChildren += () => { OnViews.GlobalPosition = GlobalPosition; OnViews.Size = Size; };
        return place;
    }

    /// <summary>The one answer to "whose is this point of an opening" for a press, the wheel, the pointer at rest, the keys' view and a drop. It goes by
    /// what stands on the screen and takes the pointer there, so what a part or a style puts over an opening has its presses without a word of its own.</summary>
    public PointOwner OwnerAt(Vector2 window)
    {
        Vector2 at = Inside(window); Control? on = PointerAt.Under(this, at);
        if (Above<ChromeOverlay>(on) is { } overlay) return new(on, null, IsMenu(overlay) ? PressOn.Menu : PressOn.Dialog);
        foreach (ViewFrame view in new[] { Global, Local })
        {
            if (view == null || !IsInstanceValid(view) || !view.IsVisibleInTree() || !view.GetGlobalRect().HasPoint(at)) continue;
            if (on == null || Own(view, on, at)) return new(null, view, PressOn.View);
            return new(on, null, NoKeys(on) || view.IsAncestorOf(on) ? PressOn.Keyless : PressOn.Panel);
        }
        // A pane that draws with the core: what stands round its opening, and the sheet that it lies in, are not over it.
        bool over = on != null && panes.Values.Any(pane => !shut.Contains(pane.Id) && pane.Openings != null && !on.IsAncestorOf(pane.Content) && Shown(pane, pane.Openings()).Any(open => open.HasPoint(at)
            && !((on == pane.Content || pane.Content.IsAncestorOf(on)) && on.GetGlobalRect().Encloses(open))));
        return new(over ? on : null, null, NoKeys(on) ? PressOn.Keyless : PressOn.Panel);
    }
    public Control? Over(Vector2 window) => OwnerAt(window).Over;
    public ViewFrame? ViewUnder(Vector2 window) => OwnerAt(window).View;

    /// <summary>What stands in the picture of a view, as its badges, a button in its corner and the band: a sign keeps out of its way.</summary>
    public IEnumerable<Rect2> Standing(ViewFrame view) => view.Slot.GetChildren().OfType<Control>().Where(one => one != view.Content).Append(bandPart)
        .Where(one => one != null && IsInstanceValid(one) && one.IsVisibleInTree()).Select(one => one!.GetGlobalRect()).Where(at => at.HasArea() && at.Intersects(view.Slot.GetGlobalRect()));

    // Whether the view itself has the point: its picture, which takes no press of its own, or what stands beside the picture, as its foot. Without
    // the core the whole of what the view shows is the picture.
    private bool Own(ViewFrame view, Control on, Vector2 at)
    {
        if (on != view && !view.IsAncestorOf(on)) return false;
        if (!OpenGround && view.Content is { } all && (all == on || all.IsAncestorOf(on))) return true;
        Control picture = view == Local && localLayout is { } lines && IsInstanceValid(lines) && view.Slot.IsAncestorOf(lines) ? lines.Opening : view.Slot;
        return !picture.GetGlobalRect().HasPoint(at) || on == picture || on.IsAncestorOf(picture) || on == view.Content;
    }

    // Parts that take the pointer and no keyboard: a press there leaves the view that was chosen (Q2.2).
    private bool NoKeys(Control? on) => on != null && (on is RailCells || OnViews.IsAncestorOf(on) || bandPart is { } part && IsInstanceValid(part) && (part == on || part.IsAncestorOf(on)));
    public static bool IsMenu(ChromeOverlay? overlay) => overlay is RadialOverlay or ContextMenuOverlay;
    private static T? Above<T>(Node? from) where T : Node { for (; from != null; from = from.GetParent()) if (from is T found) return found; return null; }
}
