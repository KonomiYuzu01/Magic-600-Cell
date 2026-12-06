using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// ADR-D03's Learn ladder (build framework, part 1, steps E1 to E3; provisional choices PV-1, PV-2 and PV-4). The data
// is tools/looklab/data/learn/: levels.json (the ladder, from the level-game learning sequence word for word),
// fixtures.json (one recorded state per level whose surface exists in sample mode) and progress.json (the sample
// store's start). A level discloses and never enables (the sequence's rule R1): nothing here gates a command, a panel,
// a layout or a commit. The two marks change only after a check (passed) or from the store (transferred), and a check
// reads what the learner read: it never names a move and never shows what to do next (rule R5, B-7).

/// <summary>A level of the ladder: its heading, its card (the skill line), what it discloses, and its fixture.</summary>
public sealed record LearnLevel(string Id, string Name, string Card, string Layout, IReadOnlyList<string> Keys, string? Fixture);

public enum LearnAnswerKind { Value, Predicate }

/// <summary>
/// A level's fixture: a recorded state at a recorded digest, a task and its answer. A fixture whose surface sample mode
/// does not build has no state and names the row that blocks it; it is counted as not built, never checked.
/// </summary>
public sealed record LearnFixture(string Id, string Level, string? State, string? Digest, string? Task,
    LearnAnswerKind Kind, string? Value, IReadOnlyDictionary<string, string> Predicate, string? Blocked)
{
    public bool Built => State != null;
}

/// <summary>What the learner read: a value, or the fields a read-side check reads from the state.</summary>
public sealed record LearnReading(string? Value, IReadOnlyDictionary<string, string> Fields)
{
    public static LearnReading Of(string value) => new(value, new Dictionary<string, string>());
    public static LearnReading State(IReadOnlyDictionary<string, string> fields) => new(null, fields);
}

/// <summary>A check's result. It carries the level, the fixture and the outcome only: never a move, never a hint.</summary>
public sealed record LearnCheck(string Level, string Fixture, bool Passed);

/// <summary>The words of a row's two marks, from levels.json.</summary>
public sealed record LearnMarks(string Open, string Passed, string Transferred);

public sealed class LearnLadder
{
    public const string LevelsFile = "levels.json", FixturesFile = "fixtures.json", ProgressFile = "progress.json";
    public const string LevelsFormat = "magic600-d03-levels/1", FixturesFormat = "magic600-d03-fixtures/1",
        ProgressFormat = "magic600-d03-progress/1";
    public const int CardWords = HelpCatalog.CardWords;

    private readonly Dictionary<string, LearnLevel> byId = new(StringComparer.Ordinal);
    private readonly Dictionary<string, LearnFixture> fixtures = new(StringComparer.Ordinal);
    private readonly HashSet<string> passed = new(StringComparer.Ordinal), transferred = new(StringComparer.Ordinal);

    public IReadOnlyList<LearnLevel> Levels { get; }
    public IReadOnlyDictionary<string, LearnFixture> Fixtures => fixtures;
    public LearnMarks Marks { get; }
    /// <summary>The level whose card is open, or null. Opening a card is a view; it changes no mark.</summary>
    public LearnLevel? Selected { get; private set; }
    /// <summary>The fixture Try opened last, or null. Opening one is a view of its task; it changes no mark.</summary>
    public LearnFixture? OpenFixture { get; private set; }
    /// <summary>The last check's result, or null before the first.</summary>
    public LearnCheck? LastCheck { get; private set; }
    public event Action? Changed;

    /// <summary>Reads the three files of a learn folder.</summary>
    public static LearnLadder Load(string folder) => new(File.ReadAllText(Path.Combine(folder, LevelsFile)),
        File.ReadAllText(Path.Combine(folder, FixturesFile)), File.ReadAllText(Path.Combine(folder, ProgressFile)));

    /// <summary>
    /// The learn folder beside a design folder (tools/looklab/data/learn beside data/design; the shell stages learn/
    /// beside design/), or null when that folder holds no ladder. The ladder is part of the build only once E1 adds it.
    /// </summary>
    public static string? FolderBeside(string designFolder)
    {
        string folder = Path.Combine(Path.GetDirectoryName(Path.GetFullPath(designFolder.TrimEnd('/', '\\'))) ?? "", "learn");
        return File.Exists(Path.Combine(folder, LevelsFile)) ? folder : null;
    }

    public LearnLadder(string levelsText, string fixturesText, string progressText)
    {
        using (JsonDocument document = J.Parse(levelsText))
        {
            JsonElement root = Root(document, LevelsFormat, "note", "marks", "levels");
            JsonElement marks = root.GetProperty("marks");
            J.Keys(marks, "marks", "open", "passed", "transferred");
            Marks = new LearnMarks(J.Text(marks, "open"), J.Text(marks, "passed"), J.Text(marks, "transferred"));
            var levels = new List<LearnLevel>();
            foreach (JsonElement row in Items(root, "levels"))
            {
                J.Keys(row, "level", "id", "name", "card", "discloses", "fixture");
                string id = J.Text(row, "id");
                JsonElement discloses = row.GetProperty("discloses");
                J.Keys(discloses, id, "layout", "keys");
                string[] keys = Items(discloses, "keys", allowEmpty: true).Select(key => J.String(key, id)).ToArray();
                if (keys.Distinct(StringComparer.Ordinal).Count() != keys.Length) throw J.Error(id, "a disclosed row repeats");
                string card = J.Text(row, "card");
                if (Words(card) > CardWords) throw J.Error(id, $"the card has more than {CardWords} words");
                var level = new LearnLevel(id, J.Text(row, "name"), card, J.Text(discloses, "layout"), keys,
                    Optional(row.GetProperty("fixture"), id));
                if (!byId.TryAdd(id, level)) throw J.Error(id, "repeated level");
                levels.Add(level);
            }
            Levels = levels.AsReadOnly();
        }
        using (JsonDocument document = J.Parse(fixturesText))
        {
            JsonElement root = Root(document, FixturesFormat, "note", "fixtures");
            foreach (JsonElement row in Items(root, "fixtures", allowEmpty: true))
            {
                string id = J.Text(row, "id");
                J.Keys(row, id, row.TryGetProperty("blocked", out _)
                    ? new[] { "id", "level", "state", "digest", "task", "answer", "blocked" }
                    : new[] { "id", "level", "state", "digest", "task", "answer" });
                string level = J.Text(row, "level");
                if (!byId.ContainsKey(level)) throw J.Error(id, "names no level of the ladder");
                string? state = Optional(row.GetProperty("state"), id), digest = Optional(row.GetProperty("digest"), id);
                string? blocked = row.TryGetProperty("blocked", out JsonElement reason) ? J.String(reason, id) : null;
                if ((state == null) != (blocked != null)) throw J.Error(id, "a fixture has a state, or names the row that blocks it");
                if ((state == null) != (digest == null)) throw J.Error(id, "a state comes with its digest");
                // A blocked fixture has no task and no answer: nothing can be asked of it until its row is built.
                if (blocked != null)
                {
                    if (row.GetProperty("task").ValueKind != JsonValueKind.Null || row.GetProperty("answer").ValueKind != JsonValueKind.Null)
                        throw J.Error(id, "a blocked fixture has no task and no answer");
                    if (!fixtures.TryAdd(id, new LearnFixture(id, level, null, null, null, LearnAnswerKind.Value, null,
                        new Dictionary<string, string>(), blocked))) throw J.Error(id, "repeated fixture");
                    continue;
                }
                JsonElement answer = row.GetProperty("answer");
                J.Keys(answer, id, "kind", "value");
                LearnAnswerKind kind = J.Text(answer, "kind") switch
                {
                    "value" => LearnAnswerKind.Value,
                    "predicate" => LearnAnswerKind.Predicate,
                    _ => throw J.Error(id, "an answer is a value or a predicate"),
                };
                JsonElement value = answer.GetProperty("value");
                var predicate = new Dictionary<string, string>(StringComparer.Ordinal);
                if (kind == LearnAnswerKind.Predicate)
                    foreach (JsonProperty field in J.Map(value, id)) predicate.Add(field.Name, Scalar(field.Value, id));
                var fixture = new LearnFixture(id, level, state, digest, J.Text(row, "task"), kind,
                    kind == LearnAnswerKind.Value ? Scalar(value, id) : null, predicate, blocked);
                if (kind == LearnAnswerKind.Predicate && predicate.Count == 0) throw J.Error(id, "a predicate reads at least one field");
                if (!fixtures.TryAdd(id, fixture)) throw J.Error(id, "repeated fixture");
            }
            // A level names the fixture Try opens, one of its own; it may own more, each a unit of the run.
            foreach (LearnLevel level in Levels)
                if (level.Fixture != null && (!fixtures.TryGetValue(level.Fixture, out LearnFixture? named) || named.Level != level.Id))
                    throw J.Error(level.Id, "names no fixture of its own");
        }
        using (JsonDocument document = J.Parse(progressText))
        {
            JsonElement root = Root(document, ProgressFormat, "note", "passed", "transferred");
            foreach (var (name, set) in new[] { ("passed", passed), ("transferred", transferred) })
                foreach (JsonElement id in Items(root, name, allowEmpty: true))
                {
                    string level = J.String(id, name);
                    if (!byId.ContainsKey(level) || !set.Add(level)) throw J.Error(name, "unknown or repeated level " + level);
                }
        }
    }

    public LearnLevel? Level(string id) => byId.GetValueOrDefault(id);

    /// <summary>M2's start (Fable's answer): the levels the store marks passed, and every bound row that no level names
    /// (O1), start opened and used in the key map's disclosure, so their bound keys read quiet; the levels not passed
    /// stay unopened, and only what is opened during the session shows as new. The host calls it once, with the key
    /// map's bindings.</summary>
    public void StartDisclosure(KeyDisclosure disclosure, IEnumerable<Binding> bindings)
    {
        // O1 (Fable's closure check): a bound row that no level's discloses.keys names can never be opened by a card,
        // so it starts opened and used too, for every profile; only the rows the levels name wait for their level.
        IReadOnlyList<Binding> all = bindings.ToList();
        var named = new HashSet<string>(Levels.SelectMany(level => level.Keys), StringComparer.Ordinal);
        var commands = new HashSet<string>(Levels.Where(level => Passed(level.Id)).SelectMany(level => level.Keys), StringComparer.Ordinal);
        foreach (Binding binding in all)
            if (!named.Contains(binding.Command)) commands.Add(binding.Command);
        if (commands.Count == 0) return;
        disclosure.Open(commands);
        foreach (Binding binding in all)
            if (commands.Contains(binding.Command)) disclosure.Use(binding.Key);
    }

    /// <summary>CS M2: a level opens its commands' keys (its discloses.keys) in the key map's disclosure, when its card
    /// is opened or it is tried; an unknown level opens nothing. Disclosure shows keys and never enables a row (R1).</summary>
    public void Disclose(KeyDisclosure disclosure, string id)
    {
        if (Level(id) is { } level) disclosure.Open(level.Keys);
    }

    public bool Passed(string level) => passed.Contains(level);
    public bool Transferred(string level) => transferred.Contains(level);

    /// <summary>The words a row's marks show: passed and transferred where they hold, else open.</summary>
    public IReadOnlyList<string> MarkWords(string level)
    {
        var words = new List<string>();
        if (Passed(level)) words.Add(Marks.Passed);
        if (Transferred(level)) words.Add(Marks.Transferred);
        if (words.Count == 0) words.Add(Marks.Open);
        return words;
    }

    /// <summary>Opens a level's card; answers false for an unknown level. No mark changes.</summary>
    public bool Select(string id)
    {
        if (!byId.TryGetValue(id, out LearnLevel? level)) return false;
        Selected = level;
        Changed?.Invoke();
        return true;
    }

    /// <summary>
    /// Try (PV-1): opens the level's card and its fixture, if it has a built one; answers false for an unknown level.
    /// The host runs session.practice first. A level with no fixture opens its card only; a blocked fixture never opens.
    /// </summary>
    public bool Try(string id)
    {
        if (!byId.TryGetValue(id, out LearnLevel? level)) return false;
        Selected = level;
        OpenFixture = level.Fixture is { } named && fixtures[named] is { Built: true } fixture ? fixture : null;
        Changed?.Invoke();
        return true;
    }

    /// <summary>The fixture that blocks Try on this level, or null when Try can run (a built fixture, or none).</summary>
    public LearnFixture? Blocked(string id) =>
        byId.TryGetValue(id, out LearnLevel? level) && level.Fixture is { } named && !fixtures[named].Built ? fixtures[named] : null;

    /// <summary>
    /// Compares a reading with a fixture's answer. A pass marks the fixture's level passed; a miss changes no mark. A
    /// fixture that is unknown or not built answers null: no check ran.
    /// </summary>
    public LearnCheck? Check(string fixtureId, LearnReading reading)
    {
        if (!fixtures.TryGetValue(fixtureId, out LearnFixture? fixture) || !fixture.Built) return null;
        bool ok = fixture.Kind == LearnAnswerKind.Value
            ? reading.Value != null && Same(reading.Value, fixture.Value!)
            : fixture.Predicate.All(field => reading.Fields.TryGetValue(field.Key, out string? read) && read != null && Same(read, field.Value));
        if (ok) passed.Add(fixture.Level);
        LastCheck = new LearnCheck(fixture.Level, fixture.Id, ok);
        Changed?.Invoke();
        return LastCheck;
    }

    /// <summary>Two readings are the same text after trimming, or the same whole number.</summary>
    private static bool Same(string read, string answer)
    {
        string a = read.Trim(), b = answer.Trim();
        return string.Equals(a, b, StringComparison.Ordinal) ||
            long.TryParse(a, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out long x) &&
            long.TryParse(b, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out long y) && x == y;
    }

    public static int Words(string text) => text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries).Length;

    private static JsonElement Root(JsonDocument document, string format, params string[] keys)
    {
        JsonElement root = document.RootElement;
        J.Keys(root, "document", new[] { "format" }.Concat(keys).ToArray());
        return J.Text(root, "format") == format ? root : throw J.Error("format", "expected " + format);
    }

    private static IEnumerable<JsonElement> Items(JsonElement parent, string id, bool allowEmpty = false)
    {
        JsonElement list = parent.GetProperty(id);
        if (list.ValueKind != JsonValueKind.Array || (!allowEmpty && list.GetArrayLength() == 0))
            throw J.Error(id, allowEmpty ? "expected a list" : "expected a nonempty list");
        return list.EnumerateArray().ToArray();
    }

    private static string? Optional(JsonElement value, string id) =>
        value.ValueKind == JsonValueKind.Null ? null : J.String(value, id);

    private static string Scalar(JsonElement value, string id) => value.ValueKind switch
    {
        JsonValueKind.String => J.String(value, id),
        JsonValueKind.Number => value.GetRawText(),
        JsonValueKind.True => "true",
        JsonValueKind.False => "false",
        _ => throw J.Error(id, "an answer's value is text, a number or true or false"),
    };
}
