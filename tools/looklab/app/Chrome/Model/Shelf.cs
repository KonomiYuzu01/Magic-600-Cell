using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// ADR-D01.69 (revision 7), Q7.1: the solver's macros on a shelf, one row for each orbit that they move, in the order of the rail. A
// macro that moves several orbits stands in the row of each, as the same tile with the others named on it. Inside a row the
// tiles stand in the order of the library, by name. No row and no tile stands where it does because of its length, its use or what
// it would do for the solver. Blocks, sets, saved states and the shipped tools stand on further shelves of the same part. This
// file draws nothing and calls no host.

// One macro in one row. Others: the further orbits that it moves, in short. Share: the length of the tile, from 0 to 1, which
// depends on its own turns alone. Turns and Tip are for the solver to read.
public sealed record ShelfTile(string Row, SolveMacro Macro, string Others, double Share, string Turns, string Tip)
{
    public string Key => Row + " " + Macro.Record;
}
// Orbit is null for the rows behind the orbits: a macro whose effect is still worked out or not known, and one that moves no orbit.
public sealed record ShelfRow(string Head, int? Orbit, IReadOnlyList<ShelfTile> Tiles);

public enum ShelfKind { Blocks, Sets, States, Tools, OwnTools, LastBuffer }
// One thing on a further shelf, and such a shelf. Why: what stands there cannot be read.
public sealed record ShelfThing(string Key, string Name, string Tip = "");
public sealed record ShelfPart(ShelfKind Kind, string Head, IReadOnlyList<ShelfThing> Things, string? Why);

public sealed class Shelf
{
    public const string CentresHead = "Centres alone", StillHead = "Moves no piece", PendingHead = "Orbits still worked out", UnknownHead = "Orbits not known", NotAll = "Not every macro is read yet";
    // How many further orbits a tile names; the tip names them all.
    private const int Named = 3;
    // The longest macro that can be laid by hand has the whole length of a tile.
    private const double Longest = 150_000;
    private static readonly IReadOnlyDictionary<ShelfKind, string> Heads = new Dictionary<ShelfKind, string> { [ShelfKind.Blocks] = "Blocks", [ShelfKind.Sets] = "Sets", [ShelfKind.States] = "Saved states", [ShelfKind.Tools] = "Shipped tools", [ShelfKind.OwnTools] = "Own tools", [ShelfKind.LastBuffer] = "Last buffer" };

    private readonly Dictionary<ShelfKind, (IReadOnlyList<ShelfThing> Things, string? Why)> further = new();
    private readonly Dictionary<(string Record, long Version, string? Effect), IReadOnlyList<int>?> moved = new();
    private IReadOnlyList<int> rail = Enumerable.Range(0, OrbitAtlas.Count).ToArray();
    private string? opening;
    private SolveLibraryPage? library;
    private SolveRefusal? untold;
    private bool rests, late;
    private (string Row, string Record)? chosen;

    public event Action? Changed;

    public IReadOnlyList<ShelfRow> Rows { get; private set; } = Array.Empty<ShelfRow>();
    // The further shelves in their fixed order. One with nothing on it is not there.
    public IReadOnlyList<ShelfPart> Parts { get; private set; } = Array.Empty<ShelfPart>();
    public string Filter { get; private set; } = "";
    // The shelf comes with the first macro, or with the first thing on another shelf. The constructions of the last buffer are always there and bring none.
    public bool Any => library?.Macros.Count > 0 || further.Any(one => one.Key != ShelfKind.LastBuffer && one.Value.Things.Count > 0);
    // The tile that the solver chose.
    public ShelfTile? At => chosen is { } at ? Tiles.FirstOrDefault(tile => tile.Row == at.Row && tile.Macro.Record == at.Record) : null;
    private IEnumerable<ShelfTile> Tiles => Rows.SelectMany(row => row.Tiles);

    // What is to be said of the rows: why there is none, or that not all are read.
    public string? Note => opening == null ? SolveMacroWords.NoSolve : library == null ? untold is { } why ? SolveMacroWords.Failed(why) : SolveMacroWords.Reading
        : library.Next != null ? untold is { } rest ? SolveMacroWords.RestFailed(rest) : Rows.Count == 0 && Filter.Length > 0 ? SolveMacroWords.NoMatchSoFar : NotAll
        : Rows.Count > 0 ? null : library.Macros.Count == 0 ? SolveMacroWords.None : SolveMacroWords.NoMatch;

    // The orbits that a macro moves or turns in place, as the engine tells them, with -1 for the centres. Null: not known.
    public static IReadOnlyList<int>? Orbits(SolveMacro macro) => macro.Pending || macro.Effect == null ? null
        : JsonSerializer.Deserialize<int[][]>(macro.Effect)!.Where(row => row[1] > 0 || row[2] > 0).Select(row => row[0]).ToArray();

    // The library as far as it is read, null while nothing of it is, and why the reading failed.
    public void Take(string? solve, SolveLibraryPage? page, SolveRefusal? why = null)
    {
        bool other = solve != opening;
        if (other) { (opening, chosen) = (solve, null); further.Clear(); moved.Clear(); }
        (library, untold) = (page, why);
        Build(other);
    }

    // The order of the rail. An orbit that it leaves out stands behind the others, so that no macro is missing.
    public void Order(IReadOnlyList<int> orbits)
    {
        rail = orbits.Where(orbit => orbit is >= 0 and < OrbitAtlas.Count).Concat(Enumerable.Range(0, OrbitAtlas.Count)).Distinct().ToArray();
        Build(false);
    }

    // What stands on a further shelf, in the order in which it is given.
    public void Put(ShelfKind kind, IReadOnlyList<ShelfThing> things, string? why = null) { further[kind] = (things, why); Build(false); }

    // The field on the shelf: a part of a name or of a note, or the name of an orbit, as far as it is typed, for its row. It hides, and moves nothing.
    public void Find(string text)
    {
        if (text.Trim() == Filter) return;
        Filter = text.Trim(); Build(true);
    }

    // Whether the pointer is on the shelf. Meanwhile every row stays where it is, whatever is read.
    public void Rest(bool on) { rests = on; if (!on && late) Build(true); }

    public bool Choose(string? key)
    {
        ShelfTile? tile = Tiles.FirstOrDefault(one => one.Key == key);
        if (tile == null ? key != null || chosen == null : tile == At) return false;
        chosen = tile == null ? null : (tile.Row, tile.Macro.Record); Safe.Raise(Changed);
        return true;
    }

    // The arrow keys: along a row, and to the row above or below at the same place in it.
    public bool Move(int dx, int dy)
    {
        if (Rows.Count == 0) return false;
        if (At is not { } at) return Choose(Rows[0].Tiles[0].Key);
        int row = Rows.ToList().FindIndex(one => one.Head == at.Row), tile = Rows[row].Tiles.ToList().FindIndex(one => one.Key == at.Key);
        IReadOnlyList<ShelfTile> to = Rows[Math.Clamp(row + dy, 0, Rows.Count - 1)].Tiles;
        return Choose(to[Math.Clamp(tile + dx, 0, to.Count - 1)].Key);
    }

    private void Build(bool now)
    {
        if (rests && !now && Rows.Count > 0) { late = true; return; }
        late = false;
        var rows = new Dictionary<string, List<ShelfTile>>();
        bool Has(string name) => name.Contains(Filter, StringComparison.OrdinalIgnoreCase);
        foreach (SolveMacro macro in library?.Macros ?? Array.Empty<SolveMacro>())
        {
            IReadOnlyList<int>? all = Known(macro);
            int[] orbits = rail.Where(orbit => all?.Contains(orbit) == true).ToArray();
            bool named = Has(macro.Name) || Has(macro.Note);
            string[] keys = all == null ? [macro.Pending ? PendingHead : UnknownHead] : orbits.Length > 0 ? orbits.Select(OrbitAtlas.Name).ToArray() : [all.Count > 0 ? CentresHead : StillHead];
            string? tip = null;
            foreach (string key in keys)
            {
                // One letter begins every orbit, so it is a name's or a note's alone.
                if (!named && !(Filter.Length > 1 && key.StartsWith(Filter, StringComparison.OrdinalIgnoreCase))) continue;
                if (!rows.TryGetValue(key, out List<ShelfTile>? row)) rows[key] = row = new();
                row.Add(new(key, macro, Others(keys, key), Share(macro.Word?.Length ?? 0), macro.Word is { } word ? SolveHistory.Counted(word.Length, "turn") : "no turns", tip ??= Tip(macro, orbits)));
            }
        }
        Rows = rail.Select(orbit => (Head: OrbitAtlas.Name(orbit), Orbit: (int?)orbit)).Concat(new[] { CentresHead, StillHead, PendingHead, UnknownHead }.Select(head => (Head: head, Orbit: (int?)null)))
            .Where(row => rows.ContainsKey(row.Head)).Select(row => new ShelfRow(row.Head, row.Orbit, rows[row.Head])).ToArray();
        Parts = Enum.GetValues<ShelfKind>().Where(further.ContainsKey).Select(kind => new ShelfPart(kind, Heads[kind], further[kind].Things.Where(thing => Has(thing.Name)).ToArray(), further[kind].Why))
            .Where(part => part.Things.Count > 0 || part.Why != null).ToArray();
        // The chosen macro stays chosen: in its row, or in another one once its effect is known. A filter that hides it leaves it chosen.
        if (chosen is { } at && At == null && Tiles.FirstOrDefault(tile => tile.Macro.Record == at.Record) is { } other) chosen = (other.Row, at.Record);
        Safe.Raise(Changed);
    }

    private IReadOnlyList<int>? Known(SolveMacro macro)
    {
        var key = (macro.Record, macro.Version, macro.Pending ? null : macro.Effect);
        return moved.TryGetValue(key, out IReadOnlyList<int>? known) ? known : moved[key] = Orbits(macro);
    }

    private static string Others(IReadOnlyList<string> keys, string own)
    {
        string[] others = keys.Where(key => key != own).ToArray();
        return others.Length == 0 ? "" : "also " + string.Join(", ", others.Take(Named)) + (others.Length > Named ? $" and {SolveMacroWords.Number(others.Length - Named)} more" : "");
    }

    // The tile grows with the number of turns, and every doubling adds the same. It depends on no other macro.
    private static double Share(long turns) => Math.Min(1, Math.Log(1 + turns) / Math.Log(1 + Longest));

    // Who had a part in a macro beside the solver, to be said before its source is opened. Null: nobody. The tile's tip says it too. An
    // imported macro without sockets may have had some where it comes from: its file carries none.
    public static string? Maker(SolveMacro macro)
    {
        if (macro.Origin is not { } of) return null;
        string? import = MacroFiles.ImportLabel(of.Import), made = of.Kind == "program" ? "made by a program" : of.Program ? "a program had a part in it" : null;
        string[] parts = new[] { made, import ?? (of.Kind == "imported" ? "imported" : null), of.ReadState ? "read the state" : null, Bare(macro) ? NoSockets : null }.OfType<string>().ToArray();
        return parts.Length == 0 ? null : string.Join(" · ", parts);
    }

    // A macro from a file has no sockets until the solver gives it some: a file carries none.
    private const string NoSockets = "its file carries no sockets";
    private static bool Bare(SolveMacro macro) => macro.Origin is { } of && (MacroFiles.ImportLabel(of.Import) ?? of.Kind) is "imported" && macro.Sockets == "[]";

    private static string Tip(SolveMacro macro, IReadOnlyList<int> orbits) => string.Join("\n", new[]
    {
        macro.Name, SolveMacroWords.Detail(macro, null), orbits.Count == 0 ? SolveMacroWords.Effect(macro) : "Moves " + string.Join(", ", orbits.Select(OrbitAtlas.Name)),
        SocketForm.Of(macro) is { Count: > 0 } sockets ? "Sockets: " + string.Join(", ", sockets.Select(one => one.Words)) : Bare(macro) ? NoSockets : null, MacroTiles.Words(macro.Tile), macro.Note.Length == 0 ? null : macro.Note,
    }.OfType<string>());
}
