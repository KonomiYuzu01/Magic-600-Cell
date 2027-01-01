using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// K2 gap package 8a: what the plain map of the 35 orbits says, in the layout Finish, from what the rail knows (IRailSource). The
// sample and the open solve have the same words. The drawn map takes the same place later. This file draws nothing.
public static class OrbitMap
{
    // The pane. A layout that has it of its own shows no steps of solving by itself (SolvingSteps.Stand).
    public const string Pane = "orbits", NotKnown = "not known";

    // Whether the numbers are of the state before: then every one of them says so.
    public static bool Stale(IRailSource source) => source.Earlier;

    public static string Name(RailCell cell) => cell.Id + cell.Lock switch { OrbitLock.Whole => " · locked", OrbitLock.Partial => " · part locked", _ => "" };

    // How many pieces are left, or null where that is not known. An orbit that is not finished has never none left.
    public static int? Left(RailCell cell, int pieces) => cell.Solved ? 0 : cell.Level is { } level && (int)Math.Round(level * pieces) is >= 1 and var left ? left : null;

    // The second line of a cell. Where nothing is known at all the head alone says why.
    public static string Words(RailCell cell, IRailSource source)
    {
        if (Left(cell, source.Atlas.Orbits[cell.Orbit].Pieces) is not { } left) return source.Note == null ? NotKnown : "";
        return (Stale(source) ? "was " : "") + (left == 0 ? "finished" : left.ToString("N0", CultureInfo.InvariantCulture) + " left");
    }

    public static string Head(IRailSource source)
    {
        if (source.Note is { } note) return note;
        IReadOnlyList<RailCell> cells = source.Cells(false); int unknown = cells.Count(cell => Left(cell, source.Atlas.Orbits[cell.Orbit].Pieces) == null);
        return $"{cells.Count(cell => cell.Solved)} of {OrbitAtlas.Count} finished" + (unknown > 0 ? $", {unknown} {NotKnown}" : "") + (source.Sample != null ? " · " + SolvingDemo.Mark : "");
    }

    // The rail's own words for how far the orbit is, and what a press here does. While Jumble is on, or before the solve is read, a press
    // opens nothing, and the rail says why.
    public static string Tip(RailCell cell, IRailSource source)
    {
        string? own = source.Tip(cell.Orbit, false);
        if (own != null && (source.Off || !own.Contains('\n'))) return own.Split('\n')[0];
        return (own?.Split('\n')[0] ?? cell.Id + " · " + Words(cell, source)) + "\n" + (cell.Working ? "You work here · press: what is left" : "Press: work here, and see what is left");
    }
}

// The orbit whose page a press on the map asked for. The press may ask a question first, and the host tells the working orbit with
// the reading after it; the page waits for both. A press that came to nothing is forgotten, so no page opens later by itself.
public sealed class OrbitWish(IRailSource source)
{
    private int? wanted;
    public void Ask(int orbit) => wanted = orbit;
    public int? Drop() { int? was = wanted; wanted = null; return was; }

    // The orbit to open now, once, or null.
    public int? Met()
    {
        if (wanted is not { } orbit || source.Earlier || source.Question?.Orbit == orbit) return null;
        wanted = null;
        return source.Cells(false).Any(cell => cell.Working && cell.Orbit == orbit) ? orbit : null;
    }
}
