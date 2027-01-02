using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The core's pane calls through the host's library, for <see cref="ViewSeats"/> alone.</summary>
internal sealed record HostPanes(HostLibrary Library, IntPtr Host) : IPaneCalls
{
    public int Set(uint pane, ulong view, PaneRect at, uint style) => Library.SetPane(Host, pane, view, at.X, at.Y, (uint)at.Width, (uint)at.Height, style);
    public int Flags(uint pane, uint flags) => Library.SetPaneFlags(Host, pane, flags);
    public int Record(uint pane, string view) => Library.SetPaneRecord(Host, pane, view);
    public int Clear(uint pane) => Library.ClearPane(Host, pane);
    public string Error() => Library.LastError(Host);
}

public partial class Shell
{
    private readonly ViewSeats _seats = new();

    /// <summary>What both views draw beside the state (ViewSeats.Begin), asked at each step; and what they have of it. The preview sets the first.</summary>
    internal static Func<uint>? PairWish { get; set; }
    internal uint PairFlags => _seats.PairFlags;

    private static PaneRect At(Rect2I r) => new(r.Position.X, r.Position.Y, r.Size.X, r.Size.Y);

    /// <summary>
    /// ADR-D02 B18c: the openings of this step. Global's alone, or Global's and Local's while Local is drawn; then the further views, which
    /// take what is left of the core's panes.
    /// </summary>
    private (Rect2I Area, PaneLayout? Layout) Openings(Rect2I global)
    {
        PaneRect main = At(global), other = _localOpen && _chrome is { } chrome && !main.IsEmpty ? At(chrome.LocalOpening()) : default;
        var raw = D02.ShellRaw.PaneKey;
        // Containers can be between layouts: two openings that overlap now are one, and Local waits.
        _seats.Begin(At(new Rect2I(Vector2I.Zero, DisplayServer.WindowGetSize())), main, other.IsEmpty || other.Overlaps(main) ? null : other, new(D02.ShellSlice.Split, raw.On, raw.Antipode), PairWish?.Invoke() ?? 0);
        // Before the panes are set: a view that the host closed with its solve takes no pane, camera or shape any more.
        FollowOwnOpening();
        FollowThirdOpening();
        if (!main.IsEmpty)
        {
            SeatPast();
            SeatOwn();
            SeatThird();
        }
        // The core draws nothing while Global is hidden, so the own view opens no hole in the window either.
        else if (ShellAdapters.Own.StageRect() is not null) ShellAdapters.Own.View.SetRoom(true, false);
        if (main.IsEmpty && ShellAdapters.Third.StageRect() is not null) ShellAdapters.Third.SetRoom(true, false);
        var area = _seats.Surface;
        return (new Rect2I(area.X, area.Y, area.Width, area.Height), _seats.Pair);
    }

    /// <summary>The openings of a pane of the window. One that waits in a drawer lies over other views and parts, and gets none.</summary>
    private SeatAnswer AskFor(string pane, string owner, IReadOnlyList<ViewSeat> seats, Action<string>? refused = null) =>
        _chrome?.Frame.OpensThere(pane) == false ? SeatAnswer.Overlaps : _seats.Ask(owner, seats, refused);

    /// <summary>
    /// Brings the core's panes to the openings, once the surface has its new rectangle and viewport, so that the panes lie inside it. No
    /// pane (one-view frames) while Global stands alone.
    /// </summary>
    private void SetPanes(HostLibrary library, Rect2I global, PaneLayout? layout)
    {
        IReadOnlyList<ViewSeat> local = Array.Empty<ViewSeat>();
        // B17: Global's pane draws with style slot 1.
        if (!_seats.Lay(new HostPanes(library, _host), new ViewSeat("Global", HostLibrary.View, At(global), 1), () => local = LocalPanes(At(_chrome!.LocalOpening())))) return;
        if (local.Count > 0 && _localShape is { } shape)
        {
            var first = local[0].At;
            var aspect = first.Height > 0 ? (double)first.Width / first.Height : 1;
            Require(library, "m6h_set_view_shape", D02.ShellShape.Set(library, _host, HostLibrary.Local, D02.ShellLocal.ViewShape(shape, aspect, D02.ShellRaw.On)));
            Require(library, "m6h_set_view_shape", D02.ShellShape.ApplyZoom(library, _host, HostLibrary.Local, D02.ShellJumble.Zoom.Factor(HostLibrary.Local)));
            D02.ShellPick.ViewMoved();
        }
        _layout = layout;
    }

    /// <summary>
    /// Local's panes. ADR-D02 B20: it draws its cut slice with slot 2, or, while the split key is held, as two linked copies of the one view, the
    /// outside layer (slot 2) and the inside layer (slot 3) side by side (D02.ShellStyle sets the three slots). B21: the raw view draws Local's
    /// chart with slot 2 and, with the antipode, the antipode chart beside it.
    /// </summary>
    private static IReadOnlyList<ViewSeat> LocalPanes(PaneRect at)
    {
        var opening = new PaneSpec("Local", at);
        return D02.ShellRaw.On
            ? D02.ShellRaw.Panes(opening).Select(raw => new ViewSeat("Local", HostLibrary.Local, raw.Pane.Rect, 2, raw.Antipode ? HostLibrary.PaneAntipode : 0)).ToArray()
            : D02.ShellSlice.Panes(opening).Select(half => new ViewSeat("Local", HostLibrary.Local, half.Pane.Rect, half.Layer == SliceLayer.Inside ? 3u : 2u)).ToArray();
    }
}
