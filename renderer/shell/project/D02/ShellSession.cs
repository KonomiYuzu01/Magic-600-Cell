using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Godot;
using LookLab.App.Live;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

internal static class ShellSession
{
    private static readonly HashSet<string> Rows = new(StringComparer.Ordinal);
    private static SessionTimer timer = new();
    private static SessionCellModel cell = new();
    private static CompletionLog completions = new();
    private static ChromeFrame? frame;
    // The sample window's History dock; the open solve's is the host's own (SolveHistory).
    private static HistoryPanel? history;
    private static SessionFeed? feed;
    private static SolveTime? liveTime;
    private static TimerCell? timerControl;
    private static SessionCell? cellControl;
    private static bool sampleOn, practice;
    // ADR-D03 B4: the base puzzle (M600_PUZZLE jumble-off, as ShellLocal reads it), where sample mode shows the state hash.
    private static readonly bool BasePuzzle = System.Environment.GetEnvironmentVariable("M600_PUZZLE") != EventLog.Puzzles[1];
    private static int? revision;
    private static string? build;

    /// <summary>ADR-D03 B3: sample mode's preview (SampleMount's LabDemo), for track B's dump; null without sample
    /// mode. The dump reads it only while the sample preview pane is open.</summary>
    internal static PreviewModel? SamplePreview { get; private set; }
    internal static bool SamplePreviewShown => frame?.Model.IsOpen(LabDemo.PreviewPane) == true;

    public static void Load(ChromeFrame frame, CommandRegistry registry, SampleMount? sample,
        HistoryPanel? history, SessionFeed feed, Action<string, string?> execute)
    {
        Rows.Clear();
        Rows.UnionWith(registry.Order.Where(id => id is "session.timer.start" or "session.timer.stop" or
            "session.timer.toggle" or "session.practice" or "session.completion"));
        ShellSession.frame = frame;
        ShellSession.history = history;
        ShellSession.feed = feed;
        sampleOn = sample != null;
        liveTime = null;
        SamplePreview = sample?.Demo.Preview;
        practice = false;
        revision = null;
        string? identity = System.Environment.GetEnvironmentVariable("M600_BUILD_IDENTITY");
        build = string.IsNullOrWhiteSpace(identity) ? null : identity;

        timer = new SessionTimer();
        // The outside review's U-12: "the timer is already running" does not stand beside a timer that has since
        // been paused. The toggle says nothing, so the changed cell is the feedback and the stale refusal goes.
        timer.Changed += () => { if (GodotObject.IsInstanceValid(frame)) frame.Unsay(SessionTimer.IsRefusal); };
        cell = new SessionCellModel();
        var timerView = timerControl = new TimerCell(timer, () => frame.Tokens, Now);
        var sessionView = cellControl = new SessionCell(cell, () => frame.Tokens);
        timerView.Command += row => execute(row, null);
        frame.BarTools.AddChild(timerView);
        frame.BarTools.AddChild(sessionView);
        // Set the order after the shell adds its queue readout and the rest of its tools.
        Callable.From(() =>
        {
            frame.BarTools.MoveChild(timerView, 0);
            frame.BarTools.MoveChild(sessionView, 1);
        }).CallDeferred();
        frame.Recoloured += timerView.Refresh;
        frame.Recoloured += sessionView.Refresh;

        var log = completions = new CompletionLog();
        if (history != null)
        {
            history.Completions = log;
            history.Moves.Changed += Refresh;
        }
        feed.Received += _ => Refresh();
        feed.Closed += Refresh;
        log.Changed += Refresh;
        // ADR-D03.35: the check follows the sample state and the History (CompletionWatch): a step, an undo and a redo
        // change the History alone.
        if (sample?.Solve.Demo is { } demo && history != null) _ = new CompletionWatch(demo, history.Moves, log, () => history.EarnedMarks);
        Refresh();
    }

    /// <summary>ADR-D03.35 (B9): the completion entries that stand. With the reward rule on, an entry whose step is
    /// undone is withdrawn until the step is applied again; else every entry of the log.</summary>
    private static IReadOnlyList<CompletionEntry> Standing() =>
        history is { EarnedMarks: true } panel ? completions.Standing(panel.Moves.Applied) : completions.Entries;

    public static bool Handles(string command) => Rows.Contains(command);

    public static string? Unavailable(string command) => sampleOn ? null : command switch
    {
        // The practice session waits for its K2 service. The record of the open solve is ShellAdapters.Record's.
        "session.practice" => "the practice session is not in this build yet",
        _ => null,
    };

    public static void Execute(ChromeFrame frame, string command, string? argument)
    {
        switch (command)
        {
            case "session.timer.start":
            case "session.timer.stop":
                string? refusal = command == "session.timer.start" ? timer.Start(Now()) : timer.Stop(Now());
                if (refusal != null) frame.Say(refusal, true);
                break;
            case "session.timer.toggle":
                // ADR-D03 B17 (ADR-D01.71): the one row for the one key. It starts a paused timer and pauses a
                // running one, so it has no refusal; like the two rows it stands for, it says nothing.
                timer.Toggle(Now());
                break;
            case "session.practice":
                if (practice)
                {
                    frame.Say("This session is already a practice copy", true);
                    break;
                }
                practice = true;
                Refresh();
                frame.Say("Practice copy (sample)");
                break;
            case "session.completion":
                if (argument == null || Standing().FirstOrDefault(found => found.Name == argument) is not { } entry)
                {
                    frame.Say($"{argument ?? "That orbit"} has no completion entry", true);
                    break;
                }
                if (history is { ShowLayout: true } panel) panel.Show(false);
                frame.Model.RevealDock(DockSide.Right, "history", frame.Folds(DockSide.Right));
                frame.Say(CompletionLog.Line(entry));
                break;
        }
    }

    public static void Describe(int? revision)
    {
        ShellSession.revision = revision;
        Refresh();
    }

    /// <summary>K2 P2: whether the open solve is a practice copy, which the band above the views says.</summary>
    internal static void Practice(bool on)
    {
        practice = on;
        Refresh();
    }

    /// <summary>K2 P2: another solve is open. Its time starts from zero: the host keeps no elapsed time of a solve that it
    /// opens again.</summary>
    internal static void Restart() => timer.Restart(Now());
    internal static void Bind(SolveTime? time) { liveTime = time; timerControl?.Bind(time); }

    private static double Now() => Time.GetTicksMsec() / 1000.0;

    private static void Refresh()
    {
        if (feed == null) return;
        MoveHistory? moves = history?.Moves; CommandReceipt? last = feed.Last;
        string? head = moves == null ? last?.Moment?.Head : moves.Cursor == 0 ? "none" : moves.Entries[moves.Cursor - 1].Id;
        var facts = new SessionFacts(moves?.Entries.Count ?? last?.Moves.Length ?? 0, moves?.Entries.Sum(entry => entry.Moves.Count),
            Standing().Count, head, revision, SessionCellModel.SampleStateHash(sampleOn, BasePuzzle, ShellJumble.StateDigest),
            sampleOn ? "sample session" : null,
            sampleOn ? "600-cell-Full sample" : "600-cell-Full", build, Sample: sampleOn);
        cell.Update(facts);
        if (frame is not { } host) return;
        OpenSolve open = ShellAdapters.Lifecycle.Open;
        var (copy, row) = StateBand.Practice(practice, PracticeWindow.Own, open.Practice, ShellAdapters.Overlay.Session.Practice);
        host.States.Say(Special.Practice, copy, () =>
        {
            if (sampleOn) { practice = false; Refresh(); }
            else host.RunRow(row, row == SessionLifecycle.Resume && open.Folder is { } folder ? PracticeWindow.SolveOf(folder) : null);
        });
        host.States.Say(Special.Recording, StateBand.Recording(ShellDocuments.Recording), () => host.RunRow(RecordingCall.Stop));
    }

    /// <summary>K2 P3: the session's recorder started or stopped, so the band above the views says so.</summary>
    internal static void Recorded() => Refresh();

    /// <summary>W4.8: the host said whose customisations are in use, which the copy's band goes by.</summary>
    internal static void Customised() => Refresh();

    public static void Dump(Utf8JsonWriter json)
    {
        if (frame is not { } host || feed == null) return;
        json.WriteStartObject("session");
        json.WriteStartObject("timer");
        json.WriteBoolean("cell", InTree(timerControl));
        json.WriteBoolean("running", timer.Running);
        if (liveTime != null)
        {
            json.WriteString("text", liveTime.Text(Now()));
            json.WriteBoolean("waiting", liveTime.Waiting);
            json.WriteBoolean("stopped", liveTime.StoppedByHand);
            if (liveTime.Hint is { } hint) json.WriteString("hint", hint);
        }
        else json.WriteString("text", SessionTimer.Text(timer.Elapsed(Now())));
        json.WriteString("row", timer.Row);
        json.WriteEndObject();

        json.WriteStartObject("cell");
        json.WriteBoolean("present", InTree(cellControl));
        json.WriteBoolean("expanded", cell.Expanded);
        json.WriteStartArray("lamps");
        foreach (SessionLamp lamp in cell.Lamps)
        {
            json.WriteStartObject();
            json.WriteString("slot", lamp.Slot);
            json.WriteBoolean("lit", lamp.Lit);
            json.WriteEndObject();
        }
        json.WriteEndArray();
        json.WriteStartArray("facts");
        foreach (SessionFact fact in cell.Facts())
        {
            json.WriteStartObject();
            json.WriteString("name", fact.Name);
            json.WriteString("value", fact.Value);
            json.WriteBoolean("waiting", fact.Waiting);
            json.WriteEndObject();
        }
        json.WriteEndArray();
        json.WriteEndObject();

        json.WriteStartObject("practice");
        json.WriteBoolean("on", practice);
        json.WriteBoolean("band", host.States.Has(Special.Practice));
        json.WriteEndObject();

        json.WriteStartArray("completions");
        foreach (CompletionEntry entry in Standing())
        {
            json.WriteStartObject();
            json.WriteString("name", entry.Name);
            json.WriteNumber("revision", entry.Revision);
            json.WriteBoolean("moment", entry.Moment);
            json.WriteBoolean("sample", entry.Sample);
            json.WriteEndObject();
        }
        json.WriteEndArray();
        json.WriteNumber("historyRows", history?.List.GetChildren().Count(row => row.HasMeta("completion")) ?? 0);
        json.WriteBoolean("momentSlot", history?.List.FindChild("MomentSlot", true, false) is Control);
        json.WriteEndObject();
        ShellExplore.Dump(json);
        ShellScene.Dump(json);
        ShellStatus.Dump(json);
    }

    private static bool InTree(Control? control) => control != null && GodotObject.IsInstanceValid(control) && control.IsInsideTree();
}
