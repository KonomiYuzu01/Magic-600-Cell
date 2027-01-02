using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The round of the ADR changes, P3 (ADR-D01.15, .16 and .85, revision 7): where everything of the solve stands on the time line, in pixels of the
// part. Places are steps: 0 is the start, 1 the first step. Only this file turns one into the other, so the drawing, the pointer and a lane that
// another part draws over the same steps (ITimeLane, U/TimeLine.cs) never differ. It draws nothing and asks nothing.

// What is under the pointer. Key: a goal, a line or a stretch; Step: a step by its number. Handle: 0 and 1 for the ends of a stretch.
public enum TreeHit { None, Here, Handle, Finish, Fork, Step, Goal, Stretch }
public readonly record struct TreeAt(TreeHit What, string? Key = null, long? Step = null, int Handle = 0);

// A line beside the way, as it is drawn: in this row, from its fork to its last step. Cut: it has no row of its own, and only its sign at the fork stands.
public readonly record struct TreeLane(int Side, int Row, float From, float To, bool Cut);

public sealed class TreeShape
{
    // What is hit beside a sign, and the least distance of two steps that each have a stroke of their own.
    public const float Near = 6, Apart = 4;
    private readonly SolveTree tree;
    private double from, span;
    private long total = -1;
    private bool follows = true;
    private IReadOnlyList<TreeLane> lanes = [];
    private (IReadOnlyList<TreeSide> Sides, double From, double Span, float Width, float High)? lanesOf;

    public TreeShape(SolveTree tree) => this.tree = tree;

    public float Width { get; private set; }
    public float High { get; private set; }
    public float Text { get; private set; } = 12;
    // The margin left and right, in which the signs of the first and the last step have room.
    public float Edge => 10 * Unit;
    public float Unit => Text / 12;
    // From top to bottom: the goals, the line itself, the stretches on it, and the lines beside it.
    public float GoalTop => 2 * Unit;
    public float GoalHigh => High >= 60 * Unit ? Text + 3 * Unit : 9 * Unit;
    public float LineAt => GoalTop + GoalHigh + 9 * Unit;
    public float RowHigh => High >= 60 * Unit ? Text + 2 * Unit : 9 * Unit;
    public float SidesTop => LineAt + 8 * Unit;
    public int Rows => Math.Max(1, (int)((High - SidesTop - Unit) / RowHigh));
    public float RowAt(int row) => SidesTop + (row + .5f) * RowHigh;

    public void Size(float width, float high, float text) { (Width, High, Text) = (width, high, Math.Max(6, text)); Clamp(); }

    // How many places are in sight, and the first one.
    public double From => from;
    public double Span => span;
    private double Whole => Math.Max(1, tree.Total);
    private double Room => Math.Max(1, Width - 2 * Edge);
    public double Each => Room / Math.Max(1e-9, span);

    // A new step comes into sight at the end where the line shows the end; where the solver looks at an earlier part, that part stays.
    public void Follow()
    {
        if (total == tree.Total && span > 0) return;
        bool all = total < 0 || span <= 0 || span >= Math.Max(1, total); long was = total; total = tree.Total;
        if (all) (from, span) = (0, Whole); else if (follows || from + span >= was) from = Whole - span;
        Clamp();
    }
    public void Forget() => (from, span, total, follows, lanesOf) = (0, 0, -1, true, null);
    private void Clamp()
    {
        if (span <= 0) return;
        // Not closer than one step for so many pixels.
        double least = Math.Min(Whole, Math.Max(4, Room / (40 * Unit)));
        span = Math.Clamp(span, least, Whole); from = Math.Clamp(from, 0, Whole - span); follows = from + span >= Whole;
    }

    // The wheel: nearer or farther, and the place under the pointer stays there.
    public void Zoom(float x, double by) { double at = PlaceAt(x), part = (at - from) / span; span *= by; Clamp(); from = at - part * span; Clamp(); }
    public void Pan(double places) { from += places; Clamp(); }
    // Brings a place into sight, and no further than that takes.
    public void Show(long place) { if (span <= 0) return; double room = Math.Min(span / 4, 3); if (place < from + room) from = place - room; else if (place > from + span - room) from = place + room - span; Clamp(); }

    public float X(double place) => (float)(Edge + (place - from) * Each);
    public double PlaceAt(float x) => from + (x - Edge) / Each;
    public bool Within(double place) => place >= from - .5 && place <= from + span + .5;

    // Each line beside the way in the first row that is free over its whole length. Those for which no row is left have only the sign at their fork.
    public IReadOnlyList<TreeLane> Lanes
    {
        get
        {
            IReadOnlyList<TreeSide> sides = tree.Sides; var of = (sides, from, span, Width, High); if (lanesOf == of) return lanes;
            lanesOf = of; var made = new TreeLane[sides.Count]; var ends = new float[Rows]; Array.Fill(ends, float.NegativeInfinity); var rows = new int[sides.Count];
            // From left to right, so that a row is free again after the last line in it.
            foreach (int i in Enumerable.Range(0, sides.Count).OrderBy(i => sides[i].From).ThenBy(i => sides[i].Line.Line))
            {
                TreeSide side = sides[i]; float start = X(side.From), end = Math.Max(X(side.From + side.Steps), start + 14 * Unit); int on = side.On >= 0 ? rows[side.On] + 1 : 0, row = Array.FindIndex(ends, Math.Min(on, ends.Length), one => one < start);
                rows[i] = row < 0 ? ends.Length - 1 : row; made[i] = new(i, rows[i], start, end, row < 0);
                if (row >= 0) ends[row] = end + 6 * Unit;
            }
            return lanes = made;
        }
    }

    // How many lines leave at the same place without a row of their own: one sign stands for them.
    public static IReadOnlyList<(float X, int Count, int First)> Cuts(IReadOnlyList<TreeLane> lanes) =>
        lanes.Where(lane => lane.Cut).GroupBy(lane => (int)Math.Round(lane.From / 8)).Select(group => (group.Average(lane => lane.From), group.Count(), group.Min(lane => lane.Side))).ToArray();

    private float RowOf(int side) => side < 0 || side >= Lanes.Count ? LineAt : RowAt(Lanes[side].Row);
    public (float X, float Y)? Point(long step) => tree.SpotOf(step) is { } spot ? (X(spot.Place), RowOf(spot.Side)) : null;

    // The step nearest to this point of the way or, in a row below it, of the line that stands there.
    public long? StepNear(float x, float y)
    {
        double place = PlaceAt(x);
        if (y >= SidesTop) foreach (TreeLane lane in Lanes)
            if (!lane.Cut && Math.Abs(y - RowAt(lane.Row)) <= RowHigh / 2 && x >= lane.From - Near && x <= lane.To + Near && tree.Sides[lane.Side] is { Read: > 0 } side)
                return tree.StepOn(new(lane.Side, Math.Clamp((long)Math.Round(place), side.From + 1, side.From + side.Read)));
        return tree.StepAt(Math.Clamp((long)Math.Round(place), tree.Missing == 0 ? 0 : tree.Missing + 1, tree.Total));
    }

    // What is at a point. What is small comes first, so that the sign of the solver's own place and the ends of a stretch are always to be had.
    public TreeAt At(float x, float y, IReadOnlyDictionary<long, int[]> finished)
    {
        float near = Near * Unit;
        bool On(float ofX, float ofY, float wide = 1) => Math.Abs(x - ofX) <= near * wide && Math.Abs(y - ofY) <= near;
        if (tree.Here is { } here && Point(here) is var (hx, hy) && On(hx, hy - 7 * Unit)) return new(TreeHit.Here, Step: here);
        foreach (var (stretch, first, last) in Marked()) for (int end = 0; end < 2; end++)
            if (On(end == 0 ? first : last, LineAt + 4 * Unit)) return new(TreeHit.Handle, stretch.Key, end == 0 ? stretch.First : stretch.Last, end);
        if (y < GoalTop + GoalHigh + 2 * Unit)
        {
            foreach (TreeReach reach in tree.Reaches) if (reach.First <= reach.Last && x >= X(reach.First - 1) && x <= X(reach.Last)) return new(TreeHit.Goal, reach.Goal.Key);
            return default;
        }
        foreach (long step in finished.Keys) if (Point(step) is var (fx, fy) && On(fx, fy)) return new(TreeHit.Finish, SolveTree.StepKey(step), step);
        foreach (TreeLane lane in Lanes) if (On(lane.From, lane.Cut ? SidesTop + RowHigh / 2 : LineAt + 6 * Unit) || !lane.Cut && On(lane.From + 4 * Unit, RowAt(lane.Row))) return new(TreeHit.Fork, tree.Sides[lane.Side].Line.Key);
        if (Math.Abs(y - LineAt) > 9 * Unit && !Lanes.Any(lane => !lane.Cut && Math.Abs(y - RowAt(lane.Row)) <= RowHigh / 2 && x >= lane.From && x <= lane.To + near)) return default;
        return StepNear(x, y) is { } at ? new(TreeHit.Step, SolveTree.StepKey(at), at) : default;
    }

    // The stretches of the shown way with the places of their ends.
    public IEnumerable<(TreeStretch Of, float First, float Last)> Marked()
    {
        foreach (TreeStretch one in tree.Stretches) if (tree.PlaceOf(one.First) is { } first && tree.PlaceOf(one.Last) is { } last) yield return (one, X(first - 1) + 1, X(last));
    }
}
