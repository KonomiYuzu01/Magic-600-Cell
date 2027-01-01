using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 past view: pure state machine and pane drag guard for looking at an earlier solve state in history.view.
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

// Tracks a camera drag started inside history.view so main views never lose their press and never see pane drag events.
public sealed class PastDrag
{
    private int _button;
    public bool Active => _button != 0;
    public bool Owned { get; private set; }
    public void Reset() => (_button, Owned) = (0, false);

    public bool Follow(bool blocked, bool isPress, bool isRelease, bool isMotion, int button, bool ctrl, bool inPast, Func<bool> followPast, Action? cancel = null)
    {
        Owned = false;
        if (blocked) { if (_button != 0) { _button = 0; cancel?.Invoke(); } return false; }
        if (isPress) { if (_button == 0 && button != 0 && !ctrl && inPast) { _button = button; Owned = true; return followPast(); } return false; }
        if (_button == 0) return false;
        if (isMotion) { Owned = true; return followPast(); }
        if (isRelease && button == _button) { _button = 0; Owned = true; return followPast(); }
        return false;
    }

    public bool DispatchForTest(bool blocked, bool isPress, bool isRelease, bool isMotion, int button, bool ctrl, bool inPast, Func<bool> followMain, Func<bool> followPast)
    { bool past = Follow(blocked, isPress, isRelease, isMotion, button, ctrl, inPast, followPast); return (!Owned && followMain()) || past; }
}

public sealed class PastView
{
    public const long SampledPositions = 1800;
    public const int MaxProbesPerFrame = 2;
    public const string Icon = "kind.read", NoViewWords = "no history view is open", SelectEntryWords = "Select an entry in History.",
        MakingWords = "Preparing the earlier state.", NoSlotWords = "All four panes are in use.", NoRoomWords = "Resize the window to show this view.",
        MissingEntryWords = "That entry is not in this record.", NoneDrawnWords = "No earlier state drawn yet",
        DroppedWords = "Open this record first.", SampledNote = " \u00b7 long solve keeps some steps";
    public static readonly SolveRequest<PastSolveId> SolveRequest = new("{\"read\":\"solve.completion\",\"limit\":0,\"after\":null,\"at\":null}",
        root => new PastSolveId(root.GetProperty("value").GetProperty("solve").GetProperty("entry").GetInt64()));

    private readonly Dictionary<long, long> _entries = new();
    private string? _opening;
    private SolveMoment? _moment;
    private long? _solve, _reopenedFor, _searchFor, _resolvedFor;
    private string _status = "";
    private long _calculated, _generation, _lo, _hi, _best;
    private bool _dirtyFilm, _sampled, _retriedDrop;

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
    /// <summary>Whether there is a picture to show, with or without room for it. The window measures the stage by this one, or a lost place never comes back.</summary>
    public bool WantsPane => IsOpen && FilmOpen && Wanted != null && _resolvedFor == Wanted && SeekedPos != null && !MissingEntry && Error == null && _status == "ready";
    public bool CanBindPane => WantsPane && HasSlot && Fits;
    public bool ShowsPicture => CanBindPane && Drawn != null;
    public event Action? Changed;

    public static string Argument(long entry) => $"history:{entry.ToString(CultureInfo.InvariantCulture)}";
    public static long? ParseEntry(string? arg) => !string.IsNullOrWhiteSpace(arg) && arg.Trim() is var s && s.StartsWith("history:", StringComparison.OrdinalIgnoreCase) && long.TryParse(s[8..], NumberStyles.None, CultureInfo.InvariantCulture, out long n) ? n : null;
    public static bool Handles(string command, string? arg) => command switch { HistoryViews.OpenRow => IsSelf(arg) || ParseEntry(arg) != null, HistoryViews.CloseRow or FreeViews.ReturnRow => IsSelf(arg), _ => false };
    private static bool IsSelf(string? arg) => string.IsNullOrWhiteSpace(arg) || arg.Trim() is HistoryViews.Source or HistoryViews.Pane;
    public static bool AllowsPointerAction(bool isCameraDrag) => isCameraDrag;
    public static int? AllocatePaneSlot(int livePaneCount, bool wantPast, int maxPanes = ViewPanes.MaxPanes) => wantPast && livePaneCount >= 0 && livePaneCount < maxPanes ? livePaneCount : null;
    public string? Unavailable(string command, string? arg, bool hasSession) => !hasSession ? SessionRows.NoSession : !Handles(command, arg) ? command == HistoryViews.OpenRow ? HistoryViews.NeedsEntry : NoViewWords : command == HistoryViews.OpenRow || IsOpen ? null : NoViewWords;

    // Strictly from the host's drawn field; never says "now" and never names an unconfirmed or un-drawn entry.
    public string HeadLine(Func<long, (int? Step, int Total)> describe)
    {
        if (Drawn is not { } drawn) return NoneDrawnWords;
        var (step, total) = describe(drawn.Entry);
        string line = drawn.Entry == 0 ? (total > 0 ? $"At start (0 of {total})" : "At start") : step is int s && total > 0 ? $"After step {s} of {total}" : $"After entry {drawn.Entry}";
        return _sampled && SeekedPos == drawn.Position ? line + SampledNote : line;
    }

    public string? StatusSentence => !IsOpen ? null : Wanted == null ? SelectEntryWords : Error ?? (MissingEntry ? MissingEntryWords : !HasSlot ? NoSlotWords : !Fits ? NoRoomWords : _status == "pending" || _resolvedFor != Wanted || Drawn == null ? MakingWords : null);
    public void SetRoom(bool hasSlot, bool fits) { if ((HasSlot, Fits) != (hasSlot, fits)) { (HasSlot, Fits) = (hasSlot, fits); Safe.Raise(Changed); } }
    public void BindFailed(string why) { if (why == DroppedWords) { DropFilm(null, false); Safe.Raise(Changed); } else if (Error != why) { Error = why; Safe.Raise(Changed); } }
    public void Open(long? entry, IPastHost host, UserEvent? asked) { (IsOpen, Error, MissingEntry, _reopenedFor, _retriedDrop) = (true, null, false, null, false); if (entry != null) { Wanted = entry; ResetSearch(); } if (Wanted != null) EnsureAndSeek(host, asked); Safe.Raise(Changed); }
    public void Select(long? entry, IPastHost host, UserEvent? asked) { if (!IsOpen || entry == null || (entry == Wanted && !MissingEntry && Error == null)) return; (Wanted, MissingEntry, Error, _reopenedFor, _retriedDrop) = (entry, false, null, null, false); ResetSearch(); EnsureAndSeek(host, asked); Safe.Raise(Changed); }
    public void Committed(long? presentEntry, IPastHost host, UserEvent? asked) { if (!IsOpen) return; (Wanted, MissingEntry, Error, _reopenedFor, _retriedDrop) = (presentEntry, false, null, null, false); ResetSearch(); if (Wanted != null) EnsureAndSeek(host, asked); Safe.Raise(Changed); }
    public void CloseSolve(IPastHost host) { Close(host); (_opening, _moment, _solve) = (null, null, null); }
    public void ReceiveLateForTest(PastFilmState state, long generation, string opening) { if (IsOpen && generation == _generation && opening == _opening && Apply(state)) Safe.Raise(Changed); }
    public void Close(IPastHost host, UserEvent? asked = null) { bool had = IsOpen || FilmOpen; DropFilm(host, true, asked); (IsOpen, Wanted, MissingEntry, Error, _reopenedFor, _retriedDrop) = (false, null, false, null, null, false); if (had) Safe.Raise(Changed); }

    public void Take(CommandReceipt receipt, IPastHost host)
    {
        if (receipt.Opens || (_opening != null && receipt.Opening != null && receipt.Opening != _opening)) { Close(host); (_opening, _moment, _solve) = (receipt.Opening, receipt.Moment, null); return; }
        if (receipt.Row == "session.reset") { Close(host); _moment = receipt.Moment ?? _moment; return; }
        _moment = receipt.Moment ?? _moment; _opening ??= receipt.Opening;
        if (receipt.Row is "session.scramble" or "file.log.import") { DropFilm(host, true); (MissingEntry, Error, _reopenedFor, _retriedDrop) = (false, null, null, false); if (IsOpen && Wanted != null) { EnsureAndSeek(host, null); Safe.Raise(Changed); } return; }
        if (receipt.Moved) _dirtyFilm = true;
    }

    public void Step(IPastHost host, bool waits)
    {
        if (!IsOpen) return;
        if (!FilmOpen) { if (!waits && Wanted != null && Error == null && !MissingEntry) { EnsureAndSeek(host, null); Safe.Raise(Changed); } return; }
        var (state, err) = host.FilmState(HistoryViews.Source);
        if (err != null) { HandleError(err, host, !waits); return; }
        _retriedDrop = false;
        if (state == null) return;
        bool changed = Apply(state);
        if (!waits && Wanted is long target && _status == "ready" && _resolvedFor != target && !MissingEntry && Error == null) changed |= SeekStep(target, host, null);
        if (changed) Safe.Raise(Changed);
    }

    private void ResetSearch() => (_searchFor, _resolvedFor, _sampled) = (null, null, false);
    private void DropFilm(IPastHost? host, bool closeHost, UserEvent? asked = null)
    {
        if (closeHost && FilmOpen && host != null) host.FilmClose(HistoryViews.Source, asked);
        _entries.Clear(); _generation++;
        (FilmOpen, _solve, SeekedPos, SeekedEntry, Drawn, _status, _calculated, _dirtyFilm, _searchFor, _resolvedFor, _sampled) = (false, null, null, null, null, "", 0, false, null, null, false);
    }
    private void EnsureAndSeek(IPastHost host, UserEvent? asked) { if (!FilmOpen) StartFilm(host, asked); if (FilmOpen && Wanted is long target && _status == "ready" && _resolvedFor != target && Error == null) SeekStep(target, host, asked); }

    private void StartFilm(IPastHost host, UserEvent? asked)
    {
        if (FilmOpen) { host.FilmClose(HistoryViews.Source, asked); FilmOpen = false; }
        _generation++; _entries.Clear(); ResetSearch();
        (SeekedPos, SeekedEntry, Drawn, _status, _calculated, _dirtyFilm) = (null, null, null, "pending", 0, false);
        if (_solve is not { } solve) { if (_moment is not { } moment) { Error = SessionRows.NoSession; return; } if ((_solve = host.ReadSolve(moment)) is not { } read) { Error = "Could not read the current solve."; return; } solve = read; }
        if (host.OpenView(HistoryViews.Source, $"record/{solve.ToString(CultureInfo.InvariantCulture)}", asked) is { } openErr) { Error = openErr; return; }
        var (state, err) = host.FilmOpen(HistoryViews.Source);
        if (err != null || state == null) { host.FilmClose(HistoryViews.Source, asked); Error = err ?? "Could not start the record."; return; }
        FilmOpen = true; Apply(state);
    }

    private void HandleError(string err, IPastHost host, bool canRetry)
    {
        if (err == DroppedWords)
        {
            bool had = FilmOpen || Drawn != null || Error != err; DropFilm(null, false);
            if (!_retriedDrop) { _retriedDrop = true; if (canRetry && Wanted != null) { EnsureAndSeek(host, null); Safe.Raise(Changed); return; } if (had) Safe.Raise(Changed); return; }
        }
        bool diff = Error != err || Drawn != null; (Error, Drawn) = (err, null);
        if (diff) Safe.Raise(Changed);
    }

    private bool Apply(PastFilmState state)
    {
        var before = (Drawn, _status, Error); (_status, _calculated) = (state.Status, state.Calculated);
        if (state.Position is long p && state.Entry is long e) { _entries[p] = e; (SeekedPos, SeekedEntry) = (p, e); }
        if (state.Status == "stopped") (Error, Drawn) = (state.Why ?? "The record stopped.", null);
        else { Drawn = state.Drawn; if (state.Drawn != null) Error = null; }
        return before != (Drawn, _status, Error);
    }

    private bool SeekStep(long target, IPastHost host, UserEvent? asked)
    {
        if (_searchFor != target || _hi >= _calculated) (_searchFor, _lo, _hi, _best) = (target, 0, _calculated - 1, -1);
        int probes = 0; bool changed = false;
        while (_lo <= _hi)
        {
            long mid = _lo + (_hi - _lo) / 2;
            if (!_entries.TryGetValue(mid, out long entry))
            {
                if (probes >= MaxProbesPerFrame) return changed;
                probes++; var (st, err) = host.FilmAt(HistoryViews.Source, (uint)mid);
                if (err != null || st == null) { HandleError(err ?? "Could not read that step.", host, false); return false; }
                changed |= Apply(st); if (st.Entry is not { } got) return changed; entry = got;
            }
            if (entry <= target) { _best = mid; _lo = mid + 1; } else _hi = mid - 1;
        }
        bool exact = _best >= 0 && _entries.TryGetValue(_best, out long found) && found == target;
        bool near = !exact && _calculated >= SampledPositions && _best >= 0 && _best + 1 < _calculated && _entries.ContainsKey(_best);
        if (exact || near)
        {
            if (SeekedPos != _best)
            {
                if (probes >= MaxProbesPerFrame) return changed;
                var (st, err) = host.FilmAt(HistoryViews.Source, (uint)_best);
                if (err != null || st == null) { HandleError(err ?? "Could not show that step.", host, false); return false; }
                changed |= Apply(st);
            }
            (_resolvedFor, _sampled, MissingEntry, Error) = (target, near, false, null); return true;
        }
        if (_dirtyFilm && _reopenedFor != target) { _reopenedFor = target; StartFilm(host, asked); return true; }
        (MissingEntry, _resolvedFor, _sampled, Drawn, SeekedPos, SeekedEntry) = (true, null, false, null, null, null); return true;
    }

    // Why the row that opens the record did not run, or null. The host accepts it and changes nothing, which is no refusal.
    public static string? NotOpened(SentCall sent) => SolveHistory.NotRun(sent);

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
