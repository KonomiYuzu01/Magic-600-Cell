using System;
using Godot;

namespace Magic600.Shell.D02;

/// <summary>
/// The view rotation the owner asked for on 26 November 2026, as Look Lab turns its window, with the owner's mouse
/// bindings of 1 December 2026 in the Global and Local views: a right-button drag rotates in 4D, turning the camera in
/// the x–w and y–w planes, and a left-button drag rotates in 3D, turning the 3D spin in the x–z and y–z planes, each at
/// 0.004 rad per pixel (Look Lab's <c>GlobalLayout.Drag</c> through <c>LookViewport.Drag</c>, with the default preset's
/// inertia of 0) and in the directions of 26 November. Ctrl+left-drag pans (<see cref="ShellPan"/>) and Ctrl+right-drag
/// is unbound, so a press with Ctrl held never turns the camera. A press becomes a drag only after it moves three
/// pixels, so a click stays a click: a left click picks, Ctrl+left click with the grip held is the grip gesture and a
/// right click opens the context menu. Pure apart from Godot's input types; the shell sends <see cref="ChainCamera"/>
/// (the chain projection) or the spin to the core.
/// </summary>
public sealed class ShellCamera
{
    /// <summary>Look Lab's drag rate.</summary>
    public const double RadiansPerPixel = .004;

    /// <summary>How far a press moves before it turns the camera.</summary>
    public const float DragThreshold = 3;

    /// <summary>The 4D rotation, row-major (<c>q[row * 4 + column]</c>), as Look Lab keeps <c>q</c>.</summary>
    public double[] Q { get; } = Identity();

    /// <summary>The 3D spin of a layout projection, row-major, as Look Lab keeps <c>spin</c>.</summary>
    public double[] Spin { get; } = Identity();

    /// <summary>True when the camera turned since the shell last sent it.</summary>
    public bool Dirty { get; set; }

    /// <summary>How many drag steps turned the camera (4D or 3D) since the start.</summary>
    public int Turns { get; private set; }

    /// <summary>True while a press in the opening has become a drag.</summary>
    public bool Dragging { get; private set; }

    /// <summary>What a press arms (owner, 1 December 2026): the 4D turn, the 3D spin, an unbound drag or nothing.</summary>
    public enum DragKind
    {
        None,
        Turn4D,
        Spin3D,
        Unbound,
    }

    /// <summary>
    /// The owner's bindings of 1 December 2026 for a press inside a view: right rotates in 4D, left in 3D, Ctrl+left
    /// pans (<see cref="ShellPan"/> takes it, so the camera arms nothing) and Ctrl+right is unbound.
    /// </summary>
    public static DragKind Binding(MouseButton button, bool ctrl) => (button, ctrl) switch
    {
        (MouseButton.Right, false) => DragKind.Turn4D,
        (MouseButton.Left, false) => DragKind.Spin3D,
        (MouseButton.Right, true) => DragKind.Unbound,
        _ => DragKind.None,
    };

    /// <summary>What the press now held armed.</summary>
    public DragKind Armed { get; private set; }

    private MouseButton _button;
    private Vector2 _from;
    private Vector2 _pending;

    public static double[] Identity() => new double[] { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };

    /// <summary>
    /// Follows one input event. A left or right press inside the opening arms its <see cref="Binding"/>; motion with
    /// that button held turns the camera once it has moved <see cref="DragThreshold"/> pixels, the 4D rotation for the
    /// right button and the 3D spin for the left; the release ends it. An unbound drag (Ctrl+right) turns nothing but is
    /// still a drag, so its release opens no context menu. Returns true for an event the drag took, which the shell then
    /// marks handled.
    /// </summary>
    public bool Follow(InputEvent input, Func<Vector2, bool> inOpening)
    {
        switch (input)
        {
            case InputEventMouseButton { ButtonIndex: MouseButton.Left or MouseButton.Right } button:
                if (button.Pressed)
                {
                    _button = button.ButtonIndex;
                    Armed = inOpening(button.Position) ? Binding(button.ButtonIndex, button.CtrlPressed) : DragKind.None;
                    _from = button.Position;
                    _pending = Vector2.Zero;
                    Dragging = false;
                    return false;
                }
                if (button.ButtonIndex != _button)
                {
                    return false;
                }
                var dragged = Dragging;
                Armed = DragKind.None;
                Dragging = false;
                return dragged;
            case InputEventMouseMotion motion when Armed != DragKind.None && (motion.ButtonMask & Mask(_button)) != 0:
                _pending += motion.Relative;
                if (!Dragging && motion.Position.DistanceTo(_from) < DragThreshold)
                {
                    return false;
                }
                Dragging = true;
                if (Armed == DragKind.Turn4D)
                {
                    Turn(_pending.X * RadiansPerPixel, _pending.Y * RadiansPerPixel);
                }
                else if (Armed == DragKind.Spin3D)
                {
                    SpinBy(_pending.X * RadiansPerPixel, _pending.Y * RadiansPerPixel);
                }
                _pending = Vector2.Zero;
                return true;
            default:
                return false;
        }
    }

    /// <summary>K2 P4-09: ends the gesture where it stands, for the window lost the focus or the view was reset. The
    /// button's release is no click then (Shell._held).</summary>
    public void LetGo()
    {
        Armed = DragKind.None;
        Dragging = false;
        _pending = Vector2.Zero;
    }

    /// <summary>K2 P4-09: the opening picture's 4D rotation and 3D spin, at once.</summary>
    public void Reset()
    {
        Identity().CopyTo(Q, 0);
        Identity().CopyTo(Spin, 0);
        Dirty = true;
    }

    private static MouseButtonMask Mask(MouseButton button) =>
        button == MouseButton.Right ? MouseButtonMask.Right : MouseButtonMask.Left;

    /// <summary>
    /// A right-button drag (owner, 1 December 2026: right-drag rotates in 4D): turns the 4D rotation by the two drag
    /// angles in Look Lab's sense, the near side (large w, which the projection magnifies) following the pointer. The
    /// core applies Q as it is (x' = Q x), where Look Lab's shader applies the transpose of its q, so the x–w turn takes
    /// the opposite angle to Look Lab's <c>GlobalLayout.Drag</c>: a rightward drag moves the near side right, as in Look
    /// Lab (owner, 26 November 2026: "转动时左右的方向反了"). A downward drag already moves the near side down (screen y
    /// runs down, the core's y up), so the y–w turn keeps its angle. The spin is left as it is.
    /// </summary>
    public void Turn(double ax, double ay)
    {
        Finite(ax, ay);
        Rotate(Q, 0, 3, -ax);
        Rotate(Q, 1, 3, ay);
        Dirty = true;
        Turns++;
    }

    /// <summary>
    /// A left-button drag (owner, 1 December 2026: left-drag rotates in 3D): turns the 3D spin by the two drag angles in
    /// Look Lab's own convention, as a drag turned it before the split, and leaves the 4D rotation as it is. Local and
    /// the Hopf rings draw the spin; the chain projection draws it after Q (<see cref="Chain"/>).
    /// </summary>
    public void SpinBy(double ax, double ay)
    {
        Finite(ax, ay);
        Rotate(Spin, 0, 2, ax);
        double c = Math.Cos(ay), s = Math.Sin(ay);
        for (var j = 0; j < 4; j++)
        {
            double y = Spin[j * 4 + 1], z = Spin[j * 4 + 2];
            Spin[j * 4 + 1] = c * y - s * z;
            Spin[j * 4 + 2] = s * y + c * z;
        }
        Dirty = true;
        Turns++;
    }

    private static void Finite(double ax, double ay)
    {
        if (!double.IsFinite(ax) || !double.IsFinite(ay))
        {
            throw new ArgumentException("finite drag angles required");
        }
    }

    /// <summary>Rotates rows <paramref name="a"/> and <paramref name="b"/> of a row-major 4×4 matrix (Look Lab's
    /// <c>Geometry.Rotate</c>): the rotation is applied on the left, in the world's frame.</summary>
    public static void Rotate(double[] q, int a, int b, double angle)
    {
        double c = Math.Cos(angle), s = Math.Sin(angle);
        for (var j = 0; j < 4; j++)
        {
            double x = q[a * 4 + j], y = q[b * 4 + j];
            q[a * 4 + j] = c * x - s * y;
            q[b * 4 + j] = s * x + c * y;
        }
    }

    /// <summary>
    /// What the chain projection draws, row-major: the spin after the 4D rotation (spinᵀ · Q), the spin transposed as
    /// the core applies the spin it is sent for Local and the Hopf rings (the shell sends the row-major spin as it lies),
    /// so a left drag turns the chain's 3D picture as it turns theirs. The spin leaves w alone, so it turns the projected
    /// picture and never moves a cell nearer the 4D eye.
    /// </summary>
    public double[] Chain()
    {
        var m = new double[16];
        for (var row = 0; row < 4; row++)
        {
            for (var column = 0; column < 4; column++)
            {
                double sum = 0;
                for (var k = 0; k < 4; k++)
                {
                    sum += Spin[k * 4 + row] * Q[k * 4 + column];
                }
                m[row * 4 + column] = sum;
            }
        }
        return m;
    }

    /// <summary><see cref="Chain"/> in the core's layout: a column-major float4x4, for <c>m6h_set_camera</c>.</summary>
    public float[] ChainCamera()
    {
        var chain = Chain();
        var m = new float[16];
        for (var row = 0; row < 4; row++)
        {
            for (var column = 0; column < 4; column++)
            {
                m[column * 4 + row] = (float)chain[row * 4 + column];
            }
        }
        return m;
    }

    /// <summary>The 4D rotation in the core's layout: a column-major float4x4 (sa2_interop.h's camera_matrix).</summary>
    public float[] ColumnMajor()
    {
        var m = new float[16];
        for (var row = 0; row < 4; row++)
        {
            for (var column = 0; column < 4; column++)
            {
                m[column * 4 + row] = (float)Q[row * 4 + column];
            }
        }
        return m;
    }
}
