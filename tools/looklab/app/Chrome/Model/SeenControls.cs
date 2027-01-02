using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;

namespace Magic600.Chrome;

// What stands on the screen, by name, for a scripted walk through the real window (renderer/shell/walk.py): with M600_PLACES=<file> the
// window writes there what can be pressed or read now, and a walk then names a control instead of a pixel. Ui/ControlWatch.cs reads the
// window; what is a name, what is covered and when the file is written stands here. Without the variable nothing of this runs.

public static class PlacesSwitch
{
    public const string Variable = "M600_PLACES";
    public const string InAUnit = "a unit of a solver run plays", InACopy = "this is a practice copy's window", NoFile = "the variable names no file in a folder that is there";

    // The file to write, or why there is none although one was asked for. Both null: nobody asked.
    public static (string? File, string? Why) Asked(Func<string, string?> env)
    {
        if (env(Variable) is not { Length: > 0 } file) return (null, null);
        // Whoever plays a unit sees the window and nothing else. The private record's variable counts too, whatever the other one says.
        if (env(UnitSignals.Variable) is { Length: > 0 } || env("M600_EVIDENCE") is { Length: > 0 }) return (null, InAUnit);
        // Two processes would write one file.
        if (env("M600_PRACTICE") is { Length: > 0 }) return (null, InACopy);
        return Path.IsPathFullyQualified(file) && Path.GetFileName(file).Length > 0 && Directory.Exists(Path.GetDirectoryName(file)) ? (file, null) : (null, NoFile);
    }
}

// A box in the pixels of a window. Right and Bottom are the first pixels outside.
public readonly record struct ScreenBox(double Left, double Top, double Right, double Bottom)
{
    public static readonly ScreenBox Everywhere = new(double.NegativeInfinity, double.NegativeInfinity, double.PositiveInfinity, double.PositiveInfinity);
    public double Width => Right - Left;
    public double Height => Bottom - Top;
    // Less than this of a control is no sight of it: nobody reads or hits it.
    public const double Least = 4;
    public bool InSight => Width >= Least && Height >= Least;
    public bool Has(double x, double y) => x >= Left && x < Right && y >= Top && y < Bottom;
    public ScreenBox And(ScreenBox other) => new(Math.Max(Left, other.Left), Math.Max(Top, other.Top), Math.Min(Right, other.Right), Math.Min(Bottom, other.Bottom));
    public ScreenBox With(ScreenBox other) => new(Math.Min(Left, other.Left), Math.Min(Top, other.Top), Math.Max(Right, other.Right), Math.Max(Bottom, other.Bottom));
}

// What a control does with the pointer: lets it through, takes it and tells the one around it, or takes it alone.
public enum Takes { Nothing, Tells, Alone }

// Every control of one window that is drawn now, each after the one around it, as they are drawn. So it can be said whose a press at a point
// would be, for any point and as often as needed (the engine's own question is PointerAt, which asks the whole window each time).
public sealed class ScreenBoxes
{
    private readonly record struct One(int Around, ScreenBox Box, ScreenBox Cut, Takes Takes, bool Over, Func<double, double, bool>? Own);
    private readonly List<One> all = new();
    public int Count => all.Count;

    // around: the number of the control that it stands in, or -1. cut: what those around it leave of it. over: it lies over everything else,
    // wherever it stands (the engine's top level). own: which points are its own, where that is not its box.
    public int Add(int around, ScreenBox box, ScreenBox cut, Takes takes, bool over = false, Func<double, double, bool>? own = null)
    {
        over |= around >= 0 && all[around].Over;
        all.Add(new One(around, box, cut, takes, over, own));
        return all.Count - 1;
    }

    // The control that has this point, or -1.
    public int At(double x, double y)
    {
        foreach (bool over in new[] { true, false })
            for (int i = all.Count - 1; i >= 0; i--)
                if (all[i] is var one && one.Over == over && one.Takes != Takes.Nothing && one.Cut.Has(x, y) && (one.Own?.Invoke(x, y) ?? one.Box.Has(x, y))) return i;
        return -1;
    }

    // Whether a press there comes to this control: it has the point, or what has it tells the one around it, up to this one.
    public bool Reaches(int control, double x, double y)
    {
        for (int i = At(x, y); i >= 0; i = all[i].Around)
        {
            if (i == control) return true;
            if (all[i].Takes == Takes.Alone) return false;
        }
        return false;
    }

    // Where to press it: the middle of what is seen of it, or the first of a few other points that are its own. Null: it is covered.
    public (int X, int Y)? Press(int control, ScreenBox sight, Func<double, double, bool>? also = null)
    {
        foreach (double down in Shares) foreach (double along in Shares)
        {
            int x = (int)Math.Floor(sight.Left + sight.Width * along), y = (int)Math.Floor(sight.Top + sight.Height * down);
            // The pixel's middle is what the pointer has.
            if (sight.Has(x + .5, y + .5) && Reaches(control, x + .5, y + .5) && also?.Invoke(x + .5, y + .5) != false) return (x, y);
        }
        return null;
    }
    private static readonly double[] Shares = { .5, .25, .75, .1, .9 };
}

// One thing that can be pressed or read now. Part: the part of the window that it stands in, by its id (Parts), or the name of the sheet that lies over
// them. Around: the rows of a list that it stands in, such as "entry.7". Own: its name there. Row: the row of the command table that it runs.
public sealed record SeenControl(string Part, string Kind, string Own, ScreenBox At)
{
    public IReadOnlyList<string> Around { get; init; } = Array.Empty<string>();
    public string? Row { get; init; }
    public string Words { get; init; } = "";
    // Whether it is something to press, and where: null for what can be pressed and is covered.
    public bool Presses { get; init; }
    public (int X, int Y)? Press { get; init; }
    public bool Enabled { get; init; } = true;
    public bool Focused { get; init; }
    public bool? On { get; init; }
    // How it stands, in one word: a lock is closed, open, not known or wrong.
    public string? Is { get; init; }
    public int Window { get; init; }
    public string Name => ControlNames.Of(Part, Around, Own);
}

public static class ControlNames
{
    // What the program itself calls things by (SetMeta): a control with one of these has a name by it, and what stands in it has that name before its own.
    public static readonly IReadOnlyList<string> Marks = Array.AsReadOnly(new[]
    {
        "workspace", "dock_panel", "pane", "document", "entry", "branch", "move", "layout", "library_record", "library_branch", "cell", "widget", "section", "scope", "severity", "problem", "task", "program",
        "package", "mount", "bind", "capability", "solve", "context", "key", "orbit", "research_row", "research_action", "research_folder_file", "slot", "row", "console",
    });

    // The name that somebody gave a node, or null. The engine calls a node without one "@Button@12", and the second of one name "@StepsLast@3".
    public static string? Given(string node, string kind)
    {
        if (!node.StartsWith('@')) return node.Length == 0 || node == kind ? null : node;
        int end = node.IndexOf('@', 1); string name = end < 0 ? node[1..] : node[1..end];
        return name.Length == 0 || name == kind ? null : name;
    }

    // A name in code begins small here; the name of an orbit ("O06") stays as it is.
    public static string Small(string name) => name.Length > 1 && char.IsLower(name[1]) ? char.ToLowerInvariant(name[0]) + name[1..] : name;

    // "StepsLast" in the part "steps" is "steps.last", and the row "history.show" in "history" stays as it is. It depends on nothing else on the screen.
    public static string Of(string part, IReadOnlyList<string> around, string own)
    {
        string name = own;
        if (own.StartsWith(part, StringComparison.OrdinalIgnoreCase) && own.Length > part.Length && own[part.Length] is var next)
        {
            if (next is '.' or '_') name = own[(part.Length + 1)..];
            else if (char.IsUpper(next) || char.IsDigit(next)) name = own[part.Length..];
        }
        if (name.Length == 0) name = own;
        if (!own.Contains('.') && !own.Contains(' ')) name = Small(name);
        return string.Join(".", new[] { part }.Concat(around).Append(name));
    }

    // Words as they stand there, in one line. The letters of the font of icons are signs and no words.
    public static string Words(string text)
    {
        var words = new StringBuilder();
        foreach (Rune rune in text.EnumerateRunes())
        {
            if (Rune.GetUnicodeCategory(rune) == UnicodeCategory.PrivateUse) continue;
            if (Rune.IsWhiteSpace(rune) || Rune.IsControl(rune)) { if (words.Length > 0 && words[^1] != ' ') words.Append(' '); }
            else words.Append(rune.ToString());
        }
        return words.ToString().Trim();
    }

    // The rows of a list that a part draws itself (PartLines), in their order: a layer by its name, a step by its place from 0 (as the points of the parts
    // say it, Parts.HasPoint), and every other row by its key. What only says more of a row has the row's name first.
    public static IReadOnlyList<string> Rows(IReadOnlyList<PartLine> rows)
    {
        var named = new Dictionary<string, string>(StringComparer.Ordinal); var all = new string[rows.Count]; int step = 0;
        for (int i = 0; i < rows.Count; i++)
        {
            PartLine row = rows[i]; string? of = (row.Of as LockOf)?.Key ?? (row.Of as StepOf)?.Id;
            if (of != null && row.Key == of) named[of] = row.Of switch { LockOf { Layer: true } => "layer." + (row.Tip ?? of), LockOf => "orbit." + (row.Tip ?? of), StepOf { Loose: false } => "step." + (step++).ToString(CultureInfo.InvariantCulture), _ => Plain(row.Key) };
            all[i] = of == null || !named.TryGetValue(of, out string? name) ? Plain(row.Key) : row.Key == of ? name
                // The menu of a step has the same acts as the row itself.
                : row.Key.StartsWith(of + "/", StringComparison.Ordinal) ? name + (row.Of is StepOf ? ".menu." : ".") + Plain(row.Key[(of.Length + 1)..]) : Plain(row.Key);
        }
        return all;
    }
    private static string Plain(string key) => key.Replace('/', '.');

    public static string? Word(SwitchSign sign) => sign switch { SwitchSign.On => "closed", SwitchSign.Off => "open", SwitchSign.NotKnown => "not known", SwitchSign.Wrong => "wrong", _ => null };
}

// A window of the program: its number among those of now, the system's handle of it and its size.
public sealed record SeenWindow(long Handle, int Width, int Height);

// The list as the file has it, one thing a line.
public static class ControlList
{
    public const string Format = "magic600-places-1";

    public static string Write(IReadOnlyList<SeenControl> all, IReadOnlyList<SeenWindow> windows, int process)
    {
        var twice = all.GroupBy(one => one.Name, StringComparer.Ordinal).Where(group => group.Count() > 1).Select(group => group.Key).ToHashSet(StringComparer.Ordinal);
        var text = new StringBuilder();
        text.Append("\"process\":").Append(process).Append(",\"windows\":").Append(Json(json =>
        {
            json.WriteStartArray();
            foreach (SeenWindow one in windows) { json.WriteStartArray(); json.WriteNumberValue(one.Handle); json.WriteNumberValue(one.Width); json.WriteNumberValue(one.Height); json.WriteEndArray(); }
            json.WriteEndArray();
        })).Append(",\"places\":[");
        for (int i = 0; i < all.Count; i++) text.Append(i == 0 ? "\n" : ",\n").Append(Json(json => Write(json, all[i], twice.Contains(all[i].Name))));
        return text.Append("\n]}\n").ToString();
    }

    private static void Write(Utf8JsonWriter json, SeenControl one, bool twice)
    {
        json.WriteStartObject();
        json.WriteString("name", one.Name); if (one.Row != null) json.WriteString("row", one.Row);
        json.WriteString("part", one.Part); json.WriteString("kind", one.Kind); json.WriteString("words", one.Words);
        json.WriteStartArray("at"); foreach (double edge in new[] { one.At.Left, one.At.Top, one.At.Width, one.At.Height }) json.WriteNumberValue((int)Math.Round(edge)); json.WriteEndArray();
        if (one.Press is { } at) { json.WriteStartArray("press"); json.WriteNumberValue(at.X); json.WriteNumberValue(at.Y); json.WriteEndArray(); }
        else if (one.Presses) json.WriteBoolean("covered", true);
        json.WriteBoolean("enabled", one.Enabled); json.WriteBoolean("focused", one.Focused);
        if (one.On is { } on) json.WriteBoolean("on", on);
        if (one.Is != null) json.WriteString("is", one.Is);
        if (one.Window != 0) json.WriteNumber("window", one.Window);
        // Two have this name, so it names neither. Whoever presses by it has to hear of that.
        if (twice) json.WriteBoolean("twice", true);
        json.WriteEndObject();
    }

    private static string Json(Action<Utf8JsonWriter> write)
    {
        using var held = new MemoryStream();
        using (var json = new Utf8JsonWriter(held, new JsonWriterOptions { Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping })) write(json);
        return Encoding.UTF8.GetString(held.ToArray());
    }
}

// The file. It is written beside and then put in its place in one step, so that whoever reads it has a whole list, and only when the list is another one.
public sealed class ControlFile
{
    public const double Every = .2;
    private readonly string path; private readonly Action<string, byte[]> put;
    private double? looked; private string? written;
    // How many lists were written. Each says its number, so that a walk knows a new one.
    public int Count { get; private set; }

    public ControlFile(string path, Action<string, byte[]>? put = null) => (this.path, this.put) = (path, put ?? Put);

    // Whether it is time to look at the window again. now: seconds of a clock that only goes on.
    public bool Due(double now)
    {
        if (looked is { } last && now - last < Every) return false;
        looked = now; return true;
    }

    // Writes the list if it is another one. False: it is the one that stands there, or somebody reads the file just now; then the next look writes it.
    public bool Offer(string list)
    {
        if (list == written) return false;
        try { put(path, Encoding.UTF8.GetBytes($"{{\"format\":\"{ControlList.Format}\",\"n\":{(Count + 1).ToString(CultureInfo.InvariantCulture)},{list}")); }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return false; }
        written = list; Count++; return true;
    }

    private static void Put(string path, byte[] list)
    {
        string beside = path + ".new";
        File.WriteAllBytes(beside, list); File.Move(beside, path, true);
    }
}
