using System;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 wiring package P1: the one way of a row to the session. The window's rows, the packages' and the stop of a job pass
// here, whatever raised them; a twist, an undo or a redo by the host's own chord goes to the host's key queue instead. The
// host is behind an interface, so the rules are tested without one.

// What the gate asks of the host. Taken is false when the call itself failed, with its reason.
public interface ISessionHost
{
    bool Open { get; }
    // K2 P2: the engine revision that the open session was opened at: another one is another opening.
    ulong Opening => 0;
    // Answers the keys on their way, so that the newest receipt is of the state the next command meets.
    void SettleKeys();
    // m6h_invoke. Job: the job of a command that runs on, else 0.
    (bool Taken, ulong Job, string? Why) Invoke(string row, string args);
    // m6h_job_cancel. Ended: the job is live no more. Why: the reason of a refusal.
    (bool Taken, bool Ended, string? Why) Cancel(SessionJob job);
    // Takes the receipts and the jobs into the feed.
    void Read();
    // m6h_recover: why it failed, or null.
    string? Recover();
}

public enum SentState { NotSent, Running, Ended }

// What a send learned: not sent, and why; running, with its job, whose receipt comes when it ends; or ended, and then its
// receipt, which the feed has taken, says how.
public sealed record SentCall(SentState State, ulong? Job = null, string? Why = null);

public sealed class SessionGate
{
    public const string SolverOnly = "it runs only on the solver's key or click", NotConfirmed = "it needs a second key or click to confirm";
    private readonly CommandRegistry registry;
    private readonly SessionFeed feed;
    private readonly ISessionHost host;

    public SessionGate(CommandRegistry registry, SessionFeed feed, ISessionHost host)
    {
        this.registry = registry; this.feed = feed; this.host = host;
        feed.Jobs.Stopping += Stop;
    }

    /// <summary>The sends so far, taken or not. A call that came here is echoed from its receipt and by nothing else, so one
    /// that still runs has no echo yet.</summary>
    public long Calls { get; private set; }

    // The calls that went to the session so far: the gate's, and those the preview sends itself, by their receipts. A call
    // that raises it is echoed from its receipt and not by the window.
    public long Sent => feed.Invoked + Calls;

    /// <summary>
    /// Sends a row once. A row that changes the session (<see cref="Changes"/>) goes only with the solver's action behind it:
    /// the program sends none by itself. A confirmation is the solver's second action; no control asks for one yet, so
    /// none is sent.
    /// </summary>
    public SentCall Send(string row, string args, UserEvent? asked)
    {
        Calls++;
        if ((!host.Open ? SessionRows.NoSession : asked == null && Changes(row) ? SolverOnly : Confirms(args) ? NotConfirmed : null) is { } refused)
            return new SentCall(SentState.NotSent, Why: refused);
        (bool taken, ulong job, string? why) = host.Invoke(row, args);
        bool ended = false;
        void Follow(CommandReceipt receipt) => ended |= receipt.Job == job;
        feed.Received += Follow;
        try { host.Read(); }
        finally { feed.Received -= Follow; }
        return !taken ? new SentCall(SentState.NotSent, Why: why) : job != 0 && !ended ? new SentCall(SentState.Running, job) : new SentCall(SentState.Ended);
    }

    /// <summary>Whether a row writes to the session: the commits, the history's rows among them, and the rows of the workspace,
    /// a release of protection among them. A row that the command table does not have is held to be one.</summary>
    public bool Changes(string row) => !registry.Commands.TryGetValue(row, out ChromeCommand? command) || command.Kind is "commit" or "workspace";

    private static bool Confirms(string args)
    {
        if (string.IsNullOrWhiteSpace(args)) return false;
        using JsonDocument document = J.Parse(args);
        return document.RootElement.ValueKind == JsonValueKind.Object
            && document.RootElement.EnumerateObject().Any(field => field.Name == "confirm" && field.Value.ValueKind is not (JsonValueKind.False or JsonValueKind.Null));
    }

    /// <summary>Runs one of the session's own rows (SessionRows) for a control or a key that the window answers: the keys on their
    /// way first, so that the row meets the state it names. The answer is why it did not run, or null.</summary>
    public string? Run(string row, string? argument, UserEvent? asked, Func<string, string?, string?> unavailable)
    {
        ulong opening = host.Opening;
        host.SettleKeys();
        // K2 P2: one of those keys may have opened another session, and the row was asked for in the one before it.
        if (host.Opening != opening) return SessionRows.OtherSession;
        if (unavailable(row, argument) is { } reason) return reason;
        switch (row)
        {
            case SessionRows.Stop: feed.Jobs.Stop(feed.Jobs.Named(argument)!); return null;
            case SessionRows.Reconnect: return host.Recover();
            default: return Send(row, feed.Args(row)!, asked).Why;
        }
    }

    // The solver asked for a job's stop. Its task is stopping from here on, and only the host's word ends it: a stop that
    // the host did not take puts the task back to running and says why; one it took and has not carried out yet waits.
    private void Stop(SessionJob job)
    {
        (bool taken, bool ended, string? why) = host.Cancel(job);
        if (taken && ended) feed.Jobs.Confirmed(job);
        host.Read();
        if ((!taken || why != null) && feed.Jobs.GoesOn(job)) feed.Refused(SessionRows.Stop, why);
    }
}
