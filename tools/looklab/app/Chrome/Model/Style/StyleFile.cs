using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// The reader of one style file, styles/<id>/style.json (docs/progress/1.0/k2-style-format.md, section 1). A file is taken whole or refused whole,
// with one clause that says why; what its names are worth is the resolver's (StyleResolver.cs). `plain` says which names exist: every other
// style may give a value to an ink, a metric, a type role, a move or a part of it, and to nothing else.

// A value for the dark and for the light theme of a style. A style with one theme has the same in both.
public readonly record struct Two<T>(T Dark, T Light) { public T Of(bool dark) => dark ? Dark : Light; }

public abstract record StyleInk
{
    // A step of a ramp of the family that is on, or a colour of the style's own, or two inks mixed by a knob.
    public sealed record Ramp(string Name, int At) : StyleInk;
    public sealed record Own(Oklch Colour) : StyleInk;
    public sealed record Mix(string From, string To, string Knob, double Scale) : StyleInk;
}

// One of today's colours, in `plain` alone: its ink, its ink in high contrast where that is another one, and the meaning whose ink a style gives it.
public sealed record StyleToken(Two<StyleInk> Ink, Two<StyleInk>? High, string Means);
// What a file says of a text role. Step is a step of today's type ramps, which only `plain` names; Size is a factor on it.
public sealed record StyleText(string? Step, string? Face, double? Size, int? Weight, double? Spacing);
public sealed record StyleMove(int? Calm, int? Full, IReadOnlyList<double>? Ease, string? Still);
// The form of a part: who draws it (Maker), the material, and what the maker wants to know: for the states that it names, and besides.
public sealed record StyleForm(string Kind, string? Make, string? Material, IReadOnlyDictionary<PartStates, JsonElement> States, JsonElement? With) { public string Maker => Make ?? Kind; }

// What only `plain` has, and with it the names that exist.
public sealed record StyleWords(IReadOnlyDictionary<string, string> Stands, IReadOnlyDictionary<string, StyleToken> Tokens, IReadOnlyDictionary<string, string> Other,
    IReadOnlyDictionary<string, double> Steps, IReadOnlyDictionary<string, string?> Kin)
{
    // The token that draws an ink today, whether it is asked by its meaning or by one of today's names; null for no ink.
    public string? Token(string ink) => Stands.TryGetValue(ink, out string? token) || Other.TryGetValue(ink, out token) ? token : Tokens.ContainsKey(ink) ? ink : null;
    // A part, and those whose form it takes when it has none, each once: two parts may be each other's kin, since one style draws the one and another style the other.
    public IReadOnlyList<string> Kind(string part) { var all = new List<string>(); for (string? at = part; at != null && !all.Contains(at); at = Kin.GetValueOrDefault(at)) all.Add(at); return all; }
}

public sealed class StyleFile
{
    public string Id { get; private init; } = "";
    public string Fallback { get; private init; } = PlainStyle.Id;
    // The theme families that it is drawn for, its own first.
    public IReadOnlyList<string> Families { get; private init; } = Array.Empty<string>();
    public IReadOnlyDictionary<string, Two<StyleInk>> Inks { get; private init; } = new Dictionary<string, Two<StyleInk>>();
    public IReadOnlyDictionary<string, Two<StyleInk>> High { get; private init; } = new Dictionary<string, Two<StyleInk>>();
    public IReadOnlyDictionary<string, double[]> Metrics { get; private init; } = new Dictionary<string, double[]>();
    public Two<string>? Corner { get; private init; }
    public Two<bool>? Lines { get; private init; }
    public IReadOnlyDictionary<TextRole, StyleText> Type { get; private init; } = new Dictionary<TextRole, StyleText>();
    public IReadOnlyDictionary<string, StyleMove> Moves { get; private init; } = new Dictionary<string, StyleMove>();
    public IReadOnlyDictionary<string, JsonElement> Materials { get; private init; } = new Dictionary<string, JsonElement>();
    public IReadOnlyDictionary<string, StyleForm> Forms { get; private init; } = new Dictionary<string, StyleForm>();
    public IReadOnlyDictionary<SolveKind, StylePlay> Plays { get; private init; } = new Dictionary<SolveKind, StylePlay>();
    public (IReadOnlyList<string> Below, IReadOnlyList<string> Above)? Layers { get; private init; }
    public string? Sounds { get; private init; }
    public IReadOnlyDictionary<string, IReadOnlyList<string>> Swaps { get; private init; } = new Dictionary<string, IReadOnlyList<string>>();
    // The palette of the stickers by its name, and how the filter leaves out. Null: as in plain.
    public StylePuzzle? Puzzle { get; private init; }
    public StyleWords? Words { get; private init; }

    // The most characters or bytes that a file may have; `plain`, which has the most to say, has a tenth of it.
    public const int Most = 256 * 1024;
    public static readonly IReadOnlyDictionary<string, TextRole> Roles = Enum.GetValues<TextRole>().ToDictionary(role => role.ToString().ToLowerInvariant(), role => role, StringComparer.Ordinal);

    // The text of a file whose folder is `id`. `plain` is the file of plain, and null while that one is read itself.
    public static StyleFile Read(string id, string text, DesignSystem system, IReadOnlyList<ThemeFamily> themes, StyleFile? plain) => new Reader(id, system, themes, plain).Read(text);

    internal static FormatException No(string why) => new(why);

    private sealed class Reader
    {
        private static readonly string[] Always = { "format", "version", "id", "about", "family", "scheme" }, Looks = { "inks", "metrics", "corner", "lines", "type", "moves" },
            Besides = { "fallback", "high", "materials", "forms", "plays", "layers", "sounds", "swaps", "puzzle" }, PlainOnly = { "tokens", "steps", "parts" };
        private static readonly IReadOnlyDictionary<string, PartStates> States = Enum.GetValues<PartStates>().ToDictionary(state => state.ToString().ToLowerInvariant(), state => state, StringComparer.Ordinal);
        private readonly string id; private readonly DesignSystem system; private readonly IReadOnlyList<ThemeFamily> themes;
        // `plain` has the names that exist, and says them itself while it is read.
        private readonly StyleFile? plain; private StyleWords? words; private readonly bool isPlain; private ThemeFamily[] families = Array.Empty<ThemeFamily>();

        public Reader(string id, DesignSystem system, IReadOnlyList<ThemeFamily> themes, StyleFile? plain) { this.id = id; this.system = system; this.themes = themes; this.plain = plain; words = plain?.Words; isPlain = plain == null; }

        public StyleFile Read(string text)
        {
            if (text.Trim().Length == 0) throw No("its file is empty");
            JsonDocument document; try { document = JsonDocument.Parse(text); } catch (JsonException error) { throw No($"its file is broken at line {(error.LineNumber ?? 0) + 1}"); }
            using (document)
            {
                Dictionary<string, JsonElement> root = Map(document.RootElement, "the file");
                // What it is comes first: a later version may have names that this one does not know.
                if (Text(root, "format") is var format && format != "magic600-style") throw No($"its format is {format} and not magic600-style");
                if (!root.TryGetValue("version", out JsonElement said) || said.ValueKind != JsonValueKind.Number || !said.TryGetInt32(out int version)) throw No("it does not say its version");
                if (version != 1) throw No($"it is of version {version}, and this program reads version 1");
                if (Text(root, "id") is var own && own != id) throw No($"it calls itself {own}");
                foreach (string key in root.Keys)
                    if (!Always.Contains(key) && !Looks.Contains(key) && !(isPlain ? PlainOnly : Besides).Contains(key) && key != "plays") throw No(PlainOnly.Contains(key) ? $"only plain has {key}" : $"a style has no {key}");
                families = Families(root);
                JsonElement? At(string key) => root.TryGetValue(key, out JsonElement value) ? value : null;
                Dictionary<string, JsonElement> Block(string key) => At(key) is { } value ? Map(value, key) : isPlain && !Besides.Contains(key) ? throw No("it has no " + key) : new();
                if (isPlain) words = Words(Block("inks"), Block("tokens"), Block("steps"), Block("parts"));
                var file = new StyleFile
                {
                    Id = id, Families = families.Select(family => family.Id).ToArray(), Words = isPlain ? words : null, Fallback = At("fallback") is { } behind ? Plain(behind, "fallback") : PlainStyle.Id,
                    Inks = isPlain ? new Dictionary<string, Two<StyleInk>>() : Inks(Block("inks")), High = Inks(Block("high")), Metrics = Each(Block("metrics"), Metric),
                    Corner = At("corner") is { } corner ? Both(corner, "corner", value => Name(value, "corner") is "cut" or "round" or "square" ? value.GetString()! : throw No($"a corner is cut, round or square, and not {value.GetString()}")) : null,
                    Lines = At("lines") is { } lines ? Both(lines, "lines", value => value.ValueKind is JsonValueKind.True or JsonValueKind.False ? value.GetBoolean() : throw No("lines is true or false")) : null,
                    Type = Block("type").ToDictionary(one => Roles.TryGetValue(one.Key, out TextRole role) ? role : throw No("there is no type role " + one.Key), one => Font(one.Key, one.Value)),
                    Moves = Each(Block("moves"), Move), Materials = Each(Block("materials"), Material), Forms = Each(Block("forms"), Form),
                    Plays = Block("plays").ToDictionary(one => Enum.GetNames<SolveKind>().Contains(one.Key) ? Enum.Parse<SolveKind>(one.Key) : throw No("there is no event " + one.Key), one => Starts(Enum.Parse<SolveKind>(one.Key), one.Value, move => plain?.Moves.ContainsKey(move) ?? Block("moves").ContainsKey(move))),
                    Layers = At("layers") is { } layers ? Layers(layers) : null, Sounds = At("sounds") is { } sounds ? Plain(sounds, "sounds") : null,
                    Swaps = Each(Block("swaps"), (part, value) => { Known(words!.Kin.ContainsKey(part), "part", part); return Plains(value, "swaps." + part); }),
                    Puzzle = At("puzzle") is { } puzzle ? Stickers(puzzle) : null,
                };
                if (isPlain) Whole(file);
                return file;
            }
        }

        // ----- what exists -----

        private StyleWords Words(Dictionary<string, JsonElement> inks, Dictionary<string, JsonElement> tokens, Dictionary<string, JsonElement> steps, Dictionary<string, JsonElement> parts)
        {
            var own = new Dictionary<string, StyleToken>(StringComparer.Ordinal); var other = new Dictionary<string, string>(StringComparer.Ordinal); HashSet<string> drawn = tokens.Where(one => one.Value.ValueKind == JsonValueKind.Object).Select(one => one.Key).ToHashSet(StringComparer.Ordinal);
            string Token(JsonElement value, string at) => Name(value, at) is var token && drawn.Contains(token) ? token : throw No($"{at} names the token {token}, which there is not");
            foreach (var (name, value) in tokens)
            {
                if (!drawn.Contains(name)) { other.Add(name, Token(value, name)); continue; }
                Dictionary<string, JsonElement> says = Map(value, name, "ink", "high", "means"); string means = Text(says, "means"); if (!inks.ContainsKey(means)) throw No($"{name} means {means}, which there is not");
                own.Add(name, new StyleToken(Ink(Need(says, "ink", name), name, drawn.Contains), says.TryGetValue("high", out JsonElement high) ? Ink(high, name, drawn.Contains) : null, means));
            }
            return new StyleWords(Each(inks, (name, value) => Token(value, name)), own, other, Each(steps, (name, value) => Number(value, name, 6, 72)),
                Each(parts, (name, value) => value.ValueKind == JsonValueKind.Null ? null : Name(value, name) is var kin && parts.ContainsKey(kin) && kin != name ? kin : throw No($"the kin of {name} is {kin}, which is no other part")));
        }

        // `plain` has a value for everything that the window uses, or it cannot be what all others fall back to.
        private void Whole(StyleFile file)
        {
            void All(string what, IEnumerable<string> names, Func<string, bool> has) { if (names.FirstOrDefault(name => !has(name)) is { } missing) throw No($"it has no {what} {missing}"); }
            All("token", system.Roles.Keys, words!.Tokens.ContainsKey); All("token", system.Components.Keys, words.Other.ContainsKey);
            All("metric", system.DensityTable.Keys.Concat(new[] { "edge", "inset", "gap" }), file.Metrics.ContainsKey); All("step", system.Type.Values.SelectMany(face => face.Ramp.Keys.Select(step => face.Id + "." + step)), words.Steps.ContainsKey);
            All("type role", Roles.Keys, name => file.Type.TryGetValue(Roles[name], out StyleText? font) && font is { Step: not null, Weight: not null }); All("move", PlainStyle.NotYet, file.Moves.ContainsKey);
            All("move with all it needs, which is", file.Moves.Keys, name => file.Moves[name] is { Calm: not null, Full: not null, Ease: not null, Still: not null }); All("part", Parts.All.Select(part => part.Id), words.Kin.ContainsKey);
            foreach (ThemeFamily family in families) foreach (bool high in new[] { false, true }) if (StyleInks.Made(Array.Empty<StyleFile>(), words, family, high).Fault is { } fault) throw No(fault);
            if (file.Corner == null || file.Lines == null) throw No("it does not say its corner and its lines");
        }

        private void Known(bool there, string what, string name) { if (!there) throw No($"there is no {what} {name}"); }

        // ----- the values -----

        private ThemeFamily[] Families(Dictionary<string, JsonElement> root)
        {
            string[] Of(string key) => Need(root, key, "the file") is { ValueKind: JsonValueKind.Array } several ? List(several, key) : new[] { Text(root, key) };
            ThemeFamily[] found = Of("family").Select(name => themes.FirstOrDefault(theme => theme.Id == name) ?? throw No($"there is no family {name}")).ToArray(); string[] schemes = Of("scheme");
            if (!found.Select(family => family.Scheme).SequenceEqual(schemes)) throw No($"its scheme is {string.Join(", ", schemes)}, and its family is {string.Join(", ", found.Select(family => family.Scheme))}");
            if (schemes.Distinct().Count() != schemes.Length) throw No("it has two families of one scheme");
            if (isPlain && found.Length != themes.Count) throw No("it is not there for every family");
            return found;
        }

        private IReadOnlyDictionary<string, Two<StyleInk>> Inks(Dictionary<string, JsonElement> block) => Each(block, (name, value) =>
        {
            if (!words!.Stands.ContainsKey(name)) throw No(words.Token(name) is { } token ? $"{name} is a name of today, and a style gives its meaning {words.Tokens[token].Means} an ink" : $"there is no ink {name}");
            return Ink(value, name, words.Stands.ContainsKey);
        });

        private Two<StyleInk> Ink(JsonElement value, string name, Func<string, bool> mixes) => Both<StyleInk>(value, name, one =>
        {
            if (one.ValueKind == JsonValueKind.String)
            {
                string said = one.GetString()!; int dot = said.LastIndexOf('.');
                if (dot < 0 || !families.All(family => family.Ramps.ContainsKey(said[..dot])) || !int.TryParse(said.AsSpan(dot + 1), System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out int step) || step >= ThemeFamily.Steps)
                    throw No($"{name} is {said}, which is no step of a ramp (0 to {ThemeFamily.Steps - 1})");
                return new StyleInk.Ramp(said[..dot], step);
            }
            if (one.ValueKind == JsonValueKind.Object && one.TryGetProperty("mix", out _))
            {
                Dictionary<string, JsonElement> mix = Map(one, name, "mix", "knob", "scale"); string[] ends = List(Need(mix, "mix", name), name); string knob = Text(mix, "knob");
                if (ends.Length != 2) throw No($"{name} mixes {ends.Length} inks and not 2"); foreach (string end in ends) Known(mixes(end), "ink", end); Known(ThemeFamily.KnobIds.Contains(knob), "knob", knob);
                return new StyleInk.Mix(ends[0], ends[1], knob, Number(Need(mix, "scale", name), name, 0, 1));
            }
            Dictionary<string, JsonElement> own = Map(one, name, "L", "C", "h");
            return new StyleInk.Own(new Oklch(Number(Need(own, "L", name), name, 0, 1), Number(Need(own, "C", name), name, 0, .4), Number(Need(own, "h", name), name, 0, 360)));
        });

        private double[] Metric(string name, JsonElement value)
        {
            Known(isPlain || plain!.Metrics.ContainsKey(name), "metric", name);
            double[] sizes = value.ValueKind == JsonValueKind.Array ? value.EnumerateArray().Select(one => Number(one, name, 0, 400)).ToArray() : Enumerable.Repeat(Number(value, name, 0, 400), system.Densities.Count).ToArray();
            if (sizes.Length != system.Densities.Count) throw No($"{name} has {sizes.Length} sizes, and there are {system.Densities.Count} densities");
            return sizes.Zip(sizes.Skip(1), (a, b) => b >= a).All(grows => grows) ? sizes : throw No($"{name} shrinks with a roomier density");
        }

        private StyleText Font(string name, JsonElement value)
        {
            Dictionary<string, JsonElement> says = isPlain ? Map(value, name, "step", "weight") : Map(value, name, "face", "size", "weight", "spacing");
            string? step = says.TryGetValue("step", out JsonElement at) ? Name(at, name) : null, face = says.TryGetValue("face", out at) ? Name(at, name) : null;
            if (step != null) Known(words!.Steps.ContainsKey(step), "step", step); if (face != null) Known(system.Type.ContainsKey(face), "face", face);
            // Reading sizes stay those of today in every style.
            if (says.ContainsKey("size") && name is not ("title" or "number")) throw No($"{name} keeps its size in every style, and only title and number have a factor");
            return new StyleText(step, face, says.TryGetValue("size", out at) ? Number(at, name, .5, 3) : null, says.TryGetValue("weight", out at) ? (int)Number(at, name, 100, 900) : null, says.TryGetValue("spacing", out at) ? Number(at, name, -.1, .5) : null);
        }

        private StyleMove Move(string name, JsonElement value)
        {
            Known(isPlain || plain!.Moves.ContainsKey(name), "move", name); Dictionary<string, JsonElement> says = Map(value, name, "calm", "full", "ease", "still"); int? Ms(string key) => says.TryGetValue(key, out JsonElement ms) ? (int)Number(ms, name, 0, 5000) : null;
            IReadOnlyList<double>? ease = null;
            if (says.TryGetValue("ease", out JsonElement curve))
            {
                if (curve.ValueKind == JsonValueKind.String) ease = system.Curves.TryGetValue(curve.GetString()!, out double[]? known) ? known : throw No($"there is no ease {curve.GetString()}");
                // Nothing goes back before it began or beyond its end.
                else ease = curve.ValueKind == JsonValueKind.Array && curve.GetArrayLength() == 4 ? curve.EnumerateArray().Select(one => Number(one, name, 0, 1)).ToArray() : throw No($"the ease of {name} is a name or four numbers");
            }
            return new StyleMove(Ms("calm"), Ms("full"), ease, says.TryGetValue("still", out JsonElement still) ? Name(still, name) : null);
        }

        private JsonElement Material(string name, JsonElement value)
        {
            Plain(name, "a material"); foreach (string key in new[] { "tone", "ink" }) if (Map(value, name).TryGetValue(key, out JsonElement ink)) Known(words!.Stands.ContainsKey(Name(ink, name)), "ink", ink.GetString()!);
            return value.Clone();
        }

        private StyleForm Form(string name, JsonElement value)
        {
            Known(words!.Kin.ContainsKey(name), "part", name); Dictionary<string, JsonElement> says = Map(value, name, "kind", "make", "material", "states", "with"); string kind = Text(says, "kind");
            if (kind is not ("nine" or "vector" or "code" or "layer")) throw No($"the form of {name} is {kind}, and a form is nine, vector, code or layer");
            var states = (says.TryGetValue("states", out JsonElement named) ? Map(named, name) : new()).ToDictionary(one => States.TryGetValue(one.Key, out PartStates state) ? state : throw No($"there is no state {one.Key}"), one => one.Value.Clone());
            return new StyleForm(kind, says.TryGetValue("make", out JsonElement make) ? Plain(make, name) : null, says.TryGetValue("material", out JsonElement material) ? Name(material, name) : null, states, says.TryGetValue("with", out JsonElement with) ? with.Clone() : null);
        }

        // No colour stands here: a palette has a name, and everything else is a number [D01.49].
        private static StylePuzzle Stickers(JsonElement value)
        {
            Dictionary<string, JsonElement> says = Map(value, "puzzle", "palette", "left_out", "grow");
            return new StylePuzzle(Plain(Need(says, "palette", "puzzle"), "puzzle.palette"), says.TryGetValue("left_out", out JsonElement ways) ? Map(ways, "puzzle.left_out", StylePuzzle.Ways.ToArray()).ToDictionary(way => way.Key, way =>
            {
                string name = "puzzle.left_out." + way.Key; Dictionary<string, JsonElement> of = Map(way.Value, name, "strength", "width", "grey"); double Of(string key, double most) => Number(Need(of, key, name), name + "." + key, 0, most);
                return new LeftOut(Of("strength", 1), Of("width", 4), Of("grey", 1));
            }, StringComparer.Ordinal) : new Dictionary<string, LeftOut>(), says.TryGetValue("grow", out JsonElement grow) ? Number(grow, "puzzle.grow", 1, 4) : 1);
        }

        // A play by its path, or one move on a part.
        private StylePlay Starts(SolveKind kind, JsonElement value, Func<string, bool> moves)
        {
            string name = "plays." + kind; if (value.ValueKind != JsonValueKind.Object) return new StylePlay(PlayFile.Starts(kind, Name(value, name)), null);
            Dictionary<string, JsonElement> says = Map(value, name, "part", "point", "move"); var at = new PlayPlace(Text(says, "part"), Text(says, "point")); string move = Text(says, "move");
            PlayFile.Know(at, name, words!.Kin.ContainsKey); Known(moves(move), "move", move); return new StylePlay(null, new PlayCue(0, at.Part, at.Point, move, 0));
        }

        private (IReadOnlyList<string>, IReadOnlyList<string>) Layers(JsonElement value)
        {
            Dictionary<string, JsonElement> says = Map(value, "layers", "below", "above"); IReadOnlyList<string> Of(string key) => says.TryGetValue(key, out JsonElement list) ? Plains(list, key) : Array.Empty<string>();
            return (Of("below"), Of("above"));
        }

        // ----- JSON -----

        // One value for the style, or one for each of its two themes.
        private Two<T> Both<T>(JsonElement value, string name, Func<JsonElement, T> read)
        {
            if (value.ValueKind != JsonValueKind.Object || !value.TryGetProperty("dark", out _) && !value.TryGetProperty("light", out _)) { T one = read(value); return new Two<T>(one, one); }
            Dictionary<string, JsonElement> two = Map(value, name, "dark", "light"); if (families.Length < 2) throw No($"{name} has a dark and a light value, and the style has one scheme");
            return new Two<T>(read(Need(two, "dark", name)), read(Need(two, "light", name)));
        }

        private static IReadOnlyDictionary<string, T> Each<T>(Dictionary<string, JsonElement> block, Func<string, JsonElement, T> read) => block.ToDictionary(one => one.Key, one => read(one.Key, one.Value), StringComparer.Ordinal);

        private static Dictionary<string, JsonElement> Map(JsonElement value, string name, params string[] keys)
        {
            if (value.ValueKind != JsonValueKind.Object) throw No($"{name} is no list of names and values");
            var map = new Dictionary<string, JsonElement>(StringComparer.Ordinal);
            foreach (JsonProperty one in value.EnumerateObject()) { if (!map.TryAdd(one.Name, one.Value)) throw No($"{one.Name} is repeated in {name}"); if (keys.Length > 0 && !keys.Contains(one.Name)) throw No($"{name} has no {one.Name}, but {string.Join(", ", keys)}"); }
            return map;
        }
        private static JsonElement Need(Dictionary<string, JsonElement> map, string key, string name) => map.TryGetValue(key, out JsonElement value) ? value : throw No($"{name} does not say its {key}");
        private static string Text(Dictionary<string, JsonElement> map, string key) => Name(Need(map, key, "it"), key);
        private static string Name(JsonElement value, string name) => value.ValueKind == JsonValueKind.String && value.GetString() is { Length: > 0 } text ? text : throw No($"{name} is no text");
        // A name that others look a thing up by, and that can be the name of a file there: no way to another folder.
        private static string Plain(string text, string name) => Regex.IsMatch(text, @"\A[a-z0-9]+([._-][a-z0-9]+)*\z") ? text : throw No($"{name} is {text}, which is no plain name");
        private static string Plain(JsonElement value, string name) => Plain(Name(value, name), name);
        private static IReadOnlyList<string> Plains(JsonElement value, string name) => List(value, name).Select(one => Plain(one, name)).ToArray();
        private static double Number(JsonElement value, string name, double least, double most) => value.ValueKind == JsonValueKind.Number && value.TryGetDouble(out double number) && number >= least && number <= most ? number : throw No(FormattableString.Invariant($"{name} has a value that is no number from {least} to {most}"));
        private static string[] List(JsonElement value, string name) => value.ValueKind == JsonValueKind.Array && value.EnumerateArray().Select(one => Name(one, name)).ToArray() is { Length: > 0 } list && list.Distinct().Count() == list.Length ? list : throw No($"{name} is no list of different names");
    }
}
