using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// The reader of one play, styles/<id>/scenes/<name>.json (docs/progress/1.0/k2-style-format.md, section 4). Like a style's file it is taken whole or
// refused whole, with one clause that says why. tools/design/check_plays.py refuses the same without a build; who changes a rule changes both.

public sealed record PlayPlace(string Part, string Point);
// Several things of one cue begin one after the other, Step milliseconds apart; from the Cap-th on they begin together.
public sealed record PlaySpread(int Step, string Order, int? Cap);
// The move runs Count times, Step milliseconds apart.
public sealed record PlayRepeat(int Count, int Step);
// What an event starts in a style: a play by its path, or one move on one part.
public sealed record StylePlay(string? Scene, PlayCue? One);

public sealed class PlayFile
{
    // How long a play, particles, a reward and the change into the showing scene may last, in milliseconds, and how many cues a play may have.
    public const int Longest = 1400, Particles = 900, Reward = 2400, OrbitInFull = 5000, Stage = 1900, Counter = 300, MostCues = 40;
    public static readonly IReadOnlyList<string> Orders = Array.AsReadOnly(new[] { "left", "right", "in", "out", "stalk-to-tip", "order" });
    private static readonly IReadOnlyList<SolveKind> Previews = Array.AsReadOnly(new[] { SolveKind.PreviewShown, SolveKind.PreviewDropped, SolveKind.PreviewStale });
    public static readonly IReadOnlyList<SolveKind> Moments = Array.AsReadOnly(new[] { SolveKind.PiecePlaced, SolveKind.BlockJoined, SolveKind.OrbitFinished, SolveKind.ColoursRestored, SolveKind.Solved });

    // For solving, for showing, and with reduced motion: then the last picture of the calm one stands at once, without particles.
    public Play Calm { get; private init; } = Play.None;
    public Play Full { get; private init; } = Play.None;
    public Play Still { get; private init; } = Play.None;
    public Play Of(bool showing, bool reduced) => reduced ? Still : showing ? Full : Calm;

    // name: the path under styles/, whose last part says which limits hold. plain has the names of the parts and the moves.
    public static PlayFile Read(string name, string text, StyleFile plain)
    {
        if (text.Trim().Length == 0) throw No("it is empty");
        JsonDocument document; try { document = JsonDocument.Parse(text); } catch (JsonException error) { throw No($"it is broken at line {(error.LineNumber ?? 0) + 1}"); }
        using (document)
        {
            Dictionary<string, JsonElement> root = Map(document.RootElement, "the play");
            if (Text(root, "format", "the play") is var format && format != "magic600-style-play") throw No($"its format is {format} and not magic600-style-play");
            if (Whole(Need(root, "version", "the play"), "its version", 1, int.MaxValue) is var version && version != 1) throw No($"it is of version {version}, and this program reads version 1");
            Only(root, "the play", "format", "version", "after", "calm", "full");
            string scene = Regex.Match(name, @"([^/]+)\.json\z").Groups[1].Value; string? after = null;
            if (root.ContainsKey("after")) { after = Text(root, "after", "the play"); if (!plain.Moves.ContainsKey(after)) throw No("there is no move " + after); }
            Play Way(string way)
            {
                if (Need(root, way, "the play") is var list && list.ValueKind != JsonValueKind.Array) throw No(way + " is no list of cues"); if (list.GetArrayLength() > MostCues) throw No($"{way} has {list.GetArrayLength()} cues, and {MostCues} are the most");
                return new Play(name, list.EnumerateArray().Select((one, at) => Cue(one, $"cue {at + 1} of {way}", scene, way == "full", plain)).ToArray()) { After = after };
            }
            Play calm = Way("calm"), full = Way("full");
            return new PlayFile { Calm = calm, Full = full, Still = calm with { Cues = calm.Cues.Where(cue => !cue.Burst).Select(cue => cue with { At = 0, Ms = 0, Spread = null, Repeat = null }).ToArray() } };
        }
    }

    private static PlayCue Cue(JsonElement value, string name, string scene, bool full, StyleFile plain)
    {
        Dictionary<string, JsonElement> says = Map(value, name); Only(says, name, "at", "part", "point", "move", "ms", "for", "step", "to", "spread", "repeat", "burst");
        string move = Text(says, "move", name); if (!plain.Moves.ContainsKey(move)) throw No($"{name} names the move {move}, which there is not");
        int at = Whole(Need(says, "at", name), name + ", at", 0, 5000), ms = Whole(Need(says, "ms", name), name + ", ms", 0, 5000);
        // The one number that moves (S7.6): in a commit a counter turns its picture from the old number to the new one.
        bool counts = scene == "commit" && move == PlayPoints.Turns && says.TryGetValue("part", out JsonElement counter) && counter.ValueKind == JsonValueKind.String && PlayPoints.Counters.Contains(counter.GetString()!) && !says.Keys.Any(key => key is "to" or "spread" or "repeat" or "burst");
        PlayPlace place = Place(says, name, plain, counts: counts); if (counts && ms > Counter) throw No($"{name} turns a counter for {ms}, and {Counter} is the longest");
        if (Need(says, "for", name) is var events && events.ValueKind != JsonValueKind.Array) throw No(name + ", for, is no list of events");
        SolveKind[] kinds = events.EnumerateArray().Select(one => one.ValueKind == JsonValueKind.String && Enum.GetNames<SolveKind>().Contains(one.GetString()) ? Enum.Parse<SolveKind>(one.GetString()!) : throw No($"{name} is for {one}, which is no event")).ToArray();
        bool burst = says.TryGetValue("burst", out JsonElement said) && (said.ValueKind is JsonValueKind.True or JsonValueKind.False ? said.GetBoolean() : throw No(name + ", burst, is true or false"));
        int step = says.TryGetValue("step", out said) ? Whole(said, name + ", step", 1, 2) : 1; if (says.ContainsKey("step") && scene != "reward-solve") throw No($"{name} has a step, and only the end of a solve has two");
        PlayPlace? to = says.TryGetValue("to", out said) ? Place(Map(said, name + ", to"), name + ", to", plain, true) : null; PlaySpread? spread = null; PlayRepeat? repeat = null;
        if (says.TryGetValue("spread", out said))
        {
            Dictionary<string, JsonElement> of = Map(said, name + ", spread"); Only(of, name + ", spread", "step", "order", "cap");
            spread = new PlaySpread(Whole(Need(of, "step", name + ", spread"), name + ", spread", 0, 5000), Text(of, "order", name + ", spread"), of.TryGetValue("cap", out JsonElement cap) ? Whole(cap, name + ", spread", 1, 1000) : null);
            if (!Orders.Contains(spread.Order)) throw No($"{name} has the order {spread.Order}, and there are {string.Join(", ", Orders)}"); if (spread.Cap is { } last && (last - 1) * spread.Step >= Math.Max(ms, 1)) throw No($"the last of {last} in {name} begins after its end");
        }
        if (says.TryGetValue("repeat", out said))
        {
            Dictionary<string, JsonElement> of = Map(said, name + ", repeat"); Only(of, name + ", repeat", "count", "step"); int count = Whole(Need(of, "count", name + ", repeat"), name + ", repeat", 2, 1000);
            repeat = new PlayRepeat(count, of.TryGetValue("step", out JsonElement apart) ? Whole(apart, name + ", repeat", 0, 5000) : ms / count); if ((count - 1) * repeat.Step >= Math.Max(ms, 1)) throw No($"the last of {count} times in {name} begins after its end");
            if (spread != null) throw No($"{name} has a spread and a repeat");
        }
        if (scene == "stage" && move != "room.change") throw No($"{name} names {move}, and the change into the showing scene is a change of room");
        // The puzzle grows and goes back in the core, which has its own time.
        bool core = move == "part.grow" && place.Part is Parts.Global or Parts.Local && place.Point == "piece";
        int most = scene == "stage" ? Stage : scene.StartsWith("reward-", StringComparison.Ordinal) ? core || scene == "reward-orbit" && full ? OrbitInFull : Reward : burst ? Particles : Longest;
        if (at + ms > most) throw No($"{name} ends at {at + ms}, and {most} is the latest");
        return new PlayCue(at, place.Part, place.Point, move, ms) { For = kinds, Step = step, To = to, Spread = spread, Repeat = repeat, Burst = burst };
    }

    private static PlayPlace Place(Dictionary<string, JsonElement> says, string name, StyleFile plain, bool alone = false, bool counts = false)
    {
        if (alone) Only(says, name, "part", "point"); var at = new PlayPlace(Text(says, "part", name), Text(says, "point", name)); Know(at, name, plain.Words!.Kin.ContainsKey, counts); return at;
    }

    // A part that there is, a point of it, and nothing that is a word or a number: those are right from the first frame and never move.
    internal static void Know(PlayPlace at, string name, Func<string, bool> part, bool counts = false)
    {
        if (at.Part != PlayPoints.StagePart && !part(at.Part)) throw No($"{name} names the part {at.Part}, which there is not"); if (!PlayPoints.Has(at.Part, at.Point)) throw No($"{name} names the point {at.Point}, which {at.Part} has not");
        if (!counts && PlayPoints.IsText(at.Part, at.Point)) throw No($"{name} moves {at.Part}.{at.Point}, which is a word or a number");
    }

    // Which play an event may start. A preview is no act, so it has no play; only what was earned has a reward's time; and the change into the showing scene is no play.
    internal static string Starts(SolveKind kind, string path)
    {
        if (!Regex.IsMatch(path, @"\Ascenes/[a-z0-9_-]+\.json\z")) throw No($"the play of {kind} is {path} and not scenes/<name>.json"); if (Previews.Contains(kind)) throw No($"{kind} starts the play {path}, and a preview starts none");
        if (path == "scenes/stage.json" || path.StartsWith("scenes/reward-", StringComparison.Ordinal) && !Moments.Contains(kind)) throw No($"{path} is no play for {kind}"); return path;
    }

    // ----- JSON -----

    private static FormatException No(string why) => StyleFile.No(why);
    private static Dictionary<string, JsonElement> Map(JsonElement value, string name)
    {
        if (value.ValueKind != JsonValueKind.Object) throw No($"{name} is no list of names and values"); var map = new Dictionary<string, JsonElement>(StringComparer.Ordinal);
        foreach (JsonProperty one in value.EnumerateObject()) if (!map.TryAdd(one.Name, one.Value)) throw No($"{one.Name} is repeated in {name}");
        return map;
    }
    private static void Only(Dictionary<string, JsonElement> map, string name, params string[] keys) { foreach (string key in map.Keys) if (!keys.Contains(key)) throw No($"{name} has no {key}, but {string.Join(", ", keys)}"); }
    private static JsonElement Need(Dictionary<string, JsonElement> map, string key, string name) => map.TryGetValue(key, out JsonElement value) ? value : throw No($"{name} does not say its {key}");
    private static string Text(Dictionary<string, JsonElement> map, string key, string name) => Need(map, key, name) is { ValueKind: JsonValueKind.String } value && value.GetString() is { Length: > 0 } text ? text : throw No($"{name}, {key}, is no text");
    private static int Whole(JsonElement value, string name, int least, int most) => value.ValueKind == JsonValueKind.Number && value.TryGetInt32(out int number) && number >= least && number <= most ? number : throw No(most == int.MaxValue ? $"{name} is no whole number" : $"{name} is no whole number from {least} to {most}");
}

// The named points by which a play finds its place (S7.2). Those of the parts stand in Parts.All; here are those of the details, as in
// docs/progress/1.0/k2-style-parts.json, and those that the plays brought.
public static class PlayPoints
{
    // Who marks the changed places of a window without movements (Player.ChangedPart). No scene names it.
    public const string Changed = "window.changed";
    // The whole window in the change into the showing scene. It is no part, and no style has a form for it.
    public const string StagePart = "stage";
    private static readonly IReadOnlyDictionary<string, string[]> More = new Dictionary<string, string[]>(StringComparer.Ordinal)
    {
        // "edge" is the edge of the view that the move comes from.
        [Parts.Global] = new[] { "edge" }, [Parts.Local] = new[] { "edge" }, [Parts.Steps] = new[] { "step.0..6" }, [Parts.Tools] = new[] { "tool.0..11" },
        ["window.drawer"] = new[] { "handle" }, ["el.mount"] = new[] { "in", "out", "title" }, ["el.radial"] = new[] { "seat.0..11" }, ["el.list"] = new[] { "row.0..n" }, ["bar.rooms"] = new[] { "room.0..3" },
        ["view.marks"] = new[] { "piece" }, ["view.rings"] = new[] { "grip" }, ["view.grips"] = new[] { "grip.0..11" },
        ["steps.target"] = new[] { "socket" }, ["steps.buffer"] = new[] { "socket" }, ["steps.setup"] = new[] { "socket" }, ["steps.preview"] = new[] { "socket" }, ["steps.check"] = new[] { "socket" }, ["steps.bracket"] = new[] { "start", "end", "loose" },
        ["rail.cell"] = new[] { "fill" }, ["rail.nu"] = new[] { "cell.0..34" }, ["shelf.tile"] = new[] { "body", "turn.0..n", "socket.0..n" }, ["shelf.sockets"] = new[] { "socket.0..n" }, ["source.margin"] = new[] { "line.0..n" },
        ["timeline.step"] = new[] { "top" }, ["timeline.goal"] = new[] { "start", "end" }, ["timeline.fork"] = new[] { "in", "out" }, ["timeline.stretch"] = new[] { "handle.0..1" }, ["dial.stretch"] = new[] { "handle.0..1" },
        ["gauges.heights"] = new[] { "step.0..n" }, ["repairs.stage"] = new[] { "out" }, ["examples.chart"] = new[] { "mark.0..n" },
    };
    private static readonly IReadOnlySet<string> Texts = new HashSet<string>(StringComparer.Ordinal)
        { "steps.facts", "bar.clock", "bar.changes", "bar.solve", "view.head", "view.foot", "view.legend", "el.number", "el.text", Parts.Keys, "console.line", "finish.log" };

    // The parts that have a counter, and the move by which its picture turns (TurningCount).
    public static readonly IReadOnlySet<string> Counters = new HashSet<string>(StringComparer.Ordinal) { "steps.facts" };
    public const string Turns = "strip.change";

    public static IEnumerable<string> Of(string part) => (Parts.Of(part)?.Points ?? Enumerable.Empty<string>()).Concat(More.TryGetValue(part, out string[]? more) ? more : Array.Empty<string>()).Append("centre");
    // Every part has a middle. "cell.n", or "cell" alone, is the one of its cells that the event is about.
    public static bool Has(string part, string point) => Of(part).Any(known => known == point || known.IndexOf(".0..", StringComparison.Ordinal) is var at && at > 0 && (point == known[..at] || point == known[..at] + ".n" || Parts.Covers(known, point)));
    public static bool IsText(string part, string point) => Texts.Contains(part) || part == "el.mount" && point == "title";

    // The point that a cue of this event means: the cell of an orbit by its number, where the event says which orbit.
    public static string For(string point, in SolveEvent of) => of.Orbit is { } orbit && point is "cell" or "cell.n" ? "cell." + orbit.ToString(System.Globalization.CultureInfo.InvariantCulture) : point;
}
