using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// F7 and Shift+F7 take the keyboard from seat to seat (the window's packages share it): from the left to the right, in one column from above, and
// round again. The two views are one stop. A row that the solver binds to one of the two keys goes before them.
public static class SeatSteps
{
    public const string On = "F7", Back = "Shift+F7", Views = "views";
    public static readonly IReadOnlyDictionary<string, string> Words = new Dictionary<string, string>(StringComparer.Ordinal)
        { [On] = "To the seat after this one", [Back] = "To the seat before this one" };

    // The stop after `now` (by = 1) or before it (by = -1); from no stop at all, as from the views. Null where there is none.
    public static string? To(IReadOnlyList<(string Id, PaneRect At)> stops, string? now, int by)
    {
        string[] order = stops.OrderBy(stop => stop.At.X).ThenBy(stop => stop.At.Y).ThenBy(stop => stop.Id, StringComparer.Ordinal).Select(stop => stop.Id).ToArray();
        if (order.Length == 0) return null;
        int at = Array.IndexOf(order, now); if (at < 0) at = Array.IndexOf(order, Views);
        return at < 0 ? order[by > 0 ? 0 : ^1] : order[((at + by) % order.Length + order.Length) % order.Length];
    }
}
