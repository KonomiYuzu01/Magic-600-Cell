using System;

namespace Magic600.Chrome;

// K2: where the frame's notice stands (ADR-D01.24). It has the quiet slot of the top bar. Where the slot is narrower than its words, and in
// focus mode, which has no bar, it stands on a card just below the bar's place instead, over what is there: it can always be read, and
// nothing moves for it.
public static class NoticeCard
{
    public const string Name = "NoticeCard", SlotName = "NoticeSlot", TipName = "NoticeTip";
    // Longer words end with "…" on the last line, and the tooltip has the whole of them, once the pointer was on the card for so many seconds.
    public const int Lines = 2;
    public const double Rest = .5;
    // The most that the card takes: this share of the window, or in a small window this many widths of a side dock.
    public const double Share = .4;
    public const int Docks = 3;

    /// <summary>Whether the notice needs the card. slot: the room that the bar has for it, null without a bar, and 0 before the bar is laid
    /// out, which decides nothing yet.</summary>
    public static bool Needed(string? text, double needed, double? slot) =>
        !string.IsNullOrWhiteSpace(text) && (slot is not { } room || room > 0 && FullText.Of(text, needed, room) != null);

    /// <summary>The most width that the card takes of the window; the window's edges stay free.</summary>
    public static double Most(double window, double dock, double edge) => Math.Max(0, Math.Min(Math.Max(window * Share, dock * Docks), window - 2 * edge));

    /// <summary>The card's place in the frame: at the right edge, just below the bar, which ends at <paramref name="bar"/>, or 0 without one.</summary>
    public static (int X, int Y) At(double window, double bar, double width, double edge, double gap) =>
        ((int)Math.Max(0, Math.Floor(window - edge - width)), (int)Math.Ceiling(bar + gap));

    /// <summary>How long the pointer has been on a card whose words are cut. A press starts it anew, as it ends every tooltip.</summary>
    public static double Rested(bool on, double before, double delta) => on ? before + delta : 0;

    /// <summary>How many lines the tooltip has at most: those that the window has room for, and never fewer than the card.</summary>
    public static int TipLines(double room, double line) => line > 0 ? Math.Max(Lines, (int)Math.Floor(room / line)) : Lines;
}
