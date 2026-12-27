using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

public partial class Shell
{
    private static Shell? _stampShell;
    private long _piecePanesStamp;
    private D02.ShellGrip.GripPane[]? _piecePanes;

    /// <summary>Zero-allocation stamp of the views' camera, layout, slice and cap state; null before the first pane read.</summary>
    internal static long? CurrentViewStamp() => _stampShell is { } shell && GodotObject.IsInstanceValid(shell) ? shell.ComputeViewStamp() : null;

    private long ComputeViewStamp()
    {
        var seen = new HashCode();
        seen.Add(_area);
        seen.Add(_layout is not null);
        seen.Add(_paned.Global);
        seen.Add(_paned.Local);
        seen.Add(_localOpen);
        seen.Add(_localCap);
        seen.Add(_panedSplit);
        seen.Add(_panedRaw);
        seen.Add(D02.ShellHopf.Drawn);
        seen.Add(D02.ShellStyle.SliceSent);
        seen.Add(D02.ShellSlice.Split);
        seen.Add(D02.ShellSlice.Model.Shell);
        seen.Add(D02.ShellRaw.On);
        seen.Add(D02.ShellRaw.PaneKey);
        seen.Add(D02.ShellTurn.Cap);
        seen.Add(D02.ShellTurn.RowRevision);
        seen.Add(D02.ShellTurn.Row is not null);
        seen.Add(D02.ShellShape.SentZoom(HostLibrary.View));
        seen.Add(D02.ShellShape.SentZoom(HostLibrary.Local));
        seen.Add(_panSent.GetValueOrDefault(HostLibrary.View));
        seen.Add(_panSent.GetValueOrDefault(HostLibrary.Local));
        seen.Add(D02.ShellLocal.FocusCos);
        var q = _camera.Q;
        for (int i = 0; i < q.Length; i++) seen.Add(q[i]);
        var spin = _camera.Spin;
        for (int i = 0; i < spin.Length; i++) seen.Add(spin[i]);
        var localSpin = D02.ShellLocal.Camera(_camera).Spin;
        for (int i = 0; i < localSpin.Length; i++) seen.Add(localSpin[i]);
        return seen.ToHashCode();
    }

    /// <summary>K2, for what stands beside a piece: the views as they are drawn now, and a number that is another one whenever a
    /// view turned, zoomed, was panned or has another size, layout, slice or cap. Cached when nothing changed.</summary>
    private (long Seen, IReadOnlyList<D02.ShellGrip.GripPane> Panes) PiecePanes(CorePlaces places)
    {
        _stampShell = this;
        long stamp = ComputeViewStamp();
        if (_piecePanes is not null && stamp == _piecePanesStamp) return (stamp, _piecePanes);
        _globalShape ??= D02.ShellShape.Read(D02.ShellShape.OpeningPath());
        _piecePanes = GripPanes(places).ToArray();
        _piecePanesStamp = stamp;
        return (stamp, _piecePanes);
    }
}
