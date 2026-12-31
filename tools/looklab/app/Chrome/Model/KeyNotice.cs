using System;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 A10 (ADR-D03.43; T4-Q6, the owner's pick): every key reports itself. A key that runs a command writes one
// line: the key, the command's label, its argument and the result, in labels and never as a .6cs line, in about twelve
// words. The same line is the notice above the views and the status line of the view the key was routed to. It
// reports what ran; it runs nothing and chooses nothing. A key with no binding is the command layer's to report (K2).
public static class KeyNotice
{
    public const string Separator = " · ";
    public const int Words = 12;

    // key · label · argument · result. A binding with a label of its own (one layout, one role) shows that label, which
    // already names its argument. The result is what the row's handler said, without the label it repeats; a long
    // result is cut to the words that are left, and at least one word of it stays.
    public static string Line(string key, string label, string? argument, string? result)
    {
        string head = key + Separator + label + (string.IsNullOrWhiteSpace(argument) ? "" : Separator + argument!.Trim());
        string said = Result(label, result);
        if (said.Length == 0) return head;
        int left = Math.Max(1, Words - Count(head));
        string[] words = said.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (words.Length > left) said = string.Join(" ", words.Take(left)) + "…";
        return head + Separator + said;
    }

    // The handler's words on one line, without a leading "label:"; empty when it said nothing more than the label.
    public static string Result(string label, string? result)
    {
        string said = (result ?? "").Replace('\n', ' ').Replace('\r', ' ').Trim();
        if (said.StartsWith(label + ":", StringComparison.Ordinal)) said = said.Substring(label.Length + 1).Trim();
        return string.Equals(said, label, StringComparison.Ordinal) ? "" : said;
    }

    // Whether a key's line ends with these words, whole or cut: "key · label · result".
    public static bool Repeats(string line, string said) => line.Split(Separator) is { Length: > 2 } parts
        && string.Join(" ", said.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries)).Contains(parts[^1].TrimEnd('…'), StringComparison.Ordinal);

    // ADR-D03 D6 (ADR-D03.37; T4-Q7): the command bar's echo, shown where the bar was: the call as the console writes
    // it, then what its handler said. A line the bar could not read is shown as it was typed.
    public static string Echo(string call, string? label, string? result)
    {
        string said = label == null ? (result ?? "").Replace('\n', ' ').Replace('\r', ' ').Trim() : Result(label, result);
        return said.Length == 0 ? call : call + Separator + said;
    }

    // K2 P0 (R5 of ADR-D03's acceptance): what the command bar shows after its line. A call that was refused did not run, so
    // it is not echoed: the refusal stands alone, as the frame said it. A line that is no call (no label) stays as typed.
    public static string Bar(string call, string? label, string? result, bool refused) =>
        refused && label != null ? (result ?? "").Replace('\n', ' ').Replace('\r', ' ').Trim() : Echo(call, label, result);

    public static int Count(string line) => line.Split(new[] { ' ', '·' }, StringSplitOptions.RemoveEmptyEntries).Length;

    // Whether a line is written in labels: it holds no call form and no statement end.
    public static bool InLabels(string line) => !line.Contains("(\"", StringComparison.Ordinal) && !line.Contains(");", StringComparison.Ordinal);
}
