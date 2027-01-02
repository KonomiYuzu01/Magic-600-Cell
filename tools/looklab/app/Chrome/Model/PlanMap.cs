using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// The round of the ADR changes, P4 (ADR-D01.64, revision 7): what the part `map` says, from the rail's counts and the solver's own plan. It
// puts nothing in an order, names no first one and compares no two orbits: a tile says what is so of its own orbit, and where it stands is the
// solver's word or the rail's order. This file draws nothing.

public static class PlanWords
{
    public const string JumbleLeft = "not known with Jumble on", Aside = "aside", NotChecked = "not checked", Missing = "missing", NoOrder = "No order yet",
        DropHere = "Drag an orbit here, or press Enter on it", WorkHere = "Work here", MapTitle = "Orbit map", OneMissing = "not chosen";

    // The names under which the finder has the two rows of the plan in the window: without an argument each shows its part.
    public const string RowWords = """
        {"labels": {"solve.plan.set": "Orbit map", "solve.plan.take": "Orbit done"},
         "help": {"solve.plan.set": "Your own order of the orbits, with your notes, tools and buffers", "solve.plan.take": "What your plan says for the next orbit. It comes after a finished orbit"}}
        """;

    public static string Number(long n) => n.ToString("N0", CultureInfo.InvariantCulture);
    public static string Left(int left) => left == 0 ? "finished" : Number(left) + " left";

    // The time that the solver worked there, pauses left out as the host leaves them out. It is no rate and no rank.
    public static string Time(long seconds)
    {
        long hours = seconds / 3600, minutes = seconds % 3600 / 60;
        return hours == 0 && minutes == 0 ? "under 1 min" : hours == 0 ? $"{minutes} min" : minutes == 0 ? $"{Number(hours)} h" : $"{Number(hours)} h {minutes} min";
    }

    public static string FirstLine(string note) => note.Split('\n', 2)[0].Trim();

    // The name of a tool, and what is to be said of it: a version that is gone is named, and nothing takes its place.
    public static (string Name, string? Note, bool Gone) Of(PlanTool tool) => (tool.Name, tool.Missing switch { true => Missing, null when tool.Module != null => NotChecked, _ => null }, tool.Missing == true);
    public static string Words(PlanTool tool) => Of(tool) is var (name, note, _) && note != null ? $"{name} · {note}" : tool.Name;
    public static string Words(PlanBuffers buffers) => $"{Side(buffers.A)}, {Side(buffers.B)}";
    private static string Side(int? place) => place is { } at ? PlaceNames.Place(at) : OneMissing;

    public static string? Lock(OrbitLock? held) => held switch { OrbitLock.Whole => "locked", OrbitLock.Partial => "part locked", _ => null };
}

// One tile as it is drawn. Number: its place in the solver's order, or null where it has none. Left is null where it is not known, and Says is
// then the reason. Lock and Time are null where they are not known.
public sealed record MapTile(int Orbit, int? Number, bool Works, int? Left, int Pieces, string Says, OrbitLock? Lock, string? Note, string? Time, bool Aside)
{
    public string Name => OrbitAtlas.Name(Orbit);
    public bool Finished => Left == 0;
    public double Share => Left is { } left ? (double)left / Pieces : 0;
}

public sealed class PlanMap(IRailSource source, Func<IReadOnlyList<RailCell>> cells, OrbitPlan? plan)
{
    public IRailSource Source => source;
    public OrbitPlan? Plan => plan;
    // Whether the solver's order can be changed here. The sample has none, and a plan that was not read yet is not written over.
    public bool Orders => plan?.Shown != null;

    // The placed ones in the solver's order with their numbers, and apart from them the others in the rail's.
    public (IReadOnlyList<MapTile> Placed, IReadOnlyList<MapTile> Others) Tiles()
    {
        Dictionary<int, RailCell> by = cells().ToDictionary(cell => cell.Orbit);
        var (placed, others) = SolverOrder.Groups(plan?.Order ?? [], cells().Select(cell => cell.Orbit).ToArray());
        return (placed.Select(one => Tile(by[one.Orbit], one.Number)).ToArray(), others.Select(orbit => Tile(by[orbit], null)).ToArray());
    }

    public MapTile Tile(int orbit)
    {
        int at = Enumerable.Range(0, plan?.Order.Count ?? 0).FirstOrDefault(i => plan!.Order[i] == orbit, -1);
        return Tile(cells().Single(cell => cell.Orbit == orbit), at < 0 ? null : at + 1);
    }

    private MapTile Tile(RailCell cell, int? number)
    {
        int pieces = source.Atlas.Orbits[cell.Orbit].Pieces; PlanTile? own = plan?.Tile(cell.Orbit);
        // Either reading has the host's own count as of now. What is of the state before the last change is not known yet.
        int? left = source.Off ? null : own?.Left ?? (source.Earlier ? null : OrbitMap.Left(cell, pieces));
        string says = source.Off ? PlanWords.JumbleLeft : left is { } count ? PlanWords.Left(count) : source.Earlier || plan != null && !plan.Now ? OrbitPlan.NotYet : source.Note is { } ? "" : OrbitMap.NotKnown;
        OrbitLock? held = own?.Lock ?? (source.Earlier ? null : cell.Lock);
        return new MapTile(cell.Orbit, number, cell.Working, left, pieces, says, held, own?.Note is { Length: > 0 } note ? PlanWords.FirstLine(note) : null, own?.Seconds is > 0 and var seconds ? PlanWords.Time(seconds) : null, own?.Aside == true);
    }

    // The line over the map: why there is nothing to read, or how many are finished. That is a count of the whole, and no mark of a tile.
    public string Head
    {
        get
        {
            if (source.Off) return PlanWords.JumbleLeft;
            if (source.Note is { } note && !source.Earlier) return note;
            MapTile[] all = Tiles() is var (placed, others) ? [.. placed, .. others] : []; int unknown = all.Count(tile => tile.Left == null);
            return $"{all.Count(tile => tile.Finished)} of {OrbitAtlas.Count} finished" + (unknown > 0 ? $", {unknown} {(source.Earlier ? OrbitPlan.NotYet : OrbitMap.NotKnown)}" : "") + (source.Sample != null ? " · " + SolvingDemo.Mark : "");
        }
    }

    // All that the tile has no room for, in words.
    public string Tip(MapTile tile, bool onLock)
    {
        string name = tile.Name; PlanTile? own = plan?.Tile(tile.Orbit);
        if (onLock) return tile.Lock switch { OrbitLock.Whole => $"Press: unlock {name}", OrbitLock.Partial => "Press: the locks that hold a part of it", _ => $"Press: lock {name}" };
        var lines = new List<string> { name + (tile.Says.Length > 0 ? " · " + tile.Says : "") + (tile.Left is > 0 ? " of " + PlanWords.Number(tile.Pieces) : "") + (PlanWords.Lock(tile.Lock) is { } held ? " · " + held : "") + (tile.Aside ? " · " + PlanWords.Aside : "") };
        if (own?.Note is { Length: > 0 } note) lines.Add(note);
        if (own?.Tool is { } tool) lines.Add("Tool: " + PlanWords.Words(tool));
        if (own?.Buffers is { } buffers) lines.Add("Buffers: " + PlanWords.Words(buffers));
        if (tile.Time is { } time) lines.Add("Time here: " + time);
        lines.Add(source.Sample != null ? "Press: work here" : "Press: its page");
        return string.Join("\n", lines);
    }
}

// Where the tiles stand in the width that there is: a heading over each of the two groups, and the tiles of a group side by side, as many as fit.
// Every tile has the same form and size, whatever it says.
public sealed record MapPlaces(IReadOnlyList<(int Orbit, PaneRect At)> Tiles, int HeadPlaced, int HeadOthers, PaneRect Placed, PaneRect Others, int Columns, int High)
{
    public static MapPlaces Of(IReadOnlyList<int> placed, IReadOnlyList<int> others, int width, int least, int high, int head, int gap)
    {
        int columns = Math.Clamp((width + gap) / Math.Max(1, least + gap), 1, 7), wide = Math.Max(1, (width - (columns - 1) * gap) / columns); var tiles = new List<(int, PaneRect)>();
        int Group(IReadOnlyList<int> orbits, int top)
        {
            for (int i = 0; i < orbits.Count; i++) tiles.Add((orbits[i], new PaneRect(i % columns * (wide + gap), top + i / columns * (high + gap), wide, high)));
            // An empty group keeps a row, where a tile can be let go.
            return top + Math.Max(1, (orbits.Count + columns - 1) / columns) * (high + gap);
        }
        int first = head, end = Group(placed, first), second = end + gap + head, last = Group(others, second);
        return new MapPlaces(tiles, 0, end + gap, new PaneRect(0, 0, width, end), new PaneRect(0, end, width, last - end), columns, last);
    }

    public int? At(int x, int y) => Tiles.Where(tile => tile.At.X <= x && x < tile.At.Right && tile.At.Y <= y && y < tile.At.Bottom).Select(tile => (int?)tile.Orbit).FirstOrDefault();

    // What a tile that is let go here comes to: a gap of the solver's order, or null: it has no place any more.
    public int? Gap(int x, int y, IReadOnlyList<int> placed)
    {
        if (y >= Others.Y) return null;
        for (int i = 0; i < placed.Count; i++)
        {
            PaneRect at = Tiles[i].At;
            if (y >= at.Bottom) continue;
            if (Columns == 1 ? y < at.Y + at.Height / 2 : y < at.Y || x < at.X + at.Width / 2) return i;
        }
        return placed.Count;
    }

    // The tile that an arrow leads to from this one: along the row, and up and down to the nearest one in the next row.
    public int? Step(int orbit, string key)
    {
        int at = Enumerable.Range(0, Tiles.Count).FirstOrDefault(i => Tiles[i].Orbit == orbit, -1);
        if (at < 0 || Tiles.Count == 0) return Tiles.Count > 0 ? Tiles[0].Orbit : null;
        if (key is "Left" or "Right") return Tiles[Math.Clamp(at + (key == "Left" ? -1 : 1), 0, Tiles.Count - 1)].Orbit;
        if (key is "Home" or "End") return Tiles[key == "Home" ? 0 : ^1].Orbit;
        PaneRect from = Tiles[at].At; var rows = Tiles.Where(tile => key == "Up" ? tile.At.Y < from.Y : tile.At.Y > from.Y).ToArray();
        if (rows.Length == 0) return orbit;
        int row = key == "Up" ? rows.Max(tile => tile.At.Y) : rows.Min(tile => tile.At.Y);
        return rows.Where(tile => tile.At.Y == row).MinBy(tile => Math.Abs(tile.At.X - from.X)).Orbit;
    }
}

public static class MapFirst
{
    // Whether a solve opens with the map before the puzzle (ADR-D01.88): where the host says that an orbit is finished, and never with Jumble on,
    // in a practice copy or where the count is not known.
    public static bool Opens(int? finished, bool jumble, bool practice) => !jumble && !practice && finished is > 0;
}
