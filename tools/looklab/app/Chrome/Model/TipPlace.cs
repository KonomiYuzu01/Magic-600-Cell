using System;

namespace Magic600.Chrome;

// Pure geometry and lifecycle model for tooltips (A-38, A-39).
public readonly record struct TipRect(double Left, double Top, double Width, double Height)
{
    public double Right => Left + Width;
    public double Bottom => Top + Height;
    public bool Empty => Width <= 0 || Height <= 0;
    public bool Contains(double x, double y) => x >= Left && x < Right && y >= Top && y < Bottom;
    public bool Overlaps(TipRect other) => !Empty && !other.Empty && Left < other.Right && Right > other.Left && Top < other.Bottom && Bottom > other.Top;
    public bool Inside(TipRect outer) => Left >= outer.Left - 1e-6 && Top >= outer.Top - 1e-6 && Right <= outer.Right + 1e-6 && Bottom <= outer.Bottom + 1e-6;
    public TipRect Intersect(TipRect other)
    {
        double left = Math.Max(Left, other.Left), top = Math.Max(Top, other.Top);
        double right = Math.Min(Right, other.Right), bottom = Math.Min(Bottom, other.Bottom);
        return right > left && bottom > top ? new TipRect(left, top, right - left, bottom - top) : new TipRect(left, top, 0, 0);
    }
}

public readonly record struct TipSize(double Width, double Height);
public readonly record struct TipPoint(double X, double Y);
public enum TipSide { Below, Above, Right, Left }
public readonly record struct TipLayout(TipRect Box, TipSide Side, double WrapWidth, bool Fits);
public enum TipDecision { Allow, Reject }
public readonly record struct TipOpenResult(TipDecision Decision, ulong ReplaceId);
public enum TipFollowAction { Ignore, Keep, Close, Update }

public static class TipPlace
{
    public const double DefaultGap = 6, RowBand = 24, TallLimit = 120, MinWrapWidth = 80, MinSideHeight = 16;

    public static bool Stands(bool open, bool own) => !open || own;

    // Places a tooltip beside its control (or named row/part), never on it and never on the pointer, whole inside window.
    // Falls back to the side with the most room (wrapping to fit), or beside the pointer with a gap for an oversized control.
    public static TipLayout Place(TipRect control, TipSize tip, TipRect window, TipPoint pointer, TipRect? part = null, double gap = DefaultGap)
    {
        double w = Math.Max(0, tip.Width), h = Math.Max(0, tip.Height), g = Math.Max(0, gap);
        TipRect anchor = (part is { Empty: false } p ? p : control).Intersect(window);
        if (anchor.Empty) anchor = PointerBand(pointer, window, g);
        bool tallFirst = part == null && anchor.Height > TallLimit;
        if (PlaceAround(anchor, w, h, window, pointer, g, tallFirst, allowFallback: false) is { } around) return around;
        TipRect band = PointerBand(pointer, window, g);
        return PlaceAround(band, w, h, window, pointer, g, tallFirst: false, allowFallback: true)!.Value;
    }

    private static TipSide SideAt(bool tallFirst, int index) => (tallFirst, index) switch
    {
        (true, 0) => TipSide.Right, (true, 1) => TipSide.Left, (true, 2) => TipSide.Below, (true, _) => TipSide.Above,
        (false, 0) => TipSide.Below, (false, 1) => TipSide.Above, (false, 2) => TipSide.Right, _ => TipSide.Left,
    };

    private static TipLayout? PlaceAround(TipRect anchor, double w, double h, TipRect window, TipPoint pointer, double g, bool tallFirst, bool allowFallback)
    {
        // Pass 1: first side in priority order where the unwrapped tooltip fits and stays clear of the pointer.
        for (int i = 0; i < 4; i++)
        {
            TipSide side = SideAt(tallFirst, i);
            TipRect strip = Strip(side, anchor, window, g);
            if (strip.Width < w || strip.Height < h) continue;
            TipRect box = Seat(side, strip, anchor, w, h, pointer);
            if (ClearOfPointer(box, pointer, g)) return new TipLayout(box, side, 0, true);
        }
        // Pass 2: no free unwrapped side — the usable side with the most room wins and the tooltip wraps to fit.
        double minW = Math.Min(w, MinWrapWidth), minH = Math.Min(h, MinSideHeight);
        TipLayout? best = null;
        double bestArea = -1;
        bool bestClear = false;
        for (int i = 0; i < 4; i++)
        {
            TipSide side = SideAt(tallFirst, i);
            TipRect strip = Strip(side, anchor, window, g);
            if (strip.Empty) continue;
            bool usable = strip.Width >= minW && strip.Height >= minH;
            if (!usable && !allowFallback) continue;
            double bw = Math.Min(w, strip.Width);
            double wrap = w > strip.Width && bw > 0 ? bw : 0;
            double estH = wrap > 0 ? h * Math.Ceiling(w / bw) : h;
            double bh = Math.Min(estH, strip.Height);
            TipRect box = Seat(side, strip, anchor, bw, bh, pointer);
            bool clear = ClearOfPointer(box, pointer, g);
            bool fits = estH <= strip.Height;
            double score = fits ? strip.Width * strip.Height : bw * bh;
            if (best == null || (clear && !bestClear)
                || (clear == bestClear && (fits && !best.Value.Fits || fits == best.Value.Fits && score > bestArea)))
            {
                best = new TipLayout(box, side, wrap, fits);
                bestArea = score;
                bestClear = clear;
            }
        }
        return best;
    }

    private static TipRect Strip(TipSide side, TipRect anchor, TipRect window, double g) => side switch
    {
        TipSide.Below => new(window.Left, anchor.Bottom + g, window.Width, Math.Max(0, window.Bottom - (anchor.Bottom + g))),
        TipSide.Above => new(window.Left, window.Top, window.Width, Math.Max(0, (anchor.Top - g) - window.Top)),
        TipSide.Right => new(anchor.Right + g, window.Top, Math.Max(0, window.Right - (anchor.Right + g)), window.Height),
        _ => new(window.Left, window.Top, Math.Max(0, (anchor.Left - g) - window.Left), window.Height),
    };

    private static TipRect Seat(TipSide side, TipRect strip, TipRect anchor, double w, double h, TipPoint pointer) => side switch
    {
        TipSide.Below => new(Align(anchor.Left, anchor.Width, w, pointer.X, strip.Left, strip.Right), strip.Top, w, h),
        TipSide.Above => new(Align(anchor.Left, anchor.Width, w, pointer.X, strip.Left, strip.Right), strip.Bottom - h, w, h),
        TipSide.Right => new(strip.Left, Align(anchor.Top, anchor.Height, h, pointer.Y, strip.Top, strip.Bottom), w, h),
        _ => new(strip.Right - w, Align(anchor.Top, anchor.Height, h, pointer.Y, strip.Top, strip.Bottom), w, h),
    };

    private static double Align(double start, double span, double size, double ptr, double min, double max)
    {
        double ideal = span > size ? Clamp(ptr - size / 2, start, start + span - size) : start;
        return Clamp(ideal, min, Math.Max(min, max - size));
    }

    private static TipRect PointerBand(TipPoint pointer, TipRect window, double g)
    {
        double bandH = Math.Min(RowBand, window.Height), bandW = Math.Min(2 * g, window.Width);
        double top = Clamp(pointer.Y - bandH / 2, window.Top, Math.Max(window.Top, window.Bottom - bandH));
        double left = Clamp(pointer.X - bandW / 2, window.Left, Math.Max(window.Left, window.Right - bandW));
        return new TipRect(left, top, bandW, bandH);
    }

    private static bool ClearOfPointer(TipRect box, TipPoint p, double g) =>
        p.X <= box.Left - g + 1e-6 || p.X >= box.Right + g - 1e-6 || p.Y <= box.Top - g + 1e-6 || p.Y >= box.Bottom + g - 1e-6;

    // Converts a subwindow-local pointer to root-window coordinates using both windows' screen origins.
    public static TipPoint SubwindowPointer(TipPoint localMouse, TipPoint ownerOrigin, TipPoint rootOrigin) =>
        new(localMouse.X + ownerOrigin.X - rootOrigin.X, localMouse.Y + ownerOrigin.Y - rootOrigin.Y);

    // How many lines of text fit inside maxHeight (at least 1).
    public static int FitLines(double maxHeight, double chromeHeight, double lineHeight, double lineSpacing)
    {
        double inner = maxHeight - Math.Max(0, chromeHeight);
        double lh = Math.Max(1, lineHeight), sp = Math.Max(0, lineSpacing);
        if (inner <= lh) return 1;
        return Math.Max(1, (int)Math.Floor((inner + sp) / (lh + sp)));
    }

    // Clamps the actual tooltip size and position so the popup never leaves window.
    public static TipRect SeatInWindow(TipRect box, TipSize actual, TipRect window)
    {
        double w = Math.Min(Math.Max(0, actual.Width), Math.Max(0, window.Width));
        double h = Math.Min(Math.Max(0, actual.Height), Math.Max(0, window.Height));
        double left = Clamp(box.Left, window.Left, Math.Max(window.Left, window.Right - w));
        double top = Clamp(box.Top, window.Top, Math.Max(window.Top, window.Bottom - h));
        return new TipRect(left, top, w, h);
    }

    private static double Clamp(double value, double min, double max) => Math.Max(min, Math.Min(max, value));
}

// Tracks the single live tooltip, resting-pointer lock, and post-Escape suppression.
public sealed class TipSession
{
    public ulong? ActiveId { get; private set; }
    public string? ActiveText { get; private set; }
    public TipRect? ActiveBox { get; private set; }
    public bool Suppressed { get; private set; }
    public TipPoint? SuppressedAt { get; private set; }
    public TipPoint? LastPointer { get; private set; }

    public void Moved(TipPoint pointer)
    {
        if (Suppressed && (SuppressedAt is not { } at || pointer != at)) Suppressed = false;
        LastPointer = pointer;
    }

    public void Cleared(TipPoint? pointer = null)
    {
        ActiveId = null; ActiveText = null; ActiveBox = null;
        Suppressed = true;
        SuppressedAt = pointer ?? LastPointer;
    }

    public void Unsuppress() => Suppressed = false;

    public void Closed(ulong id)
    {
        if (ActiveId != id) return;
        ActiveId = null; ActiveText = null; ActiveBox = null;
    }

    public TipOpenResult TryOpen(ulong id, bool overlayOpen, bool ownOverlay, bool questionOpen = false, bool ownQuestion = true)
    {
        if (Suppressed || !TipPlace.Stands(overlayOpen, ownOverlay) || !TipPlace.Stands(questionOpen, ownQuestion))
            return new TipOpenResult(TipDecision.Reject, 0);
        ulong replace = ActiveId is { } prior && prior != id ? prior : 0;
        ActiveId = id; ActiveText = null; ActiveBox = null;
        return new TipOpenResult(TipDecision.Allow, replace);
    }

    public void Placed(ulong id, string text, TipRect box)
    {
        if (ActiveId != id) return;
        ActiveText = text; ActiveBox = box;
    }

    public TipFollowAction Follow(ulong? tipId, string nowText, TipPoint pointer, string? shownText = null)
    {
        if (Suppressed && SuppressedAt is { } at && pointer != at) Suppressed = false;
        LastPointer = pointer;
        if (tipId is not { } id || ActiveId != id) return TipFollowAction.Ignore;
        if (nowText.Length == 0) { Closed(id); return TipFollowAction.Close; }
        string? standing = ActiveText ?? shownText;
        if (standing != null && nowText == standing) return TipFollowAction.Keep;
        return TipFollowAction.Update;
    }
}
