using System;
using Godot;

namespace Magic600.Shell.Editor;

/// <summary>
/// Editor-local keys of the code field (ADR-D01.58, Q9.4): Ctrl+Enter runs the command at the cursor, F1 opens the
/// cursor reference (replacing the one-word help card while editing), and Ctrl+F / Ctrl+H open Find and Replace.
/// Godot hands an input event to the deepest node first, so this node intercepts before the shell and frame.
/// </summary>
internal sealed partial class EditorRunKey : Node
{
    /// <summary>Whether the code field has the focus: only then are these keys the editor's.</summary>
    public Func<bool>? Typing { get; init; }
    public Action? Run { get; init; }
    public Action? Lookup { get; init; }
    public Action? Save { get; init; }
    public Action<bool>? Find { get; init; }
    /// <summary>What a key does in the reference or the find bar before anyone else has it (<see cref="Nearest"/>), or null.</summary>
    public Func<InputEventKey, Action?>? Nearer { get; init; }
    private readonly TakenKey _taken = new();

    /// <summary>
    /// Escape closes the reference or the find bar from whatever has the focus in it, and the reference also from the code; Enter
    /// takes the reference's row. With the focus on a button the shell would take Escape for the pending preview, and it does that
    /// before any control is asked. <paramref name="offers"/>: the list of words is open in the code, and Escape is that list's.
    /// </summary>
    public static Action? Nearest(InputEventKey key, CodeEdit code, bool offers, EditorLookupPopup lookup, EditorFindBar find)
    {
        var focus = code.GetViewport()?.GuiGetFocusOwner();
        bool In(Control part) => focus != null && part.Visible && part.IsAncestorOf(focus);
        return key.Keycode switch
        {
            Key.Escape when In(lookup) => () => lookup.Close(true),
            Key.Escape when lookup.Visible && focus == code && !offers => () => lookup.Close(false),
            Key.Escape when In(find) => () => find.Close(true),
            Key.Enter or Key.KpEnter when In(lookup) => lookup.Enter,
            _ => null,
        };
    }

    public override void _Input(InputEvent @event)
    {
        if (@event is not InputEventKey key)
        {
            return;
        }
        if (_taken.Holds((long)key.PhysicalKeycode, key.Pressed, key.Echo))
        {
            GetViewport().SetInputAsHandled();
            return;
        }
        if (key is not { Pressed: true, Echo: false })
        {
            return;
        }
        var fire = Nearer?.Invoke(key);
        if (fire == null && Typing?.Invoke() == true && !key.ShiftPressed && !key.AltPressed && !key.MetaPressed)
        {
            if (key is { PhysicalKeycode: Key.Enter, CtrlPressed: true }) fire = Run;
            else if (key is { Keycode: Key.F1, CtrlPressed: false }) fire = Lookup;
            else if (key is { Keycode: Key.F, CtrlPressed: true }) fire = () => Find?.Invoke(false);
            else if (key is { Keycode: Key.H, CtrlPressed: true }) fire = () => Find?.Invoke(true);
        }
        // P7.35: the text becomes its module's next version.
        if (fire == null && Typing?.Invoke() == true && key is { Keycode: Key.S, CtrlPressed: true, ShiftPressed: true, AltPressed: false, MetaPressed: false }) fire = Save;
        if (fire == null)
        {
            return;
        }
        _taken.Take((long)key.PhysicalKeycode);
        GetViewport().SetInputAsHandled();
        fire();
    }
}
