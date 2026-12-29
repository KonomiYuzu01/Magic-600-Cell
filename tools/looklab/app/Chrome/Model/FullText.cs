using System;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 A21 (ADR-D01.7; D03-P-13): a shortened label's full text. No text slot has a fixed width: a label that
// does not fit is drawn shortened and keeps its full text in its tooltip. While the pointer is on such a label the
// routed view's status line shows the full text too, and it goes when the pointer leaves. A label that fits writes
// nothing.
public static class FullText
{
    // Widths are measured in parts of a pixel and drawn on whole ones: under half a pixel nothing is shortened.
    public const double Slack = .5;

    /// <summary>The full text the status line shows for a label: its text, on one line, when the width the text
    /// needs is more than the width it is drawn in. Null when it fits, or says nothing.</summary>
    public static string? Of(string? text, double needed, double drawn)
    {
        if (string.IsNullOrWhiteSpace(text) || needed <= drawn + Slack) return null;
        return OneLine(text);
    }

    /// <summary>A text on one line, as the status line shows it.</summary>
    public static string OneLine(string text) =>
        string.Join(" ", text.Split(new[] { '\n', '\r' }, StringSplitOptions.RemoveEmptyEntries).Select(line => line.Trim()).Where(line => line.Length > 0));

    /// <summary>What a view's status line shows: a key's notice first, then a shortened label's full text, then the
    /// line the view composes.</summary>
    public static string Line(string? keyNote, string? full, string composed) => keyNote ?? full ?? composed;
}
