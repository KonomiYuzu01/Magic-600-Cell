using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

public sealed record GripMark(int Index, string Label, int Corner, IReadOnlyList<double> Point);
public sealed record GripKey(string Chord, ulong Item, string Meaning);
public sealed record GripOrder(int Frame, IReadOnlyList<GripMark> Marks, IReadOnlyList<GripKey> Keys);

// ADR-D03.47 (A15; T5-Q4 (1); D03-L-10 (part), D03-C-16): one two-key path of the Grip frame radial. First (1 to 4) is
// the present mark of the corner that takes mark 1. Second (1 to 3) counts the three other present marks in ascending
// order and names the one whose corner takes mark 2 (MarkTwo); it does not name a turn of the other three. Frame is
// the frame those two corners fix, or null when the cap does not take it. Present marks the frame that is set now.
public sealed record GripPath(int First, int Second, int MarkTwo, int? Frame, bool Present);

// ADR-D01.74/.75: keycaps and the views read the same order and its exact host bindings.
public sealed class GripFrame
{
    public const string SelectRow = "grip.select", NextRow = "grip.frame.next";
    public const string Modifier = "Ctrl";
    // A15 (CR-D03-14): the row a radial entry runs, with its path's two keys, and the radial itself, which is a command.
    public const string PathRow = "grip.frame.path", RadialRow = "grip.frame.radial";
    public const string NeedsSession = "Grip needs a live Jumble session", BadPath = "it needs a path such as 3 2: a mark from 1 to 4, then 1 to 3";
    public const string AlreadySet = "this frame is already set", NotTaken = "this cap does not take that frame";

    private IReadOnlyList<GripOrder> orders = Array.Empty<GripOrder>();
    private GripOrder? current;

    public int Cap { get; private set; }
    public int Frame => current?.Frame ?? 0;
    public bool Ready => current != null;
    public IReadOnlyList<GripMark> Marks => current?.Marks ?? Array.Empty<GripMark>();
    public IReadOnlyList<GripKey> KeyMeanings => current?.Keys ?? Array.Empty<GripKey>();
    public IReadOnlyList<int> AdmissibleFrames { get; private set; } = Array.Empty<int>();
    public int? NextFrame => orders.FirstOrDefault(o => o.Frame > Frame)?.Frame ?? orders.FirstOrDefault()?.Frame;

    public event Action? Changed;

    public GripKey? Key(string chord) => KeyMeanings.FirstOrDefault(key => key.Chord == chord);

    public bool Next() => NextFrame is int next && Set(next);
    public bool Set(int frame) => Set(Cap, frame, orders);

    public bool Set(int cap, int frame, IReadOnlyList<GripOrder> available)
    {
        if (available.FirstOrDefault(order => order.Frame == frame) is not { } chosen) return false;
        if (Ready && Cap == cap && Frame == frame) return false;
        orders = Array.AsReadOnly(available.OrderBy(order => order.Frame).ToArray());
        AdmissibleFrames = Array.AsReadOnly(orders.Select(order => order.Frame).ToArray());
        (Cap, current) = (cap, chosen);
        Changed?.Invoke();
        return true;
    }

    // The 12 paths, by their first key and then their second. A path resolves through the group and not through a
    // place in a list: its frame is the one whose marks 1 and 2 sit on the two corners the path names, wherever that
    // frame stands among the cap's frames. Two corners fix one frame, so each frame has exactly one path, and the
    // present frame's is 1 1. The keys name present marks, so the same keys name another frame after a change.
    public IReadOnlyList<GripPath> Paths()
    {
        var paths = new List<GripPath>();
        if (current == null) return paths;
        foreach (GripMark one in current.Marks.OrderBy(mark => mark.Index))
        {
            int second = 0;
            foreach (GripMark two in current.Marks.Where(mark => mark.Index != one.Index).OrderBy(mark => mark.Index))
            {
                GripOrder? to = orders.FirstOrDefault(order => CornerOf(order, 1) == one.Corner && CornerOf(order, 2) == two.Corner);
                paths.Add(new GripPath(one.Index, ++second, two.Index, to?.Frame, to != null && to.Frame == current.Frame));
            }
        }
        return paths;
    }

    private static int? CornerOf(GripOrder order, int mark) => order.Marks.FirstOrDefault(m => m.Index == mark)?.Corner;

    // The path an argument names ("3 2"), or null: two digits, and a path of the present frame.
    private GripPath? PathOf(string? argument)
    {
        string[] keys = (argument ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (keys.Length != 2 || keys[0].Length != 1 || keys[1].Length != 1 || keys[0][0] is < '1' or > '9' || keys[1][0] is < '1' or > '9') return null;
        int first = keys[0][0] - '0', second = keys[1][0] - '0';
        return Paths().FirstOrDefault(path => path.First == first && path.Second == second);
    }

    // Why a path cannot run now, or null. The present frame's path says that it is already set.
    public string? PathReason(string? argument) =>
        !Ready ? NeedsSession : PathOf(argument) is not { } path ? BadPath : path.Present ? AlreadySet : path.Frame == null ? NotTaken : null;

    // What a path stands for now, as the argument of grip.select (the cap, then the frame); null when it cannot run.
    public string? Selection(string? argument) =>
        PathReason(argument) == null && PathOf(argument) is { Frame: int frame }
            ? Cap.ToString(CultureInfo.InvariantCulture) + " " + frame.ToString(CultureInfo.InvariantCulture) : null;

    // The Grip frame radial: a sector for each corner that can take mark 1, with the three frames that put it there.
    // An entry runs the path row with its two keys, as its palette row does (ADR-D01.20); null with no grip.
    public RadialMenu? Radial() => current == null ? null : new RadialMenu(RadialRow, "Grip frame", Paths().Select(path =>
        new RadialEntry(PathRow, path.First.ToString(CultureInfo.InvariantCulture) + " " + path.Second.ToString(CultureInfo.InvariantCulture),
            path.Present ? "Set now: 1 and 2 stay" : $"Mark {path.First} to 1, {path.MarkTwo} to 2")).ToArray(), Math.Max(1, current.Marks.Count - 1));

    public bool Set(JsonElement report)
    {
        var cap = report.GetProperty("cap").GetInt32();
        var frame = report.GetProperty("frame").GetInt32();
        if (Ready && cap == Cap) return Set(frame);
        var available = report.GetProperty("frames").EnumerateArray()
            .Where(row => !row.TryGetProperty("reason", out _)).Select(ReadOrder).ToArray();
        return Set(cap, frame, Array.AsReadOnly(available));
    }

    private static GripOrder ReadOrder(JsonElement row)
    {
        var marks = row.GetProperty("marks").EnumerateArray().Select(mark => new GripMark(
            mark.GetProperty("index").GetInt32(), mark.GetProperty("label").GetString()!, mark.GetProperty("corner").GetInt32(),
            Array.AsReadOnly(mark.GetProperty("point").EnumerateArray().Select(q =>
                (q[0].GetDouble() + Math.Sqrt(5) * q[1].GetDouble()) / q[2].GetDouble()).ToArray()))).ToArray();
        var keys = row.GetProperty("keys").EnumerateArray().Select(key => new GripKey(
            key.GetProperty("chord").GetString()!, key.GetProperty("item").GetUInt64(), key.GetProperty("meaning").GetString()!)).ToArray();
        return new GripOrder(row.GetProperty("frame").GetInt32(), Array.AsReadOnly(marks), Array.AsReadOnly(keys));
    }

    public void Dump(Utf8JsonWriter json)
    {
        json.WriteNumber("cap", Cap);
        json.WriteNumber("frame", Frame);
        json.WriteStartArray("admissible_frames");
        foreach (int frame in AdmissibleFrames) json.WriteNumberValue(frame);
        json.WriteEndArray();
        json.WriteStartArray("marks");
        foreach (var mark in Marks)
        {
            json.WriteStartObject();
            json.WriteNumber("index", mark.Index);
            json.WriteString("label", mark.Label);
            json.WriteNumber("corner", mark.Corner);
            json.WriteEndObject();
        }
        json.WriteEndArray();
        json.WriteStartArray("keys");
        foreach (var key in KeyMeanings)
        {
            json.WriteStartObject();
            json.WriteString("chord", key.Chord);
            json.WriteNumber("item", key.Item);
            json.WriteString("meaning", key.Meaning);
            json.WriteEndObject();
        }
        json.WriteEndArray();
    }

    // D02 carries the existing selection row and adds a label-only frame step. Both use the draft row shape.
    public static IReadOnlyList<string> AddDraftRows(CommandRegistry registry, string text)
    {
        using var doc = JsonDocument.Parse(text);
        if (!doc.RootElement.TryGetProperty("grip", out var rows)) return Array.Empty<string>();
        var draft = CommandRegistry.FromTable(JsonSerializer.Serialize(new { commands = rows }));
        foreach (string id in draft.Order)
            if (id != SelectRow || !registry.Commands.ContainsKey(id)) registry.Add(draft.Commands[id]);
        return draft.Order;
    }
}
