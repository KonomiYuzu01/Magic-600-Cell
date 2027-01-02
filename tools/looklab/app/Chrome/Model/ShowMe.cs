using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// "Show me" (ADR-D01.73, revision 7; window package P11): an act played step by step on a practice copy, in the practice window and nowhere else. That window
// is a program of its own and nothing goes between the two, so a show comes in by its name at the start (Show.Argument). A show is data and names rows, never
// keys: the key of a step is the one that the solver has now. Each step is done by the solver's own press on "Go on", none of them commits, and any other key
// of the solver's ends the show. Then the copy is theirs.

// Something that a copy may not have: its name, the line that says so, and whether nothing can be shown without it.
public sealed record ShowNeed(string Id, string Says, bool Must);

// One step: a row with its argument, or a turn of the chosen cell by its item, or neither where the window has no row for it and the step is only shown. In is the
// place where its key acts, At the part that it is at, Press what the mouse does, and Says the sentence. Again: doing it twice adds nothing.
public sealed record ShowStep(string? Row, string? Argument, int? Turn, string In, string At, string Press, string Says, string? Needs, bool Again);

// Then: the row that the solver would press after it. It is only named.
public sealed record Show(string Id, string Title, IReadOnlyList<ShowNeed> Needs, IReadOnlyList<ShowStep> Steps, string? Then)
{
    public const string Format = "magic600-show", Option = "--show=";
    private static readonly Regex Name = new(@"\A[a-z]+(-[a-z]+)*\z", RegexOptions.CultureInvariant);

    /// <summary>The show in this text. One that names a row which the window does not have, or one that commits, is none.</summary>
    public static Show Parse(string text, CommandRegistry registry)
    {
        using JsonDocument file = J.Parse(text);
        JsonElement root = J.Root(file, Format, "id", "title", "needs", "steps", "then");
        string id = J.Text(root, "id"); string? then = root.GetProperty("then").GetString();
        if (!Name.IsMatch(id)) throw J.Error("id", "not the name of a show");
        if (then != null && !registry.Commands.ContainsKey(then)) throw J.Error(then, "unknown command");
        ShowNeed[] needs = root.GetProperty("needs").EnumerateArray().Select(one => { J.Keys(one, "needs", "id", "says", "must"); return new ShowNeed(J.Text(one, "id"), J.Text(one, "says"), one.GetProperty("must").GetBoolean()); }).ToArray();
        ShowStep[] steps = root.GetProperty("steps").EnumerateArray().Select(one => Step(one, id, needs, registry)).ToArray();
        return steps.Length > 0 ? new Show(id, J.Text(root, "title"), needs, steps, then) : throw J.Error(id, "a show without a step");
    }

    private static ShowStep Step(JsonElement one, string id, IReadOnlyList<ShowNeed> needs, CommandRegistry registry)
    {
        foreach (JsonProperty part in one.EnumerateObject())
            if (part.Name is not ("row" or "argument" or "turn" or "in" or "at" or "press" or "says" or "needs" or "again")) throw J.Error(part.Name, "unknown in a step of " + id);
        string? Given(string name) => one.TryGetProperty(name, out JsonElement given) ? J.String(given, name) : null;
        int? turn = one.TryGetProperty("turn", out JsonElement item) ? item.GetInt32() is >= 1 and <= StepTurns.All and var n ? n : throw J.Error("turn", "no turn of a cell") : null;
        string? row = Given("row"), need = Given("needs"); string place = Given("in") ?? Keymap.Global, at = J.Text(one, "at");
        if (row != null && turn != null) throw J.Error(id, "a step is a row or a turn");
        if (row != null && Refuses(row, registry) is { } why) throw J.Error(row, why);
        if (need != null && needs.All(known => known.Id != need)) throw J.Error(need, "nothing says that the copy may lack it");
        if (!Keymap.Contexts.Contains(place)) throw J.Error(place, "unknown place of a key");
        if (Parts.Of(at) == null) throw J.Error(at, "no part of the window");
        return new ShowStep(row, Given("argument"), turn, place, at, J.Text(one, "press"), J.Text(one, "says"), need, one.TryGetProperty("again", out JsonElement again) && again.GetBoolean());
    }

    /// <summary>Why a show may not run this row, or null.</summary>
    public static string? Refuses(string row, CommandRegistry registry) => !registry.Commands.TryGetValue(row, out ChromeCommand? command) ? "unknown command" : command.Kind == "commit" ? "a show commits nothing" : null;

    public static IReadOnlyList<Show> Load(string folder, CommandRegistry registry) => !Directory.Exists(folder) ? Array.Empty<Show>()
        : Directory.GetFiles(folder, "*.json").OrderBy(path => path, StringComparer.Ordinal).Select(path => Parse(File.ReadAllText(path), registry) is var show && show.Id == Path.GetFileNameWithoutExtension(path) ? show
            : throw J.Error(path, "a show is named as its file")).ToArray();

    /// <summary>The argument that the practice window starts with for this show, and the show that the arguments ask for, or null.</summary>
    public static string Argument(string id) => Name.IsMatch(id) ? Option + id : throw J.Error(id, "not the name of a show");
    public static string? Asked(IEnumerable<string> arguments) => arguments.LastOrDefault(one => one.StartsWith(Option, StringComparison.Ordinal)) is { } given && Name.IsMatch(given[Option.Length..]) ? given[Option.Length..] : null;
}

// The window that a show plays in.
public interface IShowCopy
{
    // Whether this window is a practice copy. In any other a show does nothing at all.
    bool Practice { get; }
    bool Has(string need);
    Keymap Keys { get; }
    // The view that the keys act in, as a context of the key map, or null.
    string? View { get; }
    // The solver's key for a turn of the chosen cell by its item, as the live session has it now, or null.
    string? TurnKey(int item);
    // Does a step as the solver's own key for it would, on the copy. The press confirms nothing: where the row asks, the copy's own question waits for the solver,
    // and where it needs a choice that nobody made yet (a macro, a goal, a frame), it is refused and not chosen. Null: it is done. Else why not.
    string? Do(ShowStep step, UserEvent asked);
}

public enum ShowState { None, Lacks, Plays, Over }

// Whether the press was the show's, and whether it goes on to the copy.
public readonly record struct ShowPress(bool Mine, bool Passes);

public sealed class ShowMe(IShowCopy copy, CommandRegistry registry)
{
    public const string GoKey = "Space", AgainKey = "Backspace", StopKey = "Escape", GoOn = "Go on", AgainWord = "Again", Stop = "Stop";
    public const string OnlyInCopy = "An act is shown on a practice copy only", Yours = "The copy is yours now", ByYou = "You went on by yourself. " + Yours, NoneLeft = "Without it there is nothing to show";
    private IReadOnlyList<ShowStep> steps = Array.Empty<ShowStep>();

    public event Action? Changed;
    public ShowState State { get; private set; }
    public Show? Playing { get; private set; }
    /// <summary>The step that stands, from 0 on; -1 before the first.</summary>
    public int At { get; private set; } = -1;
    public int Count => steps.Count;
    public ShowStep? Step => State == ShowState.Plays && At >= 0 ? steps[At] : null;
    /// <summary>What the show says now.</summary>
    public string? Line { get; private set; }
    /// <summary>Why the step that stands was not done here, or null.</summary>
    public string? NotDone { get; private set; }

    private void Say(ShowState state, string? line) { (State, Line) = (state, line); Safe.Raise(Changed); }

    /// <summary>The show from its first line on. What the copy lacks is said there, before anything is done.</summary>
    public void Start(Show show)
    {
        (Playing, steps, At, NotDone) = (show, Array.Empty<ShowStep>(), -1, null);
        if (!copy.Practice) { Playing = null; Say(ShowState.None, OnlyInCopy); return; }
        ShowNeed[] lacks = show.Needs.Where(need => !copy.Has(need.Id)).ToArray();
        ShowStep[] left = show.Steps.Where(step => step.Needs == null || lacks.All(need => need.Id != step.Needs)).ToArray();
        string said = string.Join(" ", lacks.Select(need => need.Says));
        if (lacks.Any(need => need.Must)) Say(ShowState.Over, said);
        else if (left.Length == 0) Say(ShowState.Over, $"{said} {NoneLeft}");
        else if (lacks.Length > 0) { steps = left; Say(ShowState.Lacks, $"{said} {(left.Length == show.Steps.Count ? "Begin all the same?" : $"Begin without {Left(show.Steps.Count - left.Length)}?")}"); }
        else { steps = left; Say(ShowState.Plays, show.Title); }
    }
    private static string Left(int n) => n == 1 ? "that step" : $"those {n} steps";

    /// <summary>A key in the practice window, before the window routes it. The show has three keys while it stands; every other one is the solver's: it ends
    /// the show and goes on to the copy.</summary>
    public ShowPress Press(string chord, UserEvent asked)
    {
        if (State is ShowState.None or ShowState.Over || KeyKeep.Modifier(Keymap.KeyOf(chord))) return new(false, true);
        switch (chord)
        {
            case GoKey: Go(asked); return new(true, false);
            case AgainKey: Repeat(asked); return new(true, false);
            case StopKey: End(Yours); return new(true, false);
            default: End(ByYou); return new(false, true);
        }
    }

    /// <summary>A press of the solver's in the window that is none of the show's three buttons.</summary>
    public void Touch() { if (State is ShowState.Lacks or ShowState.Plays) End(ByYou); }
    public void Leave() { if (State is ShowState.Lacks or ShowState.Plays) End(Yours); }
    private void End(string line) { (At, NotDone) = (-1, null); Say(ShowState.Over, line); }

    public void Go(UserEvent asked)
    {
        if (State == ShowState.Lacks) { Say(ShowState.Plays, Playing!.Title); return; }
        if (State != ShowState.Plays) return;
        if (At + 1 >= steps.Count) { End(Playing!.Then is { } then ? $"{After(then)} {Yours}" : Yours); return; }
        At++;
        Do(asked);
    }

    /// <summary>The same step once more. One that would add something twice is only shown again.</summary>
    public void Repeat(UserEvent asked)
    {
        if (Step is not { } step) return;
        if (step.Again || NotDone != null) Do(asked); else Say(ShowState.Plays, step.Says);
    }

    private void Do(UserEvent asked)
    {
        ShowStep step = steps[At]; int at = At; Show? show = Playing;
        // Asked again at each step, whatever the file said and whatever the window became.
        string? why = !copy.Practice ? OnlyInCopy : step.Row != null ? Show.Refuses(step.Row, registry) : null;
        if (why == null && (step.Row != null || step.Turn != null)) why = copy.Do(step, asked with { Confirms = false });
        // The step itself may have ended the show, or begun another one.
        if (State != ShowState.Plays || At != at || Playing != show) return;
        NotDone = why == null ? null : "This is not shown here: " + (RowWords.Plain(why) ?? SolveAction.NotNow);
        Say(ShowState.Plays, step.Says);
    }

    /// <summary>The solver's key for a step now, or null where they have none for it.</summary>
    public string? KeyOf(ShowStep step)
    {
        if (step.Turn is { } item) return copy.TurnKey(item) is { } turn and not (GoKey or AgainKey or StopKey) ? turn : null;
        if (step.Row == null) return null;
        // Of the keys that run exactly this row at the step's place, and never one that does something else there.
        string keys = copy.Keys.KeysFor(step.Row, step.Argument, Keymap.Chain(step.In is "editor" or "preview" ? new[] { step.In } : null, step.In is "global-view" or "local-view" ? step.In : copy.View));
        // The show has three keys while it stands, and none of them does the step then.
        keys = string.Join(", ", keys.Split(", ").Where(key => key is not (GoKey or AgainKey or StopKey)));
        return keys.Length > 0 ? keys : null;
    }

    /// <summary>How the step that stands is done: its key, and what the mouse does.</summary>
    public string? How => Step is not { } step ? null : KeyOf(step) is { } key ? $"{key}, or: {step.Press}" : step.Press;

    private string After(string row)
    {
        string keys = copy.Keys.KeysFor(row, null, Keymap.Chain(null, copy.View));
        return $"{registry.Commands[row].Label}{(keys.Length > 0 ? " (" + keys + ")" : "")} would come after this, and only you press it.";
    }
}
