using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;

namespace Magic600.Chrome;

// A set: all bodies of a window or a part that are lit together, each an outline with a depth, as graphite-bold has them
// (docs/progress/1.0/k2-style-format.md, row GB1). Without Godot: the bodies become corners, the lamps places, and the work of lighting a
// plan that is cut into frames. The half on the card is Ui/Style/Materials/LightBaker.cs, whose head says how a part uses it.
//
// Places are pixels of the set, depths too: 0 is the plate that all stands on, above it is towards the eye. An outline is given where it is
// seen, at the depth of its face; its sides are only what the one eye sees of them. So a body never moves when its depth changes.

public enum LitKind { Plain, Marked, Fins, Ceramic, Glows, GlowsCold }

// What a body is made of: its colour as light (not ink), metal and roughness from 0 to 1, how deep a brush went over it.
public sealed record LitStuff(string Name, double R, double G, double B, double Metal, double Rough, double Brush = 0, LitKind Kind = LitKind.Plain, double Glow = 0)
{
    // Its plain colour, for a computer that cannot light it.
    public Rgb Flat { get { double at(double light) => Math.Min(1, Math.Pow(light, 1 / 2.2) * (Metal > .4 ? .8 : 1)); return new Rgb(at(R), at(G), at(B)); } }

    public static readonly IReadOnlyList<LitStuff> Bold = new LitStuff[]
    {
        new("floor", .032, .034, .038, .7, .30, .010), new("deck", .105, .109, .117, .72, .36, .010), new("blank", .115, .119, .128, .9, .17, 0, LitKind.Marked), new("fins", .66, .67, .685, .62, .26, 0, LitKind.Fins),
        new("ceramic", .62, .62, .615, 0, .22, 0, LitKind.Ceramic), new("stone", .265, .268, .272, 0, .26, 0, LitKind.Ceramic), new("tile", .315, .318, .322, 0, .20, 0, LitKind.Ceramic),
        new("steel", .70, .71, .725, 1, .16, .02), new("satin", .56, .565, .575, .5, .36, .012), new("graphite", .070, .074, .080, .7, .30, .012), new("dark", .034, .036, .040, .5, .34), new("page", .020, .0212, .0245, .05, .62),
        new("hollow", .004, .0045, .005, 0, .8), new("mid", .21, .216, .23, .7, .32, .012), new("hot", 1, .60, .17, .8, .30, 0, LitKind.Fins), new("strata", .12, .125, .135, .8, .24, .02),
        new("tabA", .075, .078, .086, .5, .42, .010), new("tabB", .048, .050, .056, .5, .42, .010), new("tread", .19, .196, .208, .75, .30, .008), new("red", .80, .105, .07, .25, .34, 0, LitKind.Ceramic),
        new("leaf", .050, .053, .059, .42, .42, .008), new("hov", .080, .085, .096, .12, .54, .006), new("row", .066, .070, .079, .12, .52, .006), new("lift", .066, .070, .078, .4, .40, .006),
    };
}

// A point of a closed outline, clockwise on the screen, and the way out of it there: two edges that meet share one, longer the sharper they meet.
public readonly record struct LitPoint(double X, double Y, double OutX, double OutY);

public static class LitOutline
{
    public static LitPoint[] Of(params (double X, double Y)[] points)
    {
        int n = points.Length; if (n < 3) throw new ArgumentException("an outline has three points or more"); var outline = new LitPoint[n];
        for (int i = 0; i < n; i++)
        {
            var (ax, ay) = points[(i + n - 1) % n]; var (px, py) = points[i]; var (bx, by) = points[(i + 1) % n];
            var (ex, ey) = Unit(px - ax, py - ay); var (fx, fy) = Unit(bx - px, by - py); double x = ey + fy, y = -ex - fx, both = x * x + y * y, k = both > 0 ? 2 / both : 2; outline[i] = new LitPoint(px, py, x * k, y * k);
        }
        return outline;
    }

    // A box whose corners are cut at 45 degrees, from the top left, clockwise. A corner of 0 is square.
    public static LitPoint[] Cut(double x, double y, double width, double height, double a, double b, double c, double d)
    {
        double right = x + width, foot = y + height; var points = new List<(double, double)> { (x + a, y), (right - b, y) };
        if (b > 0) points.Add((right, y + b));
        points.Add((right, foot - c)); if (c > 0) points.Add((right - c, foot));
        points.Add((x + d, foot)); if (d > 0) points.Add((x, foot - d));
        if (a > 0) points.Add((x, y + a)); return Of(points.ToArray());
    }
    public static LitPoint[] Cut(double x, double y, double width, double height, double corner) => Cut(x, y, width, height, corner, corner, corner, corner);

    // Eight even sides; radius: from the middle to a side.
    public static LitPoint[] Octagon(double x, double y, double radius)
    {
        double k = radius * Math.Tan(Math.PI / 8), r = radius;
        return Of((x + k, y - r), (x + r, y - k), (x + r, y + k), (x + k, y + r), (x - k, y + r), (x - r, y + k), (x - r, y - k), (x - k, y - r));
    }

    public static LitPoint[] Circle(double x, double y, double radius, int points = 96) => Enumerable.Range(0, points).Select(i => { var (sin, cos) = Math.SinCos(Math.Tau * i / points); return new LitPoint(x + radius * cos, y + radius * sin, cos, sin); }).ToArray();

    internal static (double X, double Y) Unit(double x, double y) { double long_ = Math.Sqrt(x * x + y * y); return long_ > 0 ? (x / long_, y / long_) : (x, y); }
}

// How a plate is made. Bevel: the width of its front edge, one facet, or round when Soft. Smooth: its side is a curve and not a row of faces.
// Dome: its face rises so much towards the middle. Turned: it was turned on a lathe round this point. Along: the brush follows the hole.
public sealed record LitPlate
{
    public static readonly LitPlate Plain = new();
    public double Bevel { get; init; } = 1;
    public bool Soft { get; init; }
    public bool Smooth { get; init; }
    public double Dome { get; init; }
    public (double X, double Y)? Turned { get; init; }
    public bool Down { get; init; }
    public bool Along { get; init; }
    public LitPoint[]? Hole { get; init; }
}

// Which way a part is laid down: to the right, to the left, down, up, or outwards from a point.
public enum LitWay { Right, Left, Down, Up, Out }

// A part of a set that comes, goes or glows on its own. Its bodies are lit as if it were there, with the shadow that it throws; how far it is
// laid down is a number of LitState. Front: how soft the edge of what has come is, as a share of its way. Long: that way, in pixels.
public sealed record LitPart(string Name, int Id, int Layer, double X, double Y, double Width, double Height, LitWay Way, double Front, double Long, Func<double, double, double> Order);

// A lamp as thin as a line, and one that is a point; depth in pixels like all others.
public readonly record struct LitStrip(double X0, double Y0, double X1, double Y1, double Depth, double Strength);
public readonly record struct LitGuide(double X, double Y, double Depth, double Strength);

// The lamps of a set beside the one large lamp at the upper left and the sky, which all sets share. Pool and Rule are in units of light
// (1200 to the width): where the large lamp is brightest and how wide; and the two places straight under the lamp of the ruled lines, above
// and below Split. Hit: where the light of the exposure stands.
public sealed record LitLamps
{
    public (double X, double Y, double Wide, double High) Pool { get; init; } = (400, 215, 560, 400);
    public (double X, double Y, double X2, double Y2)? Rule { get; init; }
    public double Split { get; init; } = 1e9;
    public IReadOnlyList<LitStrip> Strips { get; init; } = Array.Empty<LitStrip>();
    public IReadOnlyList<LitGuide> Guides { get; init; } = Array.Empty<LitGuide>();
    public (double X, double Y, double Depth)? Hit { get; init; }
}

// Where nothing of the set is drawn, so that what lies below the window shows: eight even sides, or a circle.
public readonly record struct LitOpening(double X, double Y, double Radius, bool Round);

// A body as its plain outline: what stands until the set is lit, and for good where there is no card. Lowest first.
public sealed record LitFlat(double Depth, int Stuff, int Layer, int Part, LitPoint[] Outline, LitPoint[]? Hole, double Line);

// All plain outlines of what stands still, or of one part, as triangles: one thing to draw, however many bodies there are.
public sealed record LitPlain(int Part, (float X, float Y)[] Corners, byte[] Stuffs, int[] Triangles);

// A corner as the card reads it, 32 bytes.
[StructLayout(LayoutKind.Sequential, Pack = 1)]
public readonly struct LitCorner
{
    public const int Bytes = 32;
    // Pitches up to this many units of light; and the one of a body without a rule.
    public const double MostPitch = 64, NoPitch = 1e-3;
    public readonly float X, Y, Z; public readonly short UpX, UpY, BrushX, BrushY; public readonly float Across; public readonly ushort Pitch, Order; public readonly byte Stuff, Part, Layer, Spare;
    public LitCorner((double X, double Y, double Z) at, (double X, double Y, double Z) up, (double X, double Y, double Z) brush, double across, double pitch, double order, int stuff, int part, int layer)
    {
        X = (float)at.X; Y = (float)at.Y; Z = (float)at.Z; (UpX, UpY) = Fold(up); (BrushX, BrushY) = Fold(brush); Across = (float)across; Pitch = Part16(pitch / MostPitch); Order = Part16(order); Stuff = (byte)stuff; Part = (byte)part; Layer = (byte)layer; Spare = 0;
    }
    private static ushort Part16(double share) => (ushort)Math.Round(Math.Clamp(share, 0, 1) * 65535);
    // A direction as two numbers: the eight faces of an octahedron laid flat.
    private static (short, short) Fold((double X, double Y, double Z) a)
    {
        double sum = Math.Abs(a.X) + Math.Abs(a.Y) + Math.Abs(a.Z); if (sum <= 0) return (0, 0); double x = a.X / sum, y = a.Y / sum;
        if (a.Z < 0) (x, y) = ((1 - Math.Abs(y)) * (x < 0 ? -1 : 1), (1 - Math.Abs(x)) * (y < 0 ? -1 : 1));
        return ((short)Math.Round(x * 32767), (short)Math.Round(y * 32767));
    }
    public static (double X, double Y, double Z) Unfold(short a, short b)
    {
        double x = a / 32767.0, y = b / 32767.0, z = 1 - Math.Abs(x) - Math.Abs(y); if (z < 0) (x, y) = ((1 - Math.Abs(y)) * (x < 0 ? -1 : 1), (1 - Math.Abs(x)) * (y < 0 ? -1 : 1));
        double long_ = Math.Sqrt(x * x + y * y + z * z); return (x / long_, y / long_, z / long_);
    }
}

// The bodies of one set. It is built once, on any thread, and then only read.
public sealed class LitSet
{
    // The one eye, in units of light: above the upper edge, left of the middle.
    public static readonly (double X, double Y, double Z) Eye = (600, -620, 2100);
    public const double Wide = 1200, Near = 1700, Far = 2500;
    public const int MostParts = 40, MostLayers = 2, MostStuffs = 32, MostStrips = 4, MostGuides = 8, MostOpenings = 6;

    private readonly List<LitCorner>[] corners = { new(), new(), new() }; private readonly Dictionary<string, int> names = new(StringComparer.Ordinal); private readonly List<LitPart> parts = new(); private readonly List<LitFlat> flats = new(); private readonly List<LitOpening> openings = new();
    private readonly double eyeX, eyeY, eyeZ; private int stuff; private LitPart? part; private string? digest;

    public LitSet(double width, double height, LitLamps? lamps = null, IReadOnlyList<LitStuff>? stuffs = null)
    {
        if (!(width >= 1 && height >= 1 && width <= BakeWish.Most && height <= BakeWish.Most)) throw new ArgumentException($"no card has a picture of {width} x {height}");
        Width = BakeEdges.Up(width); Height = BakeEdges.Up(height); Unit = Wide / Width; Lamps = lamps ?? new LitLamps(); Stuffs = stuffs ?? LitStuff.Bold; (eyeX, eyeY, eyeZ) = (Eye.X / Unit, Eye.Y / Unit, Eye.Z / Unit);
        if (Stuffs.Count > MostStuffs || Lamps.Strips.Count > MostStrips || Lamps.Guides.Count > MostGuides) throw new ArgumentException($"a set has at most {MostStuffs} stuffs, {MostStrips} thin lamps and {MostGuides} guide lights");
        for (int i = 0; i < Stuffs.Count; i++) names[Stuffs[i].Name] = i;
    }

    public int Width { get; }
    public int Height { get; }
    // Units of light in one pixel.
    public double Unit { get; }
    public LitLamps Lamps { get; }
    public IReadOnlyList<LitStuff> Stuffs { get; }
    public IReadOnlyList<LitPart> Parts => parts;
    public IReadOnlyList<LitOpening> Openings => openings;
    public IReadOnlyList<LitFlat> Flats => flats;
    public int Layers { get; private set; }
    public ReadOnlySpan<LitCorner> Corners(int layer) => CollectionsMarshal.AsSpan(corners[layer]);

    // What the set is known by: two builds that are the same need no new light.
    public string Digest()
    {
        if (digest != null) return digest;
        using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256); foreach (var one in corners) hash.AppendData(MemoryMarshal.AsBytes(CollectionsMarshal.AsSpan(one)));
        string rest = FormattableString.Invariant($"{Width}x{Height}|{Lamps.Pool}|{Lamps.Rule}|{Lamps.Split}|{Lamps.Hit}|{string.Join(";", Lamps.Strips)}|{string.Join(";", Lamps.Guides)}|{string.Join(";", Stuffs)}|{string.Join(";", openings)}|{string.Join(";", parts.Select(one => one with { Order = null! }))}");
        hash.AppendData(System.Text.Encoding.UTF8.GetBytes(rest)); return digest = Convert.ToHexString(hash.GetHashAndReset());
    }

    // The plain outlines, lowest first within each: what stands still, then the parts of layer 1 and of layer 2. An outline that cannot be filled
    // is left out.
    public IReadOnlyList<LitPlain> Plain()
    {
        var all = new List<LitPlain>();
        foreach (var some in flats.GroupBy(one => (one.Layer, one.Part)).OrderBy(one => one.Key.Layer).ThenBy(one => one.Key.Part))
        {
            var points = new List<(float, float)>(); var stuffs = new List<byte>(); var triangles = new List<int>(); int put(double x, double y, int stuff) { points.Add(((float)x, (float)y)); stuffs.Add((byte)stuff); return points.Count - 1; }
            void four(int a, int b, int c, int d) => triangles.AddRange(new[] { a, b, c, a, c, d });
            foreach (LitFlat one in some.OrderBy(one => one.Depth))
            {
                LitPoint[] line = one.Outline; int n = line.Length;
                if (one.Line > 0) { for (int i = 0; i + 1 < n; i++) { LitPoint a = line[i], b = line[i + 1]; var (x, y) = LitOutline.Unit(b.X - a.X, b.Y - a.Y); x *= one.Line / 2; y *= one.Line / 2; four(put(a.X + y, a.Y - x, one.Stuff), put(b.X + y, b.Y - x, one.Stuff), put(b.X - y, b.Y + x, one.Stuff), put(a.X - y, a.Y + x, one.Stuff)); } continue; }
                if (one.Hole is { } hole) { int first = points.Count; for (int i = 0; i < n; i++) { put(line[i].X, line[i].Y, one.Stuff); put(hole[i].X, hole[i].Y, one.Stuff); } for (int i = 0; i < n; i++) { int j = (i + 1) % n; four(first + 2 * i, first + 2 * j, first + 2 * j + 1, first + 2 * i + 1); } continue; }
                List<int> ears; try { ears = Ears(line); } catch (ArgumentException) { continue; } int from = points.Count; foreach (LitPoint at in line) put(at.X, at.Y, one.Stuff); triangles.AddRange(ears.Select(ear => from + ear));
            }
            if (triangles.Count > 0) all.Add(new LitPlain(some.Key.Part, points.ToArray(), stuffs.ToArray(), triangles.ToArray()));
        }
        return all;
    }

    // ---- what is built
    public LitSet Use(string name) { stuff = names.TryGetValue(name, out int at) ? at : throw new ArgumentException($"there is no stuff {name}"); return this; }
    public void Open(double x, double y, double radius, bool round = false) { if (openings.Count == MostOpenings) throw new ArgumentException($"a set has at most {MostOpenings} openings"); openings.Add(new LitOpening(x, y, radius, round)); }

    // What `draw` builds belongs to a part. Layer 2 lies over layer 1, and both over what stands still. order: an own order from 0 to 1 in which
    // its places are laid down; from: the point of LitWay.Out; front: the softness of its edge as a share of the way.
    public LitPart Part(string name, int layer, (double X, double Y, double Width, double Height) box, LitWay way, Action draw, Func<double, double, double>? order = null, (double X, double Y)? from = null, double? front = null)
    {
        if (layer is < 1 or > MostLayers) throw new ArgumentException($"a part lies in layer 1 or 2, not {layer}");
        if (parts.Count == MostParts) throw new ArgumentException($"a set has at most {MostParts} parts"); if (parts.Any(one => one.Name == name)) throw new ArgumentException($"there are two parts {name}"); if (part != null) throw new ArgumentException($"the part {name} lies in the part {part.Name}");
        var (x, y, w, h) = box; if (!(w > 0 && h > 0)) throw new ArgumentException($"the part {name} has no place"); var (fx, fy) = from ?? (x + w / 2, y + h / 2); double reach = new[] { (x, y), (x + w, y), (x, y + h), (x + w, y + h) }.Max(at => Math.Sqrt((at.Item1 - fx) * (at.Item1 - fx) + (at.Item2 - fy) * (at.Item2 - fy)));
        order ??= way switch { LitWay.Right => (at, _) => (at - x) / w, LitWay.Left => (at, _) => (x + w - at) / w, LitWay.Down => (_, at) => (at - y) / h, LitWay.Up => (_, at) => (y + h - at) / h, _ => (atX, atY) => Math.Sqrt((atX - fx) * (atX - fx) + (atY - fy) * (atY - fy)) / reach };
        double whole = way == LitWay.Out ? reach : way is LitWay.Down or LitWay.Up ? h : w; var made = new LitPart(name, parts.Count + 1, layer, x, y, w, h, way, front ?? Math.Min(.3, 5 / whole), whole, order);
        parts.Add(made); Layers = Math.Max(Layers, layer); part = made; try { draw(); } finally { part = null; }
        return made;
    }

    // ---- geometry. near: how much larger a thing at this depth is seen; World: where a place of the screen lies at a depth.
    private double Nearer(double z) => eyeZ / (eyeZ - z);
    private (double X, double Y, double Z) World(double x, double y, double z) { double s = Nearer(z); return (eyeX + (x - eyeX) / s, eyeY + (y - eyeY) / s, z); }
    private static (double X, double Y, double Z) Unit3(double x, double y, double z) { double long_ = Math.Sqrt(x * x + y * y + z * z); return long_ > 0 ? (x / long_, y / long_, z / long_) : (x, y, z); }
    private static readonly (double X, double Y, double Z) Up = (0, 0, 1);

    private void Corner((double X, double Y, double Z) at, (double X, double Y, double Z) up, (double X, double Y, double Z) brush, double across, double pitch) =>
        corners[part?.Layer ?? 0].Add(new LitCorner((at.X * Unit, at.Y * Unit, at.Z * Unit), up, brush, across, pitch > 0 ? pitch * Unit : LitCorner.NoPitch, part == null ? 0 : part.Order(at.X, at.Y), stuff, part?.Id ?? 0, part?.Layer ?? 0));
    private void Four((double, double, double) a, (double, double, double) b, (double, double, double) c, (double, double, double) d, (double, double, double) ua, (double, double, double) ub, (double, double, double) uc, (double, double, double) ud, (double, double, double) brush, double ca, double cb, double cc, double cd, double pitch = 0)
    {
        Corner(a, ua, brush, ca, pitch); Corner(b, ub, brush, cb, pitch); Corner(c, uc, brush, cc, pitch); Corner(a, ua, brush, ca, pitch); Corner(c, uc, brush, cc, pitch); Corner(d, ud, brush, cd, pitch);
    }

    private void Note(double z, LitPoint[] outline, LitPoint[]? hole, double line = 0) => flats.Add(new LitFlat(z, stuff, part?.Layer ?? 0, part?.Id ?? 0, outline, hole, line));

    // A plate from depth z0 up to its face at z1, with this outline where its face is seen.
    public LitSet Plate(LitPoint[] outline, double z0, double z1, LitPlate? how = null)
    {
        how ??= LitPlate.Plain; if (how.Hole is { } hole && hole.Length != outline.Length) throw new ArgumentException($"the hole of a plate has as many points as its outline, {outline.Length} and not {hole.Length}");
        Note(z1, outline, how.Hole); double bevel = how.Bevel, s = Nearer(z1);
        (double, double, double) brush(double x, double y) => how.Turned is { } at ? Unit3(-(y - at.Y), x - at.X, 0) : how.Down ? (0, 1, 0) : (1, 0, 0);
        double across(double x, double y) => how.Turned is { } at ? Math.Sqrt((x - at.X) * (x - at.X) + (y - at.Y) * (y - at.Y)) : how.Down ? x : y;
        LitPoint[] face = Side(outline, 1);
        if (how.Hole != null)
        {
            LitPoint[] inner = Side(how.Hole, -1);
            for (int j = 0; j < face.Length; j++)
            {
                int k = (j + 1) % face.Length; LitPoint a = face[j], b = face[k], c = inner[k], d = inner[j];
                Four(World(a.X, a.Y, z1), World(b.X, b.Y, z1), World(c.X, c.Y, z1), World(d.X, d.Y, z1), Up, Up, Up, Up, how.Along ? Unit3(b.X - a.X, b.Y - a.Y, 0) : brush(a.X, a.Y), across(a.X, a.Y), across(b.X, b.Y), across(c.X, c.Y), across(d.X, d.Y));
            }
            return this;
        }
        double cx = face.Average(at => at.X), cy = face.Average(at => at.Y); int rings = how.Dome > 0 ? 8 : 1;
        (double, double, double) place(LitPoint at, double f) { var (x, y, _) = World(cx + (at.X - cx) * f, cy + (at.Y - cy) * f, z1); return (x, y, z1 + how.Dome * (1 - f * f)); }
        (double, double, double) up(LitPoint at, double f) { double dx = at.X - cx, dy = at.Y - cy, r = Math.Sqrt(dx * dx + dy * dy), k = r > 0 ? 2 * how.Dome * f / (r * r) : 0; return Unit3(dx * k, dy * k, 1); }
        for (int ring = 0; ring < rings; ring++)
        {
            double f0 = 1 - (double)ring / rings, f1 = 1 - (ring + 1.0) / rings;
            for (int i = 0; i < face.Length; i++) { LitPoint a = face[i], c = face[(i + 1) % face.Length]; Four(place(a, f0), place(c, f0), place(c, f1), place(a, f1), up(a, f0), up(c, f0), up(c, f1), up(a, f1), brush(a.X, a.Y), across(a.X, a.Y), across(c.X, c.Y), across(cx, cy), across(cx, cy)); }
        }
        return this;

        // The side of an outline from its foot to its face, and what is left for the face. way: 1 outside, -1 inside of a hole.
        LitPoint[] Side(LitPoint[] line, int way)
        {
            // how far in, how high, and how far it has turned towards the eye
            var steps = new List<((double In, double Z, double Turn) From, (double In, double Z, double Turn) To)>();
            if (how.Soft)
            {
                (double In, double Z, double Turn) last = (0, z0, 0);
                for (int i = 0; i <= 5; i++) { double turn = Math.PI / 2 * i / 5; (double, double, double) next = (bevel * (1 - Math.Cos(turn)), z1 - bevel + bevel * Math.Sin(turn), turn); steps.Add((last, next)); last = next; }
            }
            else { steps.Add(((0, z0, 0), (0, z1 - bevel, 0))); steps.Add(((0, z1 - bevel, Math.PI / 4), (bevel, z1, Math.PI / 4))); }
            (double, double, double) at(LitPoint p, double inward, double z) { var (x, y, _) = World(p.X, p.Y, z1); return (x - way * p.OutX * inward / s, y - way * p.OutY * inward / s, z); }
            (double, double, double) turned(double x, double y, double turn) { var (ux, uy) = LitOutline.Unit(x, y); var (sin, cos) = Math.SinCos(turn); return (way * ux * cos, way * uy * cos, sin); }
            foreach (var (from, to) in steps)
                for (int j = 0; j < line.Length; j++)
                {
                    LitPoint a = line[j], b = line[(j + 1) % line.Length]; double ex = b.Y - a.Y, ey = -(b.X - a.X);
                    var (u1, u2, u3, u4) = how.Smooth ? (turned(a.OutX, a.OutY, from.Turn), turned(b.OutX, b.OutY, from.Turn), turned(b.OutX, b.OutY, to.Turn), turned(a.OutX, a.OutY, to.Turn)) : (turned(ex, ey, from.Turn), turned(ex, ey, from.Turn), turned(ex, ey, to.Turn), turned(ex, ey, to.Turn));
                    Four(at(a, from.In, from.Z), at(b, from.In, from.Z), at(b, to.In, to.Z), at(a, to.In, to.Z), u1, u2, u3, u4, Unit3(-a.OutY, a.OutX, 0), from.Z, from.Z, to.Z, to.Z);
                }
            return line.Select(p => new LitPoint(p.X - way * p.OutX * bevel, p.Y - way * p.OutY * bevel, p.OutX, p.OutY)).ToArray();
        }
    }

    // A round pin.
    public LitSet Pin(double x, double y, double radius, double z0, double z1, double? bevel = null, int points = 28) => Plate(LitOutline.Circle(x, y, radius, points), z0, z1, new LitPlate { Bevel = bevel ?? Math.Min(radius * .4, .8), Turned = (x, y), Smooth = true });

    // A track along these points, turning where they turn. from and to: what is counted along it, which its stuff rules by; pitch: pixels from
    // one of these to the next. Without them its length is counted.
    public LitSet Bar(IReadOnlyList<(double X, double Y)> way, double width, double z0, double z1, double bevel = .5, double from = 0, double? to = null, double pitch = 0)
    {
        int n = way.Count; if (n < 2) throw new ArgumentException("a track has two points or more");
        flats.Add(new LitFlat(z1, stuff, part?.Layer ?? 0, part?.Id ?? 0, way.Select(at => new LitPoint(at.X, at.Y, 0, 0)).ToArray(), null, width)); double s = Nearer(z1), half = width / 2;
        var along = new double[n]; for (int i = 1; i < n; i++) along[i] = along[i - 1] + Math.Sqrt(Math.Pow(way[i].X - way[i - 1].X, 2) + Math.Pow(way[i].Y - way[i - 1].Y, 2));
        double until = to ?? along[n - 1]; double count(int i) => from + (until - from) * along[i] / (along[n - 1] > 0 ? along[n - 1] : 1);
        (double X, double Y) line(int i) => LitOutline.Unit(way[i + 1].X - way[i].X, way[i + 1].Y - way[i].Y);
        var side = new (double X, double Y)[n]; for (int i = 0; i < n; i++) { var (ex, ey) = line(Math.Max(0, i - 1)); var (fx, fy) = line(Math.Min(n - 2, i)); double x = -ey - fy, y = ex + fx, both = x * x + y * y, k = both > 0 ? 2 / both : 2; side[i] = (x * k, y * k); }
        (double, double, double) at(int i, double off, double z) { var (x, y, _) = World(way[i].X, way[i].Y, z1); return (x + side[i].X * off / s, y + side[i].Y * off / s, z); }
        double slant = Math.Sqrt(.5);
        for (int i = 0; i < n - 1; i++)
        {
            int j = i + 1; var (tx, ty) = line(i); (double, double, double) brush = (tx, ty, 0); double a = count(i), b = count(j); Four(at(i, -half + bevel, z1), at(j, -half + bevel, z1), at(j, half - bevel, z1), at(i, half - bevel, z1), Up, Up, Up, Up, brush, a, b, b, a, pitch);
            foreach (int g in new[] { -1, 1 })
            {
                (double, double, double) facet = (-ty * g * slant, tx * g * slant, slant), wall = (-ty * g, tx * g, 0);
                Four(at(i, g * half, z1 - bevel), at(j, g * half, z1 - bevel), at(j, g * (half - bevel), z1), at(i, g * (half - bevel), z1), facet, facet, facet, facet, brush, a, b, b, a, pitch); Four(at(i, g * half, z0), at(j, g * half, z0), at(j, g * half, z1 - bevel), at(i, g * half, z1 - bevel), wall, wall, wall, wall, brush, a, b, b, a, pitch);
            }
        }
        foreach (var (i, g) in new[] { (0, -1), (n - 1, 1) }) { var (tx, ty) = line(i == 0 ? 0 : n - 2); (double, double, double) end = (tx * g, ty * g, 0); double a = count(i); Four(at(i, -half, z0), at(i, half, z0), at(i, half, z1), at(i, -half, z1), end, end, end, end, Up, a, a, a, a, pitch); }
        return this;
    }

    // A plate of any simple outline, also one that is not convex.
    public LitSet Slab(IReadOnlyList<(double X, double Y)> points, double z0, double z1, double bevel = 1)
    {
        LitPoint[] line = LitOutline.Of(points.ToArray()); Note(z1, line, null); double s = Nearer(z1), slant = Math.Sqrt(.5); (double, double, double) at(LitPoint p, double inward, double z) { var (x, y, _) = World(p.X, p.Y, z1); return (x - p.OutX * inward / s, y - p.OutY * inward / s, z); }
        for (int i = 0; i < line.Length; i++)
        {
            LitPoint a = line[i], b = line[(i + 1) % line.Length]; var (mx, my) = LitOutline.Unit(b.Y - a.Y, -(b.X - a.X)); var (ex, ey) = LitOutline.Unit(b.X - a.X, b.Y - a.Y); (double, double, double) wall = (mx, my, 0), facet = (mx * slant, my * slant, slant), brush = (ex, ey, 0);
            Four(at(a, 0, z0), at(b, 0, z0), at(b, 0, z1 - bevel), at(a, 0, z1 - bevel), wall, wall, wall, wall, brush, 0, 0, 1, 1); Four(at(a, 0, z1 - bevel), at(b, 0, z1 - bevel), at(b, bevel, z1), at(a, bevel, z1), facet, facet, facet, facet, brush, 0, 0, 1, 1);
        }
        foreach (int i in Ears(line)) Corner(at(line[i], bevel, z1), Up, (1, 0, 0), line[i].Y, 0);
        return this;
    }

    // A simple outline, clockwise, as triangles: one ear after another is cut off. Points on a straight line are passed over.
    public static List<int> Ears(LitPoint[] line)
    {
        double turn(LitPoint a, LitPoint b, LitPoint c) => (b.X - a.X) * (c.Y - a.Y) - (b.Y - a.Y) * (c.X - a.X); var left = Enumerable.Range(0, line.Length).ToList(); var found = new List<int>(); int lost = 0;
        for (int i = 0; left.Count > 2 && lost <= left.Count;)
        {
            int n = left.Count; i %= n; int a = left[(i + n - 1) % n], b = left[i], c = left[(i + 1) % n]; double area = turn(line[a], line[b], line[c]); if (Math.Abs(area) < 1e-6 && n > 3) { left.RemoveAt(i); lost = 0; continue; }
            bool ear = area > 0 && !left.Any(k => k != a && k != b && k != c && turn(line[a], line[b], line[k]) > 1e-6 && turn(line[b], line[c], line[k]) > 1e-6 && turn(line[c], line[a], line[k]) > 1e-6);
            if (!ear) { i++; lost++; continue; }
            found.Add(a); found.Add(b); found.Add(c); left.RemoveAt(i); lost = 0;
        }
        if (left.Count > 2) throw new ArgumentException("an outline crosses itself or runs against the clock"); return found;
    }
}

// ---- the light: the set is seen many times, each time with one place on the large lamp and one in the sky as its only lights, each with its
// own shadows; the mean of all is the picture. So a shadow is as soft as its lamp is large, and a corner is dark because little sky reaches it.
public static class LitLight
{
    // How often: for the first picture, which is there within a few frames, and for the one that stays.
    public const int First = 6, Full = 96;
    // So many of them see the set from one place within the pixel; the next ones from another one, which makes its edges smooth.
    public const int Group = 6;
    private static readonly (double X, double Y, double Z) Key = (-.50, -.60, .62), Sky = Unit(-.10, -.40, .91);
    private static (double X, double Y, double Z) Unit(double x, double y, double z) { double long_ = Math.Sqrt(x * x + y * y + z * z); return (x / long_, y / long_, z / long_); }

    // Numbers from 0 to 1 that fill the line evenly, however many are taken.
    public static double Even(int i, int by) { double f = 1, sum = 0; while (i > 0) { f /= by; sum += f * (i % by); i /= by; } return sum; }

    // The two directions to the light, for the i-th look from 1 on.
    public static ((double X, double Y, double Z) Key, (double X, double Y, double Z) Sky) Lamps(int i)
    {
        double turn = Math.Tau * Even(i, 2), out_ = Math.Sqrt(Even(i, 3)) * .11; var key = Unit(Key.X + out_ * Math.Cos(turn), Key.Y + out_ * Math.Sin(turn), Key.Z);
        double z = Math.Sqrt(Even(i, 5)), side = Math.Sqrt(1 - z * z), round = Math.Tau * Even(i, 7); var a = Unit(Sky.Z, 0, -Sky.X); var b = (X: Sky.Y * a.Z - Sky.Z * a.Y, Y: Sky.Z * a.X - Sky.X * a.Z, Z: Sky.X * a.Y - Sky.Y * a.X); double c = side * Math.Cos(round), d = side * Math.Sin(round);
        return (key, Unit(Sky.X * z + a.X * c + b.X * d, Sky.Y * z + a.Y * c + b.Y * d, Sky.Z * z + a.Z * c + b.Z * d));
    }

    // Where within the pixel the n-th group looks, from -1/2 to 1/2.
    public static (double X, double Y) Within(int group) => (Even(group + 1, 2) - .5, Even(group + 1, 3) - .5);

    // The set as a lamp far away in this direction sees it, as a matrix in columns; depths from 0 to 1.
    public static float[] View((double X, double Y, double Z) to, LitSet set)
    {
        var box = new[] { (X: -140.0, Y: -140.0, Z: -150.0), (1340, set.Height * set.Unit + 110, 56) }; var right = Unit(to.Z, 0, -to.X); var down = (X: to.Y * right.Z - to.Z * right.Y, Y: to.Z * right.X - to.X * right.Z, Z: to.X * right.Y - to.Y * right.X);
        var matrix = new float[16]; int row = 0;
        foreach (var (x, y, z) in new[] { right, down, (X: -to.X, Y: -to.Y, Z: -to.Z) })
        {
            double low = double.MaxValue, high = double.MinValue; foreach (var a in box) foreach (var b in box) foreach (var c in box) { double at = x * a.X + y * b.Y + z * c.Z; low = Math.Min(low, at); high = Math.Max(high, at); }
            double k = (row == 2 ? 1 : 2) / (high - low); matrix[row] = (float)(x * k); matrix[4 + row] = (float)(y * k); matrix[8 + row] = (float)(z * k); matrix[12 + row] = (float)(row == 2 ? -low * k : -(high + low) / (high - low)); row++;
        }
        matrix[15] = 1; return matrix;
    }
}

public enum LitWork { Bodies, Light, Develop, Lay }

// One step of the work. Layer 0 is what stands still; Pass counts from 1, for Bodies the group from 0.
public readonly record struct LitStep(LitWork Work, int Layer, int Pass);

// What is to be done for one picture of a set, in its order. First comes a quick light of every layer, then the full one, each written over
// the quick one as soon as it is done. For a layer of parts the lamps see the ground and the layer together: its own light, and what its
// shadow takes from the ground.
public sealed class LitPlan
{
    private readonly int layers; private readonly int[] rounds; private int round, layer, pass; private bool bodies, developed;
    public LitPlan(int layers, params int[] rounds) { this.layers = layers; this.rounds = rounds.Length > 0 ? rounds : new[] { LitLight.First, LitLight.Full }; }
    public bool Done => round >= rounds.Length;
    // How often the set has been seen in the light that is laid now, and how often it will be.
    public int Passes => Done ? rounds[^1] : rounds[round];
    // All layers stand in the quick light, or better.
    public bool Seen => round > 0;
    public double Share { get { double all = rounds.Sum(one => one * (layers + 1)), done = rounds.Take(round).Sum(one => one * (layers + 1)) + (Done ? 0 : rounds[round] * layer + pass); return done / all; } }

    public LitStep Now => Done ? throw new InvalidOperationException("the plan is done") : pass < Passes ? pass % LitLight.Group == 0 && !bodies ? new LitStep(LitWork.Bodies, layer, pass / LitLight.Group) : new LitStep(LitWork.Light, layer, pass + 1) : !developed ? new LitStep(LitWork.Develop, layer, Passes) : new LitStep(LitWork.Lay, layer, Passes);

    public void Next()
    {
        switch (Now.Work)
        {
            case LitWork.Bodies: bodies = true; return;
            case LitWork.Light: pass++; bodies = false; return;
            // What stands still is a whole picture; of a layer only the places that hold something are kept, which is known a little later.
            case LitWork.Develop when layer > 0: developed = true; return;
        }
        developed = false; pass = 0; if (++layer > layers) { layer = 0; round++; }
    }
}

// How many steps fit into a frame, from what the card says of the last ones.
public sealed class LitPace
{
    // What the card may do in one frame for the light, in milliseconds.
    public const double FrameMs = 2; private const double Least = .02;
    // First guesses for a window of 1920 x 1080; the card corrects them from the first frame on.
    private readonly Dictionary<LitWork, double> ms = new() { [LitWork.Bodies] = .15, [LitWork.Light] = .5, [LitWork.Develop] = .8, [LitWork.Lay] = .4 }; private readonly Queue<Dictionary<LitWork, int>> open = new();
    public double Of(LitWork work) => ms[work];
    public double Spent { get; private set; }
    public double Longest { get; private set; }
    public int Open => open.Count;
    public void Did(Dictionary<LitWork, int> steps) => open.Enqueue(steps);
    // What the oldest frame that is still open needed, or null when the card does not say.
    public void Timed(double? took)
    {
        if (!open.TryDequeue(out var steps) || took is not { } real || !double.IsFinite(real) || real < 0) return;
        Spent += real; Longest = Math.Max(Longest, real); double thought = steps.Sum(one => one.Value * ms[one.Key]); if (thought <= 0) return;
        double by = real > thought ? Math.Min(real / thought, 8) : Math.Max(Math.Sqrt(real / thought), .7); foreach (LitWork one in steps.Keys) ms[one] = Math.Max(Least, ms[one] * by);
    }
}

// ---- how the set is seen now: how far each part has come and what light is on. Changing it costs a few numbers, never new light.
public sealed class LitPartState
{
    // Come: from 0, not there, to 1. Lit: how much of the exposure's light lies on it. Share: of its own light. Tail and Hot: what still glows
    // behind the front, its length and strength. Edge: the light at the front.
    public double Come, Lit, Share = 1, Tail = .1, Hot, Edge = 1;
}

public sealed class LitState
{
    public const int MostShifts = 4, MostGives = 8;
    private readonly Dictionary<string, LitPartState> parts = new(StringComparer.Ordinal);
    public LitPartState this[string part] => parts.TryGetValue(part, out LitPartState? one) ? one : parts[part] = new LitPartState();
    // The light of the exposure on everything, and of the guide lights.
    public double Exposure, Guide = .5;
    // A light that goes down the rings round Pit: where it is, from the middle, and how strong; below 0 it goes the other way.
    public (double X, double Y, double Radius) Pit; public double Scan, ScanStrength;
    // The place under the pointer, and how much it is lit; pressed, below 0, it lies in its own shade.
    public (double X, double Y, double Width, double Height) Touched; public double Touch;
    // Places of layer 1 that are drawn beside where they were lit, such as a key that sinks; and places that are taken off again, from 0 to 1.
    public readonly List<(double X, double Y, double Width, double Height, double ByX, double ByY)> Shifts = new();
    public readonly List<(double X, double Y, double Width, double Height, double Gone)> Gives = new();
    // The change of two sets: how far the line of light has gone over the window, its way, and whether this set goes or comes. HoldTop to
    // HoldFoot: what both have at the same place.
    public enum Turn { None, Goes, Comes }
    public Turn Change; public double Changed = 1; public bool FromRight; public double HoldTop, HoldFoot = 1e5;

    // The parts' numbers as the live shader reads them, eight for each part: how far, front, exposure, share; tail, hot, edge, nothing.
    public void Pack(LitSet set, Span<float> come, Span<float> glow)
    {
        come.Clear(); glow.Clear();
        foreach (LitPart one in set.Parts) { if (!parts.TryGetValue(one.Name, out LitPartState? is_)) continue; int i = 4 * (one.Id - 1); come[i] = (float)is_.Come; come[i + 1] = (float)one.Front; come[i + 2] = (float)is_.Lit; come[i + 3] = (float)is_.Share; glow[i] = (float)is_.Tail; glow[i + 1] = (float)is_.Hot; glow[i + 2] = (float)is_.Edge; }
    }
    public bool There(string part) => parts.TryGetValue(part, out LitPartState? one) && one.Come > .5;
}

// Only the places of a layer that hold something are kept: squares of Side pixels, packed close, each with a rim of one pixel of its neighbours
// so that a picture may be drawn between two pixels. Page: which square lies where, across and down, in four
// bytes each, since the window does not read a picture of two; 255 for none.
public sealed class LitTiles
{
    public const int Side = 64, Rim = 1, None = 255;
    public int Across { get; }
    public int Down { get; }
    public int Count => At.Count;
    // The set's squares that are kept, in the order in which they lie in the packed picture, and its size in squares.
    public IReadOnlyList<(int X, int Y)> At { get; }
    public int Wide { get; }
    public int High { get; }
    public byte[] Page { get; }
    public static (int Across, int Down) Of(int width, int height) => ((width + Side - 1) / Side, (height + Side - 1) / Side);
    public LitTiles(int width, int height, Func<int, int, bool> holds)
    {
        (Across, Down) = Of(width, height); var at = new List<(int, int)>(); for (int y = 0; y < Down; y++) for (int x = 0; x < Across; x++) if (holds(x, y)) at.Add((x, y)); At = at;
        Wide = Math.Max(1, (int)Math.Ceiling(Math.Sqrt(at.Count))); High = Math.Max(1, (at.Count + Wide - 1) / Wide); Page = new byte[Across * Down * 4]; Array.Fill(Page, (byte)None);
        for (int i = 0; i < at.Count; i++) { var (x, y) = at[i]; Page[4 * (y * Across + x)] = (byte)(i % Wide); Page[4 * (y * Across + x) + 1] = (byte)(i / Wide); }
    }
    // What a layer takes on the card: light 4, cover 1, part and order 4 bytes a pixel, exposure and guide lights 8 each at half the size.
    public long Bytes { get { long whole = (long)Wide * High * (Side + 2 * Rim) * (Side + 2 * Rim), half = (long)Wide * High * (Side / 2 + 2 * Rim) * (Side / 2 + 2 * Rim); return whole * 9 + half * 16 + Page.Length; } }
}

// The light baker's own cap inside the style's 96 MB budget (BakeBook.Full): over it, the oldest unseen picture goes.
public static class LitBudget
{
    public const long Full = 72L << 20;

    public static IReadOnlyList<T> Evict<T>(IEnumerable<T> pictures, Func<T, long> bytes, Func<T, bool> seen, Func<T, long> touched, T? keep = default, long limit = Full) where T : class
    {
        long total = 0; var all = new List<T>();
        foreach (T one in pictures) { all.Add(one); total += bytes(one); }
        long over = total - limit; if (over <= 0) return Array.Empty<T>();
        var gone = new List<T>();
        foreach (T one in all.Where(one => bytes(one) > 0 && !ReferenceEquals(one, keep) && !seen(one)).OrderBy(touched))
        {
            gone.Add(one); over -= bytes(one); if (over <= 0) break;
        }
        return gone;
    }
}
