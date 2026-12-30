using System;
using Godot;

namespace Magic600.Chrome;

// K2, 28 December 2026: the inner edge of a side panel. A drag moves it as it moves the edges between the panes; the
// frame says how far (ChromeFrame.SideDock), and keeps the width for the panel. It looks as the other edges do: the pointer's
// shape tells it.
internal sealed partial class DockGrip : Control
{
    private readonly DockSide side;
    private readonly Func<int> width;
    private readonly Action<int> drag;
    private readonly Action ended;
    // Where the press was, and how wide the panel was then; null while no button holds the edge.
    private (float At, int Width)? held;

    public DockGrip(DockSide side, Func<int> width, Action<int> drag, Action ended)
    {
        (this.side, this.width, this.drag, this.ended, Name) = (side, width, drag, ended, side + "DockEdge");
        (CustomMinimumSize, MouseFilter, MouseDefaultCursorShape) = (new Vector2(FrameFit.Divider, 0), MouseFilterEnum.Stop, CursorShape.Hsize);
    }

    public override void _GuiInput(InputEvent input)
    {
        if (input is InputEventMouseButton { ButtonIndex: MouseButton.Left } button)
        {
            bool moved = held is { } was && was.Width != width();
            held = button.Pressed ? (button.GlobalPosition.X, width()) : null; AcceptEvent();
            if (!button.Pressed && moved) ended();
        }
        else if (input is InputEventMouseMotion move && held is { } from)
        {
            if ((move.ButtonMask & MouseButtonMask.Left) == 0)
            {
                held = null;
                if (from.Width != width()) ended();
                return;
            }
            int by = (int)Math.Round(move.GlobalPosition.X - from.At);
            drag(from.Width + (side == DockSide.Left ? by : -by)); AcceptEvent();
        }
    }
}
