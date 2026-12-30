using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// F33 of run 1: "15" stood for 1510, since the engine ends a text wherever its room ends. A part of a number's digits reads as another
// number, so a number is shown whole or not at all, with "…" where the text ends. The window's side is NumberKeeper.
public static class WholeNumbers
{
    public const string More = "…";
    // No-break spaces hold the place of what is left out, so that nothing beside it moves.
    private const char Blank = '\u00a0';

    // The sign, unless it stands within a word; digits, and what joins them (172,440; 14.22; 10:52; 3/5; 3–5; 2026-12-29; 0..600; 1.5e-7);
    // then small raised digits, the unit up to its last letter (1.25x, 14.22ms, 60%, 12/s) and "+". Letters with digits after them are a name's.
    private static readonly Regex Number = new(@"(?:(?<![\p{L}\p{N}])[-+−±])?(?>[0-9]+(?:(?:[.,:/^×+–−-]{1,2}|[eE][-+−]?)[0-9]+)*)(?>[⁰¹²³⁴-⁹⁺⁻¼-¾]*)(?>(?:/?[A-Za-zµμ°%‰′″]+(?![\p{L}\p{N}/_]))?)(?:\+(?![0-9]))?", RegexOptions.CultureInvariant);

    /// <summary>The numbers of a text, each with all that is read with it: its sign, the signs between its digits and its unit.</summary>
    public static IEnumerable<(int From, int To)> Of(string text) => Number.Matches(text).Select(number => (number.Index, number.Index + number.Length));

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
        }
        // Nothing after this shortens the line again: what is left out goes by whole words, and a number is one.
        if (to < text.Length || left > 0) (from, to) = FullText.Words(text, to, width, left);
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
