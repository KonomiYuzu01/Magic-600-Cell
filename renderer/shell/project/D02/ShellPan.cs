using System;
using System.Collections.Generic;
using Godot;

namespace Magic600.Shell.D02;

/// <summary>
/// The pan the owner asked for on 1 December 2026 ("Raise the Global/Local zoom-in limit, and add pan"; "Ctrl+left-drag
/// pans"): a Ctrl+left drag in a drawn view moves that view's picture inside its pane, one pixel of picture for each
/// pixel of pointer. Each view (Global, Local) keeps its own offset, in window pixels, x right and y down. The offset is
/// clamped so the picture never leaves the pane entirely (<see cref="Reach"/>), it is clamped again when the view zooms
/// out or its pane shrinks (<see cref="Refit"/>), and it returns to zero when the view's opening is restored (a new
/// opening shape through <see cref="ShellShape.Set"/>). A press becomes a drag only after it moves
/// <see cref="ShellCamera.DragThreshold"/> pixels, so a Ctrl+left click stays the grip gesture. The pan is view-only:
/// it never touches the session, the labels or the command log. Pure apart from Godot's input types.
/// </summary>
/// <remarks>
/// Drawn by the core since its ABI 11 (sa2_view_pan_set, the host's version 16; a candidate that merges only with the
/// owner's acceptance of that core change): the shell sends each view's offset, rounded to whole pixels, when it
/// changes (Shell.SendPan), and the core moves the view's picture inside its pane by it, the scissor kept at the pane
/// and the viewport grown so the parts the pan brings in are drawn. A window pixel is a pixel of the core's target. A
/// pick and the anchors follow the offset. This class only keeps each view's offset, clamped and reset.
/// </remarks>
public sealed class ShellPan
{
    /// <summary>
    /// The least share of half the pane's shorter side that the opening zoom's picture spans: the opening fits the
    /// picture to its pane, the chain projection's picture spans about 0.47 of it and Local's cap about 0.86.
    /// </summary>
    public const double PictureShare = .4;

    /// <summary>How near the pane's centre, as a share of half its shorter side, the picture's nearest edge may come.</summary>
    public const double Keep = .5;

    private readonly Dictionary<ulong, Vector2> _offsets = new();
    private ulong? _view;
    private Vector2 _from;
    private Vector2 _pending;

    /// <summary>True while a Ctrl+left press in a view has become a pan.</summary>
    public bool Dragging { get; private set; }

    /// <summary>How many drag steps moved a view's pan since the start.</summary>
    public int Steps { get; private set; }

    /// <summary>A view's offset in window pixels (zero until a Ctrl+left drag moves it).</summary>
    public Vector2 Offset(ulong view) => _offsets.TryGetValue(view, out var offset) ? offset : Vector2.Zero;

    /// <summary>
    /// How far the picture's centre may move from the pane's centre: half the pane's shorter side times
    /// (<see cref="Keep"/> + <see cref="PictureShare"/> × the zoom factor). The picture's radius is at least
    /// PictureShare × the factor × that half, so its nearest edge stays within Keep of the half from the pane's centre,
    /// and part of the picture is always in the pane; a larger zoom draws a larger picture and reaches further.
    /// </summary>
    public static double Reach(Vector2 pane, double factor)
    {
        if (!double.IsFinite(factor) || factor <= 0)
        {
            throw new ArgumentException("a positive finite zoom factor required", nameof(factor));
        }
        var half = Math.Max(0, Math.Min(pane.X, pane.Y)) / 2.0;
        return half * (Keep + PictureShare * factor);
    }

    /// <summary>An offset clamped to <see cref="Reach"/>: a longer one keeps its direction at the reach's length.</summary>
    public static Vector2 Clamp(Vector2 offset, Vector2 pane, double factor)
    {
        var reach = Reach(pane, factor);
        var length = offset.Length();
        return length <= reach ? offset : length > 0 ? offset * (float)(reach / length) : Vector2.Zero;
    }

    /// <summary>
    /// Follows one input event: a left press with Ctrl held in a drawn view arms a pan of that view; motion with the
    /// button held moves it once it has moved <see cref="ShellCamera.DragThreshold"/> pixels; the release ends it.
    /// <paramref name="viewAt"/> answers the view under a window point, <paramref name="pane"/> a view's pane size and
    /// <paramref name="factor"/> its zoom factor. Returns true for an event the pan took (the release of a pan included,
    /// so it neither picks nor makes the grip gesture), which the shell then marks handled.
    /// </summary>
    public bool Follow(InputEvent input, Func<Vector2, ulong?> viewAt, Func<ulong, Vector2> pane, Func<ulong, double> factor)
    {
        switch (input)
        {
            case InputEventMouseButton { ButtonIndex: MouseButton.Left } button:
                if (button.Pressed)
                {
                    _view = button.CtrlPressed ? viewAt(button.Position) : null;
                    _from = button.Position;
                    _pending = Vector2.Zero;
                    Dragging = false;
                    return false;
                }
                var dragged = Dragging;
                _view = null;
                Dragging = false;
                return dragged;
            case InputEventMouseMotion motion when _view is ulong view && (motion.ButtonMask & MouseButtonMask.Left) != 0:
                _pending += motion.Relative;
                if (!Dragging && motion.Position.DistanceTo(_from) < ShellCamera.DragThreshold)
                {
                    return false;
                }
                Dragging = true;
                Move(view, _pending, pane(view), factor(view));
                _pending = Vector2.Zero;
                return true;
            default:
                return false;
        }
    }

    /// <summary>Moves a view's picture by a pointer step, clamped; answers true when the offset changed.</summary>
    public bool Move(ulong view, Vector2 by, Vector2 pane, double factor)
    {
        if (!float.IsFinite(by.X) || !float.IsFinite(by.Y))
        {
            throw new ArgumentException("a finite step required", nameof(by));
        }
        var before = Offset(view);
        var after = Clamp(before + by, pane, factor);
        if (after == before)
        {
            return false;
        }
        _offsets[view] = after;
        if (Dragging) Steps++; // The finder moves the picture too, and that is no step of the solver's.
        return true;
    }

    /// <summary>
    /// Clamps a view's offset again after its zoom or its pane changed (zooming out reaches less far). A pane with no
    /// area (Local's opening hidden, or a layout in passing) keeps the offset, so a hidden view does not lose its pan.
    /// </summary>
    public void Refit(ulong view, Vector2 pane, double factor)
    {
        if (pane.X > 0 && pane.Y > 0 && _offsets.TryGetValue(view, out var offset))
        {
            _offsets[view] = Clamp(offset, pane, factor);
        }
    }

    /// <summary>K2 P4-09: ends the gesture where it stands (<see cref="ShellCamera.LetGo"/>).</summary>
    public void LetGo()
    {
        _view = null;
        Dragging = false;
        _pending = Vector2.Zero;
    }

    /// <summary>Returns a view's picture to the pane's centre (its opening was restored).</summary>
    public void Reset(ulong view) => _offsets.Remove(view);
}
