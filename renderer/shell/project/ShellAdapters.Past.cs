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
        try { seat.Frame.AddPane(HistoryViews.Pane, HistoryViews.Title, _panel, null, () => _view is { Fits: true, HasSlot: true } ? _panel.Openings() : [], () => _view.IsOpen); seat.Frame.Model.Itself(() => seat.Frame.Model.Drop(HistoryViews.Pane, FrameModel.Pair, DropZone.Right)); }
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

    // The view of an earlier state takes a pane of Global's camera, or says why it cannot. Its picture may come later than its pane.
    private void SeatPast()
    {
        if (ShellAdapters.Past.StageRect() is not { } rect) return;
        var answer = AskFor(HistoryViews.Pane, "Past", new[] { new ViewSeat("History", HostLibrary.View, rect, 0, Record: HistoryViews.Source) }, ShellAdapters.Past.BindFailed);
        ShellAdapters.Past.Room(answer != SeatAnswer.NoPane, answer is SeatAnswer.Taken or SeatAnswer.NoPane);
    }

    private bool InPast(Vector2 point) => _seats.Shows("History") && ShellAdapters.Past.StageRect() is { } r && point.X >= r.X && point.Y >= r.Y && point.X < r.X + r.Width && point.Y < r.Y + r.Height && _chrome?.Frame.Over(point) is null;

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
