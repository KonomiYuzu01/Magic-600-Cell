using System;
using Godot;

namespace Magic600.Chrome;

// The border between two seats of a style's plan (S5.13). It looks as the other edges of the window do: the pointer's shape tells it. How far it goes is the
// plan's word (PlanChoice.Drag); it stays through the layouts that its own drag makes, or the press would end with the first of them.
internal sealed partial class SeatGrip : Control
{
    private readonly bool row;
    private readonly Func<int> size;
    private readonly Action<int> drag;
    private readonly Action ended;
    // Where the press was, and how much the first of the two had then; null while no button holds the border.
    private (float At, int Size)? held;
    public bool Held => held != null;

    public SeatGrip(bool row, Func<int> size, Action<int> drag, Action ended)
    {
        (this.row, this.size, this.drag, this.ended, Name) = (row, size, drag, ended, "SeatGrip");
        (MouseFilter, MouseDefaultCursorShape) = (MouseFilterEnum.Stop, row ? CursorShape.Hsize : CursorShape.Vsize);
    }

    // No wider than the other edges, and in the middle of the gap.
    public void Lay(PaneRect gap)
    {
        float wide = Math.Max(FrameFit.Divider, row ? gap.Width : gap.Height);
        (Position, Size) = row ? (new Vector2(gap.X + (gap.Width - wide) / 2, gap.Y), new Vector2(wide, gap.Height)) : (new Vector2(gap.X, gap.Y + (gap.Height - wide) / 2), new Vector2(gap.Width, wide));
    }

    private void LetGo() { if (held == null) return; held = null; ended(); }
    public override void _Notification(int what) { if (what == NotificationExitTree) held = null; }

    public override void _GuiInput(InputEvent input)
    {
        if (input is InputEventMouseButton { ButtonIndex: MouseButton.Left } button)
        {
            AcceptEvent(); if (!button.Pressed) LetGo(); else held = (row ? button.GlobalPosition.X : button.GlobalPosition.Y, size());
        }
        else if (input is InputEventMouseMotion move && held is { } from)
        {
            if ((move.ButtonMask & MouseButtonMask.Left) == 0) { LetGo(); return; }
            drag(from.Size + (int)Math.Round((row ? move.GlobalPosition.X : move.GlobalPosition.Y) - from.At)); AcceptEvent();
        }
    }
}
