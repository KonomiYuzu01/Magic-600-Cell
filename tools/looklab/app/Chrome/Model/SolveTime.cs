using System;
using System.Globalization;
using System.Text.Json;

namespace Magic600.Chrome;

// K2: host-kept solve time (solve.time, session.timer.start/stop). Pure C# model, no Godot.
public interface ISolveTimeHost : ISolveReader
{
    SentCall Send(string row, string args, UserEvent? asked, string expect);
    void Say(string words, bool warns);
    void Unsay(Func<string, bool> match);
    bool StoppedByHand(string session) => false;
    /// <summary>Why it is not kept for the next opening, or null.</summary>
    string? KeepStoppedByHand(string session, bool stopped) => null;
}

public sealed class SolveTime
{
    public const string StartRow = "session.timer.start", StopRow = "session.timer.stop", ToggleRow = SessionTimer.ToggleRow;
    public const string Dash = "\u2014", UnknownHint = "Time is counted from now on";
    public const string WaitingHint = "goes on with your first act", StoppedHint = "Stopped by hand";
    public const string InterruptedNotice = "The time stopped at an interruption; up to 30 seconds may be missing.";
    public const double PollSeconds = 30;
    private static readonly UserEvent FirstActEvent = new("act", "first act");
    private readonly ISolveTimeHost host;
    private readonly TimeZoneInfo zone;
    private SolveMoment? present;
    private long? hostSeconds, shown, lastShown;
    private long drift;
    private double anchorAt, lastReadAt, lastNow;
    private bool hasReading, running, due, hasWork, older, mayMixed, interruptionTold, sending, stoppedByHand, autoStartPending, autoStartSent, inFlightAuto, left;
    private string? countedSince, lastRefusal;
    private ulong? inFlightJob;
    private (string Row, UserEvent Asked, string Opening)? pending;

    public SolveTime(ISolveTimeHost host, TimeZoneInfo? zone = null) => (this.host, this.zone) = (host, zone ?? TimeZoneInfo.Local);
    public event Action? Changed;
    public static bool Handles(string command) => command is StartRow or StopRow or ToggleRow;
    public bool Open => present != null;
    public bool Running => running;
    public bool StoppedByHand => stoppedByHand;
    public bool Waiting => Open && hasReading && !running && !stoppedByHand;
    public string Row => running ? StopRow : StartRow;
    public string? Hint => !hasReading ? null
        : hostSeconds == null ? UnknownHint
        : stoppedByHand ? (countedSince is { } stoppedDay ? $"Counted since {stoppedDay}; {StoppedHint}" : StoppedHint)
        : !running ? (countedSince is { } waitDay ? $"Counted since {waitDay}; {WaitingHint}" : WaitingHint)
        : countedSince is { } day ? "Counted since " + day : null;
    public string Tooltip => Hint is { } hint ? $"{hint}. {SessionTimer.Certifies}" : SessionTimer.Certifies;
    public string? Unavailable(string command, string? argument) => present == null ? SessionRows.NoSession : argument != null ? "nothing to do for " + argument : null;

    public void Clear()
    {
        ClearRefusal();
        (present, hostSeconds, shown, lastShown, drift, anchorAt, lastReadAt) = (null, null, null, null, 0, 0, 0);
        (hasReading, running, due, hasWork, older, mayMixed, interruptionTold, sending) = (false, false, false, false, false, false, false, false);
        (stoppedByHand, autoStartPending, autoStartSent, inFlightAuto, left) = (false, false, false, false, false);
        (countedSince, lastRefusal, inFlightJob, pending) = (null, null, null, null);
        Safe.Raise(Changed);
    }

    public void Close() => Clear();

    /// <param name="mix">The program's own mix of a new solve sent the command: it is no act of the solver's.</param>
    public void Take(CommandReceipt r, bool mix = false)
    {
        if (r.Moment is not { } m) { Clear(); return; }
        bool work = r.Moves.Length > 0 || r.Moves.Undo != null || m.State > 0;
        if (r.Opens || present == null || m.Opening != present.Opening || m.Session != present.Session)
        {
            Clear();
            (present, hasWork, due, stoppedByHand) = (m, work, true, host.StoppedByHand(m.Session));
            Safe.Raise(Changed);
            return;
        }
        present = m;
        hasWork |= work;
        if (inFlightJob is { } job && r.Job == job)
        {
            bool wasAuto = inFlightAuto;
            (inFlightJob, inFlightAuto) = (null, false);
            if (wasAuto) autoStartSent = false;
            if (r.Outcome == CommandOutcome.Refused && r.Message is { Length: > 0 } why) ShowRefusal(RowWords.Plain(why) ?? why);
            else if (r.Outcome == CommandOutcome.Committed && r.Row is StartRow or StopRow) SetStopped(!wasAuto && r.Row == StopRow);
            due = true;
        }
        bool switches = r.Source == "session" || r.Row is "session.reset" or "operation.execute" or "jumble.word.commit" or "file.log.import" or "session.undo" or "session.redo" or "session.rollback" or "session.undo.partial" || (r.Changed == HistoryChange.Mechanical && r.Way is HistoryWay.Undo or HistoryWay.Redo);
        bool acted = !mix && IsAct(r);
        if (acted && !running && !stoppedByHand && !autoStartSent && pending == null) autoStartPending = true;
        if (r.Source != "session" && (r.Outcome != CommandOutcome.Committed || (!switches && !acted && r.Row is not (StartRow or StopRow)))) return;
        if (switches)
        {
            (hostSeconds, shown, lastShown, drift, hasReading, running) = (null, null, null, 0, false, false);
            if (r.Row == "session.reset")
            {
                (older, countedSince, interruptionTold, hasWork, autoStartPending, autoStartSent) = (false, null, false, false, false, false);
                SetStopped(false);
            }
            mayMixed |= r.Row is "operation.execute" or "jumble.word.commit";
        }
        if (switches || r.Source == "session" || r.Row is StartRow or StopRow) due = true;
        Safe.Raise(Changed);
    }

    public void ScriptEdited()
    {
        if (present == null || running || stoppedByHand || autoStartSent || pending != null) return;
        autoStartPending = true;
        Safe.Raise(Changed);
    }

    /// <summary>The session's exit goes out, which stops the clock in the host.</summary>
    public void Exits() => left |= running;

    /// <summary>The solver stays after all: a clock that the exit stopped goes on. One that stood before stands on.</summary>
    public void Stays()
    {
        if (!left) return;
        left = false;
        if (present == null || stoppedByHand) return;
        // The host is asked first: an exit that it refused has stopped nothing.
        (due, autoStartPending) = (true, true);
        Safe.Raise(Changed);
    }

    private static bool IsAct(CommandReceipt r) =>
        r.Outcome == CommandOutcome.Committed && r.Source != "session" && !r.Opens
        && r.Row is not ("session.reset" or "file.log.import" or StartRow or StopRow)
        && (r.Changed is HistoryChange.Mechanical or HistoryChange.Desk
            || r.Row is "twist.apply" or "jumble.twist.menu" or "operation.execute" or "jumble.word.commit" or "session.undo" or "session.redo" or "session.rollback" or "session.undo.partial");

    /// <param name="busy">Why the session does nothing now, or null: a press that waits for it would come at a moment that the solver
    /// did not choose, so it is refused.</param>
    public void Step(double now, bool waits, string? busy = null)
    {
        now = Clock(now);
        if (busy != null && pending != null) { pending = null; ShowRefusal(busy); }
        if (present is not { } at || waits || sending || inFlightJob != null) return;
        if (due || (hasReading && running && now - lastReadAt >= PollSeconds)) { ReadNow(at, now); if (present != at || due) return; }
        if (pending is { } queued)
        {
            pending = null;
            if (queued.Opening != at.Opening) return;
            SendPress(queued.Row, queued.Asked, at);
            if (due && !sending && inFlightJob == null && present is { } after) ReadNow(after, now);
            return;
        }
        if (!autoStartPending || running || stoppedByHand || autoStartSent || busy != null) return;
        autoStartPending = false;
        autoStartSent = true;
        SendPress(StartRow, FirstActEvent, at, auto: true);
        if (due && !sending && inFlightJob == null && present is { } started) ReadNow(started, now);
    }

    public void Press(string row, UserEvent? asked, double now, bool waits = false)
    {
        Clock(now);
        if (present is not { } at) { ShowRefusal(SessionRows.NoSession); return; }
        if (asked == null) { ShowRefusal(SessionGate.SolverOnly); return; }
        autoStartPending = false;
        if (sending || inFlightJob != null || due || waits) { pending = (row, asked, at.Opening); return; }
        SendPress(row, asked, at);
    }

    public string Text(double now) => Seconds(now) is { } s ? SessionTimer.Text(s) : Dash;

    /// <summary>The whole seconds that are shown, or null: not known.</summary>
    public long? Seconds(double now)
    {
        double t = Clock(now);
        if (hostSeconds is not { } s) return null;
        if (!running) return lastShown = s;
        double dt = Math.Min(PollSeconds, Math.Max(0, t - anchorAt));
        long elapsed = (long)Math.Floor(dt);
        return lastShown = drift < 0 ? Math.Min(s + elapsed, (shown ?? s) + (long)Math.Floor(2 * dt)) : s + Math.Max(drift, elapsed);
    }

    private void ReadNow(SolveMoment at, double now)
    {
        (due, lastReadAt) = (false, now);
        if (host.Read(SolveRequests.Time, at) is not SolveTold<SolveTimeReading> told || present != at || due) return;
        SolveTimeReading r = told.Value;
        bool wasRunning = running; long? prevShown = lastShown;
        if (r.Seconds is not { } s) { older |= hasWork; countedSince = null; (hostSeconds, running, shown, lastShown, drift) = (null, false, null, null, 0); }
        else
        {
            if (mayMixed && !r.Running && s == 0) (older, countedSince) = (false, null);
            if (r.Since != null && ((older && countedSince == null) || !r.Running)) countedSince = Day(r.Since, zone);
            long clamped = wasRunning && r.Running && prevShown is { } prev ? Math.Clamp(s, prev - 1, prev + 1) : s;
            (hostSeconds, running, anchorAt, shown, lastShown, drift) = (s, r.Running, now, clamped, clamped, clamped - s);
        }
        (mayMixed, hasReading) = (false, true);
        if (running) { (autoStartPending, autoStartSent) = (false, false); if (stoppedByHand) SetStopped(false); }
        if (r.Notice is { Length: > 0 } notice) { if (!interruptionTold) { interruptionTold = true; host.Say(notice, true); } }
        else if (r.Interrupted) { if (!interruptionTold) { interruptionTold = true; host.Say(InterruptedNotice, true); } }
        else interruptionTold = false;
        if (running != wasRunning) ClearRefusal();
        Safe.Raise(Changed);
    }

    private void SendPress(string row, UserEvent asked, SolveMoment at, bool auto = false)
    {
        string target = row == ToggleRow ? Row : row;
        // The clock stands and waits for the first act, so the host has nothing to stop: the solver says that it goes on standing.
        if (!auto && target == StopRow && Waiting) { ClearRefusal(); SetStopped(true); Safe.Raise(Changed); return; }
        sending = true;
        SentCall sent;
        try { sent = host.Send(target, "{}", asked, Expect.Opening(at.Opening)); }
        finally { sending = false; }
        if (sent.State == SentState.NotSent) { if (auto) autoStartSent = false; ShowRefusal(RowWords.Plain(sent.Why) ?? sent.Why ?? SessionFeed.OutcomeUnknown); return; }
        if (sent.State == SentState.Running) { (inFlightJob, inFlightAuto) = (sent.Job, auto); return; }
        if (auto) autoStartSent = false;
        if (Answer(sent.Answer, "message") is { Length: > 0 } message)
        {
            ShowRefusal(message);
            if ((target == StartRow && !running) || (target == StopRow && running)) due = true;
        }
        else if (sent.Receipt is { Outcome: CommandOutcome.Refused, Message: { Length: > 0 } why }) ShowRefusal(RowWords.Plain(why) ?? why);
        else if (sent.Receipt is { Outcome: CommandOutcome.Unknown }) { ShowRefusal(SessionFeed.OutcomeUnknown); due = true; }
        else if (sent.Receipt is { Outcome: CommandOutcome.Committed } || Answer(sent.Answer, "changed") == "true") { if (!auto) SetStopped(target == StopRow); ClearRefusal(); due = true; }
    }

    private void SetStopped(bool stopped)
    {
        stoppedByHand = stopped;
        if (present is { } at && host.KeepStoppedByHand(at.Session, stopped) is { } why) host.Say(why, true);
    }

    private double Clock(double now) => lastNow = Math.Max(lastNow, now);
    private void ShowRefusal(string words) { lastRefusal = words; host.Say(words, true); }
    private void ClearRefusal() { if (lastRefusal is { } stale) { lastRefusal = null; host.Unsay(line => line == stale); } }
    private static string? Day(string utc, TimeZoneInfo zone) => DateTime.TryParse(utc, CultureInfo.InvariantCulture, DateTimeStyles.AdjustToUniversal | DateTimeStyles.AssumeUniversal, out DateTime at) ? TimeZoneInfo.ConvertTimeFromUtc(at, zone).ToString("yyyy-MM-dd", CultureInfo.InvariantCulture) : null;
    private static string? Answer(string? json, string field) => json == null ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument doc = J.Parse(json);
        return !doc.RootElement.TryGetProperty(field, out JsonElement v) ? null : v.ValueKind == JsonValueKind.String ? v.GetString() : v.ValueKind == JsonValueKind.True ? "true" : null;
    });
}
