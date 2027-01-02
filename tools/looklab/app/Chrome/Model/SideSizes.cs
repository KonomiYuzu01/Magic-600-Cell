using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

/// <summary>The owner's answer Q2.1 of 31 December 2026: the widths that a person dragged the side panels to and the panels that a
/// person pinned, for each workspace and panel. No stored layout has them; the program's own settings keep them over a restart.</summary>
public sealed class SideSizes
{
    public const string WidthPath = "panel_width/", PinPath = "panel_pin/", SeatPath = "seat_size/";
    public static readonly IReadOnlyList<string> Paths = Array.AsReadOnly(new[] { WidthPath, PinPath, SeatPath });
    public const int Widest = 10_000;
    private readonly SortedDictionary<string, int> widths = new(StringComparer.Ordinal);
    private readonly SortedDictionary<string, bool> pins = new(StringComparer.Ordinal);
    // The shares of a style's plan that a person dragged: for each room, style and Jumble state, by the node of the plan.
    private readonly SortedDictionary<string, int> seats = new(StringComparer.Ordinal);
    public event Action? Changed;

    // One name of the settings file: a workspace's own name can hold any character.
    private static string Key(string workspace, string panel) => Uri.EscapeDataString(workspace) + ":" + Uri.EscapeDataString(panel);

    public int Width(string workspace, string panel) => widths.GetValueOrDefault(Key(workspace, panel));
    public bool Pinned(string workspace, string panel) => pins.GetValueOrDefault(Key(workspace, panel));
    public void Drag(string workspace, string panel, int width) { string key = Key(workspace, panel); if (widths.GetValueOrDefault(key) == width) return; widths[key] = Math.Clamp(width, 1, Widest); Safe.Raise(Changed); }
    public void Pin(string workspace, string panel, bool on) { if (Pinned(workspace, panel) == on) return; pins[Key(workspace, panel)] = on; Safe.Raise(Changed); }

    private static string Key(SeatsAt at, string node) => Key(at.Room, $"{at.Style}{(at.Jumble ? "+" : "")}:{node}");
    public int Seat(SeatsAt at, string node) => seats.GetValueOrDefault(Key(at, node));
    public void Drag(SeatsAt at, IReadOnlyList<(string Node, int Share)> to)
    {
        bool other = false; foreach (var (node, share) in to) { string key = Key(at, node); int now = Math.Clamp(share, 1, Widest); other |= seats.GetValueOrDefault(key) != now; seats[key] = now; }
        if (other) Safe.Raise(Changed);
    }

    /// <summary>Whether a person dragged or pinned a side panel there, so that there is something to reset.</summary>
    public bool Has(string workspace) { string of = Key(workspace, ""); return widths.Keys.Concat(seats.Keys).Concat(pins.Where(one => one.Value).Select(one => one.Key)).Any(key => key.StartsWith(of, StringComparison.Ordinal)); }

    /// <summary>A workspace that is reset has its panels as the program gives them.</summary>
    public void Forget(string workspace)
    {
        string of = Key(workspace, ""); string[] wide = widths.Keys.Where(key => key.StartsWith(of, StringComparison.Ordinal)).ToArray(), kept = pins.Keys.Where(key => key.StartsWith(of, StringComparison.Ordinal)).ToArray(), dragged = seats.Keys.Where(key => key.StartsWith(of, StringComparison.Ordinal)).ToArray();
        foreach (string key in wide) widths.Remove(key);
        foreach (string key in kept) pins.Remove(key);
        foreach (string key in dragged) seats.Remove(key);
        if (wide.Length + kept.Length + dragged.Length > 0) Safe.Raise(Changed);
    }

    /// <summary>What the settings file has of it: the place in the file and the value there.</summary>
    public IEnumerable<(string Path, string Json)> Kept() => widths.Select(one => (WidthPath + one.Key, one.Value.ToString(System.Globalization.CultureInfo.InvariantCulture)))
        .Concat(pins.Select(one => (PinPath + one.Key, one.Value ? "true" : "false"))).Concat(seats.Select(one => (SeatPath + one.Key, one.Value.ToString(System.Globalization.CultureInfo.InvariantCulture))));
    public void Lay(string path, int width) { if (path.StartsWith(SeatPath, StringComparison.Ordinal)) seats[path[SeatPath.Length..]] = width; else widths[path[WidthPath.Length..]] = width; }
    public void Lay(string path, bool pinned) => pins[path[PinPath.Length..]] = pinned;
}
