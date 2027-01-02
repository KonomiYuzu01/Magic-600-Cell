using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The lines that say what holds a turn or a word back, where the hand was (ADR-D01.10 and .65, revision 7; picks B2.2, W5.1, W5.2): one for each
// layer or cap, with its own "Look". The words and the things are HeldPiece's. This model has which lines are in sight, which one the keys are at, what
// the next Look goes to, and where the box stands. It turns no view: only Look asks for that, and only for one press or key.
public sealed class HeldLine
{
    /// <summary>How many lines stand at once. A word can touch more layers; the keys go on to those.</summary>
    public const int Most = 4;
    public const string FindingsRow = "view.findings", ReasonRow = "view.reason", LookWord = "Look", CloseWord = "Close";
    public const string Nothing = "Nothing holds a turn or a word back now", NoThing = "The session names no piece here";

    private readonly HeldPiece held;
    private int[] next = Array.Empty<int>();
    private IReadOnlyList<HeldReason> had = Array.Empty<HeldReason>();
    private bool away;
    // The first line in sight.
    private int from;

    public HeldLine(HeldPiece held)
    {
        this.held = held;
        held.Changed += () =>
        {
            bool fresh = held.Reasons.Any(one => !had.Any(old => ReferenceEquals(one, old)));
            if (fresh) Said++;
            // What the solver put away stays away while only a reason goes.
            (next, At, from, away, had) = (new int[held.Reasons.Count], 0, 0, away && !fresh && held.Reasons.Count > 0, held.Reasons); Safe.Raise(Changed);
        };
    }

    public event Action? Changed;

    /// <summary>How often something new was said: the box stands where the hand was then, and no other change moves it.</summary>
    public int Said { get; private set; }

    public static bool Handles(string row) => row is FindingsRow or ReasonRow;

    /// <summary>The line that the keys are at, by its place among the reasons.</summary>
    public int At { get; private set; }

    /// <summary>The lines in sight: the place of each among the reasons. The one that the keys are at is among them.</summary>
    public IReadOnlyList<int> Shown => away ? Array.Empty<int>() : Enumerable.Range(from, Math.Min(Most, held.Reasons.Count)).ToArray();
    private int Last => Math.Max(0, held.Reasons.Count - Most);

    public string Words(int line) => held.Reasons[line].Line;

    /// <summary>What is not in sight, or null.</summary>
    public string? More => away || held.Reasons.Count - Most is not (> 0 and var rest) ? null : rest == 1 ? "1 more line" : FormattableString.Invariant($"{rest:N0} more lines");
    public const string MoreTip = "The next lines. Where the keyboard is on the lines, Up and Down go through them";

    /// <summary>The foot: the next lines that have room, and after the last ones the first again.</summary>
    public void Turn(UserEvent? asked)
    {
        if (asked == null || More == null) return;
        At = from = from >= Last ? 0 : Math.Min(Last, from + Most);
        Safe.Raise(Changed);
    }

    /// <summary>Where the next Look of this line goes, or null where the session named nothing.</summary>
    public HeldThing? Next(int line) => (uint)line < (uint)next.Length && held.Reasons[line].Things is { Count: > 0 } things ? things[next[line]] : null;

    public string Tip(int line) => Next(line) is not { } thing ? NoThing
        : $"Turn Global to {thing.Name}" + (held.Reasons[line].Things.Count is > 1 and var count ? FormattableString.Invariant($" ({next[line] + 1:N0} of {count:N0})") : "");

    /// <summary>Look: each press goes to the next thing of the line, the cap first.</summary>
    public bool Look(int line, UserEvent? asked)
    {
        if (away || Next(line) is null || !held.Look(line, next[line], asked)) return false;
        next[line] = (next[line] + 1) % held.Reasons[line].Things.Count;
        At = line;
        Safe.Raise(Changed);
        return true;
    }

    /// <summary>Up and Down.</summary>
    public void Move(int by)
    {
        int to = Math.Clamp(At + by, 0, Math.Max(0, held.Reasons.Count - 1));
        if (to == At) return;
        // The lines go along only as far as it takes to have this one in sight.
        (At, from) = (to, Math.Clamp(from, to - Most + 1, to));
        Safe.Raise(Changed);
    }

    /// <summary>The solver puts the lines away. What they say stays true as long as the step or the preview stands, so the outlines stay too, and the two rows bring the lines back.</summary>
    public void Close(UserEvent? asked)
    {
        if (asked == null || away) return;
        away = held.Reasons.Count > 0;
        Safe.Raise(Changed);
    }

    /// <summary>The two rows: why they do nothing now, or null.</summary>
    public string? Reason => held.Reasons.Count == 0 ? Nothing : null;
    public void Open() { if (!away) return; away = false; Safe.Raise(Changed); }

    /// <summary>
    /// Where the box stands: beside the point where the hand was, to the right of it and below, else on the other sides, whole inside one view and
    /// never over the point, with the gap between them. hand: where the pointer was at the press. For a key it is where a view
    /// shows the cap that it turned. A point
    /// that lies in no view has the nearest one, and without any the box stands at the foot of the first. Null where no view has the room.
    /// </summary>
    public static PieceBox? Place((double X, double Y)? hand, IReadOnlyList<PieceBox> views, double width, double height, double gap)
    {
        if (views.Count == 0) return null;
        double Off((double X, double Y) at, PieceBox view) => Math.Pow(Math.Max(0, Math.Max(view.X - at.X, at.X - view.Right)), 2) + Math.Pow(Math.Max(0, Math.Max(view.Y - at.Y, at.Y - view.Bottom)), 2);
        PieceBox[] fit = views.Where(view => width <= view.Width && height <= view.Height).ToArray();
        if (fit.Length == 0) return null;
        static double Within(double at, double size, double from, double room) => Math.Clamp(at, from, from + room - size);
        if (hand is not { } at) return new PieceBox(fit[0].X + (fit[0].Width - width) / 2, fit[0].Bottom - height, width, height);
        PieceBox? over = null;
        foreach (PieceBox view in fit.OrderBy(view => Off(at, view)))
        {
            double right = Within(at.X + gap, width, view.X, view.Width), left = Within(at.X - gap - width, width, view.X, view.Width);
            double below = Within(at.Y + gap, height, view.Y, view.Height), above = Within(at.Y - gap - height, height, view.Y, view.Height);
            foreach (var (x, y) in new[] { (right, below), (right, above), (left, below), (left, above) })
                if (at.X <= x || at.X >= x + width || at.Y <= y || at.Y >= y + height) return new PieceBox(x, y, width, height);
            over ??= new PieceBox(right, below, width, height);
        }
        // Every view that it fits in is nearly as small as the box: the words come before the point.
        return over;
    }
}
