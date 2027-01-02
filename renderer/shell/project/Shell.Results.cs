using System;
using System.Text.Json;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2's package P1, the shell's half of the results: it reads the host's receipts and jobs into the chrome's
/// <see cref="SessionFeed"/>, sends the rows of the session, recovers a picture and calls the packages' adapters. What the
/// window shows of a command follows from the receipt, whatever sent it: a key, a control, the console or a job.
/// </summary>
public partial class Shell : ISessionHost
{
    // m6h_jobs waits for the keys on their way, so it is asked only when none is, and seldom while no job runs.
    private const double JobsBusy = .25, JobsIdle = 1;
    private double _jobsNext;
    private long _jobsRead;
    private readonly RecoveryLimit _recovery = new();
    private (bool Global, bool Local)? _viewsTold;
    /// <summary>What the solver is told once the frame stands, when the lifecycle's session did not open.</summary>
    private string? _startWords;
    private bool _attached;
    private readonly SolvePicture _picture = new();
    // The command that the last call of a row answered with.
    private string? _command;

    private static double Seconds() => Time.GetTicksMsec() / 1000.0;

    /// <summary>Whether a session is open.</summary>
    internal bool SessionOpen => _session;
    /// <summary>Whether a posted key waits for its answer: the newest receipt is then older than the state a next command
    /// meets.</summary>
    internal bool KeysWaiting => _posted.Count > 0;
    /// <summary>K2 P2: whether the last frame drew the open solve, and not the one that was open before it. A run of the
    /// environment's session has one session from its start to its end.</summary>
    private bool Drawn => _session && (!ShellAdapters.Lifecycle.Durable || _picture.Of(_openRevision));
    /// <summary>K2 P2: whether an event of the pointer is on the open solve's picture. A key goes to the solve, not to its
    /// picture.</summary>
    private bool OfOpenSolve(InputEvent input) => !ShellAdapters.Lifecycle.Durable || input switch
    {
        InputEventMouseButton button => _picture.Takes((long)button.ButtonIndex, button.Pressed, _openRevision),
        InputEventMouse => _picture.Of(_openRevision),
        _ => true,
    };
    /// <summary>The one way of a row to the session, once the frame stands.</summary>
    internal SessionGate? Gate { get; private set; }

    /// <summary>The frame stands: the receipts so far are read, and each package's adapter gets its seat.</summary>
    private void AttachResults(ShellChrome chrome)
    {
        Gate = new SessionGate(chrome.Registry, chrome.Feed, this) { First = ShellAdapters.Overlay.Session.KeepArrangement, Refuses = (row, args, why) => ShellAdapters.Lifecycle.Leaves(why, row, args) };
        // K2 P3: a text that the session refused is not left behind, and the documents' rows go through this gate.
        ShellAdapters.Services.Follows(Gate, Losses);
        chrome.Feed.Jobs.ViewEnd = ViewEnded;
        TakeReceipts();
        if (_startWords is { } words)
        {
            _startWords = null;
            chrome.Frame.Say(RowWords.Plain(words)!, true);
        }
        var seat = new AdapterSeat(chrome.Frame, chrome.Registry, chrome.Feed, _hostLibrary, _host, chrome.Why,
            chrome.RunAsked, Gate.Send, Switched);
        seat = seat with { Prepare = ((ISessionHost)this).Prepare, SendOn = Gate.Send, Panes = PiecePanes, Waits = () => KeysWaiting, Busy = () => Busy, ActLine = () => _actLine, Follow = FollowSolve };
        seat = seat with { Pressed = () => _received, AsPress = AsPress };
        if (_evidence is { } record) seat = seat with { Evidence = record.Evidence };
        _attached = true;
        // P5: a lock that is dropped on a view asks which piece is there.
        ShellAdapters.Piece.At = point => SurfacePoint(point) is { } at ? (at.X, at.Y, ViewAt(point)) : null;
        ShellAdapters.Each(adapter => adapter.Attach(seat));
        ListenEvidence();
    }

    /// <summary>K2 P2: the shell's one switch point. An undo of session.new, by a key, leaves the open solve in the host alone:
    /// this asks the host's receipts which one it has installed, and where that is another one the whole change is made before
    /// it returns true (<see cref="ILifecycleAdapter.Follows"/>, <see cref="Switched"/>). It runs first in every frame and for
    /// every input, and directly after each call that ends the keys on their way. It waits for no key and ends none.</summary>
    internal bool FollowSolve()
    {
        // The window has no solve because this one did not read: it is asked for again, whether a session is open here or not.
        if (ShellAdapters.Lifecycle.Unread is not null)
        {
            return ShellAdapters.Lifecycle.Follows(null);
        }
        if (!_session || !ShellAdapters.Lifecycle.Durable || _hostLibrary is not { } library || _chrome?.Feed is not { } feed)
        {
            return false;
        }
        return library.Receipts(_host, feed.Latest, out var latest) == HostLibrary.Ok && latest != feed.Latest
            && ShellAdapters.Lifecycle.Follows(library.Answer(_host));
    }

    /// <summary>Reads the receipts the chrome has not seen. Where the newest one's picture is follows from the frames: one that
    /// shows its revision and was presented (<see cref="Confirmed"/>), or none at all (<see cref="FollowRecovery"/>). The answer
    /// is why the host did not give them, or null.</summary>
    internal string? TakeReceipts()
    {
        if (!_session || _hostLibrary is not { } library || _chrome?.Feed is not { } feed)
        {
            return null;
        }
        if (library.Receipts(_host, feed.Latest, out var latest) != HostLibrary.Ok)
        {
            var why = library.LastError(_host);
            GD.PushWarning($"m6h_receipts: {why}");
            return why;
        }
        if (latest == feed.Latest)
        {
            return null;
        }
        var answer = library.Answer(_host);
        // K2 P2: the change to another solve reads these itself, so none of them is taken for the solve that was left. Those of
        // a solve that the window could not read stay with the host, its opening too, until the window has it.
        if (ShellAdapters.Lifecycle.Follows(answer) || ShellAdapters.Lifecycle.Unread is not null)
        {
            return null;
        }
        foreach (var receipt in feed.Take(answer))
        {
            // The first frame of a new state draws with its slice and status bytes, whatever sent the command (LF1).
            if (receipt.Moved && receipt.Outcome == CommandOutcome.Committed && receipt.Source != "session")
            {
                D02.ShellStyle.Committed(receipt.EngineRevision);
            }
        }
        return null;
    }

    private void FollowJobs(HostLibrary library)
    {
        // A job of the research needs no open session.
        if (KeysWaiting || _chrome is null || Seconds() < _jobsNext)
        {
            return;
        }
        ReadJobs(library);
    }

    private void ReadJobs(HostLibrary library)
    {
        if (_chrome?.Feed.Jobs is not { } jobs)
        {
            return;
        }
        if (library.Jobs(_host) == HostLibrary.Ok)
        {
            // The list first, then the receipts: a job that is not in the list any more has its receipt by then. A list that
            // a receipt's listener has read meanwhile is the newer one.
            var answer = library.Answer(_host);
            var read = ++_jobsRead;
            TakeReceipts();
            if (read == _jobsRead)
            {
                jobs.Take(answer);
            }
        }
        else
        {
            GD.PushWarning($"m6h_jobs: {library.LastError(_host)}");
        }
        _jobsNext = Seconds() + (jobs.Live.Count > 0 ? JobsBusy : JobsIdle);
    }

    /// <summary>How a view job that is over ended, by the host's record of its ticket.</summary>
    private TaskState? ViewEnded(ulong ticket) =>
        _hostLibrary is { } library && library.GetViewResult(_host, ticket, out var record) == HostLibrary.Ok
            ? SessionJobs.OfView(record.Status, record.Status == HostLibrary.ViewStatusRefused ? library.LastError(_host) : null) : null;

    // What the gate asks of the host (SessionGate has the rules).
    bool ISessionHost.Open => _session && _hostLibrary is not null;
    ulong ISessionHost.Opening => _openRevision;

    (bool Taken, ulong Job, string? Why) ISessionHost.Invoke(string row, string args)
    {
        var library = _hostLibrary!;
        _runs = _kept = false;
        // K2 P2: the host ends the keys on their way before it takes the row, so they end here first: after one that opened
        // another solve, the row is not that one's.
        var opened = _openRevision;
        var settles = Magic600.Chrome.Laps.In("the keys before it");
        ((ISessionHost)this).SettleKeys();
        settles.Dispose();
        if (_openRevision != opened)
        {
            return (false, 0, SessionRows.OtherSession);
        }
        var writes = Magic600.Chrome.Laps.In("the session's row");
        var taken = library.Invoke(_host, row, args, out var job) == HostLibrary.Ok;
        writes.Dispose();
        if (_chrome?.Registry.Commands.TryGetValue(row, out var command) == true && command.Kind == "commit") _own.Wrote();
        _command = taken ? CommandReceipt.CommandOf(library.Answer(_host)) : null;
        var why = taken ? null : Told(library.LastError(_host));
        FollowSolve();
        return (taken, taken ? job : 0, why);
    }

    string? ISessionHost.Command => _command;

    void ISessionHost.Read()
    {
        TakeReceipts();
        if (!_runs && _hostLibrary is { } library && _host != IntPtr.Zero)
        {
            ReadJobs(library);
        }
    }

    string? ISessionHost.Recover() => Reconnect();

    void ISessionHost.SettleKeys() => SettlePosted();

    // Before a row of the solver's: the keys that they pressed before it, those that wait behind a running turn among them.
    string? ISessionHost.Prepare()
    {
        WaitingFirst();
        return SettlePosted();
    }

    // The keys that the host has. What waits behind a running turn stays there: a question of the window's own ends no motion.
    private string? SettlePosted()
    {
        if (_host == IntPtr.Zero || _hostLibrary is not { } library)
        {
            return SessionRows.NoSession;
        }
        if (KeysWaiting)
        {
            var drained = library.KeyDrain(_host) == HostLibrary.Ok;
            var why = drained ? null : Told(library.LastError(_host));
            if (!drained && _act is null)
            {
                GD.PushWarning($"m6h_key_drain: {why}");
            }
            PollKeys(library);
            // A key without its answer may still open another session.
            if (!drained || KeysWaiting)
            {
                TakeReceipts();
                return why ?? library.LastError(_host);
            }
        }
        FollowSolve();
        PollKeys(library);
        return TakeReceipts();
    }

    (bool Taken, bool Ended, string? Why) ISessionHost.Cancel(SessionJob job)
    {
        if (_host == IntPtr.Zero || _hostLibrary is not { } library)
        {
            return (false, false, SessionRows.NoSession);
        }
        var owner = job.Owner switch { "view" => HostLibrary.JobView, "research" => HostLibrary.JobResearch, "opening" => HostLibrary.JobOpening, "import" => HostLibrary.JobImport, _ => HostLibrary.JobSession };
        var taken = library.CancelJob(_host, owner, job.Job, out var ended) == HostLibrary.Ok;
        var told = taken ? library.Answer(_host) : library.LastError(_host);
        FollowSolve();
        if (!taken)
        {
            return (false, false, told);
        }
        using var answer = JsonDocument.Parse(told);
        var why = ended || !answer.RootElement.TryGetProperty("message", out var message) || message.ValueKind != JsonValueKind.String ? null : message.GetString();
        return (true, ended, why);
    }

    /// <summary>The core confirmed that this frame was presented. The tries of the recovery count again only once the picture is
    /// current: a picture that fails each time lets frames of the older state through between two tries.</summary>
    private void Confirmed(ulong sequence)
    {
        _chrome?.Feed.Presented(sequence);
        repairPreview?.Seen(sequence);
        if (_chrome is null || _chrome.Feed.Picture == PictureState.Current)
        {
            _recovery.Drawn();
        }
    }

    /// <summary>
    /// No frame was drawn: a picture could not be made, or the device is gone. The last confirmed picture stays, the
    /// commands stay as they ended, and the recovery takes the session's head without sending any again. Each try uses up an
    /// engine revision, so there are few; then the recovery row asks for one (<see cref="Reconnect"/>).
    /// </summary>
    private void FollowRecovery(HostLibrary library)
    {
        TakeReceipts();
        _chrome?.Feed.Lost();
        // A window without the frame has no recovery row: there the tries go on at the longest wait.
        if (!_recovery.Try(Seconds(), _chrome is null))
        {
            return;
        }
        var reason = library.LastError(_host);
        if (Reconnect() is { } why)
        {
            GD.PushWarning($"frame: {reason}; m6h_recover: {why}");
        }
        else
        {
            GD.PushWarning($"frame: {reason}");
        }
        if (_recovery.Spent && _chrome is { } chrome)
        {
            chrome.Frame.Say(chrome.Feed.RecoveryWords, true);
        }
    }

    /// <summary>The recovery row (app.reconnect): one m6h_recover. The answer is why it failed, or null.</summary>
    internal string? Reconnect()
    {
        if (_host == IntPtr.Zero || _hostLibrary is not { } library)
        {
            return SessionRows.NoSession;
        }
        if (library.Recover(_host) != HostLibrary.Ok)
        {
            return library.LastError(_host);
        }
        if (_surface is { } surface)
        {
            _log?.SwapChain(surface.SwapChain());
        }
        TakeReceipts();
        return null;
    }

    /// <summary>The host runs another session, or none (0). The keys and the state held for the earlier one are forgotten;
    /// the new one's opening receipt starts its history, and with none the feed keeps nothing of the earlier one.</summary>
    private void Switched(ulong revision)
    {
        // K2 P4-05: the preview goes with its solve. ShellPreview.CancelRow would drop one of the solve that is open now.
        repairPreview?.Forget();
        // K2 P2: a press, a drag and a menu that began in the earlier solve end with it.
        _gripPress = null;
        _viewDrag.Release();
        if (IsInsideTree() && GetViewport().GuiIsDragging())
        {
            GetViewport().GuiCancelDrag();
        }
        if (_chrome?.Frame.OpenOverlay is ContextMenuOverlay menu)
        {
            menu.Close();
        }
        // K2 C2: what the solver's customisations have of the retired session goes before any receipt is read.
        ShellAdapters.Overlay.Session.Forget();
        // K2 P5: the filter's picture and numbers go too, before the next solve's first frame.
        ShellAdapters.Filters.Forget();
        // K2: no button stands beside a piece of the retired solve.
        ShellAdapters.Piece.Forget();
        // The retired session's last receipts, the ends of its jobs among them.
        TakeReceipts();
        _posted.Clear();
        _group.Forget();
        var unsent = D02.ShellMotion.Forget();
        _editor?.Forget();
        _openRevision = revision;
        _session = revision != 0;
        _boundRevision = null;
        if (!_session)
        {
            _chrome?.Feed.End();
        }
        ((ISessionHost)this).Read();
        if (_session)
        {
            D02.ShellStyle.Committed(revision);
        }
        // The keys that waited were pressed in the earlier solve, and none of them reaches this one.
        GivenBack(unsent, SessionRows.OtherSession);
        // K2 C2: the new session's waiting change is named.
        ShellAdapters.Overlay.Session.SessionChanged();
    }

    /// <summary>One process step of the packages, after the shell's own work.</summary>
    private void StepPackages()
    {
        if (!_attached || _chrome is not { } chrome)
        {
            return;
        }
        static bool Drawn(Rect2I opening) => opening.Size.X > 0 && opening.Size.Y > 0;
        var views = (Global: Drawn(chrome.Opening()), Local: Drawn(chrome.LocalOpening()));
        if (_viewsTold != views)
        {
            _viewsTold = views;
            ShellAdapters.Each(adapter => (adapter as IServicesAdapter)?.Views(views.Global, views.Local));
        }
        var adopted = _adoptedRevision;
        ShellAdapters.Each(adapter => { using var lap = Magic600.Chrome.Laps.On ? Magic600.Chrome.Laps.In(adapter.GetType().Name) : default; adapter.Step(adopted); });
    }
}
