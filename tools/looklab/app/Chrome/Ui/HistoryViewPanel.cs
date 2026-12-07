using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D03.16 (C14): a history view on sample data. It is a free view bound to a history position, so its pane's head
// carries the binding chip; the body says the position, the selected entry and its moves in words, because the core
// opens no snapshot of a past state until K2. It holds no state of its own.
public sealed partial class HistoryViewPanel : VBoxContainer
{
    public const string NodeName = "HistoryView";
    private readonly HistoryPanel history;

    public HistoryViewPanel(HistoryPanel history)
    {
        this.history = history; Name = NodeName;
        Refresh();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        SessionWidgets.Clear(this);
        foreach (string line in HistoryViews.Lines(history.Moves, history.Selected))
        {
            Label label = ChromeWidgets.Text(line, line.StartsWith("    ", StringComparison.Ordinal) ? "CodeLabel" : line == HistoryViews.NoSnapshot ? "MicroLabel" : "", true);
            label.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            AddChild(label);
        }
    }

    // Keeps the frame's history view with the History dock's selection: the pane's binding and words follow a
    // selection and a change of the history, and `outline` is handed the pieces the selected entry moved (null for
    // none), for the main pair. The main pair's own binding is never touched, and hover reaches nothing here. The
    // host calls it once; the answer opens the view, closes it, and stops the following. The dock's rows take a press
    // from here until the following stops.
    public static (Action Open, Action Close, Action Stop) Follow(ChromeFrame frame, HistoryPanel history, Action<bool[]?> outline, Func<bool[]?> moved)
    {
        HistoryViewPanel? panel = null;
        void Changed()
        {
            if (!IsInstanceValid(frame)) return;
            if (panel != null && IsInstanceValid(panel) && frame.Model.IsOpen(HistoryViews.Pane))
            {
                frame.Bind(HistoryViews.Pane, HistoryViews.Binding(history.Moves, history.Selected));
                panel.Refresh();
            }
            outline(moved());
        }
        history.SelectionChanged += Changed;
        history.Moves.Changed += Changed;
        history.Selects = true; history.Refresh();
        void Open()
        {
            if (frame.Model.IsOpen(HistoryViews.Pane)) { frame.Model.Activate(HistoryViews.Pane); return; }
            panel = new HistoryViewPanel(history);
            frame.AddPane(HistoryViews.Pane, HistoryViews.Title, panel, HistoryViews.Binding(history.Moves, history.Selected));
            frame.Model.Drop(HistoryViews.Pane, FrameModel.Pair, DropZone.Right);
        }
        void Close()
        {
            frame.RemovePane(HistoryViews.Pane);
            if (panel != null && IsInstanceValid(panel)) panel.QueueFree();
            panel = null;
        }
        void Stop()
        {
            history.Select(null);
            history.SelectionChanged -= Changed;
            history.Moves.Changed -= Changed;
            history.Selects = false; history.Refresh();
        }
        return (Open, Close, Stop);
    }
}
