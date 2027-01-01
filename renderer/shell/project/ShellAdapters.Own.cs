using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters { public static OwnStageAdapter Own { get; } = new(); }

/// <summary>
/// The pane of the solver's own 3D view with stages of the solver's own (K2 step 5). <see cref="Show"/> is the one call
/// that puts a <c>.6cs</c> stage there; which control asks for it is decided with the owner's picks.
/// </summary>
internal sealed class OwnStageAdapter : IOwnStageHost
{
    private readonly OwnStageView _view = new();
    private AdapterSeat? _seat;
    private OwnStagePanel? _panel;
    private bool _placing;

    public OwnStageView View => _view;
    public PaneRect? StageRect() => _panel?.StageRect();

    public void Attach(AdapterSeat seat)
    {
        _seat = seat;
        _view.Changed += Sync;
        seat.Frame.Model.Changed += LayoutChanged;
        seat.Feed.Closed += Close;
    }

    public void Detach()
    {
        if (_seat is { } seat) { seat.Frame.Model.Changed -= LayoutChanged; seat.Feed.Closed -= Close; }
        Close();
        _view.Changed -= Sync;
        _seat = null;
    }

    /// <summary>Opens the view if it is closed and asks for the stage <paramref name="text"/>, called
    /// <paramref name="name"/>. The answer is why nothing happened, or null; the pane says how it goes on.</summary>
    public string? Show(string name, string text)
    {
        if (_seat is not { } seat) return SessionRows.NoSession;
        string? why = _view.Show(name, text, this);
        if (_view.IsOpen) PlacePane(seat);
        return why;
    }

    public void Close() { _view.Close(this); DropPane(); }
    public void Step() => _view.Follow(this);

    private void PlacePane(AdapterSeat seat)
    {
        _placing = true;
        try
        {
            if (_panel != null && GodotObject.IsInstanceValid(_panel) && seat.Frame.Model.IsOpen(OwnStageView.Pane))
            {
                seat.Frame.Model.Itself(() => seat.Frame.Model.Activate(OwnStageView.Pane));
                return;
            }
            DropPane();
            _panel = new OwnStagePanel(_view);
            seat.Frame.AddPane(OwnStageView.Pane, OwnStageView.Title, _panel, null, _panel.Openings);
            seat.Frame.Model.Itself(() => seat.Frame.Model.Drop(OwnStageView.Pane, FrameModel.Pair, DropZone.Right));
        }
        finally { _placing = false; }
    }

    private void DropPane()
    {
        if (_panel == null) return;
        _seat?.Frame.RemovePane(OwnStageView.Pane);
        if (GodotObject.IsInstanceValid(_panel)) _panel.QueueFree();
        _panel = null;
    }

    // The pane's own close button takes it out of the layout: the view goes with it.
    private void LayoutChanged()
    {
        if (!_placing && _panel != null && _view.IsOpen && _seat is { } seat && !seat.Frame.Model.IsOpen(OwnStageView.Pane)) Close();
    }

    private void Sync()
    {
        if (_view.IsOpen) _panel?.Refresh();
        else DropPane();
    }

    public string? OpenOwn() => Call((l, h) => l.OpenOwnView(h));
    public void CloseOwn() => Call((l, h) => l.CloseOwnView(h));
    public string? Ask(string name, string text) => Call((l, h) => l.CheckOwnStage(h, name, text));
    public string? State() => _seat is { Library: { } l } s && s.Host != IntPtr.Zero && l.OwnStage(s.Host) == HostLibrary.Ok ? l.Answer(s.Host) : null;

    private string? Call(Func<HostLibrary, IntPtr, int> call) => _seat is not { Library: { } l } s || s.Host == IntPtr.Zero ? SessionRows.NoSession
        : call(l, s.Host) == HostLibrary.Ok ? null : l.LastError(s.Host);
}

public partial class Shell
{
    private PaneSpec? ownPane, _panedOwn;
    // What the own view was sent last: Global's shape, camera and pan, which it follows.
    private float[]? _ownShape, _ownCamera;
    private (int X, int Y)? _ownPan;
    private int _ownOpening;

    /// <summary>Adds the own view's opening to the surface: it takes a pane after all the others, or says why it cannot.</summary>
    private (Rect2I Area, PaneLayout? Layout) OwnOpenings(Rect2I global, Rect2I area, PaneLayout? main)
    {
        ownPane = null;
        // Before the panes are set: a view that the host closed with its solve takes no pane, camera or shape any more.
        ShellAdapters.Own.Step();
        if (_ownOpening != ShellAdapters.Own.View.Openings)
            (_ownOpening, _panedOwn, _ownShape, _ownCamera, _ownPan) = (ShellAdapters.Own.View.Openings, null, null, null, null);
        if (ShellAdapters.Own.StageRect() is not { } rect) return (area, main);
        if (global.Size.X <= 0 || global.Size.Y <= 0) { ShellAdapters.Own.View.SetRoom(true, false); return (area, main); }
        PaneSpec At(PaneSpec pane) => pane with { Rect = pane.Rect.Offset(area.Position.X, area.Position.Y) };
        var primary = main is { } pair ? pair.Panes.Select(p => p with { Rect = p.Rect.Offset(pair.Surface.X, pair.Surface.Y) }).ToArray()
            : new[] { new PaneSpec("Global", new PaneRect(global.Position.X, global.Position.Y, global.Size.X, global.Size.Y)) };
        var previews = previewPanes.Select(At).ToArray();
        var past = pastPane is { } record ? new[] { At(record) } : Array.Empty<PaneSpec>();
        bool split = main != null && (D02.ShellRaw.On ? D02.ShellRaw.PaneKey.Antipode : D02.ShellSlice.Split);
        bool slot = PastView.AllocatePaneSlot(primary.Length + (split ? 1 : 0) + previews.Length + past.Length, true) is not null;
        var size = DisplayServer.WindowGetSize();
        var others = primary.Concat(previews).Concat(past).ToArray();
        bool fits = ViewPanes.Inside(new PaneRect(0, 0, size.X, size.Y), rect) && !others.Any(p => p.Rect.Overlaps(rect));
        ShellAdapters.Own.View.SetRoom(slot, fits);
        if (!slot || !fits) return (area, main);
        var all = ViewPanes.Layout(others.Append(new PaneSpec("Own", rect)).ToArray());
        var s = all.Surface;
        previewPanes = all.Panes.Skip(primary.Length).Take(previews.Length).ToArray();
        if (past.Length > 0) pastPane = all.Panes[primary.Length + previews.Length];
        ownPane = all.Panes[^1];
        return (new Rect2I(s.X, s.Y, s.Width, s.Height), main == null ? null : new PaneLayout(s, all.Panes.Take(primary.Length).ToArray()));
    }

    private void SetOwnPane(HostLibrary library, uint slot)
    {
        _panedOwn = null;
        if (ownPane is not { } pane || !ShellAdapters.Own.View.IsOpen || slot >= ViewPanes.MaxPanes) return;
        var r = pane.Rect;
        // Style slot 1 is Global's: the own view shows the pieces that Global shows, with the same marks.
        Require(library, "m6h_set_pane", library.SetPane(_host, slot, HostLibrary.Own, r.X, r.Y, (uint)r.Width, (uint)r.Height, 1));
        _panedOwn = pane;
    }

    /// <summary>Lets the own view follow Global's shape, zoom, camera and pan while it is drawn.</summary>
    private void FollowOwnView(HostLibrary library)
    {
        if (_panedOwn is null || !ShellAdapters.Own.View.IsOpen) { (_ownShape, _ownCamera, _ownPan) = (null, null, null); return; }
        if (D02.ShellShape.ChainShape(HostLibrary.View) is { } shape && (_ownShape is null || !shape.SequenceEqual(_ownShape)))
        {
            Require(library, "m6h_set_view_shape", library.SetViewShape(_host, HostLibrary.Own, shape));
            _ownShape = (float[])shape.Clone();
        }
        var camera = _camera.ChainCamera();
        if (_ownCamera is null || !camera.SequenceEqual(_ownCamera))
        {
            Require(library, "m6h_set_view_camera", library.SetViewCamera(_host, HostLibrary.Own, camera));
            _ownCamera = camera;
        }
        var pan = _panSent.TryGetValue(HostLibrary.View, out var moved) ? moved : (0, 0);
        if (_ownPan != pan)
        {
            Require(library, "m6h_set_view_pan", library.SetViewPan(_host, HostLibrary.Own, pan.Item1, pan.Item2));
            _ownPan = pan;
        }
    }

    private bool InOwn(Vector2 point) => _panedOwn is not null && ShellAdapters.Own.StageRect() is { } r && point.X >= r.X && point.Y >= r.Y && point.X < r.X + r.Width && point.Y < r.Y + r.Height;
}
