using System;
using Godot;

namespace Magic600.Chrome;

// A text that is read and copied, never edited. A press in it takes the keyboard for the keys that move, select and copy
// (KeyMapModel.ReadKeeps). Any other key, Esc too, and a press on anything else end that before the window asks who has the
// keyboard: a control hears an input before what it lies in, so the key goes on as if the text had never had it.
public sealed partial class ReadText : TextEdit
{
    // Where the text stands in a box of its own: what Esc does while the keyboard is in it. That Esc is spent on it.
    public Action? Escaped { get; init; }

    public override void _Input(InputEvent @event)
    {
        if (!HasFocus()) return;
        if (Escaped != null && @event is InputEventKey { Pressed: true, Keycode: Key.Escape }) { GetViewport().SetInputAsHandled(); Escaped(); return; }
        bool goes = @event switch
        {
            InputEventKey { Pressed: true } key => !KeyMapModel.ReadKeeps(Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode))),
            InputEventMouseButton { Pressed: true } => MakeInputLocal(@event) is InputEventMouseButton press && !new Rect2(Vector2.Zero, Size).HasPoint(press.Position),
            _ => false,
        };
        if (goes) ReleaseFocus();
    }
}
