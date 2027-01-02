using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The jumbled state on the screen, as the window shows it (the same state that LiveReads.Show is told): the opening of the solve,
// the engine revision and the full-state digest. All three are needed. Two places of a journal may hold one digest, and only the
// revision tells them apart. Null stands for no jumbled state: Jumble is off, or no solve is open.
public sealed record JumbleHead(string Opening, ulong Revision, string Digest);

internal enum HostSays { Wait, Give, End, Off }

// One answer of m6h_jumble_observe, read for the question that was just put (renderer/bridge/host/src/jumble/mod.rs, format_envelope).
// Wait: it is on its way, or it is of another state, cap or question. Give: there is a result; Whole says that nothing in it is still
// worked out. End: there will be none at this state, and why. The question is put and its answer read in one call, so that no answer
// can be kept for another question.
internal readonly record struct HostAnswer(HostSays Says, JsonElement Result = default, bool Whole = false, string? Why = null, bool Pending = false)
{
    private const string Unread = "the answer cannot be read", NoReason = "the host gives no reason";

    // The engine's sentence without its full stop: the window puts a reason into a sentence of its own.
    public static string Reason(string? said) => RowWords.Plain(said)?.TrimEnd('.') is { Length: > 0 } why ? why : NoReason;

    public static HostAnswer Ask(Func<string, string?> observe, string request, string kind, JumbleHead at, int? cap)
    {
        try
        {
            if (observe(request) is not { } text) return new(HostSays.End, Why: "the host refused the question");
            using JsonDocument document = JsonDocument.Parse(text);
            JsonElement root = document.RootElement, key = root.GetProperty("key");
            if (root.GetProperty("kind").GetString() != kind || root.GetProperty("revision").GetUInt64() != at.Revision) return new(HostSays.Wait);
            string? state = root.GetProperty("state").GetString();
            if (state == "off") return new(HostSays.Off);
            JsonElement of = key.GetProperty("cap");
            if (key.GetProperty("opening").GetString() != at.Opening || key.GetProperty("digest").GetString() != at.Digest
                || (of.ValueKind == JsonValueKind.Null ? (int?)null : of.GetInt32()) != cap) return new(HostSays.Wait);
            JsonElement result = root.GetProperty("result");
            return state switch
            {
                "complete" => result.ValueKind == JsonValueKind.Object ? new(HostSays.Give, result.Clone(), true) : new(HostSays.End, Why: Unread),
                "pending" => result.ValueKind == JsonValueKind.Object ? new(HostSays.Give, result.Clone(), Pending: true) : new(HostSays.Wait, Pending: true),
                "cancelled" => new(HostSays.Wait),
                "cut_off" => new(HostSays.End, Why: CapStraddlers.AtLimit),
                "refused" => new(HostSays.End, Why: Reason(root.GetProperty("refusal").GetProperty("message").GetString())),
                "failed" => new(HostSays.End, Why: Reason(root.GetProperty("message").GetString())),
                _ => new(HostSays.End, Why: Unread),
            };
        }
        catch (Exception wrong) when (Unreadable(wrong)) { return new(HostSays.End, Why: Unread); }
    }

    public static HostAnswer Broken => new(HostSays.End, Why: Unread);
    public static bool Unreadable(Exception wrong) =>
        wrong is JsonException or KeyNotFoundException or InvalidOperationException or FormatException or OverflowException or ArgumentException;
}

// The five facts that the host works out for the solver on request. Three are of the named cap; ν and the way out are of the state.
public enum CapFactKind { Straddlers, Covers, Nu, Seat, Exit }

public enum CapFactState { Waiting, Here, Ended }

// A piece that lies across the cut, with the exact certificate: one vertex below the cut and one above, and their heights.
public sealed record Straddler(int Piece, int Orbit, int VertexBelow, int VertexAbove, string Below, string Above);

// ν of the state: its nonzero coordinates by name, or why there is no ν.
public sealed record NuFact(bool Defined, string? Undefined, IReadOnlyList<(string Name, int Value)> Nonzero);

// Whether Jumble can be switched off at the state, and why not.
public sealed record ExitFact(bool Allowed, string? Reason, string? Detail);

// The host's check of a drafted set of ν-corrections at the current state.
public sealed record NuCheckFact(IReadOnlyList<(int Id, int Times)> Set, bool Defined, string? Undefined,
    IReadOnlyList<(string Name, int Value)> Nonzero, bool IsZero, bool LabelsNotPredicted);

// Separate counts for a seat's twelve turns: "not known" is never merged into "blocked".
public sealed record SeatCheckCounts(int Possible, int Blocked, int NotKnown, int Undecided);

// One turn of a seat's twelve checks.
public sealed record SeatCheckRow(int Item, string Twist, string? Key, string Verdict, string? Detail, IReadOnlyList<int> Blocking);

// One fact as far as it is known. Total counts every piece, Pieces and Straddlers hold the ones that were fetched, More says that
// there are others. What does not belong to the kind is empty.
public sealed record CapFactPage(CapFactKind Kind, CapFactState State, string? Why = null)
{
    public long? Total { get; init; }
    public long? Next { get; init; }
    public bool More => Next != null;
    public IReadOnlyList<Straddler> Straddlers { get; init; } = Array.Empty<Straddler>();
    public CapCovers? Covers { get; init; }
    public NuFact? Nu { get; init; }
    public IReadOnlyList<NuCorrection> Catalogue { get; init; } = Array.Empty<NuCorrection>();
    public IReadOnlyList<(int Item, SliceAnswer Check)> Checks { get; init; } = Array.Empty<(int, SliceAnswer)>();
    public ExitFact? Exit { get; init; }
    public IReadOnlyList<int> Pieces { get; init; } = Array.Empty<int>();
}

// The page of the named cap: five facts, one open at a time. The host has one worker and one place for these questions, and a new
// question ends the one before it. So only the open fact is asked for, and never while the window counts the pieces across the named
// cap by itself (CapStraddlers): two askers would end each other for ever.
public sealed class CapFactsModel
{
    public const string NoCap = "Name a cap first.";
    public const int MaxCorrectionSet = 256;

    // Fixed 45 coordinate names and moduli of ν (rust/c600-jumble/src/nu.rs: b0..b34, 8 frame bits, C5_17, C5_28).
    public static readonly IReadOnlyList<string> NuNames = Array.AsReadOnly(
        Enumerable.Range(0, OrbitAtlas.Count).Select(o => "b" + o.ToString(CultureInfo.InvariantCulture))
            .Concat(new[] { "f0", "f3", "f6", "f8", "f11", "f22", "f25", "f32", "C5_17", "C5_28" }).ToArray());
    public static readonly IReadOnlyList<int> NuModuli = Array.AsReadOnly(
        Enumerable.Repeat(2, 43).Concat(new[] { 5, 5 }).ToArray());

    private readonly Dictionary<(CapFactKind Kind, int Seat), CapFactPage> pages = new();
    private readonly Dictionary<int, CapFactPage> cardCovers = new();
    private readonly SortedDictionary<int, int> marks = new();
    private bool more;
    private IReadOnlyList<(int Id, int Times)>? checkPendingSet;

    public JumbleHead? At { get; private set; }
    public int? Named { get; private set; }
    public CapFactKind? Open { get; private set; }
    public int Seat { get; private set; } = 1;
    public bool InFlight { get; private set; }
    public int? InspectedPiece { get; private set; }
    public bool FocusStraddlers { get; private set; }
    public int SelectedCorrection { get; private set; }
    public int? LookedUpCorrection { get; private set; }
    public NuCheckFact? CheckedNu { get; private set; }
    public bool CheckingNu { get; private set; }
    public string? CheckNuError { get; private set; }
    public IReadOnlyDictionary<int, int> Marks => marks;
    public event Action? Changed;

    public static bool OfCap(CapFactKind kind) => kind is CapFactKind.Straddlers or CapFactKind.Covers or CapFactKind.Seat;

    public IReadOnlyList<NuCorrection> Catalogue =>
        At != null && pages.TryGetValue((CapFactKind.Nu, 0), out CapFactPage? page) ? page.Catalogue : Array.Empty<NuCorrection>();

    public Straddler? InspectedCertificate =>
        Open == CapFactKind.Straddlers && Page is { Kind: CapFactKind.Straddlers, State: CapFactState.Here } page && InspectedPiece is int piece
            ? page.Straddlers.FirstOrDefault(s => s.Piece == piece)
            : null;

    // The state on the screen and the cap that the solver named. The default cap that Local shows is no named cap. What was known of
    // another state or another cap goes; what is open stays open.
    public void Stand(JumbleHead? at, int? named)
    {
        if (At == at && Named == named) return;
        bool otherSolve = At?.Opening != at?.Opening || at == null;
        if (At != at)
        {
            pages.Clear();
            cardCovers.Clear();
            CheckedNu = null;
            CheckingNu = false;
            CheckNuError = null;
            checkPendingSet = null;
            if (otherSolve)
            {
                marks.Clear();
                LookedUpCorrection = null;
            }
        }
        else
        {
            foreach (var gone in pages.Keys.Where(k => OfCap(k.Kind)).ToArray()) pages.Remove(gone);
        }
        (At, Named, more, InFlight, InspectedPiece, FocusStraddlers) = (at, named, false, false, null, false);
        Safe.Raise(Changed);
    }

    // Clears every fact, mark, inspection, and focus when the solve closes or detaches.
    public void Forget()
    {
        pages.Clear();
        cardCovers.Clear();
        marks.Clear();
        (At, Named, Open, more, InFlight, InspectedPiece, FocusStraddlers) = (null, null, null, false, false, null, false);
        (LookedUpCorrection, CheckedNu, CheckingNu, CheckNuError, checkPendingSet) = (null, null, false, null, null);
        Safe.Raise(Changed);
    }

    // Opens a fact and closes the one that was open; the same press again closes it.
    public void Press(CapFactKind kind, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        CapFactKind? next = Open == kind ? null : kind;
        if (next != CapFactKind.Straddlers)
        {
            FocusStraddlers = false;
            InspectedPiece = null;
        }
        (Open, more, InFlight) = (next, false, false);
        Safe.Raise(Changed);
    }

    public void PressSeat(int seat, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (seat is < 1 or > SeatKeys.Seats) throw new ArgumentOutOfRangeException(nameof(seat), "seats are 1 to 4");
        if (Seat == seat) return;
        (Seat, InFlight) = (seat, false); Safe.Raise(Changed);
    }

    // Asks for the next pieces of the open fact.
    public void PressMore(UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        more = Page is { More: true };
    }

    // W5.3: selects a straddling piece to show its exact certificate.
    public bool InspectStraddler(int piece, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (piece < 0) return false;
        if (Open != CapFactKind.Straddlers)
        {
            Open = CapFactKind.Straddlers;
            more = false;
            InFlight = false;
        }
        InspectedPiece = piece;
        Safe.Raise(Changed);
        return true;
    }

    // W5.4: "Show these in both views" on Straddlers — only at a blocked cap with listed pieces, never by itself.
    public bool CanFocusStraddlers(CapClass capClass) =>
        At != null && Named != null && Open == CapFactKind.Straddlers && capClass == CapClass.Blocked
        && Page is { Kind: CapFactKind.Straddlers, State: CapFactState.Here, Straddlers.Count: > 0 };

    public bool SetFocusStraddlers(bool on, CapClass capClass, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (on && !CanFocusStraddlers(capClass)) return false;
        if (FocusStraddlers == on) return true;
        FocusStraddlers = on;
        Safe.Raise(Changed);
        return true;
    }

    public IReadOnlyList<int>? HighlightedStraddlers(CapClass capClass) =>
        FocusStraddlers && CanFocusStraddlers(capClass) ? Page!.Straddlers.Select(s => s.Piece).ToArray() : null;

    // W5.6: a live refused "Jumble off" (because pieces are off-lattice, nu is nonzero, or state is not shown reachable)
    // opens the Exit head for the current state. Stale, historical, or unrelated refusals are ignored.
    public bool FollowReceipt(CommandReceipt receipt)
    {
        if (receipt.Opens || receipt.Row != SolveCrossing.OffRow || receipt.Outcome != CommandOutcome.Refused) return false;
        if (receipt.Code is not (SolveCrossing.OffLatticeCode or SolveCrossing.NuNonzeroCode or SolveCrossing.NotShownReachableCode)) return false;
        if (At is not { } at || receipt.Opening != at.Opening || receipt.EngineRevision != at.Revision) return false;
        if (receipt.Moment is { Digest.Length: > 0 } moment && moment.Digest != at.Digest) return false;
        Open = CapFactKind.Exit;
        more = false;
        FocusStraddlers = false;
        InspectedPiece = null;
        InFlight = false;
        Safe.Raise(Changed);
        return true;
    }

    // W5.7: parsing, lookup, marking, and host checking of drafted ν-corrections (always in ascending id order).
    public static int? ParseCorrectionId(string? text)
    {
        if (string.IsNullOrWhiteSpace(text)) return null;
        string trimmed = text.Trim();
        if (trimmed.StartsWith("c", StringComparison.OrdinalIgnoreCase)) trimmed = trimmed.Substring(1);
        return int.TryParse(trimmed, NumberStyles.None, CultureInfo.InvariantCulture, out int id) && id < NuCorrections.Expected ? id : null;
    }

    public static (int Id, int By)? ParseMark(string? text)
    {
        string[] parts = (text ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (parts.Length is < 1 or > 2 || ParseCorrectionId(parts[0]) is not int id) return null;
        long by = 1;
        if (parts.Length == 2 && (!long.TryParse(parts[1], NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out by)
            || by == 0 || by < -NuCorrections.MaxMultiplicity || by > NuCorrections.MaxMultiplicity)) return null;
        return (id, (int)by);
    }

    public string? MarkRefusal(int id, int by)
    {
        if (id < 0 || id >= NuCorrections.Expected) return "correction ids are 0 to 35";
        if (by == 0) return "multiplicity cannot be zero";
        long now = (marks.TryGetValue(id, out int m) ? m : 0) + (long)by;
        if (now < -NuCorrections.MaxMultiplicity || now > NuCorrections.MaxMultiplicity)
            return "c" + id.ToString("00", CultureInfo.InvariantCulture) + "'s multiplicity passes ±" + NuCorrections.MaxMultiplicity.ToString("N0", CultureInfo.InvariantCulture) + "; the set keeps its marks";
        if (!marks.ContainsKey(id) && now != 0 && marks.Count >= MaxCorrectionSet)
            return "at most " + MaxCorrectionSet.ToString(CultureInfo.InvariantCulture) + " corrections can be marked in one set";
        return null;
    }

    public bool MarkCorrection(int id, int by, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (MarkRefusal(id, by) != null) return false;
        int now = (marks.TryGetValue(id, out int m) ? m : 0) + by;
        if (now == 0) marks.Remove(id); else marks[id] = now;
        SelectedCorrection = id;
        ClearNuCheckState();
        Safe.Raise(Changed);
        return true;
    }

    public bool UnmarkCorrection(int id, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (!marks.Remove(id)) return false;
        ClearNuCheckState();
        Safe.Raise(Changed);
        return true;
    }

    public void ClearCorrections(UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (marks.Count == 0 && CheckedNu == null && !CheckingNu && CheckNuError == null) return;
        marks.Clear();
        ClearNuCheckState();
        Safe.Raise(Changed);
    }

    public void SelectCorrection(int id)
    {
        if (id < 0 || id >= NuCorrections.Expected || SelectedCorrection == id) return;
        SelectedCorrection = id;
        Safe.Raise(Changed);
    }

    public bool LookupCorrection(int id, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (id < 0 || id >= NuCorrections.Expected) return false;
        if (Open != CapFactKind.Nu)
        {
            FocusStraddlers = false;
            InspectedPiece = null;
            Open = CapFactKind.Nu;
            more = false;
            InFlight = false;
        }
        SelectedCorrection = id;
        LookedUpCorrection = id;
        Safe.Raise(Changed);
        return true;
    }

    public string? PressCheckCorrections(UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (At == null) return LiveJumble.Off + ".";
        if (marks.Count == 0) return "Mark at least one correction first.";
        if (Open != CapFactKind.Nu)
        {
            FocusStraddlers = false;
            InspectedPiece = null;
            Open = CapFactKind.Nu;
            more = false;
        }
        checkPendingSet = marks.Select(p => (p.Key, p.Value)).ToArray();
        CheckingNu = true;
        CheckedNu = null;
        CheckNuError = null;
        InFlight = false;
        Safe.Raise(Changed);
        return null;
    }

    private void ClearNuCheckState()
    {
        CheckedNu = null;
        CheckingNu = false;
        CheckNuError = null;
        checkPendingSet = null;
    }

    public string? NuCheckLine
    {
        get
        {
            if (CheckingNu) return "Checking drafted corrections…";
            if (CheckNuError != null) return "Not known: " + CheckNuError + ".";
            if (CheckedNu is not { } check) return null;
            string set = string.Join(" ", check.Set.Select(p => "c" + p.Id.ToString("00", CultureInfo.InvariantCulture) + (p.Times > 0 ? "×+" : "×") + p.Times.ToString(CultureInfo.InvariantCulture)));
            string after = !check.Defined ? Numeral.Undefined.Word + " (" + check.Undefined + ")"
                : check.IsZero || check.Nonzero.Count == 0 ? "zero"
                : string.Join(" ", check.Nonzero.Select(n => n.Name.StartsWith("C5_", StringComparison.Ordinal) ? n.Name + "=" + n.Value.ToString(CultureInfo.InvariantCulture) : n.Name));
            return NuCorrectionCheck.AfterWords + ": " + after + " · " + set + " · " + NuCorrectionCheck.LabelWords;
        }
    }

    public string CorrectionLine(NuCorrection row) =>
        row.Label + " · " + row.Family + " · " + JumbleWords.Twists(row.Length) + " · ν " + FormatNuRow(row.Row)
        + (marks.TryGetValue(row.Id, out int m) ? " · ×" + (m > 0 ? "+" : "") + m.ToString(CultureInfo.InvariantCulture) : "");

    public static string FormatNuRow(IReadOnlyList<int> row)
    {
        if (row.Count != NuConstants.Count) return Numeral.Undefined.Word;
        var parts = new List<string>();
        for (int i = 0; i < NuConstants.Count; i++)
            if (row[i] != 0) parts.Add(NuModuli[i] == 2 ? NuNames[i] : NuNames[i] + "=" + row[i].ToString(CultureInfo.InvariantCulture));
        return parts.Count == 0 ? "zero" : string.Join(" ", parts);
    }

    // The open fact, or null while none is open.
    public CapFactPage? Page => Open is not { } kind ? null
        : At == null ? new(kind, CapFactState.Ended, LiveJumble.Off)
        : OfCap(kind) && Named == null ? new(kind, CapFactState.Ended, NoCap)
        : pages.GetValueOrDefault(KeyOf(kind)) ?? new(kind, CapFactState.Waiting);

    private (CapFactKind, int) KeyOf(CapFactKind kind) => (kind, kind == CapFactKind.Seat ? Seat : 0);

    // Once a frame. True when there is something new. `busy`: the window's own count at the named cap is still on its way.
    public bool Follow(Func<string, string?> observe, bool busy) => Follow(observe, busy, false);

    public bool Follow(Func<string, string?> observe, bool busy, bool cardOpenForNamed)
    {
        if (busy || At is not { } at) return false;
        // W5.7: host check of drafted corrections (sent as {"kind":"nu","corrections":[[id,times],...]}).
        if (CheckingNu && checkPendingSet is { Count: > 0 } wantedSet)
        {
            HostAnswer answer = HostAnswer.Ask(observe, NuCheckRequest(wantedSet), Name(CapFactKind.Nu), at, null);
            if (answer.Pending || answer is { Says: HostSays.Give, Whole: false }) { InFlight = true; return false; }
            InFlight = false;
            if (answer.Says is HostSays.Wait or HostSays.Off) return false;
            if (answer.Says == HostSays.End)
            {
                CheckingNu = false;
                checkPendingSet = null;
                CheckNuError = answer.Why;
                Safe.Raise(Changed);
                return true;
            }
            try
            {
                (CapFactPage nuPage, NuCheckFact? check) = ReadNuWithCheck(answer.Result, wantedSet);
                if (check == null) return false;
                pages[(CapFactKind.Nu, 0)] = nuPage;
                CheckedNu = check;
                CheckingNu = false;
                checkPendingSet = null;
                CheckNuError = null;
            }
            catch (Exception wrong) when (HostAnswer.Unreadable(wrong))
            {
                CheckingNu = false;
                checkPendingSet = null;
                CheckNuError = HostAnswer.Broken.Why;
            }
            Safe.Raise(Changed);
            return true;
        }
        if (Open is { } kind && Page is { } had && had.State != CapFactState.Ended && (had.State == CapFactState.Waiting || (more && had.More)))
        {
            int? cap = OfCap(kind) ? Named : null;
            long? after = had.State == CapFactState.Here ? had.Next : null;
            HostAnswer answer = HostAnswer.Ask(observe, Request(kind, cap, Seat, after), Name(kind), at, cap);
            if (answer.Pending || answer is { Says: HostSays.Give, Whole: false }) { InFlight = true; return false; }
            InFlight = false;
            if (answer.Says is HostSays.Wait or HostSays.Off) return false;
            CapFactPage page;
            try
            {
                page = answer.Says == HostSays.End ? Without(had, answer.Why) : Read(kind, answer.Result, had, cap, after);
            }
            catch (Exception wrong) when (HostAnswer.Unreadable(wrong)) { page = Without(had, HostAnswer.Broken.Why); }
            pages[KeyOf(kind)] = page; more = false;
            if (kind == CapFactKind.Covers && cap is int coversCap) cardCovers[coversCap] = page;
            Safe.Raise(Changed);
            return true;
        }
        // W5.1: ask covers for a pinned cap card only while the card is open and the cap is named by the solver.
        if (cardOpenForNamed && Named is int cardCap && !cardCovers.ContainsKey(cardCap))
        {
            var waiting = new CapFactPage(CapFactKind.Covers, CapFactState.Waiting);
            HostAnswer answer = HostAnswer.Ask(observe, Request(CapFactKind.Covers, cardCap, Seat, null), Name(CapFactKind.Covers), at, cardCap);
            if (answer.Pending || answer is { Says: HostSays.Give, Whole: false }) { InFlight = true; return false; }
            InFlight = false;
            if (answer.Says is HostSays.Wait or HostSays.Off) return false;
            CapFactPage page;
            try
            {
                page = answer.Says == HostSays.End ? Without(waiting, answer.Why) : Read(CapFactKind.Covers, answer.Result, waiting, cardCap, null);
            }
            catch (Exception wrong) when (HostAnswer.Unreadable(wrong)) { page = Without(waiting, HostAnswer.Broken.Why); }
            cardCovers[cardCap] = page;
            if (Named == cardCap) pages[(CapFactKind.Covers, 0)] = page;
            Safe.Raise(Changed);
            return true;
        }
        return false;

        // What is there stays there when a further page fails; it does not go on, and Line says so.
        static CapFactPage Without(CapFactPage had, string? why) => had.State == CapFactState.Here ? had with { Next = null, Why = why } : had with { State = CapFactState.Ended, Why = why };
    }

    public static string Name(CapFactKind kind) => kind switch
    {
        CapFactKind.Straddlers => "straddlers", CapFactKind.Covers => "covers", CapFactKind.Nu => "nu", CapFactKind.Seat => "seat_checks", _ => "exit_pieces",
    };

    private static string Request(CapFactKind kind, int? cap, int seat, long? after) => FormattableString.Invariant($"{{\"kind\":\"{Name(kind)}\"")
        + (cap is int c ? FormattableString.Invariant($",\"cap\":{c}") : "") + (kind == CapFactKind.Seat ? FormattableString.Invariant($",\"seat\":{seat}") : "")
        + (after is long a ? FormattableString.Invariant($",\"after\":{a}") : "") + "}";

    private static string NuCheckRequest(IReadOnlyList<(int Id, int Times)> set) =>
        "{\"kind\":\"nu\",\"corrections\":[" + string.Join(",", set.Select(p => FormattableString.Invariant($"[{p.Id},{p.Times}]"))) + "]}";

    private CapFactPage Read(CapFactKind kind, JsonElement result, CapFactPage had, int? cap, long? after)
    {
        CapFactPage here = had with { State = CapFactState.Here };
        switch (kind)
        {
            case CapFactKind.Straddlers:
                Same(result, cap);
                Straddler[] batch = result.GetProperty("rows").EnumerateArray().Select(ReadStraddler).ToArray();
                long prevPiece = after ?? (had.Straddlers.Count > 0 ? had.Straddlers[^1].Piece : -1);
                foreach (Straddler row in batch)
                {
                    if (row.Piece <= prevPiece) throw new FormatException("straddlers are not in ascending piece order");
                    prevPiece = row.Piece;
                }
                return here with { Total = result.GetProperty("total").GetInt64(), Next = NextOf(result, after), Straddlers = had.Straddlers.Concat(batch).ToArray() };
            case CapFactKind.Covers:
                CapCovers covers = CapCovers.FromRecord($"{{\"covers\":{{\"status\":\"completed\",\"parameters\":{result.GetProperty("parameters").GetRawText()},\"domain\":{result.GetProperty("domain").GetRawText()},\"answers\":{result.GetProperty("rows").GetRawText()}}}}}")!;
                return covers.Cap == cap ? here with { Covers = covers } : throw new FormatException("the covers are of another cap");
            case CapFactKind.Nu:
                return ReadNuPage(here, result);
            case CapFactKind.Seat:
                Same(result, cap);
                if (result.GetProperty("seat").GetInt32() != Seat) throw new FormatException("the checks are of another seat");
                return here with { Checks = result.GetProperty("checks").EnumerateArray().Select(c => (Item: c.GetProperty("item").GetInt32(), Row: c.GetProperty("check"))).Select(c => (c.Item, SliceAnswer.Read(c.Row, c.Item))).ToArray() };
            default:
                bool allowed = result.GetProperty("allowed").GetBoolean();
                int[] exitBatch = result.GetProperty("pieces").EnumerateArray().Select(p => p.GetInt32()).ToArray();
                long prevExit = after ?? (had.Pieces.Count > 0 ? had.Pieces[^1] : -1);
                foreach (int piece in exitBatch)
                {
                    if (piece <= prevExit) throw new FormatException("exit pieces are not in ascending piece order");
                    prevExit = piece;
                }
                return here with
                {
                    Total = result.GetProperty("total").GetInt64(), Next = NextOf(result, after),
                    Exit = new ExitFact(allowed, result.GetProperty("reason").GetString(), result.GetProperty("detail").GetString()),
                    Pieces = had.Pieces.Concat(exitBatch).ToArray(),
                };
        }
    }

    private static CapFactPage ReadNuPage(CapFactPage here, JsonElement result)
    {
        JsonElement nu = result.GetProperty("nu");
        bool defined = nu.GetProperty("defined").GetBoolean();
        NuCorrection[] catalogue = result.TryGetProperty("catalogue", out JsonElement catEl) && catEl.ValueKind == JsonValueKind.Array
            ? ReadCatalogue(catEl)
            : Array.Empty<NuCorrection>();
        return here with
        {
            Nu = new NuFact(defined, defined ? null : NuReason(nu.GetProperty("undefined").GetString()),
                defined ? nu.GetProperty("nonzero").EnumerateArray().Select(n => (n[0].GetString()!, n[1].GetInt32())).ToArray() : Array.Empty<(string, int)>()),
            Catalogue = catalogue,
        };
    }

    private static NuCorrection[] ReadCatalogue(JsonElement catEl)
    {
        int count = catEl.GetArrayLength();
        if (count == 0) return Array.Empty<NuCorrection>();
        var list = new NuCorrection[count];
        int expectedId = 0;
        foreach (JsonElement item in catEl.EnumerateArray())
        {
            int id = item.GetProperty("id").GetInt32();
            if (id != expectedId++) throw new FormatException("corrections are not in ascending id order");
            string family = item.GetProperty("family").GetString()!;
            int length = item.GetProperty("length").GetInt32();
            int[] row = item.GetProperty("row").EnumerateArray().Select(v => v.GetInt32()).ToArray();
            if (length <= 0 || row.Length != NuConstants.Count) throw new FormatException("correction row has invalid length or width");
            list[id] = new NuCorrection(id, family, length, row);
        }
        return list;
    }

    private static (CapFactPage Page, NuCheckFact? Check) ReadNuWithCheck(JsonElement result, IReadOnlyList<(int Id, int Times)> wantedSet)
    {
        CapFactPage page = ReadNuPage(new CapFactPage(CapFactKind.Nu, CapFactState.Here), result);
        if (!result.TryGetProperty("check", out JsonElement checkEl) || checkEl.ValueKind != JsonValueKind.Object)
            return (page, null);
        var returnedSet = checkEl.GetProperty("set").EnumerateArray().Select(p => (p[0].GetInt32(), p[1].GetInt32())).ToArray();
        if (!returnedSet.SequenceEqual(wantedSet)) return (page, null);
        bool labelsNotPredicted = !checkEl.TryGetProperty("labels_not_predicted", out JsonElement lnp) || lnp.GetBoolean();
        if (!labelsNotPredicted) throw new FormatException("check claims labels are predicted");
        bool defined = checkEl.GetProperty("defined").GetBoolean();
        if (!defined)
        {
            string why = NuReason(checkEl.GetProperty("undefined").GetString());
            return (page, new NuCheckFact(returnedSet, false, why, Array.Empty<(string, int)>(), false, true));
        }
        var nonzero = checkEl.GetProperty("nonzero").EnumerateArray().Select(n => (n[0].GetString()!, n[1].GetInt32())).ToArray();
        bool isZero = checkEl.GetProperty("is_zero").GetBoolean();
        return (page, new NuCheckFact(returnedSet, true, null, nonzero, isZero, true));
    }

    private static void Same(JsonElement result, int? cap)
    {
        if (result.GetProperty("cap").GetInt32() != cap) throw new FormatException("the answer is of another cap");
    }

    // Where the next page begins. A page that does not go forward would be asked for again and again.
    private static long? NextOf(JsonElement result, long? after)
    {
        JsonElement next = result.GetProperty("next");
        if (next.ValueKind == JsonValueKind.Null) return null;
        return next.GetInt64() is var at && at > (after ?? -1) ? at : throw new FormatException("the next page does not go forward");
    }

    private static Straddler ReadStraddler(JsonElement row) => new(row.GetProperty("piece").GetInt32(), row.GetProperty("orbit").GetInt32(),
        row.GetProperty("vertex_below").GetInt32(), row.GetProperty("vertex_above").GetInt32(), Exact(row.GetProperty("h_below")), Exact(row.GetProperty("h_above")));

    // An exact number (a + b√5)/d of the engine, [a, b, d], in full.
    private static string Exact(JsonElement triple)
    {
        string a = triple[0].GetRawText(), b = triple[1].GetRawText(), d = triple[2].GetRawText();
        string top = b == "0" ? a : (a == "0" ? "" : a + (b[0] == '-' ? " − " : " + ")) + (a == "0" ? b : b.TrimStart('-')) + "√5";
        return d == "1" ? top : (b == "0" || a == "0" ? top : "(" + top + ")") + "/" + d;
    }

    private static string NuReason(string? reason) => reason switch
    {
        "off_lattice" => "pieces are off the lattice",
        "pieces_collide" => "two pieces stand in one place",
        _ => "the host gives no reason",
    };

    // The fact in one sentence, for its head, and a second one where its list could not be fetched to the end.
    public string? Line => Page is not { } page ? null : Fact(page) + (page is { State: CapFactState.Here, Why: { } why }
        ? $" The list stops at {LiveJumble.N(page.Straddlers.Count + page.Pieces.Count)} of {LiveJumble.N(page.Total ?? 0)}: {why}." : "");

    // W5.3 & W5.6: explicit partial/stopped count line so a partial or stopped list is never presented as whole.
    public static string ListStatus(CapFactPage page)
    {
        if (page.State != CapFactState.Here || page.Kind is not (CapFactKind.Straddlers or CapFactKind.Exit)) return "";
        int shown = page.Straddlers.Count + page.Pieces.Count;
        long total = page.Total ?? shown;
        if (total == 0) return "";
        if (page.Why is { } why) return $"Showing {LiveJumble.N(shown)} of {LiveJumble.N(total)} (stopped: {why}).";
        if (page.More || shown < total) return $"Showing {LiveJumble.N(shown)} of {LiveJumble.N(total)}.";
        return $"Showing all {LiveJumble.N(shown)}.";
    }

    // W5.3: exact certificate fields for one piece lying across the cut.
    public static IReadOnlyList<(string Label, string Value)> CertificateFields(Straddler straddler, int cap) => new[]
    {
        ("piece", PlaceNames.Listed(straddler.Piece)),
        ("number", straddler.Piece.ToString(CultureInfo.InvariantCulture)),
        ("cap", CapNaming.Cell(cap)),
        ("orbit", OrbitAtlas.Name(straddler.Orbit)),
        ("corner below the cut", FormattableString.Invariant($"vertex {straddler.VertexBelow} · height {straddler.Below}")),
        ("corner above the cut", FormattableString.Invariant($"vertex {straddler.VertexAbove} · height {straddler.Above}")),
    };

    // W5.5: separate counts and per-turn rows for a seat's twelve checks ("not known" is never merged into "blocked").
    public static SeatCheckCounts CountSeats(IReadOnlyList<(int Item, SliceAnswer Check)> checks)
    {
        int possible = checks.Count(c => c.Check is { State: SliceState.Checked, Allowed: true });
        int blocked = checks.Count(c => c.Check is { State: SliceState.Checked, Allowed: false });
        int undecided = checks.Count(c => c.Check.State == SliceState.Undecided);
        int notKnown = checks.Count - possible - blocked;
        return new SeatCheckCounts(possible, blocked, notKnown, undecided);
    }

    public static IReadOnlyList<SeatCheckRow> SeatRows(int cap, int seat, IReadOnlyList<(int Item, SliceAnswer Check)> checks, SeatKeys? keys = null)
    {
        Dictionary<int, string?>? byItem = keys != null && seat is >= 1 and <= SeatKeys.Seats
            ? keys.Seat(seat).Twists.ToDictionary(t => t.Item, t => (string?)t.With)
            : null;
        return checks.Select(c =>
        {
            string verdict = c.Check is { State: SliceState.Checked, Allowed: true } ? "possible"
                : c.Check is { State: SliceState.Checked, Allowed: false } ? "blocked"
                : "not known";
            string? detail = c.Check.State == SliceState.Undecided ? "undecided" : null;
            IReadOnlyList<int> blocking = c.Check is { State: SliceState.Checked, Allowed: false, Crossing: { Count: > 0 } by } ? by : Array.Empty<int>();
            string? key = byItem != null && byItem.TryGetValue(c.Item, out string? chord) ? chord : null;
            return new SeatCheckRow(c.Item, PinnedMenu.Turn(cap, c.Item), key, verdict, detail, blocking);
        }).ToArray();
    }

    private string Fact(CapFactPage page) => page switch
    {
        { State: CapFactState.Waiting } => "Not known yet.",
        { State: CapFactState.Ended, Why: NoCap } => NoCap,
        { State: CapFactState.Ended } => "Not known: " + page.Why + ".",
        { Kind: CapFactKind.Straddlers } => page.Total switch
        {
            0 => $"No piece lies across the cut of cap {Cell}.",
            1 => $"1 piece lies across the cut of cap {Cell}.",
            var n => $"{LiveJumble.N(n ?? 0)} pieces lie across the cut of cap {Cell}.",
        },
        { Kind: CapFactKind.Covers } => page.Covers!.DomainLine(),
        { Kind: CapFactKind.Nu, Nu: { } nu } => !nu.Defined ? "ν is not defined: " + nu.Undefined + "." : nu.Nonzero.Count == 0 ? "ν is zero."
            : "ν: " + string.Join(" ", nu.Nonzero.Select(n => n.Name.StartsWith("C5_", StringComparison.Ordinal) ? n.Name + "=" + n.Value.ToString(CultureInfo.InvariantCulture) : n.Name)),
        { Kind: CapFactKind.Seat } => $"Seat {Seat.ToString(CultureInfo.InvariantCulture)} at cap {Cell}: {page.Checks.Count(c => c.Check.Allowed)} of {page.Checks.Count} twists are possible{Others(page.Checks)}.",
        _ => ExitLine(page),
    };

    // The twists of a seat that are not possible, and those of which that is not known: they are not the same.
    private static string Others(IReadOnlyList<(int Item, SliceAnswer Check)> checks)
    {
        int blocked = checks.Count(c => c.Check is { State: SliceState.Checked, Allowed: false }), undecided = checks.Count(c => c.Check.State == SliceState.Undecided);
        int unknown = checks.Count(c => c.Check.State is not (SliceState.Checked or SliceState.Undecided));
        return string.Concat(new[] { (blocked, "blocked"), (undecided, "undecided"), (unknown, "not known") }.Where(of => of.Item1 > 0)
            .Select(of => FormattableString.Invariant($", {of.Item1} {(of.Item1 == 1 ? "is" : "are")} {of.Item2}")));
    }

    private string Cell => CapNaming.Cell(Named!.Value);

    public bool WantsStraddlers(JumbleHead at, int cap) =>
        At == at && Named == cap && Open == CapFactKind.Straddlers && Page is { Kind: CapFactKind.Straddlers, State: CapFactState.Waiting };

    public (Numeral U, string? Why)? StraddlerCountFor(JumbleHead at, int cap)
    {
        if (At != at || Named != cap || !pages.TryGetValue((CapFactKind.Straddlers, 0), out CapFactPage? page)) return null;
        if (page.State == CapFactState.Here && page.Total is long total) return (Numeral.Of(total), null);
        if (page.State == CapFactState.Ended)
            return (page.Why == CapStraddlers.AtLimit ? Numeral.Incomplete : Numeral.Undefined, page.Why);
        return null;
    }

    public CapFactPage? CardCoversPage(int cap) => At != null && cardCovers.TryGetValue(cap, out CapFactPage? page) ? page : null;

    // W5.1, W5.2: live cap card cover fields ("covered by", "covers", "undefined covers").
    // Undefined carries the host's reason and never reads "no" or "0"; refused caps show the host's refusal.
    public IReadOnlyList<CardField> CardCoversFields(int cap, bool jumbled)
    {
        if (!jumbled || At == null)
            return UnknownCardFields(LiveJumble.Off);
        if (cardCovers.TryGetValue(cap, out CapFactPage? page))
        {
            if (page.State == CapFactState.Here && page.Covers is { } cov)
            {
                int byAnswered = cov.Rows.Count(r => r.CoveredBy != CoverAnswer.Undefined);
                int covAnswered = cov.Rows.Count(r => r.Covers != CoverAnswer.Undefined);
                return new[]
                {
                    new CardField("covered by", FormatCoverDirection(cov.CoveredBy, byAnswered, cov.Rows.Count), true),
                    new CardField("covers", FormatCoverDirection(cov.CoversCaps, covAnswered, cov.Rows.Count), true),
                    new CardField("undefined covers", FormatUndefinedCovers(cov), true),
                };
            }
            return UnknownCardFields("not known: " + (page.Why ?? "the host gives no reason"));
        }
        return UnknownCardFields(Named == cap ? LiveJumble.NotYet : "name cap " + CapNaming.Cell(cap) + " to check");
    }

    private static CardField[] UnknownCardFields(string text) => new[]
    {
        new CardField("covered by", text, false),
        new CardField("covers", text, false),
        new CardField("undefined covers", text, false),
    };

    private static string FormatCoverDirection(IReadOnlyList<int> yes, int answered, int total)
    {
        if (yes.Count > 0) return string.Join(" ", yes.Select(CapNaming.Cell));
        if (answered == 0) return "undefined (0 of " + total.ToString(CultureInfo.InvariantCulture) + " answered)";
        if (answered < total) return "none of " + answered.ToString(CultureInfo.InvariantCulture) + " answered";
        return "none";
    }

    private static string FormatUndefinedCovers(CapCovers cov)
    {
        var lines = cov.UndefinedLines().Where(u => u.Caps.Count > 0).ToArray();
        if (lines.Length == 0) return "none";
        return string.Join("; ", lines.Select(u =>
            (u.Direction.Length > 0 ? u.Direction + " · " : "") + u.Head + ": " + string.Join(" ", u.Caps.Select(CapNaming.Cell))));
    }

    private static string ExitLine(CapFactPage page)
    {
        string many = LiveJumble.N(page.Total ?? 0);
        return page.Exit!.Allowed ? "Jumble can be switched off here." : "Jumble stays on: " + page.Exit.Reason switch
        {
            "off_lattice" => (page.Total == 1 ? "1 piece is" : many + " pieces are") + " off the lattice.",
            "centre_displaced" => (page.Total == 1 ? "1 centre is" : many + " centres are") + " not in place.",
            "pieces_collide" => "two pieces stand in one place.",
            "nu_nonzero" => "ν is not zero.",
            _ => "it is not shown that this state can be reached without Jumble.",
        };
    }
}
