using System;
using System.Collections.Generic;
using System.Linq;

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

    // Whether the top bar's parts that have a short form take it (BarFit): room is the bar's, left the layouts' width, words the readouts'
    // with every word, saved what the short forms save. Where the bar has two lines anyway the words stay if the second line holds them.
    public static bool Brief(float room, float left, float words, float saved) =>
        saved > 0 && left + words > room && (left + words - saved <= room || words > room);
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

    // One part of a column: the height it would like and the least it can take (a scrolling part's floor); and where its lines end,
    // for a part that gives way by whole lines.
    public readonly record struct Part(int Natural, int Floor, IReadOnlyList<int>? Lines = null)
    {
        // A floor between rows needs the rest of the first row that crosses it. A height cap can
        // itself cut a line, even before the column asks this part to give anything up.
        public int Least
        {
            get
            {
                if (Lines != null)
                    foreach (int end in Lines) if (end >= Floor && end <= Natural) return end;
                return Floor;
            }
        }
        public int Whole(int height) => Lines is { Count: > 0 } ends && (height < Natural || height < ends.Max())
            ? ends.Where(end => end <= height).DefaultIfEmpty(height).Max() : height;
    }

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
        var floors = new int[parts.Count];
        bool hasMain = main >= 0 && main < parts.Count;
        int wanted = 0, give = 0, mainFloor = hasMain ? Math.Max(0, parts[main].Floor) : 0;
        int mainWant = hasMain ? Math.Max(mainFloor, parts[main].Natural) : 0;
        for (int i = 0; i < parts.Count; i++)
        {
            if (i == main) continue;
            int floor = floors[i] = Math.Max(0, parts[i].Least), natural = Math.Max(floor, parts[i].Natural);
            wanted += natural; give += natural - floor;
        }
        int deficit = Math.Max(0, wanted + mainWant - Math.Max(0, height));
        // The share each part gives up: whole pixels, the remainder taken from the first parts that can still give.
        double factor = give > 0 ? Math.Min(1.0, (double)deficit / give) : 0;
        int taken = 0;
        for (int i = 0; i < parts.Count; i++)
        {
            if (i == main) continue;
            int floor = floors[i], natural = Math.Max(floor, parts[i].Natural);
            int cut = (int)Math.Floor((natural - floor) * factor);
            heights[i] = natural - cut; taken += cut;
        }
        int owed = Math.Min(deficit, give) - taken;
        for (int i = 0; i < parts.Count && owed > 0; i++)
        {
            if (i == main) continue;
            int spare = heights[i] - floors[i], cut = Math.Min(spare, owed);
            heights[i] -= cut; owed -= cut;
        }
        // F22 of run 1: no line is cut in half. What is left of one goes to the main part.
        for (int i = 0; i < parts.Count; i++)
            if (i != main) heights[i] = Math.Max(floors[i], parts[i].Whole(heights[i]));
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
    // The owner's answer Q2.1 of 31 December 2026 (it takes the place of O-2, and changes ADR-D03.12): a panel that a person opens over
    // the fold is not narrowed with the window. It lies over the views in a drawer of a readable width (Drawer).
    public const int ReferenceWidth = 1920, ReferenceHeight = 1080;
    public const double SideDockLeast = .5;

    // The window's room against the reference window: 1 at the reference size and above, less below it.
    public static double Room(float windowWidth, float windowHeight) => ScaledWidth(1, windowWidth, windowHeight);

    // Divide once, after multiplying the pixel counts. Two inexact fractions can take an integral width
    // just past its boundary (69 at 1296 by 600, for example).
    private static double ScaledWidth(int tokenWidth, float windowWidth, float windowHeight) =>
        windowWidth > 0 && windowHeight > 0
            ? (double)tokenWidth * Math.Min(ReferenceWidth, windowWidth) * Math.Min(ReferenceHeight, windowHeight)
                / (ReferenceWidth * ReferenceHeight) : tokenWidth;

    // Whether a side dock's panel folds to its rail: below its width (`below`, ChromeFrame's RightDockBelow and
    // LeftDockBelow), or when the room leaves it less than SideDockLeast of its token width.
    public static bool SideDockFolds(int tokenWidth, float windowWidth, float windowHeight, float below) =>
        windowWidth > 0 && (windowWidth < below
            || tokenWidth * Room(windowWidth, windowHeight) < tokenWidth * SideDockLeast);

    // A side dock's shown panel, at most `share` of a known window width (ChromeFrame.DockShare): its token width times the room.
    public static int SideDockWidth(int tokenWidth, float windowWidth, float windowHeight, double share) =>
        windowWidth <= 0 ? tokenWidth : (int)Math.Ceiling(Math.Min(ScaledWidth(tokenWidth, windowWidth, windowHeight), windowWidth * share));

    // The width at which a side panel's words can be read, and a drawing seen.
    public static int Readable(int tokenWidth) => Math.Max(DrawingLeast, (int)Math.Ceiling(tokenWidth * DrawingShare));

    // The drawer over the views: a readable width, or what the person dragged it to where that is more. Some of the views stays in sight
    // beside it, as wide as a view's least, for the click that closes it.
    public static int Drawer(int windowWidth, int rails, int tokenWidth, int dragged) =>
        Math.Max(1, Math.Min(Math.Max(Readable(tokenWidth), dragged), windowWidth - rails - MinViewWidth));

    // The thick frame of the pane that has the keyboard (Q2.2), and the room that a pane leaves free for it at each side beyond what its own style
    // leaves: the frame is drawn over the pane's edge, and no line of the pane may begin or end beneath it.
    public static int RingWidth(int focusWidth) => 2 * focusWidth;
    public static int RingRoom(int focusWidth, float own) => Math.Max(0, RingWidth(focusWidth) - (int)Math.Floor(own));

    // How much of a view's top edge the band of special states covers: what takes a press there stands that much lower. Nothing where the band
    // ends beside the view or above it.
    public static int Covered((float Left, float Right, float Top) view, (float Left, float Right, float End) band) =>
        band.Right <= view.Left || band.Left >= view.Right ? 0 : Math.Max(0, (int)Math.Ceiling(band.End - view.Top));

    // The least width a side panel's contents keep; in a narrower panel they scroll sideways (DockScroll).
    public static int SideDockContentLeast(int tokenWidth) => (int)Math.Ceiling(tokenWidth * SideDockLeast);

    // K2, 28 December 2026: a side panel that holds a script's or the program's drawing has DrawingLeast pixels in every window, or
    // DrawingShare of the dock's token width where the display's scale makes that more. The solver drags its edge: no further in than
    // that, and no further out than the views and the panes allow. Every other side panel opens by the rules above, and
    // since run 1 (F13) its edge is dragged too: in to its contents' least width, or to the rule's where that is less.
    public const int DrawingLeast = 300;
    public const double DrawingShare = 1.3;
    // The room between two parts of the frame that share an edge which can be dragged.
    public const int Divider = 8;
    // Beside the work of a room, the picture of the two views has this share of the middle, and each view this height at least, with which the frame fits the smallest window at text 1.5; the panes
    // under the picture have this share of its column together.
    public const float CornerShare = .26f, UnderShare = .45f;
    public const int CornerSlot = 72;
    // The least width of a free pane beside a drawing or where even the centre alone would not fit.
    public const int FreePaneFloor = 96;

    // One side dock's shown panel: the width it would like, the least that a drag leaves it, the one it has before a drag, and whether
    // it holds a drawing.
    public readonly record struct SidePanel(int Wants, int Least, int Rests, bool Draws);

    // `rule` is what SideDockWidth gives, `dragged` what the solver dragged the edge to, or 0.
    public static SidePanel SidePanelOf(int rule, int tokenWidth, bool draws, int dragged)
    {
        if (!draws)
        {
            int narrow = Math.Min(rule, SideDockContentLeast(tokenWidth));
            return new SidePanel(dragged > 0 ? Math.Max(narrow, dragged) : rule, narrow, rule, false);
        }
        int least = Readable(tokenWidth);
        return new SidePanel(Math.Max(least, dragged), least, least, true);
    }

    // What the panels and the centre have together: the window without the two rails (`rails`, with the frame's own margin) and
    // the edge of each panel.
    public static int SideRoom(float windowWidth, int rails, SidePanel? left, SidePanel? right) =>
        (int)windowWidth - rails - (left == null ? 0 : Divider) - (right == null ? 0 : Divider);

    /// <summary>
    /// The widths of the two side panels and the least width of a free pane in `room` pixels; `centre` gives the centre's least
    /// width for a pane's. Give up dragged width, then room above a panel's least. Free panes give way to a drawing.
    /// Fold a whole panel if necessary: the one that was not opened last (`asked`, FrameModel.Asked); before any was, the right
    /// one unless it alone holds a drawing. Fit again without that panel and its divider, always from the requested widths.
    /// Nothing here changes the solver's arrangement.
    /// </summary>
    public static (int Left, int Right, int Pane) SidePanels(int room, SidePanel? left, SidePanel? right, Func<int, int> centre, DockSide? asked = null)
    {
        int l = left?.Wants ?? 0, r = right?.Wants ?? 0, pane = FreePaneMinWidth;
        int Over() => l + r + centre(pane) - room;
        void Give(bool side, int least) { int cut = Math.Clamp(Over(), 0, Math.Max(0, (side ? l : r) - least)); if (side) l -= cut; else r -= cut; }
        Give(true, left?.Rests ?? 0); Give(false, right?.Rests ?? 0);
        Give(true, left?.Least ?? 0); Give(false, right?.Least ?? 0);
        if (left is { Draws: true } || right is { Draws: true } || left == null && right == null)
            while (pane > FreePaneFloor && Over() > 0) pane--;
        if (Over() <= 0 || left == null && right == null) return (l, r, pane);
        int freed = room + Divider;
        if (left == null || right == null) return SidePanels(freed, null, null, centre);
        bool keepRight = asked == DockSide.Right || asked != DockSide.Left && right.Value.Draws && !left.Value.Draws;
        var first = keepRight ? SidePanels(freed, null, right, centre) : SidePanels(freed, left, null, centre);
        if (first.Left + first.Right > 0) return first;
        return keepRight ? SidePanels(freed, left, null, centre) : SidePanels(freed, null, right, centre);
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
