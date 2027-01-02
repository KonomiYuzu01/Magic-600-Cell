using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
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
    // The same, for a caller that does nothing where it failed: why it did, or null.
    string? Prepare() { SettleKeys(); return null; }
    // The command that the answer of the last call named, or null: its receipt has the same.
    string? Command => null;
    // What the last call of InvokeOn answered, as JSON text, or null: whoever knows the row reads it.
    string? Answer => null;
    // Whether the last call was refused because an act that takes long has the session: it did nothing, and may go again.
    bool Busy => false;
    // Whether the row of the last call takes long and runs on beside the frame: its receipt comes when it ends, as a job's does.
    bool Runs => false;
    // m6h_invoke. Job: the job of a command that runs on, else 0.
    (bool Taken, ulong Job, string? Why) Invoke(string row, string args);
    // m6h_invoke_on: the same against what the window showed (Expect). Where the session shows something else by now nothing
    // was done, and the reason is SessionGate.Changed.
    (bool Taken, ulong Job, string? Why) InvokeOn(string row, string args, string expect) => Invoke(row, args);
    // m6h_job_cancel. Ended: the job is live no more. Why: the reason of a refusal.
    (bool Taken, bool Ended, string? Why) Cancel(SessionJob job);
    // Takes the receipts and the jobs into the feed.
    void Read();
    // m6h_recover: why it failed, or null.
    string? Recover();
}

public enum SentState { NotSent, Running, Ended }

// What a send learned: not sent, and why; running, with its job or as an act that takes long, whose receipt comes when it ends; or ended, and then its
// receipt, which the feed has taken, says how: Receipt, where the call's answer named its command, else the feed's last. An
// ended call without its receipt is one whose outcome nobody knows.
public sealed record SentCall(SentState State, ulong? Job = null, string? Why = null)
{
    public CommandReceipt? Receipt { get; init; }
    // The host's answer to a call that says what the solver saw, as JSON text, or null.
    public string? Answer { get; init; }
    // Not sent because a long act has the session (ISessionHost.Busy).
    public bool Busy { get; init; }
}

// An unsaved document as an exit names it: its id, and the numbers of its opening and of its text.
public readonly record struct UnsavedMark(string Document, long Number, long Edit)
{
    public static UnsavedMark Of(HeldDocument shown) => new(shown.Id, shown.Number, shown.Edit);
}

// K2 P3: what the window showed when the solver acted, as a call carries it (services.rs, expectation). The host compares it
// under the admission in which it acts, so nothing is read anew to make a call fit. This is the one writer of its forms.
public static class Expect
{
    // Of a row that concerns no document: the opening of the session. Replace, here and below: the solver said that the file
    // which is there goes. Only a Save As and an export may say it.
    public static string Opening(string opening, bool replace = false) =>
        replace ? JsonSerializer.Serialize(new { opening, replace }) : JsonSerializer.Serialize(new { opening });

    // K2 P5: of filter.save, where the solver said that a saved filter goes: that one, as the host named it.
    public static string Replacing(string opening, string existing) => "{\"opening\":" + JsonSerializer.Serialize(opening) + ",\"replace\":" + existing + "}";

    // Of an edit and of a document's row. The live session's log has no text of its own.
    public static string Document(HeldDocument shown, bool replace = false)
    {
        bool own = shown.Kind == DocumentKind.Session; string opening = shown.Opening;
        var document = new { document = shown.Id, number = own ? (long?)null : shown.Number, edit = own ? (long?)null : shown.Edit, sha256 = own ? null : shown.Digest, file = shown.File };
        return replace ? JsonSerializer.Serialize(new { opening, document, replace }) : JsonSerializer.Serialize(new { opening, document });
    }

    // Of an exit: exactly the documents whose text is in no file, in the order of their ids' bytes.
    public static string Unsaved(string opening, IEnumerable<UnsavedMark> shown) => JsonSerializer.Serialize(new
    {
        opening,
        unsaved = shown.OrderBy(one => Convert.ToHexString(Encoding.UTF8.GetBytes(one.Document)), StringComparer.Ordinal).Select(one => new { document = one.Document, number = one.Number, edit = one.Edit }),
    });
}

public sealed class SessionGate
{
    public const string Changed = "the session changed meanwhile";
    public const string SolverOnly = "it runs only on the solver's key or click", NotConfirmed = "it needs a second key or click to confirm";
    private readonly CommandRegistry registry;
    private readonly SessionFeed feed;
    private readonly ISessionHost host;

    public SessionGate(CommandRegistry registry, SessionFeed feed, ISessionHost host)
    {
        this.registry = registry; this.feed = feed; this.host = host;
        feed.Jobs.Stopping += Stop;
    }

    /// <summary>Why a row that would leave the field's text behind (<see cref="Takes"/>) waits for the solver, or null. The field
    /// may have a text that the session refused.</summary>
    public Func<string?>? Guard { get; set; }

    /// <summary>What the window still has to write in the open session: it goes before any other row, since a row may leave that session.</summary>
    public Action? First { get; set; }
    private bool first;

    /// <summary>Whether a row reads the text that the solver types, or leaves the state that it was typed in: a macro's, and the
    /// ways back in the history, which may open another session.</summary>
    public static bool Takes(string row) => row is SessionRows.Undo or SessionRows.Redo or SessionRows.DeskUndo or SessionRows.DeskRedo or "session.rollback" or SolveHistory.PartialRow or SolveTree.SelectRow or SolveTree.OpenRow or SolveHistory.ReturnRow || row.StartsWith("tool.", StringComparison.Ordinal);

    /// <summary>The sends so far, taken or not. A call that came here is echoed from its receipt and by nothing else, so one
    /// that still runs has no echo yet.</summary>
    public long Calls { get; private set; }
    // Hears of an undo or a rollback that the host did not take, with its arguments and the host's own words.
    public Action<string, string, string>? Refuses { get; init; }

    // The calls that went to the session so far: the gate's, and those the preview sends itself, by their receipts. A call
    // that raises it is echoed from its receipt and not by the window.
    public long Sent => feed.Invoked + Calls;

    /// <summary>
    /// Sends a row once. A row that changes the session (<see cref="Changes"/>) goes only with the solver's action behind it:
    /// the program sends none by itself. A confirmation goes only with the solver's second action (<see
    /// cref="UserEvent.Confirms"/>). It is for the session that the window shows.
    /// </summary>
    public SentCall Send(string row, string args, UserEvent? asked) => Send(row, args, asked, Shown());

    // The opening that the window shows, or null before its first receipt.
    private string? Shown() => feed.Last is { Opening.Length: > 0 } last ? Expect.Opening(last.Opening) : null;

    /// <summary>The same for a row that concerns a document, and for the exit: <paramref name="expect"/> is what the solver
    /// saw.</summary>
    public SentCall Send(string row, string args, UserEvent? asked, string? expect)
    {
        Calls++;
        if ((!host.Open ? SessionRows.NoSession : asked == null && Changes(row) ? SolverOnly : Confirms(args) && asked is not { Confirms: true } ? NotConfirmed : null) is { } refused)
            return new SentCall(SentState.NotSent, Why: refused);
        if (Takes(row) && Guard?.Invoke() is { } held) return new SentCall(SentState.NotSent, Why: held);
        if (!first && First is { } writes) { first = true; try { writes(); } finally { first = false; } }
        var seen = new List<CommandReceipt>();
        void Collect(CommandReceipt receipt) => seen.Add(receipt);
        feed.Received += Collect;
        (bool taken, ulong job, string? why) sent;
        string? command = null, answer = null;
        bool busy;
        try
        {
            sent = expect == null ? host.Invoke(row, args) : host.InvokeOn(row, args, expect);
            busy = host.Busy;
            (command, answer) = (sent.taken ? host.Command : null, expect == null ? null : host.Answer);
            host.Read();
        }
        finally { feed.Received -= Collect; }
        CommandReceipt? own = null;
        bool ended = false, over = false, runs = host.Runs;
        // The call's own receipt has its command, whether read during invoke or in host.Read. A session that opens meanwhile gives the names and the numbers again.
        foreach (CommandReceipt receipt in seen)
        {
            over |= receipt.Opens;
            if (over || command != null && receipt.Command != command) continue;
            if (command != null) own = receipt;
            ended |= receipt.Job == sent.job;
        }
        if (own == null && !over && command != null && feed.Last?.Command == command) { own = feed.Last; ended |= own.Job == sent.job; }
        // An undo over the start of the solve would leave it, which the solver is asked about (P3.9): whoever sent the row, it is one question.
        if (!sent.taken && !busy && sent.why is { } not && row is SessionRows.Undo or "session.rollback") Refuses?.Invoke(row, args, not);
        return (!sent.taken ? new SentCall(SentState.NotSent, Why: sent.why) { Busy = busy } : runs ? new SentCall(SentState.Running) : sent.job != 0 && !ended ? new SentCall(SentState.Running, sent.job)
            : new SentCall(SentState.Ended, sent.job != 0 ? sent.job : null) { Receipt = own }) with { Answer = answer };
    }

    /// <summary>Whether a row writes to the session: the commits, the history's rows among them, the rows of the workspace,
    /// a release of protection among them, and app.exit. A row that the command table does not have is held to be one.</summary>
    public bool Changes(string row) => row == "app.exit" || !registry.Commands.TryGetValue(row, out ChromeCommand? command) || command.Kind is "commit" or "workspace";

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
        // A key on its way may open another session. The row is for the one that the solver saw.
        ulong opening = host.Opening; string? shown = Shown(), unread = host.Prepare();
        if (host.Opening != opening) return SessionRows.OtherSession;
        if (unavailable(row, argument) is { } reason) return reason;
        // The stop of a job and the recovery need no newest receipt.
        if (row is not (SessionRows.Stop or SessionRows.Reconnect) && unread != null) return unread;
        // The words on the button named one step. The newest one is another where a twist was on its way, or an undo just ran.
        if (asked?.Step is { } named && NextSteps.Target(row == SessionRows.Undo ? feed.Last?.Moves.Undo : feed.Last?.Moves.Redo) != named) return Presses.Moved;
        switch (row)
        {
            case SessionRows.Stop: feed.Jobs.Stop(feed.Jobs.Named(argument)!); return null;
            case SessionRows.Reconnect: return host.Recover();
            default: return Send(row, feed.Args(row)!, asked, shown).Why;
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
