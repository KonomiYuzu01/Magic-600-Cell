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

    /// <summary>The part of a line that is drawn, without the words that its two ends go through: what is left of its first <paramref name="to"/>
    /// signs ends after a whole word, and what the left edge at <paramref name="left"/> cuts is not there. A number is one word with its sign, its
    /// separators and its unit (WholeNumbers.Of). The first word of a line keeps its letters, since the line would say nothing without them, but no
    /// part of a number.</summary>
    public static (int From, int To) Words(string text, int to, Func<string, double> width, double left)
    {
        (int From, int To)[] numbers = WholeNumbers.Of(text).ToArray(); int from = 0;
        // Where the word begins or ends that this place is within, or the place itself between two words.
        int Edge(int at, int step)
        {
            while (true)
            {
                while (at > 0 && at < text.Length && Letter(text[at - 1]) && Letter(text[at])) at += step;
                int within = Array.FindIndex(numbers, number => number.From < at && at < number.To);
                if (within < 0) return at;
                at = step < 0 ? numbers[within].From : numbers[within].To;
            }
        }
        if (to < text.Length)
        {
            int at = Edge(to, -1);
            if (text[..at].Any(Letter)) to = at;
            else
            {
                foreach (var number in numbers) if (number.From < to && to < number.To) { to = number.From; break; }
                // Digits alone would be read as a number, where a name goes on with letters.
                if (to > at && Letter(text[to]) && !text[at..to].Any(char.IsLetter)) to = at;
            }
            while (to > 0 && (Loose.Contains(text[to - 1]) || char.IsWhiteSpace(text[to - 1])) && !numbers.Any(number => number.To == to)) to--;
        }
        if (left > 0)
        {
            int at = 0;
            for (int most = text.Length; at < most;) { int half = (at + most + 1) / 2; if (width(text[..half]) <= left + Slack) at = half; else most = half - 1; }
            // The edge goes through this sign, or between it and the one before it.
            bool through = at < text.Length && width(text[..at]) < left - Slack; int end = Edge(through ? at + 1 : at, 1);
            if (end > at && (end > at + 1 || Letter(text[at]) || numbers.Any(number => number.From <= at && at < number.To)))
            {
                while (end + 1 < text.Length && Loose.Contains(text[end]) && Loose.Contains(text[end + 1])) end++;
                from = end;
            }
        }
        return (Math.Min(from, to), to);
    }

    /// <summary>What a view's status line shows: a key's notice first, then a shortened label's full text, then the
    /// line the view composes.</summary>
    public static string Line(string? keyNote, string? full, string composed) => keyNote ?? full ?? composed;
}
