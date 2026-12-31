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

// ADR-D03.48 (A16; T5-Q5 (2)): one of the 11 twists of the gripped cap, as the present frame reads it. Cycle is what
// the twist does to the present marks, in the notation of the twist keys' meanings: "(123)" carries the corner of mark
// 1 to mark 2's place. A third-turn leaves one mark where it is, Fixed; a half-turn leaves none (Fixed is 0).
public sealed record GripTwist(string Cycle, int Fixed)
{
    public bool Half => Fixed == 0;
}

// ADR-D01.74/.75: keycaps and the views read the same order and its exact host bindings.
public sealed class GripFrame
{
    public const string SelectRow = "grip.select", NextRow = "grip.frame.next";
    public const string Modifier = "Ctrl";
    // A15 (CR-D03-14): the row a radial entry runs, with its path's two keys, and the radial itself, which is a command.
    public const string PathRow = "grip.frame.path", RadialRow = "grip.frame.radial";
    public const string NeedsSession = "Grip needs a live Jumble session", BadPath = "it needs a path such as 3 2: a mark from 1 to 4, then 1 to 3";
    public const string AlreadySet = "this frame is already set", NotTaken = "this cap does not take that frame";
    // A16 (CR-D03-15): the twist radial, and the table's row each of its entries runs.
    public const string TwistRadialRow = "twist.radial", AppendRow = "operation.phase.append_twist";
    public const string NeedsDraft = "it appends to the Draft, which sample data supplies here", DraftOnly = "the twist menu is for Draft, and the route is Direct";
    // The twist radial's sectors: a pair of inverse third-turns for each mark that stays, then the three half-turns.
    public static readonly IReadOnlyList<int> TwistSectors = new[] { 2, 2, 2, 2, 3 };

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

    // K2 P2: the session whose grip this was is gone, or it runs the base puzzle now. The next session gives its own.
    public void Clear()
    {
        if (!Ready) return;
        (Cap, current, orders, AdmissibleFrames) = (0, null, Array.Empty<GripOrder>(), Array.Empty<int>());
        Changed?.Invoke();
    }

    // K2: the numbers that the views draw now at `cap`'s corners 1 to 4 of its first frame, or null where they draw none of its.
    public IReadOnlyList<int>? NumbersOf(int cap) => current is { } now && Cap == cap && orders.FirstOrDefault(order => order.Frame == 0) is { } first
        ? first.Marks.OrderBy(mark => mark.Index).Select(mark => now.Marks.First(at => at.Corner == mark.Corner).Index).ToArray() : null;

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

    // What a path stands for now: the cap's ID and the frame, as the numbers they are; null when it cannot run.
    public (int Cap, int Frame)? Selection(string? argument) =>
        PathReason(argument) == null && PathOf(argument) is { Frame: int frame } ? (Cap, frame) : null;

    public const string BadSelection = "Use a cap and optional frame";

    // What grip.select's argument names, or why it names nothing. A person types a cell and, if they like, a frame 0 to
    // 11 (C151 3). The host's form is an object with the cap's ID ({"cap":150,"frame":3}). No argument, or an object
    // without a cap, is the picked cell.
    public static (int? Cap, int Frame, string? Error) Chosen(string? argument)
    {
        int? cap = null; int frame = 0;
        if (string.IsNullOrWhiteSpace(argument)) return (null, 0, null);
        if (argument.TrimStart().StartsWith('{'))
        {
            try
            {
                using JsonDocument json = JsonDocument.Parse(argument);
                foreach (JsonProperty field in json.RootElement.EnumerateObject())
                {
                    if (field.Value.ValueKind != JsonValueKind.Number || !field.Value.TryGetInt32(out int value)) return (null, 0, BadSelection);
                    if (field.Name == "cap" && value is >= 0 and < CapLayout.Caps) cap = value;
                    else if (field.Name == "frame" && value is >= 0 and < 12) frame = value;
                    else return (null, 0, BadSelection);
                }
                return (cap, frame, null);
            }
            catch (JsonException) { return (null, 0, BadSelection); }
        }
        string[] parts = argument.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        var (named, error) = CapNaming.Parse(parts[0]);
        if (error != null) return (null, 0, error);
        if (parts.Length > 2 || parts.Length == 2 && (!int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out frame) || frame is < 0 or >= 12))
            return (null, 0, BadSelection);
        return (named, frame, null);
    }

    // The Grip frame radial: a sector for each corner that can take mark 1, with the three frames that put it there.
    // An entry runs the path row with its two keys, as its palette row does (ADR-D01.20); null with no grip.
    public RadialMenu? Radial() => current == null ? null : new RadialMenu(RadialRow, "Grip frame", Paths().Select(path =>
        new RadialEntry(PathRow, path.First.ToString(CultureInfo.InvariantCulture) + " " + path.Second.ToString(CultureInfo.InvariantCulture),
            path.Present ? "Set now: 1 and 2 stay" : $"Mark {path.First} to 1, {path.MarkTwo} to 2")).ToArray(),
        current.Marks.Select(_ => current.Marks.Count - 1).ToArray());

    // ADR-D03.48 (A16): the 11 twists of the gripped cap, in the twist radial's order. A cap's rotations act on its four
    // corners as the 12 even orders, so the 11 that move something are the eight third-turns and the three half-turns.
    // The third-turns stand in inverse pairs, by the mark each pair leaves in place, from 1 to 4; the half-turns
    // stand apart, after them. Cycles are read on the present marks, so they follow the frame.
    public IReadOnlyList<GripTwist> Twists()
    {
        var twists = new List<GripTwist>();
        if (current == null || current.Marks.Count != 4) return twists;
        for (int stays = 1; stays <= 4; stays++)
        {
            int[] turns = new[] { 1, 2, 3, 4 }.Where(mark => mark != stays).ToArray();
            twists.Add(new GripTwist($"({turns[0]}{turns[1]}{turns[2]})", stays));
            twists.Add(new GripTwist($"({turns[0]}{turns[2]}{turns[1]})", stays));
        }
        foreach (int with in new[] { 2, 3, 4 })
        {
            int[] rest = new[] { 2, 3, 4 }.Where(mark => mark != with).ToArray();
            twists.Add(new GripTwist($"(1{with})({rest[0]}{rest[1]})", 0));
        }
        return twists;
    }

    // A twist as the Draft holds it on sample data: the cap, the frame its cycle is read in, and the cycle. The
    // command layer resolves these to the table row's cap and exact rotation (K2).
    public string TwistText(GripTwist twist) =>
        "twist(cap " + Cap.ToString(CultureInfo.InvariantCulture) + ", frame " + Frame.ToString(CultureInfo.InvariantCulture) + ", " + twist.Cycle + ")";

    // Why the twist radial cannot open, or null. It is offered in Draft only: `draft` says whether twists join the
    // Draft's active phase now, and is null where there is no Draft.
    public string? TwistRadialReason(bool? draft, string? argument) =>
        !Ready ? NeedsSession : draft == null ? NeedsDraft : draft == false ? DraftOnly : argument != null ? "nothing to do for " + argument : null;

    // The twist radial: an entry appends its twist to the active phase through the table's row, as a twist key does.
    public RadialMenu? TwistRadial() => Twists() is { Count: 11 } twists
        ? new RadialMenu(TwistRadialRow, "Twist", twists.Select(twist =>
            new RadialEntry(AppendRow, TwistText(twist), (twist.Half ? "Half-turn " : "Third-turn ") + twist.Cycle)).ToArray(), TwistSectors)
        : null;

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
