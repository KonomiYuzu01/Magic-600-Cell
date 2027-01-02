using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// Window package P6, P6.27 (the owner's rulings of 2 and 3 October 2026): the four constructions of the last buffer. The solver names the construction and every
// value of it. The program picks none, orders the values by their numbers alone, and says of none that it fits. Of the puzzle as it stands it says one thing:
// whether the piece of each buffer is home. The engine's half is rust/c600-command/src/layer/endgame.rs.

public sealed record LastFamily(string Id, string Name, IReadOnlyList<string> Values, string Does);

// What the solver can name at a position (endgame.choices): the two buffers of its orbit, and every element of the group there.
public sealed record LastChoices(int Orbit, int Position, IReadOnlyList<int> Buffers, IReadOnlyList<IReadOnlyList<int>> Elements);
public sealed record LastWord(IReadOnlyList<int> Letters, int? Next, long Turns);
public sealed record LastKept(IReadOnlyDictionary<string, IReadOnlyDictionary<string, JsonElement>> Values);

// The engine's check of one construction (endgame.check): what the whole word does in the whole puzzle.
public sealed record LastCheck(long Turns, string Recipe, int Pairs, bool NothingMoves, bool PlacesKept, IReadOnlyDictionary<int, long> Beside)
{
    public static LastCheck Read(JsonElement value)
    {
        JsonElement checks = value.GetProperty("checks"); if (!checks.GetProperty("effect").GetBoolean()) throw J.Error("checks", "an answer without the effect that the construction has");
        return new(value.GetProperty("turns").GetInt64(), value.GetProperty("recipe").GetRawText(), value.GetProperty("pairs").GetArrayLength(), checks.GetProperty("nothing_moves").GetBoolean(), checks.GetProperty("places_kept").GetBoolean(),
            MacroVerdict.Support(value.GetProperty("collateral"))!);
    }
    public IReadOnlyList<string> Lines => ["The engine played the whole word: it does what the construction says", NothingMoves ? "In its orbit it does nothing at all" : $"In its orbit {SolveHistory.Counted(Pairs, "sticker")} go elsewhere, and {(PlacesKept ? "every piece stays at its place" : "pieces change places")}",
        Beside.Count == 0 ? "It moves no other orbit" : "It also moves " + string.Join(", ", Beside.Select(one => $"{(one.Key < 0 ? "centres" : OrbitAtlas.Name(one.Key))} ({SolveHistory.Counted(one.Value, "piece")})"))];
}

public sealed class LastBuffer
{
    public const string ConfigureRow = "endgame.configure", ChoicesRow = "endgame.choices", CheckRow = "endgame.check", CheckFirst = "Check it first: the preview is of the turns that the check played.",
        NoPlace = "Type the name of a place, such as O33.C64.d, or choose a piece.", NoPiece = "Choose a piece first, in a view or on the rail.", NotNamed = "Name every value first.";
    public const int Letters = 24;
    public static readonly IReadOnlyList<LastFamily> Families =
    [
        new("placement-star", "Star", ["x", "q"], "Carries Buffer A to Buffer B, Buffer B to x, and x to Buffer A, turned by q"), new("transfer", "Transfer", ["x", "q"], "Turns the piece at Buffer B by q, and the piece at x back by q"),
        new("buffer-a", "Buffer A and B", ["x", "q"], "Turns the piece at Buffer A by q, and the piece at Buffer B back by q"), new("final-b", "Buffer B alone", ["x", "q", "y", "r"], "Turns the piece at Buffer B by q, then r, then q back, then r back"),
    ];

    private readonly IMacroDeskHost host; private readonly Func<string, int?> placeOf;
    private readonly Dictionary<string, int> places = new(StringComparer.Ordinal); private readonly Dictionary<string, IReadOnlyList<int>> turns = new(StringComparer.Ordinal);
    private SolveOne<LastChoices>? choices; private SolveOne<LastWord>? word; private readonly SolveOne<LastKept> kept = new(KeptRequest); private readonly JobQuestion<LastCheck> check = new(CheckRow, "endgame_check", LastCheck.Read, false);
    private readonly Dictionary<int, bool?> homes = new(); private bool homesDue = true;

    public LastBuffer(IMacroDeskHost host, Func<string, int?> placeOf) => (this.host, this.placeOf) = (host, placeOf);
    public event Action? Changed;

    public LastFamily? Family { get; private set; }
    // The value whose field or list is open, which the solver opened.
    public string? Open { get; private set; }
    // Why the last value was not taken.
    public string? Why { get; private set; }
    public LastChoices? Choices => choices?.Shown; public string? ChoicesWhy => choices?.Untold?.Why;
    public LastWord? Word => word?.Shown; public string? WordWhy => word?.Untold?.Why;
    public LastCheck? Checked => check.Answer; public string? CheckSays => check.Says;
    public string? Recipe => check.Answer?.Recipe;
    public bool Whole => Family is { } family && family.Values.All(name => places.ContainsKey(name) || turns.ContainsKey(name));

    public static bool IsPlace(string value) => value is "x" or "y";
    public int? Place(string value) => places.TryGetValue(value, out int at) ? at : null;
    public IReadOnlyList<int>? Turn(string value) => turns.GetValueOrDefault(value);
    // home, or not, and nothing else. Null: not known yet.
    public bool? Home(int position) => homes.GetValueOrDefault(position);

    // ----- what the solver names -----

    public void Choose(string? id)
    {
        if (Family?.Id == id) return;
        Family = Families.FirstOrDefault(one => one.Id == id); places.Clear(); turns.Clear(); (Open, Why, choices) = (null, null, null); Anew();
    }
    public void Show(string? value) { (Open, Why) = (Family?.Values.Contains(value) == true && Open != value ? value : null, null); Safe.Raise(Changed); }

    // The place by its name. Null, or why it was not taken.
    public string? Put(string value, string typed) => placeOf(typed) is { } at ? Put(value, at) : Refused(NoPlace);
    public string? PutChosen(string value) => host.Chosen is { } at ? Put(value, at) : Refused(NoPiece);
    private string? Refused(string why) { Why = why; Safe.Raise(Changed); return why; }
    private string? Put(string value, int position)
    {
        if (Family is not { } family || !family.Values.Contains(value) || !IsPlace(value)) return NotNamed;
        // The elements are those of x's orbit. At another place of the same orbit the list is the same one.
        places[value] = position; Why = null; if (value == "x") choices = new(Ask(family, position));
        Anew(); return null;
    }
    // The orbit in whose group the solver named the elements. Null: they are the kept ones.
    private int? group;

    // number: the element's place in the list, from 0.
    public void Turned(string value, int number)
    {
        if (Family?.Values.Contains(value) != true || IsPlace(value) || Choices is not { } of || number < 0 || number >= of.Elements.Count) return;
        turns[value] = of.Elements[number]; (group, Why) = (of.Orbit, null); Anew();
    }

    // The values that the solver kept for this construction, which a press brings back.
    public bool Keeps => Family is { } family && kept.Shown?.Values.ContainsKey(family.Id) == true;
    public void TakeKept()
    {
        if (Family is not { } family || kept.Shown?.Values.GetValueOrDefault(family.Id) is not { } values) return;
        places.Clear(); turns.Clear();
        foreach (string name in family.Values) if (values.TryGetValue(name, out JsonElement value)) { if (IsPlace(name)) places[name] = value.GetInt32(); else turns[name] = value.EnumerateArray().Select(one => one.GetInt32()).ToArray(); }
        (Why, group) = (null, null); choices = Place("x") is { } x ? new(Ask(family, x)) : null; Anew();
    }

    // Another value: nothing that was said of the one before stands.
    private void Anew() { check.Forget(); word = Whole ? new(Page(Family!, Parameters)) : null; homesDue = true; Safe.Raise(Changed); }

    public string Parameters => "{" + string.Join(",", Family?.Values.Where(name => places.ContainsKey(name) || turns.ContainsKey(name)).Select(name => $"\"{name}\":{(places.TryGetValue(name, out int at) ? SolveMacroWords.Number(at) : "[" + string.Join(",", turns[name].Select(one => SolveMacroWords.Number(one))) + "]")}") ?? []) + "}";
    private string Args => $"{{\"family\":\"{Family!.Id}\",\"parameters\":{Parameters}}}";

    internal string? Check(UserEvent by) { if (!Whole) return NotNamed; if (WordWhy is { } not) return not; string? why = check.Ask(host, Args, "The engine plays the whole word", by); Safe.Raise(Changed); return why; }
    internal string? Keep(UserEvent by) { if (!Whole) return NotNamed; string? why = SolveHistory.NotRun(host.Send(ConfigureRow, Args, by)); kept.Due(); return why; }

    // ----- what is read -----

    internal void Take(CommandReceipt receipt) { kept.Due(); homesDue = true; if (check.Take(receipt)) Safe.Raise(Changed); }
    public void Forget() { Family = null; places.Clear(); turns.Clear(); homes.Clear(); (Open, Why, choices, word, homesDue) = (null, null, null, null, true); check.Forget(); kept.Forget(); }

    // Another picture is shown, whose labels are of another state perhaps.
    public void Seen() => homesDue = true;
    // Whether it asked the host, at most once, and only for the construction that the solver opened.
    internal bool Step(ISolveReader reader, SolveMoment present)
    {
        if (Family is null) return false;
        if (check.Due) check.Fetch(host);
        else if (choices is { Wants: true } of) { if (!of.Step(reader, present)) return true; Fits(); }
        else if (word is { Wants: true } page) { if (!page.Step(reader, present)) return true; }
        else if (kept.Wants) { if (!kept.Step(reader, present)) return true; }
        else if (homesDue && Choices is { } at)
        {
            homesDue = false; (int, bool?)[] now = at.Buffers.Select(one => (one, host.Home(one))).ToArray(); bool same = now.All(one => homes.TryGetValue(one.Item1, out bool? was) && was == one.Item2);
            homes.Clear(); foreach (var (one, home) in now) homes[one] = home; if (same) return true;
        }
        else return false;
        Safe.Raise(Changed); return true;
    }

    // An element of another orbit's group is none of this one's.
    private void Fits()
    {
        homesDue = true; if (Choices is not { } of || turns.Count == 0 || group == of.Orbit || group == null && turns.Values.All(turn => of.Elements.Any(one => one.SequenceEqual(turn)))) return;
        turns.Clear(); check.Forget(); word = null;
    }

    private static SolveRequest<LastChoices> Ask(LastFamily family, int position) => new($"{{\"read\":\"endgame.choices\",\"family\":\"{family.Id}\",\"position\":{SolveMacroWords.Number(position)}}}", root =>
    {
        JsonElement value = root.GetProperty("value"); static int[] Numbers(JsonElement list) => list.EnumerateArray().Select(one => one.GetInt32()).ToArray(); int[] buffers = Numbers(value.GetProperty("buffers"));
        if (buffers.Length != 2) throw J.Error("buffers", "an orbit has two buffers");
        return new(value.GetProperty("orbit").GetInt32(), value.GetProperty("position").GetInt32(), buffers, value.GetProperty("elements").EnumerateArray().Select(one => (IReadOnlyList<int>)Numbers(one)).ToArray());
    });
    private static SolveRequest<LastWord> Page(LastFamily family, string parameters) => new($"{{\"read\":\"endgame.word\",\"family\":\"{family.Id}\",\"parameters\":{parameters},\"limit\":{Letters},\"after\":0}}", root =>
    {
        JsonElement value = root.GetProperty("value"), next = value.GetProperty("next");
        return new(value.GetProperty("letters").EnumerateArray().Select(one => one.GetInt32()).ToArray(), next.ValueKind == JsonValueKind.Null ? null : next.GetInt32(), value.GetProperty("turns").GetInt64());
    });
    private static readonly SolveRequest<LastKept> KeptRequest = new("{\"read\":\"endgame.values\"}", root => new(root.GetProperty("value").GetProperty("values").EnumerateArray().ToDictionary(one => one.GetProperty("family").GetString()!,
        one => (IReadOnlyDictionary<string, JsonElement>)one.GetProperty("parameters").EnumerateObject().ToDictionary(value => value.Name, value => value.Value.Clone()))));

    // ----- words -----

    // An element by what it does to the numbered stickers of a place: the rounds in which they go. Number i stands for the sticker that goes to the sticker q[i].
    public static string Rounds(IReadOnlyList<int> element)
    {
        var seen = new HashSet<int>(); var rounds = new List<string>();
        for (int i = 0; i < element.Count; i++)
        {
            if (element[i] == i || !seen.Add(i)) continue;
            var round = new List<int> { i }; for (int at = element[i]; at != i && seen.Add(at); at = element[at]) round.Add(at);
            rounds.Add("(" + string.Join(" ", round.Select(one => SolveMacroWords.Number(one + 1))) + ")");
        }
        return rounds.Count == 0 ? "no turn" : string.Join("", rounds);
    }
    public string? Says(string value) => IsPlace(value) ? Place(value) is { } at ? PlaceNames.Place(at) : null : Turn(value) is { } turn ? Named(turn) : null;
    // The rounds where they are short, otherwise where the first two stickers go.
    public static string Named(IReadOnlyList<int> turn) => Rounds(turn) is { Length: <= 16 } rounds ? rounds : $"1 to {SolveMacroWords.Number(turn[0] + 1)}, 2 to {SolveMacroWords.Number(turn[1] + 1)}";
    public string? WordText => Word is not { } page ? null : $"{SolveHistory.Counted(page.Turns, "turn")}: word[{string.Join(", ", page.Letters.Select(one => one > 0 ? "+" + SolveMacroWords.Number(one) : SolveMacroWords.Number(one)))}{(page.Next == null ? "]" : ", \u2026")}";
}
