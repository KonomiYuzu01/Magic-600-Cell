using System;
using System.Collections.Generic;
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
            // The outside review's U-8 (8 December 2026): a label that both clips and wraps has a minimum height of one
            // pixel (Godot's rule for the two together), so the pane's body read blank. The lines wrap and are not clipped.
            Label label = ChromeWidgets.Text(line, line.StartsWith("    ", StringComparison.Ordinal) ? "CodeLabel" : line == HistoryViews.NoSnapshot ? "MicroLabel" : "");
            label.AutowrapMode = TextServer.AutowrapMode.WordSmart; label.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            AddChild(label);
        }
    }

    // Keeps the frame's history view with the History dock's selection: a selection offers the view its position,
    // which a pinned view declines (C15); a change of the history counts a held position again and moves a view that
    // follows; and `outline` is handed the pieces the selected entry moved (null for none), for the main pair. The
    // pane's chip and words follow the free views' record. The main pair's own binding is never touched, and hover
    // reaches nothing here. The host calls it once; the answer opens the view, closes it, and stops the following.
    // The dock's rows take a press from here until the following stops.
    // `reopens`: whether the view may open again by itself (below); null is yes.
    public static (Action Open, Action Close, Action Stop) Follow(ChromeFrame frame, HistoryPanel history, FreeViews views, Action<bool[]?> outline, Func<bool[]?> moved,
        Func<bool>? reopens = null)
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
        void Hold(ViewBinding opens)
        {
            panel = new HistoryViewPanel(history, views);
            frame.AddPane(HistoryViews.Pane, HistoryViews.Title, panel, opens);
        }
        // A view closed by its pane's own button is no free view any more: its record and its panel go with it.
        // The outside review's U-9 (8 December 2026): a layout can name the view while none is held, since a layout
        // keeps its arrangement and the view closes with the layout that is left; the tab then read "history.view"
        // over "Pane not available". Entering such a layout opens the view again, on the History dock's selection.
        // Where the host says no (a Jumble session), the layout lets go of the view's place.
        void Layout()
        {
            if (opening || !IsInstanceValid(frame)) return;
            bool named = frame.Model.IsOpen(HistoryViews.Pane);
            if (panel != null && !named) Close();
            else if (panel == null && named)
            {
                if (reopens != null && !reopens()) { frame.Model.Itself(() => frame.Model.Close(HistoryViews.Pane)); return; }
                ViewBinding opens = HistoryViews.Binding(history.Moves, history.Selected);
                opening = true;
                try { Hold(opens); } finally { opening = false; }
                views.Set(HistoryViews.Source, opens);
            }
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
                Hold(opens);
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

// K2 live history pane: head line from drawn confirmation, transparent stage for the record pane, and a short status line when no picture shows.
public sealed partial class PastViewPanel : VBoxContainer
{
    private readonly PastView _view;
    private readonly Func<long, (int? Step, int Total)> _describe;
    private readonly Label _head, _status;
    private readonly Control _stage;

    public PastViewPanel(PastView view, Func<long, (int? Step, int Total)> describe)
    {
        (_view, _describe, Name, FocusMode) = (view, describe, "PastView", FocusModeEnum.None);
        _head = ChromeWidgets.Text("", "MicroLabel", true); _head.Name = "PastHead"; _head.SizeFlagsHorizontal = SizeFlags.ExpandFill; AddChild(_head);
        _stage = new Control { Name = "PastStage", SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill, MouseFilter = MouseFilterEnum.Ignore, FocusMode = FocusModeEnum.None }; AddChild(_stage);
        _status = ChromeWidgets.Text("", "DimLabel"); _status.Name = "PastStatus"; _status.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        _status.HorizontalAlignment = HorizontalAlignment.Center; _status.VerticalAlignment = VerticalAlignment.Center; _status.SetAnchorsPreset(LayoutPreset.FullRect); _status.MouseFilter = MouseFilterEnum.Ignore;
        _stage.AddChild(_status); Refresh();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        _head.Text = _view.HeadLine(_describe); string? note = _view.StatusSentence; _status.Text = note ?? ""; _status.Visible = !_view.ShowsPicture && !string.IsNullOrEmpty(note);
    }

    public PaneRect? StageRect()
    {
        if (!IsInstanceValid(this) || !IsVisibleInTree() || !_view.CanBindPane) return null;
        Rect2 r = _stage.GetGlobalRect(); int w = (int)MathF.Round(r.Size.X), h = (int)MathF.Round(r.Size.Y);
        return w > 0 && h > 0 ? new PaneRect((int)MathF.Round(r.Position.X), (int)MathF.Round(r.Position.Y), w, h) : null;
    }

    public IEnumerable<Rect2> Openings() => StageRect() is { } r ? new[] { new Rect2(r.X, r.Y, r.Width, r.Height) } : Array.Empty<Rect2>();
    public static Button Button(TokenSet t, string tip, Action press) => SessionWidgets.Tool(PastView.Icon, tip, t, press);
}
