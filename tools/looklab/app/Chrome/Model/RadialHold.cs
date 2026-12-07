using System;
using System.Collections.Generic;
using System.Globalization;

namespace Magic600.Chrome;

// ADR-D01.20: a radial menu held on the key that opened it. While the key stays down, the entry whose direction from
// the hub is nearest the pointer's is the one release runs, and the hub says so; release in the hub runs nothing. A
// short tap leaves the menu open, to be chosen by a click or a number (ADR-D01.21). An entry runs as its palette row.
public enum RadialRelease { StayOpen, Run, Nothing }

// A menu in sectors, laid out: each entry's centre from the hub, the ring's radius, and how far the entries reach from
// the hub to each side and up or down.
public sealed record RadialLayout(IReadOnlyList<(double X, double Y)> Places, double Radius, double ReachX, double ReachY);

public static class RadialHold
{
    public const double TapSeconds = .3;

    // The pointer at (dx, dy) from the hub: the entry whose direction is nearest, or -1 inside the hub's dead zone.
    public static int Pointed(double dx, double dy, IReadOnlyList<(double X, double Y)> directions, double dead)
    {
        double length = Math.Sqrt(dx * dx + dy * dy);
        if (length <= dead || directions.Count == 0) return -1;
        int best = -1; double most = double.MinValue;
        for (int i = 0; i < directions.Count; i++)
        {
            (double x, double y) = directions[i];
            double norm = Math.Sqrt(x * x + y * y);
            if (norm == 0) continue;
            double cosine = (x * dx + y * dy) / (norm * length);
            if (cosine > most) { most = cosine; best = i; }
        }
        return best;
    }

    // Entry i of n sits at this direction from the hub: the first straight up, then clockwise, the ring flattened to 0.8.
    public static (double X, double Y) Direction(int i, int n)
    {
        double angle = Math.PI * 2 * i / n;
        return (Math.Sin(angle), -Math.Cos(angle) * .8);
    }

    // ADR-D03.47, .48 (A15, A16): a menu in sectors, such as the Grip frame radial's four sectors of three. The sector
    // an entry is in and its place there, each from 0; (-1, -1) outside the menu.
    public static (int Sector, int At) Where(int i, IReadOnlyList<int> sectors)
    {
        if (i < 0) return (-1, -1);
        for (int s = 0; s < sectors.Count; i -= sectors[s++]) if (i < sectors[s]) return (s, i);
        return (-1, -1);
    }

    // The entry a path of two keys names: the sector, then the entry in it, each from 1; -1 when a key is out of range.
    public static int Entry(int first, int second, IReadOnlyList<int> sectors)
    {
        if (first < 1 || first > sectors.Count || second < 1 || second > sectors[first - 1]) return -1;
        int before = 0;
        for (int s = 0; s < first - 1; s++) before += sectors[s];
        return before + second - 1;
    }

    // The digits an entry shows: its number in a plain menu, its path's two keys in a menu in sectors.
    public static string Digits(int i, IReadOnlyList<int>? sectors)
    {
        if (sectors == null || Where(i, sectors) is not { Sector: >= 0 } at) return (i + 1).ToString(CultureInfo.InvariantCulture);
        return (at.Sector + 1).ToString(CultureInfo.InvariantCulture) + (at.At + 1).ToString(CultureInfo.InvariantCulture);
    }

    // The hub's second line after a path's first key.
    public static string PathHint(int first, IReadOnlyList<int> sectors) =>
        first.ToString(CultureInfo.InvariantCulture) + ", then 1 to " + sectors[first - 1].ToString(CultureInfo.InvariantCulture);

    // Where the entries of a menu in sectors stand, for entries of this width and height round a hub of radius `dead`.
    // Each sector is a stack of its entries, one above another, at the sector's direction from the hub: the first
    // straight up, then clockwise. The ring is the smallest, in steps of a quarter of an entry's height, at which no
    // entry meets another or the hub.
    public static RadialLayout Layout(IReadOnlyList<int> sectors, double width, double height, double dead)
    {
        double pitch = height * 1.1;
        for (double radius = dead + height; ; radius += height / 4)
        {
            var places = new List<(double X, double Y)>();
            for (int s = 0; s < sectors.Count; s++)
            {
                (double x, double y) = Direction(s, sectors.Count);
                if (Math.Abs(x) < 1e-9) x = 0;
                if (Math.Abs(y) < 1e-9) y = 0;
                for (int k = 0; k < sectors[s]; k++) places.Add((x * radius, y * radius + (k - (sectors[s] - 1) / 2.0) * pitch));
            }
            if (!Clear(places, width, height, pitch, dead) && radius < height * 64) continue;
            double reachX = width / 2, reachY = height / 2;
            foreach ((double x, double y) in places) { reachX = Math.Max(reachX, Math.Abs(x) + width / 2); reachY = Math.Max(reachY, Math.Abs(y) + height / 2); }
            return new RadialLayout(places, radius, reachX, reachY);
        }
    }

    // No entry meets the hub, and no two meet: they are a stack's pitch apart in height, or apart in width with a gap.
    private static bool Clear(IReadOnlyList<(double X, double Y)> places, double width, double height, double pitch, double dead)
    {
        for (int i = 0; i < places.Count; i++)
        {
            double nearX = Math.Max(Math.Abs(places[i].X) - width / 2, 0), nearY = Math.Max(Math.Abs(places[i].Y) - height / 2, 0);
            if (nearX * nearX + nearY * nearY < dead * dead) return false;
            for (int j = i + 1; j < places.Count; j++)
                if (Math.Abs(places[i].X - places[j].X) < width + height / 4 && Math.Abs(places[i].Y - places[j].Y) < pitch - 1e-9) return false;
        }
        return true;
    }

    // The pointer at (dx, dy) from the hub, in a menu in sectors: the entry whose place is nearest, or -1 inside the
    // hub's dead zone. Stacked entries share a direction, so the nearest place decides and not the nearest direction.
    public static int Nearest(double dx, double dy, IReadOnlyList<(double X, double Y)> places, double dead)
    {
        if (Math.Sqrt(dx * dx + dy * dy) <= dead) return -1;
        int best = -1; double least = double.MaxValue;
        for (int i = 0; i < places.Count; i++)
        {
            double x = places[i].X - dx, y = places[i].Y - dy, far = x * x + y * y;
            if (far < least) { least = far; best = i; }
        }
        return best;
    }

    public static RadialRelease Release(double heldSeconds, int pointed) =>
        heldSeconds < TapSeconds ? RadialRelease.StayOpen : pointed >= 0 ? RadialRelease.Run : RadialRelease.Nothing;

    // The hub's second line while the key is held.
    public static string Hint(string? entry, string? unavailable) =>
        entry == null ? "Release here: nothing runs" : "Release runs " + entry + (unavailable == null ? "" : " (unavailable: " + unavailable + ")");

    // The status line after a release in the hub.
    public static string Let(string menu) => menu + ": released in the middle, nothing ran";
}
