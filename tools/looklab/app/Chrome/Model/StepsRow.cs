using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

// The one row of steps (ADR-D01.66, revision 7): what the solver prepares before anything is made. It is data only. Who adds, moves and
// checks steps is the host behind it; the parts `steps`, `commit` and `stops` draw the same row and never keep one of their own.

public enum RowStepKind { Turn, Macro, Bracket }

// One step of the row. Id stays with the step when it is moved. Word is what the host takes for it, Name what the solver reads, and Turns
// how many turns it has; a bracket's count both of its ways.
public sealed record RowStep(string Id, RowStepKind Kind, string Word, string Name, int Turns)
{
    // The macro it was put from, and null for a turn.
    public string? Macro { get; init; }
    // For a bracket, "there, act, back": the solver writes the first two, and Back is the inverse of There, which the program keeps so.
    // An opened bracket is no step any more: its steps stand in the row as ordinary ones.
    public IReadOnlyList<RowStep> There { get; init; } = Array.Empty<RowStep>();
    public IReadOnlyList<RowStep> Act { get; init; } = Array.Empty<RowStep>();
    public IReadOnlyList<RowStep> Back { get; init; } = Array.Empty<RowStep>();
}

// Steps are the kept ones in their order, Loose the one at the end that a second press keeps or makes. Revision is the state of the solve
// that the row was written for: a loose step of another state is gone. Edition counts the changes of the row itself, so that a picture or
// a check that comes late knows its row.
public sealed record StepsRow(ulong Revision, ulong Edition, IReadOnlyList<RowStep> Steps, RowStep? Loose)
{
    public static readonly StepsRow Empty = new(0, 0, Array.Empty<RowStep>(), null);
    public bool IsEmpty => Steps.Count == 0 && Loose == null;
}
