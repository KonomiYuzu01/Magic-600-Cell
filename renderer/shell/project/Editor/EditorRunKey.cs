using System;
using Godot;

namespace Magic600.Shell.Editor;

/// <summary>
/// The run key of the editor's code field, Ctrl+Enter (ADR-D01.58). Outside the field the key is a row's in the one key
/// map, and inside it Godot's own binding would add a line, so this node takes it first: Godot hands an input event to
/// the deepest node of the tree first, and this one is below the shell, whose <c>_Input</c> feeds the router.
/// </summary>
internal sealed partial class EditorRunKey : Node
{
    /// <summary>Whether the code field has the focus: only then is the key the editor's.</summary>
    public Func<bool>? Typing { get; init; }
    public Action? Run { get; init; }
    /// <summary>Whether the press was taken, so that its repeats and its release are taken too.</summary>
    private bool _held;

    public override void _Input(InputEvent @event)
    {
        if (@event is not InputEventKey { PhysicalKeycode: Key.Enter } key)
        {
            return;
        }
        var press = key is { Pressed: true, Echo: false };
        if (press)
        {
            _held = Typing?.Invoke() == true
                && key is { CtrlPressed: true, ShiftPressed: false, AltPressed: false, MetaPressed: false };
        }
        if (!_held)
        {
            return;
        }
        GetViewport().SetInputAsHandled();
        _held = key.Pressed;
        if (press)
        {
            Run?.Invoke();
        }
    }
}
