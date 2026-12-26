using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>One thing that can happen and what it is for the ear (SM-12). <paramref name="Seen"/> says what the screen shows of it,
/// sound or not; <paramref name="Motion"/> is the motion table's row for that, or null. <paramref name="Cue"/> is null for what
/// never sounds, and <paramref name="On"/> whether the cue sounds until the solver says otherwise.</summary>
internal sealed record SoundEvent(string Id, string Meaning, string? Motion, string Seen, string? Cue, bool On);

/// <summary>
/// The table of sound events (design/sound-events.json): the cues of ADR-D01's frozen inventory and the plan's twelve events, each
/// once. Its order is the order in which the sound of one step is chosen. No event tells a good result from a bad one
/// (ADR-D01.56), and the end of a check or a search is in no row: its result appears without a cue (ADR-D02.37).
/// </summary>
internal sealed class SoundTable
{
    public const string Solved = "solve.finished", Colours = "colours.restored", Orbit = "orbit.finished", Block = "block.joined", Placed = "piece.placed", Job = "job.done",
        Turn = "turn.committed", Back = "turn.back", Jumped = "history.jumped", Route = "route.switched", Next = "next.activated", Locked = "lock.set", Released = "lock.released",
        Strip = "strip.changed", Shown = "preview.shown", Gone = "preview.gone", Refused = "command.refused";

    public IReadOnlyList<SoundEvent> Events { get; private init; } = Array.Empty<SoundEvent>();
    /// <summary>The cue and the motion row of a turn of the Jumbling puzzle.</summary>
    public (string Motion, string Cue) Jumbling { get; private init; }
    /// <summary>The events that come many times in a row: their variants go round, and one that follows within
    /// <see cref="Within"/> seconds is a step softer than the one before, down to <see cref="Steps"/>.</summary>
    public IReadOnlyList<string> Repeats { get; private init; } = Array.Empty<string>();
    public int Variants { get; private init; }
    public double Within { get; private init; }
    public int Steps { get; private init; }
    /// <summary>The rows whose job sounds at its end. A job that ends in a verdict is not among them.</summary>
    public IReadOnlyList<string> Jobs { get; private init; } = Array.Empty<string>();
    /// <summary>Every cue with what it is until the solver says otherwise.</summary>
    public IReadOnlyDictionary<string, bool> Cues { get; private init; } = new Dictionary<string, bool>();

    public string? CueOf(SoundEvent happened, bool jumbling) => jumbling && Repeats.Contains(happened.Id) ? Jumbling.Cue : happened.Cue;

    public static SoundTable Parse(string text, MotionTable motions)
    {
        using JsonDocument document = J.Parse(text);
        JsonElement root = J.Root(document, "magic600-design-sound-events", "events", "jumbling", "repeat", "jobs"), jumbling = root.GetProperty("jumbling"), repeat = root.GetProperty("repeat");
        // What is seen and what is heard of one thing stand in two tables, so they are held to each other here.
        void Paired(string id, string? motion, string? cue)
        {
            if (cue != null && !cue.StartsWith("cue.", StringComparison.Ordinal)) throw J.Error(id, "a cue's name begins with cue.");
            if (Regex.IsMatch(id + " " + cue, @"\b(good|bad|pass|fail|success|error|win|lose)\b")) throw J.Error(id, "an event or cue never tells a good result from a bad one");
            if (motion == null) return;
            if (motions.Entries.FirstOrDefault(row => row.Id == motion) is not { Off: false } row) throw J.Error(id, "unknown motion " + motion);
            if (row.Cue != cue) throw J.Error(id, "its motion " + motion + " has another cue");
        }
        string? Given(JsonElement of, string field) => of.GetProperty(field).ValueKind == JsonValueKind.Null ? null : J.Text(of, field);
        var events = new List<SoundEvent>();
        var cues = new Dictionary<string, bool>(StringComparer.Ordinal);
        foreach (JsonElement e in root.GetProperty("events").EnumerateArray())
        {
            J.Keys(e, "event", "id", "meaning", "motion", "seen", "cue", "on");
            var one = new SoundEvent(J.Text(e, "id"), J.Text(e, "meaning"), Given(e, "motion"), J.Text(e, "seen"), Given(e, "cue"), e.GetProperty("on").GetBoolean());
            if (events.Any(other => other.Id == one.Id)) throw J.Error(one.Id, "repeated event");
            Paired(one.Id, one.Motion, one.Cue);
            if (one.Cue == null ? one.On : cues.TryGetValue(one.Cue, out bool on) && on != one.On) throw J.Error(one.Id, one.Cue == null ? "it has no cue that could be on" : "its cue is on in one event and off in another");
            if (one.Cue != null) cues[one.Cue] = one.On;
            events.Add(one);
        }
        J.Keys(jumbling, "jumbling", "motion", "cue");
        J.Keys(repeat, "repeat", "events", "variants", "within", "steps");
        var table = new SoundTable
        {
            Events = events, Cues = cues, Jumbling = (J.Text(jumbling, "motion"), J.Text(jumbling, "cue")), Jobs = J.Strings(root.GetProperty("jobs"), "jobs"),
            Repeats = J.Strings(repeat.GetProperty("events"), "repeat"), Variants = repeat.GetProperty("variants").GetInt32(), Within = J.Number(repeat.GetProperty("within"), "within"), Steps = repeat.GetProperty("steps").GetInt32(),
        };
        Paired("jumbling", table.Jumbling.Motion, table.Jumbling.Cue);
        SoundEvent[] turns = table.Repeats.Select(id => events.FirstOrDefault(e => e.Id == id) ?? throw J.Error(id, "unknown event")).ToArray();
        cues[table.Jumbling.Cue] = turns[0].On;
        return table.Variants > 0 && table.Within > 0 && table.Steps >= 0 ? table : throw J.Error("repeat", "outside its range");
    }
}

/// <summary>What one step of a solve brought, all of it at once, or something of the window's own, which has no
/// <paramref name="Number"/>. A step's number is its receipt's.</summary>
internal sealed record SoundStep(SolveOpening Of, long? Number, bool Jumbling, IReadOnlyList<string> Events);

/// <summary>Where the events come from. One source gives a step once and whole.</summary>
internal interface ISoundEvents
{
    event Action<SoundStep>? Happened;
}

/// <summary>What plays a cue: which of its variants, and by how many steps softer than its full level.</summary>
internal interface ISoundSink
{
    void Play(string cue, int variant, int softer);
}

/// <summary>The sink until there are sounds to play.</summary>
internal sealed class SilentSink : ISoundSink
{
    public void Play(string cue, int variant, int softer) { }
}

/// <summary>What the solver set about sound: one mute for everything, and a switch for each cue.</summary>
internal sealed class SoundSettings
{
    private readonly SoundTable _table;
    private readonly SortedDictionary<string, bool> _set = new(StringComparer.Ordinal);

    public SoundSettings(SoundTable table) => _table = table;

    public bool Muted { get; set; }
    public bool On(string cue) => _set.TryGetValue(cue, out bool on) ? on : _table.Cues[cue];
    public void Set(string cue, bool on) => _set[_table.Cues.ContainsKey(cue) ? cue : throw J.Error(cue, "unknown cue")] = on;

    /// <summary>What the solver set, and nothing of what the table says by itself.</summary>
    public string Store() => JsonSerializer.Serialize(new { muted = Muted, cues = _set });

    /// <summary>Takes a stored record. Of one that does not read nothing is taken, and a cue that the table no longer has is left out.
    /// </summary>
    public bool Restore(string stored)
    {
        try
        {
            using JsonDocument document = J.Parse(stored);
            bool muted = document.RootElement.GetProperty("muted").GetBoolean();
            (string Cue, bool On)[] cues = document.RootElement.GetProperty("cues").EnumerateObject().Select(cue => (cue.Name, cue.Value.GetBoolean())).ToArray();
            Muted = muted;
            _set.Clear();
            foreach (var (cue, on) in cues.Where(cue => _table.Cues.ContainsKey(cue.Cue))) _set[cue] = on;
            return true;
        }
        catch (Exception wrong) when (wrong is JsonException or KeyNotFoundException or InvalidOperationException) { return false; }
    }
}

/// <summary>
/// Turns what happened into cues. One step makes one sound, that of its first event in the table's order whose cue is on; a step
/// that was taken already makes none, and neither does one of another solve than the open one.
/// </summary>
internal sealed class Sounds
{
    private readonly SoundTable _table;
    private readonly ISoundSink _sink;
    private readonly Func<double> _seconds;
    private SolveOpening _of;
    private long _last;
    private double _turned = double.NegativeInfinity;
    private int _softer, _variant = -1;

    public Sounds(SoundTable table, ISoundSink sink, Func<double> seconds) => (_table, _sink, _seconds, Settings) = (table, sink, seconds, new SoundSettings(table));

    public SoundSettings Settings { get; }
    /// <summary>The solve that the window has open, or null where it does not say.</summary>
    public Func<SolveOpening?> Open { get; set; } = () => null;

    public void Take(SoundStep step)
    {
        if (Open() is { } open && !step.Of.Continues(open)) return;
        if (!step.Of.Continues(_of)) (_of, _turned) = (step.Of, double.NegativeInfinity);
        if (step.Number is { } number)
        {
            if (number <= _last) return;
            _last = number;
        }
        if (Settings.Muted) return;
        SoundEvent? sounds = _table.Events.FirstOrDefault(e => step.Events.Contains(e.Id) && _table.CueOf(e, step.Jumbling) is { } its && Settings.On(its));
        if (sounds == null) return;
        string cue = _table.CueOf(sounds, step.Jumbling)!;
        if (!_table.Repeats.Contains(sounds.Id)) { _sink.Play(cue, 0, 0); return; }
        double now = _seconds();
        _softer = now - _turned <= _table.Within ? Math.Min(_softer + 1, _table.Steps) : 0;
        (_turned, _variant) = (now, (_variant + 1) % _table.Variants);
        _sink.Play(cue, _variant, _softer);
    }
}

/// <summary>
/// The events that the window knows from the host's receipts: turns, jobs and locks. The others wait for the one stream of events
/// (SM-02), which then takes this one's place.
/// </summary>
internal sealed class ReceiptSounds : ISoundEvents, IDisposable
{
    /// <summary>What a receipt can bring.</summary>
    public static readonly IReadOnlyList<string> Known = new[] { SoundTable.Turn, SoundTable.Back, SoundTable.Jumped, SoundTable.Job, SoundTable.Locked, SoundTable.Released };

    // A step back or on in the history that is no turn, and a change of the mode, which moves no sticker.
    private static readonly string[] Jumps = { SessionLifecycle.Reset, "session.rollback", "session.checkpoint.restore", "session.branch.select" }, Modes = { "jumble.on", "jumble.off" },
        Sets = { "protection.position.protect", "protection.orbit.set" }, Releases = { "protection.position.release", "protection.orbit.unlock" };

    private readonly SessionFeed _feed;
    private readonly SoundTable _table;
    private readonly Func<bool> _jumbling;

    /// <param name="feed">The window's receipts, each of which it gives once.</param>
    /// <param name="table">The rows whose job sounds.</param>
    /// <param name="jumbling">Whether the open puzzle is Jumbling now.</param>
    public ReceiptSounds(SessionFeed feed, SoundTable table, Func<bool> jumbling)
    {
        (_feed, _table, _jumbling) = (feed, table, jumbling);
        _feed.Received += Take;
    }

    public event Action<SoundStep>? Happened;

    public void Dispose() => _feed.Received -= Take;

    private void Take(CommandReceipt receipt)
    {
        if (Of(receipt, _table) is { } id) Safe.Raise(Happened, new SoundStep(new SolveOpening(receipt.Session, receipt.Epoch, null), receipt.Sequence, _jumbling(), new[] { id }));
    }

    /// <summary>What a receipt says that happened, or null for nothing that the table has. A session's opening and the steps of a
    /// playback are nothing, and so is a turn that did not run. A job's end is one whatever its outcome.</summary>
    internal static string? Of(CommandReceipt receipt, SoundTable table)
    {
        if (receipt.Opens || receipt.Source is "session" or "playback") return null;
        if (receipt.Job != null && table.Jobs.Contains(receipt.Row)) return SoundTable.Job;
        if (receipt.Outcome != CommandOutcome.Committed) return null;
        if (Sets.Contains(receipt.Row)) return SoundTable.Locked;
        if (Releases.Contains(receipt.Row)) return SoundTable.Released;
        if (!receipt.Moved || Modes.Contains(receipt.Row)) return null;
        if (Jumps.Contains(receipt.Row) || receipt.Steps > 1) return SoundTable.Jumped;
        return receipt.Way switch { HistoryWay.Undo => SoundTable.Back, HistoryWay.Step or HistoryWay.Redo => SoundTable.Turn, _ => null };
    }
}
