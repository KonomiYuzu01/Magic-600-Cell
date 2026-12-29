using System;
using Godot;

namespace Magic600.Chrome;

// A line that shows what a run returned, or its beginning. A press on it, or Tab, gives it the keyboard, and the key that copies takes the whole value
// (RunLeft). Any other key goes on as if the line had never had it, as in ReadText.
public sealed partial class RunLine : Label, IOwnKeys
{
    private readonly Action<RunLeft> copies;
    private RunLeft? left;

    public RunLine(Action<RunLeft> copies) { this.copies = copies; FocusEntered += QueueRedraw; FocusExited += QueueRedraw; }

    /// <summary>The value whose line this is, or null: a line of anything else takes no keyboard. reached: whether Tab comes to it too.</summary>
    public void Holds(RunLeft? value, bool reached = true)
    {
        left = value; FocusMode = value == null ? FocusModeEnum.None : reached ? FocusModeEnum.All : FocusModeEnum.Click;
    }

    private static string Of(InputEventKey key) => Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));

    public override void _Input(InputEvent @event)
    {
        if (HasFocus() && @event is InputEventKey { Pressed: true } key && !KeyMapModel.LineKeeps(Of(key))) ReleaseFocus();
    }

    public override void _GuiInput(InputEvent @event)
    {
        if (left is not { } value || @event is not InputEventKey { Pressed: true, Echo: false } key || !KeyMapModel.Copies(Of(key))) return;
        AcceptEvent(); copies(value);
    }

    public override void _Draw()
    {
        if (HasFocus()) DrawStyleBox(GetThemeStylebox("focus", "Button"), new Rect2(Vector2.Zero, Size));
    }
}
