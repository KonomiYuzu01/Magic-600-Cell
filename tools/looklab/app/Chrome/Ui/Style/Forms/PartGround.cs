using System;
using Godot;

namespace Magic600.Chrome;

// The ground of a part in its seat: the form that the style has for the part's own name, with the margins that the form gives what stands in it. A part without
// such a form, and every part in `plain`, has none, and stands on the ground of its seat.
public sealed partial class PartGround : StyleBox
{
    [Export] public string Part { get; set; } = "";
    public PartGround() { }

    // The frame asks this at each layout, which also follows each change of the style. An opening of the core in the part stays free: nothing is laid under it.
    internal static void Wear(ScrollContainer mount, string part, bool open)
    {
        IControlForm? form = !open && PartStyles.Stands && !PartStyles.IsPlain(PartStyles.Now) ? PartStyles.Now.Form(part) as IControlForm : null; bool has = mount.HasThemeStyleboxOverride("panel");
        if (form == null) { if (has) mount.RemoveThemeStyleboxOverride("panel"); return; }
        PartGround box = has && mount.GetThemeStylebox("panel") is PartGround was ? was : new PartGround { Part = part }; BakeEdges room = form.Margins ?? default;
        foreach ((Side side, int own) in new[] { (Side.Left, room.Left), (Side.Top, room.Top), (Side.Right, room.Right), (Side.Bottom, room.Bottom) }) if (box.GetContentMargin(side) != own) box.SetContentMargin(side, own);
        if (!has) mount.AddThemeStyleboxOverride("panel", box); mount.QueueRedraw();
    }

    public override void _Draw(Rid toCanvasItem, Rect2 rect)
    {
        if (!PartStyles.Stands || PartStyles.Now.Form(Part) is not IControlForm form) return; using var lap = Laps.In("part ground");
        CanvasItem? on = GetCurrentItemDrawn(); try { form.Draw(toCanvasItem, rect, ControlPiece.Body, on != null ? ControlStates.Told(on) : PartStates.Rest, on); } catch (Exception error) { Safe.Report(error); }
    }
}
