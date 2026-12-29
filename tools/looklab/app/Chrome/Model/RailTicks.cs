using System;

namespace Magic600.Chrome;

// ADR-D03 D17 (ADR-D03.31, .63): the orbit rail's tick arm, which exists for the glance test's comparison only. With
// the arm on, a tick stands at the boundary before every fifth cell of the rail, in the rail's draw order: before the
// cells at 5, 10 and so on. The rail's default is no ticks.
public static class RailTicks
{
    public const int Every = 5;
    public static bool Before(int index) => index > 0 && index % Every == 0;

    /// <summary>Whether a cell's name is written where a name is <paramref name="width"/> wide and a cell only
    /// <paramref name="step"/>: every name, or as many as stand whole, for a name that is cut is another orbit's. The working
    /// cell's always stands, and those that it would touch give way.</summary>
    public static bool Named(int index, int? working, float width, float step)
    {
        int every = Math.Max(1, (int)Math.Ceiling((width + 2) / Math.Max(1, step)));
        return index == working || index % every == 0 && (working is not { } w || Math.Abs(index - w) >= every);
    }

    /// <summary>Where a cell's name begins: over the middle of its cell, and inside the rail.</summary>
    public static float From(int index, float width, float step, float rail) => Math.Clamp(index * step + step / 2 - width / 2, 0, Math.Max(0, rail - width));

    /// <summary>The cell under <paramref name="x"/>, or null. In the row of the names, a name that is wider than its cell is its own
    /// cell's over the neighbours too: what is pressed is what is read there. Of two that touch, the later one is drawn on top.</summary>
    public static int? At(float x, bool names, int count, int? working, float width, float rail)
    {
        float step = rail / OrbitAtlas.Count;
        for (int i = count - 1; names && i >= 0; i--) if (Named(i, working, width, step) && From(i, width, step, rail) is var from && x >= from && x < from + width) return i;
        int at = (int)(x / Math.Max(1, step));
        return x >= 0 && at < count ? at : null;
    }
}
