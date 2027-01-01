using System;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell;

/// <summary>
/// The keys of the second window, below its surface, so that they come here first. A key belongs to the window in which it went down: what
/// one of the puzzle's still does here writes nothing. One that the surface's text does not take has its row by the main window's key map,
/// under the rule of the surface (<see cref="Surfaces.Refuses"/>): nothing here turns, checks, previews, commits, travels or steps
/// in one of the two histories.
/// </summary>
internal sealed partial class SurfaceWindowKeys : Node
{
    public Func<string, Binding?>? RowOf { get; init; }
    /// <summary>Says why a key does nothing here.</summary>
    public Action<string>? Says { get; init; }
    private readonly HeldInput _keys = new();

    /// <summary>The window lost the focus.</summary>
    public void LetGo() => _keys.LetGo();

    public override void _Input(InputEvent @event)
    {
        if (@event is InputEventKey key && !_keys.Counts((long)key.PhysicalKeycode, key.Pressed, key.Echo))
        {
            GetViewport().SetInputAsHandled();
        }
    }

    public override void _UnhandledKeyInput(InputEvent @event)
    {
        if (@event is not InputEventKey { Pressed: true, Echo: false } key || ShellAdapters.Surfaces.Second is not { } surface)
        {
            return;
        }
        var name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
        if (RowOf?.Invoke(name) is not { } row)
        {
            return;
        }
        GetViewport().SetInputAsHandled();
        if (ShellAdapters.Surfaces.Refuses(surface, row.Command, row.Argument) is { } why)
        {
            Says?.Invoke(why);
            return;
        }
        ShellDocuments.Run?.Invoke(row.Command, row.Argument, UserEvent.Key(name));
    }
}
