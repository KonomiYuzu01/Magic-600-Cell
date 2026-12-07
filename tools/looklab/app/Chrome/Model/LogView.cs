using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 D14 (ADR-D01.82; ADR-D01.42; D03-E-16; D03-C-06): a checked log as a free view of its saved state, on
// sample data.
// - Only a log whose check passed on the bytes it has now opens bound to its saved state (ADR-D01.82, rev6). Its
//   pane's head carries the binding chip "saved", and the view shows the saved state.
// - Its history scrubs as a preview (ADR-D01.10): from before the first entry to after the last, entry by entry. A
//   position before the last entry is a preview of the log's own past. It is shown in this view and nowhere else,
//   and the chip stays "saved": the source is still the log.
// - The view reads a log. It changes no mechanical state and nothing is committed: the session, its history, its
//   preview and the main pair's binding are as they were. Making a log the session is the import's (D10).
// - Unknown is never zero: an orbit whose residuals are unknown in the saved state is listed as unknown and is
//   never counted as solved.
// - On sample data the saved state is said in words, and a past position says its entry: the core draws one
//   revision in a frame until K2 (T4-K1), so the view draws no second state.
// Left for K2: the log's states drawn in the view, by a replay of the log.
public sealed class LogView
{
    public const string SavedWord = "Saved state", PreviewWord = "Preview";
    public const string NotDrawn = "Sample data: the saved state is drawn here once the core draws a second state (K2).";
    public const string NoReplay = "Sample data: the state at this entry is drawn here once the core replays a log (K2).";
    public const string ScrubTip = "Scrub the log's history, from before its first entry to its saved state. A preview: nothing is committed";
    public const string BackTip = "One entry back in the log's history. A preview: nothing is committed";
    public const string ForwardTip = "One entry forward in the log's history, up to its saved state";

    public string Log { get; }
    public string Digest { get; }
    public LogFacts Facts { get; }
    // The log's entries, as its own bytes list them.
    public IReadOnlyList<string> Entries { get; }
    // The scrub's position: the state after this many entries. The last position is the saved state.
    public int Position { get; private set; }
    public event Action? Changed;

    private LogView(Document log, LogFacts facts)
    {
        Log = log.Name; Digest = log.Digest; Facts = facts; Entries = LogCompare.Entries(log); Position = Entries.Count;
    }

    // The view of a checked log, at its saved state; null for a log whose check did not pass on the bytes it has
    // now, and for anything that is not a log.
    public static LogView? Of(Document log) => log.Kind == DocumentKind.Log && log.Facts is { } facts ? new LogView(log, facts) : null;

    // Whether this is still the view of that log at the bytes it has now.
    public bool Shows(Document log) => log.Kind == DocumentKind.Log && log.Name == Log && log.Digest == Digest && log.Facts != null;

    public int Count => Entries.Count;
    public bool AtSaved => Position == Count;

    // Moves the scrub. False where it is already there; a position outside the log's history is its nearest end.
    public bool Set(int position)
    {
        int to = Math.Clamp(position, 0, Count);
        if (to == Position) return false;
        Position = to; Safe.Raise(Changed);
        return true;
    }
    public bool Step(int by) => Set(Position + by);

    private static string N(int value) => value.ToString(CultureInfo.InvariantCulture);

    // Which state the view shows, and where it is in the log's history.
    public string PositionWords =>
        Count == 0 ? SavedWord + " · the log has no entries"
        : AtSaved ? SavedWord + " · after entry " + N(Count) + " of " + N(Count)
        : Position == 0 ? PreviewWord + " · before entry 1 of " + N(Count)
        : PreviewWord + " · after entry " + N(Position) + " of " + N(Count);

    // One orbit's residual in the saved state, or null where every class is known and zero.
    public static string? OrbitWords(OrbitFacts orbit, OrbitResidual residual)
    {
        if (residual.ExactlySolved) return null;
        if (!residual.Known) return OrbitAtlas.Name(orbit.Id) + ": unknown";
        var parts = new List<string>();
        void Part(int? count, string words) { if (count is > 0) parts.Add(N(count.Value) + " " + words); }
        Part(residual.NotHome, "not home"); Part(residual.WrongBuffer, "in the wrong buffer"); Part(residual.Orientation, "misoriented"); Part(residual.UnknownFrames, "with an unknown frame");
        return OrbitAtlas.Name(orbit.Id) + ": " + string.Join(", ", parts);
    }

    // The saved state in words: what the log says of it, how many orbits are exactly solved, and each other orbit
    // in orbit-id order.
    public IReadOnlyList<string> SavedLines
    {
        get
        {
            SolvingState saved = Facts.Saved;
            var orbits = saved.Atlas.Orbits.Select(orbit => (Orbit: orbit, Residual: saved.Residuals[orbit.Id])).ToArray();
            int solved = orbits.Count(o => o.Residual.ExactlySolved), unknown = orbits.Count(o => !o.Residual.Known);
            var lines = new List<string>
            {
                LogCompare.Count(Facts.Moves, "move") + ", " + Facts.Time,
                "Orbits: " + N(solved) + " of " + N(orbits.Length) + " exactly solved" + (unknown > 0 ? ", " + N(unknown) + " unknown" : ""),
            };
            lines.AddRange(orbits.Select(o => OrbitWords(o.Orbit, o.Residual)).Where(words => words != null)!);
            return lines;
        }
    }

    // What the view says at its position: the saved state, or the entry a preview stands after.
    public IReadOnlyList<string> Lines
    {
        get
        {
            var lines = new List<string> { PositionWords };
            if (AtSaved) { lines.AddRange(SavedLines); lines.Add(NotDrawn); }
            else
            {
                lines.Add(Position == 0 ? "The log's start, before " + Entries[0] : "Entry " + N(Position) + ": " + Entries[Position - 1]);
                lines.Add(NoReplay);
            }
            return lines;
        }
    }
}
