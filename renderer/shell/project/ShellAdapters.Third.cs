using System;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters { public static ThirdAdapter Third { get; } = new(); }

/// <summary>
/// Package P10 (P10.1–P10.6, P10.14): the third pane (<c>further</c>, seat <c>third</c>).
/// Opens on <c>0</c> or "Third view" in every room, hosts offered views (including the independent
/// <see cref="ThirdProjection"/> presets on <see cref="HostLibrary.Own"/> without altering Global, Local,
/// or the pair's filter), asks <see cref="ViewSeats"/> for its opening, goes words-only in a drawer, and
/// clears completely on solve close or switch.
/// Per the integrator decision (prep/P10.md), Orbit and Cap entries wait for P10.29 and do not stand in
/// the list before a pane-private visibility bitfield exists.
/// </summary>
internal sealed class ThirdAdapter : IShellAdapter
{
    private ThirdPane? _pane;
    private ThirdPaneView? _view;
    private AdapterSeat? _seat;
    private bool _placing;
    private bool _ownOpened;
    private ThirdProjectionKind? _activeProjection;
    private string? _opening;
    private int _openingCount;
    private D02.ShellLocal.Shape? _localShape;

    public string? Missing => null;
    public ThirdPane? Pane => _pane;
    public bool IsOpen => _pane?.IsOpen == true;
    public bool IsDrawingProjection => _ownOpened && _activeProjection != null && _pane is { IsOpen: true, CanDraw: true };
    public ThirdProjectionKind? ActiveProjection => _activeProjection;
    public int OpeningCount => _openingCount;

    public IPartControl? Part(ChromeFrame frame, CommandRegistry registry)
    {
        if (ShellChrome.SampleOn || !D02.ShellJumble.Solving) return null;
        _pane = new ThirdPane();
        return _view = new ThirdPaneView(_pane, () => frame.Tokens, CloseFromUi);
    }

    public void Attach(AdapterSeat seat)
    {
        if (_pane == null || _view == null) return;
        _seat = seat;
        seat.Feed.Received += OnReceipt;
        seat.Feed.Closed += CloseSolve;
        seat.Frame.Model.Changed += LayoutChanged;
        if (seat.Feed.Last is { } last) OnReceipt(last);
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= OnReceipt;
            seat.Feed.Closed -= CloseSolve;
            seat.Frame.Model.Changed -= LayoutChanged;
        }
        CloseSolve();
        (_seat, _view, _pane, _localShape) = (null, null, null, null);
    }

    // Idle frames make zero host calls; camera/shape/pan syncing runs only on changes in FollowThirdView.
    public void Step(ulong adopted) { }

    public bool Offer(ThirdView entry) => _pane?.Offer(entry) == true;

    public PaneRect? StageRect() => _view?.StageRect();

    public void SetSeatAnswer(SeatAnswer answer, bool inDrawer)
    {
        if (_pane == null) return;
        _pane.SetRoom(inDrawer ? ThirdRoom.Drawer : answer switch
        {
            SeatAnswer.Taken => ThirdRoom.Open,
            SeatAnswer.NoPane => ThirdRoom.NoPane,
            SeatAnswer.Outside => ThirdRoom.Outside,
            _ => ThirdRoom.Overlaps,
        });
    }

    public void SetRoom(bool hasSlot, bool fits)
    {
        if (_pane == null) return;
        _pane.SetRoom(!hasSlot ? ThirdRoom.NoPane : !fits ? ThirdRoom.Outside : ThirdRoom.Open);
    }

    public bool Handles(string command, string? argument)
    {
        if (_seat == null || _pane == null) return false;
        string? trimmed = string.IsNullOrWhiteSpace(argument) ? null : argument.Trim();
        if (command == ThirdPane.OpenRow)
            return trimmed == null || trimmed is "third" or Parts.Further || _pane.Entries.Any(e => string.Equals(e.Id, trimmed, StringComparison.Ordinal));
        if (command == ThirdPane.CloseRow)
            return _pane.IsOpen && (trimmed == null || trimmed is "third" or Parts.Further);
        return false;
    }

    public string? Unavailable(string command, string? argument)
    {
        if (_seat == null || _pane == null || _seat.Feed.Last == null) return SessionRows.NoSession;
        if (command == ThirdPane.CloseRow && !_pane.IsOpen) return "no third view is open";
        return null;
    }

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat || _pane == null) return;
        if (command == ThirdPane.CloseRow) { CloseFromUi(); return; }
        if (command != ThirdPane.OpenRow) return;
        EnsureEntries();
        _pane.Open();
        if (!string.IsNullOrWhiteSpace(argument))
        {
            string trimmed = argument.Trim();
            if (trimmed is not ("third" or Parts.Further)) _pane.Choose(trimmed);
        }
        ShowInFrame(seat);
    }

    public void CloseSolve()
    {
        CloseOwnProjection();
        _opening = null;
        _pane?.CloseSolve();
        CloseInFrame();
    }

    private void CloseFromUi()
    {
        _pane?.Close();
        CloseInFrame();
    }

    private void OnReceipt(CommandReceipt receipt)
    {
        if (_pane == null) return;
        if (receipt.Opens || (_opening != null && receipt.Opening != null && receipt.Opening != _opening))
        {
            CloseOwnProjection();
            _opening = receipt.Opening;
            _pane.SwitchSolve(_opening);
            CloseInFrame();
            EnsureEntries();
            return;
        }
        _opening ??= receipt.Opening;
        if (_pane.Opening == null && _opening != null) _pane.OpenSolve(_opening);
        EnsureEntries();
    }

    private void EnsureEntries()
    {
        if (_pane == null || _seat == null) return;
        foreach (ThirdProjection projection in ThirdProjection.All)
        {
            ThirdProjection captured = projection;
            _pane.Offer(new ThirdView(
                captured.Id,
                captured.Words,
                ViewBinding.Committed,
                () => OpenProjection(captured),
                () => CloseProjection(captured.Kind))
            { Source = ThirdProjection.Source, WantsOpening = true });
        }
    }

    // P10.6: applies the chosen projection preset or raw view strictly to HostLibrary.Own, leaving Global
    // and Local layouts, raw mode, focus, and the pair's filter completely untouched.
    private string? OpenProjection(ThirdProjection projection)
    {
        if (_seat is not { Library: { } library } seat || seat.Host == IntPtr.Zero) return SessionRows.NoSession;
        if (projection.Kind is ThirdProjectionKind.RingSheet or ThirdProjectionKind.HopfRings && !File.Exists(D02.ShellHopf.RingsPath()))
            return "this build has no Hopf ring file";

        bool openedHere = false;
        ThirdProjectionKind? previous = _activeProjection;
        if (!_ownOpened)
        {
            if (library.OpenOwnView(seat.Host) != HostLibrary.Ok) return library.LastError(seat.Host);
            _ownOpened = true;
            openedHere = true;
            _openingCount++;
        }

        string? error = ApplyProjection(library, seat.Host, projection.Kind);
        if (error != null)
        {
            if (openedHere)
            {
                library.CloseOwnView(seat.Host);
                _ownOpened = false;
                _openingCount++;
            }
            else if (previous is { } prev)
            {
                ApplyProjection(library, seat.Host, prev);
            }
            return error;
        }

        _activeProjection = projection.Kind;
        return null;
    }

    private string? ApplyProjection(HostLibrary library, IntPtr host, ThirdProjectionKind kind)
    {
        int code;
        switch (kind)
        {
            case ThirdProjectionKind.Chain:
                code = library.SetViewFocus(host, HostLibrary.Own, HostLibrary.ProjectionPerspective, HostLibrary.FocusNone, -1f, 1f);
                if (code != HostLibrary.Ok) return library.LastError(host);
                code = library.SetViewLayout(host, HostLibrary.Own, null);
                return code == HostLibrary.Ok ? null : library.LastError(host);

            case ThirdProjectionKind.RingSheet:
                code = library.SetViewFocus(host, HostLibrary.Own, HostLibrary.ProjectionPerspective, HostLibrary.FocusNone, -1f, 1f);
                if (code != HostLibrary.Ok) return library.LastError(host);
                code = library.SetViewLayout(host, HostLibrary.Own, D02.ShellHopf.Layout(D02.ShellHopf.RingsPath(), D02.ShellHopf.Sheet));
                return code == HostLibrary.Ok ? null : library.LastError(host);

            case ThirdProjectionKind.HopfRings:
                code = library.SetViewFocus(host, HostLibrary.Own, HostLibrary.ProjectionPerspective, HostLibrary.FocusNone, -1f, 1f);
                if (code != HostLibrary.Ok) return library.LastError(host);
                code = library.SetViewLayout(host, HostLibrary.Own, D02.ShellHopf.Layout(D02.ShellHopf.RingsPath(), D02.ShellHopf.Rings));
                return code == HostLibrary.Ok ? null : library.LastError(host);

            case ThirdProjectionKind.Raw:
                D02.ShellLocal.Shape shape = LocalShape();
                uint cap = (uint)Math.Clamp(D02.ShellLocal.Cap ?? 0, 0, 599);
                code = library.SetViewLayout(host, HostLibrary.Own, null);
                if (code != HostLibrary.Ok) return library.LastError(host);
                code = library.SetViewFocus(host, HostLibrary.Own, HostLibrary.ProjectionStereographic, cap, (float)RawView.DefaultH, shape.Spread);
                return code == HostLibrary.Ok ? null : library.LastError(host);

            default:
                return "unknown projection";
        }
    }

    internal D02.ShellLocal.Shape LocalShape()
    {
        if (_localShape != null) return _localShape;
        string path = D02.ShellLocal.ShapePath();
        return _localShape = File.Exists(path)
            ? D02.ShellLocal.Read(path)
            : new D02.ShellLocal.Shape(HostLibrary.ProjectionOrthographic, D02.ShellShape.D4, 0.24f, 0.82f, 0.04f, 0.9f, 1.0f);
    }

    private void CloseProjection(ThirdProjectionKind kind)
    {
        // Another projection already took over HostLibrary.Own: leave it open.
        if (_activeProjection != kind) return;
        CloseOwnProjection();
    }

    private void CloseOwnProjection()
    {
        _activeProjection = null;
        if (!_ownOpened) return;
        _ownOpened = false;
        _openingCount++;
        if (_seat is { Library: { } library } seat && seat.Host != IntPtr.Zero)
            library.CloseOwnView(seat.Host);
    }

    private void ShowInFrame(AdapterSeat seat)
    {
        _placing = true;
        try
        {
            if (!seat.Frame.Model.IsOpen(Parts.Further))
                seat.Frame.Model.Itself(() => seat.Frame.Model.Drop(Parts.Further, FrameModel.Pair, DropZone.Right));
            else
                seat.Frame.Model.Itself(() => seat.Frame.Model.Activate(Parts.Further));
            seat.Frame.ShowPart(Parts.Further);
        }
        finally { _placing = false; }
        Callable.From(() => _view?.Take()).CallDeferred();
    }

    private void CloseInFrame()
    {
        if (_seat is not { } seat || !GodotObject.IsInstanceValid(seat.Frame)) return;
        _placing = true;
        try
        {
            if (seat.Frame.Model.IsOpen(Parts.Further))
                seat.Frame.Model.Itself(() => seat.Frame.Model.Close(Parts.Further));
        }
        finally { _placing = false; }
    }

    private void LayoutChanged()
    {
        if (!_placing && _pane is { IsOpen: true } && _seat is { } seat && !seat.Frame.Model.IsOpen(Parts.Further))
            _pane.Close();
    }
}

public partial class Shell
{
    private readonly D02.ShellFurther _thirdFurther = new();
    private float[]? _thirdShape, _thirdCamera;
    private (int X, int Y)? _thirdPan;
    private int _thirdOpening;
    private ThirdProjectionKind? _thirdKind;
    private uint? _thirdRawCap;

    private void FollowThirdOpening()
    {
        int count = ShellAdapters.Third.OpeningCount;
        if (_thirdOpening == count) return;
        (_thirdOpening, _thirdShape, _thirdCamera, _thirdPan, _thirdKind, _thirdRawCap) = (count, null, null, null, null, null);
        _seats.Forget("Third");
    }

    /// <summary>P10.4: asks ViewSeats for the third pane's opening; in a drawer asks for none and stays words-only.</summary>
    private void SeatThird()
    {
        if (ShellAdapters.Third.Pane is not { IsOpen: true } pane) return;
        if (_chrome?.Frame.OpensThere(Parts.Further) == false)
        {
            ShellAdapters.Third.SetSeatAnswer(SeatAnswer.Overlaps, inDrawer: true);
            return;
        }
        if (!pane.WantsOpening || ShellAdapters.Third.StageRect() is not { } rect) return;
        // Style slot 0 leaves Global/Local filter and dim bits untouched on the third pane.
        var answer = AskFor(Parts.Further, "Third", new[] { new ViewSeat("Third", HostLibrary.Own, rect, 0) });
        ShellAdapters.Third.SetSeatAnswer(answer, inDrawer: false);
    }

    /// <summary>P10.6: updates HostLibrary.Own's shape, camera, and pan for the active third-pane projection alone.</summary>
    private void FollowThirdView(HostLibrary library)
    {
        if (!_seats.Has("Third") || !ShellAdapters.Third.IsDrawingProjection || ShellAdapters.Third.ActiveProjection is not { } kind)
        {
            (_thirdShape, _thirdCamera, _thirdPan, _thirdKind, _thirdRawCap) = (null, null, null, null, null);
            return;
        }
        if (_thirdKind != kind) (_thirdShape, _thirdCamera, _thirdPan, _thirdKind, _thirdRawCap) = (null, null, null, kind, null);
        if (kind == ThirdProjectionKind.Raw)
        {
            uint cap = (uint)Math.Clamp(D02.ShellLocal.Cap ?? 0, 0, 599);
            if (_thirdRawCap != cap)
            {
                Require(library, "m6h_set_view_focus", library.SetViewFocus(_host, HostLibrary.Own, HostLibrary.ProjectionStereographic, cap, (float)RawView.DefaultH, ShellAdapters.Third.LocalShape().Spread));
                _thirdRawCap = cap;
            }
        }

        PaneRect? rect = ShellAdapters.Third.StageRect();
        double aspect = rect is { Height: > 0 } r ? (double)r.Width / r.Height : 1.0;
        float[]? shape = ThirdProjectionShape(kind, aspect);
        if (shape is not null && (_thirdShape is null || !shape.SequenceEqual(_thirdShape)))
        {
            Require(library, "m6h_set_view_shape", library.SetViewShape(_host, HostLibrary.Own, shape));
            _thirdShape = (float[])shape.Clone();
        }
        float[] camera = kind switch
        {
            ThirdProjectionKind.Chain => _camera.ChainCamera(),
            ThirdProjectionKind.RingSheet => _camera.ColumnMajor(),
            _ => SpinOf(_camera),
        };
        if (_thirdCamera is null || !camera.SequenceEqual(_thirdCamera))
        {
            Require(library, "m6h_set_view_camera", library.SetViewCamera(_host, HostLibrary.Own, camera));
            _thirdCamera = camera;
        }
        var pan = _panSent.TryGetValue(HostLibrary.View, out var moved) ? moved : (0, 0);
        if (_thirdPan != pan)
        {
            Require(library, "m6h_set_view_pan", library.SetViewPan(_host, HostLibrary.Own, pan.Item1, pan.Item2));
            _thirdPan = pan;
        }
    }

    private static float[]? ThirdProjectionShape(ThirdProjectionKind kind, double aspect)
    {
        float[]? baseShape = D02.ShellShape.ChainShape(HostLibrary.View);
        double factor = D02.ShellJumble.Zoom.Factor(HostLibrary.View);
        switch (kind)
        {
            case ThirdProjectionKind.Chain:
                return baseShape;
            case ThirdProjectionKind.RingSheet:
                if (baseShape == null) return null;
                return new[] { baseShape[0], baseShape[1], baseShape[2], (float)Math.Min(JumbleViews.RingSheetFit(aspect) * factor, D02.ShellShape.CoreZoomMax) };
            case ThirdProjectionKind.HopfRings:
                return baseShape;
            case ThirdProjectionKind.Raw:
                float[] raw = D02.ShellLocal.ViewShape(ShellAdapters.Third.LocalShape(), aspect, raw: true);
                raw[3] = (float)Math.Min(raw[3] * factor, D02.ShellShape.CoreZoomMax);
                return raw;
            default:
                return baseShape;
        }
    }

    private bool InThird(Vector2 point) =>
        _seats.Shows("Third") && ShellAdapters.Third.StageRect() is { } r
        && point.X >= r.X && point.Y >= r.Y && point.X < r.X + r.Width && point.Y < r.Y + r.Height
        && _chrome?.Frame.Over(point) is null;

    private bool FollowThirdFurther(InputEvent input, bool blocked) =>
        _thirdFurther.Follow(input, blocked, InThird, HostLibrary.View, _camera,
            D02.ShellJumble.Pan, PaneSize, D02.ShellJumble.Zoom.Factor, D02.ShellJumble.Zoom.Follow);
}
