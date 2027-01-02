#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// One sound file listed in styles/<id>/sounds.json (SOUND.1).
public sealed record SoundClip(string File, string Sha256, int Ms, double? Peak);

// One sound of the 22: how many variants it has and their clips.
public sealed record SoundEntry(string Name, int Variants, IReadOnlyList<SoundClip> Files);

// Options of one call (SOUND.5): place from left to right in [-1, 1] (times 0.7), softer in [0, 1], pitch and delay in seconds.
public sealed record SoundOptions(double Place = 0, double Softer = 0, double Pitch = 1, double Delay = 0);

// Tail fade on the previous turn when a new turn begins (SOUND.5).
public sealed record TailFade(double FromSeconds, double TauSeconds);

// One chosen sound ready for a player: variant, file, length, level, pitch, pan, delay, and optional tail fade on the previous turn.
public sealed record SoundPlay(
    string Name,
    int Variant,
    string File,
    int Ms,
    double Level,
    double Pitch,
    double Pan,
    double Delay,
    TailFade? CutsPrevious = null);

// The parsed contents of styles/<id>/sounds.json (SOUND.1). Taken whole or refused whole; no Godot and no file access.
public sealed class SoundSetData
{
    public const string FormatId = "magic600-style-sounds";
    public const int FormatVersion = 1;

    public string Style { get; private init; } = "";
    public IReadOnlyDictionary<string, SoundEntry> Sounds { get; private init; } = new Dictionary<string, SoundEntry>(StringComparer.Ordinal);
    public IReadOnlyDictionary<string, IReadOnlyList<int>> Lines { get; private init; } = new Dictionary<string, IReadOnlyList<int>>(StringComparer.Ordinal);

    public static SoundSetData Read(string text)
    {
        if (string.IsNullOrWhiteSpace(text)) throw No("it is empty");
        JsonDocument document;
        try { document = JsonDocument.Parse(text); }
        catch (JsonException error) { throw No($"it is broken at line {(error.LineNumber ?? 0) + 1}"); }

        using (document)
        {
            Dictionary<string, JsonElement> root = Map(document.RootElement, "sounds.json");
            Only(root, "sounds.json", "format", "version", "style", "sounds", "lines");
            string format = Text(root, "format", "sounds.json");
            if (format != FormatId) throw No($"its format is {format} and not {FormatId}");
            int version = Whole(Need(root, "version", "sounds.json"), "its version", 1, int.MaxValue);
            if (version != FormatVersion) throw No($"it is of version {version}, and this program reads version {FormatVersion}");
            string style = Text(root, "style", "sounds.json");

            Dictionary<string, JsonElement> rawSounds = Map(Need(root, "sounds", "sounds.json"), "sounds");
            var sounds = new Dictionary<string, SoundEntry>(StringComparer.Ordinal);
            foreach (var (name, value) in rawSounds)
            {
                if (name.Length == 0) throw No("a sound has an empty name");
                Dictionary<string, JsonElement> entry = Map(value, name);
                Only(entry, name, "variants", "files");
                int variants = Whole(Need(entry, "variants", name), name + ", variants", 1, int.MaxValue);
                JsonElement rawFiles = Need(entry, "files", name);
                if (rawFiles.ValueKind != JsonValueKind.Array) throw No(name + ", files, is no list");
                if (rawFiles.GetArrayLength() != variants) throw No($"{name} has {rawFiles.GetArrayLength()} files, and {variants} variants");

                var clips = new List<SoundClip>(variants);
                int index = 0;
                foreach (JsonElement rawClip in rawFiles.EnumerateArray())
                {
                    string label = $"{name}[{index++}]";
                    Dictionary<string, JsonElement> clip = Map(rawClip, label);
                    Only(clip, label, "file", "sha256", "ms", "peak");
                    string file = Text(clip, "file", label);
                    string sha256 = Text(clip, "sha256", label);
                    int ms = Whole(Need(clip, "ms", label), label + ", ms", 0, int.MaxValue);
                    double? peak = null;
                    if (clip.TryGetValue("peak", out JsonElement rawPeak))
                    {
                        if (rawPeak.ValueKind != JsonValueKind.Number || !rawPeak.TryGetDouble(out double valuePeak) || !double.IsFinite(valuePeak) || valuePeak < 0)
                            throw No(label + ", peak, is no non-negative number");
                        peak = valuePeak;
                    }
                    clips.Add(new SoundClip(file, sha256, ms, peak));
                }
                sounds[name] = new SoundEntry(name, variants, clips.AsReadOnly());
            }

            Dictionary<string, JsonElement> rawLines = Map(Need(root, "lines", "sounds.json"), "lines");
            var lines = new Dictionary<string, IReadOnlyList<int>>(StringComparer.Ordinal);
            foreach (var (name, value) in rawLines)
            {
                if (!sounds.TryGetValue(name, out SoundEntry? entry)) throw No($"line names {name}, which is not in sounds");
                if (value.ValueKind != JsonValueKind.Array || value.GetArrayLength() == 0) throw No($"line for {name} is empty or no list");
                var seq = new List<int>(value.GetArrayLength());
                int at = 0;
                foreach (JsonElement item in value.EnumerateArray())
                    seq.Add(Whole(item, $"line {name}[{at++}]", 0, entry.Variants - 1));
                lines[name] = seq.AsReadOnly();
            }

            return new SoundSetData { Style = style, Sounds = sounds, Lines = lines };
        }
    }

    private static FormatException No(string why) => new(why);

    private static Dictionary<string, JsonElement> Map(JsonElement value, string name)
    {
        if (value.ValueKind != JsonValueKind.Object) throw No($"{name} is no object");
        var map = new Dictionary<string, JsonElement>(StringComparer.Ordinal);
        foreach (JsonProperty one in value.EnumerateObject())
            if (!map.TryAdd(one.Name, one.Value)) throw No($"{one.Name} is repeated in {name}");
        return map;
    }

    private static void Only(Dictionary<string, JsonElement> map, string name, params string[] keys)
    {
        foreach (string key in map.Keys)
            if (!keys.Contains(key)) throw No($"{name} has no {key}, but {string.Join(", ", keys)}");
    }

    private static JsonElement Need(Dictionary<string, JsonElement> map, string key, string name) =>
        map.TryGetValue(key, out JsonElement value) ? value : throw No($"{name} does not say its {key}");

    private static string Text(Dictionary<string, JsonElement> map, string key, string name) =>
        Need(map, key, name) is { ValueKind: JsonValueKind.String } value && value.GetString() is { Length: > 0 } text
            ? text
            : throw No($"{name}, {key}, is no text");

    private static int Whole(JsonElement value, string name, int least, int most) =>
        value.ValueKind == JsonValueKind.Number && value.TryGetInt32(out int number) && number >= least && number <= most
            ? number
            : throw No(most == int.MaxValue ? $"{name} is no whole number from {least}" : $"{name} is no whole number from {least} to {most}");
}

// Chooses which file is played and at what level, pitch, pan and delay (SOUND.3 to .5, .10, .12).
// No Godot and no file access: clock and random source are given to it so tests can decide what comes.
public sealed class SoundSet
{
    public const double LineRestSeconds = 4.0;
    public const double FrequentWindowSeconds = 2.5;
    public const double FrequentDecay = 0.88;
    public const double FrequentFloor = 0.3;
    public const double PitchWander = 0.004;
    public const double TurnFadeFrom = 0.02;
    public const double TurnFadeTau = 0.07;
    public const double PanScale = 0.7;
    public const double FinishDelaySeconds = 0.45;
    public const double RewardGapSeconds = 3.0;
    public const double MaxCommitsPerSecond = 25.0;
    public const double MinCommitIntervalSeconds = 1.0 / MaxCommitsPerSecond;
    public const double ReplaySofter = 0.5;

    public static readonly IReadOnlySet<string> Frequent = new HashSet<string>(StringComparer.Ordinal)
        { "take", "turn", "stop", "settle", "grow" };

    private readonly Func<double> _seconds;
    private readonly Func<double> _random;
    private readonly Dictionary<string, (int Index, double Last)> _lineState = new(StringComparer.Ordinal);
    private readonly Dictionary<string, int> _lastVariant = new(StringComparer.Ordinal);
    private readonly Queue<double> _frequentTimes = new();
    private int? _lastPreview;
    private bool _hasTurned;
    private double? _lastRewardStart;
    private double? _lastRewardEnd;
    private double? _lastCommit;

    public SoundSet(SoundSetData data, Func<double> seconds, Func<double>? random = null)
    {
        ArgumentNullException.ThrowIfNull(data);
        ArgumentNullException.ThrowIfNull(seconds);
        Data = data;
        _seconds = seconds;
        _random = random ?? Random.Shared.NextDouble;
    }

    public SoundSetData Data { get; }

    // Loudness multiplier for the five frequent sounds (SOUND.5): max(.3, .88^n).
    public static double FrequentLevel(int recentCount) =>
        Math.Max(FrequentFloor, Math.Pow(FrequentDecay, Math.Max(0, recentCount)));

    // Gain of the previous turn's tail at elapsedSeconds after a new turn starts (SOUND.5).
    public static double TurnTailGain(double elapsedSeconds) =>
        elapsedSeconds <= TurnFadeFrom ? 1.0 : Math.Exp(-(elapsedSeconds - TurnFadeFrom) / TurnFadeTau);

    // Clears reward spacing when a pending reward was hushed or its step was taken back before sounding.
    public void ForgetPendingReward() => (_lastRewardStart, _lastRewardEnd) = (null, null);

    // Chooses one sound by name (SOUND.3 to .5, plus SOUND.10 reward spacing).
    // Returns null if this style has no file for that name (SOUND.16).
    public SoundPlay? Choose(string name, SoundOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(name);
        if (!Data.Sounds.TryGetValue(name, out SoundEntry? entry)) return null;

        SoundOptions opt = options ?? new SoundOptions();
        if (!double.IsFinite(opt.Pitch) || opt.Pitch <= 0) throw new ArgumentOutOfRangeException(nameof(options), "pitch must be positive");
        if (!double.IsFinite(opt.Delay) || opt.Delay < 0) throw new ArgumentOutOfRangeException(nameof(options), "delay must be non-negative");

        double now = _seconds();
        int variant = PickVariant(name, entry.Variants, now);
        if (name == "preview") _lastPreview = variant;
        // A commit closes what the preview left open, and a drop lets it go: the next commit has no preview to follow.
        else if (name is "commit" or "drop") _lastPreview = null;

        double level = 1.0 - Math.Clamp(opt.Softer, 0.0, 1.0);
        double pitch = opt.Pitch;
        if (Frequent.Contains(name))
        {
            while (_frequentTimes.Count > 0 && now - _frequentTimes.Peek() > FrequentWindowSeconds)
                _frequentTimes.Dequeue();
            level *= FrequentLevel(_frequentTimes.Count);
            _frequentTimes.Enqueue(now);

            double u = UnitRandom();
            pitch *= 1.0 + (2.0 * u - 1.0) * PitchWander;
        }

        double pan = Math.Clamp(opt.Place, -1.0, 1.0) * PanScale;
        double delay = opt.Delay;
        SoundClip clip = entry.Files[variant];

        if (name == "reward")
        {
            double scheduled = now + delay;
            if (_lastRewardStart is { } prevStart && _lastRewardEnd is { } prevEnd &&
                scheduled - prevStart <= RewardGapSeconds && scheduled < prevEnd)
            {
                scheduled = prevEnd;
                delay = scheduled - now;
            }
            _lastRewardStart = scheduled;
            _lastRewardEnd = scheduled + clip.Ms / 1000.0;
        }

        TailFade? cuts = null;
        if (name == "turn")
        {
            if (_hasTurned) cuts = new TailFade(TurnFadeFrom, TurnFadeTau);
            _hasTurned = true;
        }

        return new SoundPlay(name, variant, clip.File, clip.Ms, level, pitch, pan, delay, cuts);
    }

    // Chooses a commit sound with SOUND.12 thinning: more than 25 a second are thinned to 25,
    // and the line goes on by one only for each sound that is heard.
    public SoundPlay? ChooseCommit(string name, SoundOptions? options = null)
    {
        double now = _seconds();
        if (_lastCommit is { } last && now - last < MinCommitIntervalSeconds - 1e-9) return null;
        SoundPlay? play = Choose(name, options);
        if (play != null) _lastCommit = now;
        return play;
    }

    // A replay of a stretch plays its turns at half level (SOUND.12), thinned to 25/s.
    public SoundPlay? ChooseReplayTurn(SoundOptions? options = null)
    {
        SoundOptions opt = options ?? new SoundOptions();
        double gain = (1.0 - Math.Clamp(opt.Softer, 0.0, 1.0)) * (1.0 - ReplaySofter);
        return ChooseCommit("turn", opt with { Softer = 1.0 - gain });
    }

    // One step gives its turn sound at once; what it finished follows 450 ms later (or after solveStill for a whole solve),
    // and of several finished things only the first in the table's order (SOUND.10).
    public IReadOnlyList<SoundPlay> ChooseStep(
        string? turnSound,
        IReadOnlyList<string> finishedSoundsInOrder,
        SoundOptions? options = null,
        double? solveStillSeconds = null,
        bool isWholeSolve = false)
    {
        ArgumentNullException.ThrowIfNull(finishedSoundsInOrder);
        SoundOptions opt = options ?? new SoundOptions();
        var plays = new List<SoundPlay>(2);

        if (turnSound != null && ChooseCommit(turnSound, opt) is { } turnPlay)
            plays.Add(turnPlay);

        if (finishedSoundsInOrder.Count > 0)
        {
            double extra = isWholeSolve && solveStillSeconds is { } still ? Math.Max(0.0, still) : FinishDelaySeconds;
            if (Choose(finishedSoundsInOrder[0], opt with { Delay = opt.Delay + extra }) is { } finPlay)
                plays.Add(finPlay);
        }

        return plays;
    }

    private int PickVariant(string name, int variants, double now)
    {
        if (Data.Lines.TryGetValue(name, out IReadOnlyList<int>? line))
        {
            int index = 0;
            if (_lineState.TryGetValue(name, out var state) && now - state.Last <= LineRestSeconds)
                index = state.Index;
            int chosen = line[index];
            _lineState[name] = ((index + 1) % line.Count, now);
            return chosen;
        }

        if (name == "commit" && _lastPreview is { } previewVariant)
        {
            int paired = previewVariant % variants;
            _lastVariant[name] = paired;
            return paired;
        }

        if (variants == 1)
        {
            _lastVariant[name] = 0;
            return 0;
        }

        int pick;
        if (_lastVariant.TryGetValue(name, out int previous))
        {
            pick = NextIndex(variants - 1);
            if (pick >= previous) pick++;
        }
        else
        {
            pick = NextIndex(variants);
        }

        _lastVariant[name] = pick;
        return pick;
    }

    private double UnitRandom() => Math.Clamp(_random(), 0.0, 1.0);

    private int NextIndex(int count)
    {
        int index = (int)Math.Floor(UnitRandom() * count);
        return index >= count ? count - 1 : index;
    }
}
