using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// One repair pair of the 17 October exception (JI.12): an opening x of the named cap c, a meeting cap d, the twist y of
// d and the closing z of c that the pinned rule gives, and the change in N. A row whose z is the identity is a
// two-twist repair: its z is data, never a step.
public sealed record RepairRow(int Number, int X, int D, int Y, int Z, long DeltaN)
{
    public const int Identity = 0;
    public bool TwoTwist => Z == Identity;
    public int Steps => TwoTwist ? 2 : 3;

    // D02-02: the witness the picked tuple names at the named cap c, the only letters a pick may stage: c·x, d·y and,
    // unless z is the identity, c·z.
    public IReadOnlyList<(int Cap, int Item)> Witness(int cap) =>
        TwoTwist ? new[] { (cap, X), (D, Y) } : new[] { (cap, X), (D, Y), (cap, Z) };
}

// D02-08: what the solver's repair list asks for: the named cap at the bound state (its full-state digest), under the
// session's menu pin and identity, the pinned tie rule and the contract revision. A result made for anything else is
// refused, never shown as a ready list.
public sealed record RepairRequest(int Cap, string InputDigest, string Pin, string Menu, string TieRule, string Contract)
{
    // The pinned rule's tie order (rust/c600-jumble/src/observe/cuts.rs TIE_RULE).
    public const string PinnedTieRule = "lowest value, then smaller pinned index";

    // The request for the named cap at the head whose full-state digest is inputDigest, under the session's menu and
    // engine as the samples' index (states.json, `magic600-d02-sample/1`) pins them.
    public static RepairRequest Session(string states, int cap, string inputDigest)
    {
        using JsonDocument document = JsonDocument.Parse(states);
        JsonElement root = document.RootElement, identity = root.GetProperty("menu").GetProperty("identity");
        return new RepairRequest(cap, inputDigest, identity.GetProperty("menu_order").GetString() ?? "", identity.GetProperty("menu_id").GetString() ?? "",
            PinnedTieRule, root.GetProperty("engine").GetProperty("contract_revision").GetString() ?? "");
    }
}

// The pinned menu I_a (notation.md §3.3, rust/c600-names/src/turns.rs): each item's cycles and angle in degrees, valid
// only under the exact menu identity and pin digest. Anything else keeps the item's number and never guesses.
public static class PinnedMenu
{
    public const string Identity = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
    public const string Pin = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
    public const string NoThirdTurn = "no third turn";

    private static readonly (string Cycles, int Angle)[] Items =
    {
        ("", 0), ("(ad)(bc)", 180), ("(acb)", 120), ("(adc)", 120), ("(abd)", 120), ("(abc)", 120),
        ("(bdc)", 120), ("(bcd)", 120), ("(adb)", 120), ("(acd)", 120), ("(ab)(cd)", 180), ("(ac)(bd)", 180),
        ("(0abdc)", 72), ("(0acdb)", 144), ("(0a)(cd)", 180), ("(0acbd)", 72), ("(0adbc)", 144), ("(0adcb)", 72),
        ("(0abcd)", 144), ("(0ab)", 120), ("(0ac)", 120), ("(0a)(bd)", 180), ("(0ad)", 120), ("(0a)(bc)", 180),
        ("(0dbac)", 144), ("(0c)(bd)", 180), ("(0dabc)", 72), ("(0badc)", 144), ("(0bdac)", 72), ("(0dc)", 120),
        ("(0c)(ab)", 180), ("(0bc)", 120), ("(0c)(ad)", 180), ("(0bcad)", 144), ("(0dcab)", 72), ("(0cdab)", 144),
        ("(0db)", 120), ("(0b)(ac)", 180), ("(0b)(cd)", 180), ("(0dacb)", 144), ("(0cadb)", 72), ("(0b)(ad)", 180),
        ("(0cb)", 120), ("(0ba)", 120), ("(0dbca)", 72), ("(0cdba)", 72), ("(0da)", 120), ("(0bdca)", 144),
        ("(0bcda)", 72), ("(0dcba)", 144), ("(0ca)", 120), ("(0cbda)", 144), ("(0bd)", 120), ("(0d)(ab)", 180),
        ("(0cabd)", 144), ("(0d)(bc)", 180), ("(0bacd)", 72), ("(0d)(ac)", 180), ("(0cbad)", 72), ("(0cd)", 120),
    };

    // An item's cycles and its angle in degrees, at whatever cap.
    public static (string Cycles, int Angle) Item(int item) => Items[item];

    // One turn is written one way in the whole window (owner, 31 December 2026, Q4.4; notation.md 3.3). The window's own turns are of
    // the session's one menu, which is this one (rust/c600-command/src/layer.rs tests both digests).
    public static string Turn(int cap, int item) => Turn(cap, item, Identity, Pin);

    // The display text of a single menu turn at a cap; falls back to the item number when the menu or pin is not I_a.
    public static string Turn(int cap, int item, string? menu, string? pin)
    {
        string cell = CapNaming.Cell(cap);
        if (item == RepairRow.Identity) return "no turn at " + cell;
        if (menu == Identity && pin == Pin && item is >= 1 and < 60)
        {
            var (cycles, angle) = Items[item];
            return cycles.Contains('0', StringComparison.Ordinal)
                ? cell + cycles + " " + angle.ToString(CultureInfo.InvariantCulture) + "°"
                : cell + cycles;
        }
        return cell + " item " + item.ToString(CultureInfo.InvariantCulture);
    }
}

// The repair list (ADR-D02.32, .34; build step B12), exactly as the 17 October exception allows: the rows in the
// adapter's order (menu order of x, then d), no pair marked as best, ΔN one tabular numeral in a fixed column. No row
// is focused when the list opens; arrow keys focus a row; digits 1 to 9 pick rows 1 to 9 only in the list's focused
// context, later rows by focus and Enter. The solver picks; nothing here picks, orders, filters or stages a row.
public sealed class RepairListModel
{
    public const string Context = "repair.list.focused";
    public static readonly IReadOnlyList<string> Columns = Array.AsReadOnly(new[] { "#", "first turn", "neighbour's turn", "last turn", "ΔN" });
    public const string WholeOnly = "Whole repair only";

    public int Cap { get; }
    public int Revision { get; }
    public JobEnd End { get; }
    public IReadOnlyList<RepairRow> Rows { get; }
    public Coverage? Coverage { get; }
    public string? Reason { get; }
    // The pin the result ran under: the menu's order digest; the menu identity and the tie rule are in Coverage.
    public string Pin { get; }
    public int? Focused { get; private set; }
    // The full-state digest the result ran on.
    public string InputDigest { get; }
    // D02-08: why the result does not answer the active request, or null when it does.
    public string? Mismatch { get; }
    public event Action? Changed;
    // B13: every focus names the key that asked for it; one without counts on the boundary ledger.
    public BoundaryLedger? Ledger { get; set; }
    public Action<uint, long, ulong>? Evidence { get; set; }
    public long Job { get; private set; }

    private RepairListModel(int cap, int revision, JobEnd end, IReadOnlyList<RepairRow> rows, Coverage? coverage, string? reason, string pin,
        string inputDigest, string? mismatch)
    {
        Cap = cap; Revision = revision; End = end; Rows = rows; Coverage = coverage; Reason = reason; Pin = pin;
        InputDigest = inputDigest; Mismatch = mismatch;
    }

    // A repair-list result from a cap record (`magic600-d02-sample/1` cap-<id>.json), the named variant of the
    // sample's three (completed, cut_off, cancelled); null when the record has no such result. The rows keep the
    // record's order. This reading checks the rows only; a live list uses Answering.
    public static RepairListModel? From(string record, int revision, string variant = "completed") => Load(record, revision, variant, null, false);

    // D02-08: the result as the answer to the solver's active request. Without a request, or for anything else (another
    // cap, state, menu pin, menu, tie rule or contract revision), the mismatch is the list's error: no row is pickable.
    public static RepairListModel? Answering(string record, int revision, string variant, RepairRequest? request) =>
        Load(record, revision, variant, request, true);

    private static RepairListModel? Load(string record, int revision, string variant, RepairRequest? request, bool checkRequest)
    {
        using JsonDocument document = JsonDocument.Parse(record);
        if (!document.RootElement.TryGetProperty("repair_list", out JsonElement list) || !list.TryGetProperty(variant, out JsonElement result)) return null;
        return checkRequest ? Read(result, revision, request ?? Unrequested) : Read(result, revision);
    }

    public const string NoRequest = "the repair result has no active request to answer";
    // The request of a list read with none active: it matches no result.
    private static readonly RepairRequest Unrequested = new(-1, "", "", "", "", "");

    // D02-08: the first field where the result differs from the request, as the list's error; null when it answers it.
    private static string? Differs(RepairRequest request, int cap, string inputDigest, string pin, string menu, string tieRule, string contract) =>
        cap != request.Cap ? "the result is for cap " + CapNaming.Cell(cap) + ", not the named cap " + CapNaming.Cell(request.Cap)
        : inputDigest != request.InputDigest ? "the result ran on another state (input digest " + Short(inputDigest) + ", the head is " + Short(request.InputDigest) + ")"
        : pin != request.Pin ? "the result ran under another menu pin (" + Short(pin) + ", the session's is " + Short(request.Pin) + ")"
        : menu != request.Menu ? "the result ran under another menu (" + Short(menu) + ", the session's is " + Short(request.Menu) + ")"
        : tieRule != request.TieRule ? "the result ran under another tie rule (" + tieRule + ")"
        : contract != request.Contract ? "the result ran under another contract revision (" + contract + ")"
        : null;

    public static RepairListModel Read(JsonElement result, int revision, RepairRequest? request = null)
    {
        // A session result keeps the job on the envelope. Bare sample lists have no session job.
        if (result.TryGetProperty("value", out var value) && result.TryGetProperty("job", out var id))
        {
            var list = Read(value, revision, request);
            list.Job = id.GetInt64();
            return list;
        }
        JsonElement parameters = result.GetProperty("parameters");
        int cap = parameters.GetProperty("cap").GetInt32();
        string status = result.GetProperty("status").GetString() ?? "";
        JobEnd end = status switch
        {
            "completed" => JobEnd.Completed,
            "cut_off" => JobEnd.CutOff,
            "cancelled" => JobEnd.Cancelled,
            "error" => JobEnd.Error,
            _ => throw new FormatException("repair list: an unknown status " + status),
        };
        Coverage? coverage = null;
        if (result.TryGetProperty("coverage", out JsonElement c) && c.ValueKind == JsonValueKind.Object)
        {
            int total = Menu * c.GetProperty("meeting_caps").GetArrayLength();
            coverage = new Coverage(cap.ToString(CultureInfo.InvariantCulture), revision, parameters.GetProperty("menu_identity").GetString() ?? "",
                parameters.GetProperty("tie_rule").GetString() ?? "", parameters.GetProperty("contract_revision").GetString() ?? "",
                c.GetProperty("pairs_tried").GetInt32(), total);
        }
        var rows = new List<RepairRow>();
        if (result.TryGetProperty("rows", out JsonElement r) && r.ValueKind == JsonValueKind.Array)
            foreach (JsonElement row in r.EnumerateArray())
                rows.Add(new RepairRow(rows.Count + 1, row[0].GetInt32(), row[1].GetInt32(), row[2].GetInt32(), row[3].GetInt32(), row[4].GetInt64()));
        // C2-4: the 17 October exception's order is the adapter's, menu order of x and then d; a record in any other
        // order (by ΔN, say) is refused, never shown.
        for (int i = 1; i < rows.Count; i++)
            if ((rows[i].X, rows[i].D).CompareTo((rows[i - 1].X, rows[i - 1].D)) <= 0)
                throw new FormatException("repair list: row " + rows[i].Number + " is not after row " + rows[i - 1].Number + " in (x, d) order");
        string? reason = result.TryGetProperty("by", out JsonElement by) && by.ValueKind == JsonValueKind.String ? by.GetString()
            : result.TryGetProperty("message", out JsonElement m) && m.ValueKind == JsonValueKind.String ? m.GetString() : null;
        string pin = parameters.TryGetProperty("order_digest", out JsonElement o) ? o.GetString() ?? "" : "";
        string Text(JsonElement from, string name) => from.TryGetProperty(name, out JsonElement value) && value.ValueKind == JsonValueKind.String ? value.GetString() ?? "" : "";
        string input = Text(result, "input_digest");
        // D02-08: the result answers the active request or it is refused; every row it lists lowers N (the 17 October
        // exception lists only those).
        string? mismatch = request == null ? null : ReferenceEquals(request, Unrequested) ? NoRequest
            : Differs(request, cap, input, pin, Text(parameters, "menu_identity"), Text(parameters, "tie_rule"), Text(parameters, "contract_revision"));
        if (mismatch == null && rows.FirstOrDefault(row => row.DeltaN >= 0) is { } flat)
            mismatch = "row " + flat.Number.ToString(CultureInfo.InvariantCulture) + " does not lower N (ΔN " + Signed(flat.DeltaN) + ")";
        return new RepairListModel(cap, revision, end, rows, coverage, reason, pin, input, mismatch);
    }

    // The 59 non-identity items of a cap's menu: a pair is (x, d) for each of them and each misaligned meeting cap.
    public const int Menu = 59;

    private static string Signed(long value) => value > 0 ? "+" + value.ToString(CultureInfo.InvariantCulture) : value.ToString(CultureInfo.InvariantCulture);

    public IReadOnlyList<string> Cells(RepairRow row) => new[]
    {
        row.Number.ToString(CultureInfo.InvariantCulture),
        PinnedMenu.Turn(Cap, row.X, Coverage?.Menu, Pin),
        PinnedMenu.Turn(row.D, row.Y, Coverage?.Menu, Pin),
        row.TwoTwist ? PinnedMenu.NoThirdTurn : PinnedMenu.Turn(Cap, row.Z, Coverage?.Menu, Pin),
        Signed(row.DeltaN),
    };

    // The empty line of a completed result with no rows: the cap, the revision and its coverage.
    public string? EmptyLine() => End == JobEnd.Completed && Rows.Count == 0 && Coverage is { } c
        ? "Cap " + CapNaming.Cell(Cap) + ", rev " + Revision.ToString(CultureInfo.InvariantCulture) + ": no repair lowers N ("
          + c.Tried.ToString(CultureInfo.InvariantCulture) + " of " + c.Total.ToString(CultureInfo.InvariantCulture) + " pairs tried)"
        : null;

    // The second line of a completed result: the pin, the menu and the tie rule it ran under. Always shown when the
    // list is empty, on expand otherwise (revision 6, J-7).
    public string? CoverageLine() => Coverage is { } c
        ? "pin " + Short(Pin) + " · menu " + Short(c.Menu) + " · tie rule: " + c.TieRule + " · " + c.Contract
        : null;

    public string? CutOffLine() => End == JobEnd.CutOff && Coverage is { } c
        ? "Not found within budget (" + c.Tried.ToString(CultureInfo.InvariantCulture) + " of " + c.Total.ToString(CultureInfo.InvariantCulture) + " tried)"
        : null;

    public string? SectionStatus => End == JobEnd.CutOff ? ResearchWords.CutOff
        : End == JobEnd.Cancelled || Error != null ? LocalAccordion.Unavailable : null;

    // A completed result without coverage is an error (ADR-D02.32); so is a result that does not answer the active
    // request, or lists a row that does not lower N (D02-08).
    public string? Error => Mismatch != null ? Mismatch
        : End == JobEnd.Completed && Coverage == null ? "a completed result without coverage"
        : End == JobEnd.Completed && Coverage!.Tried != Coverage.Total ? "a completed result that tried " + Coverage.Tried + " of " + Coverage.Total
        : End == JobEnd.Error ? (Reason is { } said ? CapNaming.Said(said) : "the job failed") : null;

    private static string Short(string digest) => digest.Length > 12 ? digest[..12] : digest;

    // Arrow keys: the first press focuses the first (or the last) row; focus stays inside the list.
    public void Down(UserEvent? asked = null) => Move(+1, asked);
    public void Up(UserEvent? asked = null) => Move(-1, asked);

    private void Move(int by, UserEvent? asked)
    {
        if (Rows.Count == 0) return;
        Ledger?.Record("focus", "a repair row at cap " + Cap, asked);
        int next = Focused is int f ? Math.Clamp(f + by, 1, Rows.Count) : by > 0 ? 1 : Rows.Count;
        if (next == Focused) return;
        Focused = next; Safe.Raise(Changed);
    }

    public void Unfocus() { if (Focused == null) return; Focused = null; Safe.Raise(Changed); }

    // `jumble.repair.focus k` (B32 findings): the row the solver names, 1 to m, as arrows to it would focus it.
    public bool Focus(int row, UserEvent? asked)
    {
        if (row < 1 || row > Rows.Count) return false;
        Ledger?.Record("focus", "a repair row at cap " + Cap, asked);
        if (row != Focused) { Focused = row; Safe.Raise(Changed); }
        return true;
    }

    // Digits 1 to 9 pick rows 1 to 9, and only in the list's focused context; elsewhere a digit is not the list's.
    // C2-3: a list that shows its error instead of its rows picks nothing.
    public RepairRow? Digit(int digit, IEnumerable<string> contexts) =>
        Error == null && contexts.Contains(Context) && digit is >= 1 and <= 9 && digit <= Rows.Count ? Rows[digit - 1] : null;

    // Enter picks the focused row, in the same context.
    public RepairRow? Enter(IEnumerable<string> contexts) => Error == null && contexts.Contains(Context) && Focused is int f ? Rows[f - 1] : null;

    public DiagnosticState CheckState => Error != null ? DiagnosticState.Failed
        : End == JobEnd.Completed ? DiagnosticState.Ok : DiagnosticState.Pending;
}

// A repair row's steps (ADR-D02.34): step k's moving set is the inside set at its prefix state, after steps 1 to k−1.
// The sample records the letters and moving sets of its first rows. The steps follow the preview's step keys.
// D02-CU-04: a row the sample has no sets for says so, with the rows it keeps, instead of a bare "unavailable".
public sealed class RepairSteps
{
    public const string MovingUnavailable = "moving set not recorded in this sample";
    private readonly Dictionary<int, (IReadOnlyList<(int Cap, int Item)> Letters, IReadOnlyList<long> Moving, long? DeltaN)> steps = new();
    // The cap the record names, at which its rows' witnesses are spelled; -1 without one.
    public int Cap { get; private set; } = -1;

    public static RepairSteps From(string record)
    {
        var result = new RepairSteps();
        using JsonDocument document = JsonDocument.Parse(record);
        if (document.RootElement.TryGetProperty("cap", out JsonElement cap) && cap.ValueKind == JsonValueKind.Number) result.Cap = cap.GetInt32();
        if (!document.RootElement.TryGetProperty("repair_steps", out JsonElement all) || all.ValueKind != JsonValueKind.Array) return result;
        foreach (JsonElement step in all.EnumerateArray())
        {
            var letters = step.GetProperty("letters").EnumerateArray().Select(l => (l[0].GetInt32(), l[1].GetInt32())).ToArray();
            var moving = step.GetProperty("moving_sets").EnumerateArray().Select(s => s.GetProperty("count").GetInt64()).ToArray();
            long? deltaN = step.TryGetProperty("delta_N", out JsonElement d) && d.ValueKind == JsonValueKind.Number ? d.GetInt64() : null;
            result.steps[step.GetProperty("row").GetInt32()] = (letters, moving, deltaN);
        }
        return result;
    }

    // D02-02: why a row's supplemental step record cannot stand beside the picked tuple, or null. The record must spell
    // the tuple's witness letter for letter (a short or different record is refused), carry no more moving sets than
    // steps, and, when it states ΔN, the row's ΔN. A row the record omits has nothing to check.
    public string? Mismatch(RepairRow row, int cap)
    {
        if (!steps.TryGetValue(row.Number, out var s)) return null;
        var witness = row.Witness(cap);
        string Word(IEnumerable<(int Cap, int Item)> letters) => string.Join(" ", letters.Select(l => new Letter(l.Cap, l.Item)));
        if (s.Letters.Count != witness.Count || !s.Letters.SequenceEqual(witness))
            return "the step record of row " + row.Number.ToString(CultureInfo.InvariantCulture) + " spells " + Word(s.Letters)
                + ", not the picked " + Word(witness);
        if (s.Moving.Count > row.Steps)
            return "the step record of row " + row.Number.ToString(CultureInfo.InvariantCulture) + " has " + s.Moving.Count.ToString(CultureInfo.InvariantCulture)
                + " moving sets for " + row.Steps.ToString(CultureInfo.InvariantCulture) + " steps";
        if (s.DeltaN is long deltaN && deltaN != row.DeltaN)
            return "the step record of row " + row.Number.ToString(CultureInfo.InvariantCulture) + " gives ΔN " + deltaN.ToString(CultureInfo.InvariantCulture)
                + ", not the row's " + row.DeltaN.ToString(CultureInfo.InvariantCulture);
        return null;
    }

    // The moving-set count of step k of a row; pending in the sample data means no set is available to draw. A record
    // that does not match the row's witness at the record's cap gives none (D02-02).
    public Numeral Moving(RepairRow row, int k)
    {
        if (k < 1 || k > row.Steps) throw new ArgumentOutOfRangeException(nameof(k));
        return Mismatch(row, Cap) == null && steps.TryGetValue(row.Number, out var s) && k <= s.Moving.Count ? Numeral.Of(s.Moving[k - 1]) : Numeral.Pending;
    }

    public string MovingWords(RepairRow row, int k) => Moving(row, k) is { Kind: NumeralKind.Value } n
        ? "moving " + n.Value.ToString("N0", CultureInfo.InvariantCulture)
        : Mismatch(row, Cap) is { } why ? "moving set not shown: " + why : MovingUnavailable + Kept();

    // The rows whose sets the sample keeps: ", which keeps rows 1 to 9" when they run from 1, their count otherwise.
    private string Kept()
    {
        if (steps.Count == 0) return ", which keeps no rows";
        int last = steps.Keys.Max();
        return last == steps.Count && steps.Keys.Min() == 1
            ? ", which keeps rows 1 to " + last.ToString(CultureInfo.InvariantCulture)
            : ", which keeps " + steps.Count.ToString(CultureInfo.InvariantCulture) + " rows";
    }

    // The letters a row's steps play: always the picked tuple's witness (D02-02), never the step record's; a two-twist
    // row's identity z is not a step.
    public IReadOnlyList<(int Cap, int Item)> Letters(RepairRow row, int cap) => row.Witness(cap);
}

// The step focus of a focused repair row: "Repair k of m", moved by the preview's scrub keys.
public sealed class RepairScrub
{
    public RepairRow? Row { get; private set; }
    public int Step { get; private set; }
    public event Action? Changed;

    public void Show(RepairRow? row)
    {
        if (row == Row) return;
        Row = row; Step = row == null ? 0 : 1; Safe.Raise(Changed);
    }

    // `view.preview.scrub` forward or back: one step, inside 1 to m.
    public bool Scrub(string direction)
    {
        if (Row == null) return false;
        int next = Math.Clamp(Step + (direction == "back" ? -1 : 1), 1, Row.Steps);
        if (next == Step) return false;
        Step = next; Safe.Raise(Changed); return true;
    }

    public string Label => Row == null ? "" : StepLabel(Step, Row.Steps);

    public void FollowSection(LocalAccordion accordion, RepairListModel? list)
    {
        if (accordion.Open != "repair_list") ClearFocus(list);
    }

    public void ClearFocus(RepairListModel? list)
    {
        list?.Unfocus();
        Show(null);
    }

    public static string StepLabel(int k, int m) => "Repair " + k.ToString(CultureInfo.InvariantCulture) + " of " + m.ToString(CultureInfo.InvariantCulture);
}
