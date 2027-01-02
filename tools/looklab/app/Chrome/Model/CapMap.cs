using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Num = Magic600.Chrome.Numeral;

namespace Magic600.Chrome;

// The cap map's classes (ADR-D02.14), exclusive and exhaustive, from certified and completed rim rows only: a cap
// without one is pending, never guessed.
public enum CapClass { Pending, Blocked, Closed, AtFloor, AboveFloor }

// The ring-sheet arrangement (B8, cap-layout.json): 20 rows of 30 caps, each row a Hopf ring, cap c being cell c of
// the model; row neighbours are face neighbours and the columns are cyclic.
public sealed class CapLayout
{
    public const int Rows = 20, Columns = 30, Caps = Rows * Columns;
    private readonly int[,] grid = new int[Rows, Columns];
    private readonly (int Row, int Column)[] place = new (int, int)[Caps];

    public int At(int row, int column) => grid[row, ((column % Columns) + Columns) % Columns];
    public (int Row, int Column) Of(int cap) => place[cap];

    // The acceptance run of 8 December 2026 (A10), amended 24 December 2026: a click by text names a cap map cell by
    // its cell name, "C92" or "cap C92", as a rail cell is named by its id; the cell still draws its N_c.
    public static int? Clicked(string text)
    {
        string named = text.Trim(' ', '\t');
        if (named.StartsWith("cap ", StringComparison.OrdinalIgnoreCase)) named = named.Substring(4);
        return CapNaming.Typed(named);
    }

    public static CapLayout Read(string text)
    {
        using JsonDocument document = JsonDocument.Parse(text);
        JsonElement rows = document.RootElement.GetProperty("rows");
        if (rows.GetArrayLength() != Rows) throw new FormatException("a cap layout has 20 rows");
        var layout = new CapLayout();
        var seen = new bool[Caps];
        int r = 0;
        foreach (JsonElement row in rows.EnumerateArray())
        {
            if (row.GetArrayLength() != Columns) throw new FormatException("a cap layout row has 30 caps");
            int j = 0;
            foreach (JsonElement cell in row.EnumerateArray())
            {
                int cap = cell.GetInt32();
                if (cap < 0 || cap >= Caps || seen[cap]) throw new FormatException("a cap layout is a bijection onto the 600 caps");
                seen[cap] = true; layout.grid[r, j] = cap; layout.place[cap] = (r, j); j++;
            }
            r++;
        }
        return layout;
    }
}

// How many pieces block the named cap (its u, ADR-D02.22). The host's observation says only that a cap is blocked, so the window
// asks for the count at the cap that the solver named, once at each state; the same question is asked until its answer is there.
// Tracks an in-flight limit:1 straddler count query so CapFactsModel and CapStraddlers share the host's one worker
// without cancelling each other (W5.8).
public sealed class CapStraddlerFlight
{
    public (JumbleHead Head, int Cap)? Active { get; internal set; }
    public bool Busy(JumbleHead? at, int? named) => at != null && named is int cap && Active is { } a && a.Head == at && a.Cap == cap;
    public void Clear() => Active = null;
}

public interface ICapDetailHost : ILiveHost
{
    CapFactsModel? Facts { get; }
    CapStraddlerFlight? Flight { get; }
}

public static class CapStraddlers
{
    public const string AtLimit = "the exact check stopped at its limit";
    private const string NoReason = "the host gives no reason";

    // True when the named cap has its count, or the reason why it has none, from now on.
    public static bool Follow(LiveJumble now, int? named, ILiveHost host) =>
        host is ICapDetailHost coordinated ? Follow(now, named, host, coordinated.Facts, coordinated.Flight) : Follow(now, named, host, null, null);

    public static bool Follow(LiveJumble now, int? named, ILiveHost host, CapFactsModel? facts, CapStraddlerFlight? flight = null)
    {
        JumbleHead? head = now.Facts != null ? new JumbleHead(now.Opening, now.Revision, now.Digest) : null;
        if (flight != null && (head == null || named is not int c0 || (flight.Active is { } active && (active.Head != head || active.Cap != c0))))
            flight.Clear();
        if (now.Facts is not { Caps: var caps } || named is not int cap || caps.Class(cap) != CapClass.Blocked || caps.Counted(cap))
        {
            flight?.Clear();
            return false;
        }
        // W5.8: where the open Straddlers fact already holds this head and cap's count, take it without re-asking.
        if (head != null && facts?.StraddlerCountFor(head, cap) is { } known)
        {
            flight?.Clear();
            caps.Count(cap, known.U, known.Why);
            return true;
        }
        bool inFlight = flight != null && head != null && flight.Busy(head, cap);
        // W5.8: wait if CapFactsModel is in flight on any query, or wants Straddlers for this cap (unless we are already in flight).
        if (!inFlight && head != null && facts != null && (facts.InFlight || facts.WantsStraddlers(head, cap)))
            return false;
        (Numeral U, string? Why)? count;
        bool pending = false;
        try { count = Read(host.Detail(FormattableString.Invariant($"{{\"kind\":\"straddlers\",\"cap\":{cap},\"limit\":1}}")), now, cap, out pending); }
        catch (Exception wrong) when (wrong is JsonException or KeyNotFoundException or InvalidOperationException or FormatException) { count = (Num.Undefined, "the answer cannot be read"); }
        if (count is not { } found)
        {
            if (flight != null) flight.Active = pending && head != null ? (head, cap) : null;
            return false;
        }
        flight?.Clear();
        caps.Count(cap, found.U, found.Why);
        return true;
    }

    // Null while the answer is on its way, or is of another cap or another state.
    private static (Numeral U, string? Why)? Read(string? answer, LiveJumble now, int cap, out bool pending)
    {
        pending = false;
        if (answer == null) return (Num.Undefined, "the host refused the question");
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement, key = root.GetProperty("key");
        string? state = root.GetProperty("state").GetString();
        if (state == "off" || key.GetProperty("cap").GetInt32() != cap || key.GetProperty("digest").GetString() != now.Digest
            || root.GetProperty("revision").GetUInt64() != now.Revision) return null;
        if (state == "pending") { pending = true; return null; }
        if (state == "cancelled") return null;
        return state switch
        {
            "complete" => (Num.Of(root.GetProperty("result").GetProperty("total").GetInt64()), null),
            "cut_off" => (Num.Incomplete, AtLimit),
            "refused" => (Num.Undefined, RowWords.Plain(root.GetProperty("refusal").GetProperty("message").GetString()) ?? NoReason),
            "failed" => (Num.Undefined, RowWords.Plain(root.GetProperty("message").GetString()) ?? NoReason),
            _ => throw new FormatException("the count has the state " + state),
        };
    }

    // Why the cap has no count, for Local's readouts; an undefined slot is not in the line of a live solve.
    public static string? Line(CapMapModel map, int cap) => map.WhyNoCount(cap) is { } why ? "No count of u at cap " + CapNaming.Cell(cap) + ": " + why + "." : null;
}

// The 600 caps' classes and the one numeral the map shows: N_c at an admissible cap, and nothing else (a blocked cap
// shows no N_c, ADR-D02.27).
public sealed class CapMapModel
{
    private readonly CapClass[] classes;
    // The certified rim row's In_c, Out_c, A_c, N_c and F_c, per cap; none at a blocked or pending cap.
    private readonly long?[] inC, outC, aC, nc, fc;
    private readonly Func<int, CapReadout?>? capRecord;
    // The straddling pieces of the blocked caps that the solver named at this state, or why they could not be counted.
    private readonly Dictionary<int, (Num U, string? Why)> counted = new();

    private CapMapModel(CapClass[] classes, Func<int, CapReadout?>? capRecord)
    {
        this.classes = classes;
        inC = new long?[CapLayout.Caps]; outC = new long?[CapLayout.Caps]; aC = new long?[CapLayout.Caps];
        nc = new long?[CapLayout.Caps]; fc = new long?[CapLayout.Caps];
        this.capRecord = capRecord;
    }

    // Before a state is bound, or for a state with no rim record: every cap pending.
    public static CapMapModel Pending() => Pending(null);

    public static CapMapModel Pending(Func<int, CapReadout?>? capRecord) =>
        new(Enumerable.Repeat(CapClass.Pending, CapLayout.Caps).ToArray(), capRecord);

    // A state's rim record (`magic600-d02-sample/1` rim.json). A row counts only when the record is complete and the
    // row is certified (blocked or admissible); an uncertain or missing row leaves its cap pending.
    public static CapMapModel Read(string rim, Func<int, CapReadout?>? capRecord = null)
    {
        using JsonDocument document = JsonDocument.Parse(rim);
        JsonElement root = document.RootElement;
        bool complete = root.TryGetProperty("complete", out JsonElement c) && c.ValueKind == JsonValueKind.True;
        var map = Pending(capRecord);
        foreach (JsonElement row in root.GetProperty("rows").EnumerateArray()) map.Put(row, row, complete, "N_c", "F_c", "In_c", "Out_c", "A_c");
        return map;
    }

    // K2 P7: the caps of the host's observation of the open solve. A cap that the exact check left undecided has no numbers
    // there and is pending here.
    public static CapMapModel Observed(JsonElement caps)
    {
        var map = Pending();
        foreach (JsonElement row in caps.EnumerateArray()) map.Put(row, row.GetProperty("rim"), true, "n", "floor", "inside", "outside", "aligned");
        return map;
    }

    private void Put(JsonElement row, JsonElement rim, bool complete, string n, string floor, string inside, string outside, string aligned)
    {
        int cap = row.GetProperty("cap").GetInt32();
        if (cap < 0 || cap >= CapLayout.Caps) throw new FormatException("a rim row names no cap: " + cap);
        string status = row.TryGetProperty("status", out JsonElement s) && s.ValueKind == JsonValueKind.String ? s.GetString()! : "";
        if (!complete || status is not ("blocked" or "admissible")) return;
        if (status == "blocked") { classes[cap] = CapClass.Blocked; return; }
        long? Number(string key) => rim.ValueKind == JsonValueKind.Object && rim.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.Number ? v.GetInt64() : null;
        if (Number(n) is not long count) return;
        bool atFloor = rim.TryGetProperty("at_floor", out JsonElement f) && f.ValueKind == JsonValueKind.True;
        classes[cap] = count == 0 ? CapClass.Closed : atFloor ? CapClass.AtFloor : CapClass.AboveFloor;
        (nc[cap], fc[cap], inC[cap], outC[cap], aC[cap]) = (count, Number(floor), Number(inside), Number(outside), Number(aligned));
    }

    public CapClass Class(int cap) => classes[cap];

    public bool Counted(int cap) => counted.ContainsKey(cap);
    public void Count(int cap, Num u, string? why) => counted[cap] = (u, why);
    public string? WhyNoCount(int cap) => counted.TryGetValue(cap, out var count) ? count.Why : null;

    // The numeral a cap's cell shows (ADR-D02.14): N_c at an admissible cap with N_c > 0, at or above its floor; a
    // closed cap is a plain cell (N_c = 0 is its class), and a blocked or pending cap shows none.
    public long? Numeral(int cap) => classes[cap] is CapClass.AtFloor or CapClass.AboveFloor ? nc[cap] : null;

    // The N_c of an admissible cap, 0 at a closed one; null at a blocked or pending cap.
    public long? Nc(int cap) => classes[cap] == CapClass.Closed ? 0 : Numeral(cap);

    // The floor F_c of an admissible cap; null at a blocked or pending cap.
    public long? Floor(int cap) => classes[cap] is CapClass.Blocked or CapClass.Pending ? null : fc[cap];

    // The cap's own record can give the blocked cap's straddlers; otherwise use the rim row (ADR-D02.22).
    public CapReadout Readout(int cap) => capRecord?.Invoke(cap) ?? (classes[cap] switch
    {
        CapClass.Blocked => new CapReadout(cap, Num.Undefined, Num.Undefined, Num.Undefined, Num.Undefined, Num.Undefined, counted.TryGetValue(cap, out var count) ? count.U : Num.Pending),
        CapClass.Pending => new CapReadout(cap, Num.Pending, Num.Pending, Num.Pending, Num.Pending, Num.Pending, Num.Pending),
        _ => new CapReadout(cap, Of(inC[cap]), Of(outC[cap]), Of(aC[cap]), Of(nc[cap]), Of(fc[cap]), Num.Of(0)),
    });

    private static Num Of(long? value) => value is long v ? Num.Of(v) : Num.Undefined;

    public IReadOnlyDictionary<CapClass, int> Counts() =>
        Enum.GetValues<CapClass>().ToDictionary(k => k, k => classes.Count(x => x == k));

    // The pattern slot that draws a class (ADR-D02.14): its cue is never colour alone.
    public static string Pattern(CapClass k) => k switch
    {
        CapClass.Blocked => "pattern.cap.blocked",
        CapClass.Closed => "pattern.cap.closed",
        CapClass.AtFloor => "pattern.cap.at_floor",
        CapClass.AboveFloor => "pattern.cap.above_floor",
        _ => "state.pending",
    };

    public static string Word(CapClass k) => k switch
    {
        CapClass.Blocked => "blocked",
        CapClass.Closed => "closed",
        CapClass.AtFloor => "at floor",
        CapClass.AboveFloor => "above floor",
        _ => "pending",
    };
}
