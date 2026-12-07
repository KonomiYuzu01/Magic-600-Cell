using System;
using System.Collections.Generic;
using System.Globalization;

namespace Magic600.Chrome;

// ADR-D03.30 (A14; T3-Q4 (A); D03-S-07, part): sample data's record of the positions the solver protected, by state
// and orbit. An orbit keeps the protection kinds its sample state gave it, and gains the position kind while the
// solver holds a position there. Nothing here moves a piece.
public sealed class PositionLocks
{
    private readonly Dictionary<(SolvingState State, int Orbit), (SortedSet<int> Held, ProtectionKinds Given)> locks = new();

    // The positions the solver protected in an orbit of a state, in position-id order.
    public IReadOnlyCollection<int> Held(SolvingState state, int orbit) =>
        locks.TryGetValue((state, orbit), out var have) ? (IReadOnlyCollection<int>)have.Held : Array.Empty<int>();

    // Each returns null when done, or why not. The position is one of the state's working orbit.
    public string? Protect(SolvingState state, int position)
    {
        var key = (state, state.Orbit);
        if (!locks.TryGetValue(key, out var have)) locks[key] = have = (new SortedSet<int>(), state.Residual.Protection);
        if (!have.Held.Add(position)) return $"{OrbitAtlas.Position(position)} is already protected";
        state.Residual.Protection = have.Given | ProtectionKinds.Position;
        return null;
    }

    public string? Release(SolvingState state, int position)
    {
        if (!locks.TryGetValue((state, state.Orbit), out var have) || !have.Held.Remove(position))
            return $"{OrbitAtlas.Position(position)} is not a position you protected";
        state.Residual.Protection = have.Held.Count > 0 ? have.Given | ProtectionKinds.Position : have.Given;
        return null;
    }
}

// ADR-D03.30 (A14; T3-Q4 (A); D03-S-01, S-07 (part), S-10): the core loop's remaining keys, on sample data. The Target
// steps through the members of the active block in the order the solver added them (ADR-D01.67); the piece at the
// Target joins the active block or leaves it (ADR-D03.22); the position at the Target is protected or released. Each
// is the solver's own act on the solver's own lists: nothing is searched, ranked or chosen for the solver, and no
// piece moves. C and Shift+C run the command table's block.add_current and block.remove, and X and Shift+X its two
// position protection rows; the table has no row that steps the Target through a block, so that one is a request
// (CR-D03-10).
public static class BlockKeys
{
    public const string NextRow = "target.block.next", AddRow = "block.add_current", RemoveRow = "block.remove";
    public const string ProtectRow = "protection.position.protect", ReleaseRow = "protection.position.release";
    public const string NoTarget = "no Target is named", BadPosition = "it needs a position such as p0412";

    public static bool Handles(string command) => command is NextRow or AddRow or RemoveRow or ProtectRow or ReleaseRow;

    // Why a row cannot take this argument, or null. The block rows take none; a protection row takes a position, and
    // with none it takes the Target.
    public static string? ArgumentReason(string command, string? argument) =>
        argument == null ? null
        : command is ProtectRow or ReleaseRow ? (Position(argument) == null ? BadPosition : null)
        : "nothing to do for " + argument;

    private static int? Position(string? text) =>
        text != null && text.Length > 1 && text[0] == 'p' && int.TryParse(text.Substring(1), NumberStyles.None, CultureInfo.InvariantCulture, out int n) ? n : null;

    // Carries out one row. Returns null when done, with what it did in `said`, or why it did not. `selected` is the
    // Library's selected record, which names the active block when it is a block.
    public static string? Run(string command, string? argument, SolvingDemo demo, BlockSet blocks, PositionLocks locks, string? selected, out string said)
    {
        SolvingState state = demo.State; int orbit = state.Orbit; said = "";
        if (ArgumentReason(command, argument) is { } bad) return bad;
        if (command is ProtectRow or ReleaseRow)
        {
            if ((Position(argument) ?? state.Target) is not int position) return NoTarget;
            if (position < 0 || position >= state.Facts.Pieces) return $"{OrbitAtlas.Name(orbit)} has no position {OrbitAtlas.Position(position)}";
            string? why = command == ProtectRow ? locks.Protect(state, position) : locks.Release(state, position);
            if (why == null)
                said = $"{(command == ProtectRow ? "Protected" : "Released")} {OrbitAtlas.Position(position)} in {OrbitAtlas.Name(orbit)}: {Count(locks.Held(state, orbit).Count, "position")} protected";
            return why;
        }
        Block active = blocks.Active(selected, orbit);
        if (command == NextRow)
        {
            if (active.Orbit != orbit) return $"{active.Name} is a block of {OrbitAtlas.Name(active.Orbit)}, and the working orbit is {OrbitAtlas.Name(orbit)}; {BlockSet.Reselect(orbit)}";
            if (active.Members.Count == 0) return $"{active.Name} has no piece yet";
            // A Target on a buffer is no Target (the strip's tuple), so the step passes a member that sits on Buffer A
            // or Buffer B.
            int? from = state.Target is { } target ? state.Occupant(target) : (int?)null; int? next = null;
            for (int tried = 0; tried < active.Members.Count && next == null; tried++)
            {
                from = BlockSet.After(active, from);
                if (from is int member && !OnBuffer(state, BlockPlaces.Where(state, orbit, member))) next = member;
            }
            if (next == null) return $"every piece of {active.Name} sits on a buffer";
            int place = BlockPlaces.Where(state, orbit, next.Value);
            if (demo.SetTarget(OrbitAtlas.Position(place)) is { } refused) return refused;
            said = $"Target: {OrbitAtlas.Position(place)}, which holds {OrbitAtlas.Piece(next.Value)} of {active.Name}";
            return null;
        }
        if (state.Target is not int named) return NoTarget;
        int piece = state.Occupant(named);
        string? refusal = command == AddRow ? blocks.Add(active, orbit, piece) : blocks.Remove(active, orbit, piece);
        if (refusal == null) said = $"{OrbitAtlas.Piece(piece)} {(command == AddRow ? "added to" : "removed from")} {active.Name}: {Count(active.Members.Count, "piece")}";
        return refusal;
    }

    private static bool OnBuffer(SolvingState state, int position) => state.BufferA == position || state.BufferB == position;

    private static string Count(int n, string noun) => n == 1 ? "1 " + noun : $"{n} {noun}s";
}
