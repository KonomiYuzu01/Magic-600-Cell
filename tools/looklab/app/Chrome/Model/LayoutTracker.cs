using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// The arrangement of the frame (appearance, workspace, pane layout, view labels, key bindings and the maximised pair,
// FrameLayout's parts). What the solver arranges by hand is no step of any history (owner, 31 December 2026, Q2.3; it
// was one under ADR-D01.14): a layout is stored under a name and brought back. What a script or an applied preview does
// to it (Run) is one step that layout.undo takes back. It never holds a move, and a move never moves it. One copy, shared
// by Look Lab's sample session (LabDemo) and the product (owner, 26 November 2026).
public sealed class LayoutTracker
{
    // The parts of a step, joined into one stored state.
    public const string Cut = "\n\u001e\n";
    // The sixth part, in words: the maximised pair (ADR-D03.7), and whether the solver closed the pane that the window stands in the
    // layout by itself, the steps of a live solve. A stored arrangement holds neither, so they are a part of its own: a
    // restored step puts both back as they were. An open solve also says there that the layout stands at its own arrangement.
    public const string Maximised = "maximised", Bared = "bared", Own = "own";
    public static string MaximisedPart(FrameModel model, bool bared = false) => string.Join(" ", new[] { model.PairMaximised ? Maximised : "", bared ? Bared : "" }.Where(word => word != ""));
    public static bool Says(IReadOnlyList<string> parts, string word) => parts.Count > 5 && parts[5].Split(' ').Contains(word);
    // Puts back a step's pane layout and its maximised pair as one change of the frame model. stand: puts up the window's pane,
    // or has it closed where the solver had closed it, since the arrangement knows it only where their hand moved it.
    public static bool ApplyPanes(FrameModel model, IReadOnlyList<string> parts, Action<bool>? stand = null)
    {
        bool put = model.Apply(parts[2], Says(parts, Maximised));
        stand?.Invoke(Says(parts, Bared));
        return put;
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
        Layout.Show(steps, at);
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
        if (ReferenceEquals(step, Current)) Layout.Arrange(Capture()); else step.State = Capture();
        Safe.Raise(Restored);
        return true;
    }

    // The parts that the way back or forth changes, while its step is put back (LayoutHistory.Passed); null for any other.
    public IReadOnlyList<string>? Passing { get; private set; }
    private bool Moves(LayoutStep? step)
    {
        Passing = Layout.Passed;
        try { return Restore(step); } finally { Passing = null; }
    }

    // What changes the layout and is no step of the history: the step in force stands with it.
    public void Change(Action change)
    {
        restoring = true;
        try { change(); flush(); } finally { restoring = false; }
        if (state != null && Layout.Cursor >= 0) Layout.Arrange(Capture());
        Safe.Raise(Restored);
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
        "layout.undo" => Moves(Layout.Undo()) ? null : "No layout change to undo",
        "layout.redo" => Moves(Layout.Redo()) ? null : "No layout change to redo",
        _ => int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int step) && Moves(Layout.RollTo(step)) ? null
            : argument == null ? "Roll the layout: it needs the number of a layout step" : "The layout history is already there",
    };
}
