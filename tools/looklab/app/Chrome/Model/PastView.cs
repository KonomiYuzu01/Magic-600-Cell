using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 past view: pure state machine for looking at an earlier solve state in history.view.
public sealed record PastDrawn(long Position, long Entry, string Digest);
public sealed record PastFilmState(string View, long Solve, string Status, long? Position, long? Entry, long Calculated, string? Why, PastDrawn? Drawn);
public sealed record PastSolveId(long Solve);

public interface IPastHost
{
    string? OpenView(string view, string source, UserEvent? asked);
    (PastFilmState? State, string? Error) FilmOpen(string view);
    (PastFilmState? State, string? Error) FilmAt(string view, uint position);
    (PastFilmState? State, string? Error) FilmState(string view);
    void FilmClose(string view, UserEvent? asked);
    long? ReadSolve(SolveMoment present);
}

public sealed class PastView
{
    public const string Icon = "kind.read", NoViewWords = "no history view is open", SelectEntryWords = "Select an entry in History.",
        MakingWords = "Preparing the earlier state.", NoSlotWords = "All four panes are in use.", NoRoomWords = "Resize the window to show this view.",
        MissingEntryWords = "That entry is not in this record.", NoneDrawnWords = "No earlier state drawn yet";
    public static readonly SolveRequest<PastSolveId> SolveRequest = new("{\"read\":\"solve.completion\",\"limit\":0,\"after\":null,\"at\":null}",
        root => new PastSolveId(root.GetProperty("value").GetProperty("solve").GetInt64()));

    private readonly Dictionary<long, long> _entries = new();
    private string? _opening;
    private SolveMoment? _moment;
    private long? _solve, _reopenedFor;
    private string _status = "";
    private long _calculated, _generation;
    private bool _dirtyFilm;

    public bool IsOpen { get; private set; }
    public bool FilmOpen { get; private set; }
    public long? Wanted { get; private set; }
    public long? SeekedPos { get; private set; }
    public long? SeekedEntry { get; private set; }
    public PastDrawn? Drawn { get; private set; }
    public bool HasSlot { get; private set; } = true;
    public bool Fits { get; private set; } = true;
    public bool MissingEntry { get; private set; }
    public string? Error { get; private set; }
    public long Generation => _generation;
    public bool CanBindPane => IsOpen && FilmOpen && Wanted != null && !MissingEntry && Error == null && HasSlot && Fits && _status == "ready" && SeekedEntry == Wanted;
    public bool ShowsPicture => CanBindPane && Drawn != null;
    public event Action? Changed;

    public static string Argument(long entry) => $"history:{entry.ToString(CultureInfo.InvariantCulture)}";
    public static long? ParseEntry(string? arg) => !string.IsNullOrWhiteSpace(arg) && arg.Trim() is var s && s.StartsWith("history:", StringComparison.OrdinalIgnoreCase)
        && long.TryParse(s[8..], NumberStyles.None, CultureInfo.InvariantCulture, out long n) ? n : null;
    public static bool Handles(string command, string? arg) => command switch { HistoryViews.OpenRow => IsSelf(arg) || ParseEntry(arg) != null, HistoryViews.CloseRow or FreeViews.ReturnRow => IsSelf(arg), _ => false };
    private static bool IsSelf(string? arg) => string.IsNullOrWhiteSpace(arg) || arg.Trim() is HistoryViews.Source or HistoryViews.Pane;
    public static bool AllowsPointerAction(bool isCameraDrag) => isCameraDrag;
    public static int? AllocatePaneSlot(int livePaneCount, bool wantPast, int maxPanes = ViewPanes.MaxPanes) => wantPast && livePaneCount >= 0 && livePaneCount < maxPanes ? livePaneCount : null;
    public string? Unavailable(string command, string? arg, bool hasSession) => !hasSession ? SessionRows.NoSession : !Handles(command, arg) ? command == HistoryViews.OpenRow ? HistoryViews.NeedsEntry : NoViewWords : command == HistoryViews.OpenRow || IsOpen ? null : NoViewWords;

    // Strictly from the host's drawn field; never says "now" and never names an unconfirmed entry.
    public string HeadLine(Func<long, (int? Step, int Total)> describe)
    {
        if (Drawn is not { } drawn) return NoneDrawnWords;
        var (step, total) = describe(drawn.Entry);
        return drawn.Entry == 0 ? (total > 0 ? $"At start (0 of {total})" : "At start") : step is int s && total > 0 ? $"After step {s} of {total}" : $"After entry {drawn.Entry}";
    }

    public string? StatusSentence => !IsOpen ? null : Wanted == null ? SelectEntryWords : Error ?? (MissingEntry ? MissingEntryWords
        : !HasSlot ? NoSlotWords : !Fits ? NoRoomWords : _status == "pending" || SeekedEntry != Wanted || Drawn == null ? MakingWords : null);

    public void SetRoom(bool hasSlot, bool fits) { if ((HasSlot, Fits) != (hasSlot, fits)) { (HasSlot, Fits) = (hasSlot, fits); Safe.Raise(Changed); } }
    public void BindFailed(string why) { if (Error != why) { Error = why; Safe.Raise(Changed); } }
    public void Open(long? entry, IPastHost host, UserEvent? asked) { (IsOpen, Error, MissingEntry, _reopenedFor) = (true, null, false, null); if (entry != null) Wanted = entry; if (Wanted != null) EnsureAndSeek(host, asked); Safe.Raise(Changed); }
    public void Select(long? entry, IPastHost host, UserEvent? asked) { if (!IsOpen || entry == null || (entry == Wanted && !MissingEntry && Error == null)) return; (Wanted, MissingEntry, Error, _reopenedFor) = (entry, false, null, null); EnsureAndSeek(host, asked); Safe.Raise(Changed); }
    public void Committed(long? newestEntry, IPastHost host, UserEvent? asked) { if (!IsOpen) return; (Wanted, MissingEntry, Error, _reopenedFor) = (newestEntry, false, null, null); if (Wanted != null) EnsureAndSeek(host, asked); Safe.Raise(Changed); }
    public void CloseSolve(IPastHost host) { Close(host); (_opening, _moment, _solve) = (null, null, null); }
    public void ReceiveLateForTest(PastFilmState state, long generation, string opening) { if (IsOpen && generation == _generation && opening == _opening && Apply(state)) Safe.Raise(Changed); }

    public void Close(IPastHost host, UserEvent? asked = null)
    {
        bool had = IsOpen || FilmOpen;
        if (FilmOpen) host.FilmClose(HistoryViews.Source, asked);
        _entries.Clear(); _generation++;
        (IsOpen, FilmOpen, Wanted, SeekedPos, SeekedEntry, Drawn, MissingEntry, Error, _status, _calculated, _dirtyFilm, _reopenedFor) = (false, false, null, null, null, null, false, null, "", 0, false, null);
        if (had) Safe.Raise(Changed);
    }

    public void Take(CommandReceipt receipt, IPastHost host)
    {
        if (receipt.Opens || (_opening != null && receipt.Opening != null && receipt.Opening != _opening)) { Close(host); (_opening, _moment, _solve) = (receipt.Opening, receipt.Moment, null); return; }
        if (receipt.Row == "session.reset") { Close(host); _moment = receipt.Moment ?? _moment; return; }
        _moment = receipt.Moment ?? _moment; _opening ??= receipt.Opening;
        if (receipt.Moved) _dirtyFilm = true;
    }

    public void Step(IPastHost host, bool waits)
    {
        if (!IsOpen || waits) return;
        if (!FilmOpen) { if (Wanted != null && Error == null && !MissingEntry) { EnsureAndSeek(host, null); Safe.Raise(Changed); } return; }
        var (state, err) = host.FilmState(HistoryViews.Source);
        if (err != null) { (Error, Drawn) = (err, null); Safe.Raise(Changed); return; }
        if (state == null) return;
        bool changed = Apply(state);
        if (Wanted is long target && _status == "ready" && (SeekedEntry != target || MissingEntry) && Error == null) { Seek(target, host, null); changed = true; }
        if (changed) Safe.Raise(Changed);
    }

    private void EnsureAndSeek(IPastHost host, UserEvent? asked) { if (!FilmOpen) StartFilm(host, asked); if (FilmOpen && Wanted is long target && _status == "ready" && Error == null) Seek(target, host, asked); }

    private void StartFilm(IPastHost host, UserEvent? asked)
    {
        if (FilmOpen) { host.FilmClose(HistoryViews.Source, asked); FilmOpen = false; }
        _generation++; _entries.Clear();
        (SeekedPos, SeekedEntry, Drawn, _status, _calculated, _dirtyFilm) = (null, null, null, "pending", 0, false);
        if (_solve is not { } solve)
        {
            if (_moment is not { } moment) { Error = SessionRows.NoSession; return; }
            if ((_solve = host.ReadSolve(moment)) is not { } read) { Error = "Could not read the current solve."; return; }
            solve = read;
        }
        if (host.OpenView(HistoryViews.Source, $"record/{solve.ToString(CultureInfo.InvariantCulture)}", asked) is { } openErr) { Error = openErr; return; }
        var (state, err) = host.FilmOpen(HistoryViews.Source);
        if (err != null || state == null) { host.FilmClose(HistoryViews.Source, asked); Error = err ?? "Could not start the record."; return; }
        FilmOpen = true; Apply(state);
    }

    private bool Apply(PastFilmState state)
    {
        var before = (Drawn, _status, Error);
        (_status, _calculated) = (state.Status, state.Calculated);
        if (state.Position is long p && state.Entry is long e) { _entries[p] = e; (SeekedPos, SeekedEntry) = (p, e); }
        if (state.Status == "stopped") (Error, Drawn) = (state.Why ?? "The record stopped.", null);
        else if (state.Drawn != null) (Drawn, Error) = (state.Drawn, null);
        else if (MissingEntry) Drawn = null;
        return before != (Drawn, _status, Error);
    }

    private void Seek(long target, IPastHost host, UserEvent? asked)
    {
        long lo = 0, hi = _calculated - 1, best = -1;
        while (lo <= hi) { long mid = lo + (hi - lo) / 2; if (EntryAt(mid, host) is not { } entry) return; if (entry <= target) { best = mid; lo = mid + 1; } else hi = mid - 1; }
        if (best >= 0 && _entries.TryGetValue(best, out long found) && found == target)
        {
            if (SeekedPos != best) { var (st, err) = host.FilmAt(HistoryViews.Source, (uint)best); if (err != null || st == null) { Error = err ?? "Could not show that step."; return; } Apply(st); }
            (SeekedPos, SeekedEntry, MissingEntry, Error) = (best, target, false, null);
        }
        else if (_status == "ready")
        {
            if (_dirtyFilm && _reopenedFor != target) { _reopenedFor = target; StartFilm(host, asked); if (FilmOpen && _status == "ready" && Error == null) Seek(target, host, asked); return; }
            (MissingEntry, Drawn, SeekedPos, SeekedEntry) = (true, null, null, null);
        }
    }

    private long? EntryAt(long pos, IPastHost host)
    {
        if (_entries.TryGetValue(pos, out long known)) return known;
        var (st, err) = host.FilmAt(HistoryViews.Source, (uint)pos);
        if (err != null || st == null) { Error = err ?? "Could not read that step."; return null; }
        Apply(st); return st.Entry;
    }

    public static PastFilmState? ParseState(string json)
    {
        try
        {
            using var doc = JsonDocument.Parse(json); var r = doc.RootElement;
            PastDrawn? drawn = r.TryGetProperty("drawn", out var d) && d.ValueKind == JsonValueKind.Object ? new(d.GetProperty("position").GetInt64(), d.GetProperty("entry").GetInt64(), d.GetProperty("digest").GetString() ?? "") : null;
            static long? Num(JsonElement e, string k) => e.TryGetProperty(k, out var v) && v.ValueKind == JsonValueKind.Number ? v.GetInt64() : null;
            static string? Str(JsonElement e, string k) => e.TryGetProperty(k, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;
            return new(Str(r, "view") ?? "", Num(r, "solve") ?? 0, Str(r, "status") ?? "", Num(r, "position"), Num(r, "entry"), Num(r, "calculated") ?? 0, Str(r, "why"), drawn);
        }
        catch { return null; }
    }
}
