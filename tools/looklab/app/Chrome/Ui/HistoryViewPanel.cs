using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D03.16 (C14): a history view on sample data. It is a free view bound to a history position, so its pane's head
// carries the binding chip; the body says the position, the entry at it and its moves in words, because the core
// opens no snapshot of a past state until K2. Its source is the free views' record (ADR-D03.17, C15): a pinned view
// keeps its position, and a view returned to committed says so. It holds no state of its own.
public sealed partial class HistoryViewPanel : VBoxContainer
{
    public const string NodeName = "HistoryView";
    private readonly HistoryPanel history;
    private readonly FreeViews views;

    public HistoryViewPanel(HistoryPanel history, FreeViews views)
    {
        this.history = history; this.views = views; Name = NodeName;
        Refresh();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        SessionWidgets.Clear(this);
        ViewBinding binding = views.Of(HistoryViews.Source) ?? HistoryViews.Binding(history.Moves, history.Selected);
        foreach (string line in HistoryViews.Lines(history.Moves, binding, history.Selected != null))
        {
            Label label = ChromeWidgets.Text(line, line.StartsWith("    ", StringComparison.Ordinal) ? "CodeLabel" : line == HistoryViews.NoSnapshot ? "MicroLabel" : "", true);
            label.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            AddChild(label);
        }
    }

    // Keeps the frame's history view with the History dock's selection: a selection offers the view its position,
    // which a pinned view declines (C15); a change of the history counts a held position again and moves a view that
    // follows; and `outline` is handed the pieces the selected entry moved (null for none), for the main pair. The
    // pane's chip and words follow the free views' record. The main pair's own binding is never touched, and hover
    // reaches nothing here. The host calls it once; the answer opens the view, closes it, and stops the following.
    // The dock's rows take a press from here until the following stops.
    public static (Action Open, Action Close, Action Stop) Follow(ChromeFrame frame, HistoryPanel history, FreeViews views, Action<bool[]?> outline, Func<bool[]?> moved)
    {
        HistoryViewPanel? panel = null; bool opening = false;
        void Selected()
        {
            if (!IsInstanceValid(frame)) return;
            views.Drive(HistoryViews.Source, HistoryViews.Binding(history.Moves, history.Selected));
            outline(moved());
        }
        void Moved()
        {
            if (!IsInstanceValid(frame)) return;
            if (views.Of(HistoryViews.Source) is { } now)
            {
                if (now.Pinned) views.Set(HistoryViews.Source, HistoryViews.Recount(now, history.Moves));
                else if (now.Source == BindingSource.History) views.Drive(HistoryViews.Source, HistoryViews.Binding(history.Moves, history.Selected));
            }
            outline(moved());
        }
        void Shown(string view)
        {
            if (view != HistoryViews.Source || !IsInstanceValid(frame) || views.Of(view) is not { } binding) return;
            if (panel == null || !IsInstanceValid(panel) || !frame.Model.IsOpen(HistoryViews.Pane)) return;
            frame.Bind(HistoryViews.Pane, binding);
            panel.Refresh();
        }
        void Close()
        {
            frame.RemovePane(HistoryViews.Pane);
            views.Close(HistoryViews.Source);
            if (panel != null && IsInstanceValid(panel)) panel.QueueFree();
            panel = null;
        }
        // A view closed by its pane's own button is no free view any more: its record and its panel go with it.
        void Layout()
        {
            if (!opening && panel != null && IsInstanceValid(frame) && !frame.Model.IsOpen(HistoryViews.Pane)) Close();
        }
        history.SelectionChanged += Selected;
        history.Moves.Changed += Moved;
        views.Changed += Shown;
        frame.Model.Changed += Layout;
        history.Selects = true; history.Refresh();
        void Open()
        {
            if (frame.Model.IsOpen(HistoryViews.Pane)) { frame.Model.Activate(HistoryViews.Pane); return; }
            ViewBinding opens = HistoryViews.Binding(history.Moves, history.Selected);
            opening = true;
            try
            {
                panel = new HistoryViewPanel(history, views);
                frame.AddPane(HistoryViews.Pane, HistoryViews.Title, panel, opens);
                frame.Model.Drop(HistoryViews.Pane, FrameModel.Pair, DropZone.Right);
            }
            finally { opening = false; }
            views.Set(HistoryViews.Source, opens);
        }
        void Stop()
        {
            history.Select(null);
            history.SelectionChanged -= Selected;
            history.Moves.Changed -= Moved;
            views.Changed -= Shown;
            frame.Model.Changed -= Layout;
            history.Selects = false; history.Refresh();
        }
        return (Open, Close, Stop);
    }
}
