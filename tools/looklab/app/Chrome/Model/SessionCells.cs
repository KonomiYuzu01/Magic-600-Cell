using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

public sealed class SessionTimer
{
    public const string Certifies = "The timer certifies nothing and is not a record of the solve.";

    private double accumulated;
    private double? startedAt;
    internal Func<bool>? HostRunning { get; set; }
    public bool Running => HostRunning?.Invoke() ?? startedAt.HasValue;
    public string Row => Running ? "session.timer.stop" : "session.timer.start";
    // ADR-D03 B17 (ADR-D01.71: "one key to start or pause"): the one row a key can carry. It starts a paused timer
    // and pauses a running one, so it is never refused. A draft row (CR-D03-23) with no key: the clause names none.
    public const string ToggleRow = "session.timer.toggle";
    // The two rows' refusals. A host withdraws one from its notice once the timer changes (the outside review's U-12).
    public const string AlreadyRunning = "the timer is already running", AlreadyPaused = "the timer is already paused";
    public static bool IsRefusal(string notice) => notice is AlreadyRunning or AlreadyPaused;
    public event Action? Changed;

    public double Elapsed(double now) => accumulated + (startedAt is { } started ? now - started : 0);

    public string? Start(double now)
    {
        if (Running) return AlreadyRunning;
        startedAt = now;
        Safe.Raise(Changed);
        return null;
    }

    public string? Stop(double now)
    {
        if (!Running) return AlreadyPaused;
        accumulated = Elapsed(now);
        startedAt = null;
        Safe.Raise(Changed);
        return null;
    }

    /// <summary>K2 P2: another solve is open. The time starts again from zero; a running timer runs on and a paused one
    /// stays paused.</summary>
    public void Restart(double now)
    {
        accumulated = 0;
        if (Running) startedAt = now;
        Safe.Raise(Changed);
    }

    /// <summary>B17: starts a paused timer and pauses a running one. True where the timer runs after it.</summary>
    public bool Toggle(double now)
    {
        if (Running) Stop(now); else Start(now);
        return Running;
    }

    public static string Text(double seconds)
    {
        long whole = (long)seconds;
        long hours = whole / 3600;
        long minutes = whole / 60 % 60;
        long remainder = whole % 60;
        return hours == 0
            ? FormattableString.Invariant($"{minutes}:{remainder:00}")
            : FormattableString.Invariant($"{hours}:{minutes:00}:{remainder:00}");
    }
}

// Sample: the facts are a sample session's (the acceptance run of 8 December 2026, A15), where a fact with no row of
// its own reads "sample" in place of "waits for its row"; it still counts as waiting. Moves: the host does not count the
// turns of a whole solve, so only the sample has the number.
public sealed record SessionFacts(int Entries, int? Moves, int Completions, string? LogHead, int? Revision,
    string? StateHash, string? Session, string? Model, string? Build, bool Sample = false);
public sealed record SessionFact(string Name, string Value, bool Waiting);
public sealed record SessionLamp(string Slot, string Word, bool Lit, string Tip);

public sealed class SessionCellModel
{
    private SessionFacts facts = new(0, 0, 0, null, null, null, null, null, null);
    private bool recording;
    private bool practice;
    private int? seenRevision;

    public bool Expanded { get; private set; }
    public event Action? Changed;

    public void Toggle()
    {
        Expanded = !Expanded;
        if (Expanded) seenRevision = facts.Revision;
        Safe.Raise(Changed);
    }

    public void Update(SessionFacts facts, bool recording, bool practice)
    {
        if (this.facts == facts && this.recording == recording && this.practice == practice) return;
        this.facts = facts;
        this.recording = recording;
        this.practice = practice;
        // The first known revision establishes the baseline, and an expanded cell shows each update.
        if (Expanded || seenRevision == null) seenRevision = facts.Revision;
        Safe.Raise(Changed);
    }

    public IReadOnlyList<SessionLamp> Lamps
    {
        get
        {
            bool changed = facts.Revision is { } revision && revision != seenRevision;
            return new SessionLamp[]
            {
                new("lamp.recording", "recording", recording, recording ? "Recording is on" : "Recording is off"),
                new("lamp.revision", "revision", changed, changed ? "Revision changed since this cell was opened" : "Revision lamp is idle"),
                new("lamp.practice", "practice", practice, practice ? "Practice copy" : "Practice is off"),
            };
        }
    }

    public IReadOnlyList<SessionFact> Facts() => new[]
    {
        Fact("entries", facts.Entries.ToString(CultureInfo.InvariantCulture)),
        Fact("moves", facts.Moves?.ToString(CultureInfo.InvariantCulture)),
        Fact("completions", facts.Completions.ToString(CultureInfo.InvariantCulture)),
        Fact("log head", facts.LogHead),
        Fact("revision", facts.Revision?.ToString(CultureInfo.InvariantCulture)),
        Fact("state hash", facts.StateHash),
        Fact("session", facts.Session),
        Fact("model", facts.Model),
        Fact("build", facts.Build),
    };

    public const string Waits = "waits for its row", SampleWord = "sample";
    private SessionFact Fact(string name, string? value) => new(name, value ?? (facts.Sample ? SampleWord : Waits), value == null);

    // ADR-D03 B4 (D03-S-15, R4 .71): the state hash the cell shows on sample data. In sample mode on the base puzzle
    // (600-cell-Full, the state the shell opens with), it is the head's full-state digest as the host reads it at each
    // shown revision; anywhere else, or before a digest is read, the fact waits for its row (K2's).
    public static string? SampleStateHash(bool sample, bool basePuzzle, string? digest) =>
        sample && basePuzzle && !string.IsNullOrWhiteSpace(digest) ? digest : null;
}

public static class PracticeMark
{
    public const string Slot = "mark.practice";

    public static IReadOnlyList<ViewMark> BorderMarks(bool practice, string view) => practice
        ? new[] { new ViewMark(Slot, "practice copy", Slot, "This is a practice copy.") }
        : Array.Empty<ViewMark>();
}

public sealed record CompletionEntry(int Orbit, string Name, int Revision, string? AfterEntry, bool Moment, bool Sample);

// ADR-D03.35 (B9): the completion check a host keeps on sample data. It looks at the opening and whenever the sample
// state or the History changes. A step, an undo and a redo change the History and leave the sample state as it is, so
// a check that followed the state alone would miss them, and an orbit whose step was undone would not be earned by
// the next step. With the reward rule on (`earned`) a completion is earned by the last entry that is applied in full
// (the rule of MoveHistory.Applied), and an orbit whose entry does not stand can be earned again by a later entry.
// With no entry applied nothing is earned, except at the opening, before any entry exists.
public sealed class CompletionWatch
{
    private readonly SolvingDemo demo;
    private readonly MoveHistory moves;
    private readonly CompletionLog log;
    private readonly Func<bool> earned;

    public CompletionWatch(SolvingDemo demo, MoveHistory moves, CompletionLog log, Func<bool> earned)
    {
        this.demo = demo; this.moves = moves; this.log = log; this.earned = earned;
        demo.Changed += Look; moves.Changed += Look; Look();
    }

    public void Look()
    {
        SolvingState state = demo.State; bool rule = earned();
        string? earnedBy = rule ? moves.LastApplied : moves.Entries.LastOrDefault()?.Id;
        log.Check(state, state.Revision, earnedBy, sample: true, rule ? moves.Applied : null, opening: moves.Entries.Count == 0);
    }
}

public sealed class CompletionLog
{
    private readonly List<CompletionEntry> entries = new();
    public IReadOnlyList<CompletionEntry> Entries { get; }
    public event Action? Changed;

    public CompletionLog() => Entries = entries.AsReadOnly();

    // Records each orbit that is exactly solved and has no entry yet. With `applied` given (ADR-D03.35's rule) a
    // completion is earned by a step:
    // - An orbit has an entry only while one stands. A completion whose step was undone is earned again by a step
    //   made after that one, with the moment if no standing entry holds it: a step that does not stand never blocks
    //   a later step.
    // - Applying the old step again returns its entry, so nothing is added twice for one orbit and one step. A step
    //   made before the one that earned an orbit never earns it afterwards, so undoing the earning step withdraws
    //   the completion whatever the state shows. The revision tells nothing here: sample data keeps its state, at an
    //   unchanged revision, when a step is undone.
    // - With no step applied nothing is earned, except at the opening (`opening`: the history holds no entry): what
    //   is solved before any step is recorded with no earning step and always stands.
    public IReadOnlyList<CompletionEntry> Check(SolvingState state, int revision, string? afterEntry, bool sample, Func<string, bool>? applied = null, bool opening = false)
    {
        if (applied != null && afterEntry == null && !opening) return Array.Empty<CompletionEntry>();
        bool Stands(CompletionEntry kept) => applied == null || kept.AfterEntry == null || applied(kept.AfterEntry);
        // An entry bars this step from its orbit while it stands, or when its own step is this one or a later one.
        bool Bars(CompletionEntry kept) => Stands(kept) || (afterEntry != null && kept.AfterEntry != null && !MoveHistory.MadeAfter(afterEntry, kept.AfterEntry));
        var added = new List<CompletionEntry>();
        foreach (int orbit in state.Atlas.StageOrder)
        {
            if (!state.Residuals[orbit].ExactlySolved) continue;
            if (entries.Any(kept => kept.Orbit == orbit && Bars(kept))) continue;
            var entry = new CompletionEntry(orbit, OrbitAtlas.Name(orbit), revision, afterEntry, !entries.Any(kept => kept.Moment && Stands(kept)), sample);
            entries.Add(entry);
            added.Add(entry);
        }
        if (added.Count > 0) Safe.Raise(Changed);
        return added;
    }

    public CompletionEntry? Find(string name) => entries.Find(entry => entry.Name == name);

    // ADR-D03.35 (B9; the owner's reward rule of 2 October 2026): the entries that stand. An entry stands while the
    // step that earned it is applied (`applied` says so for a History entry's id); undoing that step withdraws the
    // entry and, with the first one, the moment. The log keeps the record, so applying the step again returns both.
    // An entry earned before any History entry always stands.
    // One orbit has at most one standing entry: the first recorded of those that stand.
    public IReadOnlyList<CompletionEntry> Standing(Func<string, bool> applied) =>
        entries.Where(entry => entry.AfterEntry == null || applied(entry.AfterEntry)).GroupBy(entry => entry.Orbit).Select(orbit => orbit.First()).ToArray();

    // The History entry that earned the moment among the entries that stand: the mark sits on its row. Null when the
    // moment does not stand, or was earned before any History entry (then it stays on the completion entry's own row).
    public static string? Earner(IEnumerable<CompletionEntry> standing) => standing.FirstOrDefault(entry => entry.Moment)?.AfterEntry;

    public static string Line(CompletionEntry entry) =>
        FormattableString.Invariant($"{entry.Name} complete · exact check of every label · revision {entry.Revision}");
}
