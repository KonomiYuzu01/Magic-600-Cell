using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// K2 (the owner, 31 December 2026, Q4.2): how the typed name of a piece or a place can go on, one part at a time: the orbit, the cell,
// the letters. They stand in the order of the numbers, which is no advice, and Left says how many more there are.
public sealed record NameChoices(IReadOnlyList<string> Names, int Left)
{
    public const int Most = 8;
    public static readonly NameChoices None = new(Array.Empty<string>(), 0);

    // works: the working orbit, which a name without its orbit is of, as the host reads it. only: whether no other orbit is meant.
    public static NameChoices Of(string typed, int? works, bool only)
    {
        string text = typed.Trim().TrimStart('@');
        if (text.StartsWith("C", StringComparison.OrdinalIgnoreCase)) { if (works is not { } own) return None; text = OrbitAtlas.Name(own) + "." + text; }
        string[] parts = text.Split('.'); bool Goes(string name) => name.StartsWith(text, StringComparison.OrdinalIgnoreCase);
        int[] orbits = Enumerable.Range(0, OrbitAtlas.Count).Where(orbit => !only || orbit == works).ToArray();
        if (parts.Length == 1) return First(orbits.Select(orbit => OrbitAtlas.Name(orbit) + ".").Where(Goes));
        int at = Array.FindIndex(orbits, orbit => OrbitAtlas.Name(orbit).Equals(parts[0], StringComparison.OrdinalIgnoreCase));
        if (at < 0 || parts.Length > 3) return None;
        IEnumerable<string> names = PlaceNames.Of(orbits[at]).Where(Goes);
        return First(parts.Length == 2 ? names.Select(name => name[..(name.LastIndexOf('.') + 1)]).Distinct() : names.Where(name => name.Length > text.Length));
    }

    private static NameChoices First(IEnumerable<string> names) { string[] all = names.ToArray(); return new(all.Take(Most).ToArray(), Math.Max(0, all.Length - Most)); }

    // What a choice adds to the name: its last part.
    public static string Part(string name) => name.TrimEnd('.')[(name.TrimEnd('.').LastIndexOf('.') + 1)..];
}
