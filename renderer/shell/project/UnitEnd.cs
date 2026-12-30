using System;
using System.Collections.Generic;

namespace Magic600.Shell;

/// <summary>How a unit's window ends when it is closed from outside, where nobody answers a question: what became of everything that the
/// session did not take, as the program's one exit code. Whoever keeps a text aside or loses something says it here, and the worst of it
/// counts. No other place decides it. A solver's own window tells its solver instead (<see cref="SessionLifecycle.Closed"/>). This file
/// knows no Godot (tools/looklab/tests/K2UnitTests.cs).</summary>
internal static class UnitEnd
{
    private static Func<string, string?>? keep;
    // The texts that a file has.
    private static readonly HashSet<string> kept = new(StringComparer.Ordinal);
    private static bool unentered, lost;

    /// <summary>Whether the window goes right now without a question.</summary>
    public static bool Closes { get; private set; }
    /// <summary>The exit code, or null where nothing was left behind.</summary>
    public static int? Code => lost ? SessionLifecycle.LostExit : unentered || kept.Count > 0 ? SessionLifecycle.UnsavedExit : null;

    /// <summary>From here on nobody is asked. <paramref name="keeps"/> writes a text into a file of its own and gives its path, or null
    /// where it could not.</summary>
    public static void Begins(Func<string, string?>? keeps) => (Closes, keep) = (true, keeps);

    /// <summary>The window is asked as every other one again. What was left behind so far stays said.</summary>
    public static void Asks() => Closes = false;

    /// <summary>The program forgets the unit.</summary>
    public static void Clear()
    {
        (Closes, keep, unentered, lost) = (false, null, false, false);
        kept.Clear();
    }

    /// <summary>A text that the session did not take goes into a file of its own, once. One that no file has is lost.</summary>
    public static void Keeps(string text)
    {
        if (kept.Contains(text)) return;
        if (keep?.Invoke(text) == null) lost = true;
        else kept.Add(text);
    }

    /// <summary>The solver had typed or recorded something, and never entered it.</summary>
    public static void Unentered() => unentered = true;

    /// <summary>Something that the session or the solver had asked to keep is kept nowhere, or nobody knows.</summary>
    public static void Loses() => lost = true;

    /// <summary>What the host said of the close. <paramref name="whole"/>: the session closed and passed its control.
    /// <paramref name="refused"/>: it stays open over unsaved texts, which are <paramref name="texts"/> as the window has them, and which
    /// go into files now where they did not before.</summary>
    public static void Closed(bool whole, bool refused, IEnumerable<string> texts)
    {
        if (whole) return;
        if (refused) foreach (string text in texts) Keeps(text);
        if (!refused || kept.Count == 0) Loses();
    }
}
