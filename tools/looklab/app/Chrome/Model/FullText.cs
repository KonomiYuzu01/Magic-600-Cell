using System;
using System.Globalization;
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

    // What stands between two words and says nothing at a text's end.
    private const string Loose = " \u00a0·|,;:.-–—_/\\([{“‘=≥≤+&";
    private static bool Letter(char sign) => char.IsLetterOrDigit(sign) || sign is '\'' or '’' || char.GetUnicodeCategory(sign) is UnicodeCategory.OtherNumber or UnicodeCategory.NonSpacingMark;

    /// <summary>The part of a line that is drawn, without the words that its two ends go through: what is left ends after a whole word, and what
    /// the left edge at <paramref name="left"/> cuts is not there. The first word of a line keeps its letters: without them the line would say nothing.</summary>
    public static (int From, int To) Words(string text, int from, int to, Func<string, double> width, double left)
    {
        if (to < text.Length)
        {
            int at = to;
            if (Letter(text[at])) while (at > 0 && Letter(text[at - 1])) at--;
            if (text[..at].Any(Letter)) to = at;
            while (to > 0 && Loose.Contains(text[to - 1])) to--;
        }
        if (left > 0)
        {
            int at = 0;
            for (int most = text.Length; at < most;) { int half = (at + most + 1) / 2; if (width(text[..half]) <= left + Slack) at = half; else most = half - 1; }
            // The edge goes through this letter, or between two of a word.
            if (at < text.Length && Letter(text[at]) && (width(text[..at]) < left - Slack || at > 0 && Letter(text[at - 1])))
            {
                while (at < text.Length && Letter(text[at])) at++;
                while (at + 1 < text.Length && Loose.Contains(text[at]) && Loose.Contains(text[at + 1])) at++;
            }
            else at = 0;
            from = Math.Max(from, at);
        }
        return (Math.Min(from, to), to);
    }

    /// <summary>What a view's status line shows: a key's notice first, then a shortened label's full text, then the
    /// line the view composes.</summary>
    public static string Line(string? keyNote, string? full, string composed) => keyNote ?? full ?? composed;
}
