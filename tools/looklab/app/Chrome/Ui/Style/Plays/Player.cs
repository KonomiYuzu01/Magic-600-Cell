using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The player of a style's plays (S7.3 to S7.6 of docs/progress/1.0/k2-round/S7.md; the format is section 4 of k2-style-format.md). Its use:
//   public sealed partial class RailPart : Control, IPartControl, IPlayed { … }     a part that plays says so, and the frame tells it
//   void Plays(IReadOnlyList<PlayedCue> cues)  { this.cues = cues; QueueRedraw(); }  its cues, with points and moves ready: make here what they need
//   void Moves()                               => QueueRedraw();                     a share is another one: draw again, and allocate nothing
//   void Rests()                               { cues = none; QueueRedraw(); }       the last picture, which is the part as it is
// In _Draw a cue has its share of the way: cue.Eased, cue.Item(place, of) for one of several that follow, cue.Time(turn) for one that comes again.
// Words, numbers, lamps and marks show what is true from the first frame (S7.6): a play is light and movement over it, and may be cut at any time. The picture
// of a counter alone turns to its new number: TurningCount, below.
//
// It goes by the clock and never counts frames: a late frame stands where the clock is. Nothing waits for a play and nothing queues behind one. It knows
// no Godot, so that the tests play on a clock of their own.

public interface IPlayed
{
    // All the cues that run on the part now: again when one joins. The list is the player's, and holds until Rests.
    void Plays(IReadOnlyList<PlayedCue> cues);
    void Moves();
    void Rests();
}

// One cue while it plays.
public sealed class PlayedCue
{
    private readonly double[] curve;
    internal readonly double Begins; internal double Least; internal bool Fresh, Over;
    internal PlayedCue(string play, SolveEvent? of, PlayCue cue, double begins, string point, Move move, PartPoint? from, PartPoint? to)
    {
        Play = play; Of = of; Cue = cue; Begins = begins; Point = point; Move = move; From = from; To = to; curve = move.Ease as double[] ?? move.Ease.ToArray();
    }

    // The path of the play, or the name of a move that plays alone.
    public string Play { get; }
    // Null for a press that the program has not answered yet.
    public SolveEvent? Of { get; }
    public PlayCue Cue { get; }
    public Move Move { get; }
    // The point's name, with the number of the orbit for "cell.n" where the event says it, and where it and the other end are in the window.
    public string Point { get; }
    public PartPoint? From { get; }
    public PartPoint? To { get; }

    // The share of its time that has passed, and of its way. Before it begins 0, and after it 1.
    public double Share { get; internal set; }
    public double Eased => Way(Share);
    // One of several that begin one after the other, counted in the order that Cue.Spread names; they all end with the cue.
    public double Item(int place, int of)
    {
        if (Cue.Spread is not { } spread || of < 2) return Eased; int last = Math.Min(of, spread.Cap ?? of) - 1;
        // More than there is time for come closer together.
        double apart = spread.Cap == null && last > 0 ? Math.Min(spread.Step, .75 * Cue.Ms / last) : spread.Step; return One(Math.Clamp(place, 0, last) * apart, Cue.Ms - last * apart);
    }
    // One of the times that a move runs again.
    public double Time(int turn) => Cue.Repeat is { } again ? One(Math.Clamp(turn, 0, again.Count - 1) * again.Step, Cue.Ms - (again.Count - 1) * again.Step) : Eased;
    private double One(double begins, double length) => Share >= 1 ? 1 : Way((Share * Cue.Ms - begins) / length);
    private double Way(double share) => share <= 0 ? 0 : share >= 1 ? 1 : MotionTable.Ease(curve, share);
}

public sealed partial class Player
{
    private sealed class Seat { public string Part = ""; public IPlayed? Who; public readonly List<PlayedCue> Cues = new(); public int Room; public bool On, Moved; }
    private sealed class Share { public Seat Seat = null!; public readonly List<PlayedCue> Cues = new(); public bool Over; }
    // A play from its event on. Start is on the clock, End is counted from it, both in milliseconds.
    private sealed class Run
    {
        public Play Play = Chrome.Play.None; public SolveEvent? Of; public double Start, End; public bool Begun, Reward; public readonly List<Share> Shares = new(); public readonly HashSet<PlayCue> Has = new(ReferenceEqualityComparer.Instance); public PlayTimes.Mark? Mark;
    }

    private const string Key = "control.press";
    // A press is answered in this time, whatever a style says.
    public const int Answer = 60;
    private readonly Func<double> seconds; private readonly Func<IPartStyle> style; private readonly List<Seat> seats = new(); private readonly List<Run> runs = new();
    // The last act, which its moments join and its rewards follow, also when nobody shows it; and the last press.
    private Run? act; private (string Part, string Point, double At, double Ms)? pressed; private bool awake;

    // seconds: a clock that only goes forward. style: the one of the window, asked at each event.
    public Player(Func<double> seconds, Func<IPartStyle> style) { this.seconds = seconds; this.style = style; }

    // Where a point of a part is in the window, or null where the part is not on the screen. Asked at the event, never in a frame.
    public Func<string, string, PartPoint?> Where { get; set; } = (_, _) => null;
    // Which of the earned moments have their play. A piece and a block have it only the first time, which the settings know (S7.8).
    public Func<SolveEvent, bool> Allows { get; set; } = of => of.Kind is not (SolveKind.PiecePlaced or SolveKind.BlockJoined);
    public Action<string> Report { get; init; } = Safe.Report;
    // Counts the pictures of the plays, where somebody measures them (S7.12). A play then runs to the end of its last cue, whoever draws it; no part sees a difference.
    public PlayTimes? Times { get; set; }
    // Whether anything plays or waits for its turn. Woke tells when that changes: without it nobody asks for a frame.
    public bool Runs => runs.Count > 0 || glides.Count > 0;
    public event Action<bool>? Woke;

    public IEnumerable<string> Who => seats.Select(seat => seat.Part);
    public void Attach(string part, IPlayed who) { if (!seats.Any(seat => seat.Part == part && ReferenceEquals(seat.Who, who))) seats.Add(new Seat { Part = part, Who = who }); }
    public void Detach(IPlayed who) { foreach (Seat seat in seats.Where(seat => ReferenceEquals(seat.Who, who)).ToArray()) Leaves(seat); Settle(); }

    // ----- what happened -----

    private static bool IsAct(SolveKind kind) => kind is SolveKind.Committed or SolveKind.Redone or SolveKind.TurnedBack or SolveKind.Jumped or SolveKind.Refused;
    // One reward for an action: the greatest that it earned.
    private static int Rank(SolveKind kind) => kind switch { SolveKind.PiecePlaced => 1, SolveKind.BlockJoined => 2, SolveKind.OrbitFinished => 3, _ => 4 };

    public void Happened(in SolveEvent of)
    {
        double now = Now;
        if (IsAct(of.Kind))
        {
            // The next act ends what runs. What the same receipt told a moment before stays: a job that is done and the turn that it made.
            Cut(of.Receipt); Play play = style().Play(of); act = Begin(play, of, of.Kind, now); Marks(play, of, true, now);
        }
        else if (PlayFile.Moments.Contains(of.Kind)) Earned(of, now);
        else
        {
            // A new preview is the next thing that the solver looks at. One that goes, or is out of date after a turn, ends nothing.
            if (of.Kind == SolveKind.PreviewShown) Cut(null);
            for (int i = runs.Count - 1; i >= 0; i--) if (runs[i].Of is { } had && had.Kind == of.Kind) End(runs[i]);
            Play one = style().Play(of); Begin(one, of, of.Kind, now); Marks(one, of, true, now);
        }
        Settle();
    }

    private void Earned(SolveEvent of, double now)
    {
        Run? after = act is { Of: { } did } && did.Revision == of.Revision ? act : null;
        if (after != null)
        {
            double end = after.End; Add(after, of, of.Kind, false); Goes(after, now); Marks(after.Play, of, false, now);
            foreach (Run one in runs) if (one.Reward && !one.Begun && one.Of!.Revision == of.Revision) one.Start += after.End - end;
        }
        if (!Allows(of)) return; int rank = Rank(of.Kind); Play play = style().Play(of); if (play.Cues.Count == 0) return;
        foreach (Run one in runs) if (one.Reward && one.Of!.Revision == of.Revision && Rank(one.Of.Kind) > rank) return;
        for (int i = runs.Count - 1; i >= 0; i--) if (runs[i] is { Reward: true } had && had.Of!.Revision == of.Revision && Rank(had.Of.Kind) < rank) End(had);
        double start = Math.Max(now, after == null ? now : after.Start + after.End) + (play.After is { } rest ? style().Move(rest).Ms : 0); Begin(play, of, of.Kind, start, true); Marks(play, of, true, now);
    }

    // The picture that stands at the end, now: another room, another style, another solve, or whoever wants it.
    public void Cut() { Cut(null); EndGlides(); Settle(); }
    private void Cut(CommandReceipt? but)
    {
        for (int i = runs.Count - 1; i >= 0; i--) if (but == null || !ReferenceEquals(runs[i].Of?.Receipt, but)) End(runs[i]);
        act = null;
    }

    // A press on a part: it ends what runs there, and with it the whole play. With a point, the key at that point answers at once, before the program has
    // done anything; the play of the act takes the key over where it is and never lets it up again.
    public void Press(string part, string? point = null)
    {
        foreach (Run one in runs) if (one.Begun && one.Shares.Any(share => !share.Over && share.Seat.Part == part)) { Cut(null); break; }
        if (point != null)
        {
            Move move = style().Move(Key); int ms = Math.Min(Answer, move.Ms); double now = Now; pressed = (part, point, now, ms);
            Begin(new Play(Key, new[] { new PlayCue(0, part, point, Key, ms) }), null, null, now);
        }
        Settle();
    }

    // ----- a play -----

    private double Now => seconds() * 1000;

    private Run Begin(Play play, SolveEvent? of, SolveKind? kind, double start, bool reward = false)
    {
        var run = new Run { Play = play, Of = of, Start = start, Reward = reward, Mark = Times?.Begins(play.Name, style().Name, of) }; Add(run, of, kind, true); Goes(run, Now); return run;
    }
    private void Goes(Run run, double now) { if (run.Shares.Count == 0 && (run.Mark == null || run.Has.Count == 0)) return; if (!runs.Contains(run)) runs.Add(run); if (!Step(run, now)) runs.Remove(run); }

    // The cues that an event brings: those for it, and at the beginning those for every one. Points, moves and lists are ready from here on.
    private void Add(Run run, SolveEvent? of, SolveKind? kind, bool first)
    {
        IPartStyle look = style(); double second = 0; bool joins(PlayCue cue) => cue.For.Count == 0 ? first : kind is { } what && cue.For.Contains(what);
        foreach (PlayCue cue in run.Play.Cues) if (cue.Step == 1 && joins(cue)) second = Math.Max(second, cue.At + cue.Ms);
        foreach (PlayCue cue in run.Play.Cues)
        {
            if (!joins(cue) || !run.Has.Add(cue)) continue; double begins = cue.At + (cue.Step == 2 ? second : 0); run.End = Math.Max(run.End, begins + cue.Ms);
            foreach (Seat seat in seats)
            {
                if (seat.Part != cue.Part) continue; Share? share = run.Shares.Find(one => one.Seat == seat); if (share == null) run.Shares.Add(share = new Share { Seat = seat });
                string point = of is { } said ? PlayPoints.For(cue.Point, said) : cue.Point; PlayPlace? to = cue.To is { } goal && of is { } about ? goal with { Point = PlayPoints.For(goal.Point, about) } : cue.To;
                var made = new PlayedCue(run.Play.Name, of, cue, begins, point, look.Move(cue.Move), Place(cue.Part, point), to == null ? null : Place(to.Part, to.Point));
                if (cue.Move == Key && begins == 0 && pressed is { } key && key.Part == cue.Part && key.Point == cue.Point && run.Start - key.At < PlayFile.Longest) made.Least = key.Ms <= 0 ? 1 : Math.Clamp((run.Start - key.At) / key.Ms, 0, 1);
                share.Cues.Add(made); share.Over = false; seat.Room++; seat.Cues.EnsureCapacity(seat.Room); if (run.Begun) { seat.Cues.Add(made); made.Fresh = true; }
            }
        }
        if (of != null && IsAct(of.Kind)) pressed = null;
    }

    private readonly HashSet<string> lost = new(StringComparer.Ordinal);
    private PartPoint? Place(string part, string point)
    {
        try { return Where(part, point); } catch (Exception error) { if (lost.Add(part)) Report($"The part {part} does not say where its point {point} is: {error.Message}"); return null; }
    }

    // ----- the clock -----

    // Once for each frame while anything runs. It allocates nothing.
    public void Tick()
    {
        double now = Now;
        for (int i = runs.Count - 1; i >= 0; i--) if (!Step(runs[i], now)) runs.RemoveAt(i);
        StepGlides(now); Settle();
    }

    // Puts a play where the clock is; false when it has ended.
    private bool Step(Run run, double now)
    {
        double at = now - run.Start; if (!run.Begun && at < 0) return true; bool goes = false;
        for (int i = 0; i < run.Shares.Count; i++)
        {
            Share share = run.Shares[i]; if (share.Over) continue; bool over = true;
            for (int j = 0; j < share.Cues.Count; j++)
            {
                PlayedCue cue = share.Cues[j]; if (!run.Begun) { share.Seat.Cues.Add(cue); cue.Fresh = true; }
                double since = at - cue.Begins, part = since < 0 ? 0 : since >= cue.Cue.Ms ? 1 : since / cue.Cue.Ms; if (part < cue.Least) part = cue.Least;
                if (part != cue.Share) { cue.Share = part; share.Seat.Moved = true; } over &= since >= cue.Cue.Ms;
            }
            if (over) Ends(share); else goes = true;
        }
        run.Begun = true; if (run.Mark is { } mark) { goes = at < run.End; Times?.Draws(mark, at, run.Shares.Count, goes ? PlayPicture.Runs : PlayPicture.Ends); } return goes;
    }
    private static void Ends(Share share) { share.Over = true; for (int j = 0; j < share.Cues.Count; j++) { share.Cues[j].Over = true; share.Cues[j].Share = 1; } share.Seat.Moved = true; }
    private void End(Run run)
    {
        if (run.Begun) { foreach (Share share in run.Shares) if (!share.Over) Ends(share); if (run.Mark is { } mark) Times?.Draws(mark, Now - run.Start, run.Shares.Count, PlayPicture.Cut); } else foreach (Share share in run.Shares) share.Seat.Room -= share.Cues.Count; runs.Remove(run);
    }

    // Tells each part once what is new for it, after everything stands: a part may ask for something else meanwhile.
    private void Settle()
    {
        for (int i = 0, count = seats.Count; i < seats.Count; i++)
        {
            if (count != seats.Count) { count = seats.Count; i = 0; }
            Seat seat = seats[i]; if (!seat.Moved && !Fresh(seat)) continue; seat.Moved = false; Clear(seat, true);
            if (Fresh(seat)) { for (int j = 0; j < seat.Cues.Count; j++) seat.Cues[j].Fresh = false; seat.On = true; Tell(seat, 0); } else if (seat.Cues.Count > 0) Tell(seat, 1);
            Clear(seat, false); if (seat.Cues.Count == 0 && seat.On) { seat.On = false; Tell(seat, 2); }
        }
        if (awake != Runs) { awake = Runs; Woke?.Invoke(awake); }
    }
    private static bool Fresh(Seat seat) { for (int j = 0; j < seat.Cues.Count; j++) if (seat.Cues[j].Fresh) return true; return false; }
    private static void Clear(Seat seat, bool old) { for (int j = seat.Cues.Count - 1; j >= 0; j--) if (seat.Cues[j].Over && !(old && seat.Cues[j].Fresh)) { seat.Cues.RemoveAt(j); seat.Room--; } }
    private void Tell(Seat seat, int what)
    {
        if (seat.Who is not { } who) return;
        try { if (what == 0) who.Plays(seat.Cues); else if (what == 1) who.Moves(); else who.Rests(); }
        // A part that fails plays no more, and keeps nobody else from it.
        catch (Exception error) { Leaves(seat); Report($"The part {seat.Part} cannot play: {error.Message}"); }
    }
    private void Leaves(Seat seat)
    {
        seat.Who = null; seat.Cues.Clear(); seats.Remove(seat); foreach (Run run in runs) run.Shares.RemoveAll(share => share.Seat == seat); runs.RemoveAll(run => run.Shares.Count == 0 && run.Mark == null);
    }
}

// The number of a counter, whose picture turns from the old number to the new one and never shows another (S7.6). Value is the new one from the moment that it is
// Put: whoever reads, counts or names the part asks for that. A part hands on what it is told and draws Picture:
//   Put(n) at each reading, Plays(cues) and Rests() as IPlayed;   in _Draw: var (from, to, way) = count.Picture();   from is null while nothing turns
public sealed class TurningCount
{
    private string? before; private PlayedCue? turn; private bool seen = true;
    public string Value { get; private set; }
    public TurningCount(string value) => Value = value;

    public void Put(string value)
    {
        if (value == Value) return;
        // It turns only from a number that stands there: the first change of an act, before its turn has begun. A second one stands at once.
        before = before == null && (turn == null || turn.Share == 0) ? Value : null; if (before == null) turn = null; Value = value; seen = false;
    }
    // Another act while it turns, or waits to, sets the newest number at once; so does a play that is over where it begins (reduced motion).
    public void Plays(IReadOnlyList<PlayedCue> cues)
    {
        PlayedCue? next = null; foreach (PlayedCue cue in cues) if (cue.Cue.Move == PlayPoints.Turns && PlayPoints.Counters.Contains(cue.Cue.Part)) next = cue; if (next == null || next == turn) return;
        if (turn != null && before != null || next.Share >= 1) { Rests(); return; } turn = next;
    }
    public void Rests() { before = null; turn = null; seen = true; }

    // What to draw: both numbers while it turns, with the share of the way, and else the one. A new number that was drawn before its act is told does not go back.
    public (string? From, string To, double Way) Picture()
    {
        if (turn == null) { if (!seen) { before = null; seen = true; } return (null, Value, 1); }
        return before == null || turn.Share >= 1 ? (null, Value, 1) : (before, Value, turn.Eased);
    }
}
