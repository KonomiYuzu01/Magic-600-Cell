using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// Whether seam_facts(all) has covered the state (ADR-D02.22): until it has, N and its two parts are pending; after a
// cut-off they are incomplete. Neither shows a number.
public enum SeamCoverage { Pending, Complete, CutOff }

// One readout slot: its label, its numeral and the unit word after it, if any.
public readonly record struct ReadoutSlot(string Label, Numeral Value, string? Unit = null, string? Text = null)
{
    public string Shown => Text ?? Value.Word;
    // The acceptance run of 8 December 2026 (A10): the screen read the labels ("A", "u") apart from their values, so
    // a row's words name each value: "A 92 · N_c 957 seams · u 0". What the row draws is unchanged.
    public string Words => Label + " " + Shown + (Unit is { } unit ? " " + unit : "");
    public static string Line(IReadOnlyList<ReadoutSlot> slots) => string.Join(" · ", slots.Select(slot => slot.Words));

    // K2 P7: a solver's row leaves out a slot that has no value at this state ("max" with nothing above 6). While the next
    // state's numbers are on their way it keeps the slots that it had, so that the view keeps its size.
    public static IReadOnlyList<ReadoutSlot> Known(IReadOnlyList<ReadoutSlot> slots, IReadOnlyList<ReadoutSlot>? before = null) => slots
        .Where(slot => slot.Value.Kind != NumeralKind.Undefined && (slot.Value.Kind != NumeralKind.Pending || before == null || before.Any(had => had.Label == slot.Label))).ToArray();
}

// Global's border totals (ADR-D02.22): N with its on-grip and off-grip parts, the alignment domains, the off-lattice
// pieces, n2, n4, n6, and "above 6" with its largest height, undefined at a count of 0. N is the state's own total
// from its seam facts, never a sum over caps.
public sealed record GlobalTotals(Numeral N, Numeral OnGrip, Numeral OffGrip, Numeral Domains, Numeral OffLattice,
    Numeral N2, Numeral N4, Numeral N6, Numeral Above6, Numeral Above6Max)
{
    // Before a state is bound: every slot pending.
    public static readonly GlobalTotals Pending = new(Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Pending,
        Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Pending);

    // A state's totals record (`magic600-d02-sample/1` totals.json), with the seam facts' coverage.
    public static GlobalTotals Read(string totals, SeamCoverage coverage)
    {
        using var document = JsonDocument.Parse(totals);
        JsonElement root = document.RootElement, heights = root.GetProperty("height_counts");
        Numeral Seam(string key) => coverage switch
        {
            SeamCoverage.Pending => Numeral.Pending,
            SeamCoverage.CutOff => Numeral.Incomplete,
            _ => Of(root, key),
        };
        Numeral above = Of(heights, "n_above_6");
        Numeral max = above.Number is 0 ? Numeral.Undefined : Of(heights, "max_above_6");
        return new GlobalTotals(Seam("N"), Seam("N_on_grip"), Seam("N_off_grip"), Of(root, "domains"), Of(root, "off_lattice"),
            Of(heights, "n_2"), Of(heights, "n_4"), Of(heights, "n_6"), above, max);
    }

    // K2 P7: the totals of the host's observation of the open solve. Seams that were not all counted give no total.
    public static GlobalTotals Observed(JsonElement seen)
    {
        JsonElement seams = seen.GetProperty("seams"), sums = seams.GetProperty("totals");
        bool whole = seams.GetProperty("status").GetString() == "complete" && sums.ValueKind == JsonValueKind.Object;
        Numeral Seam(string key) => whole ? Of(sums, key) : Numeral.Incomplete;
        return Early(seen, seen.GetProperty("domains").GetArrayLength()) with
        {
            N = Seam("total_n"), OnGrip = Seam("on_grip"), OffGrip = Seam("off_grip"),
        };
    }

    internal static GlobalTotals Early(JsonElement seen, int domains)
    {
        JsonElement heights = seen.GetProperty("heights"), bins = heights.GetProperty("bins");
        Numeral above = Of(bins, "n_above_6");
        return new GlobalTotals(Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Of(domains), Of(seen, "off_lattice"),
            Of(bins, "n_2"), Of(bins, "n_4"), Of(bins, "n_6"), above, above.Number is 0 ? Numeral.Undefined : Of(heights, "max_above_6"));
    }

    // A number in the record, or undefined where the record has none (null or absent).
    internal static Numeral Of(JsonElement element, string key) =>
        element.TryGetProperty(key, out JsonElement value) && value.ValueKind == JsonValueKind.Number ? Numeral.Of(value.GetInt64()) : Numeral.Undefined;

    // The fixed slots in their fixed order; the unit word follows N.
    public IReadOnlyList<ReadoutSlot> Slots(string unit, string above) => new ReadoutSlot[]
    {
        new("N", N, unit), new("on grip", OnGrip), new("off grip", OffGrip), new("domains", Domains),
        new("off lattice", OffLattice), new("n2", N2), new("n4", N4), new("n6", N6), new(above, Above6), new("max", Above6Max),
    };
}

// Local's border for the named cap (ADR-D02.22): In, Out, A, N_c, the floor and u, the straddler count. A blocked
// cap has no In, Out, A, N_c or floor: they are undefined, and u counts its straddlers. An admissible cap has none
// (u = 0 exactly; u > 0 exactly when the cap is blocked). A cap with no certified rim row is pending throughout.
public sealed record CapReadout(int Cap, Numeral In, Numeral Out, Numeral A, Numeral Nc, Numeral Floor, Numeral U)
{
    public DiagnosticState CertificateState => In.Kind switch
    {
        NumeralKind.Undefined => DiagnosticState.Failed,
        NumeralKind.Value => DiagnosticState.Ok,
        _ => DiagnosticState.Pending,
    };

    // A named cap's record (`magic600-d02-sample/1` cap-<id>.json): its rim row and, at a blocked cap, its straddlers.
    public static CapReadout Read(string capRecord)
    {
        using var document = JsonDocument.Parse(capRecord);
        JsonElement root = document.RootElement, rim = root.GetProperty("rim");
        int cap = root.GetProperty("cap").GetInt32();
        string status = rim.TryGetProperty("status", out JsonElement s) ? s.GetString() ?? "" : "";
        if (status == "blocked" || rim.TryGetProperty("blocked", out JsonElement b) && b.ValueKind == JsonValueKind.True)
        {
            Numeral u = root.TryGetProperty("straddlers", out JsonElement straddlers) ? GlobalTotals.Of(straddlers, "pieces") : Numeral.Pending;
            if (u.Kind == NumeralKind.Undefined) u = Numeral.Pending;
            return new CapReadout(cap, Numeral.Undefined, Numeral.Undefined, Numeral.Undefined, Numeral.Undefined, Numeral.Undefined, u);
        }
        if (status != "admissible")
            return new CapReadout(cap, Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Pending);
        return new CapReadout(cap, GlobalTotals.Of(rim, "In_c"), GlobalTotals.Of(rim, "Out_c"), GlobalTotals.Of(rim, "A_c"),
            GlobalTotals.Of(rim, "N_c"), GlobalTotals.Of(rim, "F_c"), Numeral.Of(0));
    }

    // The fixed slots in their fixed order; the unit word follows N_c.
    public IReadOnlyList<ReadoutSlot> Slots(string unit) => new ReadoutSlot[]
    {
        new("cap", Numeral.Of(Cap), CapNotes.Number(Cap), CapNaming.Cell(Cap)), new("In", In), new("Out", Out), new("A", A), new("N_c", Nc, unit), new("floor", Floor), new("u", U),
    };
}

// One neutral change mark per slot (ADR-D02.22): a slot whose value differs from the previous revision's value is
// marked, with no colour and no direction. A slot that held no value before (pending at the first binding, undefined)
// is not marked: nothing changed that the researcher saw as a number. Slots are compared by position, which is fixed.
public static class ReadoutChanges
{
    public static IReadOnlySet<int> Marked(IReadOnlyList<ReadoutSlot>? before, IReadOnlyList<ReadoutSlot> after)
    {
        var marked = new HashSet<int>();
        if (before == null || before.Count != after.Count) return marked;
        for (int i = 0; i < after.Count; i++)
            if (before[i].Label == after[i].Label && before[i].Value.Kind == NumeralKind.Value && before[i].Value != after[i].Value) marked.Add(i);
        return marked;
    }
}

// One gauge over the views (ADR-D02.22): a scale from 0 to End, a needle at the present number and, while a preview stands, a second
// one, dashed, at the number after it. The first needle stays where it is. A number that is not known has no needle and says so. A
// number beyond the scale stands at its end and says that it is beyond. Nothing says which way is up or down for the solver.
public sealed record Gauge(string Name, Numeral Now, Numeral? Then, long? End, string? Empty = null)
{
    public const string NotYet = "not known yet";
    public double? Needle => At(Now);
    public double? Second => Then is { } then ? At(then) : null;
    public bool NowBeyond => Beyond(Now);
    public bool ThenBeyond => Then is { } then && Beyond(then);
    public string NowText => Empty ?? Text(Now);
    public string? ThenText => Then is { } then ? Text(then) : null;
    public string? EndText => End is long end ? LiveJumble.N(end) : null;

    private double? At(Numeral n) => n.Number is long value && End is long end ? end == 0 ? 0 : Math.Clamp((double)value / end, 0, 1) : null;
    private bool Beyond(Numeral n) => n.Number is long value && End is long end && value > end;
    private static string Text(Numeral n) => n.Number is long value ? LiveJumble.N(value) : NotYet;

    // The gauge in words: now, then, the scale.
    public string Words => Empty != null ? Name + ": " + Empty : $"{Name}: now {NowText}{(NowBeyond ? ", beyond the scale" : "")}"
        + (ThenText is { } then ? $", then {then}{(ThenBeyond ? ", beyond the scale" : "")}" : "") + (EndText is { } end ? $", scale 0 to {end}" : "");
}

// The three gauges: N, the blocked caps, and the pieces across the cap that the solver named. The scale of N ends at the largest N
// since Jumble went on, as the line of N has it. The host keeps no such history for one cap, so that scale ends at the largest number
// that this window has seen there in this solve.
public sealed class JumbleGauges
{
    public const string NoCap = "no cap is named";
    private readonly Dictionary<int, long> across = new();
    private string? opening;
    private long? largest;

    public Gauge N { get; private set; } = new("N", Numeral.Pending, null, null);
    public Gauge Blocked { get; private set; } = new("blocked caps", Numeral.Pending, null, CapLayout.Caps);
    public Gauge Across { get; private set; } = new("pieces across the named cap", Numeral.Pending, null, null, NoCap);

    // From the state on the screen. A record, a line or a preview of any other state gives nothing, whatever it holds.
    public void Read(JumbleHead? at, LiveJumble live, int? named, JumbleTrend line, RepairCompare compare)
    {
        if (at?.Opening != opening) { (opening, largest) = (at?.Opening, null); across.Clear(); }
        LiveFacts? facts = at != null && (live.Digest, live.Revision) == (at.Digest, at.Revision) ? live.Facts : null;
        AfterWord? shown = at != null && compare.At == at ? compare.Preview : null;
        AfterNumbers? preview = shown?.Numbers;
        Numeral? Then(long? value) => shown == null ? null : value is long v ? Numeral.Of(v) : Numeral.Pending;
        // The preview's own "now" is counted at this same state, so it serves until the facts are there.
        static Numeral Now(Numeral? fact, long? of) => fact is { Number: not null } known ? known : of is long v ? Numeral.Of(v) : Numeral.Pending;

        Numeral n = Now(facts?.Totals.N, preview?.NNow);
        if (at != null && line.At == at) largest = Greatest(line.Whole ? null : largest, line.Largest, n.Number);
        else largest = Greatest(largest, n.Number);
        N = new("N", n, Then(preview?.NThen), End(largest, preview?.NThen));

        Blocked = new("blocked caps", Now(facts == null ? null : CountBlocked(facts.Caps), preview?.BlockedNow), Then(preview?.BlockedThen), CapLayout.Caps);

        if (at == null || named is not int cap) { Across = new("pieces across the named cap", Numeral.Pending, null, null, at == null ? LiveJumble.Off : NoCap); return; }
        (int Id, long Now, long Then)? own = preview?.Cap is { } of && of.Id == cap ? of : null;
        Numeral u = Now(facts?.Caps.Readout(cap).U, own?.Now);
        if (u.Number is long seen) across[cap] = Math.Max(seen, across.GetValueOrDefault(cap));
        Across = new("pieces across " + CapNaming.Cell(cap), u, Then(own?.Then), End(across.TryGetValue(cap, out long most) ? most : null, own?.Then));
    }

    private static long? Greatest(params long?[] values) => values.Max();

    // A scale from 0 to 0 has no length: there the preview's own number gives the end.
    private static long? End(long? largest, long? then) => largest is 0 && then is > 0 ? then : largest;

    private static Numeral CountBlocked(CapMapModel caps)
    {
        int blocked = 0;
        for (int cap = 0; cap < CapLayout.Caps; cap++)
        {
            CapClass of = caps.Class(cap);
            if (of == CapClass.Pending) return Numeral.Incomplete;
            if (of == CapClass.Blocked) blocked++;
        }
        return Numeral.Of(blocked);
    }
}
