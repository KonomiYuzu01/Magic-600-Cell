using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 B6 (D03-T-06, part; R4 section 6 item 2): the truth round trip on model text. The rail's cells and the strip's
// cells of a state are written as text, one tab-separated line per cell, and read back to the same cells. The pixel
// reading of a drawn frame, the comparison with the kernel's residuals, the latency and the anchored arrows are K2's.
public static class TruthText
{
    private const string Rail = "rail", Strip = "strip";
    // ADR-D03 B7: a strip cell's seventh field is its reading (the Residual's sentence), empty where the cell has none.
    private const int RailFields = 11, StripFields = 7;

    public static string Write(SolvingState state, bool byId)
    {
        var lines = new List<string>();
        foreach (RailCell c in OrbitRailModel.Cells(state, byId))
            lines.Add(Line(Rail, c.Orbit.ToString(CultureInfo.InvariantCulture), c.Id, c.Group, c.Level?.ToString("R", CultureInfo.InvariantCulture) ?? "",
                Flag(c.Solved), c.Lock.ToString(), Flag(c.Working), Flag(c.Next), c.Status, c.Protection.ToString()));
        foreach (StripCell c in state.Cells()) lines.Add(Line(Strip, c.Slot, c.Word, c.Value, c.Detail, c.State, c.Reading ?? ""));
        return string.Join("\n", lines);
    }

    // The cells the text holds, in its order; a line that is not a whole rail or strip cell is refused.
    public static (IReadOnlyList<RailCell> Rail, IReadOnlyList<StripCell> Strip) Read(string text)
    {
        var rail = new List<RailCell>(); var strip = new List<StripCell>();
        foreach (string line in text.Split('\n'))
        {
            string[] f = line.Split('\t');
            if (f[0] == Rail && f.Length == RailFields)
                rail.Add(new RailCell(Int(f[1]), f[2], f[3], f[4].Length == 0 ? null : double.Parse(f[4], NumberStyles.Float, CultureInfo.InvariantCulture),
                    Bool(f[5]), Named<OrbitLock>(f[6]), Bool(f[7]), Bool(f[8]), f[9], Named<ProtectionKinds>(f[10])));
            else if (f[0] == Strip && f.Length == StripFields) strip.Add(new StripCell(f[1], f[2], f[3], f[4], f[5]) { Reading = f[6].Length == 0 ? null : f[6] });
            else throw J.Error("truth", "not a rail or strip cell: " + line);
        }
        return (rail, strip);
    }

    private static string Line(params string[] fields)
    {
        if (fields.Any(f => f.Contains('\t') || f.Contains('\n'))) throw J.Error("truth", "a cell's words hold a tab or a line break");
        return string.Join("\t", fields);
    }

    private static string Flag(bool on) => on ? "1" : "0";
    private static bool Bool(string f) => f switch { "1" => true, "0" => false, _ => throw J.Error("truth", "not a flag: " + f) };
    private static T Named<T>(string f) where T : struct, Enum => Enum.TryParse(f, false, out T v) ? v : throw J.Error("truth", "not a " + typeof(T).Name + ": " + f);
    private static int Int(string f) => int.TryParse(f, NumberStyles.None, CultureInfo.InvariantCulture, out int n) ? n : throw J.Error("truth", "not an orbit: " + f);
}
