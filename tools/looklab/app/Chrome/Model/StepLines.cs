using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// What a row of the part `steps` is about, for the press on it: the step, and where it stands among those that it can be moved with.
public sealed record StepOf(string Id, int At, int Count, bool Loose = false);

// The rows of the part `steps` (StepsRow) as words and roles of the style, and what a press or a key on one asks of StepsModel. PartLines
// draws them. Nothing here sends, asks or keeps anything.
public static class StepLines
{
    public const string Menu = "menu", Open = "open", Keep = "keep", Drop = "drop", There = "there", Up = "up", Down = "down", Replace = "replace", Out = "out";
    public const string Loose = "loose", Empty = "No step yet. A turn is shown first; the same turn again makes it, and + keeps it here.";
    // The keys of the list beyond the arrows and Enter: each stands for one act on the row that the keys are at.
    public static string? Act(string key) => key switch { "Alt+Up" => Up, "Alt+Down" => Down, "Delete" => Out, "Insert" or "Plus" or "Kp Add" => Keep, _ => null };

    // menu: the step whose menu is open.
    public static IReadOnlyList<PartLine> Of(StepsRow row, ShadowState state, string? menu)
    {
        var lines = new List<PartLine>(); int number = 0;
        if (row.IsEmpty) { lines.Add(new("none", new[] { new PartCell(Empty, PartCell.Dim, TextRole.Hint) }, Wraps: true)); return lines; }
        if (row.Steps is [{ Kind: RowStepKind.Bracket } round])
        {
            lines.Add(new("there", new[] { Head("There"), new PartCell("Open", PartCell.Press, TextRole.Hint, Act: Open, Tip: "Make ordinary steps of the bracket again", End: true) }, Stop: true, Enter: Open));
            Steps(round.There, false);
            lines.Add(new("act", new[] { Head("Act") }));
            Steps(round.Act, false);
            // It follows "there" by itself, so there is nothing to choose in it.
            lines.Add(new("back", new[] { Head("Back"), new PartCell(SolveHistory.Counted(round.Back.Sum(step => (long)step.Turns), "turn") + ", There the other way", PartCell.Dim, TextRole.Hint) }, Tip: string.Join(" \u00b7 ", round.Back.Take(12).Select(step => step.Name))));
        }
        else Steps(row.Steps, row.Steps.Count > 0);
        if (row.Loose is { } loose)
            lines.Add(new(Loose, new PartCell?[]
            {
                new("+", PartCell.Dim, TextRole.Label), new(loose.Name, state is ShadowState.Held or ShadowState.Refused ? PartCell.Off : PartCell.Pending), Word(state),
                new("+", PartCell.Press, Act: Keep, Tip: "Keep this step in the row (+)", End: true), new("\u00d7", Act: Drop, Tip: "Drop it (Esc)", End: true),
            }.OfType<PartCell>().ToArray(), Stop: true, Enter: Keep, Tip: Says(state), Of: new StepOf(loose.Id, 0, 1, true)));
        return lines;

        void Steps(IReadOnlyList<RowStep> steps, bool open)
        {
            for (int i = 0; i < steps.Count; i++)
            {
                RowStep step = steps[i]; var of = new StepOf(step.Id, i, steps.Count);
                lines.Add(new(step.Id, new PartCell?[]
                {
                    new((++number).ToString(CultureInfo.InvariantCulture), PartCell.Dim, TextRole.Label), new(step.Name),
                    step.Turns > 1 ? new(SolveHistory.Counted(step.Turns, "turn"), PartCell.Dim, TextRole.Hint, End: true) : null, new("\u00d7", Act: Out, Tip: "Take this step out (Delete)", End: true),
                }.OfType<PartCell>().ToArray(), Stop: true, Act: Menu, Enter: Menu, Of: of));
                if (menu != step.Id) continue;
                // A bracket takes in the whole row: what follows this step, now or later, is "act".
                if (open) Entry(There, "There: up to this step");
                if (i > 0) Entry(Up, "Up");
                if (i < steps.Count - 1) Entry(Down, "Down");
                if (row.Loose is { } with) Entry(Replace, "Put " + with.Name + " here");
                Entry(Out, "Take it out");
                void Entry(string act, string words) => lines.Add(new(step.Id + "/" + act, new[] { new PartCell(words, PartCell.Press, TextRole.Hint) }, 2, true, Act: act, Of: of));
            }
        }
    }

    private static PartCell Head(string words) => new(words, PartCell.Dim, TextRole.Heading);
    private static PartCell? Word(ShadowState state) => state switch
    {
        ShadowState.Waits => new("\u2026", PartCell.Dim, TextRole.Hint, End: true), ShadowState.Held => new("locked", PartCell.Warning, TextRole.Hint, End: true),
        ShadowState.Refused => new("not here", PartCell.Warning, TextRole.Hint, End: true), _ => null,
    };
    private static string Says(ShadowState state) => state switch
    {
        ShadowState.Waits => "Its shadow is on the way", ShadowState.Held => "A lock refuses this turn alone; + still keeps it", ShadowState.Refused => "There is no such turn here", _ => "The same turn again makes it, or keeps it behind other steps",
    };

    // Asks the model for what was pressed on a row: null, or why not. Another row than a step's has no step.
    public static string? Do(StepsModel model, PartLine row, string act, UserEvent asked) => act switch
    {
        Open => model.Open(asked),
        Keep => model.Keep(asked),
        Drop => model.Drop() ? null : StepsModel.NoLoose,
        Out when row.Of is StepOf { Loose: true } => model.Drop() ? null : StepsModel.NoLoose,
        _ when row.Of is not StepOf { Loose: false } of => null,
        There => model.There(((StepOf)row.Of!).Id, asked),
        Up => model.Move(((StepOf)row.Of!).Id, -1, asked),
        Down => model.Move(((StepOf)row.Of!).Id, 1, asked),
        Out => model.TakeOut(((StepOf)row.Of!).Id, asked),
        Replace => model.Row.Loose is { } loose ? model.Replace(((StepOf)row.Of!).Id, loose, asked) : StepsModel.NoLoose,
        _ => null,
    };

    // How far a step that was dragged goes: to the row that it was let go on, among those that it can stand with. Null where that is no such row.
    public static int? Dragged(IReadOnlyList<PartLine> lines, string from, string? to) =>
        lines.FirstOrDefault(line => line.Key == from)?.Of is StepOf { Loose: false } of && lines.FirstOrDefault(line => line.Key == to)?.Of is StepOf { Loose: false } other && other.Count == of.Count && other.At != of.At
        && Together(lines, from, to!) ? other.At - of.At : null;

    // The steps of "there" and of "act" are two lists, which may be as long as each other.
    private static bool Together(IReadOnlyList<PartLine> lines, string one, string other)
    {
        string[] keys = lines.Select(line => line.Key).ToArray(); int a = Array.IndexOf(keys, one), b = Array.IndexOf(keys, other), act = Array.IndexOf(keys, "act");
        return act < 0 || a < act == b < act;
    }
}
