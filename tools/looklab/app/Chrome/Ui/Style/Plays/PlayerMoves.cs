using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The window's own moves and the marks of a window that does not move (S7.9 and S7.7 of docs/progress/1.0/k2-round/S7.md). They go by the clock of the plays,
// with the times of the style, and nobody waits for them: what has opened is open, and takes presses, before its move has begun.

// A move of the window while it runs: a panel, a drawer, a tab, a room, an overlay.
public sealed class WindowMove
{
    internal double From, Told, Start, Length; internal int Waits; internal bool Hurries; internal double[] Curve = Array.Empty<double>(); internal Action<WindowMove> Draws = _ => { }; internal PlayTimes.Mark? Mark;
    public string Name { get; internal init; } = "";
    public Move Move { get; internal set; } = null!;
    public bool Opens { get; internal set; }
    // How far open it is: 0 shut, 1 open.
    public double Way { get; internal set; }
    internal double To => Opens ? 1 : 0;
}

public sealed partial class Player
{
    // What of the window moves now.
    internal IReadOnlyList<WindowMove> Moving => glides;
    private readonly List<WindowMove> glides = new(); private static readonly double[] Even = { 0, 0, 1, 1 };

    // Something of the window opens or closes: draws is told how far it is, now and in each picture until it stands. One that runs under this name is turned
    // round from where it is, in as much of its time as it has way. atOnce: it stands at its end, as with the keyboard (PanelMotion). laid: the window is
    // laid out for it, so its time begins once that picture, which may take long, has been shown; else the move would jump over what the layout took.
    public void Glide(string name, string move, bool opens, Action<WindowMove> draws, bool atOnce = false, bool laid = false)
    {
        double now = Now; WindowMove? had = glides.Find(one => one.Name == name); if (had != null && had.Opens == opens && !atOnce) { (had.Draws, had.Hurries) = (draws, false); return; }
        IPartStyle look = style(); Move its = look.Move(move); WindowMove one = had ?? new WindowMove { Name = name, Way = opens ? 0 : 1 }; if (one.Mark is { } old) Times?.Draws(old, now - one.Start, 1, PlayPicture.Cut);
        (one.Move, one.Opens, one.From, one.Start, one.Draws, one.Hurries, one.Mark) = (its, opens, one.Way, now, draws, false, null); one.Curve = its.Ease as double[] ?? its.Ease.ToArray(); one.Told = now; one.Waits = laid ? 2 : 0; one.Length = atOnce ? 0 : its.Ms * Math.Abs(one.To - one.From);
        if (one.Length > 0) one.Mark = Times?.Begins(move, look.Name, null); bool goes = Glides(one, now); if (goes && had == null) glides.Add(one); else if (!goes) glides.Remove(one); Settle();
    }

    // Another press in the window: what began to move before it, in milliseconds of the clock, stands at its end in the next picture. What the press itself
    // turns round goes on.
    public void Hurry(double before) { foreach (WindowMove one in glides) if (one.Told < before) one.Hurries = true; }

    private bool Glides(WindowMove one, double now)
    {
        double share = one.Length <= 0 || one.Hurries ? 1 : (now - one.Start) / one.Length; bool goes = share < 1; one.Way = !goes ? one.To : share <= 0 ? one.From : Math.Clamp(one.From + (one.To - one.From) * MotionTable.Ease(one.Curve, share), 0, 1);
        if (one.Mark is { } mark) Times?.Draws(mark, now - one.Start, 1, goes ? PlayPicture.Runs : PlayPicture.Ends); return Tells(one) && goes;
    }
    private bool Tells(WindowMove one) { try { one.Draws(one); return true; } catch (Exception error) { Report($"The window cannot move {one.Name}: {error.Message}"); return false; } }
    private void StepGlides(double now)
    {
        for (int i = glides.Count - 1; i >= 0; i--) { WindowMove one = glides[i]; if (one.Waits > 0) { one.Waits--; if (!one.Hurries) one.Start = now; } if (!Glides(one, now)) glides.RemoveAt(i); }
    }
    private void EndGlides() { foreach (WindowMove one in glides.ToArray()) { glides.Remove(one); one.Way = one.To; if (one.Mark is { } mark) Times?.Draws(mark, Now - one.Start, 1, PlayPicture.Cut); Tells(one); } }

    // ----- without movements -----

    // Who marks the changed places: a part of its own, which is told a cue for each place and rests when the marks go.
    public const string ChangedPart = PlayPoints.Changed;
    // How long a mark stands, in milliseconds (ADR-D01.44).
    public const int Marked = 1000;
    // Whether the window is without movements. A play is then over within its event, and its places are marked.
    public Func<bool> Still { get; set; } = () => false;
    // What tells of no changed place: a key that answers, a light on its way; and a preview changed nothing.
    private static bool Passes(PlayCue cue) => cue.Move is Key or "play.run" or "light.pass" || PlayPoints.Counters.Contains(cue.Part);

    private void Marks(Play play, SolveEvent of, bool first, double now)
    {
        if (!Still() || of.Kind is SolveKind.PreviewShown or SolveKind.PreviewDropped or SolveKind.PreviewStale || seats.Find(one => one.Part == ChangedPart) is not { } seat) return;
        var share = new Share { Seat = seat };
        foreach (PlayCue cue in play.Cues)
        {
            if (Passes(cue) || !(cue.For.Count == 0 ? first : cue.For.Contains(of.Kind))) continue; string point = PlayPoints.For(cue.Point, of);
            if (share.Cues.Concat(seat.Cues).Any(one => one.Cue.Part == cue.Part && one.Point == point && one.Of?.Revision == of.Revision) || Place(cue.Part, point) is not { } at) continue;
            share.Cues.Add(new PlayedCue(play.Name, of, cue with { At = 0, Ms = Marked }, 0, point, new Move("still", Marked, Even, ""), at, null)); seat.Room++; seat.Cues.EnsureCapacity(seat.Room);
        }
        if (share.Cues.Count == 0) return; var run = new Run { Play = play, Of = of, Start = now, End = Marked }; run.Shares.Add(share); Goes(run, now);
    }
}
