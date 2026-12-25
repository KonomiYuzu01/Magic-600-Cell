using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// K2 P2 (read 1, P2-04): the solver's protection marks and watched positions, which belong to the solve they were made in.
// The shell tells which solve is open (Open); a practice copy starts with none, the solve it was made from keeps its own
// meanwhile, and coming back to that solve brings them back. Any other switch of the solve starts with none. A mark is
// view-only: what the host allows and refuses never follows from it.
public sealed class SolveMarks
{
    private readonly int kinds;
    private string? solve;
    private (string Solve, HashSet<int>[] Marks, HashSet<uint> Positions)? suspended;

    // The marked pieces of each kind (StatusPatterns.MarkCode less one) in the solve that is open.
    public HashSet<int>[] Marks { get; private set; }
    // The watched positions, and the engine revision at which the pieces in them were read last, or none.
    public HashSet<uint> Positions { get; private set; } = new();
    public ulong? PositionsAt { get; set; }

    public SolveMarks(int kinds) { this.kinds = kinds; Marks = None(); }

    private HashSet<int>[] None() => Enumerable.Range(0, kinds).Select(_ => new HashSet<int>()).ToArray();

    // The solver clears the marks of the solve that is open.
    public void Clear() => (Marks, Positions, PositionsAt) = (None(), new HashSet<uint>(), null);

    // The solve in `folder` is open now, or none. `practiceOf` is the folder of the solve that waits while its practice copy
    // is open. The pieces in the watched positions are read again, since the solve may have another head.
    public void Open(string? folder, string? practiceOf)
    {
        (string Solve, HashSet<int>[] Marks, HashSet<uint> Positions)? own = suspended;
        if (practiceOf != null && practiceOf == solve) suspended = (practiceOf, Marks, Positions);
        else if (practiceOf == null || own?.Solve != practiceOf) suspended = null;
        Clear();
        if (practiceOf == null && own is { } back && back.Solve == folder) (Marks, Positions) = (back.Marks, back.Positions);
        solve = folder;
    }
}
