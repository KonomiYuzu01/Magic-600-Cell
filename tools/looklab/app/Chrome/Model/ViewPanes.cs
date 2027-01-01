using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// A rectangle in whole pixels: a view's opening in the window, or a pane in the core's surface.
public readonly record struct PaneRect(int X, int Y, int Width, int Height)
{
    public int Right => X + Width;
    public int Bottom => Y + Height;
    public bool IsEmpty => Width <= 0 || Height <= 0;
    public bool Contains(int x, int y) => x >= X && x < Right && y >= Y && y < Bottom;
    public bool Overlaps(PaneRect other) => X < other.Right && other.X < Right && Y < other.Bottom && other.Y < Bottom;
    public PaneRect Offset(int dx, int dy) => this with { X = X + dx, Y = Y + dy };
}

// One pane of a composite frame: the view it draws and its rectangle in the surface.
public sealed record PaneSpec(string View, PaneRect Rect);

// The surface over the drawn openings (its rectangle in the window) and each pane within it.
public sealed record PaneLayout(PaneRect Surface, IReadOnlyList<PaneSpec> Panes);

// Two drawn views on one surface (ADR-D02 build step B18c): the core's surface covers the bounding box of the drawn
// openings, and each opening is a pane of the composite frame (core ABI 8, host 11). At most four panes; they never
// overlap. A point in the window resolves to the pane it lands in, or to nothing.
public static class ViewPanes
{
    public const int MaxPanes = 4;
    public const int MainSlotMinHeight = 128;
    // The least side of the core's surface.
    public const int LeastSurface = 128;
    // The rectangle, as much larger on both sides as it takes to be at least that long and that high. Nothing stays nothing.
    public static PaneRect AtLeast(PaneRect of, int least)
    {
        if (of.IsEmpty) return of;
        int wide = Math.Max(of.Width, least), high = Math.Max(of.Height, least);
        return new PaneRect(of.X - (wide - of.Width) / 2, of.Y - (high - of.Height) / 2, wide, high);
    }

    // A split Local leaves one opening for the preview. The chosen side returns when there is space again.
    public static PreviewSide Comparison(PreviewSide side, int mainPanes) =>
        side == PreviewSide.Both && mainPanes + 2 > MaxPanes ? PreviewSide.After : side;

    // The surface and the panes for openings given in window pixels. Refused: no opening, a fifth, an empty one, or
    // two that overlap.
    public static PaneLayout Layout(IReadOnlyList<PaneSpec> openings)
    {
        if (openings.Count == 0) throw new ArgumentException("a composite frame needs at least one pane");
        if (openings.Count > MaxPanes) throw new ArgumentException("a composite frame has at most " + MaxPanes + " panes; a fifth is refused");
        if (openings.Any(o => o.Rect.IsEmpty)) throw new ArgumentException("a pane's opening is empty");
        for (int i = 0; i < openings.Count; i++)
            for (int j = i + 1; j < openings.Count; j++)
                if (openings[i].Rect.Overlaps(openings[j].Rect))
                    throw new ArgumentException("the openings of " + openings[i].View + " and " + openings[j].View + " overlap");
        int left = openings.Min(o => o.Rect.X), top = openings.Min(o => o.Rect.Y);
        int right = openings.Max(o => o.Rect.Right), bottom = openings.Max(o => o.Rect.Bottom);
        var surface = new PaneRect(left, top, right - left, bottom - top);
        return new PaneLayout(surface, openings.Select(o => o with { Rect = o.Rect.Offset(-left, -top) }).ToArray());
    }

    // K2 P4-05: whether an opening lies in the window with all of it; what lies outside is on no screen.
    public static bool Inside(PaneRect window, PaneRect opening) => !opening.IsEmpty
        && opening.X >= window.X && opening.Y >= window.Y && opening.Right <= window.Right && opening.Bottom <= window.Bottom;

    // Two side-by-side panes of one view's opening (B20's held split, B21's antipode chart): the left takes the floor
    // of half the width, the right the rest.
    public static IReadOnlyList<PaneSpec> Split(PaneSpec opening)
    {
        if (opening.Rect.Width < 2 || opening.Rect.Height <= 0) throw new ArgumentException("an opening too narrow to split");
        int half = opening.Rect.Width / 2;
        return new[]
        {
            opening with { Rect = opening.Rect with { Width = half } },
            opening with { Rect = opening.Rect with { X = opening.Rect.X + half, Width = opening.Rect.Width - half } },
        };
    }

    // The pane a window point lands in: its view and the point in surface pixels; nothing between or outside the panes.
    public static (string View, int X, int Y)? Hit(PaneLayout layout, int x, int y)
    {
        int sx = x - layout.Surface.X, sy = y - layout.Surface.Y;
        foreach (PaneSpec pane in layout.Panes)
            if (pane.Rect.Contains(sx, sy)) return (pane.View, sx, sy);
        return null;
    }

    // Whether a pick reply may be taken: only from the view the click resolved to (B18c drops any other).
    public static bool Takes(string clicked, string replied) => string.Equals(clicked, replied, StringComparison.Ordinal);

    // The chrome's opaque ground over `all` with every opening cut out (B18c: Global's and Local's), as rectangles in
    // horizontal bands that cover every pixel of `all` outside the openings exactly once and no pixel inside one.
    public static IReadOnlyList<PaneRect> Ground(PaneRect all, IReadOnlyList<PaneRect> openings)
    {
        var holes = new List<PaneRect>();
        foreach (PaneRect o in openings)
        {
            int left = Math.Max(o.X, all.X), top = Math.Max(o.Y, all.Y), right = Math.Min(o.Right, all.Right), bottom = Math.Min(o.Bottom, all.Bottom);
            if (right > left && bottom > top) holes.Add(new PaneRect(left, top, right - left, bottom - top));
        }
        var edges = new SortedSet<int> { all.Y, all.Bottom };
        foreach (PaneRect h in holes) { edges.Add(h.Y); edges.Add(h.Bottom); }
        var ys = edges.ToArray();
        var pieces = new List<PaneRect>();
        for (int i = 0; i + 1 < ys.Length; i++)
        {
            int top = ys[i], bottom = ys[i + 1];
            if (top < all.Y || bottom > all.Bottom || bottom <= top) continue;
            int x = all.X;
            foreach (PaneRect h in holes.Where(h => h.Y <= top && h.Bottom >= bottom).OrderBy(h => h.X))
            {
                if (h.X > x) pieces.Add(new PaneRect(x, top, h.X - x, bottom - top));
                x = Math.Max(x, h.Right);
            }
            if (all.Right > x) pieces.Add(new PaneRect(x, top, all.Right - x, bottom - top));
        }
        return pieces;
    }

    // Local's drawn opening at the top of its slot (B18c), above the sections, which need `need` pixels. The opening has all
    // that they do not need (K2 P7: with Jumble off or a closed list they kept two fifths of the slot as an empty field), and
    // at least the slot's width or `OpeningShare` of its height, the smaller; longer sections scroll. None while Local has
    // nothing to draw, so its empty sentence takes the place.
    public const double OpeningShare = .6;
    // K2: an open list below it keeps this many pixels in a low slot too, as long as the picture keeps two fifths.
    public const int SectionsLeast = 160;
    public const double OpeningLeast = .4;
    public static int OpeningHeight(int width, int height, bool shown, int need) => !shown || width <= 0 || height <= 0 ? 0
        : Math.Max((int)Math.Floor(Math.Min(width, Math.Max(height * OpeningLeast, Math.Min(height * OpeningShare, height - SectionsLeast)))), height - Math.Max(0, need));

    // K2 P7: the opening's height while something holds it (a pointer button, or a turn that is previewed there): what it was,
    // as far as the slot has room, so nothing that opens below it resizes the puzzle under a hand. Afterwards it changes once.
    public sealed class SteadyHeight
    {
        private int kept;
        public bool Waits { get; private set; }

        public int Next(int wanted, int room, bool held)
        {
            // An opening that comes or goes resizes nothing that is drawn.
            if (!held || kept == 0 || wanted == 0) kept = wanted;
            Waits = kept != wanted;
            return Math.Min(kept, Math.Max(0, room));
        }
    }

    // ADR-D01's Local row (view.local, L in Global): hides Local and shows it again. While hidden Local's opening is
    // closed, so the composite frame drops Local's pane and Global draws alone; the cap Local frames and the shared
    // camera are untouched, so Local returns on its cap and linked to Global's rotation.
    public const string LocalRow = "view.local", NotDrawn = "this build does not draw Local";
    public static bool LocalOpen(bool capFramed, bool hidden) => capFramed && !hidden;
    public static IReadOnlyList<PaneSpec> Shown(IReadOnlyList<PaneSpec> openings, bool localHidden) =>
        localHidden ? openings.Where(o => o.View != "Local").ToArray() : openings;
}

// The Local hide's state (ADR-D01's view.local): one flag the frame and the host read; Changed after each change.
public sealed class LocalHide
{
    public bool Hidden { get; private set; }
    public event Action? Changed;
    public void Toggle() => Set(!Hidden);
    public bool Set(bool hidden)
    {
        if (hidden == Hidden) return false;
        Hidden = hidden;
        Changed?.Invoke();
        return true;
    }
}
