using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

// D02-CU-05 and D02-CU-06 (Astra round 1): the frame always fits its window. Nothing a pane or a dock holds may widen
// or lengthen the frame past the client area; what does not fit scrolls inside its own part, and each locked view
// keeps a visible opening of at least MinSlotHeight.
public static class FrameFit
{
    // A main view's least width; its footer scrolls inside it rather than widen the pair.
    public const int MinViewWidth = 200;
    // A free pane's least width beside the pair (a peer pane, a preview); its contents scroll inside it.
    public const int FreePaneMinWidth = 200;
    // A main view's least opening height: the drawing the views reserve (ViewPanes.MainSlotMinHeight).
    public const int MinSlotHeight = ViewPanes.MainSlotMinHeight;
    // K2: under this height a main view gives its room to the picture and to an open list first, and its lines of numbers fold to
    // one (ViewFrame.Fold).
    public const int FoldsBelow = 4 * MinSlotHeight;
    public static bool Folds(int viewHeight) => viewHeight > 0 && viewHeight < FoldsBelow;
    // How many of the parts, in their order, stand on a first line of this width: at least one.
    public static int OnOneLine(IReadOnlyList<int> widths, int between, int width)
    {
        int count = 0, used = 0;
        while (count < widths.Count && (count == 0 || used + between + widths[count] <= width)) { used += (count == 0 ? 0 : between) + widths[count]; count++; }
        return count;
    }
    // The most of the window's height the bottom dock's open panel takes; it gives way to the views first.
    public const double BottomDockShare = .25;
    // The share of the centre column's height the pair would like: the strips and the bottom dock give way towards
    // their floors before the pair goes below it, so the views stay large in a low window.
    public const double PairShare = .4;

    // One part of a column: the height it would like and the least it can take (a scrolling part's floor).
    public readonly record struct Part(int Natural, int Floor);

    /// <summary>
    /// The heights of a column's parts in `height` whole pixels. Every part but `main` takes its natural height
    /// while the column has room; when it has not, those parts give way towards their floors in proportion to what
    /// each can give, so the main part keeps the natural height it would like, and never less than its floor. The
    /// main part (or, with `main` -1, nothing) takes what is left. The heights add up to at most `height` unless the
    /// floors alone exceed it.
    /// </summary>
    public static int[] Heights(IReadOnlyList<Part> parts, int main, int height)
    {
        var heights = new int[parts.Count];
        bool hasMain = main >= 0 && main < parts.Count;
        int wanted = 0, give = 0, mainFloor = hasMain ? Math.Max(0, parts[main].Floor) : 0;
        int mainWant = hasMain ? Math.Max(mainFloor, parts[main].Natural) : 0;
        for (int i = 0; i < parts.Count; i++)
        {
            if (i == main) continue;
            int floor = Math.Max(0, parts[i].Floor), natural = Math.Max(floor, parts[i].Natural);
            wanted += natural; give += natural - floor;
        }
        int deficit = Math.Max(0, wanted + mainWant - Math.Max(0, height));
        // The share each part gives up: whole pixels, the remainder taken from the first parts that can still give.
        double factor = give > 0 ? Math.Min(1.0, (double)deficit / give) : 0;
        int taken = 0;
        for (int i = 0; i < parts.Count; i++)
        {
            if (i == main) continue;
            int floor = Math.Max(0, parts[i].Floor), natural = Math.Max(floor, parts[i].Natural);
            int cut = (int)Math.Floor((natural - floor) * factor);
            heights[i] = natural - cut; taken += cut;
        }
        int owed = Math.Min(deficit, give) - taken;
        for (int i = 0; i < parts.Count && owed > 0; i++)
        {
            if (i == main) continue;
            int spare = heights[i] - Math.Max(0, parts[i].Floor), cut = Math.Min(spare, owed);
            heights[i] -= cut; owed -= cut;
        }
        if (hasMain)
        {
            int used = 0;
            for (int i = 0; i < parts.Count; i++) if (i != main) used += heights[i];
            heights[main] = Math.Max(mainFloor, height - used);
        }
        return heights;
    }

    // The owner's item of 1 December 2026 ("Windowed mode must keep the puzzle views large"): below the reference window
    // the side docks give way first. A side dock's open panel takes at most its token width times the window's Room, its
    // width over ReferenceWidth times its height over ReferenceHeight (each at most 1), so a smaller window takes a
    // larger part of the docks' width than of the views'. A side panel that would be narrower than SideDockLeast of its
    // token width folds to its rail instead.
    // The owner's pick O-2 (1) at ADR-D03's A4 (7 December 2026): a panel the person opens by hand over the fold (B31)
    // scales with the window like the automatic ones, down to SideDockHandFloor of its token width; narrower than
    // SideDockLeast of its token width, its contents keep that least width and scroll sideways inside it.
    public const int ReferenceWidth = 1920, ReferenceHeight = 1080;
    public const double SideDockLeast = .5;
    public const double SideDockHandFloor = .25;

    // The window's room against the reference window: 1 at the reference size and above, less below it.
    public static double Room(float windowWidth, float windowHeight) =>
        windowWidth > 0 && windowHeight > 0
            ? Math.Min(1, windowWidth / ReferenceWidth) * Math.Min(1, windowHeight / (double)ReferenceHeight) : 1;

    // Whether a side dock's panel folds to its rail: below its width (`below`, ChromeFrame's RightDockBelow and
    // LeftDockBelow), or when the room leaves it less than SideDockLeast of its token width.
    public static bool SideDockFolds(int tokenWidth, float windowWidth, float windowHeight, float below) =>
        windowWidth > 0 && (windowWidth < below
            || Math.Floor(tokenWidth * Room(windowWidth, windowHeight)) < Math.Ceiling(tokenWidth * SideDockLeast));

    // A side dock's shown panel, at most `share` of a known window width (ChromeFrame.DockShare): its token width times
    // the room; shown by hand over the fold (B31, O-2), never less than SideDockHandFloor of its token width.
    public static int SideDockWidth(int tokenWidth, float windowWidth, float windowHeight, double share, bool overFold)
    {
        if (windowWidth <= 0) return tokenWidth;
        double width = Math.Floor(tokenWidth * Room(windowWidth, windowHeight));
        if (overFold) width = Math.Max(width, Math.Ceiling(tokenWidth * SideDockHandFloor));
        return (int)Math.Min(width, Math.Floor(windowWidth * share));
    }

    // O-2: the least width a side panel's contents keep; in a narrower panel they scroll sideways (DockScroll).
    public static int SideDockContentLeast(int tokenWidth) => (int)Math.Ceiling(tokenWidth * SideDockLeast);

    // K2, 28 December 2026: a side panel has a width at which its content can be used. One that holds a drawing needs DrawingLeast
    // pixels, or DrawingShare of the dock's token width where the display's scale makes that more; it has them in every window. Any
    // other panel that is opened by hand over the fold has the token width, which its content is made for, instead of the part of
    // it that O-2 gave. The solver drags the edge of either: no further in than what the content needs (O-2's least width for one
    // without a drawing), and no further out than the views and the panes allow. A panel that the frame shows by itself keeps the
    // rule above.
    public const int DrawingLeast = 300;
    public const double DrawingShare = 1.3;
    // The room between two parts of the frame that share an edge which can be dragged.
    public const int Divider = 8;
    // The least width of a free pane in a window too small for all: under FreePaneMinWidth, and only beside an open side panel.
    public const int FreePaneFloor = 96;

    // One side dock's shown panel: the width it would like, and the least at which its content can be used.
    public readonly record struct SidePanel(int Wants, int Least);

    public static SidePanel SidePanelOf(int tokenWidth, float windowWidth, float windowHeight, double share, bool overFold, bool drawing, int dragged)
    {
        int rule = SideDockWidth(tokenWidth, windowWidth, windowHeight, share, overFold);
        int least = drawing ? Math.Max(DrawingLeast, (int)Math.Ceiling(tokenWidth * DrawingShare)) : overFold ? SideDockContentLeast(tokenWidth) : Math.Min(rule, SideDockContentLeast(tokenWidth));
        return new SidePanel(Math.Max(least, dragged > 0 ? dragged : overFold ? tokenWidth : rule), least);
    }

    // What the panels and the centre have together: the window without the two rails (`rails`, with the frame's own margin) and
    // the edges of the shown panels.
    public static int SideRoom(float windowWidth, int rails, bool left, bool right, int edge) => (int)windowWidth - rails - (left ? edge : 0) - (right ? edge : 0);

    /// <summary>
    /// The widths of the two side panels and the least width of a free pane in `room` pixels; `centre` gives the centre's least
    /// width for a pane's. Where the room is too small for all, a panel first gives what it has over its least, each in proportion;
    /// then the free panes go down to FreePaneFloor; then the panel with the smaller least, and the other, a drawing, comes last. So
    /// the frame never grows past its window.
    /// </summary>
    public static (int Left, int Right, int Pane) SidePanels(int room, SidePanel? left, SidePanel? right, Func<int, int> centre)
    {
        int l = left?.Wants ?? 0, r = right?.Wants ?? 0, pane = FreePaneMinWidth;
        int Over() => l + r + centre(pane) - room;
        if (Over() is > 0 and var over)
        {
            int spareLeft = l - (left?.Least ?? 0), spareRight = r - (right?.Least ?? 0), give = Math.Min(over, spareLeft + spareRight);
            int fromLeft = give > 0 ? (int)((long)give * spareLeft / (spareLeft + spareRight)) : 0;
            l -= fromLeft; r -= give - fromLeft;
        }
        if (l + r > 0) while (pane > FreePaneFloor && Over() > 0) pane--;
        bool leftFirst = (left?.Least ?? 0) <= (right?.Least ?? 0);
        foreach (bool side in new[] { leftFirst, !leftFirst })
        {
            int cut = Math.Clamp(Over(), 0, side ? l : r);
            if (side) l -= cut; else r -= cut;
        }
        return (l, r, pane);
    }

    // The bottom dock's open panel: its token height, at most BottomDockShare of a known window height.
    public static int BottomDockBody(int tokenHeight, float windowHeight) =>
        windowHeight > 0 ? (int)Math.Min(tokenHeight, Math.Floor(windowHeight * BottomDockShare)) : tokenHeight;

    /// <summary>
    /// D02-CU-03: where a script's drawing over a view may go: the view's drawn opening inside its slot, in the slot's
    /// own pixels, or the whole slot when the view has no separate opening (Look Lab's own views; Global, whose slot is
    /// its opening). Null when the opening is closed or lies outside the slot: then the script draws nothing there.
    /// A mark in normalised coordinates of the area stays over the view's picture and off its controls.
    /// </summary>
    public static PaneRect? AnnotationArea(PaneRect slot, PaneRect? opening)
    {
        if (slot.IsEmpty) return null;
        if (opening is not { } open) return new PaneRect(0, 0, slot.Width, slot.Height);
        int x = Math.Max(slot.X, open.X), y = Math.Max(slot.Y, open.Y);
        int right = Math.Min(slot.Right, open.Right), bottom = Math.Min(slot.Bottom, open.Bottom);
        return right > x && bottom > y ? new PaneRect(x - slot.X, y - slot.Y, right - x, bottom - y) : null;
    }

    /// <summary>A sheet over the frame, from `top` of the window's height down: it moves up where it needs more room, and it is never
    /// higher than the window. What does not fit scrolls inside it.</summary>
    public static (int Y, int Height) Sheet(int window, int natural, double top)
    {
        int height = Math.Clamp(natural, 0, Math.Max(0, window));
        return (Math.Min((int)(Math.Max(0, window) * top), Math.Max(0, window) - height), height);
    }

    // A free pane's drawn opening clipped to the part of the pane that is shown (its scroll's visible rectangle), so
    // the frame's ground never opens outside the pane; null when nothing of it is shown.
    public static PaneRect? Clip(PaneRect opening, PaneRect shown)
    {
        int x = Math.Max(opening.X, shown.X), y = Math.Max(opening.Y, shown.Y);
        int right = Math.Min(opening.Right, shown.Right), bottom = Math.Min(opening.Bottom, shown.Bottom);
        return right > x && bottom > y ? new PaneRect(x, y, right - x, bottom - y) : null;
    }
}
