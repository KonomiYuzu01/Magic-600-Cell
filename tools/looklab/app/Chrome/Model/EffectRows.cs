using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// What the preview in the two views moves, in rows (ADR-D01.10 and .12): orbit by orbit, and cycle by cycle in the orbit that is chosen. The
// counts are the host's. A cycle is put together from the host's answer for each piece (m6h_preview_look, `goes`): the piece that stands where
// another one goes to is the next of its cycle. A piece whose way the host does not tell, as off the lattice, makes the orbit one that has no
// cycles here, and no cycle is shown of a part of an orbit. Nothing here ranks a row or proposes one.

/// <summary>One orbit that the preview moves. Home: how many of its pieces are home before and after, as the last look says it.</summary>
public sealed record EffectRow(int Orbit, long Moved, bool Locked = false, string? Home = null)
{
    public string Name => OrbitAtlas.Name(Orbit);
    public string Line => Name + (Locked ? ", locked" : "") + ": " + Moved.ToString("N0", CultureInfo.InvariantCulture) + (Moved == 1 ? " piece" : " pieces");
}

/// <summary>One cycle: each piece goes to the place of the piece behind it, and the last one to the place of the first.</summary>
public sealed record EffectCycle(IReadOnlyList<int> Pieces, IReadOnlyList<int> Places);

public enum CycleShows { Current, Operation, After }

/// <summary>The rows view.cycle.mode, view.cycle.select and view.cycle.page. The window names them where it answers them; until then
/// Instead tells the solver what to do in their place.</summary>
public enum CycleRow { Mode, Select, Page }

public sealed class EffectRows
{
    /// <summary>How many cycles stand in the list at once, how many pieces of an orbit are followed, and how many of them in one step of the window.</summary>
    public const int Page = 8, Most = 240, AtOnce = 2;
    public const string NoPreview = RepairPreview.NoPreview, NoOrbit = "choose an orbit that the preview moves", NoCycle = "the preview has no such cycle in this orbit", NoPage = "there are no more cycles",
        NotFollowed = "where its pieces go is not known, so it has no cycles here", OnlyTurned = "its pieces turn where they stand";
    public static string TooMany(long pieces) => pieces.ToString("N0", CultureInfo.InvariantCulture) + $" pieces move here; cycles are shown for up to {Most}";

    // The pieces of the chosen orbit that move and are not followed yet, and the ways that the host told.
    private readonly Queue<int> ask = new();
    private readonly Dictionary<int, (int From, int To)> ways = new();
    // The preview by the opening it is of: a solve that is opened later counts its previews from the start again.
    private (string? Opening, ulong Id) preview;

    public IReadOnlyList<EffectRow> Rows { get; private set; } = Array.Empty<EffectRow>();
    /// <summary>The chosen row, or -1.</summary>
    public int At { get; private set; } = -1;
    public EffectRow? Chosen => At >= 0 && At < Rows.Count ? Rows[At] : null;
    /// <summary>The cycles of the chosen orbit, longest first; empty until all its pieces are followed (<see cref="Follows"/>).</summary>
    public IReadOnlyList<EffectCycle> Cycles { get; private set; } = Array.Empty<EffectCycle>();
    /// <summary>The cycle that the views mark, or -1 for none.</summary>
    public int Cycle { get; private set; } = -1;
    public int First { get; private set; }
    public CycleShows Shows { get; private set; } = CycleShows.Operation;
    /// <summary>Its pieces are still being followed.</summary>
    public bool Follows => ask.Count > 0;
    /// <summary>Why the chosen orbit has no cycles here, or null.</summary>
    public string? Why { get; private set; }
    /// <summary>The pieces of the cycle that is chosen, which alone the views mark as moved then; null for all.</summary>
    public IReadOnlyList<int>? Marked => Cycle >= 0 ? Cycles[Cycle].Pieces : null;
    public event Action? Changed;

    /// <summary>The preview that stands now, or 0, with the orbits that it moves. Another one, or one of another solve, starts anew.</summary>
    public void Take(string? opening, ulong id, IReadOnlyList<EffectRow> rows)
    {
        bool same = (opening, id) == preview;
        if (same && rows.SequenceEqual(Rows)) return;
        EffectRow? was = same ? Chosen : null;
        (preview, Rows) = ((opening, id), rows);
        if (was != null) { At = Enumerable.Range(0, rows.Count).FirstOrDefault(row => rows[row].Orbit == was.Orbit, -1); if (At >= 0) { Safe.Raise(Changed); return; } }
        At = -1; Close();
        Safe.Raise(Changed);
    }

    /// <summary>The rows of a word as the host gives it, with the last look's counts where they are told. The locked orbits come first, as in that look.</summary>
    public static IReadOnlyList<EffectRow> Of(HostWord? word, CommitLook? look)
    {
        if (word == null) return Array.Empty<EffectRow>();
        var homes = look?.Orbits.ToDictionary(row => row.Orbit, row => (row.Locked, row.Home), StringComparer.Ordinal);
        return word.Facts.Effects.Where(effect => effect.Moved > 0 && Number(effect.Orbit) != null).Select(effect =>
        {
            int orbit = Number(effect.Orbit)!.Value; bool told = false; (bool Locked, string Home) home = default;
            if (homes != null) told = homes.TryGetValue(OrbitAtlas.Name(orbit), out home);
            return new EffectRow(orbit, effect.Moved, told && home.Locked, told ? home.Home : null);
        }).OrderBy(row => !row.Locked).ThenBy(row => row.Orbit).ToArray();
    }
    private static int? Number(string name) => name.StartsWith("Orbit ", StringComparison.Ordinal) && int.TryParse(name.AsSpan(6), NumberStyles.None, CultureInfo.InvariantCulture, out int orbit)
        && orbit < OrbitAtlas.Count ? orbit : null;

    /// <summary>The arrows in the list: the row above or below. pieces: the moved pieces of an orbit, by the host's mask.</summary>
    public string? Pick(int row, Func<int, IReadOnlyList<int>> pieces)
    {
        if (Rows.Count == 0) return NoPreview;
        row = Math.Clamp(row, 0, Rows.Count - 1);
        if (row == At) return null;
        At = row; Close();
        IReadOnlyList<int> moved = pieces(Rows[row].Orbit);
        if (moved.Count > Most) Why = TooMany(moved.Count);
        else if (moved.Count == 0) Why = NotFollowed;
        else foreach (int piece in moved) ask.Enqueue(piece);
        Safe.Raise(Changed);
        return null;
    }

    /// <summary>One step of the window: a few pieces more. goes: where the host says that a piece stands and goes, or null where it does not.</summary>
    public void Step(Func<int, (int? From, int? To)?> goes)
    {
        if (ask.Count == 0) return;
        for (int i = 0; i < AtOnce && ask.Count > 0; i++)
        {
            int piece = ask.Dequeue();
            if (goes(piece) is { From: { } from, To: { } to }) ways[piece] = (from, to);
            else { ask.Clear(); ways.Clear(); Why = NotFollowed; }
        }
        if (ask.Count > 0) return;
        if (Why == null) Order();
        Safe.Raise(Changed);
    }

    private void Order()
    {
        var at = new Dictionary<int, int>();
        // Two pieces in one place, or a place that none of them leaves: the answers are not of one word.
        foreach (var (piece, way) in ways) if (!at.TryAdd(way.From, piece)) { Why = NotFollowed; return; }
        var cycles = new List<EffectCycle>(); var seen = new HashSet<int>();
        foreach (int first in ways.Keys.Order())
        {
            if (seen.Contains(first) || ways[first].From == ways[first].To) continue;
            var pieces = new List<int>(); int piece = first;
            while (seen.Add(piece))
            {
                pieces.Add(piece);
                if (!at.TryGetValue(ways[piece].To, out piece)) { Why = NotFollowed; return; }
            }
            // It comes back to where it began, or two of them go to one place.
            if (piece != first) { Why = NotFollowed; return; }
            cycles.Add(new EffectCycle(pieces, pieces.Select(piece => ways[piece].From).ToArray()));
        }
        Cycles = cycles.OrderByDescending(cycle => cycle.Pieces.Count).ThenBy(cycle => cycle.Pieces[0]).ToArray();
        if (Cycles.Count == 0) Why = OnlyTurned;
    }

    private void Close() { ask.Clear(); ways.Clear(); (Cycles, Cycle, First, Why) = (Array.Empty<EffectCycle>(), -1, 0, null); }

    /// <summary>How one cycle is written: what stands where, where each piece goes, or what stands where afterwards.</summary>
    public string Line(int cycle)
    {
        EffectCycle one = Cycles[cycle]; int n = one.Pieces.Count;
        string[] lines = Shows switch
        {
            CycleShows.Operation => one.Pieces.Take(Longest).Select(PlaceNames.Piece).ToArray(),
            // The piece of the place before has come here.
            CycleShows.After => one.Places.Take(Longest).Select((place, i) => PlaceNames.Piece(one.Pieces[(i + n - 1) % n]) + " at " + PlaceNames.Place(place)).ToArray(),
            _ => one.Places.Take(Longest).Select((place, i) => PlaceNames.Piece(one.Pieces[i]) + " at " + PlaceNames.Place(place)).ToArray(),
        };
        string more = n > Longest ? (Shows == CycleShows.Operation ? " \u2192 " : ", ") + FormattableString.Invariant($"{n - Longest:N0} more") : "";
        return FormattableString.Invariant($"{cycle + 1}. ") + (Shows == CycleShows.Operation ? string.Join(" \u2192 ", lines) + more + (more.Length == 0 ? " \u2192 " + lines[0] : "") : string.Join(", ", lines) + more);
    }
    // So many pieces of one cycle are written out.
    private const int Longest = 6;

    /// <summary>Why the row does nothing now, or null.</summary>
    public string? Reason(CycleRow row, string? argument)
    {
        if (Rows.Count == 0) return NoPreview;
        if (row == CycleRow.Mode) return argument is null or "current" or "operation" or "after" ? null : "nothing to do for " + argument;
        if (Chosen == null) return NoOrbit;
        if (Follows) return "its pieces are being followed";
        if (Why != null) return Why;
        return row switch
        {
            CycleRow.Select => argument == "none" || To(argument) is { } ? null : NoCycle,
            _ => Paged(argument) is { } ? null : NoPage,
        };
    }
    private int? To(string? argument) => argument switch
    {
        null or "next" => Cycle + 1 < Cycles.Count ? Cycle + 1 : null, "previous" => Cycle > 0 ? Cycle - 1 : null,
        _ => int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int named) && named >= 1 && named <= Cycles.Count ? named - 1 : null,
    };
    private int? Paged(string? argument) => argument switch
    {
        null or "next" => First + Page < Cycles.Count ? First + Page : null, "previous" => First > 0 ? First - Page : null,
        _ => int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int named) && named >= 1 && (named - 1) * Page < Cycles.Count ? (named - 1) * Page : null,
    };

    /// <summary>Runs the row; the answer is why nothing was done, or null. It changes what the list and the views show, and no puzzle.</summary>
    public string? Run(CycleRow row, string? argument)
    {
        if (Reason(row, argument) is { } why) return why;
        switch (row)
        {
            case CycleRow.Mode: Shows = argument switch { "current" => CycleShows.Current, "operation" => CycleShows.Operation, "after" => CycleShows.After, _ => (CycleShows)(((int)Shows + 1) % 3) }; break;
            case CycleRow.Select: Cycle = argument == "none" ? -1 : To(argument)!.Value; if (Cycle >= 0) First = Cycle / Page * Page; break;
            default: First = Paged(argument)!.Value; break;
        }
        Safe.Raise(Changed);
        return null;
    }

    /// <summary>Esc in the list goes one step out: from a cycle to its orbit, then from the orbit. False where nothing is chosen.</summary>
    public bool Out()
    {
        if (Cycle >= 0) Cycle = -1; else if (At >= 0) { At = -1; Close(); } else return false;
        Safe.Raise(Changed);
        return true;
    }

    /// <summary>Where `m6h_preview_look` says that the piece it was asked for stands and goes, or null where it tells no way.</summary>
    public static (int? From, int? To)? Goes(string answer, ulong id, int piece) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement;
        if (root.ValueKind != JsonValueKind.Object || root.GetProperty("preview").GetUInt64() != id) return null;
        foreach (JsonElement one in root.GetProperty("goes").EnumerateArray())
            if (one.GetProperty("role").GetString() == "piece" && one.GetProperty("piece").GetInt32() == piece)
            {
                static int? At(JsonElement place) => place.ValueKind == JsonValueKind.Number ? place.GetInt32() : null;
                return new Way(At(one.GetProperty("from")), At(one.GetProperty("to")));
            }
        return null;
    }) is { } way ? (way.From, way.To) : null;
    private sealed record Way(int? From, int? To);

    /// <summary>The stop that `view.forecast.select` names, or why there is none: before the word, and after the parts of the row's bracket.</summary>
    public static (int? Stop, string? Why) End(string? phase, PairSlider? slider, (int There, int Act)? bracket) => (phase, slider) switch
    {
        (_, null) => (null, NoPreview),
        ("actual", _) => (0, null),
        (null or "cleanup", { } now) => (now.Steps, null),
        ("prepare", _) => bracket is { } at ? (at.There, null) : (null, NoBracket),
        ("macro", _) => bracket is { } at ? (at.Act, null) : (null, NoBracket),
        _ => (null, "nothing to do for " + phase),
    };
    public const string NoBracket = "the row has no bracket that stands in the views";

    /// <summary>After how many turns the "there" and the "act" of the row's first bracket end, or null where it has none or its steps are not
    /// the turns that stand in the views.</summary>
    public static (int There, int Act)? Bracket(StepsRow row, int steps)
    {
        int at = 0; (int, int)? found = null;
        foreach (RowStep step in row.Steps)
        {
            if (step.Kind == RowStepKind.Bracket && found == null) { int there = at + step.There.Sum(one => one.Turns); found = (there, there + step.Act.Sum(one => one.Turns)); }
            at += step.Turns;
        }
        return at == steps ? found : null;
    }
}
