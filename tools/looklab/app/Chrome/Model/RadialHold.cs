using System;
using System.Collections.Generic;
using System.Globalization;

namespace Magic600.Chrome;

// ADR-D01.20: a radial menu held on the key that opened it. While the key stays down, the entry whose direction from
// the hub is nearest the pointer's is the one release runs, and the hub says so; release in the hub runs nothing. A
// short tap leaves the menu open, to be chosen by a click or a number (ADR-D01.21). An entry runs as its palette row.
public enum RadialRelease { StayOpen, Run, Nothing }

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

    // ADR-D03.47 (A15): a menu in sectors, such as the Grip frame radial's four sectors of three. Each sector is a
    // stack of its entries at the sector's direction from the hub: the first straight up, then clockwise. X and Y are
    // the stack's direction, in the ring's radius; Rows is the entry's row in its stack, counted from the middle.
    public static (double X, double Y, double Rows) Stack(int i, int n, int sector)
    {
        (double x, double y) = Direction(i / sector, n / sector);
        return (Math.Abs(x) < 1e-9 ? 0 : x, Math.Abs(y) < 1e-9 ? 0 : y, i % sector - (sector - 1) / 2.0);
    }

    // The entry a path of two keys names in a menu in sectors: the sector, then the entry in it, each from 1; -1 when
    // a key is out of range or the menu has no sectors.
    public static int Entry(int first, int second, int n, int sector) =>
        sector > 0 && n % sector == 0 && first >= 1 && first <= n / sector && second >= 1 && second <= sector ? (first - 1) * sector + second - 1 : -1;

    // The digits an entry shows: its number in a plain menu, its path's two keys in a menu in sectors.
    public static string Digits(int i, int sector) => sector > 0
        ? (i / sector + 1).ToString(CultureInfo.InvariantCulture) + (i % sector + 1).ToString(CultureInfo.InvariantCulture)
        : (i + 1).ToString(CultureInfo.InvariantCulture);

    // The hub's second line after a path's first key.
    public static string PathHint(int first, int sector) =>
        first.ToString(CultureInfo.InvariantCulture) + ", then 1 to " + sector.ToString(CultureInfo.InvariantCulture);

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
