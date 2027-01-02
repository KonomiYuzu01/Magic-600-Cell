using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// S1 of the styles (docs/progress/1.0/k2-style-format.md, section 8): the reader of a style file, the resolver with its fallback, and `plain`
// as data. What must never happen: a value of today that is another one in `plain`, a wrong file that half applies, a wrong name that nobody
// hears of, and a value of the last style in the next one.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleS1Tests() => new Action[]
    {
        S1EveryInkOfTodayComesOutOfTheFile, S1EverySizeFontAndLineOfTodayComesOutOfTheFile, S1EveryMoveOfTodayComesOutOfTheFile, S1WhatTheThemeNamesIsThere, S1NothingStandsBesideTheFile,
        S1TheNamesAreThoseOfTheTables, S1AMissingValueComesFromTheFallback, S1AWrongFileLeavesPlainWhole, S1PlainStandsWithoutItsFile, S1NothingIsReadTwice, S1AnotherStyleLeavesNoOldValue,
        S1AWrongNameIsHeard, S1EveryAskInTheSourcesHasAName, S1TheUsersOwnLiesOverTheStyle, S1ThemeContrastTextAndMotion, S1FormsPlaysAndSwaps,
        S1NoFileEndsTheProgram, S1WhatMustDifferDiffers, S1AFileHasItsLimits, S1AskingAgainMakesNothing,
    }.Select(run => (run.Method.Name, run));

    private const string S1Plain = "plain/style.json";
    private static readonly Lazy<string> S1Read = new(() => Read("data/design/styles/" + S1Plain));
    private static string S1Text => S1Read.Value;
    private static JsonObject S1File => JsonNode.Parse(S1Text)!.AsObject();
    private static readonly Dictionary<string, string[]> S1Names = new(StringComparer.Ordinal);
    private static string[] S1Keys(string block) => S1Names.TryGetValue(block, out string[]? had) ? had : S1Names[block] = S1File[block]!.AsObject().Select(one => one.Key).ToArray();
    // A colour as the window draws it (ChromeTheme.C).
    private static (float, float, float) S1Seen(Rgb colour) => ((float)colour.R, (float)colour.G, (float)colour.B);

    // A resolver over the files given by their path under styles/, and over the repository's own for the others.
    private static StyleResolver S1Styles(IReadOnlyDictionary<string, string?>? files = null, List<string>? said = null, List<string>? noted = null, bool strict = true, List<string>? read = null) =>
        new(FileAt("data/design"), Design, Themes(), D01Motions())
        {
            Strict = strict, Report = line => (said ?? throw new Exception("said without need: " + line)).Add(line), Note = line => noted?.Add(line),
            Open = path => { read?.Add(path); return files != null && files.TryGetValue(path, out string? text) ? text : path == S1Plain ? S1Text : path.StartsWith("plain/scenes/", StringComparison.Ordinal) ? Read("data/design/styles/" + path) : null; },
        };
    private static Dictionary<string, string?> S1Of(params (string Id, string Says)[] styles) => styles.ToDictionary(one => one.Id + "/style.json", one => (string?)S1Style(one.Id, one.Says), StringComparer.Ordinal);
    private static string S1Style(string id, string rest, string family = "graphite", string scheme = "dark") =>
        $$"""{"format": "magic600-style", "version": 1, "id": "{{id}}", "family": "{{family}}", "scheme": "{{scheme}}"{{(rest.Length > 0 ? ", " + rest : "")}}}""";
    // One that has a value of every kind.
    private const string S1Rich = """
        "inks": {"ink.primary": "neutral.10", "accent.fill": {"L": 0.72, "C": 0.17, "h": 52}, "line.grid": {"mix": ["ground.body", "ink.primary"], "knob": "gridIntensity", "scale": 0.5}},
        "high": {"ink.primary": {"L": 1, "C": 0, "h": 0}},
        "type": {"title": {"face": "content", "weight": 600, "size": 1.2}, "number": {"size": 1.6, "spacing": 0.02}}, "metrics": {"radius.control": 0.5, "radius.panel": [1, 2, 2], "edge": 3}, "corner": "cut", "lines": false,
        "materials": {"slab": {"thickness": 11, "tone": "ground.body", "seed": 4}},
        "forms": {"el.mount": {"kind": "vector", "make": "disc-mount", "material": "slab", "states": {"hover": {"lift": 2}}, "with": {"corners": 5}}, "el.button": {"kind": "nine", "material": "slab"}},
        "moves": {"mount.open": {"calm": 140, "full": 420, "ease": "enter"}, "tab.change": {"ease": [0.3, 0, 0.2, 1]}},
        "plays": {"Committed": "scenes/commit.json"}, "layers": {"below": ["backdrop", "tray"], "above": ["falls"]}, "sounds": "glass", "swaps": {"timeline": ["other"]}
        """;

    // What the user may have on: both themes, contrast, the knobs, own colours, the comparison character and motion.
    private static IEnumerable<(string Name, TokenSet Tokens)> S1Ways()
    {
        var tuned = new Dictionary<string, double> { ["tone"] = .03, ["contrast"] = 1.1, ["blackLevel"] = .05, ["accentHue"] = 20, ["gridIntensity"] = .9 };
        var own = new Dictionary<string, Oklch> { ["text.primary"] = new(.7, .1, 140), ["surface.panel"] = new(.5, .02, 300), ["rail.lock.whole"] = new(.6, .12, 30), ["text.secondary"] = new(.66, .05, 20) };
        foreach (ThemeFamily theme in Themes()) foreach (bool high in new[] { false, true }) foreach (bool knobs in new[] { false, true }) foreach (bool colours in new[] { false, true }) foreach (bool other in new[] { false, true })
            yield return ($"{theme.Id}{(high ? ", high contrast" : "")}{(knobs ? ", tuned" : "")}{(colours ? ", own colours" : "")}{(other ? ", the other character" : "")}",
                new TokenSet(Design, theme, Design.ShippedDensity, 1, knobs ? tuned : null, colours ? own : null, high) { OtherCharacter = other, ReducedMotion = colours });
    }

    // Every value that two looks give, by its name.
    private static Dictionary<string, string> S1All(StyleLook look)
    {
        var all = new Dictionary<string, string>(StringComparer.Ordinal) { ["corner"] = look.Corner, ["lines"] = look.Lines.ToString(), ["layers"] = string.Join(",", look.Below) + "/" + string.Join(",", look.Above), ["sounds"] = look.Sounds ?? "", ["tokens"] = look.Tokens.Theme.Id };
        foreach (string name in S1Keys("inks").Concat(S1Keys("tokens"))) all["ink " + name] = S1Seen(look.Ink(name)).ToString();
        foreach (string name in S1Keys("metrics")) all["size " + name] = look.Size(name).ToString("R");
        foreach (string name in S1Keys("type").Concat(S1Keys("steps"))) all["type " + name] = look.Type(name).ToString();
        foreach (string name in S1Keys("moves")) { Move move = look.Move(name); all["move " + name] = $"{move.Ms} {string.Join(",", move.Ease)} {move.Still}"; }
        foreach (string name in S1Keys("parts")) { Metrics of = look.Of(name); all["part " + name] = $"{of.Least} {of.Wants} {of.Inset} {of.Gap} {look.Form(name).GetType().Name}"; }
        return all;
    }
    private static void S1Same(StyleLook one, StyleLook two, string why)
    {
        Dictionary<string, string> a = S1All(one), b = S1All(two); string[] other = a.Where(value => b[value.Key] != value.Value).Select(value => $"{value.Key}: {value.Value}, not {b[value.Key]}").ToArray();
        Check(other.Length == 0, $"{why}: {other.Length} values differ: {string.Join("; ", other.Take(4))}");
    }

    // ----- plain is today -----

    private static void S1EveryInkOfTodayComesOutOfTheFile()
    {
        StyleResolver styles = S1Styles(); int values = 0; string[] roles = Design.Roles.Keys.ToArray(), meanings = S1Keys("inks");
        Equal((roles.Length, Design.Components.Count), (144, 22), "the colours of today");
        foreach (var (way, tokens) in S1Ways())
        {
            StyleLook look = styles.Look(PlainStyle.Id, tokens); var built = new PlainStyle(tokens, null);
            foreach (string name in roles.Concat(Design.Components.Keys)) { Equal(S1Seen(look.Ink(name)), S1Seen(tokens.Colour(name)), $"{way}: {name}"); values++; }
            foreach (string name in meanings) { Equal(S1Seen(look.Ink(Parts.Steps, name)), S1Seen(built.Ink(Parts.Steps, name)), $"{way}: {name}"); values++; }
        }
        Equal(values, 32 * (144 + 22 + 95), "how many were compared");
    }

    private static void S1EverySizeFontAndLineOfTodayComesOutOfTheFile()
    {
        StyleResolver styles = S1Styles(); int values = 0;
        foreach (ThemeFamily theme in Themes()) foreach (string density in Design.Densities) foreach (double scale in new[] { .5, .75, 1, 1.1, 1.25, 1.5, 2, 4 }) foreach (bool other in new[] { false, true })
        {
            var tokens = new TokenSet(Design, theme, density, scale) { OtherCharacter = other }; StyleLook look = styles.Look(PlainStyle.Id, tokens); var built = new PlainStyle(tokens, null); string way = $"{theme.Id}, {density}, {scale}";
            foreach (var size in tokens.Sizes) { Equal(look.Size(size.Key), size.Value, $"{way}: {size.Key}"); values++; }
            Equal((look.Size("edge"), look.Size("inset"), look.Size("gap")), (tokens.Size("border.width"), tokens.Size("space.2"), tokens.Size("space.1")), way);
            foreach (TypeRole face in Design.Type.Values) foreach (string step in face.Ramp.Keys) { Equal(look.Type(face.Id + "." + step), new TextLook(face.Id, tokens.TypeSize(face.Id, step), 400, face.Tabular), $"{way}: {face.Id}.{step}"); values++; }
            // The eight roles are K0's, with the figures of one width that the theme gives every text in these faces (ChromeTheme.Face).
            foreach (var role in built.Of(Parts.Steps).Type) { Equal(look.Type(role.Key.ToString().ToLowerInvariant()), role.Value with { Tabular = Design.Type[role.Value.Face].Tabular }, $"{way}: {role.Key}"); Equal(look.Of(Parts.Steps).Type[role.Key], look.Type(role.Key.ToString().ToLowerInvariant())); values++; }
            foreach (PartKind part in Parts.All) { Metrics now = look.Of(part.Id), then = built.Of(part.Id); Equal((now.Least, now.Wants, now.Inset, now.Gap), (then.Least, then.Wants, then.Inset, then.Gap), $"{way}: {part.Id}"); }
            Equal((look.Lines, look.Corner), (tokens.Lines, tokens.Lines ? "square" : "round"), way + ": the lines and the corners");
        }
        Equal(values, 96 * (23 + 12 + 8), "how many were compared");
    }

    private static void S1EveryMoveOfTodayComesOutOfTheFile()
    {
        StyleResolver styles = S1Styles(); MotionTable motions = D01Motions();
        foreach (bool reduced in new[] { false, true }) foreach (bool showing in new[] { false, true })
        {
            var tokens = new TokenSet(Design, Themes()[0], Design.ShippedDensity, 1) { ReducedMotion = reduced }; StyleLook look = styles.Look(PlainStyle.Id, tokens, showing);
            foreach (MotionEntry entry in motions.Entries)
            {
                var (seconds, curve) = motions.Resolve(entry.Id, Design, reduced); Move move = look.Move(entry.Id);
                Equal((move.Name, move.Ms, move.Still), (entry.Id, (int)Math.Round(seconds * 1000), entry.Static)); Sequence(move.Ease, curve, entry.Id);
            }
            foreach (string name in PlainStyle.NotYet) { Equal(look.Move(name).Ms, 0, name); Sequence(look.Move(name).Ease, Design.Curves["linear"], name); Check(look.Move(name).Still.Length > 0, name + " does not say what stands without motion"); }
        }
        Sequence(S1Keys("moves").OrderBy(name => name, StringComparer.Ordinal), motions.Entries.Select(entry => entry.Id).Concat(PlainStyle.NotYet).OrderBy(name => name, StringComparer.Ordinal), "the moves of plain");
    }

    // Every name that the theme's source writes is answered, and as the theme's own tokens answer it.
    private static void S1WhatTheThemeNamesIsThere()
    {
        string source = Read("app/Chrome/Ui/ChromeTheme.cs"); string[] names = Regex.Matches(source, "\"([a-z0-9_.]+)\"").Select(found => found.Groups[1].Value).Distinct().ToArray(); int inks = 0, sizes = 0, fonts = 0;
        foreach (ThemeFamily theme in Themes())
        {
            var tokens = new TokenSet(Design, theme, Design.ShippedDensity, 1); StyleLook look = S1Styles().Look(PlainStyle.Id, tokens);
            foreach (string name in names)
                if (tokens.Sizes.TryGetValue(name, out double size)) { Equal(look.Size(name), size, name); sizes++; } else if (tokens.Has(name)) { Equal(look.Ink(name), tokens.Colour(name), name); inks++; }
            foreach (Match label in Regex.Matches(source, "\\(\"\\w+\", \"([a-z.]+)\", \"(ui|content|code)\", \"(\\w+)\", (true|false)\\)")) { TextLook look2 = look.Type(label.Groups[2].Value + "." + label.Groups[3].Value); Equal((look2.Face, look2.Size), (label.Groups[2].Value, tokens.TypeSize(label.Groups[2].Value, label.Groups[3].Value)), label.Value); fonts++; }
        }
        Check((inks, sizes, fonts) == (2 * 25, 2 * 12, 2 * 8), $"the theme names {inks / 2} inks, {sizes / 2} sizes and {fonts / 2} labels");
    }

    // The proof that the values are the file's and nobody else's: when each of them is another one there, each of them is another one in the look.
    private static void S1NothingStandsBesideTheFile()
    {
        string moved = Regex.Replace(S1Text, "\"(neutral|accent|blue|teal|green|amber|orange|red|magenta|violet)\\.(\\d+)\"", found => $"\"{found.Groups[1].Value}.{(int.Parse(found.Groups[2].Value) + 5) % 12}\""); JsonObject file = JsonNode.Parse(moved)!.AsObject();
        JsonNode Other(JsonNode value) => value is JsonArray three ? new JsonArray(three.Select(one => (JsonNode)((double)one! + 2)).ToArray()) : (double)value + 2;
        foreach (string block in new[] { "metrics", "steps" }) foreach (string name in S1Keys(block)) file[block]![name] = Other(file[block]![name]!);
        foreach (string name in S1Keys("moves")) { JsonObject move = file["moves"]![name]!.AsObject(); move["calm"] = (int)move["calm"]! + 10; move["ease"] = (string)move["ease"]! == "linear" ? "exit" : "linear"; move["still"] = "!" + move["still"]; }
        foreach (string name in S1Keys("type")) file["type"]![name]!["weight"] = (int)file["type"]![name]!["weight"]! == 600 ? 400 : 600;
        file["corner"] = "cut"; file["lines"] = new JsonObject { ["dark"] = false, ["light"] = true };
        foreach (ThemeFamily theme in Themes())
        {
            var tokens = new TokenSet(Design, theme, Design.ShippedDensity, 1); StyleLook now = S1Styles().Look(PlainStyle.Id, tokens), then = S1Styles(new Dictionary<string, string?> { [S1Plain] = file.ToJsonString() }).Look(PlainStyle.Id, tokens);
            Dictionary<string, string> a = S1All(now), b = S1All(then); string[] same = a.Where(one => b[one.Key] == one.Value && !one.Key.StartsWith("part ", StringComparison.Ordinal) && one.Key is not ("layers" or "sounds" or "tokens")).Select(one => one.Key).ToArray();
            Check(same.Length == 0, $"{theme.Id}: {same.Length} values do not come out of the file: {string.Join(", ", same.Take(6))}");
        }
    }

    private static void S1TheNamesAreThoseOfTheTables()
    {
        JsonObject file = S1File; string[] Sorted(IEnumerable<string> names) => names.OrderBy(name => name, StringComparer.Ordinal).ToArray();
        // The inks are the rows of the colour table but those of the puzzle, and each of today's colours has the meaning that the table gives it.
        JsonObject[] rows = JsonNode.Parse(Repo("docs/architecture/1.0/design/colour-meanings.json"))!["rows"]!.AsArray().Select(row => row!.AsObject()).Where(row => !Regex.IsMatch((string)row["id"]!, @"^(ground\.puzzle|sticker\.)")).ToArray();
        Sequence(Sorted(S1Keys("inks")), Sorted(rows.Select(row => (string)row["id"]!)), "the inks are not the rows of the colour table");
        Sequence(Sorted(S1Keys("tokens")), Sorted(Design.Roles.Keys.Concat(Design.Components.Keys)), "the tokens are not today's");
        foreach (JsonObject row in rows) foreach (JsonNode? token in row["tokens"]!.AsArray()) Equal((string)file["tokens"]![(string)token!]!["means"]!, (string)row["id"]!, $"the meaning of {token}");
        foreach (var component in Design.Components) Equal((string)file["tokens"]![component.Key]!, component.Value, component.Key);
        // The parts, moves and kin are those of the parts file.
        JsonObject parts = JsonNode.Parse(Repo(K0Parts))!.AsObject(); var drawn = parts["parts"]!.AsArray().Where(part => (string)part!["kind"]! != "scene").ToDictionary(part => (string)part!["id"]!, part => (string?)part!["kin"], StringComparer.Ordinal);
        foreach (var part in drawn) { Check(file["parts"]!.AsObject().ContainsKey(part.Key), "plain has no part " + part.Key); Equal((string?)file["parts"]![part.Key], part.Value, "the kin of " + part.Key); }
        Sequence(Sorted(S1Keys("parts").Except(drawn.Keys)), Sorted(Parts.All.Select(part => part.Id).Except(drawn.Keys)), "a part that neither table has"); Check(Parts.All.All(part => file["parts"]!.AsObject().ContainsKey(part.Id)), "a part of the window is not in plain");
        Sequence(Sorted(S1Keys("moves")), Sorted(parts["moves"]!.AsArray().Select(move => (string)move!["id"]!)), "the moves are not those of the parts file");
        foreach (string source in new[] { "StyleFile", "StyleResolver" }) Check(!Read($"app/Chrome/Model/Style/{source}.cs").Contains("using Godot", StringComparison.Ordinal), source + " needs Godot");
    }

    // ----- fallback and faults -----

    private static void S1AMissingValueComesFromTheFallback()
    {
        var noted = new List<string>(); var files = S1Of(
            ("a", "\"fallback\": \"b\", \"inks\": {\"ink.primary\": \"blue.8\"}, \"type\": {\"title\": {\"size\": 2}}, \"moves\": {\"mount.open\": {\"calm\": 100}}"),
            ("b", "\"fallback\": \"c\", \"inks\": {\"ink.primary\": \"red.8\", \"ink.sign\": \"red.9\", \"ground.read\": \"red.2\"}, \"metrics\": {\"edge\": 2}, \"type\": {\"title\": {\"face\": \"content\"}}, \"moves\": {\"mount.open\": {\"calm\": 90, \"full\": 300}}"),
            ("c", "\"inks\": {\"ink.primary\": \"green.8\", \"ink.sign\": \"green.9\", \"mark.hovered\": \"green.7\", \"ink.secondary\": \"green.6\"}, \"metrics\": {\"edge\": 3, \"inset\": 4}, \"corner\": \"cut\", \"moves\": {\"mount.open\": {\"ease\": \"exit\"}}"));
        var tokens = new TokenSet(Design, Themes()[0], "compact", 1); StyleLook look = S1Styles(files, noted: noted).Look("a", tokens), plain = S1Styles().Look(PlainStyle.Id, tokens); ThemeFamily family = tokens.Theme;
        Rgb At(string ramp, int step) => family.Step(ramp, step, tokens.Knobs).ToSrgb();
        Equal((look.Name, look.Ink("ink.primary"), look.Ink("ink.sign"), look.Ink("mark.hovered")), ("a", At("blue", 8), At("red", 9), At("green", 7)), "each value from the first that has it");
        Equal(look.Ink("severity.error"), plain.Ink("severity.error"), "and the last is plain");
        // A name of today takes the ink of its meaning, and a meaning that nobody draws yet takes the plain ink of the style.
        Equal((look.Ink("text"), look.Ink("panel.background"), look.Ink("rail.cell.id"), look.Ink("chart.1")), (At("blue", 8), At("red", 2), At("red", 9), At("green", 6)), "the names of today");
        Equal((look.Size("edge"), look.Size("inset"), look.Size("gap"), look.Corner, look.Of(Parts.Steps).Inset), (8, 16, plain.Size("gap"), "cut", 16), "the sizes");
        TextLook title = look.Type("title"); Equal((title.Face, title.Size, title.Weight), ("content", 28, 600), "a font takes its face, size and weight one by one");
        Move move = look.Move("mount.open"); Equal((move.Ms, move.Still), (100, plain.Move("mount.open").Still)); Sequence(move.Ease, Design.Curves["exit"]);
        Equal(look.Move("dock.open").Ms, plain.Move("dock.open").Ms);
        // The developer reads which values came from where: one line for each step, and each value named in one of them.
        Equal(noted.Count, 3, string.Join("\n", noted)); string b = noted.Single(line => line.StartsWith("The style a takes from b: ", StringComparison.Ordinal)), c = noted.Single(line => line.StartsWith("The style a takes from c: ", StringComparison.Ordinal)), last = noted.Single(line => line.StartsWith("The style a takes from plain: ", StringComparison.Ordinal));
        bool Names(string line, string name) => Regex.IsMatch(line, $@"(?<![\w.]){Regex.Escape(name)}(?![\w.])");
        foreach (var (line, has) in new[] { (b, new[] { "ink.sign", "ground.read", "edge" }), (c, new[] { "mark.hovered", "ink.secondary", "inset", "corner" }), (last, new[] { "severity.error", "gap", "dock.open", "el.button", "lines", "hint" }) })
            foreach (string name in has) foreach (string other in new[] { b, c, last }) Equal(Names(other, name), ReferenceEquals(other, line), $"{name} in: {other}");
        Check(noted.All(line => !Names(line, "ink.primary")), "a value of the style itself is named"); Check(!Names(last, "text.primary"), "a name of today is named as if the style lacked it");
        int known = S1Keys("inks").Length + S1Keys("metrics").Length + S1Keys("type").Length + S1Keys("moves").Length + S1Keys("parts").Length + 2; Check(noted.Sum(line => line.Count(at => at == ',')) >= known - 15, "the lines do not have every value");
    }

    private static void S1AWrongFileLeavesPlainWhole()
    {
        JsonObject Good() => JsonNode.Parse(S1Style("good", S1Rich))!.AsObject(); var scene = ("good/scenes/commit.json", (string?)"{}"); int tried = 0;
        foreach (var (way, tokens) in S1Ways().Take(20).Where((_, at) => at % 9 == 0))
        {
            StyleLook plain = S1Styles().Look(PlainStyle.Id, tokens);
            void Left(string word, Dictionary<string, string?> files, string id = "good")
            {
                var said = new List<string>(); StyleResolver styles = S1Styles(files, said); styles.Makers["nine"] = styles.Makers["disc-mount"] = (_, _, _) => throw new Exception("a form of a wrong file is made");
                StyleLook look = styles.Look(id, tokens); Equal(look.Name, PlainStyle.Id, word + ": the wrong file stands"); S1Same(look, plain, word); styles.Look(id, tokens, true); styles.Look(id, tokens);
                Equal(said.Count, 1, $"{word}: said {said.Count} times: {string.Join(" | ", said)}"); string line = said[0];
                Check(line.StartsWith($"The style {id} cannot be used, and plain stands in its place: ", StringComparison.Ordinal) && line.Contains(word, StringComparison.Ordinal) && !line.Contains('\n') && !Regex.IsMatch(line, @"\.(\s|$)"), $"not one sentence with its reason ({word}): {line}");
                Check(styles.Why(id) is { Length: > 0 } && styles.Why(PlainStyle.Id) == null, word + ": the reason is not kept"); tried++;
            }
            void Wrong(string word, Action<JsonObject> change) { JsonObject file = Good(); change(file); Left(word, new() { ["good/style.json"] = file.ToJsonString(), [scene.Item1] = scene.Item2 }); }
            // Broken, or another program's.
            string text = Good().ToJsonString(); Left("line 1", new() { ["good/style.json"] = text[..^5] }); Left("line 2", new() { ["good/style.json"] = "{\n\"format\": nonsense }" }); Left("empty", new() { ["good/style.json"] = "" }); Left("there is no such style", new());
            Left("repeated", new() { ["good/style.json"] = text.Replace("\"version\":1", "\"version\":1,\"id\":\"good\"") }); Left("there is no such style", new() { ["../good/style.json"] = text }, "../good");
            Wrong("magic600-style", file => file["format"] = "magic600-style-plans"); Wrong("version 2", file => { file["version"] = 2; file["light"] = "a new thing"; }); Wrong("version 0", file => file["version"] = 0); Wrong("better", file => file["id"] = "better"); Wrong("inkz", file => file["inkz"] = new JsonObject());
            Wrong("tokens", file => file["tokens"] = new JsonObject()); Wrong("steps", file => file["steps"] = new JsonObject()); Wrong("parts", file => file["parts"] = new JsonObject());
            // The family, the scheme and the fallback.
            Wrong("sepia", file => file["family"] = "sepia"); Wrong("light", file => file["scheme"] = "light"); Wrong("nowhere", file => file["fallback"] = "nowhere"); Wrong("good, good", file => file["fallback"] = "good");
            Left("good, a, b, good", new() { ["good/style.json"] = S1Style("good", "\"fallback\": \"a\""), ["a/style.json"] = S1Style("a", "\"fallback\": \"b\""), ["b/style.json"] = S1Style("b", "\"fallback\": \"good\"") });
            Left("b", new() { ["good/style.json"] = S1Style("good", "\"fallback\": \"b\""), ["b/style.json"] = S1Style("b", "\"inks\": {\"ink.nobody\": \"red.8\"}") }); Left("paper", new() { ["good/style.json"] = S1Style("good", "\"fallback\": \"b\""), ["b/style.json"] = S1Style("b", "", "paper", "light") });
            // Names that do not exist.
            Wrong("accent.fil", file => file["inks"]!["accent.fil"] = "red.8"); Wrong("accent.fil", file => file["high"]!["accent.fil"] = "red.8"); Wrong("ink.primary", file => file["inks"]!["text.primary"] = "red.8"); Wrong("sticker.1", file => file["inks"]!["sticker.1"] = "red.8"); Wrong("pink.8", file => file["inks"]!["ink.off"] = "pink.8"); Wrong("red.12", file => file["inks"]!["ink.off"] = "red.12");
            Wrong("text.primary", file => file["inks"]!["ink.off"] = "text.primary"); Wrong("ink.nobody", file => file["inks"]!["line.grid"]!["mix"]![0] = "ink.nobody"); Wrong("glow", file => file["inks"]!["line.grid"]!["knob"] = "glow"); Wrong("line.grid", file => file["inks"]!["ink.off"] = JsonNode.Parse("""{"mix": ["line.grid", "ink.primary"], "knob": "gridIntensity", "scale": 1}"""));
            Wrong("radius.contrl", file => file["metrics"]!["radius.contrl"] = 1); Wrong("subtitle", file => file["type"]!["subtitle"] = new JsonObject()); Wrong("gothic", file => file["type"]!["title"]!["face"] = "gothic"); Wrong("300", file => file["type"]!["number"]!["weight"] = 300); Wrong("mount.opens", file => file["moves"]!["mount.opens"] = new JsonObject()); Wrong("bounce", file => file["moves"]!["mount.open"]!["ease"] = "bounce");
            Wrong("el.buttn", file => file["forms"]!["el.buttn"] = new JsonObject { ["kind"] = "nine" }); Wrong("hovering", file => file["forms"]!["el.mount"]!["states"]!["hovering"] = new JsonObject()); Wrong("marble", file => file["forms"]!["el.button"]!["material"] = "marble"); Wrong("bitmap", file => file["forms"]!["el.button"]!["kind"] = "bitmap"); Wrong("ground.nowhere", file => file["materials"]!["slab"]!["tone"] = "ground.nowhere");
            Wrong("Commited", file => file["plays"]!["Commited"] = "scenes/commit.json"); Wrong("scenes/lost.json", file => file["plays"]!["Solved"] = "scenes/lost.json"); Wrong("../commit.json", file => file["plays"]!["Solved"] = "../commit.json"); Wrong("clock", file => file["swaps"]!["clock"] = new JsonArray("other")); Wrong("curly", file => file["corner"] = "curly");
            // Values that no window can draw.
            Wrong("ink.off", file => file["inks"]!["ink.off"] = JsonNode.Parse("""{"L": 1.4, "C": 0, "h": 0}""")); Wrong("edge", file => file["metrics"]!["edge"] = -1); Wrong("edge", file => file["metrics"]!["edge"] = JsonNode.Parse("[1, 2]")); Wrong("edge", file => file["metrics"]!["edge"] = "3"); Wrong("label", file => file["type"]!["label"] = JsonNode.Parse("""{"size": 2}"""));
            Wrong("mount.open", file => file["moves"]!["mount.open"]!["calm"] = -5); Wrong("mount.open", file => file["moves"]!["mount.open"]!["ease"] = JsonNode.Parse("[0.2, 0, 0.2, 1.4]")); Wrong("dark", file => file["inks"]!["ink.off"] = JsonNode.Parse("""{"dark": "red.8"}"""));
            // Names are names and no ways to a file; and a mix is made of colours, not of itself, whatever lies between: nobody draws with mark.hovered today, so it is ink.secondary.
            Wrong("../glass", file => file["sounds"] = "../glass"); Wrong("C:/glass", file => file["sounds"] = "C:/glass"); Wrong("a\\b", file => file["layers"]!["below"] = new JsonArray("a\\b")); Wrong("falls/..", file => file["layers"]!["above"] = new JsonArray("falls/..")); Wrong("..", file => file["forms"]!["el.mount"]!["make"] = ".."); Wrong("../slab", file => file["materials"]!["../slab"] = new JsonObject()); Wrong("../other", file => file["swaps"]!["timeline"] = new JsonArray("../other")); Wrong("../a", file => file["fallback"] = "../a");
            foreach (var (ink, end) in new[] { ("ink.secondary", "mark.hovered"), ("ground.control", "ground.icon"), ("ink.off", "ink.off") }) Wrong($"{ink} is a mix with {end}, which is a mix itself", file => file["inks"]![ink] = JsonNode.Parse($$"""{"mix": ["{{end}}", "ground.body"], "knob": "gridIntensity", "scale": 0.5}"""));
            Left("line.grid is a mix with ink.primary", new() { ["good/style.json"] = S1Style("good", "\"fallback\": \"b\", \"inks\": {\"ink.primary\": {\"mix\": [\"ground.body\", \"ground.read\"], \"knob\": \"gridIntensity\", \"scale\": 1}}"), ["b/style.json"] = S1Style("b", "\"inks\": {\"line.grid\": {\"mix\": [\"ground.body\", \"ink.primary\"], \"knob\": \"gridIntensity\", \"scale\": 1}}") });
            // Nobody writes files of this size, or nine styles that stand on each other.
            Left("good/style.json is larger than 256 KB", new() { ["good/style.json"] = text + new string(' ', 256 * 1024) }); Left("good/scenes/commit.json is larger than 256 KB", new() { ["good/style.json"] = text, [scene.Item1] = new string(' ', 256 * 1024 + 1) });
            Dictionary<string, string?> Long(int steps) => Enumerable.Range(0, steps).ToDictionary(at => (at == 0 ? "good" : "s" + at) + "/style.json", at => (string?)S1Style(at == 0 ? "good" : "s" + at, at == steps - 1 ? "" : $"\"fallback\": \"s{at + 1}\""));
            Left("more than 8 styles", Long(9)); StyleResolver eight = S1Styles(Long(8)); Equal(eight.Look("good", tokens).Name, "good", eight.Why("good") ?? "");
            // And the good one stands.
            StyleResolver right = S1Styles(new Dictionary<string, string?> { ["good/style.json"] = text, [scene.Item1] = scene.Item2 }); Equal(right.Look("good", tokens).Name, "good", right.Why("good") ?? "");
        }
        Check(tried >= 2 * 55, "too few wrong files: " + tried);
    }

    // `plain` itself is broken or gone: the look that is built in stands, which is the tokens of today.
    private static void S1PlainStandsWithoutItsFile()
    {
        foreach (var (word, text) in new (string, string?)[] { ("there is no such", null), ("line 1", "{"), ("text.primary", Regex.Replace(S1Text, "(?m)^    \"text\\.primary\": \\{.*\\n", "")), ("row.height", Regex.Replace(S1Text, "(?m)^    \"row\\.height\": .*\\n", "")), ("hint", Regex.Replace(S1Text, "(?m)^    \"hint\": .*\\n", "")), ("steps", Regex.Replace(S1Text, "(?m)^    \"steps\": null,\\n", "")) })
            foreach (string id in new[] { PlainStyle.Id, "good" })
            {
                var said = new List<string>(); TokenSet tokens = S1Ways().First().Tokens; StyleResolver styles = S1Styles(new Dictionary<string, string?> { [S1Plain] = text, ["good/style.json"] = S1Style("good", "") }, said);
                StyleLook look = styles.Look(id, tokens), today = S1Styles().Look(PlainStyle.Id, tokens); styles.Look(id, tokens); styles.Look(PlainStyle.Id, tokens); Equal((look.Name, said.Count), (PlainStyle.Id, 1), word + ": " + string.Join(" | ", said)); Check(said[0].Contains(word, StringComparison.Ordinal) && said[0].Contains("built in", StringComparison.Ordinal), said[0]);
                Dictionary<string, string> a = S1All(look), b = S1All(today); string[] other = a.Where(one => b[one.Key] != one.Value && !(one.Key.StartsWith("move ", StringComparison.Ordinal) && PlainStyle.NotYet.Contains(one.Key[5..]))).Select(one => one.Key).ToArray(); Equal(other.Length, 0, $"{word}: {string.Join(", ", other.Take(5))}");
            }
    }

    private static void S1NothingIsReadTwice()
    {
        var read = new List<string>(); var said = new List<string>(); var files = S1Of(("a", "\"fallback\": \"b\", \"plays\": {\"Committed\": \"scenes/commit.json\", \"Solved\": \"scenes/commit.json\"}"), ("b", ""), ("wrong", "\"inks\": 3")); files["a/scenes/commit.json"] = Read("data/design/styles/plain/scenes/commit.json");
        StyleResolver styles = S1Styles(files, said, read: read); int parsed = 0; styles.Plays = (name, text, plain) => { parsed++; return PlayFile.Read(name, text, plain); };
        for (int i = 0; i < 3; i++) foreach (var (_, tokens) in S1Ways()) foreach (string id in new[] { "a", "b", "wrong", PlainStyle.Id, "a", "none" }) { StyleLook look = styles.Look(id, tokens, i == 1); look.Play(K0Event(SolveKind.Committed)); look.Play(K0Event(SolveKind.Solved)); look.Ink("ink.primary"); styles.Why(id); }
        Sequence(read.OrderBy(path => path, StringComparer.Ordinal), new[] { "a/scenes/commit.json", "a/style.json", "b/style.json", "none/style.json", "plain/scenes/commit.json", "plain/scenes/reward-solve.json", S1Plain, "wrong/style.json" }, "a file is read again: " + string.Join(", ", read)); Equal((parsed, said.Count), (3, 2), string.Join(" | ", said));
        // The same question gets the same look, so nothing is drawn anew for it.
        TokenSet now = S1Ways().First().Tokens; Check(ReferenceEquals(styles.Look("a", now), styles.Look("a", now)) && !ReferenceEquals(styles.Look("a", now), styles.Look("a", now, true)), "a look is made anew for nothing");
        // From the disk: the folders that have a file are the styles that there are.
        var own = new StyleResolver(FileAt("data/design"), Design, Themes(), D01Motions()) { Strict = true, Report = line => throw new Exception(line) }; Check(own.Ids[0] == PlainStyle.Id && own.Ids.All(id => own.Look(id, now).Name == id), "a style of the repository cannot be used: " + string.Join("; ", own.Ids.Select(own.Why)));
    }

    // Forty changes of style, theme, contrast, text, density and scene, in the window's own place: after each, every value is what a program that
    // has just begun would give, and every form is that style's.
    private static void S1AnotherStyleLeavesNoOldValue()
    {
        Dictionary<string, string?> Files() => new(StringComparer.Ordinal) { ["good/style.json"] = S1Style("good", S1Rich), ["good/scenes/commit.json"] = "{}", ["light/style.json"] = S1Style("light", "\"inks\": {\"ink.primary\": \"blue.9\", \"ground.read\": {\"L\": 0.9, \"C\": 0.02, \"h\": 90}}, \"forms\": {\"el.button\": {\"kind\": \"nine\"}}", "paper", "light"), ["heir/style.json"] = S1Style("heir", "\"fallback\": \"good\", \"inks\": {\"ink.primary\": \"red.9\"}") };
        StyleResolver Styles() { StyleResolver made = S1Styles(Files()); made.Makers["nine"] = (_, _, look) => new S1Nine(look.Name); made.Makers["disc-mount"] = (_, _, look) => new S1Disc(look.Name); return made; }
        IPartStyle? was = PartStyles.Chosen; StyleResolver styles = Styles(); var forms = new PartForms(); var random = new Random(11); int told = 0; void Told() => told++; string[] ids = { PlainStyle.Id, "good", "light", "heir" }; StyleLook? last = null;
        try
        {
            PartStyles.Changed += Told;
            for (int turn = 0; turn < 40; turn++)
            {
                string id = ids[random.Next(ids.Length)]; bool showing = random.Next(2) == 0, high = random.Next(3) == 0; ThemeFamily theme = Themes()[random.Next(2)];
                var tokens = new TokenSet(Design, theme, Design.Densities[random.Next(3)], new[] { 1, 1.5 }[random.Next(2)], null, null, high) { ReducedMotion = random.Next(4) == 0 };
                StyleLook look = styles.Look(id, tokens, showing); PartStyles.Put(look); Check(ReferenceEquals(PartStyles.Now, look) && told == turn + 1, "the window does not hear of the change"); string way = $"{turn}: {id} on {theme.Id}";
                S1Same((StyleLook)PartStyles.Now, Styles().Look(id, tokens, showing), way); IPartForm button = forms.Of("el.button", new(40, 20)).Form;
                Equal((button as S1Nine)?.Of, id == PlainStyle.Id ? null : id, way + ": a form of the last style"); if (last != null && last.Name != id) Check(!S1All(last).SequenceEqual(S1All(look)), way + ": nothing is another one"); last = look;
            }
        }
        finally { PartStyles.Changed -= Told; PartStyles.Put(was ?? K0PlainStyle()); }
    }
    private sealed record S1Nine(string Of) : IPartForm { public PartOutline Outline(PartSize size) => PartOutline.Box(size); public IReadOnlyList<PaneRect> Room(PartSize size) => Array.Empty<PaneRect>(); public PartPoint Point(string name, PartSize size) => default; }
    private sealed record S1Disc(string Of) : IPartForm { public PartOutline Outline(PartSize size) => PartOutline.Box(size); public IReadOnlyList<PaneRect> Room(PartSize size) => Array.Empty<PaneRect>(); public PartPoint Point(string name, PartSize size) => default; }

    // ----- asking -----

    private static void S1AWrongNameIsHeard()
    {
        TokenSet tokens = S1Ways().First().Tokens; var asks = new (string Name, Func<StyleLook, object?> Ask)[] { ("ink.primry", look => look.Ink("ink.primry")), ("sticker.1", look => look.Ink(Parts.Steps, "sticker.1")), ("space.9", look => look.Size("space.9")), ("subtitle", look => look.Type("subtitle")), ("mount.opens", look => look.Move("mount.opens")), ("marble", look => look.Material("marble")) };
        foreach (string id in new[] { PlainStyle.Id, "good" })
        {
            var files = new Dictionary<string, string?> { ["good/style.json"] = S1Style("good", "") }; StyleLook strict = S1Styles(files).Look(id, tokens);
            foreach (var (name, ask) in asks.Append(("stepz", look => look.Form("stepz"))).Append(("stepz", look => look.Of("stepz"))).Append(("stepz", look => look.Ink("stepz", "ink.primary"))))
            {
                try { ask(strict); } catch (KeyNotFoundException ex) { Check(ex.Message.Contains(name, StringComparison.Ordinal), ex.Message); continue; }
                throw new Exception($"{id}: {name} is answered in a test as if it were a name");
            }
            // In the window it is as loud as a missing token, is said once, and stops nothing. A pane of the program that is no part is no fault.
            var said = new List<string>(); var noted = new List<string>(); StyleResolver styles = S1Styles(files, said, noted, strict: false); StyleLook look = styles.Look(id, tokens); noted.Clear(); for (int i = 0; i < 3; i++) foreach (var (_, ask) in asks) ask(styles.Look(id, tokens, i == 1));
            Equal(said.Count, asks.Length, string.Join(" | ", said)); foreach (var (name, _) in asks) Check(said.Count(line => line.Contains(name, StringComparison.Ordinal)) == 1, name + " is not said once"); Equal((look.Ink("ink.primry"), look.Move("mount.opens").Ms), (TokenSet.MissingColour, 0));
            Equal(look.Form("program.own").Point("centre", new(10, 20)), new PartPoint(5, 10)); look.Form("history.view"); Equal((said.Count, noted.Count), (asks.Length, 1), "a pane that is no part: " + string.Join(" | ", noted));
        }
    }

    // What a source asks a style for under a name that it writes, and whether that name exists. A name that is no text at its place, such as
    // one out of a table, is looked for in the whole file: every text there with a dot in it must be a name.
    private static IReadOnlyList<string> S1Asks(string source, IReadOnlyDictionary<string, HashSet<string>> names, out int asks)
    {
        var wrong = new List<string>(); asks = 0; source = Regex.Replace(source, @"(?m)^\s*//.*$", "");
        string holders = string.Join("|", Regex.Matches(source, @"\b(?:IPartStyle|StyleLook)\??\s+(\w+)\b|\b(\w+)\s*=\s*(?:\(StyleLook\)\s*)?(?:PartStyles\.Now\b|[\w.]+\.Look\()").Select(found => found.Groups[1].Success ? found.Groups[1].Value : found.Groups[2].Value).Append(@"PartStyles\.Now").Distinct()); HashSet<string> every = names.Values.SelectMany(one => one).ToHashSet(StringComparer.Ordinal);
        // An ink is asked of nobody else, so there the holder's name does not matter.
        foreach (Match call in Regex.Matches(source, $@"(?<!\w)(?<held>{holders})(?:\s+as\s+StyleLook)?\)?[!?]?\.(?<what>Ink|Form|Of|Size|Type|Move)\(|\.(?<what>Ink)\((?=[^;]*"")"))
        {
            asks++; string what = call.Groups["what"].Value; bool held = call.Groups["held"].Success; int line = source.Take(call.Index).Count(at => at == '\n') + 1; var arguments = new List<string> { "" }; int depth = 0; bool text = false;
            for (int i = call.Index + call.Length; i < source.Length; i++)
            {
                char at = source[i]; if (at == '"' && source[i - 1] != '\\') text = !text;
                if (!text && at is '(' or '[' or '{' && !text) depth++; if (!text && at is ')' or ']' or '}' && !text && --depth < 0) break;
                if (!text && at == ',' && depth == 0) arguments.Add(""); else arguments[^1] += at;
            }
            for (int i = 0; i < arguments.Count; i++)
            {
                string kind = what == "Ink" ? i == arguments.Count - 1 ? "Ink" : "Form" : what == "Of" ? "Form" : what; MatchCollection written = Regex.Matches(arguments[i], "(\\$?)\"([^\"]*)\"");
                foreach (Match name in written) { string like = name.Groups[2].Value; if (name.Groups[1].Value == "" ? !names[kind].Contains(like) : !names[kind].Any(known => Regex.IsMatch(known, "^" + string.Join("[a-z0-9_.]+", Regex.Split(like, @"\{[^}]*\}").Select(Regex.Escape)) + "$"))) wrong.Add($"line {line}: there is no {kind.ToLowerInvariant()} {like}"); }
                if (held && written.Count == 0 && kind != "Form" && !arguments[i].TrimStart().StartsWith("TextRole.", StringComparison.Ordinal))
                    foreach (Match name in Regex.Matches(source, "\"([a-z][a-z0-9_]*(?:\\.[a-z0-9_]+)+)\"")) if (!every.Contains(name.Groups[1].Value)) wrong.Add($"line {line} asks for a name out of a table, and {name.Groups[1].Value} is none");
            }
        }
        return wrong.Distinct().ToArray();
    }

    // The test of all twenty-nine pieces: whoever asks the style for a name that it does not have fails here.
    private static void S1EveryAskInTheSourcesHasAName()
    {
        HashSet<string> Set(params string[] blocks) => blocks.SelectMany(S1Keys).ToHashSet(StringComparer.Ordinal); var names = new Dictionary<string, HashSet<string>> { ["Ink"] = Set("inks", "tokens"), ["Form"] = Set("parts"), ["Size"] = Set("metrics"), ["Type"] = Set("type", "steps"), ["Move"] = Set("moves") };
        IReadOnlyList<string> Scan(string body, out int count) => S1Asks("void Draw(IPartStyle style, StyleLook? look) {\n" + body + "\n}", names, out count);
        foreach (string good in new[] { "style.Ink(\"steps\", \"ink.primary\");", "look.Ink(on ? \"ink.primary\" : \"ink.off\");", "PartStyles.Now.Ink(id, $\"tile.{i + 1}\");", "var now = PartStyles.Now; now.Move(\"mount.open\");", "look!.Size(\"edge\");", "other.Size(\"no.such\");", "row.Look.Ink(\"ink.primary\");", "look.Type(TextRole.Title);", "foreach (var ink in new[] { \"ink.primary\", \"line.region\" }) look.Ink(ink);", "style.Form(Parts.Steps); style.Of(id);", "// style.Ink(\"steps\", \"no.such\");" }) Check(Scan(good, out _).Count == 0, good + ": " + string.Join("; ", Scan(good, out _)));
        foreach (string bad in new[] { "style.Ink(\"steps\", \"ink.primry\");", "look.Ink(on ? \"ink.primary\" : \"ink.of\");", "style.Ink(\"stepz\", \"ink.primary\");", "PartStyles.Now.Ink(id, $\"tiles.{i + 1}\");", "var now = PartStyles.Now; now.Move(\"mount.opens\");", "look?.Size(\"ink.primary\");", "style.Form(\"el.buttn\");", "foreach (var ink in new[] { \"ink.primary\", \"line.regon\" }) look.Ink(ink);", "look.Type(\"subtitle\");", "row.Look.Ink(\"ink.primry\");", "this.style.Move(\"mount.opens\");", "((StyleLook)PartStyles.Now).Size(\"edges\");", "(PartStyles.Now as StyleLook)?.Size(\"edges\");", "var b = styles.Look(id, tokens); b.Size(\"edges\");" }) { Check(Scan(bad, out int one).Count > 0 && one == 1, "a wrong name passes: " + bad); }
        int files = 0, asks = 0;
        foreach (string folder in new[] { "tools/looklab/app/Chrome", "tools/looklab/app/Live", "renderer/shell/project" })
            foreach (string file in Directory.GetFiles(Path.Combine(Root, folder), "*.cs", SearchOption.AllDirectories).Where(file => !Path.GetRelativePath(Root, file).Split('/', '\\').Any(part => part.StartsWith('.') || part is "Chrome" && folder.StartsWith("renderer", StringComparison.Ordinal))))
            {
                string source = File.ReadAllText(file); if (!source.Contains(".Ink(", StringComparison.Ordinal) && !source.Contains("IPartStyle", StringComparison.Ordinal) && !source.Contains("PartStyles", StringComparison.Ordinal) && !source.Contains("StyleLook", StringComparison.Ordinal)) continue;
                IReadOnlyList<string> wrong = S1Asks(source, names, out int count); files++; asks += count; Check(wrong.Count == 0, $"{Path.GetRelativePath(Root, file)}: {string.Join("; ", wrong.Take(5))}");
            }
        Check(files >= 5 && asks >= 4, $"the scan finds {asks} asks in {files} files");
    }

    private static void S1TheUsersOwnLiesOverTheStyle()
    {
        var files = S1Of(("good", S1Rich.Replace("\"plays\": {\"Committed\": \"scenes/commit.json\"}, ", ""))); ThemeFamily theme = Themes()[0]; StyleResolver styles = S1Styles(files);
        TokenSet Tokens(IReadOnlyDictionary<string, double>? knobs = null, IReadOnlyDictionary<string, Oklch>? own = null, bool high = false) => new(Design, theme, "compact", 1, knobs, own, high);
        StyleLook bare = styles.Look("good", Tokens()); Equal(bare.Ink("accent.fill"), new Oklch(.72, .17, 52).ToSrgb(), "a colour of the style's own is another one without tuning");
        // A colour of the user's own wins over the style's, under the meaning and under today's name, and no other ink is moved by it.
        var mine = new Oklch(.8, .1, 200); StyleLook owned = styles.Look("good", Tokens(own: new Dictionary<string, Oklch> { ["text.primary"] = mine })); Equal((owned.Ink("ink.primary"), owned.Ink("text"), owned.Ink("text.primary")), (mine.ToSrgb(), mine.ToSrgb(), mine.ToSrgb()));
        foreach (string name in S1Keys("inks").Where(name => name != "ink.primary")) Equal(owned.Ink(name), bare.Ink(name), name);
        // The knobs move the style's ramps and its own colours alike; the hue of the accent moves its accent alone.
        StyleLook hue = styles.Look("good", Tokens(new Dictionary<string, double> { ["accentHue"] = 300 })); Equal(hue.Ink("accent.fill"), new Oklch(.72, .17, 300).ToSrgb(), "the knob of the accent's hue"); Equal(hue.Ink("ink.primary"), bare.Ink("ink.primary"));
        StyleLook toned = styles.Look("good", Tokens(new Dictionary<string, double> { ["tone"] = .05, ["contrast"] = 1.2, ["blackLevel"] = .1, ["gridIntensity"] = 1 })); Equal(toned.Ink("accent.fill"), new Oklch(.1 + .9 * (.5 + (.72 - .5) * 1.2 + .05), .17, 52).ToSrgb(), "tone, contrast and black level"); Check(toned.Ink("ink.primary") != bare.Ink("ink.primary") && toned.Ink("line.grid") != bare.Ink("line.grid"), "the knobs do not reach the ramps and the mix");
        Rgb a = bare.Ink("ground.body"), b = bare.Ink("ink.primary"), grid = bare.Ink("line.grid"); Near(grid.R, a.R + (b.R - a.R) * .25, 1e-12); Near(grid.B, a.B + (b.B - a.B) * .25, 1e-12);
        // K2 C5 holds in a style too: with own colours the frame of a script's drawing keeps an edge on the panel.
        var hidden = S1Of(("faint", "\"inks\": {\"state.script_frame\": {\"L\": 0.5, \"C\": 0, \"h\": 0}}")); StyleLook faint = S1Styles(hidden).Look("faint", Tokens(own: new Dictionary<string, Oklch> { ["surface.panel"] = new(.5, 0, 0) }));
        foreach (string name in new[] { "state.script_frame", "script.frame" }) Check(Oklch.Contrast(faint.Ink(name), faint.Ink("panel.background")) >= TokenSet.LeastEdge, name + " cannot be seen on the user's own panel");
    }

    private static void S1ThemeContrastTextAndMotion()
    {
        ThemeFamily dark = Themes().Single(theme => theme.Scheme == "dark"), light = Themes().Single(theme => theme.Scheme == "light"); var files = new Dictionary<string, string?>(S1Of(("good", S1Rich.Replace("\"plays\": {\"Committed\": \"scenes/commit.json\"}, ", "")), ("low", "\"inks\": {\"ink.primary\": \"neutral.3\"}")))
        {
            ["light/style.json"] = S1Style("light", "\"inks\": {\"ink.primary\": \"blue.10\"}", "paper", "light"),
            ["both/style.json"] = """{"format": "magic600-style", "version": 1, "id": "both", "family": ["paper", "graphite"], "scheme": ["light", "dark"], "inks": {"ink.primary": {"dark": "blue.9", "light": "red.10"}}, "corner": {"dark": "cut", "light": "round"}}""",
        };
        StyleResolver styles = S1Styles(files); TokenSet Tokens(ThemeFamily theme, bool high = false, double scale = 1, bool reduced = false) => new(Design, theme, "compact", scale, null, null, high) { ReducedMotion = reduced }; Rgb At(ThemeFamily theme, string ramp, int step) => theme.Step(ramp, step, Tokens(theme).Knobs).ToSrgb();
        // Light and dark: a style with two themes follows the one that is on, and one with a single theme stays in it, `plain`'s values with it.
        Equal((styles.Look("both", Tokens(dark)).Ink("ink.primary"), styles.Look("both", Tokens(light)).Ink("ink.primary"), styles.Look("both", Tokens(dark)).Corner, styles.Look("both", Tokens(light)).Corner), (At(dark, "blue", 9), At(light, "red", 10), "cut", "round"));
        StyleLook kept = styles.Look("light", Tokens(dark, scale: 1.5, reduced: true)); Equal((kept.Tokens.Theme.Id, kept.Ink("ink.primary"), kept.Ink("surface.window"), kept.Size("space.2"), kept.Move("dock.open").Ms), (light.Id, At(light, "blue", 10), Tokens(light).Colour("surface.window"), Tokens(light, scale: 1.5).Size("space.2"), 0), "a light style on the dark theme");
        // High contrast: what a style says for it, else what plain has for it; its other inks stay.
        StyleLook high = styles.Look("good", Tokens(dark, true)), light2 = styles.Look("light", Tokens(light, true)); Equal((S1Seen(high.Ink("ink.primary")), S1Seen(high.Ink("text")), high.Ink("ink.secondary"), high.Ink("ground.body")), ((1, 1, 1), (1, 1, 1), Tokens(dark, true).Colour("text.secondary"), new Rgb(0, 0, 0)));
        Equal((light2.Ink("ink.primary"), high.Ink("accent.fill")), (new Rgb(0, 0, 0), styles.Look("good", Tokens(dark)).Ink("accent.fill")));
        foreach (ThemeFamily theme in Themes()) foreach (bool on in new[] { false, true }) Sequence(styles.Look(PlainStyle.Id, Tokens(theme, on)).ContrastIssues(), Tokens(theme, on).ContrastIssues(), "plain's pairs"); Check(styles.Look("low", Tokens(dark)).ContrastIssues().Any(line => line.Contains("text.primary on surface.panel", StringComparison.Ordinal)), "a style that nobody can read is not said");
        // The size of the text, and motion for solving, for showing and reduced.
        StyleLook large = styles.Look("good", Tokens(dark, scale: 1.5)); Equal((large.Type("title"), large.Type("number").Size, large.Type("label").Size, large.Size("edge"), large.Of(Parts.Steps).Least, large.Spacing(TextRole.Number), large.Spacing(TextRole.Title)), (new TextLook("content", Math.Round(14 * 1.2 * 1.5), 600, false), Math.Round(13 * 1.6 * 1.5), 18, 18, new PartSize(300, 183), .02, 0));
        Equal(new[] { styles.Look("good", Tokens(dark)), styles.Look("good", Tokens(dark), true), styles.Look("good", Tokens(dark, reduced: true), true) }.Select(look => look.Move("mount.open").Ms).ToArray() is [140, 420, 0], true, "solving, showing, reduced"); Sequence(styles.Look("good", Tokens(dark)).Move("tab.change").Ease, new[] { .3, 0, .2, 1 });
    }

    private static void S1FormsPlaysAndSwaps()
    {
        var files = new Dictionary<string, string?>(StringComparer.Ordinal) { ["good/style.json"] = S1Style("good", S1Rich), ["good/scenes/commit.json"] = Read("data/design/styles/plain/scenes/commit.json"), ["other/style.json"] = S1Style("other", "\"inks\": {\"ink.primary\": \"red.8\"}, \"metrics\": {\"inset\": 6}, \"materials\": {\"brass\": {\"thickness\": 3}}, \"forms\": {\"timeline\": {\"kind\": \"code\", \"make\": \"reel\", \"material\": \"brass\"}, \"steps\": {\"kind\": \"code\", \"make\": \"reel\"}}"), ["heir/style.json"] = S1Style("heir", "\"fallback\": \"good\""),
            ["host/style.json"] = S1Style("host", "\"inks\": {\"ink.primary\": \"blue.8\"}, \"swaps\": {\"timeline\": [\"plain\", \"light\", \"gone\"]}"), ["light/style.json"] = S1Style("light", "", "paper", "light") };
        var noted = new List<string>(); var said = new List<string>(); StyleResolver styles = S1Styles(files, said, noted); TokenSet tokens = S1Ways().First().Tokens; var asked = new List<string>();
        // A form without a maker is said to the developer, and plain's stands; so the styles can come before the code that draws them.
        StyleLook bare = styles.Look("good", tokens); noted.Clear(); for (int i = 0; i < 2; i++) bare.Form("el.button"); Check(bare.Form("el.button").Room(new(10, 10)).Count == 1 && noted.Count == 1 && noted[0].Contains("nine", StringComparison.Ordinal), "no maker: " + string.Join(" | ", noted));
        styles = S1Styles(files, said, noted); styles.Makers["nine"] = (part, form, look) => { asked.Add(part); Equal((form.Kind, form.Material, (int)look.Material(form.Material!)!.Value.GetProperty("thickness").GetDouble()), ("nine", "slab", 11)); return new S1Nine(look.Name); };
        styles.Makers["disc-mount"] = (part, form, look) => { asked.Add(part); Equal((form.States[PartStates.Hover].GetProperty("lift").GetInt32(), form.With!.Value.GetProperty("corners").GetInt32()), (2, 5)); return new S1Disc(look.Name); }; styles.Makers["reel"] = (_, form, look) => new S1Nine($"reel {look.Name} {look.Material(form.Material!)!.Value.GetProperty("thickness").GetInt32()}");
        StyleLook good = styles.Look("good", tokens);
        // A detail without a form takes its kin's, and then plain's; each is made once.
        Check(good.Form("el.button") is S1Nine && good.Form("el.button.main") is S1Nine && good.Form("bar.changes") is S1Nine && good.Form("el.mount") is S1Disc && good.Form(Parts.Steps) is not (S1Nine or S1Disc), "the forms and their kin"); good.Form("el.button"); Sequence(asked, new[] { "el.button", "el.button.main", "bar.changes", "el.mount" }, "a form is made twice: " + string.Join(", ", asked));
        StyleLook heir = styles.Look("heir", tokens); Check(heir.Form("el.button.main") is S1Nine, "the fallback's form"); Equal((heir.Play(K0Event(SolveKind.Committed)).Name, heir.Play(K0Event(SolveKind.Solved)).Name, heir.Sounds), ("good/scenes/commit.json", "plain/scenes/reward-solve.json", "glass")); Sequence(heir.Below, new[] { "backdrop", "tray" }); Sequence(heir.Above, new[] { "falls" }); StyleLook plain = styles.Look(PlainStyle.Id, tokens); Equal((plain.Below.Count, plain.Above.Count, plain.Sounds, plain.Play(K0Event(SolveKind.Committed)).Name), (0, 0, null, "plain/scenes/commit.json"));
        // A maker that fails is said, and the window goes on with plain's.
        StyleResolver failing = S1Styles(files, said); failing.Makers["nine"] = (_, _, _) => throw new InvalidOperationException("no brush"); IPartForm stands = failing.Look("good", tokens).Form("el.button"); Check(stands is not S1Nine && said.Count == 1 && said[0].Contains("no brush", StringComparison.Ordinal), "a maker that fails: " + string.Join(" | ", said)); said.Clear();
        // A swap takes one part with its details from another style, and only one that the style offers.
        StyleLook swapped = styles.Look("good", tokens, swaps: new Dictionary<string, string> { [Parts.Timeline] = "other" }); Equal(((swapped.Form(Parts.Timeline) as S1Nine)?.Of, swapped.Form(Parts.Steps) is S1Nine, swapped.Ink("timeline.step", "ink.primary") != good.Ink("timeline.step", "ink.primary"), swapped.Ink(Parts.Steps, "ink.primary"), swapped.Of(Parts.Timeline).Inset, swapped.Of(Parts.Steps).Inset), ("reel other 3", false, true, good.Ink("ink.primary"), 24, good.Of(Parts.Steps).Inset), "the swap");
        Equal(swapped.Ink(Parts.Timeline, "accent.fill"), good.Ink("accent.fill"), "what the other style does not say is the style's own"); Sequence(swapped.Swaps[Parts.Timeline], new[] { "other" });
        StyleLook refused = styles.Look("good", tokens, swaps: new Dictionary<string, string> { [Parts.Steps] = "other", [Parts.Timeline] = "heir" }); S1Same(refused, good, "a swap that the style does not offer"); Equal(said.Count, 2, string.Join(" | ", said)); said.Clear();
        // `plain` may be offered too; and a style of the other theme, or one that is gone, leaves the part as it was and says why.
        StyleLook host = styles.Look("host", tokens); StyleLook From(string other) => styles.Look("host", tokens, swaps: new Dictionary<string, string> { [Parts.Timeline] = other }); Equal((From("plain").Ink(Parts.Timeline, "ink.primary"), From("plain").Ink(Parts.Steps, "ink.primary"), said.Count), (plain.Ink("ink.primary"), host.Ink("ink.primary"), 0), "plain's part");
        foreach (var (other, why) in new[] { ("light", "light is not drawn for graphite"), ("gone", "there is no such style") }) { said.Clear(); S1Same(From(other), host, other); Check(said.Count == 1 && said[0].EndsWith(": " + why, StringComparison.Ordinal), string.Join(" | ", said)); }
        // Two styles that stand can be a mix of mixes together: then the part stays too.
        string mix(string ink, string end) => "\"inks\": {\"" + ink + "\": {\"mix\": [\"" + end + "\", \"ground.body\"], \"knob\": \"gridIntensity\", \"scale\": 0.5}}"; StyleResolver two = S1Styles(S1Of(("one", mix("ink.sign", "ground.read") + ", \"swaps\": {\"timeline\": [\"two\"]}"), ("two", mix("ink.off", "ink.sign"))), said); said.Clear(); StyleLook one = two.Look("one", tokens); Equal((two.Why("one"), two.Why("two")), (null, null)); S1Same(two.Look("one", tokens, swaps: new Dictionary<string, string> { [Parts.Timeline] = "two" }), one, "a mix of mixes");
        Sequence(said, new[] { "The style one keeps its own timeline: ink.off is a mix with ink.sign, which is a mix itself" }); Equal(one.Ink(Parts.Timeline, "ink.off"), plain.Ink("ink.off"));
    }

    // ----- whatever a file says -----

    // Mixes, names that stand for others, fallbacks in rings and swaps at random, in the styles and in `plain` itself: every name has an answer. A ring that
    // is followed ends the program, and with it this test.
    private static void S1NoFileEndsTheProgram()
    {
        var random = new Random(600); T Any<T>(IReadOnlyList<T> of) => of[random.Next(of.Count)]; bool In(double share) => random.NextDouble() < share; JsonArray Two(IReadOnlyList<string> of) { string a = Any(of), b = Any(of); while (b == a) b = Any(of); return new JsonArray(a, b); } string[] inks = S1Keys("inks"), tokens = S1Keys("tokens"), parts = { Parts.Timeline, Parts.Steps, "timeline.step" }; int answers = 0, stood = 0, refused = 0, swaps = 0, broken = 0, odd = 0, met = 0;
        string[] plainly = inks.Where(name => (string)S1File["tokens"]![(string)S1File["inks"]![name]!]!["means"]! != name).ToArray(), drawn = tokens.Where(name => S1File["tokens"]![name] is JsonObject).ToArray();
        for (int walk = 0; walk < 40; walk++)
        {
            // A few names, so that they meet; those that nobody draws today and the two inks that stand for them are always among them.
            string[] pool = Enumerable.Range(0, 5).Select(_ => Any(inks)).Concat(new[] { Any(plainly), Any(plainly), "ink.secondary", "ink.primary", "ground.control", "ground.icon" }).Distinct().ToArray(), ids = Enumerable.Range(0, 6).Select(at => "s" + at).ToArray(); double mixed = new[] { 0, .05, .2, .6 }[walk % 4];
            // Most mixes of a style are made of what it does not mix itself, so that it stands alone and meets the other ones' mixes as a fallback and as a swap.
            (JsonObject Inks, JsonObject High) Blocks()
            {
                string[] mixes = pool.Where(_ => In(mixed)).ToArray(), rest = pool.Except(mixes).ToArray();
                JsonNode One(string name) => mixes.Contains(name) ? new JsonObject { ["mix"] = Two(rest.Length > 1 && In(.9) ? rest : pool), ["knob"] = Any(ThemeFamily.KnobIds), ["scale"] = .5 } : In(.5) ? $"{Any(new[] { "red", "blue", "neutral" })}.{random.Next(12)}" : new JsonObject { ["L"] = random.NextDouble(), ["C"] = .3 * random.NextDouble(), ["h"] = 360 * random.NextDouble() };
                JsonObject Block() => new(pool.Where(_ => In(.5)).Select(name => KeyValuePair.Create(name, (JsonNode?)(In(.3) ? new JsonObject { ["dark"] = One(name), ["light"] = One(name) } : One(name))))); return (Block(), Block());
            }
            var files = ids.ToDictionary(id => id + "/style.json", id => { var (own, strong) = Blocks(); return (string?)new JsonObject { ["format"] = "magic600-style", ["version"] = 1, ["id"] = id, ["family"] = new JsonArray("graphite", "paper"), ["scheme"] = new JsonArray("dark", "light"), ["fallback"] = In(.5) ? Any(ids) : PlainStyle.Id, ["inks"] = own, ["high"] = strong, ["swaps"] = new JsonObject { ["timeline"] = new JsonArray(ids.Select(one => (JsonNode)one).ToArray()) } }.ToJsonString(); }, StringComparer.Ordinal);
            // Now and then it is `plain` that leads back to itself.
            if (walk % 5 == 4)
            {
                JsonObject plain = S1File; string[] few = Enumerable.Range(0, 6).Select(_ => Any(drawn)).Distinct().ToArray(), ends = walk % 2 == 0 ? few : drawn; foreach (string token in few.Take(walk % 2 == 0 ? 6 : 2)) { plain["tokens"]![token]!["ink"] = new JsonObject { ["mix"] = Two(ends), ["knob"] = "tone", ["scale"] = 1 }; plain["tokens"]![token]!["means"] = Any(inks); }
                foreach (string ink in pool) plain["inks"]![ink] = Any(few); files[S1Plain] = plain.ToJsonString();
            }
            var said = new List<string>(); StyleResolver styles = S1Styles(files, said, strict: false); if (walk % 5 == 4) { if (styles.Why(PlainStyle.Id) != null) broken++; else odd++; } if (styles.Why(PlainStyle.Id) is { } reason && !reason.Contains("is a mix with", StringComparison.Ordinal)) throw new Exception("plain is refused for another reason: " + reason);
            foreach (string id in ids.Append(PlainStyle.Id)) foreach (ThemeFamily theme in Themes()) foreach (bool high in new[] { false, true })
            {
                string other = Any(ids); said.Clear(); StyleLook look = styles.Look(id, new TokenSet(Design, theme, "compact", 1, null, null, high), swaps: new Dictionary<string, string> { ["timeline"] = other }); bool stands = styles.Why(id) == null; if (id != PlainStyle.Id) { if (stands) stood++; else refused++; if (stands && !said.Any(line => line.Contains("keeps its own timeline", StringComparison.Ordinal))) swaps++; if (stands && said.Any(line => line.Contains("keeps its own timeline: ", StringComparison.Ordinal) && line.Contains("is a mix with", StringComparison.Ordinal) && !line.Contains("cannot be used", StringComparison.Ordinal) && styles.Why(other) == null)) met++; }
                foreach (string part in parts) foreach (string name in inks.Concat(tokens)) { if (look.Ink(part, name) == TokenSet.MissingColour) throw new Exception($"walk {walk}, {id}, {part}: {name} has no colour, and nobody said so"); answers++; }
            }
        }
        Check(stood >= 100 && refused >= 100 && swaps >= 50 && broken >= 3 && odd >= 2 && met >= 5, $"the walk is too narrow: {stood} looks stood, {refused} were refused, {swaps} swaps were taken, {met} made a mix of mixes, and plain was broken {broken} times and only another one {odd} times"); Equal(answers, 40 * 7 * 4 * 3 * (95 + 166), "a name without an answer");
    }

    // What must not be taken for another thing (coordinator's read of S1): a preview, a lock, a conflict or an error, and the selection; and the classes among themselves. A conflict is a
    // case of state.invalid, and an error has its colour.
    private static readonly string[] S1Apart = { "state.preview", "mark.protected", "state.invalid", "severity.error", "mark.selected" }, S1Classes = { "class.1", "class.2", "class.3", "class.4", "class.5", "class.6", "class.overflow" };
    private static void S1WhatMustDifferDiffers()
    {
        // The limits are those of the sticker palettes, which the check of the colour table has too.
        Check(Repo("tools/design/colour_meanings.py").Contains(FormattableString.Invariant($"NEEDED, NEEDED_SIMULATED = {StickerPalette.Needed:.0##}, {StickerPalette.NeededSimulated:.0##}\n"), StringComparison.Ordinal), "the table's limits are others");
        JsonArray rows = JsonNode.Parse(Repo("docs/architecture/1.0/design/colour-meanings.json"))!["rows"]!.AsArray(); Sequence(S1Classes, rows.Where(row => (string?)row!["family"] == "classes").Select(row => (string)row!["id"]!)); Equal(rows.Where(row => ((string)row!["meaning"]!).Contains("conflict", StringComparison.Ordinal)).Select(row => (string)row!["id"]!).ToArray() is ["state.invalid"], true, "a conflict has a row of its own");
        (string, string)[] pairs = S1Apart.Concat(S1Classes).SelectMany((a, at) => S1Apart.Concat(S1Classes).Skip(at + 1).Select(b => (a, b))).Where(pair => S1Apart.Contains(pair.a) == S1Apart.Contains(pair.b) && pair is not ("state.invalid", "severity.error")).ToArray(); Equal(pairs.Length, 9 + 21);
        double Far(StyleLook look, string a, string b, string sight) => ColourMetric.Distance(ColourMetric.Simulate(look.Ink(a), sight), ColourMetric.Simulate(look.Ink(b), sight));
        ThemeFamily dark = Themes().Single(theme => theme.Scheme == "dark"); var tokens = new TokenSet(Design, dark, "compact", 1); StyleLook plain = S1Styles().Look(PlainStyle.Id, tokens);
        // Two that are one: both are plain's again, under every name that they have, the rest of the style stands, and it is said once.
        var said = new List<string>(); StyleResolver styles = S1Styles(S1Of(("same", "\"inks\": {\"state.preview\": \"red.8\", \"state.invalid\": \"red.8\", \"class.1\": \"blue.9\", \"class.2\": \"blue.9\", \"ink.primary\": \"blue.10\", \"state.stale\": \"red.8\"}"), ("heir", "\"fallback\": \"same\""), ("error", "\"inks\": {\"state.invalid\": \"red.7\", \"severity.error\": \"red.7\"}"), ("plains", "\"inks\": {\"mark.protected\": \"green.8\", \"state.invalid\": \"red.8\"}"), ("half", "\"inks\": {\"state.preview\": \"green.8\"}")), said);
        StyleLook same = styles.Look("same", tokens); styles.Look("same", tokens, true); Equal(said.Count, 2, string.Join(" | ", said)); Equal(styles.Why("same"), null);
        foreach (var (a, b) in new[] { ("state.preview", "state.invalid"), ("class.1", "class.2") }) { string line = said.Single(line => line.Contains(a, StringComparison.Ordinal)); Check(line.StartsWith("The style same ", StringComparison.Ordinal) && line.Contains(b, StringComparison.Ordinal) && !Regex.IsMatch(line, @"\.(\s|$)"), line); }
        foreach (string name in new[] { "state.preview", "pattern.preview", "state.invalid", "slot.tool.refused", "class.1", "class.2" }) Equal(same.Ink(name), plain.Ink(name), name); Check(same.Ink("ink.primary") != plain.Ink("ink.primary") && same.Ink("state.stale") == same.Tokens.Theme.Step("red", 8, tokens.Knobs).ToSrgb(), "the rest of the style is gone too");
        said.Clear(); StyleLook heir = styles.Look("heir", tokens); Equal((heir.Ink("state.preview"), said.Count, said.All(line => line.StartsWith("The style heir ", StringComparison.Ordinal))), (plain.Ink("state.preview"), 2, true), "what it takes from its fallback"); said.Clear();
        // An error may have the colour of what is refused. What is as close in plain, as green and red are without one kind of cone, is no fault of a style. One colour that comes too close to plain's is.
        Check(Far(plain, "mark.protected", "state.invalid", "deutan") < StickerPalette.NeededSimulated, "plain's lock and refusal are apart now, and the case below asks nothing"); Check(styles.Look("error", tokens).Ink("state.invalid") != plain.Ink("state.invalid") && styles.Look("plains", tokens).Ink("state.invalid") == plain.Ink("state.invalid") && said.Count == 0, string.Join(" | ", said));
        Equal((styles.Look("half", tokens).Ink("state.preview"), said.Count, said.FirstOrDefault()?.Contains("mark.protected", StringComparison.Ordinal)), (plain.Ink("state.preview"), 1, true), string.Join(" | ", said)); said.Clear();
        // The user's own colour is the user's.
        var mine = new Oklch(.7, .15, 25); Equal(styles.Look("half", new TokenSet(Design, dark, "compact", 1, null, new Dictionary<string, Oklch> { ["state.preview"] = mine })).Ink("state.preview"), mine.ToSrgb());
        // At random: no two of them are ever closer than the limit, or than plain has them where plain is closer, in any sight, theme or contrast, and a colour that is not the style's is named.
        var random = new Random(52); int kept = 0, taken = 0;
        for (int turn = 0; turn < 30; turn++)
        {
            string Some(double share) => string.Join(", ", S1Apart.Concat(S1Classes).Where(_ => random.NextDouble() < share).Select(name => FormattableString.Invariant($$"""\"{{name}}\": {\"L\": {{.45 + .45 * random.NextDouble():0.###}}, \"C\": {{.05 + .15 * random.NextDouble():0.###}}, \"h\": {{random.Next(360)}}}""").Replace("\\\"", "\"", StringComparison.Ordinal))); string inks = Some(turn % 3 == 0 ? .25 : .6), high = Some(.2); ThemeFamily theme = Themes()[turn % 2];
            foreach (bool on in new[] { false, true })
            {
                var with = new TokenSet(Design, theme, "compact", 1, null, null, on); said.Clear(); StyleLook look = S1Styles(new Dictionary<string, string?> { ["wild/style.json"] = S1Style("wild", $"\"inks\": {{{inks}}}, \"high\": {{{high}}}", theme.Id, theme.Scheme) }, said).Look("wild", with), today = S1Styles().Look(PlainStyle.Id, with); Equal(look.Name, "wild");
                foreach (var (a, b) in pairs) foreach (string sight in ColourMetric.Visions) Check(Far(look, a, b, sight) >= Math.Min(sight == "normal" ? StickerPalette.Needed : StickerPalette.NeededSimulated, Far(today, a, b, sight)), $"{turn}: {a} and {b} are {Far(look, a, b, sight):0.000} apart in {sight} sight");
                JsonNode file = JsonNode.Parse("{" + inks + "}")!; foreach (string name in S1Apart.Concat(S1Classes)) if (file[name] != null) { bool own = look.Ink(name) != today.Ink(name); if (own) kept++; else taken++; Check(own != said.Any(line => Regex.IsMatch(line, $@"\b{Regex.Escape(name)}\b")) || own, $"{turn}: {name} is plain's, and nobody said so"); }
            }
        }
        Check(kept >= 50 && taken >= 50, $"{kept} colours were kept and {taken} taken from plain");
    }

    // A file that is too large is not even read, and one of a folder that is none is not there.
    private static void S1AFileHasItsLimits()
    {
        string folder = Path.Combine(Path.GetTempPath(), "s1-" + Guid.NewGuid().ToString("N")); void Put(string id, string text) { Directory.CreateDirectory(Path.Combine(folder, "styles", id)); File.WriteAllText(Path.Combine(folder, "styles", id, "style.json"), text); }
        try
        {
            Put(PlainStyle.Id, S1Text); Put("small", S1Style("small", "")); Put("large", S1Style("large", "") + new string(' ', 256 * 1024)); var said = new List<string>(); var styles = new StyleResolver(folder, Design, Themes()) { Report = said.Add }; TokenSet tokens = S1Ways().First().Tokens;
            Sequence(styles.Ids, new[] { PlainStyle.Id, "large", "small" });
            // Nobody else may read this one meanwhile, so that whoever opens it before it is measured says something else.
            using FileStream held = new(Path.Combine(folder, "styles", "large", "style.json"), FileMode.Open, FileAccess.ReadWrite, FileShare.None); Equal((styles.Look("small", tokens).Name, said.Count, styles.Look("large", tokens).Name, said.Count), ("small", 0, PlainStyle.Id, 1)); Equal(styles.Why("large"), "large/style.json is larger than 256 KB"); held.Dispose(); Check(S1Text.Length * 4 < 256 * 1024, "plain itself comes near the limit");
            // What the format page shows as an example is a style that stands.
            string example = Regex.Match(Repo("docs/progress/1.0/k2-style-format.md").Replace("\r", "", StringComparison.Ordinal), "```json\n(.*?)```", RegexOptions.Singleline).Groups[1].Value; StyleResolver page = S1Styles(new Dictionary<string, string?> { ["paper-bold/style.json"] = example, ["paper-bold/scenes/commit.json"] = "{}" }); Equal(page.Look("paper-bold", tokens).Name, "paper-bold", page.Why("paper-bold") ?? "");
        }
        finally { Directory.Delete(folder, true); }
    }

    // What a part asks each time that it draws costs no memory after the first time, in a style with swaps too, for a pane that is no part, and for a wrong name.
    private static void S1AskingAgainMakesNothing()
    {
        var files = new Dictionary<string, string?>(StringComparer.Ordinal) { ["good/style.json"] = S1Style("good", S1Rich), ["good/scenes/commit.json"] = "{}", ["other/style.json"] = S1Style("other", "\"inks\": {\"ink.primary\": \"red.8\"}") }; TokenSet tokens = S1Ways().First().Tokens;
        string[] inks = S1Keys("inks").Concat(S1Keys("tokens")).Append("ink.primry").ToArray(), sizes = S1Keys("metrics").Append("space.9").ToArray(), fonts = S1Keys("type").Concat(S1Keys("steps")).Append("subtitle").ToArray(), moves = S1Keys("moves").Append("mount.opens").ToArray(), parts = S1Keys("parts").Concat(new[] { "timeline.step", "program.own", "history.view" }).ToArray(); TextRole[] roles = Enum.GetValues<TextRole>();
        foreach (string? broken in new[] { null, "{" })
        {
            if (broken != null) files[S1Plain] = broken; StyleResolver styles = S1Styles(files, new List<string>(), strict: false); styles.Makers["nine"] = styles.Makers["disc-mount"] = (_, _, look) => new S1Nine(look.Name);
            foreach (StyleLook look in new[] { styles.Look(PlainStyle.Id, tokens), styles.Look("good", tokens), styles.Look("good", tokens, swaps: new Dictionary<string, string> { ["timeline"] = "other" }) })
            {
                double sum = 0;
                long Asked(int times, string what)
                {
                    long before = GC.GetAllocatedBytesForCurrentThread();
                    for (int i = 0; i < times; i++)
                    {
                        if (what == "Ink") { foreach (string name in inks) { sum += look.Ink(name).R; sum += look.Ink("timeline.step", name).R; } }
                        else if (what == "Size") { foreach (string name in sizes) sum += look.Size(name); }
                        else if (what == "Type") { foreach (string name in fonts) sum += look.Type(name).Size; foreach (TextRole role in roles) sum += look.Type(role).Size + look.Spacing(role); }
                        else if (what == "Move") { foreach (string name in moves) sum += look.Move(name).Ms; }
                        else if (what == "parts") { foreach (string name in parts) { sum += look.Of(name).Gap; sum += look.Form(name) == null ? 1 : 0; sum += look.Ink(name, "ink.primary").G; } }
                        else { sum += look.Corner.Length + look.Below.Count + look.Above.Count + look.Swaps.Count; sum += look.Lines ? 1 : 0; sum += look.Name.Length; }
                    }
                    return GC.GetAllocatedBytesForCurrentThread() - before;
                }
                foreach (string what in new[] { "Ink", "Size", "Type", "Move", "parts", "the rest" }) { Asked(1, what); Equal(Asked(50, what), 0L, $"{look.Name}{(broken == null ? "" : ", built in")}: bytes for {what}"); }
            }
        }
    }
}
