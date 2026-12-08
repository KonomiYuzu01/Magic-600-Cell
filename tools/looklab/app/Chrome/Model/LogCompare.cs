using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// ADR-D03 D12 (ADR-D03.42; ADR-D01.83; T4-Q5 (1); D03-E-21; CR-D03-19): comparing two logs, on sample data.
// - A log's tab dragged into a split of the pane of the log shown lays the two logs side by side and compares them;
//   the draft row file.log.compare is the keyboard's way to the same drop.
// - Both logs are checked logs: a comparison is a derived quantity, and nothing is derived from a log whose check
//   did not pass on the bytes it has now (ADR-D01.83, rev6).
// - The result names the level it speaks of, and reads "equal" or "different" at each level: the saved state (which
//   piece each slot holds) and the history (the entries, in their order).
// - Where the saved states differ it gives each orbit's differing slots, in orbit-id order. It gives the last entry
//   the two logs share.
// - A comparison reads two logs. It changes no mechanical state, relabels nothing, ranks nothing and proposes no move.
// - Unknown is never equal: an orbit whose slots are unknown in either saved state is named as not compared, and
//   the saved states then never read "equal".
// On sample data a slot's piece is the sample state's (SolvingState.Displaced) and a log's entries are its "moves".
// Left for K2: the states of two replayed logs, with orientation at the saved-state level.

// One orbit's slots that hold different pieces in the two saved states, in slot-id order; or an orbit whose slots
// are unknown in one of them, which is not compared.
public sealed record OrbitDifference(int Orbit, IReadOnlyList<int> Slots, bool Unknown = false)
{
    // How many slots a line names before it counts the rest.
    public const int Named = 6;
    public string Words
    {
        get
        {
            if (Unknown) return OrbitAtlas.Name(Orbit) + ": unknown, not compared";
            string first = string.Join(", ", Slots.Take(Named).Select(slot => slot.ToString(CultureInfo.InvariantCulture)));
            int rest = Slots.Count - Math.Min(Slots.Count, Named);
            return OrbitAtlas.Name(Orbit) + ": " + LogCompare.Count(Slots.Count, "slot") + ": " + first + (rest > 0 ? " and " + rest.ToString(CultureInfo.InvariantCulture) + " more" : "");
        }
    }
}

public sealed record LogComparison(string Shown, string Other, string ShownDigest, string OtherDigest, IReadOnlyList<OrbitDifference> Orbits,
    IReadOnlyList<string> ShownEntries, IReadOnlyList<string> OtherEntries)
{
    // How many entries the two logs share from their first entry on.
    public int Shared
    {
        get
        {
            int same = 0;
            while (same < ShownEntries.Count && same < OtherEntries.Count && ShownEntries[same] == OtherEntries[same]) same++;
            return same;
        }
    }
    public bool StatesEqual => Orbits.Count == 0;
    public IEnumerable<OrbitDifference> Differing => Orbits.Where(orbit => !orbit.Unknown);
    public bool StatesDiffer => Differing.Any();
    public int UnknownOrbits => Orbits.Count(orbit => orbit.Unknown);
    // The word the saved-state level reads: unknown is neither.
    public string StateWord => StatesEqual ? LogCompare.Equal : StatesDiffer ? LogCompare.Differ : LogCompare.NotKnown;
    public bool HistoriesEqual => Shared == ShownEntries.Count && Shared == OtherEntries.Count;
    // The last entry the two logs share, or null where they share none.
    public string? LastShared => Shared > 0 ? ShownEntries[Shared - 1] : null;

    public string Title => Shown + " and " + Other;
    public string StateLine => LogCompare.StateLevel + ": " + StateWord
        + (StatesDiffer ? " in " + LogCompare.Count(Differing.Count(), "orbit") + ", " + LogCompare.Count(Differing.Sum(orbit => orbit.Slots.Count), "slot") : "")
        + (UnknownOrbits > 0 ? "; " + LogCompare.Count(UnknownOrbits, "orbit") + " unknown" : "");
    public string HistoryLine => LogCompare.HistoryLevel + ": " + (HistoriesEqual ? LogCompare.Equal + ", " + LogCompare.Count(Shared, "entry", "entries")
        : LogCompare.Differ + "; " + (LastShared is { } entry
            ? "the last shared entry is " + Shared.ToString(CultureInfo.InvariantCulture) + ", " + entry
            : "the logs share no entry"));
    // How long each log's history is, said where the histories differ.
    public string? EntriesLine => HistoriesEqual ? null
        : Shown + ": " + LogCompare.Count(ShownEntries.Count, "entry", "entries") + "; " + Other + ": " + LogCompare.Count(OtherEntries.Count, "entry", "entries");
    // What the frame says when the comparison is made.
    public string Said => "Compared " + Title + ": " + LogCompare.StateLevel.ToLowerInvariant() + " " + StateWord
        + ", " + LogCompare.HistoryLevel.ToLowerInvariant() + " " + (HistoriesEqual ? LogCompare.Equal : LogCompare.Differ);
    // The result as it is read: the two logs, each level, then each differing orbit.
    public IReadOnlyList<string> Lines
    {
        get
        {
            var lines = new List<string> { Title, StateLine, HistoryLine };
            if (EntriesLine is { } entries) lines.Add(entries);
            lines.AddRange(Orbits.Select(orbit => orbit.Words));
            return lines;
        }
    }
    // The two documents compared. A name is a file's name, and two folders can hold files of one name and the same
    // bytes, so the documents are told apart by their ids.
    public string? ShownId { get; init; }
    public string? OtherId { get; init; }
    // Whether this is still the comparison of these two logs at the bytes they have now.
    public bool Of(Document shown, Document other) =>
        shown.Id == ShownId && other.Id == OtherId && shown.Name == Shown && other.Name == Other && shown.Digest == ShownDigest && other.Digest == OtherDigest
        && shown.Facts != null && other.Facts != null && shown.DiskText == null && other.DiskText == null;
}

public static class LogCompare
{
    public const string Row = "file.log.compare";
    // The outside review's T-9 (8 December 2026): "equal" and "different" agree with one level ("Saved state:
    // different") and with several ("Effect signatures: different"), where "differ" agreed with the second alone.
    public const string Equal = "equal", Differ = "different", NotKnown = "not known";
    public const string StateLevel = "Saved state", HistoryLevel = "History";
    public const string NeedsLog = "it needs a log: show one first";
    public const string NeedsOther = "it takes the name of another open log";
    public const string Itself = "a log is not compared with itself";
    public const string NotChecked = "a comparison needs two checked logs: ";
    public const string AtAnEdge = "two logs are compared side by side: drop at an edge of the log shown";
    public const string OnTheLog = "a log is compared with the log shown: drop on its pane";
    public const string Already = "the two logs are compared there already";
    public const string Ended = "The comparison is closed";
    public const string EndStep = "Close the comparison";
    // The layout-history step that lays the two logs side by side.
    public static string StepName(Document shown, Document other) => "Compare " + shown.Name + " with " + other.Name;
    // Lays the other log's pane at that edge of the pane of the log shown. The two logs take equal shares of the
    // room they split: a comparison has no first log. False where the frame's model refuses the drop.
    public static bool Lay(FrameModel model, string pane, string beside, DropZone zone)
    {
        if (!model.Drop(pane, beside, zone)) return false;
        return SplitOf(model.Centre, pane) is not { } split || model.Resize(split, .5);
    }
    private static PaneNode? SplitOf(PaneNode node, string pane)
    {
        if (!node.IsSplit) return null;
        foreach (PaneNode side in new[] { node.A!, node.B! })
            if (!side.IsSplit && side.Tabs.Contains(pane)) return node;
        return SplitOf(node.A!, pane) ?? SplitOf(node.B!, pane);
    }
    // The edge word of a zone, as the row's argument names it (PaneMoves.Edges).
    public static string EdgeWord(DropZone zone) => PaneMoves.Edges.First(edge => edge.Zone == zone).Word;

    public static string Count(int count, string one, string? many = null) =>
        count.ToString(CultureInfo.InvariantCulture) + " " + (count == 1 ? one : many ?? one + "s");

    // The row's argument: the other log's name; an edge before a colon (left, right, up or down) says where it
    // opens. Without an edge it opens right of the log shown.
    public static (DropZone Zone, string? Name) Read(string? argument)
    {
        string text = (argument ?? "").Trim();
        int colon = text.IndexOf(':');
        if (colon >= 0)
            foreach ((string word, DropZone zone, _) in PaneMoves.Edges)
                if (word == text.Substring(0, colon).Trim()) return (zone, Name(text.Substring(colon + 1)));
        return (DropZone.Right, Name(text));
    }
    private static string? Name(string text) => string.IsNullOrWhiteSpace(text) ? null : text.Trim();

    // Why the two logs cannot be compared with the other at that zone of the shown log's pane, or null.
    public static string? Reason(Document shown, Document? other, DropZone zone)
    {
        if (shown.Kind != DocumentKind.Log) return NeedsLog;
        if (other == null || other.Kind != DocumentKind.Log) return NeedsOther;
        if (other.Id == shown.Id) return Itself;
        foreach (Document log in new[] { shown, other })
        {
            // ADR-D03 D16: a comparison is of one version of each log; a log that holds two waits for the choice.
            if (log.DiskText != null) return DiskChoice.ChooseFirstOf(log);
            if (log.Facts == null) return NotChecked + log.Name + " is not checked" + (log.Reason is { } why ? ": " + why : "");
        }
        return zone == DropZone.Tab ? AtAnEdge : null;
    }

    // The same, for a tab dragged over a pane: only the pane of the log shown takes the drop.
    public static string? DropReason(Document shown, Document? other, bool onShown, DropZone zone) =>
        Reason(shown, other, zone) is { } why && why != AtAnEdge ? why : !onShown ? OnTheLog : zone == DropZone.Tab ? AtAnEdge : null;

    // A checked log's entries, as its own bytes list them.
    public static IReadOnlyList<string> Entries(Document log)
    {
        try
        {
            using JsonDocument json = JsonDocument.Parse(log.Text);
            return json.RootElement.ValueKind == JsonValueKind.Object && json.RootElement.TryGetProperty("moves", out JsonElement moves) && moves.ValueKind == JsonValueKind.Array
                ? moves.EnumerateArray().Where(move => move.ValueKind == JsonValueKind.String).Select(move => move.GetString()!).ToArray()
                : Array.Empty<string>();
        }
        catch (JsonException) { return Array.Empty<string>(); }
    }

    // The slots of each orbit that hold different pieces in the two saved states, in orbit-id and slot-id order. An
    // orbit that is unknown in either state is listed as unknown.
    public static IReadOnlyList<OrbitDifference> Differences(SolvingState shown, SolvingState other)
    {
        var orbits = new List<OrbitDifference>();
        foreach (OrbitFacts orbit in shown.Atlas.Orbits)
        {
            if (!shown.Residuals[orbit.Id].Known || !other.Residuals[orbit.Id].Known)
            {
                orbits.Add(new OrbitDifference(orbit.Id, Array.Empty<int>(), true));
                continue;
            }
            IReadOnlyDictionary<int, int> a = shown.Displaced(orbit.Id), b = other.Displaced(orbit.Id);
            int[] slots = a.Keys.Union(b.Keys).Where(slot => (a.TryGetValue(slot, out int left) ? left : slot) != (b.TryGetValue(slot, out int right) ? right : slot))
                .OrderBy(slot => slot).ToArray();
            if (slots.Length > 0) orbits.Add(new OrbitDifference(orbit.Id, slots));
        }
        return orbits;
    }

    // The comparison of two checked logs, or null where one of them is not checked.
    public static LogComparison? Compare(Document shown, Document other) =>
        shown.Facts is { } a && other.Facts is { } b && shown.DiskText == null && other.DiskText == null
            ? new LogComparison(shown.Name, other.Name, shown.Digest, other.Digest, Differences(a.Saved, b.Saved), Entries(shown), Entries(other)) { ShownId = shown.Id, OtherId = other.Id }
            : null;
}
