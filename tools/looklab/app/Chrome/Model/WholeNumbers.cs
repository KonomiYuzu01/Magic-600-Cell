using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// F33 of run 1: "15" stood for 1510, since the engine ends a text wherever its room ends. A part of a number's digits reads as another
// number, so a number is shown whole or not at all, with "…" where the text ends. The window's side is NumberKeeper.
public static class WholeNumbers
{
    public const string More = "…";
    // No-break spaces hold the place of what is left out, so that nothing beside it moves.
    private const char Blank = '\u00a0';

    /// <summary>The numbers of a text, each with the signs between its digits (172,440; 14.22; 10:52) and the one before them.</summary>
    public static IEnumerable<(int From, int To)> Of(string text)
    {
        for (int i = 0; i < text.Length; i++)
        {
            if (!char.IsAsciiDigit(text[i])) continue;
            int from = i > 0 && text[i - 1] is '-' or '+' or '−' && (i == 1 || !char.IsLetterOrDigit(text[i - 2])) ? i - 1 : i;
            while (i < text.Length && (char.IsAsciiDigit(text[i]) || i + 1 < text.Length && text[i] is ',' or '.' or ':' && char.IsAsciiDigit(text[i + 1]))) i++;
            yield return (from, i);
        }
    }

    /// <summary>What one line draws where only <paramref name="left"/> to <paramref name="right"/> of it can be seen, or null: all of it.
    /// <paramref name="width"/> measures a text; <paramref name="still"/> keeps the line as wide as it was.</summary>
    public static string? Line(string text, Func<string, double> width, double left, double right, bool still = false)
    {
        double whole = width(text), blank = still || left > 0 ? Math.Max(1, width(Blank.ToString())) : 1;
        string Room(double wide) => new(Blank, (int)Math.Max(0, Math.Floor(wide / blank)));
        int from = 0, to = text.Length;
        if (whole > right + FullText.Slack)
        {
            double room = right - width(More); int most = text.Length;
            for (to = 0; to < most;) { int half = (to + most + 1) / 2; if (width(text[..half]) <= room) to = half; else most = half - 1; }
            foreach (var number in Of(text)) if (number.From < to && to < number.To) to = number.From;
            to = text[..to].TrimEnd().Length;
        }
        if (left > 0) foreach (var number in Of(text)) if (number.To <= to && width(text[..number.From]) < left - FullText.Slack && left < width(text[..number.To])) from = number.To;
        if (from > 0 || to < text.Length || left > 0) (from, to) = FullText.Words(text, from, to, width, left);
        if (from == 0 && to == text.Length) return null;
        string shown = (from > 0 ? Room(width(text[..from])) : "") + text[from..to] + (to < text.Length ? More : "");
        return still ? shown + Room(whole - width(shown)) : shown;
    }

    /// <summary>The widths of a table's columns: alike where each number has room so, and else the numbers' first. <paramref name="needs"/> is
    /// what the numbers of a column take, or 0 for words, and <paramref name="least"/> the room of "…".</summary>
    public static double[] Columns(IReadOnlyList<double> needs, double room, double least)
    {
        double alike = room / Math.Max(1, needs.Count);
        double[] widths = needs.Select(_ => alike).ToArray();
        if (needs.All(need => need <= alike)) return widths;
        int waiting = needs.Count; double left = room;
        for (int i = 0; i < needs.Count; i++)
        {
            if (needs[i] <= 0) continue;
            waiting--; widths[i] = needs[i] <= left - waiting * least ? needs[i] : least; left -= widths[i];
        }
        int[] words = Enumerable.Range(0, needs.Count).Where(i => needs[i] <= 0).ToArray();
        foreach (int i in words) widths[i] = left / words.Length;
        if (words.Length == 0) for (int i = 0; i < widths.Length; i++) widths[i] += Math.Max(0, left) / widths.Length;
        return widths;
    }
}
