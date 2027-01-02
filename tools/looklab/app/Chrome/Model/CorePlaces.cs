using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

namespace Magic600.Chrome;

// A view as the product's core draws it (renderer/core/shaders/geometry.hlsl, projectWorld and focusVertex): the 4D
// camera Q (row-major, x' = Q x, as the shell's camera keeps it), the view's shape (cell shrink, sticker shrink, d4,
// zoom), the pane's aspect, the projection and, for a focused view (Local), the focus cell's unit centre, the cap's
// cosine and the spread. A view under a Hopf chart carries the chart (HopfChart.For) and is placed by it.
public sealed record CoreView(IReadOnlyList<double> Q, double CellShrink, double StickerShrink, double D4, double Zoom, double Aspect,
    bool Orthographic = false, IReadOnlyList<double>? FocusPole = null, double FocusCos = -2, double Spread = 1)
{
    // The core's shape until a host sets one (sa2_interop.h, SA2_SHAPE_DEFAULT_*).
    public const double DefaultCellShrink = .76, DefaultStickerShrink = .82, DefaultD4 = 1.18, DefaultZoom = 1.15;
    public static IReadOnlyList<double> Identity => new double[] { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };

    // The view the core draws with no camera and no shape set: Global in the product without --d02.
    public static CoreView Default(double aspect) => new(Identity, DefaultCellShrink, DefaultStickerShrink, DefaultD4, DefaultZoom, aspect);

    // The cap's chart projection when Global uses a layout, and the sign of Local's raw chart when it draws one.
    public Func<int, double[], (double X, double Y, double Z)>? Chart { get; init; }
    public int RawSign { get; init; }
    public double FocusCosMax { get; init; } = double.PositiveInfinity;
    // The owner's pan (1 December 2026; the core's ABI 11, sa2_view_pan_set): how far the core moves the view's picture
    // inside its pane, as a share of the pane's width and height, x right and y down. Zero places as before.
    public double PanX { get; init; }
    public double PanY { get; init; }
}

// ADR-D03 C1: one anchor of the strip as a view draws it (CorePlaces.AnchorPlaces): the anchor's name, its place in the
// view from 0 to 1 (y down) and whether it sits on a piece, which the anchor layer draws; and, for the model only, the
// slot its position stands for (sample data; none when it has no position). The slot is drawn nowhere, so no run dump
// carries it (checkpoint CS, M3); the console test uses it to tie an anchor to CorePlaces.Slot.
public sealed record AnchorPlace(string Name, double X, double Y, int? Slot, bool OnPiece);

// Where the solving surface's anchors sit in a view the core draws (ADR-D01.62): the core's own projection of a
// position's home point, so an anchor stays on its position when the camera turns. Which slot stands for a position
// of an orbit is sample data, as in Look Lab (ScenePlaces): position p of an orbit is the orbit's p-th piece in
// piece-id order, drawn at the shrink anchor of its first slot. Positions stay where they are, so no pose applies.
public sealed class CorePlaces
{
    public const int Cells = 600, StickersPerCell = 433, Slots = Cells * StickersPerCell, BaseVertices = 30480, Pieces = 177120;
    // S-B SPEC section 3 pin: SHA-256 of the 433 x 4 little-endian float32 shrink anchors (the core's `centers`).
    public const string AnchorSha256 = "0b6ead284d3f62719e3e6ec893d6c199d49698d246a59164bc362446e39faca6";
    public static readonly IReadOnlyList<string> Files = new[] { "mesh.json", "mesh_vertices.f32", "cell_frames.f32", "slot_piece.u32", "model.npz" };
    private readonly double[] anchors, frames, normal, vertices;
    private readonly int[] offsets;
    private readonly double radius;
    private readonly int[][] orbitPieces;
    private readonly int[] firstSlot;

    private CorePlaces(double[] anchors, double[] frames, double[] normal, double radius, int[] slotPiece, int[] orbitIds, int[] offsets, double[] vertices)
    {
        this.offsets = offsets; this.vertices = vertices;
        this.anchors = anchors; this.frames = frames; this.normal = normal; this.radius = radius;
        firstSlot = Enumerable.Repeat(-1, orbitIds.Length).ToArray();
        for (int slot = 0; slot < slotPiece.Length; slot++) if (firstSlot[slotPiece[slot]] < 0) firstSlot[slotPiece[slot]] = slot;
        int count = orbitIds.Length == 0 ? 0 : orbitIds.Max() + 1;
        var byOrbit = Enumerable.Range(0, count).Select(_ => new List<int>()).ToArray();
        // Pieces outside the 35 orbits (orbit id -1) stand for no position.
        for (int piece = 0; piece < orbitIds.Length; piece++) if (orbitIds[piece] >= 0) byOrbit[orbitIds[piece]].Add(piece);
        orbitPieces = byOrbit.Select(l => l.ToArray()).ToArray();
    }

    // The model's files in `folder` (an assets/ folder with its manifest.json), each checked against the manifest.
    public static CorePlaces Load(string folder)
    {
        using var manifest = JsonDocument.Parse(File.ReadAllText(Path.Combine(folder, "manifest.json")));
        JsonElement listed = manifest.RootElement.GetProperty("files");
        byte[] Read(string name)
        {
            byte[] bytes = File.ReadAllBytes(Path.Combine(folder, name));
            string want = listed.TryGetProperty("assets/" + name, out JsonElement digest) ? digest.GetString() ?? "" : throw new InvalidDataException(name + ": no manifest entry");
            if (!string.Equals(Convert.ToHexString(SHA256.HashData(bytes)), want, StringComparison.OrdinalIgnoreCase)) throw new InvalidDataException(name + ": SHA-256 differs from the manifest");
            return bytes;
        }
        using var mesh = JsonDocument.Parse(Read("mesh.json"));
        JsonElement root = mesh.RootElement;
        int[] offsets = root.GetProperty("offsets").EnumerateArray().Select(x => x.GetInt32()).ToArray();
        double[] normal = root.GetProperty("normal").EnumerateArray().Select(x => x.GetDouble()).ToArray();
        double radius = root.GetProperty("normal_length").GetDouble();
        if (offsets.Length != StickersPerCell + 1 || offsets[^1] != BaseVertices || normal.Length != 4 || !(radius > 0)) throw new InvalidDataException("mesh.json: not the full model");
        double[] vertices = Floats(Read("mesh_vertices.f32"), BaseVertices * 4, "mesh_vertices.f32"), anchors = ShrinkAnchors(offsets, vertices);
        double[] frames = Floats(Read("cell_frames.f32"), Cells * 16, "cell_frames.f32");
        byte[] pieceBytes = Read("slot_piece.u32");
        if (pieceBytes.Length != Slots * 4) throw new InvalidDataException("slot_piece.u32: invalid length");
        int[] slotPiece = new int[Slots];
        for (int slot = 0; slot < Slots; slot++)
        {
            uint piece = BinaryPrimitives.ReadUInt32LittleEndian(pieceBytes.AsSpan(slot * 4, 4));
            slotPiece[slot] = piece < Pieces ? (int)piece : throw new InvalidDataException("slot_piece.u32: invalid piece");
        }
        return new CorePlaces(anchors, frames, normal, radius, slotPiece, OrbitIds(Read("model.npz")), offsets, vertices);
    }

    private static double[] Floats(byte[] bytes, int count, string name)
    {
        if (bytes.Length != count * 4) throw new InvalidDataException(name + ": invalid length");
        var result = new double[count];
        for (int i = 0; i < count; i++)
        {
            result[i] = BinaryPrimitives.ReadSingleLittleEndian(bytes.AsSpan(i * 4, 4));
            if (!double.IsFinite(result[i])) throw new InvalidDataException(name + ": non-finite float");
        }
        return result;
    }

    // The core's shrink anchors (S-B SPEC section 3): each sticker's area-weighted triangle centroid, in float64 in
    // file order and rounded once to float32, held to the pinned digest.
    public static double[] ShrinkAnchors(int[] offsets, double[] vertices)
    {
        var result = new double[(offsets.Length - 1) * 4];
        var bytes = new byte[result.Length * 4];
        for (int local = 0; local + 1 < offsets.Length; local++)
        {
            double total = 0; var weighted = new double[4];
            for (int t = offsets[local]; t < offsets[local + 1]; t += 3)
            {
                int a = t * 4, b = a + 4, c = b + 4;
                double d11 = 0, d22 = 0, d12 = 0;
                for (int i = 0; i < 4; i++)
                {
                    double e1 = vertices[b + i] - vertices[a + i], e2 = vertices[c + i] - vertices[a + i];
                    d11 += e1 * e1; d22 += e2 * e2; d12 += e1 * e2;
                }
                double area = .5 * Math.Sqrt(Math.Max(d11 * d22 - d12 * d12, 0));
                total += area;
                for (int i = 0; i < 4; i++) weighted[i] += area * ((vertices[a + i] + vertices[b + i] + vertices[c + i]) / 3);
            }
            if (!(total > 0)) throw new InvalidDataException($"sticker {local} has no positive area");
            for (int i = 0; i < 4; i++)
            {
                float rounded = (float)(weighted[i] / total);
                result[local * 4 + i] = rounded;
                BinaryPrimitives.WriteSingleLittleEndian(bytes.AsSpan((local * 4 + i) * 4, 4), rounded);
            }
        }
        if (offsets.Length == StickersPerCell + 1 && Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant() != AnchorSha256)
            throw new InvalidDataException("shrink anchors: SHA-256 differs from the S-B SPEC section 3 pin");
        return result;
    }

    // orbit_id.npy of the model archive: each piece's orbit (int16), -1 for none.
    private static int[] OrbitIds(byte[] archive)
    {
        using var zip = new ZipArchive(new MemoryStream(archive, false), ZipArchiveMode.Read);
        ZipArchiveEntry entry = zip.GetEntry("orbit_id.npy") ?? throw new InvalidDataException("model.npz: no orbit_id.npy");
        using var stream = entry.Open(); using var memory = new MemoryStream(); stream.CopyTo(memory);
        byte[] npy = memory.ToArray();
        if (npy.Length < 10 || npy[0] != 0x93 || Encoding.ASCII.GetString(npy, 1, 5) != "NUMPY") throw new InvalidDataException("orbit_id.npy: not an .npy array");
        int headerLength = npy[6] == 1 ? BinaryPrimitives.ReadUInt16LittleEndian(npy.AsSpan(8, 2)) : (int)BinaryPrimitives.ReadUInt32LittleEndian(npy.AsSpan(8, 4));
        int start = (npy[6] == 1 ? 10 : 12) + headerLength;
        string header = Encoding.ASCII.GetString(npy, npy[6] == 1 ? 10 : 12, headerLength);
        if (!header.Contains("'descr': '<i2'", StringComparison.Ordinal) || !header.Contains("'fortran_order': False", StringComparison.Ordinal) ||
            !header.Contains($"'shape': ({Pieces},)", StringComparison.Ordinal) || npy.Length - start != Pieces * 2)
            throw new InvalidDataException("orbit_id.npy: expected " + Pieces + " little-endian int16 values");
        var ids = new int[Pieces];
        for (int i = 0; i < Pieces; i++) ids[i] = BinaryPrimitives.ReadInt16LittleEndian(npy.AsSpan(start + i * 2, 2));
        return ids;
    }

    public int Orbits => orbitPieces.Length;
    public int PiecesOf(int orbit) => orbit >= 0 && orbit < orbitPieces.Length ? orbitPieces[orbit].Length : 0;

    // The pieces of an orbit by their numbers, which are also those of its places.
    public IReadOnlyList<int> PiecesIn(int orbit) => orbit >= 0 && orbit < orbitPieces.Length ? orbitPieces[orbit] : Array.Empty<int>();

    // The slot that stands for a position of an orbit (sample data), or null.
    public int? Slot(int orbit, int position) => position >= 0 && position < PiecesOf(orbit) ? firstSlot[orbitPieces[orbit][position]] : null;

    // A slot of a place, by the number that the place has in the kernel, or null.
    public int? SlotOf(int place) => place >= 0 && place < firstSlot.Length && firstSlot[place] >= 0 ? firstSlot[place] : null;

    // The place that has these slots, by its number in the kernel, which is that of the piece whose home it is, or null.
    public int? PlaceOf(IReadOnlyList<int> slots) => slots.Count > 0 && Array.IndexOf(firstSlot, slots.Min()) is >= 0 and var place ? place : null;

    // A point of a cell's frame (already divided by the radius) in the world: geometry.hlsl's framePoint.
    private double[] Framed(int cell, double[] v)
    {
        var world = new double[4];
        for (int column = 0; column < 4; column++)
            for (int row = 0; row < 4; row++) world[row] += frames[cell * 16 + column * 4 + row] * v[column];
        return world;
    }

    // The home point of a slot's sticker anchor in the world, before any pose: geometry.hlsl's homePoint with the
    // vertex at the anchor, so the sticker shrink drops out.
    public double[] Home(int slot, double cellShrink)
    {
        int cell = slot / StickersPerCell, local = slot % StickersPerCell;
        var v = new double[4];
        for (int i = 0; i < 4; i++) v[i] = (normal[i] + cellShrink * (anchors[local * 4 + i] - normal[i])) / radius;
        return Framed(cell, v);
    }

    // A cell's unit centre in the world, as the core takes a focus cell's pole (scene.cpp, cell_centre).
    public double[] CellCentre(int cell)
    {
        double[] centre = Framed(cell, normal.ToArray());
        double length = Math.Sqrt(centre.Sum(x => x * x));
        return centre.Select(x => x / length).ToArray();
    }

    private static double[] Times(IReadOnlyList<double> q, double[] x)
    {
        var y = new double[4];
        for (int row = 0; row < 4; row++) for (int k = 0; k < 4; k++) y[row] += q[row * 4 + k] * x[k];
        return y;
    }

    // The camera a focused view draws with: Q' = Q T, where T takes the pole to +w (scene.cpp, product_constants).
    public static double[] FocusedCamera(IReadOnlyList<double> q, IReadOnlyList<double> pole)
    {
        var t = new double[16]; for (int i = 0; i < 4; i++) t[i * 4 + i] = 1;
        double dot = pole[3];
        if (dot > -1 + 1e-9)
        {
            double[] sum = { pole[0], pole[1], pole[2], pole[3] + 1 };
            for (int i = 0; i < 4; i++) for (int j = 0; j < 4; j++) t[i * 4 + j] += -sum[i] * sum[j] / (1 + dot) + (i == 3 ? 2 * pole[j] : 0);
        }
        else { t[10] = -1; t[15] = -1; }
        var turned = new double[16];
        for (int i = 0; i < 4; i++) for (int j = 0; j < 4; j++) for (int k = 0; k < 4; k++) turned[i * 4 + j] += q[i * 4 + k] * t[k * 4 + j];
        return turned;
    }

    // A slot's place in a view from 0 to 1 (y down), or null when the view does not draw it: outside the focus cap,
    // behind the camera's near plane or off the pane.
    public (double X, double Y)? Place(int slot, CoreView view) => In(Look(slot, view).Point);

    // ADR-D03.25 (C9): a slot as a view sees it, for the state arrow: placed, outside the pane (with where it lands, so
    // a direction can be read) or with no projection, and its depth in the view's 3D picture. A point at or beyond the
    // 4D eye has no projection here although the picture places it, because its direction would be false.
    public SeenPoint Seen(int slot, CoreView view)
    {
        var (point, pastEye) = Look(slot, view);
        return pastEye ? SeenPoint.None : point;
    }

    // The centre of a cell's cap as a view sees it.
    public SeenPoint SeenCell(int cell, CoreView view) => CellCentre(cell) is var centre ? Look(cell, centre, centre, view).Point : default;

    // K2 (Q12.1): towards which side a slot lies that a view does not show, on the screen with y down. Null where it has none: straight
    // through the middle, or on a chart that has no place for it.
    public (double X, double Y)? Side(int slot, CoreView view)
    {
        (double X, double Y) to;
        if (Seen(slot, view) is { Kind: not PlaceKind.None } at) to = ((at.X - .5) * view.Aspect, at.Y - .5);
        else if (view.Chart != null) return null;
        else { double[] w = Times(view.FocusPole is { } pole ? FocusedCamera(view.Q, pole) : view.Q, Home(slot, view.CellShrink)); to = (w[0], -w[1]); }
        double length = Math.Sqrt(to.X * to.X + to.Y * to.Y);
        return length < .02 ? null : (to.X / length, to.Y / length);
    }

    // The cell in the middle of a view: the one that Local frames, the one nearest to the 4D eye in Global, on a chart the one drawn
    // nearest to the pane's middle.
    public int Front(CoreView view)
    {
        double Off(SeenPoint at) => at.Kind == PlaceKind.None ? double.MaxValue : Math.Pow((at.X - .5) * view.Aspect, 2) + Math.Pow(at.Y - .5, 2);
        return view.Chart != null ? Enumerable.Range(0, Cells).MinBy(cell => Off(SeenCell(cell, view))) : Near((view.FocusPole ?? view.Q.Skip(12)).ToArray()).First();
    }

    // How many cells each cell is away from one, from face to face, as the kernel's cell_distances counts it.
    public int[] Apart(int from)
    {
        // The four that share a face with a cell have the four centres nearest to its own.
        faces ??= Centres.Select(own => Near(own).Skip(1).Take(4).ToArray()).ToArray();
        int[] steps = Enumerable.Repeat(-1, Cells).ToArray(); steps[from] = 0;
        var next = new Queue<int>(new[] { from });
        while (next.TryDequeue(out int cell)) foreach (int other in faces[cell]) if (steps[other] < 0) { steps[other] = steps[cell] + 1; next.Enqueue(other); }
        return steps;
    }

    private double[][]? centres;
    private int[][]? faces;
    private double[][] Centres => centres ??= Enumerable.Range(0, Cells).Select(CellCentre).ToArray();
    private IEnumerable<int> Near(double[] to) => Enumerable.Range(0, Cells).OrderByDescending(cell => { double[] c = Centres[cell]; return c[0] * to[0] + c[1] * to[1] + c[2] * to[2] + c[3] * to[3]; });

    private (SeenPoint Point, bool PastEye) Look(int slot, CoreView view)
    {
        int cell = slot / StickersPerCell, local = slot % StickersPerCell;
        var anchor = new double[4];
        for (int i = 0; i < 4; i++) anchor[i] = anchors[local * 4 + i] / radius;
        return Look(cell, Home(slot, view.CellShrink), Framed(cell, anchor), view);
    }

    private static (double X, double Y)? In(SeenPoint point) => point.Placed ? (point.X, point.Y) : null;

    // K2: the corners of a slot's sticker as a view draws them, with both shrinks (geometry.hlsl, homePoint). None while the view
    // does not draw the sticker's anchor, and a corner without a projection is left out.
    public IEnumerable<SeenPoint> Corners(int slot, CoreView view)
    {
        int cell = slot / StickersPerCell, local = slot % StickersPerCell;
        if (Look(slot, view).Point.Kind == PlaceKind.None) yield break;
        double[] anchor = Framed(cell, Enumerable.Range(local * 4, 4).Select(i => anchors[i] / radius).ToArray());
        for (int vertex = offsets[local]; vertex < offsets[local + 1]; vertex++)
        {
            var drawn = new double[4];
            for (int i = 0; i < 4; i++)
            {
                double centre = anchors[local * 4 + i];
                drawn[i] = (normal[i] + view.CellShrink * (centre - normal[i] + view.StickerShrink * (vertices[vertex * 4 + i] - centre))) / radius;
            }
            if (Look(cell, Framed(cell, drawn), anchor, view).Point is { Kind: not PlaceKind.None } point) yield return point;
        }
    }

    // The anchors' projection for a view the host describes (null: the view is not drawn).
    public Func<int, int, (double X, double Y)?> Projector(Func<CoreView?> view) =>
        (orbit, position) => Slot(orbit, position) is { } slot && view() is { } shown ? Place(slot, shown) : null;

    // The same for the state arrow's two ends: a position's point as the view sees it; no view is no projection.
    public Func<int, int, SeenPoint> Seer(Func<CoreView?> view) =>
        (orbit, position) => Slot(orbit, position) is { } slot && view() is { } shown ? Seen(slot, shown) : SeenPoint.None;

    // ADR-D03 C1 (D03-C-18, D03-C-02): the strip's anchors as a view draws them, in name order: each anchor's name, its
    // place in the view (0 to 1, y down, from the same projection the view's anchor layer uses) and whether it sits on a
    // piece, with the model's slot for its position (AnchorPlace; a run's dump leaves the slot out, CS M3). An anchor
    // the view does not draw is absent; with no projection none is. It reads the state and changes nothing.
    public IReadOnlyList<AnchorPlace> AnchorPlaces(SolvingState state, Func<int, int, (double X, double Y)?>? project)
    {
        var positions = new Dictionary<string, int?>(StringComparer.Ordinal)
        {
            ["target"] = state.Target, ["buffer_a"] = state.BufferA, ["buffer_b"] = state.BufferB, ["wanted"] = state.WantedAt,
        };
        if (state.Next is { } next && next.Orbit == state.Orbit && next.Piece >= 0 && next.Piece < state.Facts.Pieces)
            positions["next"] = state.Where(next.Piece);
        var drawn = StripAnchors.Of(state, project);
        return drawn.OrderBy(anchor => anchor.Key, StringComparer.Ordinal)
            .Select(anchor => new AnchorPlace(anchor.Key, anchor.Value.X, anchor.Value.Y,
                positions.TryGetValue(anchor.Key, out var position) && position is int p ? Slot(state.Orbit, p) : null, anchor.Value.OnPiece))
            .ToArray();
    }

    // A retained corner in model units, or the cap centre when the point is null. The core's cell shrink and
    // clip apply to these fixed positions, with no sticker shrink or piece pose.
    public (double X, double Y)? PlaceCellPoint(int cell, IReadOnlyList<double>? point, CoreView view)
    {
        var centre = CellCentre(cell);
        if (point == null) return In(Look(cell, centre, centre, view).Point);
        var anchor = point.Select(x => x / radius).ToArray();
        var world = anchor.Select((x, i) => centre[i] + view.CellShrink * (x - centre[i])).ToArray();
        return In(Look(cell, world, anchor, view).Point);
    }

    // A point as the core's picture places it, and whether it is at or beyond the 4D eye (or at a raw chart's own
    // pole), where the picture's place gives no true direction.
    private (SeenPoint Point, bool PastEye) Look(int cell, double[] world, double[] anchor, CoreView view)
    {
        if (view.Chart is { } chart)
        {
            var (x, y, z) = chart(cell, world);
            return (See(x, y, z, view), false);
        }
        IReadOnlyList<double> q = view.Q;
        if (view.FocusPole is { } pole)
        {
            double dot = 0; for (int i = 0; i < 4; i++) dot += anchor[i] * pole[i];
            if (view.RawSign < 0 ? -dot <= view.FocusCos : dot < view.FocusCos || dot > view.FocusCosMax) return (SeenPoint.None, false);
            q = FocusedCamera(view.Q, pole);
        }
        double[] w = Times(q, world);
        if (view.RawSign != 0)
        {
            double length = Math.Sqrt(w.Sum(x => x * x));
            double factor = 2 * view.RawSign / Math.Max(length + view.RawSign * w[3], .0001 * length);
            return (See(w[0] * factor, w[1] * factor, w[2] * factor, view), length + view.RawSign * w[3] <= .0001 * length);
        }
        double scale = view.Orthographic ? 1 : view.D4 / (view.D4 - w[3]);
        double px = w[0] * scale, py = w[1] * scale, pz = w[2] * scale;
        bool pastEye = !view.Orthographic && w[3] >= view.D4;
        if (view.Spread > 1)
        {
            var n = new double[4]; for (int i = 0; i < 4; i++) n[i] = normal[i] / radius;
            double[] c = Times(q, Framed(cell, n));
            double factor = (view.Orthographic ? 1 : view.D4 / (view.D4 - c[3])) * (view.Spread - 1);
            px += c[0] * factor; py += c[1] * factor; pz += c[2] * factor;
            pastEye |= !view.Orthographic && c[3] >= view.D4;
        }
        return (See(px, py, pz, view), pastEye);
    }

    // The 3D picture's point in the pane: no projection outside the depth range, else placed or outside the pane, with
    // the depth, which is the distance from the viewer. A placed point is exactly where the view draws it.
    private static SeenPoint See(double px, double py, double pz, CoreView view)
    {
        double z = 5 - pz;
        if (z < .05 || z > 100 || !(view.Aspect > 0)) return SeenPoint.None;
        double x = px * view.Zoom / view.Aspect / z, y = py * view.Zoom / z;
        if (!double.IsFinite(x) || !double.IsFinite(y)) return SeenPoint.None;
        if (view.PanX == 0 && view.PanY == 0)
            return new SeenPoint(Math.Abs(x) > 1 || Math.Abs(y) > 1 ? PlaceKind.Outside : PlaceKind.Placed, (x + 1) / 2, (1 - y) / 2, z);
        // A panned view: the core moves the picture by the pan and cuts it at the pane (its scissor), not at the
        // unmoved clip square, so a point shows where it lands inside the pane.
        double u = (x + 1) / 2 + view.PanX, v = (1 - y) / 2 + view.PanY;
        if (!double.IsFinite(u) || !double.IsFinite(v)) return SeenPoint.None;
        return new SeenPoint(u < 0 || u > 1 || v < 0 || v > 1 ? PlaceKind.Outside : PlaceKind.Placed, u, v, z);
    }

}

// ADR-D03 C2 (D03-C-12): Global's Hopf charts, the 20 rings and the ring sheet, as the core places a point of a cell
// (product.cpp's chart, as D02/ShellGrip.Chart ports it for the grips), from Look Lab's ring file
// (tools/looklab/fixtures/hopf-rings.json, the same file the shell sends as Global's layout): J, K, each ring's origin
// and each cell's ring and half-step. Quaternions here are (w, x, y, z), the file's order. A point is placed by its own
// cell's row; the rings turn with the view's 3D spin, the sheet lies flat. It reads the file once and changes nothing.
public sealed class HopfChart
{
    public const int Rings = 20, Cells = 600, HalfSteps = 60;
    private readonly double[] j, k;
    private readonly double[][] origins;
    private readonly int[] ringOf, halfStep;

    private HopfChart(double[] j, double[] k, double[][] origins, int[] ringOf, int[] halfStep)
    {
        this.j = j; this.k = k; this.origins = origins; this.ringOf = ringOf; this.halfStep = halfStep;
    }

    // Throws InvalidDataException (or the JSON reader's JsonException) for a file that is not a ring file of this shape.
    public static HopfChart Parse(string json)
    {
        using var document = JsonDocument.Parse(json);
        var root = document.RootElement;
        if (!root.TryGetProperty("format", out var format) || format.GetString() is not { } name || !name.Contains("hopf", StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("not a Look Lab Hopf ring file");
        double[] Numbers(JsonElement values, int count)
        {
            if (values.ValueKind != JsonValueKind.Array || values.GetArrayLength() != count) throw new InvalidDataException($"expected {count} numbers");
            return values.EnumerateArray().Select(v => v.GetDouble()).ToArray();
        }
        int[] Cellwise(string field, int below)
        {
            var values = root.GetProperty(field);
            if (values.ValueKind != JsonValueKind.Array || values.GetArrayLength() != Cells) throw new InvalidDataException($"{field}: expected {Cells} cells");
            var read = values.EnumerateArray().Select(v => v.GetInt32()).ToArray();
            if (read.Any(v => v < 0 || v >= below)) throw new InvalidDataException($"{field}: a value outside 0 to {below - 1}");
            return read;
        }
        var rings = root.GetProperty("rings");
        if (rings.ValueKind != JsonValueKind.Array || rings.GetArrayLength() != Rings) throw new InvalidDataException($"expected {Rings} rings");
        return new HopfChart(Numbers(root.GetProperty("J"), 4), Numbers(root.GetProperty("K"), 4),
            rings.EnumerateArray().Select(ring => Numbers(ring.GetProperty("origin"), 4)).ToArray(),
            Cellwise("ringOf", Rings), Cellwise("halfStep", HalfSteps));
    }

    public static HopfChart Load(string path) => Parse(File.ReadAllText(path));

    public int RingOf(int cell) => ringOf[cell];
    public int HalfStep(int cell) => halfStep[cell];

    private static double[] Times(double[] a, double[] b) => new[]
    {
        a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
        a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
        a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
        a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
    };
    private static double Dot(double[] a, IReadOnlyList<double> b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    private static double[] Conjugate(double[] q) => new[] { q[0], -q[1], -q[2], -q[3] };
    // The vector part of o q o*.
    private static double[] Turn(double[] o, double[] q) { var t = Times(Times(o, q), Conjugate(o)); return new[] { t[1], t[2], t[3] }; }
    private static double Dot3(double[] a, double[] b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

    // The chart of a view: a point of a cell (in the world, unit radius) to the core's 3D chart point. spin is the 3D
    // spin the shell sends with the rings, row-major (row r is spin[4r] to spin[4r + 2]), as GripPanes passes it.
    public Func<int, double[], (double X, double Y, double Z)> For(CorePlaces places, bool sheet, IReadOnlyList<double> spin) =>
        (cell, point) =>
        {
            int ring = ringOf[cell], half = halfStep[cell];
            double[] c = places.CellCentre(cell);
            double a = (18 - 72 * half) * Math.PI / 180;
            double[] e = Times(c, new[] { Math.Cos(a), j[1] * Math.Sin(a), j[2] * Math.Sin(a), j[3] * Math.Sin(a) });
            double x = Dot(Times(c, j), point), y = Dot(Times(e, k), point), z = Dot(Times(e, Times(j, k)), point);
            if (sheet) return (.6 * (x + .68 * (half / 2.0 - 14.75)), .6 * (y - .57 * (ring - 9.5)), .6 * z);
            double[] origin = origins[ring], first = origins[0];
            double[] basis = Turn(origin, j), n = Turn(origin, k), t = Turn(origin, Times(j, k));
            double angle = half * Math.PI / 30, cos = Math.Cos(angle), sin = Math.Sin(angle);
            var position = new double[3];
            for (int i = 0; i < 3; i++)
                position[i] = .28 * ((8.063 - z) * basis[i] + (2.62 + y) * (cos * n[i] + sin * t[i]) + x * (-sin * n[i] + cos * t[i]));
            double px = Dot3(Turn(first, k), position), py = Dot3(Turn(first, Times(j, k)), position), pz = Dot3(Turn(first, j), position);
            return (spin[0] * px + spin[1] * py + spin[2] * pz, spin[4] * px + spin[5] * py + spin[6] * pz, spin[8] * px + spin[9] * py + spin[10] * pz);
        };
}
