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

/// <summary>
/// A level of the ladder: its heading, its card (the skill line), what it discloses, its fixture, the sources of the
/// sequence's arrows into it, and its reward's surface if it has one. A source is a level of the ladder or a step of
/// the language path (S1 to S7).
/// </summary>
public sealed record LearnLevel(string Id, string Name, string Card, string Layout, IReadOnlyList<string> Keys, string? Fixture, IReadOnlyList<string> After, LearnReward? Reward);

/// <summary>
/// The surface that shows a level's reward on its card (ADR-D03.35; E8): the slot the learning sequence proposes for
/// it, and the words that say what the reward is. The slot is a name only; nothing is drawn for it yet.
/// </summary>
public sealed record LearnReward(string Slot, string Words);

public enum LearnAnswerKind { Value, Predicate }

/// <summary>
/// A level's fixture: a recorded state at a recorded digest, a task and its answer. A fixture whose surface sample mode
/// does not build has no state and names the row that blocks it; it is counted as not built, never checked.
/// </summary>
// Also: other spellings of a value answer's reading (the acceptance run of 8 December 2026: lv5-wanted's "at p1188"
// failed three agents who answered the place "p1188").
public sealed record LearnFixture(string Id, string Level, string? State, string? Digest, string? Task,
    LearnAnswerKind Kind, string? Value, IReadOnlyDictionary<string, string> Predicate, string? Blocked,
    IReadOnlyList<string>? Also = null)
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

/// <summary>
/// The words of a node's two marks, from levels.json. Each mark has a fixed place (ADR-D03.45): the first reads open
/// or passed, and the second reads transferred or "not measured".
/// </summary>
public sealed record LearnMarks(string Open, string Passed, string Transferred, string NotMeasured);

/// <summary>A node of the ladder's sequence diagram: a level, its column and its row.</summary>
public sealed record LearnNode(string Level, int Column, int Row);

/// <summary>An arrow of the diagram, from one level to another: the order in which cards are offered.</summary>
public sealed record LearnArrow(string From, string To);

// ADR-D03.45 (E7; T5-Q1 (2); D03-L-03): the ladder as a sequence diagram, laid out by rank. A level's column is one
// more than the last column of the levels it comes after, and 0 when it comes after none; its row is its turn in that
// column, in the file's order. There is no rule against crossings beyond that order. An arrow joins two levels. A
// source that is no level of the ladder is a step of the language path: it has no node here, and the level's node
// names it in words. The layout reads the arrows alone, so nothing a learner does moves a node, and an arrow is the
// order in which cards are offered, never a gate (the sequence's rule R1).
public sealed class LearnDiagram
{
    private readonly Dictionary<string, LearnNode> byLevel = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string[]> outside = new(StringComparer.Ordinal);

    /// <summary>One node for each level, in the file's order.</summary>
    public IReadOnlyList<LearnNode> Nodes { get; }
    /// <summary>The arrows between levels, by the level they end at in the file's order, then in its list's order.</summary>
    public IReadOnlyList<LearnArrow> Arrows { get; }
    public int Columns { get; }
    public int Rows { get; }

    public LearnDiagram(IReadOnlyList<LearnLevel> levels)
    {
        var known = new Dictionary<string, LearnLevel>(StringComparer.Ordinal);
        foreach (LearnLevel level in levels) known[level.Id] = level;
        var column = new Dictionary<string, int>(StringComparer.Ordinal);
        var walking = new HashSet<string>(StringComparer.Ordinal);
        int Rank(LearnLevel level)
        {
            if (column.TryGetValue(level.Id, out int have)) return have;
            if (!walking.Add(level.Id)) throw J.Error(level.Id, "the arrows come back to this level");
            int rank = 0;
            foreach (string source in level.After)
                if (known.TryGetValue(source, out LearnLevel? from)) rank = Math.Max(rank, Rank(from) + 1);
            walking.Remove(level.Id);
            return column[level.Id] = rank;
        }
        var nodes = new List<LearnNode>(); var arrows = new List<LearnArrow>(); var taken = new Dictionary<int, int>();
        foreach (LearnLevel level in levels)
        {
            int at = Rank(level);
            taken.TryGetValue(at, out int row); taken[at] = row + 1;
            var node = new LearnNode(level.Id, at, row);
            nodes.Add(node); byLevel[level.Id] = node;
            arrows.AddRange(level.After.Where(known.ContainsKey).Select(source => new LearnArrow(source, level.Id)));
            outside[level.Id] = level.After.Where(source => !known.ContainsKey(source)).ToArray();
        }
        Nodes = nodes.AsReadOnly(); Arrows = arrows.AsReadOnly();
        Columns = taken.Count == 0 ? 0 : taken.Keys.Max() + 1; Rows = taken.Count == 0 ? 0 : taken.Values.Max();
    }

    public LearnNode? Node(string level) => byLevel.GetValueOrDefault(level);

    /// <summary>The steps of the language path a level comes after: the sources of its arrows that have no node here.</summary>
    public IReadOnlyList<string> Outside(string level) => outside.TryGetValue(level, out string[]? steps) ? steps : Array.Empty<string>();
}

public sealed class LearnLadder
{
    public const string LevelsFile = "levels.json", FixturesFile = "fixtures.json", ProgressFile = "progress.json";
    /// <summary>The reward surfaces the learning sequence proposes (its section 6): two content rewards and one moment.</summary>
    public static readonly IReadOnlyList<string> RewardSlots = new[] { "reward.unlock.first_insertion", "reward.unlock.first_block", "moment.whole_puzzle" };
    public const string RewardWord = "Reward: ";
    public const string LevelsFormat = "magic600-d03-levels/2", FixturesFormat = "magic600-d03-fixtures/1",
        ProgressFormat = "magic600-d03-progress/1";
    public const int CardWords = HelpCatalog.CardWords;

    private readonly Dictionary<string, LearnLevel> byId = new(StringComparer.Ordinal);
    private readonly Dictionary<string, LearnFixture> fixtures = new(StringComparer.Ordinal);
    private readonly HashSet<string> passed = new(StringComparer.Ordinal), transferred = new(StringComparer.Ordinal);

    public IReadOnlyList<LearnLevel> Levels { get; }
    public IReadOnlyDictionary<string, LearnFixture> Fixtures => fixtures;
    public LearnMarks Marks { get; }
    /// <summary>The ladder as a sequence diagram (E7): the levels by rank, joined by the sequence's arrows.</summary>
    public LearnDiagram Diagram { get; }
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
            J.Keys(marks, "marks", "open", "passed", "transferred", "not_measured");
            Marks = new LearnMarks(J.Text(marks, "open"), J.Text(marks, "passed"), J.Text(marks, "transferred"), J.Text(marks, "not_measured"));
            var levels = new List<LearnLevel>();
            foreach (JsonElement row in Items(root, "levels"))
            {
                J.Keys(row, "level", "id", "name", "card", "discloses", "fixture", "after", "reward");
                string id = J.Text(row, "id");
                JsonElement discloses = row.GetProperty("discloses");
                J.Keys(discloses, id, "layout", "keys");
                string[] keys = Items(discloses, "keys", allowEmpty: true).Select(key => J.String(key, id)).ToArray();
                if (keys.Distinct(StringComparer.Ordinal).Count() != keys.Length) throw J.Error(id, "a disclosed row repeats");
                string card = J.Text(row, "card");
                if (Words(card) > CardWords) throw J.Error(id, $"the card has more than {CardWords} words");
                string[] after = Items(row, "after", allowEmpty: true).Select(source => J.String(source, id)).ToArray();
                if (after.Distinct(StringComparer.Ordinal).Count() != after.Length) throw J.Error(id, "an arrow repeats");
                LearnReward? reward = null;
                if (row.GetProperty("reward") is { ValueKind: not JsonValueKind.Null } prize)
                {
                    J.Keys(prize, id, "slot", "words");
                    reward = new LearnReward(J.Text(prize, "slot"), J.Text(prize, "words"));
                    if (!RewardSlots.Contains(reward.Slot)) throw J.Error(id, reward.Slot + " is no reward surface");
                    if (levels.Any(other => other.Reward?.Slot == reward.Slot)) throw J.Error(id, reward.Slot + " is another level's surface");
                }
                var level = new LearnLevel(id, J.Text(row, "name"), card, J.Text(discloses, "layout"), keys,
                    Optional(row.GetProperty("fixture"), id), after, reward);
                if (!byId.TryAdd(id, level)) throw J.Error(id, "repeated level");
                levels.Add(level);
            }
            Levels = levels.AsReadOnly();
            // E7: an arrow comes from a level of this file or from a step of the language path, which has its own file.
            foreach (LearnLevel level in levels)
                foreach (string source in level.After)
                    if (!byId.ContainsKey(source) && !LanguageStep(source))
                        throw J.Error(level.Id, source + " is no level here and no step of the language path");
            Diagram = new LearnDiagram(Levels);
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
                J.Keys(answer, id, answer.TryGetProperty("also", out _) ? new[] { "kind", "value", "also" } : new[] { "kind", "value" });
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
                var also = new List<string>();
                if (answer.TryGetProperty("also", out JsonElement forms))
                {
                    if (kind != LearnAnswerKind.Value || forms.ValueKind != JsonValueKind.Array || forms.GetArrayLength() == 0)
                        throw J.Error(id, "also lists other spellings of a value answer");
                    foreach (JsonElement form in forms.EnumerateArray()) also.Add(Scalar(form, id));
                }
                var fixture = new LearnFixture(id, level, state, digest, J.Text(row, "task"), kind,
                    kind == LearnAnswerKind.Value ? Scalar(value, id) : null, predicate, blocked, also.Count > 0 ? also : null);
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

    /// <summary>M2's start (Fable's answer): the levels the store marks passed start opened and used in the key map's
    /// disclosure, so opening their cards again marks nothing as new; the levels not passed stay unopened, and only what
    /// is opened during the session shows as new. ADR-D03 A12 (ADR-D03.46): a key no level opened shows its label as it
    /// is, so the rows no level names need no opening here (part 1's O1 workaround is gone). The host calls it once,
    /// with the key map's bindings.</summary>
    public void StartDisclosure(KeyDisclosure disclosure, IEnumerable<Binding> bindings)
    {
        IReadOnlyList<Binding> all = bindings.ToList();
        var commands = new HashSet<string>(Levels.Where(level => Passed(level.Id)).SelectMany(level => level.Keys), StringComparer.Ordinal);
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

    /// <summary>
    /// The reward's line on a level's card (ADR-D03.35; E8): what the reward is, in place; null for a level with none.
    /// It is words on a card: reading it earns nothing. [K2: the learning store records the occasion, and the content
    /// it opens is the theory book's.]
    /// </summary>
    public string? RewardLine(string level) => Level(level)?.Reward is { } reward ? RewardWord + reward.Words : null;

    /// <summary>
    /// The words in a node's two fixed places (ADR-D03.45): open or passed, then transferred or "not measured". The
    /// sample store measures no transfer, so a level it does not list reads "not measured". [K2: the learning store
    /// tells "not transferred" from "not measured".]
    /// </summary>
    public (string Passed, string Transferred) FixedMarks(string level) =>
        (Passed(level) ? Marks.Passed : Marks.Open, Transferred(level) ? Marks.Transferred : Marks.NotMeasured);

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

    /// <summary>K2 P2: the practice copy was left, so no level's fixture is open. What was passed stays.</summary>
    public void Leave()
    {
        if (OpenFixture == null) return;
        OpenFixture = null;
        Changed?.Invoke();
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
            ? reading.Value is { } said && (Same(said, fixture.Value!) || (fixture.Also?.Any(form => Same(said, form)) ?? false))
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

    // A step of the language path: S1 to S7, the steps of learning-path.json, and no other.
    public const int LanguageSteps = 7;
    private static bool LanguageStep(string id) => id.Length == 2 && id[0] == 'S' && id[1] >= '1' && id[1] - '0' <= LanguageSteps;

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
