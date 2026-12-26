using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// A hint that names keys (K2 P7): each key stands in the text between two marks that nothing types, and a view draws it as a
// key cap among the words. The rest is cut after a comma, a semicolon or a full stop, so that a narrow view can wrap the line.
public static class HintWords
{
    private const char Open = '\u2068', Close = '\u2069';
    private static readonly Regex Cut = new(Open + "([^" + Close + "]*)" + Close + @"|(?:[^" + Open + @",;.]|[,;.](?!\s))+(?:[,;.]\s*)?|[,;.]\s*", RegexOptions.CultureInvariant);

    public static string Key(string key) => Open + key + Close;

    public static IReadOnlyList<(string Text, bool Key)> Parts(string words) => Cut.Matches(words)
        .Select(m => m.Groups[1].Success ? (m.Groups[1].Value, true) : (m.Value.Trim(), false)).Where(part => part.Item1.Length > 0).ToArray();

    // The sentence as plain text, for a tooltip and a screen reader.
    public static string Plain(string words) => words.Replace(Open.ToString(), "").Replace(Close.ToString(), "");
}
