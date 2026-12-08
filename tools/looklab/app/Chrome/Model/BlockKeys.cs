using System;
using System.Collections.Generic;
using System.Globalization;

namespace Magic600.Chrome;

// ADR-D03.30 (A14; T3-Q4 (A); D03-S-07, part): sample data's record of the positions the solver protected, by state
// and orbit. An orbit keeps the protection kinds it has, and gains the position kind while the solver holds a position
// there; where its sample state gave it that kind, the kind stays after the last release. Nothing here moves a piece.
public sealed class PositionLocks
{
    private readonly Dictionary<(SolvingState State, int Orbit), (SortedSet<int> Held, bool Given)> locks = new();

    // The positions the solver protected in an orbit of a state, in position-id order.
    public IReadOnlyCollection<int> Held(SolvingState state, int orbit) =>
        locks.TryGetValue((state, orbit), out var have) ? (IReadOnlyCollection<int>)have.Held : Array.Empty<int>();

    // Each returns null when done, or why not. The position is one of the state's working orbit.
    public string? Protect(SolvingState state, int position)
    {
        var key = (state, state.Orbit);
        if (!locks.TryGetValue(key, out var have)) locks[key] = have = (new SortedSet<int>(), state.Residual.Protection.HasFlag(ProtectionKinds.Position));
        if (!have.Held.Add(position)) return $"{OrbitAtlas.Position(position)} is already protected";
        state.Residual.Protection |= ProtectionKinds.Position;
        return null;
    }

    public string? Release(SolvingState state, int position)
    {
        if (!locks.TryGetValue((state, state.Orbit), out var have) || !have.Held.Remove(position))
            return $"{OrbitAtlas.Position(position)} is not a position you protected";
        if (have.Held.Count == 0 && !have.Given) state.Residual.Protection &= ~ProtectionKinds.Position;
        return null;
    }
}

// ADR-D03.30 (A14; T3-Q4 (A); D03-S-01, S-07 (part), S-10): the core loop's remaining keys, on sample data. The Target
// steps through the members of the active block in the order the solver added them (ADR-D01.67); the piece at the
// Target joins the active block or leaves it (ADR-D03.22); the position at the Target is protected or released. Each
// is the solver's own act on the solver's own lists: nothing is searched, ranked or chosen for the solver, and no
// piece moves. C and Shift+C run the command table's block.add_current and block.remove, and X and Shift+X its two
// position protection rows; the table has no row that steps the Target through a block, so that one is a request
// (CR-D03-10). On a hovered rail cell X is that orbit's lock instead: the table's protection.orbit.set and
// protection.orbit.unlock, each with the orbit.
public static class BlockKeys
{
    public const string NextRow = "target.block.next", AddRow = "block.add_current", RemoveRow = "block.remove";
    public const string ProtectRow = "protection.position.protect", ReleaseRow = "protection.position.release";
    public const string OrbitSetRow = "protection.orbit.set", OrbitUnlockRow = "protection.orbit.unlock";
    public const string NoTarget = "no Target is named", BadPosition = "it needs a position such as p0412", BadOrbit = "it needs an orbit from O00 to O34";

    public static bool Handles(string command) => command is NextRow or AddRow or RemoveRow or ProtectRow or ReleaseRow or OrbitSetRow or OrbitUnlockRow;

    // Why a row cannot take this argument, or null. The block rows take none; a position row takes a position, and
    // with none it takes the Target; an orbit row needs its orbit.
    public static string? ArgumentReason(string command, string? argument) =>
        command is OrbitSetRow or OrbitUnlockRow ? (Orbit(argument) == null ? BadOrbit : null)
        : argument == null ? null
        : command is ProtectRow or ReleaseRow ? (Position(argument) == null ? BadPosition : null)
        : "nothing to do for " + argument;

    // The acceptance run of 8 December 2026 (A9): an orbit row is unavailable, with its reason, before it runs where
    // the orbit already has the lock it sets or lacks the lock it lifts. Other rows read their argument alone here.
    public static string? StateReason(string command, string? argument, SolvingState state)
    {
        if (ArgumentReason(command, argument) is { } bad) return bad;
        if (command is not (OrbitSetRow or OrbitUnlockRow)) return null;
        int orbit = Orbit(argument)!.Value; bool whole = state.Residuals[orbit].Protection.HasFlag(ProtectionKinds.Orbit);
        return whole == (command == OrbitSetRow) ? $"{OrbitAtlas.Name(orbit)} is {(whole ? "already locked" : "not locked")}" : null;
    }

    private static int? Position(string? text) =>
        text != null && text.Length > 1 && text[0] == 'p' && int.TryParse(text.Substring(1), NumberStyles.None, CultureInfo.InvariantCulture, out int n) ? n : null;

    private static int? Orbit(string? text) =>
        text != null && text.Length > 1 && text[0] == 'O' && int.TryParse(text.Substring(1), NumberStyles.None, CultureInfo.InvariantCulture, out int n) && n < OrbitAtlas.Count ? n : null;

    // The row X runs on a hovered rail cell, with its orbit: the lock where the orbit has no whole lock, the unlock
    // where it has one. Null leaves the key its own row: no cell is hovered, an argument names a position, or the row
    // is not X's.
    public static (string Command, string Argument)? OnRail(string command, string? argument, int? hovered, SolvingState state) =>
        command == ProtectRow && argument == null && hovered is int orbit && orbit >= 0 && orbit < OrbitAtlas.Count
            ? (state.Residuals[orbit].Protection.HasFlag(ProtectionKinds.Orbit) ? OrbitUnlockRow : OrbitSetRow, OrbitAtlas.Name(orbit))
            : null;

    // Carries out one row. Returns null when done, with what it did in `said`, or why it did not. `selected` is the
    // Library's selected record, which names the active block when it is a block.
    public static string? Run(string command, string? argument, SolvingDemo demo, BlockSet blocks, PositionLocks locks, string? selected, out string said)
    {
        SolvingState state = demo.State; int orbit = state.Orbit; said = "";
        if (StateReason(command, argument, state) is { } bad) return bad;
        if (command is OrbitSetRow or OrbitUnlockRow)
        {
            // The whole-orbit kind alone changes: the kinds the orbit has besides stay, and show again after an unlock.
            int locked = Orbit(argument)!.Value; OrbitResidual residual = state.Residuals[locked];
            residual.Protection = command == OrbitSetRow ? residual.Protection | ProtectionKinds.Orbit : residual.Protection & ~ProtectionKinds.Orbit;
            said = $"{(command == OrbitSetRow ? "Locked" : "Unlocked")} {OrbitAtlas.Name(locked)}: {Protections.Words(residual.Protection)}";
            return null;
        }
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
