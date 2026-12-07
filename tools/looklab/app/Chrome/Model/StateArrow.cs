using System;

namespace Magic600.Chrome;

// ADR-D03.25 (C9): how a view sees a point. Placed: inside the pane, at X and Y from 0 to 1 (y down). Outside: it
// has a projection that lands beyond the pane; X and Y are where, so a direction can be read. None: no projection in
// this view (the focus clip, the depth range, or at or beyond the 4D eye), and X, Y and Depth mean nothing. Depth is
// the distance from the viewer in the view's 3D picture: the smaller, the nearer.
public enum PlaceKind { None, Outside, Placed }

public readonly record struct SeenPoint(PlaceKind Kind, double X, double Y, double Depth)
{
    public static readonly SeenPoint None = new(PlaceKind.None, 0, 0, 0);
    public bool Placed => Kind == PlaceKind.Placed;
}

// The six cases of ADR-D03.25, in the ADR's order (a) to (f).
public enum ArrowCase { AtTarget, Apart, Overlapping, OutsidePane, NoProjection, NoRelation }

// What depends on the camera and the drawing density alone, never on the state (ADR-D03.25): the pane's size in
// pixels, L_min in pixels (the shortest length at which the arrow's shaft and head both draw), the band a view that
// has entered (c) must pass to return to (b), and the depth margin of the overlap mark's sign, in the units of the
// view's 3D picture.
public sealed record ArrowMetrics(double PaneWidth, double PaneHeight, double MinLength, double Band = StateArrow.Band, double DepthMargin = StateArrow.DepthMargin);

// A view's memory of case (c) (ADR-D03.25): it holds for one committed revision, one chart and one pane. A commit, or
// a change of the view's chart or pane, clears it; a turn of the camera does not.
public sealed class ArrowMemory
{
    private (int Revision, string Chart, string Pane)? at;
    public bool Overlapping { get; private set; }

    public void At(int revision, string chart, string pane)
    {
        var now = (revision, chart, pane);
        if (at == now) return;
        at = now; Overlapping = false;
    }

    public void Clear() { at = null; Overlapping = false; }
    internal void Enter(bool overlapping) => Overlapping = overlapping;
}

// What one view draws for the state arrow: its case; the arrow's two ends where an arrow is drawn (the tail at the
// Wanted piece's place, the head at the Target); a mark and its place where the case has one; and whether the Wanted
// piece is derived from the Target (under Home), which the arrow shows. Places are in the pane, 0 to 1, y down.
public sealed record ArrowDrawing(ArrowCase Case, (double X, double Y)? Tail, (double X, double Y)? Head, string? Mark, (double X, double Y)? MarkAt, bool Derived)
{
    public bool HasArrow => Tail != null && Head != null;
}

// ADR-D03.24 to .26 (C9; T2-K2 (o)): the state arrow of one view of the main pair, from the position the Wanted piece
// sits on now to the Target position. It is a straight chord between the two anchors as that view places them: no
// route, no twist, no macro, and the committed state only. The case is read from the tuple and from the view's own two
// points, so Global and Local may be in different cases at once. Nothing here reads how much of the orbit is left,
// and nothing may read a quantity from the arrow's length (ADR-D03.26): the length is the view's projection.
public static class StateArrow
{
    public const string Instrument = "arrow.state";
    public const string OverlapUnsigned = "mark.overlap.unsigned", OverlapToward = "mark.overlap.toward", OverlapAway = "mark.overlap.away";
    public const string OutsideDirected = "mark.outside.directed", OutsideUndirected = "mark.outside.undirected";
    // Tuned values (ADR-D03.25): the band is the ADR's; the margin is a first value for the sitting to judge.
    public const double Band = 1.25, DepthMargin = .08;

    private static readonly ArrowDrawing Nothing = new(ArrowCase.NoRelation, null, null, null, null, false);

    // `undefined` says the strip shows numeral.undefined as a whole (ADR-D02.6): no arrow is drawn there. `memory` is
    // the view's; null draws without the band.
    public static ArrowDrawing Of(SolvingState state, bool undefined, SeenPoint wanted, SeenPoint target, ArrowMetrics metrics, ArrowMemory? memory = null)
    {
        // (f) No relation: the tuple is invalid or unset, or the Target frame is unknown. Nothing is drawn from a
        // corrected tuple.
        if (undefined || state.Target is not int goal || state.WantedAt is not int from || state.Problems().Count > 0) return Nothing;
        bool derived = state.WantedDerived;
        // (a) At the Target: no arrow and no mark. A missing arrow never means solved.
        if (from == goal) return new ArrowDrawing(ArrowCase.AtTarget, null, null, null, null, derived);
        if (wanted.Placed && target.Placed)
        {
            double length = Length(wanted, target, metrics);
            bool overlapping = memory is { Overlapping: true } ? !(length > metrics.MinLength * metrics.Band) : length < metrics.MinLength;
            memory?.Enter(overlapping);
            // (b) Apart: the arrow.
            if (!overlapping) return new ArrowDrawing(ArrowCase.Apart, (wanted.X, wanted.Y), (target.X, target.Y), null, null, derived);
            // (c) Overlapping: the overlap mark at the Target anchor and no arrow. It is signed where the two ends'
            // depth differs by at least the margin: toward, when the Target is the nearer.
            double apart = wanted.Depth - target.Depth;
            string mark = Math.Abs(apart) >= metrics.DepthMargin ? (apart > 0 ? OverlapToward : OverlapAway) : OverlapUnsigned;
            return new ArrowDrawing(ArrowCase.Overlapping, null, null, mark, (target.X, target.Y), derived);
        }
        if (wanted.Placed || target.Placed)
        {
            SeenPoint placed = wanted.Placed ? wanted : target, other = wanted.Placed ? target : wanted;
            // (e) One end with no projection: the undirected outside mark at the placed end, and no arrow, because a
            // point pushed past the eye gives a false direction.
            if (other.Kind == PlaceKind.None) return new ArrowDrawing(ArrowCase.NoProjection, null, null, OutsideUndirected, (placed.X, placed.Y), derived);
            // (d) One end outside the pane: the arrow runs between the placed end and the pane's edge toward the
            // other end, and its outside end carries the outside mark in place of an anchor. Where that run is too
            // short for a shaft and a head, the mark stands alone at the edge: an empty arrow is never drawn.
            (double X, double Y) edge = Edge(placed, other);
            var end = new SeenPoint(PlaceKind.Placed, edge.X, edge.Y, other.Depth);
            if (Length(placed, end, metrics) < metrics.MinLength) return new ArrowDrawing(ArrowCase.OutsidePane, null, null, OutsideDirected, edge, derived);
            return wanted.Placed
                ? new ArrowDrawing(ArrowCase.OutsidePane, (wanted.X, wanted.Y), edge, OutsideDirected, edge, derived)
                : new ArrowDrawing(ArrowCase.OutsidePane, edge, (target.X, target.Y), OutsideDirected, edge, derived);
        }
        // With neither anchor placed the view draws nothing.
        return new ArrowDrawing(wanted.Kind == PlaceKind.Outside && target.Kind == PlaceKind.Outside ? ArrowCase.OutsidePane : ArrowCase.NoProjection, null, null, null, null, derived);
    }

    // A case by the ADR's letter, (a) to (f), for a dump.
    public static string Letter(ArrowCase found) => ((char)('a' + (int)found)).ToString();

    // What a mark's placeholder shows until the art line draws it (the art hooks list, section 11.1). The overlap
    // mark is a ring: 1 puts a dot inside it (toward), -1 a cross (away), 0 nothing. The outside mark is a short bar,
    // with a chevron where it has a direction. Null: the name is no mark of the arrow's.
    public static int? OverlapSign(string? mark) => mark switch { OverlapUnsigned => 0, OverlapToward => 1, OverlapAway => -1, _ => null };
    public static bool? OutsideHasDirection(string? mark) => mark switch { OutsideDirected => true, OutsideUndirected => false, _ => null };

    // A drawing moved from a pane's own places into a surface that holds the pane: the pane's corner is at (x, y) and
    // its size is (width, height), each as a share of that surface. Local's layer covers its slot, and the view draws
    // in the slot's opening.
    public static ArrowDrawing In(ArrowDrawing drawing, double x, double y, double width, double height)
    {
        (double X, double Y)? Move((double X, double Y)? at) => at is { } p ? (x + p.X * width, y + p.Y * height) : null;
        return drawing with { Tail = Move(drawing.Tail), Head = Move(drawing.Head), MarkAt = Move(drawing.MarkAt) };
    }

    // The separation of two points on screen, in pixels.
    public static double Length(SeenPoint a, SeenPoint b, ArrowMetrics metrics)
    {
        double dx = (a.X - b.X) * metrics.PaneWidth, dy = (a.Y - b.Y) * metrics.PaneHeight;
        return Math.Sqrt(dx * dx + dy * dy);
    }

    // Where the straight run from a placed point toward a point outside the pane meets the pane's edge.
    public static (double X, double Y) Edge(SeenPoint inside, SeenPoint outside)
    {
        double dx = outside.X - inside.X, dy = outside.Y - inside.Y, t = 1;
        if (dx > 0) t = Math.Min(t, (1 - inside.X) / dx);
        if (dx < 0) t = Math.Min(t, (0 - inside.X) / dx);
        if (dy > 0) t = Math.Min(t, (1 - inside.Y) / dy);
        if (dy < 0) t = Math.Min(t, (0 - inside.Y) / dy);
        t = Math.Clamp(t, 0, 1);
        return (Math.Clamp(inside.X + dx * t, 0, 1), Math.Clamp(inside.Y + dy * t, 0, 1));
    }
}
