using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// How much moves in the window (S7.7 of docs/progress/1.0/k2-round/S7.md, Q15.4). Quiet: the short forms while solving, and the full ones in the scene for
// showing. Full: the full ones everywhere, since the person asked for them. None is reduced motion, one and the same with its switch: every play stands at its
// last picture at once, and the changed place is marked for a second.
public enum Movements { Quiet, Full, None }

public static class MovementWords
{
    public const string Setting = "Movements";
    public static readonly IReadOnlyList<Movements> Each = Enum.GetValues<Movements>();
    public static string Of(Movements way) => way switch { Movements.Full => "Full", Movements.None => "None", _ => "While solving: quiet" };
}

// The moments that have a scene of their own (S7.8): which switch of the small marks each belongs to, and which piece and which block is the first.
public static class Rewards
{
    public static string? Occasion(SolveKind kind) => kind switch
    {
        SolveKind.PiecePlaced => Occasions.Insertion, SolveKind.BlockJoined => Occasions.Block, SolveKind.OrbitFinished => Occasions.Orbit, SolveKind.ColoursRestored or SolveKind.Solved => Occasions.Whole, _ => null,
    };
}

// The host tells of every piece that comes home for the first time, and of every block. A solve has one first piece and one first block, and what nobody can
// say for certain is none. One for each opening of a solve.
public sealed class Firsts
{
    private readonly HashSet<SolveKind> told = new(); private readonly HashSet<(SolveKind, long?)> firsts = new();
    private static bool Counts(SolveKind kind) => kind is SolveKind.PiecePlaced or SolveKind.BlockJoined;

    // Every event of the solve, whether it has a scene or not, with what the host said of the solve: null while that is not read.
    public void Hear(SolveEvent of, SolveFacts? facts)
    {
        if (!Counts(of.Kind) || !told.Add(of.Kind) || facts == null) return;
        // The host names every block, and of the pieces the newest alone: where it names one, others may have been before.
        if (!facts.Earned.Any(one => one.Kind == of.Kind && (of.Kind == SolveKind.PiecePlaced || one.Entry != of.Order))) firsts.Add((of.Kind, of.Order));
    }
    // Whether it has a moment of its own: a first one, and every orbit and every end.
    public bool Has(SolveEvent of) => !Counts(of.Kind) || firsts.Contains((of.Kind, of.Order));
}
