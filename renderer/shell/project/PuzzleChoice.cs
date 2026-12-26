using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// One of the two bodies that a new solve is chosen by (SM-07): the model's cell with the outlines of its stickers, and the
/// smallest turn of its puzzle. A nudge turns this picture and nothing else: no state, no draft and no command is behind it.
/// Lengths are in the body's own radius, x to the right, y up and z toward the viewer.
/// </summary>
internal sealed class PuzzleBody
{
    private readonly double[][] _corners, _points;
    private readonly (int A, int B)[][] _faces;
    private readonly double[] _axis;

    public PuzzleBody(string puzzle, string caption, double step, double[] axis, double[][] corners, double[][] points, (int A, int B)[][] faces) =>
        (Puzzle, Caption, Step, _axis, _corners, _points, _faces) = (puzzle, caption, step, axis, corners, points, faces);

    /// <summary>A body without its picture, for a model that cannot be read: it is still chosen by its name.</summary>
    public PuzzleBody(string puzzle, string caption) : this(puzzle, caption, 0, new double[3], Array.Empty<double[]>(), Array.Empty<double[]>(), Array.Empty<(int, int)[]>()) { }

    /// <summary>The host's name of the puzzle.</summary>
    public string Puzzle { get; }
    /// <summary>Its name on the screen.</summary>
    public string Caption { get; }
    /// <summary>The angle from one stop of the body to the next, in radians, or 0 for a body without its picture.</summary>
    public double Step { get; }
    /// <summary>How far the body is turned, in radians.</summary>
    public double Angle { get; private set; }
    public bool Drawn => _corners.Length > 0;

    public void Turn(double by) => Angle += Drawn ? by : 0;
    /// <summary>The body let go: it comes to the nearest stop.</summary>
    public void Settle() => Angle = Drawn ? Math.Round(Angle / Step) * Step : 0;
    public void Rest() => Angle = 0;

    /// <summary>The four corners of the cell as it stands now, or in its slot.</summary>
    public IReadOnlyList<double[]> Corners(bool slot = false) => _corners.Select(corner => Turned(corner, slot ? 0 : Angle)).ToArray();

    /// <summary>The edges of the cell that the viewer sees, as the ends of each line, as it stands now or in its slot.</summary>
    public IReadOnlyList<(double X, double Y)> Edges(bool slot = false)
    {
        IReadOnlyList<double[]> corners = Corners(slot);
        var ends = new List<(double, double)>();
        for (int a = 0; a < corners.Count; a++)
            for (int b = a + 1; b < corners.Count; b++)
                // An edge belongs to the two faces that lie opposite the other two corners.
                if (Enumerable.Range(0, corners.Count).Any(face => face != a && face != b && Seen(corners[face])))
                    ends.AddRange(new[] { (corners[a][0], corners[a][1]), (corners[b][0], corners[b][1]) });
        return ends;
    }

    /// <summary>The outlines of the stickers that the viewer sees, as the ends of each line.</summary>
    public IReadOnlyList<(double X, double Y)> Lines()
    {
        IReadOnlyList<double[]> corners = Corners();
        double[][] points = _points.Select(point => Turned(point, Angle)).ToArray();
        return Enumerable.Range(0, _faces.Length).Where(face => Seen(corners[face])).SelectMany(face => _faces[face])
            .SelectMany(line => new[] { (points[line.A][0], points[line.A][1]), (points[line.B][0], points[line.B][1]) }).ToArray();
    }

    // A face looks away from the corner that lies opposite it. One that stands on its edge to the viewer is not seen.
    private static bool Seen(double[] opposite) => opposite[2] < -1e-6;

    private double[] Turned(double[] v, double angle)
    {
        double[] k = _axis, across = PuzzleChoice.Cross(k, v);
        double cos = Math.Cos(angle), sin = Math.Sin(angle), along = PuzzleChoice.Dot(k, v) * (1 - cos);
        return Enumerable.Range(0, 3).Select(i => v[i] * cos + across[i] * sin + k[i] * along).ToArray();
    }
}

/// <summary>
/// The choice of the puzzle on the question of a new solve (SM-07; the owner's pick H4.1): the Standard body falls back into its
/// slot at every stop, the Jumbling one can stand askew in it. The body that the solver nudges is the one that is chosen. The
/// choice itself is the question's (<see cref="SessionLifecycle.Choose"/>).
/// </summary>
internal sealed class PuzzleChoice
{
    public const string StandardWord = "Standard", JumblingWord = "Jumbling";
    // Two vertices of the pinned mesh this near are one: its rounding is a hundredth of this, and its nearest two lie four times as far.
    private const double Near = 1e-4;

    private PuzzleChoice(PuzzleBody standard, PuzzleBody jumbling) => (Bodies, Chosen) = (new[] { standard, jumbling }, standard);

    /// <summary>Standard, then Jumbling.</summary>
    public IReadOnlyList<PuzzleBody> Bodies { get; }
    public PuzzleBody Chosen { get; private set; }
    /// <summary>The solver chose, or a body turned.</summary>
    public event Action? Changed;

    /// <summary>A question begins: both bodies stand in their slots, and the puzzle that it proposes is chosen.</summary>
    public void Begin(string puzzle)
    {
        foreach (PuzzleBody body in Bodies) body.Rest();
        Chosen = Bodies.First(body => body.Puzzle == puzzle);
        Changed = null;
    }

    public void Choose(PuzzleBody body) { Chosen = body; Changed?.Invoke(); }
    /// <summary>The pointer turns a body by an angle, and chooses it.</summary>
    public void Turn(PuzzleBody body, double by) { body.Turn(by); Choose(body); }
    /// <summary>The pointer lets a body go.</summary>
    public void Settle(PuzzleBody body) { body.Settle(); Changed?.Invoke(); }
    /// <summary>A key turns a body by whole stops, and chooses it.</summary>
    public void Step(PuzzleBody body, int stops) { body.Settle(); Turn(body, stops * body.Step); }

    /// <summary>The two bodies of the pinned model: the cell and its stickers from the mesh, Standard's turn from the puzzle's
    /// definition, and Jumbling's from the record of the twist menu. A body whose data cannot be read has no picture, and
    /// <paramref name="why"/> says it for the log.</summary>
    public static PuzzleChoice Load(string? assets, string? menu, out string? why)
    {
        PuzzleBody standard = new(SessionLifecycle.Standard, StandardWord), jumbling = new(SessionLifecycle.Jumbling, JumblingWord);
        why = null;
        try
        {
            var cell = new Cell(assets ?? throw new InvalidDataException("no assets folder is named"));
            standard = cell.Body(standard, new[] { cell.Turn });
            jumbling = cell.Body(jumbling, MenuTurns(menu ?? throw new InvalidDataException("no twist menu is named")));
        }
        // A picture never stops the question.
        catch (Exception ex) { why = ex.Message; }
        return new PuzzleChoice(standard, jumbling);
    }

    internal static double Dot(double[] a, double[] b)
    {
        double sum = 0;
        for (int i = 0; i < a.Length; i++) sum += a[i] * b[i];
        return sum;
    }
    internal static double[] Cross(double[] a, double[] b) => new[] { a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0] };
    private static double Length(double[] v) => Math.Sqrt(Dot(v, v));
    // v and so much of another vector.
    private static double[] Plus(double[] v, double[] other, double by) => v.Select((x, i) => x + by * other[i]).ToArray();
    private static double[] Unit(double[] v) => v.Select(x => x / Length(v)).ToArray();
    private static double[] Without(double[] v, double[] unit) => Plus(v, unit, -Dot(v, unit));
    private static double[] Row(int at) => Enumerable.Range(0, 4).Select(i => i == at ? 1.0 : 0).ToArray();
    // A direction of the four that is square to these units, which are square to one another.
    private static double[] Beside(params double[][] units) => Unit(Enumerable.Range(0, 4).Select(i => units.Aggregate(Row(i), Without)).OrderByDescending(Length).First());

    // The turns of the menu about the base cell, each entry (a + b√5) / c.
    private static double[][][] MenuTurns(string file)
    {
        using var record = JsonDocument.Parse(File.ReadAllBytes(file));
        JsonElement menu = record.RootElement.GetProperty("menu");
        if (menu.GetProperty("identity").GetString() != PinnedMenu.Identity) throw new InvalidDataException("the twist menu is not the pinned one");
        return menu.GetProperty("base").EnumerateArray().Select(item => item.GetProperty("matrix").EnumerateArray().Select(row => row.EnumerateArray()
            .Select(entry => (entry[0].GetInt64() + entry[1].GetInt64() * Math.Sqrt(5)) / entry[2].GetInt64()).ToArray()).ToArray()).ToArray();
    }

    /// <summary>The model's base cell in a frame of three axes: up is the corner that the definition's smallest turn keeps, and
    /// another corner is toward the viewer.</summary>
    private sealed class Cell
    {
        private readonly double[] _pole;
        private readonly double[][] _frame, _corners, _points;
        private readonly (int A, int B)[][] _faces;

        /// <summary>The definition's smallest turn of the cell.</summary>
        public double[][] Turn { get; }

        public Cell(string folder)
        {
            using var manifest = JsonDocument.Parse(File.ReadAllText(Path.Combine(folder, "manifest.json")));
            JsonElement listed = manifest.RootElement.GetProperty("files");
            byte[] Read(string name)
            {
                byte[] bytes = File.ReadAllBytes(Path.Combine(folder, name));
                return string.Equals(Convert.ToHexString(SHA256.HashData(bytes)), listed.GetProperty("assets/" + name).GetString(), StringComparison.OrdinalIgnoreCase) ? bytes
                    : throw new InvalidDataException(name + ": SHA-256 differs from the manifest");
            }
            using var mesh = JsonDocument.Parse(Read("mesh.json"));
            int[] offsets = mesh.RootElement.GetProperty("offsets").EnumerateArray().Select(x => x.GetInt32()).ToArray();
            _pole = Unit(mesh.RootElement.GetProperty("normal").EnumerateArray().Select(x => x.GetDouble()).ToArray());
            byte[] floats = Read("mesh_vertices.f32");
            double[][] vertices = Enumerable.Range(0, floats.Length / 16).Select(vertex => Without(Enumerable.Range(0, 4)
                .Select(i => (double)BinaryPrimitives.ReadSingleLittleEndian(floats.AsSpan(vertex * 16 + i * 4, 4))).ToArray(), _pole)).ToArray();
            Turn = Defined(Encoding.UTF8.GetString(Read("puzzle_definition.txt")));

            // The cell is a tetrahedron, so its corners are its farthest points.
            var corners = new List<double[]>();
            foreach (double[] vertex in vertices.OrderByDescending(Length))
            {
                if (corners.All(corner => Length(Plus(corner, vertex, -1)) > .1 * Length(vertex))) corners.Add(vertex);
                if (corners.Count == 4) break;
            }
            double radius = Length(corners[0]);
            double[] axis = Axis(Turn), up = Unit(corners.OrderByDescending(corner => Math.Abs(Dot(corner, axis))).First());
            double[] toward = Unit(Without(corners.First(corner => Dot(corner, up) < 0), up));
            _frame = new[] { Beside(_pole, up, toward), up, toward };
            double[] Placed(double[] vertex) => _frame.Select(direction => Dot(vertex, direction) / radius).ToArray();
            _corners = corners.Select(Placed).ToArray();
            (_points, _faces) = Outlines(vertices.Select(Placed).ToArray(), offsets, _corners);
        }

        // What the faces of the cell show: of each sticker on a face, the lines that only one of its triangles has.
        private static (double[][] Points, (int A, int B)[][] Faces) Outlines(double[][] vertices, int[] offsets, double[][] corners)
        {
            var points = new List<double[]>();
            var known = new Dictionary<(double, double, double), int>();
            int Point(double[] at)
            {
                (double, double, double) key = (Math.Round(at[0] / Near), Math.Round(at[1] / Near), Math.Round(at[2] / Near));
                if (known.TryGetValue(key, out int point)) return point;
                points.Add(at);
                return known[key] = points.Count - 1;
            }
            (int, int)[][] faces = corners.Select(opposite =>
            {
                double depth = corners.Min(corner => Dot(corner, opposite)) + Near;
                var lines = new HashSet<(int, int)>();
                for (int sticker = 0; sticker + 1 < offsets.Length; sticker++)
                {
                    var sides = new Dictionary<(int, int), int>();
                    for (int t = offsets[sticker]; t < offsets[sticker + 1]; t += 3)
                    {
                        if (Dot(vertices[t], opposite) > depth || Dot(vertices[t + 1], opposite) > depth || Dot(vertices[t + 2], opposite) > depth) continue;
                        int[] ends = { Point(vertices[t]), Point(vertices[t + 1]), Point(vertices[t + 2]) };
                        if (ends.Distinct().Count() < 3) continue;
                        for (int side = 0; side < 3; side++)
                        {
                            (int a, int b) = (ends[side], ends[(side + 1) % 3]);
                            (int, int) key = (Math.Min(a, b), Math.Max(a, b));
                            sides[key] = sides.GetValueOrDefault(key) + 1;
                        }
                    }
                    lines.UnionWith(sides.Where(side => side.Value == 1).Select(side => side.Key));
                }
                return lines.ToArray();
            }).ToArray();
            return (points.ToArray(), faces);
        }

        /// <summary>A body of this cell that turns by the smallest of these turns, about the axis that is nearest to upright: a drag to
        /// the right then turns its near side to the right.</summary>
        public PuzzleBody Body(PuzzleBody plain, IReadOnlyList<double[][]> turns)
        {
            if (turns.Any(turn => Length(Plus(turn.Select(row => Dot(row, _pole)).ToArray(), _pole, -1)) > Near)) throw new InvalidDataException("a turn does not keep the cell");
            double step = turns.Select(Angle).Where(angle => angle > Near).Min();
            double[] axis = turns.Where(turn => Math.Abs(Angle(turn) - step) < Near).Select(turn => _frame.Select(direction => Dot(direction, Axis(turn))).ToArray())
                .Select(about => about[1] < 0 ? about.Select(x => -x).ToArray() : about).OrderByDescending(about => about[1]).First();
            return new PuzzleBody(plain.Puzzle, plain.Caption, step, axis, _corners, _points, _faces);
        }

        // A turn that keeps the cell has the trace 2 + 2 cos.
        private static double Angle(double[][] turn) => Math.Acos(Math.Clamp((turn.Select((row, i) => row[i]).Sum() - 2) / 2, -1, 1));

        // The axis of a turn by less than half a circle, in either direction.
        private double[] Axis(double[][] turn)
        {
            double[] a = Beside(_pole), b = Beside(_pole, a), c = Beside(_pole, a, b);
            double Skew(double[] to, double[] from) => Dot(to, turn.Select(row => Dot(row, from)).ToArray()) - Dot(from, turn.Select(row => Dot(row, to)).ToArray());
            return Unit(new[] { (a, Skew(c, b)), (b, Skew(a, c)), (c, Skew(b, a)) }.Aggregate(new double[4], (sum, part) => Plus(sum, part.Item1, part.Item2)));
        }

        // The puzzle's definition gives each twist as two mirrors, the first of which is applied first.
        private static double[][] Defined(string definition)
        {
            double[] Mirrored(double[] v, double[] mirror) => Plus(v, mirror, -2 * Dot(v, mirror) / Dot(mirror, mirror));
            double[][] Matrix(string twist)
            {
                double[][] mirrors = twist.Split('/').Select(mirror => mirror.Split(',').Select(x => double.Parse(x, CultureInfo.InvariantCulture)).ToArray()).ToArray();
                double[][] columns = Enumerable.Range(0, 4).Select(i => mirrors.Aggregate(Row(i), Mirrored)).ToArray();
                return Enumerable.Range(0, 4).Select(i => columns.Select(column => column[i]).ToArray()).ToArray();
            }
            string twists = definition.Split('\n').Select(line => line.Trim()).First(line => line.StartsWith("Twists ", StringComparison.Ordinal));
            return twists.Split(' ').Skip(1).Select(Matrix).OrderBy(Angle).First();
        }
    }
}
