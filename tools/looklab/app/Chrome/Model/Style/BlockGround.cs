using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Where the wells of the views lie in a window that is one block (GRAPHITE.3, `window`): views that touch stand in one well, as long as no other
// seat stands in it. A well is the box of its openings; its rim lies round it on the ground, and nothing of it is over an opening.
public static class BlockGround
{
    public static IReadOnlyList<PaneRect> Wells(Places places)
    {
        var wells = places.Views.Where(view => !view.At.IsEmpty).Select(view => view.At).ToList(); int near = (int)Math.Ceiling(PlanSet.Gap * places.Text) + 1;
        PaneRect[] others = places.All.Where(one => !places.Views.Contains(one) && one.Seat.Id != Seats.Band).Select(one => one.At).ToArray();
        for (int i = 0; i < wells.Count; i++)
            for (int j = wells.Count - 1; j > i; j--)
            {
                PaneRect a = wells[i], b = wells[j], both = Both(a, b); bool side = Math.Abs(a.Y - b.Y) <= near && Math.Abs(a.Bottom - b.Bottom) <= near || Math.Abs(a.X - b.X) <= near && Math.Abs(a.Right - b.Right) <= near;
                if (!side || !Grown(a, near).Overlaps(b) || others.Any(both.Overlaps)) continue;
                wells[i] = both; wells.RemoveAt(j); j = wells.Count;
            }
        return wells;
    }

    private static PaneRect Grown(PaneRect of, int by) => new(of.X - by, of.Y - by, of.Width + 2 * by, of.Height + 2 * by);
    private static PaneRect Both(PaneRect a, PaneRect b) { int x = Math.Min(a.X, b.X), y = Math.Min(a.Y, b.Y); return new(x, y, Math.Max(a.Right, b.Right) - x, Math.Max(a.Bottom, b.Bottom) - y); }
}
