using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// The bench of the styles, without Godot (docs/progress/1.0/k2-style-format.md, row S3 and section 7): which parts there are, where each of
// their states and sizes stands on a page, where a passed drawing shows the part, what the times of its frames are worth, and what two
// pictures have different. What draws is Ui/Style/Bench/; who runs it is Live/K2BenchUi.cs, by tools/looklab/bench.py.

// One entry of the parts file: what it can be, and what each style says of it.
public sealed record BenchPart(string Id, string Name, string Kind, string? Seat, string? Kin, IReadOnlyList<PartStates> States, IReadOnlyList<TextRole> Words,
    PartSize Least, PartSize Wants, IReadOnlyList<string> Moves, string Today, IReadOnlyDictionary<string, string> Says)
{
    // Ten, as the parts file names them.
    public static readonly IReadOnlyList<PartStates> Ten = Array.AsReadOnly(new[] { PartStates.Rest, PartStates.Hover, PartStates.Pressed, PartStates.Chosen, PartStates.Focus, PartStates.Disabled, PartStates.Waiting, PartStates.Wrong, PartStates.Locked, PartStates.Busy });
    // Nothing of the window is larger than the window.
    private static readonly PartSize Window = new(1920, 1080);

    // The states that the part never takes; the page says so instead of showing nothing.
    public IEnumerable<PartStates> Never => Ten.Where(one => !States.Contains(one));

    // Its least size, the one that it wants, and half again as much, in pixels at this text size. What fills the window has no third.
    public IReadOnlyList<PartSize> Sizes(double scale)
    {
        PartSize at(PartSize size, double by) => new((int)Math.Ceiling(size.Width * by * scale), (int)Math.Ceiling(size.Height * by * scale));
        var large = new PartSize(Math.Max(Wants.Width, Math.Min(Window.Width, (int)(Wants.Width * 1.5))), Math.Max(Wants.Height, Math.Min(Window.Height, (int)(Wants.Height * 1.5))));
        return new[] { at(Least, 1), at(Wants, 1), at(large, 1) }.Distinct().ToArray();
    }
}

// Where a still shows a part: the sheet by its name, and the place in it, or null for the whole sheet. Of says whose place it is.
public sealed record BenchDrawing(string Sheet, PaneRect? At, string Of);

public sealed class BenchParts
{
    public IReadOnlyList<BenchPart> All { get; }
    private readonly Dictionary<string, BenchPart> byId; private readonly Dictionary<string, string> drawings = new(StringComparer.Ordinal); private readonly List<Still> stills = new();
    private sealed record Still(string Style, string Sheet, IReadOnlyDictionary<string, PaneRect> Places);

    private BenchParts(IReadOnlyList<BenchPart> all) { All = all; byId = all.ToDictionary(one => one.Id, StringComparer.Ordinal); }
    public BenchPart Of(string id) => byId.TryGetValue(id, out BenchPart? part) ? part : throw new FormatException($"the parts file has no part {id}");
    public IReadOnlyCollection<string> Styles => drawings.Keys;
    public string DrawingOf(string style) => drawings[style];

    // `text` is docs/progress/1.0/k2-style-parts.json.
    public static BenchParts Read(string text)
    {
        using JsonDocument file = JsonDocument.Parse(text); JsonElement root = file.RootElement;
        if (root.GetProperty("format").GetString() != "magic600-style-parts") throw new FormatException("this is no file of the parts");
        static string[] names(JsonElement list) => list.EnumerateArray().Select(one => one.GetString()!).ToArray();
        static PartSize size(JsonElement says, PartSize other) => says.ValueKind == JsonValueKind.Array ? new PartSize(says[0].GetInt32(), says[1].GetInt32()) : other;
        var all = new List<BenchPart>();
        foreach (JsonElement one in root.GetProperty("parts").EnumerateArray())
        {
            string kind = one.GetProperty("kind").GetString()!;
            // What has no size of its own lies on something else; it is shown on a piece of the window.
            PartSize least = size(one.GetProperty("least"), kind is "layer" or "scene" ? new PartSize(480, 270) : new PartSize(200, 120)), wants = size(one.GetProperty("wants"), new PartSize(least.Width * 3 / 2, least.Height * 3 / 2));
            all.Add(new BenchPart(one.GetProperty("id").GetString()!, one.GetProperty("name").GetString()!, kind, one.GetProperty("seat").GetString(), one.GetProperty("kin").GetString(),
                names(one.GetProperty("states")).Select(State).ToArray(), names(one.GetProperty("text")).Select(role => Enum.Parse<TextRole>(role, true)).ToArray(), least, wants, names(one.GetProperty("moves")), one.GetProperty("today").GetString()!,
                one.GetProperty("styles").EnumerateObject().Where(says => says.Value.ValueKind == JsonValueKind.String).ToDictionary(says => says.Name, says => says.Value.GetString()!, StringComparer.Ordinal)));
        }
        var parts = new BenchParts(all);
        foreach (JsonElement style in root.GetProperty("styles").EnumerateArray()) parts.drawings[style.GetProperty("id").GetString()!] = style.GetProperty("drawing").GetString()!;
        foreach (JsonElement plan in root.GetProperty("plans").EnumerateArray())
        {
            if (!plan.TryGetProperty("drawn", out JsonElement drawn) || drawn.ValueKind != JsonValueKind.Object) continue;
            static PaneRect rect(JsonElement at) => new(at[0].GetInt32(), at[1].GetInt32(), at[2].GetInt32(), at[3].GetInt32());
            Dictionary<string, PaneRect> seats = drawn.GetProperty("places").EnumerateObject().ToDictionary(at => at.Name, at => rect(at.Value), StringComparer.Ordinal), places = new(StringComparer.Ordinal);
            if (plan.TryGetProperty("beside", out JsonElement beside)) foreach (JsonProperty at in beside.EnumerateObject()) if (at.Value.TryGetProperty("place", out JsonElement place) && place.ValueKind == JsonValueKind.Array) places[at.Name] = rect(place);
            void Walk(JsonElement node)
            {
                foreach (string way in new[] { "row", "col" }) if (node.TryGetProperty(way, out JsonElement inner)) foreach (JsonElement share in inner.EnumerateArray()) Walk(share[1]);
                if (!node.TryGetProperty("seat", out JsonElement seat)) return;
                foreach (string part in names(node.GetProperty("parts"))) if (!places.ContainsKey(part) && (seats.TryGetValue(part, out PaneRect at) || seats.TryGetValue(seat.GetString()!, out at))) places[part] = at;
            }
            Walk(plan.GetProperty("tree"));
            if (plan.TryGetProperty("third", out JsonElement third) && third.ValueKind == JsonValueKind.Object && third.TryGetProperty("drawn", out JsonElement further)) places.TryAdd(Parts.Further, rect(further));
            parts.stills.Add(new Still(plan.GetProperty("style").GetString()!, plan.GetProperty("jumble").GetBoolean() ? "jumble" : plan.GetProperty("room").GetString()!.ToLowerInvariant(), places));
        }
        return parts;
    }

    private static PartStates State(string name) => Enum.Parse<PartStates>(name, true);

    // The place of the part in a still of the style; of the part that it is a detail of; of those whose form it follows; at last the sheet of the
    // controls in their states. Null for a style without drawings, as plain.
    public BenchDrawing? Drawing(string style, string id)
    {
        if (!drawings.ContainsKey(style)) return null;
        var asked = new HashSet<string>(StringComparer.Ordinal);
        for (string? at = id; at != null && asked.Add(at) && !at.StartsWith("el.", StringComparison.Ordinal); at = byId.GetValueOrDefault(at)?.Kin)
            for (string one = at; ; one = one[..one.LastIndexOf('.')])
            {
                if (stills.FirstOrDefault(still => still.Style == style && still.Places.ContainsKey(one)) is { } still) return new BenchDrawing(still.Sheet, still.Places[one], one);
                if (one.LastIndexOf('.') < 0) break;
            }
        return new BenchDrawing("forms", null, id);
    }

    // The names that a still can have in the folder of the drawings.
    public static IEnumerable<string> Files(string drawing, string sheet) => (sheet == "forms" ? new[] { "forms", "states" } : new[] { sheet }).SelectMany(name => new[] { $"{drawing}-{name}.png", $"{drawing}-{name}-1920.png" });

    // The parts that a list of names means: "el.*", "steps", or nothing for all.
    public IReadOnlyList<BenchPart> Some(IReadOnlyList<string> names)
    {
        if (names.Count == 0) return All;
        foreach (string name in names) if (!All.Any(part => Means(name, part.Id))) throw new FormatException($"the parts file has no part {name}");
        return All.Where(part => names.Any(name => Means(name, part.Id))).ToArray();
    }
    private static bool Means(string name, string id) => name.EndsWith('*') ? id.StartsWith(name[..^1], StringComparison.Ordinal) : id == name;
}

// One state in one size, and its place on the sheet; the word for the state stands above it.
public readonly record struct BenchPlace(PartStates State, int Size, PaneRect At);
// A sheet of a page. A part with large states has several.
public sealed record BenchSheet(int Width, int Height, IReadOnlyList<BenchPlace> Cells, PaneRect? Drawing);

public static class BenchPage
{
    public const int Wide = 1900, Head = 64, Word = 18, Gap = 14, High = 6000, Beside = 620;

    // Each size begins a line, and its states follow each other in rows. `drawing`: its size, when there is one; it stands at the right of the first sheet.
    public static IReadOnlyList<BenchSheet> Lay(BenchPart part, double scale, PartSize? drawing = null)
    {
        IReadOnlyList<PartSize> sizes = part.Sizes(scale); int widest = sizes.Max(size => size.Width), side = drawing == null ? 0 : Beside + Gap, room = Math.Max(Wide - side, widest + 2 * Gap);
        var sheets = new List<BenchSheet>(); var cells = new List<BenchPlace>(); int x = Gap, y = Head, row = 0;
        PaneRect? shown = drawing is { } still && Math.Min(1, Math.Min((double)Beside / still.Width, 900.0 / still.Height)) is var by ? new PaneRect(room + Gap, Head + Word, (int)(still.Width * by), (int)(still.Height * by)) : null;
        void End() { PaneRect? beside = sheets.Count == 0 ? shown : null; sheets.Add(new BenchSheet(room + (beside == null ? 0 : side), Math.Max(y + row + Gap, beside == null ? 0 : beside.Value.Y + beside.Value.Height + Gap), cells.ToArray(), beside)); cells.Clear(); x = Gap; y = Head; row = 0; }
        for (int i = 0; i < sizes.Count; i++)
        {
            int high = sizes[i].Height + Word + Gap; x = Gap; y += row; row = 0;
            foreach (PartStates state in part.States)
            {
                if (x > Gap && x + sizes[i].Width + Gap > room) { x = Gap; y += row; row = 0; }
                if (y > Head && y + high > High) End();
                cells.Add(new BenchPlace(state, i, new PaneRect(x, y + Word, sizes[i].Width, sizes[i].Height))); x += sizes[i].Width + Gap; row = Math.Max(row, high);
            }
        }
        End(); return sheets;
    }
}

// The times of the frames of one movement that ran several times, in milliseconds. The machine has other work too: a frame that is long in one
// run is long for a reason of its own, and only what is long at the same step in most runs belongs to the movement.
public sealed class BenchTimes
{
    // The frame of a screen with 120 pictures a second, which the owner's drawings move at.
    public const double Frame = 8.3;
    private readonly List<double[]> runs = new();
    public void Add(IEnumerable<double> run) => runs.Add(run.ToArray());
    public int Runs => runs.Count;
    public int Frames => runs.Sum(run => run.Length);
    public double Median => Middle(runs.SelectMany(run => run));
    public double Average => Frames == 0 ? 0 : runs.Sum(run => run.Sum()) / Frames;
    public double Longest => runs.SelectMany(run => run).DefaultIfEmpty().Max();
    public int Over => runs.Sum(run => run.Count(one => one > Frame));
    // The 99th percentile: of a hundred frames, one is longer.
    public double Late { get { double[] all = runs.SelectMany(run => run).OrderBy(one => one).ToArray(); return all.Length == 0 ? 0 : all[(all.Length * 99 + 99) / 100 - 1]; } }
    // One run in the middle of all: each of its frames is the median of that step.
    public IReadOnlyList<double> Own => runs.Count == 0 ? Array.Empty<double>() : Enumerable.Range(0, runs.Max(run => run.Length)).Select(at => Middle(runs.Where(run => at < run.Length).Select(run => run[at]))).ToArray();
    public double OwnLongest => Own.DefaultIfEmpty().Max();
    public int OwnOver => Own.Count(one => one > Frame);

    public static double Middle(IEnumerable<double> values) { double[] all = values.OrderBy(one => one).ToArray(); return all.Length == 0 ? 0 : all.Length % 2 == 1 ? all[all.Length / 2] : (all[all.Length / 2 - 1] + all[all.Length / 2]) / 2; }
}

// What two pictures of one size have different: how many pixels, by how much at most in one of the four numbers, and where.
public readonly record struct BenchDifference(int Pixels, int Most, PaneRect At)
{
    public static BenchDifference Of(ReadOnlySpan<byte> one, ReadOnlySpan<byte> other, int width)
    {
        if (one.Length != other.Length || width < 1 || one.Length % (width * 4) != 0) throw new ArgumentException("two pictures of one size are compared");
        int pixels = 0, most = 0, left = int.MaxValue, top = int.MaxValue, right = -1, bottom = -1;
        for (int i = 0; i < one.Length; i += 4)
        {
            if (one.Slice(i, 4).SequenceEqual(other.Slice(i, 4))) continue;
            for (int c = 0; c < 4; c++) most = Math.Max(most, Math.Abs(one[i + c] - other[i + c]));
            int x = i / 4 % width, y = i / 4 / width; pixels++; left = Math.Min(left, x); right = Math.Max(right, x); top = Math.Min(top, y); bottom = Math.Max(bottom, y);
        }
        return new BenchDifference(pixels, most, pixels == 0 ? default : new PaneRect(left, top, right - left + 1, bottom - top + 1));
    }
}

// What a run of the bench is asked for, from one line: "style=paper theme=paper parts=el.*,steps text=1,1.5 out=<folder> accepted=<folder> drawings=<folder> beside=graphite costs=1 frame=1 show=1".
// `beside`: whose drawing stands there, when it is not the style's own, as for plain or a style that is only begun.
public sealed record BenchAsks(string Style, string? Theme, IReadOnlyList<string> Parts, IReadOnlyList<double> Text, string? Out, string? Accepted, string? Drawings, string? Beside, bool Costs, bool Frame, bool Show)
{
    // `plays`: the page of the plays, and how fast they go there: 1, or a tenth of it (Live/K2PlaysUi.cs).
    public double? Plays { get; init; }
    // `built`: the look that is built into the code, which the file of plain must match.
    public const string Built = "built-in";
    // A path may have spaces: a word belongs to the value before it.
    public static BenchAsks Read(string line)
    {
        var says = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (Match one in Regex.Matches(line, @"(?<=^|\s)([a-z]+)=(.*?)(?=\s+[a-z]+=|\s*$)", RegexOptions.CultureInvariant)) if (!says.TryAdd(one.Groups[1].Value, one.Groups[2].Value)) throw new FormatException($"the bench is told {one.Groups[1].Value} twice");
        string[] known = { "style", "theme", "parts", "text", "out", "accepted", "drawings", "beside", "costs", "frame", "show", "plays" };
        if (says.Keys.FirstOrDefault(key => !known.Contains(key)) is { } not) throw new FormatException($"the bench knows no {not}, only {string.Join(", ", known)}");
        if (line.Trim().Length > 0 && says.Count == 0) throw new FormatException($"the bench cannot read: {line.Trim()}");
        string? text(string key) => says.GetValueOrDefault(key) is { Length: > 0 } value ? value : null; string[] list(string key) => text(key)?.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries) ?? Array.Empty<string>();
        double[] sizes = list("text").Select(one => double.TryParse(one, NumberStyles.Float, CultureInfo.InvariantCulture, out double size) && size is >= .5 and <= 3 ? size : throw new FormatException($"{one} is no text size")).ToArray();
        return new BenchAsks(text("style") ?? PlainStyle.Id, text("theme"), list("parts"), sizes.Length > 0 ? sizes : new[] { 1, 1.5 }, text("out"), text("accepted"), text("drawings"), text("beside"), text("costs") == "1", text("frame") == "1", text("show") == "1") { Plays = text("plays") is not { } pace ? null : double.TryParse(pace, NumberStyles.Float, CultureInfo.InvariantCulture, out double fast) && fast is >= .05 and <= 1 ? fast : throw new FormatException($"{pace} is no speed of a play") };
    }
}
