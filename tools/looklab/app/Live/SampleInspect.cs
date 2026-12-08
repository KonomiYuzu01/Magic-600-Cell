using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The inspector and the bottom index on sample data, shared by Look Lab and the product shell's sample mode
// (renderer/shell/build_shell.py stages this file). The selection, the preview parameters, the problems and the task
// are sample data. A host adds its View fields through `viewFields`, with the shared ViewFields (ADR-D01.22 and
// revision 6's Q3): Look Lab binds its parameters there (LabInspect, Both only), the product's sample mode the core's
// view shape per view (SampleMount, Both, Global and Local).
internal sealed class SampleInspect
{
    public const string SampleTask = "orbit census (sample)";
    public const int StickersPerCell = 433;
    public InspectorModel Inspector { get; } = new();
    public FeedbackModel Feedback { get; } = new();
    public InspectorStrip Strip { get; }
    public InspectorPanel Panel { get; }
    // The inspector and, under it, the sections scripts add.
    public VBoxContainer InspectorColumn { get; } = new() { Name = "InspectorColumn" };
    public FeedbackPanel Problems { get; }
    public FeedbackPanel Console { get; }
    public FeedbackPanel Tasks { get; }
    private readonly ChromeFrame frame;
    private TaskItem? running;

    public SampleInspect(ChromeFrame frame, LabDemo demo, int cells, Action<InspectorModel>? viewFields = null)
    {
        this.frame = frame;
        void Refuse(string why) => frame.Say(why, true);
        Inspector.Select(cells, "cells");
        Inspector.AddFact("selection.cells", "Cells", cells.ToString());
        Inspector.AddFact("selection.slots", "Sticker slots", (cells * StickersPerCell).ToString("N0", System.Globalization.CultureInfo.InvariantCulture));
        Inspector.AddFact("selection.all", "Of all slots", "259,800");
        // The acceptance run of 8 December 2026 (A15): with no twist made the fact says so, and it follows the history.
        const string chosen = "Chosen by";
        Inspector.AddFact(PickFacts.Source, chosen, PickFacts.SourceOf(demo.Moves));
        demo.Moves.Changed += () =>
        {
            string now = PickFacts.SourceOf(demo.Moves);
            if (Inspector.Fields.FirstOrDefault(f => f.Id == PickFacts.Source) is { } source && source.Display != now) Inspector.SetFact(PickFacts.Source, chosen, now);
        };
        defaults = (Inspector[PickFacts.Cells].Display, Inspector[PickFacts.Slots].Display);
        defaultCells = cells;
        viewFields?.Invoke(Inspector);
        Inspector.Edited += field =>
        {
            if (field.Binding != null) { frame.Say($"{field.Label} = {field.Binding}: kept as a live binding", true); return; }
            // A View field's edit is the host's (ViewFields.Changed); a preview parameter's stages the preview again.
            if (field.Section != InspectorModel.View && demo.Current >= 0 && demo.Preview.Pending != null) demo.Stage(demo.Current);
        };
        // The preview parameters follow what is staged: typed parameters of the staged program, sample values here.
        demo.Preview.Changed += () =>
        {
            bool shown = Inspector.Fields.Any(f => f.Section == InspectorModel.Preview);
            if (demo.Preview.Pending == null) Inspector.Clear(InspectorModel.Preview);
            else if (!shown)
            {
                Inspector.AddNumber(InspectorModel.Preview, "preview.cell", "cell", 0, 599, 1, 117, 117, true);
                Inspector.AddNumber(InspectorModel.Preview, "preview.axis", "axis", 0, 3, 1, 2, 2, true);
                Inspector.AddNumber(InspectorModel.Preview, "preview.turns", "turns", -2, 2, 1, 1, 1, true);
                Inspector.AddNumber(InspectorModel.Preview, "preview.repeat", "repeat", 1, 8, 1, 1, 1, true);
            }
        };
        Strip = new InspectorStrip(Inspector, () => frame.Tokens, Refuse);
        Panel = new InspectorPanel(Inspector, () => frame.Tokens, Refuse);
        Problems = new FeedbackPanel(Feedback, FeedbackPanel.Kind.Problems, () => frame.Tokens);
        Console = new FeedbackPanel(Feedback, FeedbackPanel.Kind.Console, () => frame.Tokens);
        Tasks = new FeedbackPanel(Feedback, FeedbackPanel.Kind.Tasks, () => frame.Tokens);
        Button run = ChromeWidgets.Tool("Run task", "Run a sample task"); run.Name = "RunSampleTask";
        run.Pressed += StartTask; Tasks.Tools.AddChild(run);
        Problems.Opened += p => frame.Say($"{p.Source}:{p.Line}  {p.Text}" + (p.Element != null ? $"  ({p.Element})" : ""), p.Severity != Severity.Info);
        for (int i = 0; i < 3; i++) Feedback.Report(Severity.Error, "unknown word `swep`; did you mean `sweep`?", "sweep.6cs", 12);
        Feedback.Report(Severity.Warning, "this macro moves a protected orbit", "my.6cs", 40, "cell 117");
        Feedback.Report(Severity.Info, "3 definitions are unused", "my.6cs", 1);
        Feedback.Report(Severity.Error, "expected `}` before the end of the file", "draft.6cs", 7);
        foreach (string line in new[] { "> preview my.corner_swap(cell 117)", "prepared 8 moves, 9 pieces move, protection holds", "> check sweep.6cs", "sweep.6cs:12 unknown word `swep`" }) Feedback.Log(line);
        Feedback.Changed += Badges; Feedback.Ended += task => frame.Say(TaskFlash.Words(task), task.State != TaskState.Ok);
        demo.Moves.Changed += () => { if (Feedback.StateChanged() is > 0 and int n) Feedback.Log($"cancelled {n} task(s) that read the state the commit changed"); };
        Panel.SizeFlagsVertical = Control.SizeFlags.ExpandFill; InspectorColumn.AddChild(Panel); frame.SetContent("inspector", InspectorColumn); frame.SetContent("problems", Problems); frame.SetContent("console", Console); frame.SetContent("tasks", Tasks);
        frame.SetTopStrip(Strip);
        Strip.More += () => frame.Model.ToggleDock(DockSide.Right, "inspector");
        frame.Rebuilt += Rebuilt; frame.Recoloured += Rebuilt;
        var timer = new Timer { WaitTime = .2, Autostart = true, Name = "SampleTaskClock" }; timer.Timeout += () => Tick(.2); frame.AddChild(timer);
        StartTask();
    }

    // D4 (D03-P-30, part): a real pick fills the Selection facts and Tier 1's piece line; no pick restores the sample's.
    public void Picked(PieceInspection? piece)
    {
        var (cells, slots) = PickFacts.Of(piece) ?? defaults;
        Inspector.SetFact(PickFacts.Cells, "Cells", cells);
        Inspector.SetFact(PickFacts.Slots, "Sticker slots", slots);
        if (piece is null) Inspector.Select(defaultCells, "cells"); else Inspector.SelectPiece(piece);
    }

    // D4: a chosen rail cell's orbit catalogue entry, under the orbit's name, in the rail tip's own words.
    public void Orbit(string name, string entry) => Inspector.SetFact(PickFacts.Orbit, name, entry);

    private (string Cells, string Slots) defaults;
    private int defaultCells;

    private void Rebuilt() { Strip.Refresh(); Panel.Refresh(); Problems.Refresh(); Console.Refresh(); Tasks.Refresh(); }

    public void StartTask() { if (running == null || Feedback.Tasks.All(t => t.Id != running.Id || t.State != TaskState.Running)) running = Feedback.Start(SampleTask, "tasks", true); }

    // The sample task takes ten seconds.
    public void Tick(double seconds)
    {
        if (running == null || Feedback.Tasks.FirstOrDefault(t => t.Id == running.Id) is not { State: TaskState.Running } now) return;
        if (now.Progress + seconds / 10 >= 1) Feedback.Finish(now.Id, true); else Feedback.Progress(now.Id, now.Progress + seconds / 10);
    }

    // Count badges on the collapsed bottom tabs, and the quiet status slot (ADR-D01.26, ADR-D01.27).
    private void Badges()
    {
        if (!GodotObject.IsInstanceValid(frame)) return;
        int errors = Feedback.Count(Severity.Error), warnings = Feedback.Count(Severity.Warning);
        frame.SetBadge("problems", errors > 0 ? errors.ToString() : warnings > 0 ? warnings.ToString() : null, errors > 0 ? "severity.error" : "severity.warning",
            $"{errors} errors, {warnings} warnings, {Feedback.Count(Severity.Info)} notes");
        frame.SetBadge("tasks", Feedback.Running > 0 ? Feedback.Running.ToString() : null, "state.pending", Feedback.Running + " running");
        string health = Feedback.Running == 0 ? "" : Feedback.Running == 1 ? "1 task" : Feedback.Running + " tasks";
        if (frame.Health.Text != health) { frame.Health.Text = health; frame.Invalidate(); }
    }
}
