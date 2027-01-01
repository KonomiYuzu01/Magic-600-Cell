using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters { public static PastAdapter Past { get; } = new(); }

// K2 past view: binds PastView and PastViewPanel to the host's film and record-pane exports.
internal sealed class PastAdapter : IPastHost
{
    private readonly PastView _view = new();
    private AdapterSeat? _seat;
    private PastViewPanel? _panel;
    private bool _openingPane;
    private Func<long, (int? Step, int Total)>? _describe;
    private Func<long?>? _selected, _present;
    private Action<long?>? _told;
    private long? _compared;

    /// <summary>The entry whose state stands beside the present one, or null; Shown says that it is another now.</summary>
    public long? Compared => _view.IsOpen ? _view.Wanted : null;
    public Action? Shown { get; set; }

    public bool Handles(string command, string? arg) => PastView.Handles(command, arg);
    public string? Unavailable(string command, string? arg) => _view.Unavailable(command, arg, _seat?.Feed.Last != null);
    public void Take(CommandReceipt receipt) => _view.Take(receipt, this);
    public void Closed() { _view.CloseSolve(this); DropPane(); Tell(); }
    public void SelectionChanged(long? entry) => _view.Select(entry, this, UserEvent.Click("history"));
    public void Step(bool waits) => _view.Step(this, waits);
    public PaneRect? StageRect() => _panel?.StageRect();
    public void Room(bool hasSlot, bool fits) => _view.SetRoom(hasSlot, fits);
    public void BindFailed(string why) => _view.BindFailed(why);
    public void Attach(AdapterSeat seat, Func<long, (int? Step, int Total)> describe, Func<long?> selected, Func<long?> present, Action<long?> told)
    { (_seat, _describe, _selected, _present, _told) = (seat, describe, selected, present, told); _view.Changed += Sync; seat.Frame.Model.Changed += LayoutChanged; if (seat.Feed.Last is { } last) _view.Take(last, this); }
    public void Detach()
    { if (_seat is { } seat) seat.Frame.Model.Changed -= LayoutChanged; _view.Changed -= Sync; _view.CloseSolve(this); DropPane(); Tell(); (_seat, _describe, _selected, _present, _told) = (null, null, null, null, null); }

    public void Execute(string command, string? arg, UserEvent? asked)
    {
        if (_seat is not { } seat) return;
        if (command == HistoryViews.OpenRow) { if (seat.Prepare() is { } busy) { seat.Frame.Say(busy, true); return; } EnsurePane(seat); _view.Open(PastView.ParseEntry(arg) ?? _selected?.Invoke(), this, asked); }
        else if (command == HistoryViews.CloseRow) { _view.Close(this, asked); DropPane(); }
        else if (command == FreeViews.ReturnRow) { if (seat.Prepare() is { } busy) { seat.Frame.Say(busy, true); return; } _view.Committed(_present?.Invoke(), this, asked); }
    }

    private void EnsurePane(AdapterSeat seat)
    {
        if (_panel != null && GodotObject.IsInstanceValid(_panel) && seat.Frame.Model.IsOpen(HistoryViews.Pane)) { seat.Frame.Model.Itself(() => seat.Frame.Model.Activate(HistoryViews.Pane)); return; }
        DropPane(); _panel = new PastViewPanel(_view, _describe ?? (_ => (null, 0))); _openingPane = true;
        try { seat.Frame.AddPane(HistoryViews.Pane, HistoryViews.Title, _panel, null, _panel.Openings); seat.Frame.Model.Itself(() => seat.Frame.Model.Drop(HistoryViews.Pane, FrameModel.Pair, DropZone.Right)); }
        finally { _openingPane = false; }
    }

    private void DropPane() { if (_panel == null) return; _seat?.Frame.RemovePane(HistoryViews.Pane); if (GodotObject.IsInstanceValid(_panel)) _panel.QueueFree(); _panel = null; }
    private void LayoutChanged() { if (!_openingPane && _view.IsOpen && _seat is { } s && !s.Frame.Model.IsOpen(HistoryViews.Pane)) { _view.Close(this, UserEvent.Click("pane close")); DropPane(); } }
    private void Sync() { if (!_view.IsOpen) DropPane(); else _panel?.Refresh(); Tell(); }
    // Q1.4: the band above the views says that one view shows the past, and of when.
    private void Band() => _seat?.Frame.States.Say(Special.Past, StateBand.Past(_view.IsOpen, _view.IsOpen ? _view.HeadLine(_describe ?? (_ => (null, 0))) : ""), () => Execute(HistoryViews.CloseRow, null, UserEvent.Click("band")));
    // The list was read: the step's number may be known now.
    public void Redraw() { _panel?.Refresh(); Band(); }
    private void Tell() { Band(); if (Compared == _compared) return; _compared = Compared; _told?.Invoke(_compared); Shown?.Invoke(); }

    public string? OpenView(string view, string source, UserEvent? asked) => _seat is not { } seat ? SessionRows.NoSession
        : PastView.NotOpened(seat.Send(HistoryViews.OpenRow, $"{{\"view\":\"{view}\",\"source\":{{\"built_in\":\"{source}\"}}}}", asked));
    public (PastFilmState?, string?) FilmOpen(string view) => AskFilm((l, h) => l.FilmOpen(h, view));
    public (PastFilmState?, string?) FilmAt(string view, uint pos) => AskFilm((l, h) => l.FilmAt(h, view, pos));
    public (PastFilmState?, string?) FilmState(string view) => AskFilm((l, h) => l.FilmState(h, view));
    public void FilmClose(string view, UserEvent? asked) { if (_seat is { Library: { } l } s && s.Host != IntPtr.Zero) l.FilmClose(s.Host, view); }
    public long? ReadSolve(SolveMoment present) => _seat is { Library: { } l } s && s.Host != IntPtr.Zero && l.SolveRead(s.Host, PastView.SolveRequest, present) is SolveTold<PastSolveId> t && !s.Follow() ? t.Value.Solve : null;
    private (PastFilmState?, string?) AskFilm(Func<HostLibrary, IntPtr, int> call) => _seat is not { Library: { } l } s || s.Host == IntPtr.Zero ? (null, SessionRows.NoSession)
        : call(l, s.Host) != HostLibrary.Ok ? (null, l.LastError(s.Host)) : PastView.ParseState(l.Answer(s.Host)) is { } st ? (st, null) : (null, "Could not read the record state.");
}

public partial class Shell
{
    private readonly PastDrag _pastDrag = new();
    private PaneSpec? pastPane, _panedPast;
    private uint pastFirst;
    private bool pastWaits;

    private (Rect2I Area, PaneLayout? Layout) PastOpenings(Rect2I global, Rect2I area, PaneLayout? main)
    {
        pastPane = null;
        if (ShellAdapters.Past.StageRect() is not { } rect || global.Size.X <= 0 || global.Size.Y <= 0) return (area, main);
        var primary = main is { } pair ? pair.Panes.Select(p => p with { Rect = p.Rect.Offset(pair.Surface.X, pair.Surface.Y) }).ToArray()
            : new[] { new PaneSpec("Global", new PaneRect(global.Position.X, global.Position.Y, global.Size.X, global.Size.Y)) };
        var previews = previewPanes.Select(p => p with { Rect = p.Rect.Offset(area.Position.X, area.Position.Y) }).ToArray();
        bool split = main != null && (D02.ShellRaw.On ? D02.ShellRaw.PaneKey.Antipode : D02.ShellSlice.Split);
        if (PastView.AllocatePaneSlot(primary.Length + (split ? 1 : 0) + previews.Length, true) is null) { ShellAdapters.Past.Room(false, true); return (area, main); }
        var size = DisplayServer.WindowGetSize();
        bool fits = ViewPanes.Inside(new PaneRect(0, 0, size.X, size.Y), rect) && !primary.Concat(previews).Any(p => p.Rect.Overlaps(rect));
        ShellAdapters.Past.Room(true, fits);
        if (!fits) return (area, main);
        var all = ViewPanes.Layout(primary.Concat(previews).Append(new PaneSpec("History", rect)).ToArray());
        var s = all.Surface; previewPanes = all.Panes.Skip(primary.Length).Take(previews.Length).ToArray(); pastPane = all.Panes[^1];
        return (new Rect2I(s.X, s.Y, s.Width, s.Height), main == null ? null : new PaneLayout(s, all.Panes.Take(primary.Length).ToArray()));
    }

    private void SetPastPane(HostLibrary library, uint slot)
    {
        pastFirst = slot; pastWaits = false;
        if (pastPane is not { } pane) { _panedPast = null; return; }
        if (slot >= ViewPanes.MaxPanes) { ShellAdapters.Past.Room(false, true); _panedPast = null; return; }
        var r = pane.Rect;
        Require(library, "m6h_set_pane", library.SetPane(_host, slot, HostLibrary.View, r.X, r.Y, (uint)r.Width, (uint)r.Height, 0));
        if (library.SetPaneRecord(_host, slot, HistoryViews.Source) != HostLibrary.Ok)
        { Require(library, "m6h_clear_pane", library.ClearPane(_host, slot)); pastWaits = true; ShellAdapters.Past.BindFailed(library.LastError(_host)); }
        _panedPast = pastPane;
    }

    private bool InPast(Vector2 point) => _panedPast is not null && ShellAdapters.Past.StageRect() is { } r && point.X >= r.X && point.Y >= r.Y && point.X < r.X + r.Width && point.Y < r.Y + r.Height;

    private bool TurnPast(InputEvent input, bool blocked) => TurnPane(_pastDrag, input, blocked, InPast);

    // A drag that starts in a further 3D pane turns the camera that the pane shares with Global.
    private bool TurnPane(PastDrag drag, InputEvent input, bool blocked, Func<Vector2, bool> within)
    {
        bool isPress = input is InputEventMouseButton { Pressed: true }, isRel = input is InputEventMouseButton { Pressed: false }, isMot = input is InputEventMouseMotion;
        int btn = input is InputEventMouseButton b ? (b.ButtonIndex == MouseButton.Left ? 1 : b.ButtonIndex == MouseButton.Right ? 2 : 0) : 0;
        bool ctrl = input is InputEventMouseButton bc && bc.CtrlPressed, starts = input is InputEventMouseButton bp && _camera.Armed == D02.ShellCamera.DragKind.None && within(bp.Position);
        return drag.Follow(blocked, isPress, isRel, isMot, btn, ctrl, starts, () => _camera.Follow(input, within), _camera.LetGo);
    }
}
