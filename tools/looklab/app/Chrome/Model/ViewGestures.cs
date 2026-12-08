using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 C23 (ADR-D01.36, .45; D03-F-02): a main view's gestures as icons with their words, on a row of their own
// under the view's status line, and the view's set and effective values where the two differ.

/// <summary>One gesture of a view: the icon of what the hand does, and the gesture in words ("drag: turn").</summary>
public sealed record ViewGesture(string Icon, string Words);

public static class ViewGestures
{
    // The icons of the icon set: a drag, the wheel and a click. Anything else is a key, with the key binding's icon.
    public const string Drag = "gesture.drag", Wheel = "gesture.wheel", Click = "gesture.click", Keys = "bind.key";

    /// <summary>A gesture written as "what the hand does: what it does". The icon follows what the hand does: a
    /// drag ("drag", "right drag", "Ctrl+drag"), the wheel or a click; any other writing is a key.</summary>
    public static ViewGesture Of(string written)
    {
        int colon = written.IndexOf(':');
        string act = (colon < 0 ? written : written.Substring(0, colon)).Trim().ToLowerInvariant();
        string icon = act.EndsWith("drag", StringComparison.Ordinal) ? Drag : act.EndsWith("click", StringComparison.Ordinal) ? Click : act == "wheel" ? Wheel : Keys;
        return new ViewGesture(icon, written.Trim());
    }

    public static IReadOnlyList<ViewGesture> Of(IEnumerable<string> written) => written.Where(text => !string.IsNullOrWhiteSpace(text)).Select(Of).ToArray();

    /// <summary>How many gestures the row shows: from the first, while their words, joined as the status line joins
    /// its parts, stay under the line's cap. The row is its own line, so the hovered name pushes no gesture out.</summary>
    public static int Kept(IReadOnlyList<ViewGesture> gestures, int cap = StatusLine.Cap)
    {
        if (cap < 8) throw J.Error("cap", "a gesture row needs at least 8 characters");
        int length = 0, kept = 0;
        foreach (ViewGesture gesture in gestures)
        {
            length += (kept == 0 ? 0 : StatusLine.Separator.Length) + gesture.Words.Length;
            if (length > cap) break;
            kept++;
        }
        return kept;
    }

    /// <summary>Every gesture in words on one line, for the row's tooltip: the row shows the first of them.</summary>
    public static string Line(IEnumerable<ViewGesture> gestures) => string.Join(StatusLine.Separator, gestures.Select(gesture => gesture.Words));
}

public static class ViewValues
{
    public const double Slack = .005;

    /// <summary>A view's zoom as a factor of its opening zoom. Nothing at the opening zoom; the factor alone where
    /// the view draws the zoom that was asked for; and both where the view's limit allows less than was asked.</summary>
    public static string? Zoom(double asked, double? limit)
    {
        double drawn = limit is double most && most < asked ? most : asked;
        if (Math.Abs(asked - 1) < Slack && Math.Abs(drawn - 1) < Slack) return null;
        return Math.Abs(asked - drawn) < Slack ? "zoom " + Times(asked) : $"zoom {Times(asked)} asked, {Times(drawn)} drawn";
    }

    public static string Times(double factor) => "×" + factor.ToString(factor >= 10 ? "0.#" : "0.##", CultureInfo.InvariantCulture);

    /// <summary>The values a status line ends with, or null when there is none.</summary>
    public static string? Join(params string?[] values)
    {
        string joined = string.Join("  ", values.Where(value => !string.IsNullOrWhiteSpace(value)));
        return joined.Length == 0 ? null : joined;
    }
}
