using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The edge that something comes from and goes back to. None: it has no edge, and the ground over it fades.
public enum MoveEdge { None, Left, Right, Top, Bottom }

// One of the window's own moves (S7.9): a panel, a drawer, a tab or a room. Places are where the ground lies over the change, in the frame's pixels.
public sealed record WindowChange(string Name, string Move, bool Opens, MoveEdge Edge, IReadOnlyList<PaneRect> Places);

public static class WindowMoves
{
    public const string PanelOpen = "panel.open", PanelClose = "panel.close", Drawer = "dock.open", Tab = "tab.change", Room = "room.change";

    // What moved between two layouts of the seats, where the solver opened, closed or chose something. A new size is none, and neither is a window that is
    // made. The views jump: nothing lies over the puzzle for a move of something else.
    public static IReadOnlyList<WindowChange> Between(IReadOnlyList<SeatNow> was, IReadOnlyList<SeatNow> now, bool room, PaneRect window)
    {
        if (was.Count == 0 || now.Count == 0) return Array.Empty<WindowChange>(); bool Moves(SeatNow seat) => (!Seats.Stays(seat.Place.Seat.Id) || seat.Drawer) && !(Seats.IsView(seat.Place.Seat.Id) && !seat.Drawer) && !seat.Place.At.IsEmpty;
        if (room) return now.Where(seat => seat.Open && Moves(seat)).Select(seat => seat.Place.At).ToArray() is { Length: > 0 } places ? new[] { new WindowChange("room", Room, true, MoveEdge.None, places) } : Array.Empty<WindowChange>();
        var all = new List<WindowChange>();
        foreach (string key in was.Concat(now).Select(seat => seat.Key).Distinct())
        {
            SeatNow? had = was.FirstOrDefault(seat => seat.Key == key), has = now.FirstOrDefault(seat => seat.Key == key); bool before = had is { Open: true }, after = has is { Open: true };
            if ((after ? has : had) is not { } seat || !Moves(seat) || !before && !after) continue;
            if (before != after) all.Add(new WindowChange("seat." + key, seat.Drawer ? Drawer : after ? PanelOpen : PanelClose, after, EdgeOf(seat.Place.At, window), new[] { seat.Place.At }));
            else if (had!.Front != has!.Front && has.Front != null) all.Add(new WindowChange("tab." + key, Tab, true, MoveEdge.None, new[] { seat.Place.At }));
        }
        return all;
    }

    // The edge that it comes from: what is wide comes down or up, and what is tall from the nearer side.
    public static MoveEdge EdgeOf(PaneRect at, PaneRect window) => at.Width > at.Height ? window.Bottom - at.Bottom <= at.Y - window.Y ? MoveEdge.Bottom : MoveEdge.Top : at.X - window.X <= window.Right - at.Right ? MoveEdge.Left : MoveEdge.Right;

    // Where the ground lies over what has changed already. An opening uncovers it from its edge on; what has closed has gone at once, and the ground that lies
    // in its place goes back to the edge. So one line runs to and fro, and a move that is turned round shows no jump. Without an edge it is the whole place.
    public static (double X, double Y, double Width, double Height) Ground(PaneRect at, MoveEdge edge, bool opens, double way)
    {
        double wide = at.Width * (opens ? 1 - way : way), high = at.Height * (opens ? 1 - way : way);
        return edge switch
        {
            MoveEdge.Left => (opens ? at.Right - wide : at.X, at.Y, wide, at.Height), MoveEdge.Right => (opens ? at.X : at.Right - wide, at.Y, wide, at.Height),
            MoveEdge.Top => (at.X, opens ? at.Bottom - high : at.Y, at.Width, high), MoveEdge.Bottom => (at.X, opens ? at.Y : at.Bottom - high, at.Width, high), _ => (at.X, at.Y, at.Width, at.Height),
        };
    }
}
