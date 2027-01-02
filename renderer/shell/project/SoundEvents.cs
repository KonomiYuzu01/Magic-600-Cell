#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>One thing that can happen and what it is for the ear (SOUND.8). <paramref name="Sound"/> names one of the 22 sounds of
/// a style's set; <paramref name="Seen"/> says what the screen shows of it, sound or not; <paramref name="Motion"/> is the motion
/// table's row for that, or null; <paramref name="Cue"/> is the setting's switch, and <paramref name="On"/> whether it sounds until
/// the solver says otherwise.</summary>
internal sealed record SoundEvent(string Id, string Sound, string Meaning, string? Motion, string Seen, string Cue, bool On);

/// <summary>
/// The table of sound events (design/sound-events.json, version 2: SOUND.8, SOUND.11). Each event names its sound of the 22; its
/// order is the order in which the sound of one step is chosen. No event that is on by default tells a good result from a bad one
/// (ADR-D01.56), and the end of a check or a search is in no row (ADR-D02.37).
/// </summary>
internal sealed class SoundTable
{
    public const int FormatVersion = 2;
    public const string TwistCue = "cue.twist";

    public const string Solved = "solve.finished", Colours = "colours.restored", Orbit = "orbit.finished", Block = "block.joined", Placed = "piece.placed",
        Turn = "turn.committed", Committed = "operation.committed", Back = "turn.back", Redone = "turn.redone",
        Jumped = "history.jumped", JumpedForward = "history.jumped.forward",
        Job = "job.done", Running = "job.running", Fault = "job.fault",
        Locked = "lock.set", Released = "lock.released", Next = "next.activated", Strip = "strip.changed",
        Shown = "preview.shown", Gone = "preview.gone", Ready = "steps.ready", Refused = "command.refused",
        Taken = "hand.taken", DialStop = "dial.stop", Settled = "turn.settled",
        RoomChanged = "room.changed", Found = "find.opened", Filtered = "filter.changed", Grown = "part.unfolded";

    public static readonly IReadOnlySet<string> KnownSounds = new HashSet<string>(StringComparer.Ordinal)
    {
        "check-ok", "commit", "done", "drop", "fault", "filter", "find", "grow", "lock", "preview", "redo",
        "refuse", "reward", "room", "run", "settle", "small-reward", "stop", "take", "turn", "undo", "unlock",
    };

    public int Version { get; private init; } = FormatVersion;
    public IReadOnlyList<SoundEvent> Events { get; private init; } = Array.Empty<SoundEvent>();
    /// <summary>The cue and the motion row of a commit in the Jumbling puzzle.</summary>
    public (string Motion, string Cue) Jumbling { get; private init; }
    /// <summary>The rows whose job sounds at its end. A job that ends in a verdict is not among them.</summary>
    public IReadOnlyList<string> Jobs { get; private init; } = Array.Empty<string>();
    /// <summary>Every cue with what it is until the solver says otherwise.</summary>
    public IReadOnlyDictionary<string, bool> Cues { get; private init; } = new Dictionary<string, bool>();

    public static bool IsFinished(string id) => id is Solved or Colours or Orbit or Block or Placed;
    public static bool IsCommit(string id) => id is Turn or Committed or Back or Redone;

    public string CueOf(SoundEvent happened, bool jumbling) =>
        jumbling && happened.Cue == TwistCue && happened.Sound is "turn" or "commit" ? Jumbling.Cue : happened.Cue;

    public static SoundTable Parse(string text, MotionTable motions)
    {
        using JsonDocument document = J.Parse(text);
        JsonElement root = document.RootElement;
        J.Keys(root, "document", "format", "version", "events", "jumbling", "jobs");
        if (J.Text(root, "format") != "magic600-design-sound-events") throw J.Error("format", "expected magic600-design-sound-events");
        if (!root.GetProperty("version").TryGetInt32(out int version) || version != FormatVersion)
            throw J.Error("version", "expected version 2");

        void Paired(string id, string? motion, string? cue)
        {
            if (string.IsNullOrEmpty(cue) || !cue.StartsWith("cue.", StringComparison.Ordinal))
                throw J.Error(id, "a cue's name begins with cue.");
            if (Regex.IsMatch(id + " " + cue, @"\b(good|bad|pass|fail|success|error|win|lose)\b"))
                throw J.Error(id, "an event or cue never tells a good result from a bad one");
            if (motion == null) return;
            if (motions.Entries.FirstOrDefault(row => row.Id == motion) is not { Off: false } row)
                throw J.Error(id, "unknown motion " + motion);
            if (row.Cue != cue)
                throw J.Error(id, "its motion " + motion + " has another cue");
        }

        string? Given(JsonElement of, string field) => of.GetProperty(field).ValueKind == JsonValueKind.Null ? null : J.Text(of, field);
        var events = new List<SoundEvent>();
        var cues = new Dictionary<string, bool>(StringComparer.Ordinal);
        foreach (JsonElement e in root.GetProperty("events").EnumerateArray())
        {
            J.Keys(e, "event", "id", "sound", "meaning", "motion", "seen", "cue", "on");
            string id = J.Text(e, "id");
            string sound = J.Text(e, "sound");
            if (!KnownSounds.Contains(sound)) throw J.Error(id, "unknown sound " + sound);
            string? cue = Given(e, "cue");
            bool on = e.GetProperty("on").GetBoolean();
            if (cue == null) throw J.Error(id, on ? "it has no cue that could be on" : "it has no cue");
            var one = new SoundEvent(id, sound, J.Text(e, "meaning"), Given(e, "motion"), J.Text(e, "seen"), cue, on);
            if (events.Any(other => other.Id == one.Id)) throw J.Error(one.Id, "repeated event");
            Paired(one.Id, one.Motion, one.Cue);
            if (cues.TryGetValue(one.Cue, out bool had) && had != one.On)
                throw J.Error(one.Id, "its cue is on in one event and off in another");
            cues[one.Cue] = one.On;
            events.Add(one);
        }
        if (events.Count == 0) throw J.Error("events", "empty");

        JsonElement jumbling = root.GetProperty("jumbling");
        J.Keys(jumbling, "jumbling", "motion", "cue");
        var table = new SoundTable
        {
            Version = version,
            Events = events,
            Cues = cues,
            Jumbling = (J.Text(jumbling, "motion"), J.Text(jumbling, "cue")),
            Jobs = J.Strings(root.GetProperty("jobs"), "jobs"),
        };
        Paired("jumbling", table.Jumbling.Motion, table.Jumbling.Cue);
        SoundEvent twist = events.FirstOrDefault(e => e.Id == Turn) ?? throw J.Error(Turn, "missing event");
        cues[table.Jumbling.Cue] = twist.On;
        return table;
    }
}

/// <summary>What one step of a solve brought, all of it at once, or something of the window's own, which has no
/// <paramref name="Number"/>. <paramref name="Place"/> is [-1, 1] from left to right; <paramref name="Cursor"/> is the move
/// history's cursor after the step, so a delayed finish sound is dropped if a later undo takes that step back.</summary>
internal sealed record SoundStep(SolveOpening Of, long? Number, bool Jumbling, IReadOnlyList<string> Events, double Place = 0, int? Cursor = null);

/// <summary>Where the events come from. One source gives a step once and whole.</summary>
internal interface ISoundEvents
{
    event Action<SoundStep>? Happened;
}

/// <summary>What plays a chosen sound clip, cancels pending delayed sounds of undone steps, and hushes active voices.</summary>
internal interface ISoundSink
{
    SoundSetData? Set { get; }
    double MasterGain { set; }
    void Play(SoundPlay play, long? stepTag = null);
    void CancelFromStep(long minStepTag);
    void Hush();
}

/// <summary>The sink when sound output is disabled.</summary>
internal sealed class SilentSink : ISoundSink
{
    public SoundSetData? Set => null;
    public double MasterGain { set { } }
    public void Play(SoundPlay play, long? stepTag = null) { }
    public void CancelFromStep(long minStepTag) { }
    public void Hush() { }
}

/// <summary>What the solver set about sound (<see cref="SoundChoice"/>), over what the table says by itself.</summary>
internal sealed class SoundSettings
{
    private readonly SoundTable _table;
    private readonly SoundChoice _own;

    public SoundSettings(SoundTable table, SoundChoice? own = null) => (_table, _own) = (table, own ?? new SoundChoice());

    public bool Muted { get => _own.Muted; set => _own.Muted = value; }
    public int? Level { get => _own.Level; set => _own.Level = value; }
    public double Gain => Muted ? 0.0 : (Level ?? SoundChoice.Loudest) / (double)SoundChoice.Loudest;
    public bool On(string cue) => _own.Cues.TryGetValue(cue, out bool on) ? on : _table.Cues[cue];
    public void Set(string cue, bool on) => _own.Set(_table.Cues.ContainsKey(cue) ? cue : throw J.Error(cue, "unknown cue"), on);
}

/// <summary>
/// Turns what happened into <see cref="SoundPlay"/>s through <see cref="SoundSet"/> (SOUND.8 to SOUND.13). One step gives at most
/// one immediate sound (its turn or act) and at most one finished sound 450 ms later (or after <c>solve.still</c> for a whole solve),
/// first in the table's order. An undo or jump back cancels any pending delayed sound whose step was taken back.
/// </summary>
internal sealed class Sounds
{
    private static readonly SoundSetData FallbackData = BuildFallbackData();

    private readonly SoundTable _table;
    private readonly ISoundSink _sink;
    private readonly Func<double> _seconds;
    private readonly Func<double>? _random;
    private SolveOpening _of;
    private long _last;
    private long _autoTag;
    private SoundSetData? _setData;
    private SoundSet? _set;
    private bool _wasMuted;
    private bool _wasOpen;
    private SoundWindowMode _wasWindow = SoundWindowMode.Front;

    public Sounds(SoundTable table, ISoundSink sink, Func<double> seconds, Func<double>? random = null)
    {
        (_table, _sink, _seconds, _random, Settings) = (table, sink, seconds, random, new SoundSettings(table, OwnSettings.Sound));
        _wasMuted = Settings.Muted || Settings.Level == 0;
        _sink.MasterGain = Settings.Gain;
    }

    public SoundSettings Settings { get; }
    /// <summary>The solve that the window has open, or null where it does not say.</summary>
    public Func<SolveOpening?> Open { get; set; } = () => null;
    /// <summary>Where the window stands (SOUND.13).</summary>
    public Func<SoundWindowMode> Window { get; set; } = () => SoundWindowMode.Front;
    /// <summary>Seconds of <c>solve.still</c> before a whole solve sounds together with its light (SOUND.10).</summary>
    public double SolveStillSeconds { get; set; } = 1.5;

    public void Sync()
    {
        bool muted = Settings.Muted || Settings.Level == 0;
        if (muted && !_wasMuted)
        {
            _sink.Hush();
            _set?.ForgetPendingReward();
        }
        _wasMuted = muted;
        _sink.MasterGain = Settings.Gain;

        SoundWindowMode mode = Window();
        if (mode != _wasWindow)
        {
            _wasWindow = mode;
            if (_sink is SoundVoices voices) voices.SetWindowMode(mode);
            else if (mode is SoundWindowMode.Minimized or SoundWindowMode.WritingMedia) _sink.Hush();
        }

        bool isOpen = Open() != null;
        if (_wasOpen && !isOpen)
        {
            _sink.Hush();
            _set?.ForgetPendingReward();
        }
        _wasOpen = isOpen;
    }

    public void Take(SoundStep step)
    {
        Sync();
        if (Open() is { } open && !step.Of.Continues(open)) return;
        if (!step.Of.Continues(_of))
        {
            if (_of.Session != null)
            {
                _sink.CancelFromStep(long.MinValue);
                _set?.ForgetPendingReward();
            }
            _of = step.Of;
        }
        if (step.Number is { } number)
        {
            if (number <= _last) return;
            _last = number;
        }

        if (step.Events.Contains(SoundTable.Back) || step.Events.Contains(SoundTable.Jumped))
        {
            _sink.CancelFromStep(step.Cursor is int cur ? cur + 1L : long.MinValue);
            _set?.ForgetPendingReward();
        }

        if (Settings.Muted || Settings.Level == 0) return;
        SoundWindowMode mode = Window();
        if (mode == SoundWindowMode.WritingMedia) return;

        SoundEvent? immediate = null;
        SoundEvent? finished = null;
        foreach (SoundEvent e in _table.Events)
        {
            if (!step.Events.Contains(e.Id)) continue;
            string cue = _table.CueOf(e, step.Jumbling);
            if (!Settings.On(cue)) continue;
            if (!SoundVoices.AllowsInWindow(e.Sound, mode)) continue;
            if (SoundTable.IsFinished(e.Id)) finished ??= e;
            else immediate ??= e;
        }

        if (immediate == null && finished == null) return;
        SoundSet? set = EnsureSet();
        if (set == null) return;
        var options = new SoundOptions(Place: step.Place);

        if (immediate != null)
        {
            SoundPlay? play = SoundTable.IsCommit(immediate.Id)
                ? set.ChooseCommit(immediate.Sound, options)
                : set.Choose(immediate.Sound, options);
            if (play != null) _sink.Play(play);
        }

        if (finished != null)
        {
            double extra = finished.Id == SoundTable.Solved ? Math.Max(0.0, SolveStillSeconds) : SoundSet.FinishDelaySeconds;
            SoundPlay? finPlay = set.Choose(finished.Sound, options with { Delay = options.Delay + extra });
            if (finPlay != null)
            {
                long tag = step.Cursor ?? step.Number ?? ++_autoTag;
                _sink.Play(finPlay, stepTag: tag);
            }
        }
    }

    /// <summary>A replay of a stretch plays its turns at the speed at which it is shown, at half level (SOUND.12).</summary>
    public void ReplayTurn(SolveOpening of, bool jumbling = false, double place = 0)
    {
        Sync();
        if (Open() is { } open && !of.Continues(open)) return;
        if (Settings.Muted || Settings.Level == 0) return;
        string cue = jumbling ? _table.Jumbling.Cue : SoundTable.TwistCue;
        if (!Settings.On(cue)) return;
        if (!SoundVoices.AllowsInWindow("turn", Window())) return;
        SoundSet? set = EnsureSet();
        if (set?.ChooseReplayTurn(new SoundOptions(Place: place)) is { } play)
            _sink.Play(play);
    }

    private SoundSet? EnsureSet()
    {
        SoundSetData target = _sink.Set ?? FallbackData;
        if (_set == null || !ReferenceEquals(_setData, target))
        {
            if (_setData != null) _sink.Hush();
            _setData = target;
            _set = new SoundSet(target, _seconds, _random);
        }
        return _set;
    }

    private static SoundSetData BuildFallbackData()
    {
        string sha = new('0', 64);
        string entries = string.Join(",", SoundTable.KnownSounds.Select(name =>
            $"\"{name}\":{{\"variants\":2,\"files\":[{{\"file\":\"sounds/{name}-0.ogg\",\"sha256\":\"{sha}\",\"ms\":250}},{{\"file\":\"sounds/{name}-1.ogg\",\"sha256\":\"{sha}\",\"ms\":250}}]}}"));
        return SoundSetData.Read($"{{\"format\":\"magic600-style-sounds\",\"version\":1,\"style\":\"fallback\",\"sounds\":{{{entries}}},\"lines\":{{\"turn\":[0,1]}}}}");
    }
}

/// <summary>
/// Translates the open solve's <see cref="SolveEvents"/> stream into <see cref="SoundStep"/>s (SOUND.8 to SOUND.12).
/// </summary>
internal sealed class ReceiptSounds : ISoundEvents, IDisposable
{
    /// <summary>Every event of <see cref="SoundTable"/> that <see cref="SolveEvents"/> brings.</summary>
    public static readonly IReadOnlyList<string> Known = new[]
    {
        SoundTable.Solved, SoundTable.Colours, SoundTable.Orbit, SoundTable.Block, SoundTable.Placed,
        SoundTable.Turn, SoundTable.Committed, SoundTable.Back, SoundTable.Redone,
        SoundTable.Jumped, SoundTable.JumpedForward, SoundTable.Job, SoundTable.Fault,
        SoundTable.Locked, SoundTable.Released, SoundTable.Next, SoundTable.Strip,
        SoundTable.Shown, SoundTable.Gone, SoundTable.Refused,
    };

    private readonly SolveEvents _events;
    private readonly SoundTable _table;
    private readonly Func<bool> _jumbling;
    private readonly Func<double>? _place;
    private SolveOpening _opening;

    public ReceiptSounds(SolveEvents events, SoundTable table, Func<bool> jumbling, Func<double>? place = null)
    {
        (_events, _table, _jumbling, _place) = (events, table, jumbling, place);
        _events.Happened += Take;
    }

    public event Action<SoundStep>? Happened;

    public void Dispose() => _events.Happened -= Take;

    private void Take(IReadOnlyList<SolveEvent> told)
    {
        if (told.Count == 0) return;
        CommandReceipt? receipt = told[0].Receipt;
        if (receipt != null)
        {
            _opening = new SolveOpening(receipt.Session, receipt.Epoch, null);
            if (receipt.Opens || receipt.Source == "playback" || (receipt.Source == "session" && !told[0].Settled)) return;
        }
        else if (told[0].Of is { } moment)
        {
            _opening = new SolveOpening(moment.Session, moment.Epoch.ToString(System.Globalization.CultureInfo.InvariantCulture), moment.Opening);
        }

        var ids = new List<string>(told.Count);
        foreach (SolveEvent ev in told)
        {
            if (OfEvent(ev, _table) is { } id && !ids.Contains(id))
                ids.Add(id);
        }
        if (ids.Count == 0) return;
        Safe.Raise(Happened, new SoundStep(_opening, receipt?.Sequence, _jumbling(), ids, Place: _place?.Invoke() ?? 0.0, Cursor: receipt?.Moves.Cursor));
    }

    internal static string? Of(CommandReceipt receipt, SoundTable table)
    {
        if (receipt.Opens || receipt.Source is "session" or "playback") return null;
        bool isJob = receipt.Job != null;
        foreach (SolveKind kind in SolveEvents.Of(receipt))
        {
            string? mapped = kind switch
            {
                SolveKind.JobDone => IsProgramFault(receipt.Code) ? SoundTable.Fault : table.Jobs.Contains(receipt.Row) ? SoundTable.Job : null,
                SolveKind.LockSet => SoundTable.Locked,
                SolveKind.LockReleased => SoundTable.Released,
                SolveKind.NextActivated => SoundTable.Next,
                SolveKind.StripChanged => SoundTable.Strip,
                SolveKind.Jumped => IsForwardJump(receipt) ? SoundTable.JumpedForward : SoundTable.Jumped,
                SolveKind.TurnedBack => SoundTable.Back,
                SolveKind.Redone => SoundTable.Redone,
                SolveKind.Committed => IsOperationCommit(receipt) ? SoundTable.Committed : SoundTable.Turn,
                SolveKind.Refused when !isJob => SoundTable.Refused,
                _ => null,
            };
            if (mapped != null) return mapped;
        }
        return null;
    }

    private static string? OfEvent(SolveEvent ev, SoundTable table) => ev.Kind switch
    {
        SolveKind.Solved => SoundTable.Solved,
        SolveKind.ColoursRestored => SoundTable.Colours,
        SolveKind.OrbitFinished => SoundTable.Orbit,
        SolveKind.BlockJoined => SoundTable.Block,
        SolveKind.PiecePlaced => SoundTable.Placed,
        SolveKind.JobDone => IsProgramFault(ev.Receipt?.Code) ? SoundTable.Fault
            : table.Jobs.Contains(ev.Receipt?.Row ?? ev.Job?.Row ?? "") ? SoundTable.Job : null,
        SolveKind.LockSet => SoundTable.Locked,
        SolveKind.LockReleased => SoundTable.Released,
        SolveKind.NextActivated => SoundTable.Next,
        SolveKind.StripChanged => SoundTable.Strip,
        SolveKind.Jumped => IsForwardJump(ev.Receipt) ? SoundTable.JumpedForward : SoundTable.Jumped,
        SolveKind.TurnedBack => SoundTable.Back,
        SolveKind.Redone => SoundTable.Redone,
        SolveKind.Committed => IsOperationCommit(ev.Receipt) ? SoundTable.Committed : SoundTable.Turn,
        SolveKind.PreviewShown => SoundTable.Shown,
        SolveKind.PreviewDropped or SolveKind.PreviewStale => SoundTable.Gone,
        SolveKind.Refused when ev.Receipt?.Job == null => SoundTable.Refused,
        _ => null,
    };

    private static bool IsOperationCommit(CommandReceipt? receipt) =>
        receipt != null && (
            receipt.Row is "operation.execute" or "operation.commit" or "operation.preview.commit" or "jumble.word.commit" or "file.log.import"
            || receipt.Preview != null
            || receipt.Letters.Count > 1);

    private static bool IsForwardJump(CommandReceipt? receipt) =>
        receipt != null && (
            receipt.Way == HistoryWay.Redo
            || (receipt.Way == null && receipt.Moves.CursorBefore is int before && receipt.Moves.Cursor > before));

    private static bool IsProgramFault(string? code) =>
        !string.IsNullOrEmpty(code) && (
            code == "KN7:resource_limit.runtime_lost"
            || code.Contains(":internal", StringComparison.OrdinalIgnoreCase));
}

/// <summary>
/// Watches live jobs and scripts and emits <see cref="SoundTable.Running"/> once when an eligible job or script still runs
/// 400 ms after its start (SOUND.8, SOUND.11). Checks and searches never sound.
/// </summary>
internal sealed class JobRunSounds
{
    public const double RunAfterSeconds = 0.4;
    private readonly SoundTable _table;
    private readonly Dictionary<(string Owner, ulong Job), (double StartedAt, bool Fired)> _live = new();

    public JobRunSounds(SoundTable table) => _table = table;

    public void Clear() => _live.Clear();

    public IReadOnlyList<string> Step(IReadOnlyList<SessionJob> live, double now)
    {
        if (live.Count == 0)
        {
            if (_live.Count > 0) _live.Clear();
            return Array.Empty<string>();
        }

        if (_live.Count > 0)
        {
            foreach (var key in _live.Keys.ToArray())
            {
                if (!live.Any(j => j.Running && (j.Owner, j.Job) == key))
                    _live.Remove(key);
            }
        }

        List<string>? fired = null;
        for (int i = 0; i < live.Count; i++)
        {
            SessionJob job = live[i];
            if (!job.Running || job.Row is not { Length: > 0 } row || !IsEligible(row)) continue;
            var key = (job.Owner, job.Job);
            if (!_live.TryGetValue(key, out var state))
            {
                _live[key] = (now, false);
            }
            else if (!state.Fired && now - state.StartedAt >= RunAfterSeconds - 1e-9)
            {
                _live[key] = (state.StartedAt, true);
                (fired ??= new List<string>(1)).Add(SoundTable.Running);
            }
        }
        return fired ?? (IReadOnlyList<string>)Array.Empty<string>();
    }

    private bool IsEligible(string row) =>
        _table.Jobs.Contains(row) || row.StartsWith("tool.", StringComparison.Ordinal);
}
