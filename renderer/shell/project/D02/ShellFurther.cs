using System;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

/// <summary>
/// What the pointer does over a further pane: the view of an earlier place, the solver's own view and a preview's. Each is drawn with
/// Global's camera, zoom and pan, so a drag, a Ctrl+drag and the wheel do there what they do over Global, and every picture follows. It is
/// the one way from such a pane, and it leads to the view alone: nothing that is done there picks, turns or opens anything in the present state.
/// </summary>
public sealed class ShellFurther
{
    private readonly PastDrag _drag = new();

    /// <summary>Whether the last event belonged to a drag that began in a further pane: the views themselves then see nothing of it.</summary>
    public bool Owned => _drag.Owned;

    /// <summary>The release of a drag will not come: the window lost the focus, or something opened over the pane.</summary>
    public void LetGo() => _drag.Reset();

    /// <summary>
    /// Follows one input event. <paramref name="blocked"/>: something else has the pointer, and a drag that runs ends where it stands.
    /// <paramref name="within"/>: whether a window point is in a further pane with nothing over it. <paramref name="view"/>: the view whose
    /// camera, zoom and pan the panes have. Returns true for an event that the view took.
    /// </summary>
    public bool Follow(InputEvent input, bool blocked, Func<Vector2, bool> within, ulong view, ShellCamera camera, ShellPan pan, Func<ulong, Vector2> pane,
        Func<ulong, double> factor, Func<InputEvent, Func<Vector2, ulong?>, bool> zoom)
    {
        ulong? At(Vector2 point) => within(point) ? view : null;
        var button = input as InputEventMouseButton;
        int held = button?.ButtonIndex switch { MouseButton.Left => 1, MouseButton.Right => 2, _ => 0 };
        // A press while another button is down begins nothing, as over the views (InputRoutes.Press).
        bool starts = button is { Pressed: true } && held != 0 && camera.Armed == ShellCamera.DragKind.None && !pan.Dragging && within(button.Position);
        bool dragged = _drag.Follow(blocked, button is { Pressed: true }, button is { Pressed: false }, input is InputEventMouseMotion, held, starts,
            () => camera.Follow(input, within) | pan.Follow(input, At, pane, factor), () => { camera.LetGo(); pan.LetGo(); });
        return dragged || !blocked && held == 0 && button != null && zoom(input, At);
    }
}
