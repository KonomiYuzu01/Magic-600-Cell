using System;
using System.Collections.Generic;
using System.Globalization;

namespace Magic600.Chrome;

// What one arrangement has other than another: the sum that the private record of a run keeps for its judge
// (rust/c600-k2-judge/README.md, M2). Back says that the press was the one back to the stored layout.
[Flags]
public enum LayoutParts { None = 0, Look = 1, Layout = 2, Panels = 4, Names = 8, Keys = 16, Back = 32 }

// The arrangement of the frame (appearance, workspace, pane layout, view labels, key bindings and the maximised pair,
// FrameLayout's parts). What the solver arranges by hand is no step of any history (owner, 31 December 2026, Q2.3; it
// was one under ADR-D01.14): a layout is stored under a name and brought back. What a script or an applied preview does
// to it (Run) is one step that layout.undo takes back. It never holds a move, and a move never moves it. One copy, shared
// by Look Lab's sample session (LabDemo) and the product (owner, 26 November 2026).
public sealed class LayoutTracker
{
    // The parts of a step, joined into one stored state.
    public const string Cut = "\n\u001e\n";
    // The sixth part: the maximised pair (ADR-D03.7). A stored arrangement does not hold it, so it is a part of its
    // own: a restored step puts the pair back as it was.
    public const string Maximised = "maximised";
    public static string MaximisedPart(FrameModel model) => model.PairMaximised ? Maximised : "";
    // Puts back a step's pane layout and its maximised pair as one change of the frame model.
    public static bool ApplyPanes(FrameModel model, IReadOnlyList<string> parts) => model.Apply(parts[2], parts.Count > 5 && parts[5] == Maximised);
    // The parts of a step in FrameLayout's order. What a host puts behind them is its own mark, and nothing that the solver arranged.
    private static readonly LayoutParts[] Says = { LayoutParts.Look, LayoutParts.Layout, LayoutParts.Panels, LayoutParts.Names, LayoutParts.Keys, LayoutParts.Panels };
    public static LayoutParts Changed(string was, string now)
    {
        string[] before = was.Split(Cut), after = now.Split(Cut); LayoutParts changed = LayoutParts.None;
        // The same panes can be written in two ways.
        for (int i = 0; i < Says.Length; i++) if (before[i] != after[i] && (i != 2 || !FrameModel.Same(before[i], after[i]))) changed |= Says[i];
        return changed;
    }
    public LayoutHistory Layout { get; }
    // A step was put back or a named run recorded: the host draws its History panel again.
    public event Action? Restored;
    // An open solve keeps the arrangement: Journal takes a named run, Arranged what was arranged by hand.
    public Func<LayoutStep, bool>? Journal { get; set; }
    public Action<string>? Arranged { get; set; }
    public LayoutStep Current => Layout.Steps[Layout.Cursor];
    public string Capture() => string.Join(Cut, state!());

    // The dock holds this same LayoutHistory for the lifetime of the frame.
    public void Picture(IReadOnlyList<LayoutStep> steps, int at, bool apply = true)
    {
        var list = (List<LayoutStep>)Layout.Steps;
        list.Clear();
        list.AddRange(steps);
        Layout.RollTo(at);
        if (apply) Restore(Current); else Safe.Raise(Restored);
    }

    public bool Tracking => state != null;
    private readonly Action flush;
    private Func<IReadOnlyList<string>>? state;
    private Action<IReadOnlyList<string>>? apply;
    private bool restoring;

    // flush: the host lays out what a restored step changed. The host calls Record after each rebuild of its frame
    // (FrameLayout.Attach).
    public LayoutTracker(Action flush, LayoutHistory? layout = null) { this.flush = flush; Layout = layout ?? new LayoutHistory(); }

    public static bool Handles(string command) => command is "layout.undo" or "layout.redo" or "layout.roll";

    // Starts the history at the arrangement in force: "Opened".
    public void Track(Func<IReadOnlyList<string>> parts, Action<IReadOnlyList<string>> put)
    {
        state = parts; apply = put; Layout.Record("Opened", string.Join(Cut, parts()));
    }

    // After the frame was built again: what is arranged now is so in the step in force too, and is no step of its own.
    public void Record()
    {
        if (restoring || state == null || Layout.Cursor < 0) return;
        string now = Capture();
        if (now == Current.State) return;
        if (Arranged != null) Arranged(now); else Layout.Arrange(now);
    }

    public bool Restore(LayoutStep? step)
    {
        if (step == null || apply == null) return false;
        restoring = true;
        try { apply(step.State.Split(Cut)); flush(); } finally { restoring = false; }
        step.State = Capture();
        Safe.Raise(Restored);
        return true;
    }

    // One named step for everything the change does.
    public void Run(string name, Action change)
    {
        restoring = true;
        try { change(); flush(); } finally { restoring = false; }
        if (state != null && Capture() is var now && Journal?.Invoke(new LayoutStep(name, now)) != true) Layout.Record(name, now);
        Safe.Raise(Restored);
    }

    // layout.undo, layout.redo and layout.roll: why nothing moved, or null.
    public string? Execute(string command, string? argument) => command switch
    {
        "layout.undo" => Restore(Layout.Undo()) ? null : "No layout change to undo",
        "layout.redo" => Restore(Layout.Redo()) ? null : "No layout change to redo",
        _ => int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int step) && Restore(Layout.RollTo(step)) ? null
            : argument == null ? "Roll the layout: it needs the number of a layout step" : "The layout history is already there",
    };
}
