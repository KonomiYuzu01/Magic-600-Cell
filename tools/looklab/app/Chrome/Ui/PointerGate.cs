using System;
using Godot;

namespace Magic600.Chrome;

// What the views have of an event of the pointer.
//   Theirs: it turns, pans, carries, zooms or clicks there. No: it is none of theirs.
//   Cut: the release of a press in a view over which something opened meanwhile: the camera and the pan end, and it is no click.
//   Away: the pointer at rest is on no picture. Drop: what was carried out of a view is let go.
public enum PointerWord { Theirs, No, Cut, Away, Drop }

// K2 P2 (the owner's picks B1.5, B1.6 and H2.4): the one gate of the pointer's buttons and wheel. Only a press that went down on the picture of a
// view, with nothing over it, acts there, and it does so to its release. Whose a point is the frame says (ChromeFrame.OwnerAt) and nobody else.
public sealed class PointerGate
{
    private readonly ChromeFrame frame; private readonly InputRoutes routes; private readonly ViewChoice views;
    public PointerGate(ChromeFrame frame, InputRoutes routes, ViewChoice views) => (this.frame, this.routes, this.views) = (frame, routes, views);

    // The view that the last release came from.
    public string? From { get; private set; }

    // drawn: the view that is drawn at a point, by where the core draws alone. let: the button was down when the window lost the focus.
    // carries: the press in the view took something along.
    public PointerWord See(InputEvent input, Func<Vector2, string?> drawn, bool let, bool carries)
    {
        switch (input)
        {
            case InputEventMouseButton { ButtonIndex: MouseButton.WheelUp or MouseButton.WheelDown or MouseButton.WheelLeft or MouseButton.WheelRight } wheel:
                return frame.Over(wheel.Position) != null ? PointerWord.No : PointerWord.Theirs;
            case InputEventMouseButton { Pressed: true } down:
                return Press(down, drawn(down.Position)) ? PointerWord.Theirs : PointerWord.No;
            case InputEventMouseButton up:
                From = routes.Release((long)up.ButtonIndex);
                if (From == null || let) return PointerWord.No;
                if (up.ButtonIndex == MouseButton.Left && carries) return PointerWord.Drop;
                return frame.Over(up.Position) != null ? PointerWord.Cut : PointerWord.Theirs;
            case InputEventMouseMotion { ButtonMask: not 0 }:
                return routes.Dragging ? PointerWord.Theirs : PointerWord.No;
            case InputEventMouseMotion move:
                // What lies under a control is not what the pointer is on.
                return frame.Over(move.Position) != null ? PointerWord.Away : PointerWord.Theirs;
            default: return PointerWord.Theirs;
        }
    }

    // A press in a view chooses it, and one that gives the choice up ends it. True when the press, up to its release, is the view's.
    private bool Press(InputEventMouseButton down, string? drawn)
    {
        PointOwner owner = frame.OwnerAt(down.Position);
        if (owner.On == PressOn.View) frame.Choose(owner.View!.ViewName);
        else if (InputRoutes.EndsChoice(owner.On)) views.End();
        var own = (MouseButtonMask)(1 << ((int)down.ButtonIndex - 1));
        return routes.Press((long)down.ButtonIndex, owner.On, drawn, (down.ButtonMask & ~own & (MouseButtonMask.Left | MouseButtonMask.Right | MouseButtonMask.Middle)) != 0);
    }
}
