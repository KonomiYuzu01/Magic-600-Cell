using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

// One of the six 4D coordinate planes (P10.21, P10.22):
// A and B are axis indices (0=x, 1=y, 2=z, 3=w), Name is "x–y" etc.,
// Sign converts clockwise screen angular delta around the view into the left-Givens angle on Q so the point
// under the pointer moves with the hand (screen y runs down, core y runs up).
public sealed record RingPlane(int A, int B, string Name, int Sign);

// One of the four 4D coordinate axes (P10.23).
public sealed record RingAxis(int Index, string Name);

// The placed hit rectangles for the 6 plane rings (indexed 0..5) and 4 axis buttons (indexed 0..3) strictly
// inside the RoundView strip around RoundRoom.Opening.
public sealed record RingPlacement(IReadOnlyList<PaneRect> Rings, IReadOnlyList<PaneRect> Axes);

// Package P10 (P10.21–P10.23, P10.25; ADR-D03.18 rev7, Q12.2, H3.2):
// Six rings round a view, one for each plane of two axes, plus the four axis names.
// Reads and writes the view's live Q directly and marks Dirty; holds no 4D rotation of its own.
public sealed class ViewRings
{
    public const double StepDegrees = 5.0;
    public const double ShiftStepDegrees = 15.0;
    public const double StepRadians = StepDegrees * Math.PI / 180.0;
    public const double ShiftStepRadians = ShiftStepDegrees * Math.PI / 180.0;
    private const double MinDragRadius = 4.0;

    public static readonly IReadOnlyList<RingPlane> CoordinatePlanes = Array.AsReadOnly(new RingPlane[]
    {
        new(0, 1, "x\u2013y", -1),
        new(0, 2, "x\u2013z", -1),
        new(0, 3, "x\u2013w", -1),
        new(1, 2, "y\u2013z", +1),
        new(1, 3, "y\u2013w", +1),
        new(2, 3, "z\u2013w", +1),
    });

    public static readonly IReadOnlyList<RingAxis> Axes = Array.AsReadOnly(new RingAxis[]
    {
        new(0, "x"), new(1, "y"), new(2, "z"), new(3, "w"),
    });

    private readonly Func<double[]> _getQ;
    private readonly Action _markDirty;
    private double _lastAngle;
    private bool _hasLastAngle;
    private int _focusedRing;

    // Why a ring or an axis turns nothing in the picture that stands now, or null: asked for those through w and for the others.
    private readonly Func<bool, string?> _still;

    public ViewRings(Func<double[]> getQ, Action markDirty, Func<bool, string?>? still = null)
    {
        _still = still ?? (_ => null);
        _getQ = getQ ?? throw new ArgumentNullException(nameof(getQ));
        _markDirty = markDirty ?? throw new ArgumentNullException(nameof(markDirty));
    }

    public ViewRings(double[] q, Action markDirty) : this(() => q, markDirty) { }

    public IReadOnlyList<RingPlane> Planes => CoordinatePlanes;
    public string? StillPlane(int planeIndex) => _still(CoordinatePlanes[planeIndex].B == 3);
    public string? StillAxis(int axis) => _still(axis == 3);
    // The axis on which the eye stands: w where the picture turns through w, else z, which comes out of the screen.
    public int Eye => _still(true) == null ? 3 : 2;
    public double[] Q => _getQ();
    public bool HasFocus { get; set; }

    public int FocusedRing
    {
        get => _focusedRing;
        set => _focusedRing = ((value % CoordinatePlanes.Count) + CoordinatePlanes.Count) % CoordinatePlanes.Count;
    }

    public int? DraggingPlane { get; private set; }

    public event Action? Changed;

    // Wraps a radian angle difference into (-pi, pi] so dragging across half a turn (±pi) never jumps.
    public static double WrapDelta(double delta)
    {
        if (!double.IsFinite(delta)) return 0.0;
        while (delta > Math.PI) delta -= 2.0 * Math.PI;
        while (delta <= -Math.PI) delta += 2.0 * Math.PI;
        return delta;
    }

    // Left-multiplies row-major 4x4 matrix Q by a Givens rotation in plane (a, b) by angle (matches ShellCamera.Rotate).
    public static void RotatePlane(double[] q, int a, int b, double angle)
    {
        if (!double.IsFinite(angle) || angle == 0.0) return;
        double c = Math.Cos(angle), s = Math.Sin(angle);
        for (int j = 0; j < 4; j++)
        {
            double x = q[a * 4 + j], y = q[b * 4 + j];
            q[a * 4 + j] = c * x - s * y;
            q[b * 4 + j] = s * x + c * y;
        }
    }

    // P10.21, P10.22: turns directly in planeIndex alone, with the hand, composing on live Q and marking Dirty.
    public void TurnPlane(int planeIndex, double screenRadians)
    {
        if (planeIndex < 0 || planeIndex >= CoordinatePlanes.Count || !double.IsFinite(screenRadians) || screenRadians == 0.0) return;
        if (StillPlane(planeIndex) != null) return;
        RingPlane plane = CoordinatePlanes[planeIndex];
        RotatePlane(Q, plane.A, plane.B, plane.Sign * screenRadians);
        _markDirty();
        Safe.Raise(Changed);
    }

    // P10.22: starts a drag locked to one plane; tracks polar angle about view centre (cx, cy).
    public void BeginDrag(int planeIndex, double x, double y, double cx, double cy)
    {
        if (planeIndex < 0 || planeIndex >= CoordinatePlanes.Count) return;
        DraggingPlane = planeIndex;
        double dx = x - cx, dy = y - cy;
        if (dx * dx + dy * dy >= MinDragRadius * MinDragRadius)
        {
            _lastAngle = Math.Atan2(dy, dx);
            _hasLastAngle = true;
        }
        else
        {
            _hasLastAngle = false;
        }
    }

    public bool MoveDrag(double x, double y, double cx, double cy)
    {
        if (DraggingPlane is not { } planeIndex) return false;
        double dx = x - cx, dy = y - cy;
        if (dx * dx + dy * dy < MinDragRadius * MinDragRadius) return true;
        double angle = Math.Atan2(dy, dx);
        if (!_hasLastAngle)
        {
            _lastAngle = angle;
            _hasLastAngle = true;
            return true;
        }
        double delta = WrapDelta(angle - _lastAngle);
        _lastAngle = angle;
        if (delta != 0.0) TurnPlane(planeIndex, delta);
        return true;
    }

    public void EndDrag()
    {
        DraggingPlane = null;
        _hasLastAngle = false;
    }

    // P10.23: the smallest left-rotation that brings an axis to the eye within 1e-9 (the axis that points away from it included):
    // to +w where the picture turns through w, else to +z.
    public void AlignAxisToEye(int axis)
    {
        if (axis < 0 || axis > 3) throw new ArgumentOutOfRangeException(nameof(axis));
        if (StillAxis(axis) != null) return;
        double[] q = Q;
        int e = Eye, z = 5 - e;
        double vx = q[axis], vy = q[4 + axis], vz = q[z * 4 + axis], vw = q[e * 4 + axis];
        double sinLen = Math.Sqrt(vx * vx + vy * vy + vz * vz);
        if (sinLen < 1e-12)
        {
            if (vw < 0.0) RotatePlane(q, 0, e, Math.PI);
            _markDirty();
            Safe.Raise(Changed);
            return;
        }
        double norm = Math.Sqrt(sinLen * sinLen + vw * vw);
        double ux = vx / sinLen, uy = vy / sinLen, uz = vz / sinLen;
        double s = sinLen / norm, c = vw / norm;
        for (int col = 0; col < 4; col++)
        {
            double a = ux * q[col] + uy * q[4 + col] + uz * q[z * 4 + col];
            double b = q[e * 4 + col];
            double aNew = c * a - s * b;
            double bNew = s * a + c * b;
            double delta = aNew - a;
            q[col] += ux * delta;
            q[4 + col] += uy * delta;
            q[z * 4 + col] += uz * delta;
            q[e * 4 + col] = bNew;
        }
        _markDirty();
        Safe.Raise(Changed);
    }

    // P10.25: Left/Right turn the focused ring by 5 degrees (Shift: 15 degrees), acting ONLY while HasFocus.
    // Digits and all other keys return false so they pass through to pick layers / rooms elsewhere.
    public bool HandleKey(string key, bool shift)
    {
        if (!HasFocus) return false;
        double step = shift ? ShiftStepRadians : StepRadians;
        switch (key)
        {
            case "Left": TurnPlane(FocusedRing, -step); return true;
            case "Right": TurnPlane(FocusedRing, step); return true;
            default: return false;
        }
    }

    public void FocusNextRing(int delta) => FocusedRing += delta;

    // Four disjoint border bands strictly outside RoundRoom.Opening(place, strip).
    public static IReadOnlyList<PaneRect> StripBands(PaneRect place, int strip)
    {
        if (!RoundRoom.Stands(place.Width, place.Height, strip)) return Array.Empty<PaneRect>();
        PaneRect opening = RoundRoom.Opening(place, strip);
        return new[]
        {
            new PaneRect(place.X, place.Y, place.Width, strip),
            new PaneRect(place.X, opening.Bottom, place.Width, strip),
            new PaneRect(place.X, opening.Y, strip, opening.Height),
            new PaneRect(opening.Right, opening.Y, strip, opening.Height),
        };
    }

    // Pairwise-disjoint hit rectangles for all 6 plane rings (in CoordinatePlanes order) and 4 axis buttons
    // (x=top-right, y=bottom-right, z=bottom-left, w=top-left), all strictly outside RoundRoom.Opening.
    public static RingPlacement Place(PaneRect place, int strip)
    {
        if (!RoundRoom.Stands(place.Width, place.Height, strip))
            return new RingPlacement(Array.Empty<PaneRect>(), Array.Empty<PaneRect>());
        PaneRect open = RoundRoom.Opening(place, strip);
        int halfW = open.Width / 2, restW = open.Width - halfW;
        int halfH = open.Height / 2, restH = open.Height - halfH;

        var rings = new PaneRect[]
        {
            new(open.X, open.Bottom, open.Width, strip),               // 0: x–y (bottom edge)
            new(open.X + halfW, place.Y, restW, strip),                // 1: x–z (top-right edge)
            new(open.X, place.Y, halfW, strip),                        // 2: x–w (top-left edge, next to w)
            new(open.Right, open.Y + halfH, strip, restH),             // 3: y–z (right-bottom edge)
            new(open.Right, open.Y, strip, halfH),                     // 4: y–w (right-top edge)
            new(place.X, open.Y, strip, open.Height),                  // 5: z–w (left edge, from z bottom to w top)
        };
        var axes = new PaneRect[]
        {
            new(open.Right, place.Y, strip, strip),                    // 0: x (top-right corner)
            new(open.Right, open.Bottom, strip, strip),                // 1: y (bottom-right corner)
            new(place.X, open.Bottom, strip, strip),                   // 2: z (bottom-left corner)
            new(place.X, place.Y, strip, strip),                       // 3: w (top-left corner)
        };
        return new RingPlacement(rings, axes);
    }
}
