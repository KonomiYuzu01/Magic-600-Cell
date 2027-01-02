using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The signs of the styles, styles/<id>/icons.json (docs/progress/1.0/k2-style-format.md, section 10): one drawing in strokes for each meaning, full
// from 20 pixels on and simple below. A file is taken whole or refused whole, with one clause that says why; what a style does not say comes from the
// style that it falls back to, and at last from `plain`. A meaning that nobody has drawn has no sign, and whoever shows it writes its label instead.

public enum SignInk { Ink, Second, Part, Ground }
// The six kinds of command, each with its own shape of ground; the signs of error, warning, notice and done; those of mathematics; and all others.
public enum SignKind { None, History, Library, Script, Look, Preview, Protect, Sign, Glyph }
public enum SignEnds { Butt, Square, Round }
public enum SignCorner { Miter, Bevel, Round }

public readonly record struct SignPoint(double X, double Y)
{
    public double To(SignPoint other) => Math.Sqrt((X - other.X) * (X - other.X) + (Y - other.Y) * (Y - other.Y));
    public static SignPoint On(SignPoint centre, double radius, double degrees) => new(centre.X + radius * Math.Cos(degrees * Math.PI / 180), centre.Y + radius * Math.Sin(degrees * Math.PI / 180));
}

// A piece of a way: straight where the radius is 0, else from one angle to another, clockwise where the second is the larger.
public readonly record struct SignSeg(SignPoint From, SignPoint To, SignPoint Centre, double Radius, double A0, double A1)
{
    public static SignSeg Line(SignPoint from, SignPoint to) => new(from, to, default, 0, 0, 0);
    public static SignSeg Arc(SignPoint centre, double radius, double a0, double a1) => new(SignPoint.On(centre, radius, a0), SignPoint.On(centre, radius, a1), centre, radius, a0, a1);
    // Whether an arc goes through an angle.
    public bool Meets(double degrees) { double span = Math.Abs(A1 - A0), at = ((A1 > A0 ? degrees - A0 : A0 - degrees) % 360 + 360) % 360; return span >= 360 || at <= span + 1e-6 || at >= 360 - 1e-6; }
}

// One stroke or one filled place. Pen: null for that of the file.
public sealed record SignShape(SignInk Ink, bool Fill, bool Closed, double? Pen, IReadOnlyList<SignSeg> Way);
public sealed record StyleSign(SignKind Kind, IReadOnlyList<SignShape> Full, IReadOnlyList<SignShape> Simple);
// A sign as a style draws it at one of the two steps: everything that the press needs.
public sealed record SignDrawing(string Meaning, SignKind Kind, double Grid, double Pen, SignEnds Ends, SignCorner Corner, IReadOnlyList<SignShape> Shapes);

public sealed class SignFile
{
    public string Id { get; private init; } = "";
    public double? Grid { get; private init; }
    public double? SimpleGrid { get; private init; }
    // In units of its own grid.
    public double? Pen { get; private init; }
    public double? SimplePen { get; private init; }
    public SignEnds? Ends { get; private init; }
    public SignCorner? Corner { get; private init; }
    public IReadOnlyDictionary<string, StyleSign> Signs { get; private init; } = new Dictionary<string, StyleSign>();
    // The most characters or bytes that a file may have; the three that are drawn have half of it.
    public const int Most = 1024 * 1024;

    private static readonly string[] Names = { "format", "version", "id", "grid", "simpleGrid", "pen", "simplePen", "ends", "corner", "signs" };
    private static FormatException No(string why) => new(why);

    // The text of the file in the folder `id`. Only `plain` has to say everything; any other style says what differs.
    public static SignFile Read(string id, string text)
    {
        if (text.Length > Most) throw No($"its file is larger than {Most / 1024} KB"); if (text.Trim().Length == 0) throw No("its file is empty");
        JsonDocument document; try { document = JsonDocument.Parse(text); } catch (JsonException error) { throw No($"its file is broken at line {(error.LineNumber ?? 0) + 1}"); }
        using (document)
        {
            Dictionary<string, JsonElement> root = Map(document.RootElement, "the file");
            if (Word(root, "format", "the file") is var format && format != "magic600-style-icons") throw No($"its format is {format} and not magic600-style-icons");
            if (!root.TryGetValue("version", out JsonElement said) || said.ValueKind != JsonValueKind.Number || !said.TryGetInt32(out int version)) throw No("it does not say its version");
            if (version != 1) throw No($"it is of version {version}, and this program reads version 1"); if (Word(root, "id", "the file") is var own && own != id) throw No($"it calls itself {own}");
            if (root.Keys.FirstOrDefault(key => !Names.Contains(key)) is { } strange) throw No($"a file of signs has no {strange}");
            double? Size(string key, double least, double most) => root.TryGetValue(key, out JsonElement value) ? Number(value, key, least, most) : null;
            T? One<T>(string key) where T : struct, Enum => root.ContainsKey(key) ? Of<T>(Word(root, key, "the file"), key) : null;
            var file = new SignFile { Id = id, Grid = Size("grid", 8, 64), SimpleGrid = Size("simpleGrid", 8, 64), Pen = Size("pen", .25, 8), SimplePen = Size("simplePen", .25, 8), Ends = One<SignEnds>("ends"), Corner = One<SignCorner>("corner") };
            if (id == PlainStyle.Id && Names.FirstOrDefault(key => !root.ContainsKey(key)) is { } lacks) throw No($"it does not say its {lacks}");
            var signs = new Dictionary<string, StyleSign>(StringComparer.Ordinal);
            foreach (var (name, value) in root.TryGetValue("signs", out JsonElement all) ? Map(all, "signs") : new())
            {
                Dictionary<string, JsonElement> says = Map(value, name); if (says.Keys.FirstOrDefault(key => key is not ("kind" or "mirror" or "full" or "simple")) is { } odd) throw No($"the sign {name} has no {odd}");
                SignKind kind = !says.TryGetValue("kind", out JsonElement of) ? throw No($"{name} does not say its kind") : of.ValueKind == JsonValueKind.Null ? SignKind.None : Of<SignKind>(Word(says, "kind", name), name);
                signs.Add(name, new StyleSign(kind, Shapes(says, "full", name, file.Grid), Shapes(says, "simple", name, file.SimpleGrid)));
            }
            return new SignFile { Id = id, Grid = file.Grid, SimpleGrid = file.SimpleGrid, Pen = file.Pen, SimplePen = file.SimplePen, Ends = file.Ends, Corner = file.Corner, Signs = signs };
        }
    }

    // The strokes of one drawing, in their order. grid: null where the file does not say it, and then it is that of a family, which has at most 64.
    private static IReadOnlyList<SignShape> Shapes(Dictionary<string, JsonElement> says, string step, string name, double? grid)
    {
        string where = $"{name}.{step}"; if (!says.TryGetValue(step, out JsonElement list) || list.ValueKind != JsonValueKind.Array) throw No($"{name} has no drawing {step}"); double most = grid ?? 64;
        var all = new List<SignShape>(); var way = new List<SignSeg>(); SignPoint? at = null, start = null; double? pen = null; var ink = SignInk.Ink; int count = 0;
        void Open() { if (way.Count > 0) all.Add(new SignShape(ink, false, false, pen, way.ToArray())); way.Clear(); at = start = null; }
        foreach (JsonElement one in list.EnumerateArray())
        {
            if (++count > 400) throw No($"{where} has more than 400 strokes"); Dictionary<string, JsonElement> stroke = Map(one, where); double N(string key, double least, double top) => stroke.TryGetValue(key, out JsonElement value) ? Number(value, where, least, top) : throw No($"a stroke of {where} has no {key}");
            SignInk with = Of<SignInk>(Word(stroke, "ink", where), where); double? own = stroke.ContainsKey("pen") ? N("pen", .25, 8) : null;
            switch (Word(stroke, "op", where))
            {
                case "move": Open(); (at, pen, ink) = (new SignPoint(N("x", 0, most), N("y", 0, most)), own, with); start = at; break;
                case "line": { var to = new SignPoint(N("x", 0, most), N("y", 0, most)); way.Add(SignSeg.Line(at ?? throw No($"a line of {where} begins nowhere"), to)); at = to; break; }
                case "arc":
                {
                    double a0 = N("a0", -720, 720), a1 = N("a1", -720, 720); if (a0 == a1 || Math.Abs(a1 - a0) > 360) throw No($"an arc of {where} goes from {a0} to {a1} degrees");
                    SignSeg arc = SignSeg.Arc(new SignPoint(N("cx", 0, most), N("cy", 0, most)), N("r", .25, most / 2), a0, a1);
                    // An arc goes on where the way ends, or begins a new one.
                    if (at is not { } last || last.To(arc.From) > .05) { Open(); (start, pen, ink) = (arc.From, own, with); }
                    way.Add(arc); at = arc.To; break;
                }
                case "close" or "fill":
                {
                    if (way.Count == 0 || at is not { } end || start is not { } first) throw No($"{where} closes a way that there is not"); if (end.To(first) > .05) way.Add(SignSeg.Line(end, first));
                    all.Add(new SignShape(with, Word(stroke, "op", where) == "fill", true, pen, way.ToArray())); way.Clear(); at = start = null; break;
                }
                case "dot": Open(); all.Add(new SignShape(with, true, true, null, new[] { SignSeg.Arc(new SignPoint(N("x", 0, most), N("y", 0, most)), N("r", .25, most / 2), 0, 360) })); break;
                case var op: throw No($"{where} has the stroke {op}, which there is not");
            }
        }
        Open(); return all.Count > 0 ? all : throw No($"{where} draws nothing");
    }

    // ----- JSON -----

    private static Dictionary<string, JsonElement> Map(JsonElement value, string name)
    {
        if (value.ValueKind != JsonValueKind.Object) throw No($"{name} is no list of names and values"); var map = new Dictionary<string, JsonElement>(StringComparer.Ordinal);
        foreach (JsonProperty one in value.EnumerateObject()) if (!map.TryAdd(one.Name, one.Value)) throw No($"{one.Name} is repeated in {name}");
        return map;
    }
    private static string Word(Dictionary<string, JsonElement> map, string key, string name) => map.TryGetValue(key, out JsonElement value) && value.ValueKind == JsonValueKind.String && value.GetString() is { Length: > 0 } text ? text : throw No($"{name} does not say its {key}");
    private static double Number(JsonElement value, string name, double least, double most) => value.ValueKind == JsonValueKind.Number && value.TryGetDouble(out double number) && number >= least && number <= most ? number : throw No(FormattableString.Invariant($"{name} has a number that is not from {least} to {most}"));
    // By its name in small letters, and never by its number.
    private static T Of<T>(string word, string name) where T : struct, Enum { foreach (T one in Enum.GetValues<T>()) if (one.ToString().ToLowerInvariant() == word && !word.Equals("none", StringComparison.Ordinal)) return one; throw No($"{name} has {word}, which there is not"); }
}

// Who looks a sign up: the style's own, or its family's, or that of `plain`. It never throws, and says each fault once. For the window's own thread.
public sealed class SignBook
{
    // From this size on a sign is drawn in full.
    public const int FullFrom = 20;
    // The size of a sign that fills its key: 16 on a key of 24 and 22 on one of 38 (GRAPHITE.4), and between and beyond in step with them. `own` is the
    // size that the sign has by itself, for which a key of one and a half is made; it is never drawn smaller than that.
    public static int InKey(double key, int own) => key > own * 1.5 ? (int)Math.Round(own + (key - own * 1.5) * 6 / 14) : own;
    private readonly Func<string, string?> open; private readonly Action<string> report; private readonly Dictionary<string, SignFile?> files = new(StringComparer.Ordinal);
    private readonly Dictionary<(string Styles, string Meaning, bool Full), SignDrawing?> drawn = new(); private readonly HashSet<string> said = new(StringComparer.Ordinal);

    // open: the text of a file by its path under styles/, or null where there is none. Each is asked for once.
    public SignBook(Func<string, string?> open, Action<string> report) { this.open = open; this.report = report; }
    public static SignBook In(string design, Action<string> report) => new(path =>
    {
        // A file of any size is measured before it is read.
        var file = new FileInfo(Path.Combine(design, "styles", path)); return !file.Exists ? null : file.Length > SignFile.Most ? throw new FormatException($"its file is larger than {SignFile.Most / 1024} KB") : File.ReadAllText(file.FullName);
    }, report);

    // styles: the style that is on and those that it falls back to, its own first and `plain` left out. Null: nobody has drawn it.
    public SignDrawing? Of(string meaning, int size, IReadOnlyList<string>? styles = null)
    {
        bool full = size >= FullFrom; var key = (styles is { Count: > 0 } ? string.Join("/", styles) : "", meaning, full); if (drawn.TryGetValue(key, out SignDrawing? had)) return had;
        SignFile[] all = (styles ?? Array.Empty<string>()).Append(PlainStyle.Id).Select(FileOf).OfType<SignFile>().ToArray(); int at = Array.FindIndex(all, file => file.Signs.ContainsKey(meaning));
        // Where plain cannot be read that has been said, and not once more for each of its signs.
        if (at < 0) { if (FileOf(PlainStyle.Id) != null) Say($"The sign {meaning} has no drawing, and its label stands in its place"); return drawn[key] = null; }
        double Grid(int from) => all.Skip(from).Select(file => full ? file.Grid : file.SimpleGrid).FirstOrDefault(grid => grid != null) ?? (full ? 24 : 16);
        StyleSign sign = all[at].Signs[meaning]; double grid = Grid(at); int pen = Array.FindIndex(all, file => (full ? file.Pen : file.SimplePen) != null);
        // A pen counts on the grid of the style that says it.
        double thick = pen < 0 ? grid / 16 : (full ? all[pen].Pen : all[pen].SimplePen)!.Value * grid / Grid(pen);
        return drawn[key] = new SignDrawing(meaning, sign.Kind, grid, thick, all.FirstOrDefault(file => file.Ends != null)?.Ends ?? default, all.FirstOrDefault(file => file.Corner != null)?.Corner ?? default, full ? sign.Full : sign.Simple);
    }

    // Whether there is one, without a word about it.
    public bool Has(string meaning, IReadOnlyList<string>? styles = null) => (styles ?? Array.Empty<string>()).Append(PlainStyle.Id).Any(style => FileOf(style)?.Signs.ContainsKey(meaning) == true);

    private SignFile? FileOf(string id)
    {
        if (files.TryGetValue(id, out SignFile? had)) return had; files[id] = null;
        try { if (open(id + "/icons.json") is { } text) return files[id] = SignFile.Read(id, text); else if (id == PlainStyle.Id) Say("The signs of plain are missing, and their labels stand in their place"); }
        catch (Exception error) { Say($"The signs of {id} cannot be used, and {(id == PlainStyle.Id ? "their labels" : "those of its family")} stand in their place: {(error is FormatException ? error.Message : error.GetType().Name + ": " + error.Message).Split('\n')[0].Trim().TrimEnd('.')}"); }
        return null;
    }
    private void Say(string sentence) { if (said.Add(sentence)) Safe.Raise(report, sentence); }
}
