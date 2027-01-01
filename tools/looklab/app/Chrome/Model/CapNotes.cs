using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// The two names of a cap (owner, 31 December 2026, Q4.4): the window writes its cell, C58, and a script its number, 57. The window
// shows both side by side, and the editor writes the cell beside a script's number. What scripts read and write stays.
public static class CapNotes
{
    // The number in small letters beside the cell, and in a line of text after it.
    public static string Number(int cap) => cap.ToString(CultureInfo.InvariantCulture);
    public static string InScript(int cap) => " · " + Number(cap) + " in a script";

    public const string None = "Not a cap: caps are C1 to C600, and 0 to 599 in a script.";
    // What a finder reads: a cell, or a script's number. Said is there where the same digits are also a cell's: which one was read.
    public static (int? Cap, string? Said) Find(string? text)
    {
        if (CapNaming.Typed(text) is int cell) return (cell, null);
        string t = (text ?? "").Trim(' ', '\t');
        if (!Regex.IsMatch(t, "^(0|[1-9][0-9]{0,2})$", RegexOptions.CultureInvariant) || int.Parse(t, CultureInfo.InvariantCulture) is not (<= CapLayout.Caps and int n)) return (null, null);
        return n == CapLayout.Caps ? (n - 1, null) : n == 0 ? (0, null) : (n, $"{t} in a script is {CapNaming.Cell(n)}, not C{t}");
    }

    private const int Most = 4;
    private static readonly Regex Aside = new("\"[^\"]*\"|#.*", RegexOptions.CultureInvariant), Table = new("^\"(covers|straddlers|repair_list|survey)\"$", RegexOptions.CultureInvariant),
        Named = new("menu\\[(?<word>[^\\]]*)|(?:\\b(?:covers_at|straddlers_at|repair_list_at|grip_status|layer_predicate)\\(\\s*|\"[a-z_]+\"\\s*,\\s*|\\b(?:cap|cell|grip)\\s*[=:]?\\s*)(?<cap>[0-9]{1,3})\\b", RegexOptions.CultureInvariant),
        Turn = new("\\b(?<cap>[0-9]{1,3})\\s*:\\s*(?<item>[0-9]{1,2})\\b", RegexOptions.CultureInvariant);

    // The note beside a line of a script that names caps by their numbers, or null: "C58", and a turn of the menu as the window writes it.
    public static string? Of(string line)
    {
        string code = Aside.Replace(line, part => part.Value[0] == '#' ? "" : Table.IsMatch(part.Value) ? part.Value : "\"\"");
        var notes = new List<string>();
        foreach (Match named in Named.Matches(code))
        {
            if (named.Groups["word"].Success)
                notes.AddRange(Turn.Matches(named.Groups["word"].Value).Select(turn => (Cap: Read(turn, "cap"), Item: Read(turn, "item"))).Where(turn => turn is { Cap: < CapLayout.Caps, Item: < CutSlice.MenuItems }).Select(turn => PinnedMenu.Turn(turn.Cap, turn.Item)));
            else if (Read(named, "cap") is < CapLayout.Caps and int cap) notes.Add(CapNaming.Cell(cap));
        }
        string[] said = notes.Distinct().ToArray();
        return said.Length == 0 ? null : string.Join("  ", said.Take(Most)) + (said.Length > Most ? " …" : "");

        static int Read(Match match, string group) => int.Parse(match.Groups[group].Value, CultureInfo.InvariantCulture);
    }
}
