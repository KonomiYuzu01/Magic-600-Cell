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
}
