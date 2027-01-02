using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The round of the ADR changes, P9: what the page of Research does with a press and with a typed text, without a window
// (Ui/ClaimPageView.cs draws it). The solver's own claims stand first; the lists of the archive stand beside them as they were.

public enum ClaimTab { Claims, Archive, Records, Runs, Obligations }

/// <summary>Neutral ordering of the claims list while the room is open; Number stands first.</summary>
public enum ClaimOrder { Number, Verdict, Sentence }

/// <summary>A step of the keyboard on the page.</summary>
public enum ClaimStep { Up, Down, First, Last, Open, New, Away, Name, Search, Save, Later, Before, Out }

public static class ClaimView
{
    /// <summary>What stands after the row of a claim: the claim groups of the archive, a claim from a file, one of an example's number.</summary>
    public const string ArchiveWord = "archive", FileWord = "file", ExampleWord = "example:";
    public const string OpenFirst = "open a claim first";

    public static readonly IReadOnlyList<(ClaimTab Tab, string Row, string? Argument)> Tabs = Array.AsReadOnly(new[]
    {
        (ClaimTab.Claims, ResearchRows.Claims, (string?)null), (ClaimTab.Archive, ResearchRows.Claims, ArchiveWord), (ClaimTab.Records, ResearchRows.Records, null),
        (ClaimTab.Runs, ResearchRows.Runs, null), (ClaimTab.Obligations, ResearchRows.Obligations, null),
    });

    /// <summary>The tab that a row brings to the front, or null where it brings none.</summary>
    public static ClaimTab? Of(string row, string? argument) =>
        Tabs.Where(one => one.Row == row && (one.Argument ?? "") == (argument ?? "").Trim()).Select(one => (ClaimTab?)one.Tab).FirstOrDefault();
    public static (string Row, string? Argument) RowOf(ClaimTab tab) => Tabs.Where(one => one.Tab == tab).Select(one => (one.Row, one.Argument)).First();
    public static ClaimTab Beside(ClaimTab at, int way) => Tabs[(((int)at + way) % Tabs.Count + Tabs.Count) % Tabs.Count].Tab;

    /// <summary>Whether the list and the page stand beside each other. In a narrower place one of them stands, and Escape goes back.</summary>
    public static bool Two(int width, int least) => width >= 2 * least;

    // --- the keys ------------------------------------------------------------------------------------------------------

    /// <summary>What a key does, in the list or in a field of the page; null where it is the text's or the window's. A field keeps every
    /// key that moves in a text.</summary>
    public static ClaimStep? Key(string key, bool list) => key switch
    {
        "Ctrl+S" => ClaimStep.Save, "Escape" => ClaimStep.Out,
        _ when !list => null,
        "Up" => ClaimStep.Up, "Down" => ClaimStep.Down, "Home" => ClaimStep.First, "End" => ClaimStep.Last, "Enter" or "Kp Enter" or "Space" => ClaimStep.Open,
        "Insert" => ClaimStep.New, "Delete" => ClaimStep.Away, "F2" => ClaimStep.Name, "Slash" or "Kp Divide" => ClaimStep.Search,
        "Ctrl+Right" => ClaimStep.Later, "Ctrl+Left" => ClaimStep.Before, _ => null,
    };

    /// <summary>The claim that a step in the list comes to, or null where there is none. It stops at both ends.</summary>
    public static string? To(IReadOnlyList<ClaimLine> lines, string? current, ClaimStep step)
    {
        string[] ids = lines.Where(line => line.Kind == ClaimLineKind.Claim).Select(line => line.Id).ToArray();
        if (ids.Length == 0) return null;
        int at = Array.IndexOf(ids, current);
        return ids[step switch { ClaimStep.First => 0, ClaimStep.Last => ids.Length - 1, ClaimStep.Up => at < 0 ? ids.Length - 1 : Math.Max(0, at - 1), _ => Math.Min(ids.Length - 1, at + 1) }];
    }

    /// <summary>Orders active and put-away claims neutrally while keeping unsaved claims at the top and the put-away summary line in place.</summary>
    public static IReadOnlyList<ClaimLine> Order(IReadOnlyList<ClaimLine> lines, ClaimOrder order)
    {
        if (order == ClaimOrder.Number || lines.Count <= 1) return lines;
        static long NumberOf(string id) => id.Length > 1 && id[0] == 'c' && long.TryParse(id.AsSpan(1), System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out long n) ? n : long.MaxValue;
        IEnumerable<ClaimLine> Sort(IEnumerable<ClaimLine> group) => order switch
        {
            ClaimOrder.Sentence => group.OrderBy(line => line.Words, StringComparer.OrdinalIgnoreCase).ThenBy(line => NumberOf(line.Id)).ThenBy(line => line.Id, StringComparer.Ordinal),
            ClaimOrder.Verdict => group.OrderBy(line => line.Verdict ?? "", StringComparer.OrdinalIgnoreCase).ThenBy(line => NumberOf(line.Id)).ThenBy(line => line.Id, StringComparer.Ordinal),
            _ => group,
        };
        var top = new List<ClaimLine>();
        var active = new List<ClaimLine>();
        var away = new List<ClaimLine>();
        ClaimLine? divider = null;
        var notes = new List<ClaimLine>();
        foreach (ClaimLine line in lines)
        {
            if (line.Kind == ClaimLineKind.Note) { notes.Add(line); continue; }
            if (line.Kind == ClaimLineKind.Away) { divider = line; continue; }
            if (divider != null) away.Add(line);
            else if (line.Id.StartsWith("new ", StringComparison.Ordinal)) top.Add(line);
            else active.Add(line);
        }
        var result = new List<ClaimLine>(lines.Count);
        result.AddRange(top);
        result.AddRange(Sort(active));
        if (divider != null) result.Add(divider);
        result.AddRange(Sort(away));
        result.AddRange(notes);
        return result;
    }

    // --- the fields ----------------------------------------------------------------------------------------------------

    /// <summary>The lines that stand in a field: a line with nothing in it is none.</summary>
    public static IReadOnlyList<string> Lines(string shown) => shown.Replace("\r\n", "\n", StringComparison.Ordinal).Split('\n').Where(line => line.Trim().Length > 0).ToArray();

    /// <summary>What the field gets for these lines, or null where it says them already: what is typed stays as it is, with its caret.</summary>
    public static string? Put(string shown, IEnumerable<string> lines) => lines.ToArray() is var now && Lines(shown).SequenceEqual(now) ? null : string.Join("\n", now);
}

/// <summary>The field of what was tried, for one claim. A line keeps its run while it is changed where it stands, and has it again when
/// it is put back, as after an undo; a run goes only with its line.</summary>
public sealed class ClaimTriedLines
{
    private readonly Dictionary<string, string> runs = new(StringComparer.Ordinal);

    public IReadOnlyList<ClaimTried> Read(string shown, IReadOnlyList<ClaimTried> was)
    {
        foreach (ClaimTried line in was) if (line.Run != null) runs[line.Text] = line.Run;
        IReadOnlyList<string> now = ClaimView.Lines(shown);
        int shorter = Math.Min(now.Count, was.Count), first = 0, last = 0;
        while (first < shorter && now[first] == was[first].Text) first++;
        while (last < shorter - first && now[now.Count - 1 - last] == was[was.Count - 1 - last].Text) last++;
        var read = new ClaimTried?[now.Count]; var left = new List<int>(Enumerable.Range(first, was.Count - first - last));
        for (int i = 0; i < now.Count; i++) if (i < first) read[i] = was[i]; else if (i >= now.Count - last) read[i] = was[i - now.Count + was.Count];
        for (int i = first; i < now.Count - last; i++) if (left.FindIndex(at => was[at].Text == now[i]) is >= 0 and var at) { read[i] = was[left[at]]; left.RemoveAt(at); }
        // As many lines as before: one that is another now was changed in its place.
        for (int i = first; i < now.Count - last; i++) read[i] ??= now.Count == was.Count && left.Contains(i) && !runs.ContainsKey(now[i]) ? new(now[i], was[i].Run) : new(now[i], runs.GetValueOrDefault(now[i]));
        return read.OfType<ClaimTried>().ToArray();
    }
}
