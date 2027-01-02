using System;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static RepairsAdapter Repairs { get; } = new();
}

/// <summary>
/// K2: live repair list in the window (Jumble). Sends <see cref="JumbleRepairs.ListRow"/> only on the solver's press,
/// reads progress from <c>m6h_jobs</c>, stops through <c>m6h_job_cancel</c>, fetches results through <c>m6h_job_result</c>
/// and parses large payloads off the frame thread.
/// </summary>
internal sealed class RepairsAdapter
{
    private const double ProgressInterval = 0.2;
    private readonly JumbleRepairs _model = new();
    private Shell? _owner;
    private ChromeFrame? _frame;
    private SessionFeed? _feed;
    private JumbleHost? _jumble;
    private (long Generation, Task<RepairParsed> Task)? _parsing;
    private double _nextProgress;

    public JumbleRepairs Model => _model;

    public void Attach(Shell owner, ChromeFrame frame, SessionFeed feed, JumbleHost jumble)
    {
        if (!D02.ShellJumble.Solving) return;
        Detach();
        (_owner, _frame, _feed, _jumble) = (owner, frame, feed, jumble);
        feed.Received += OnReceipt;
        feed.Closed += OnClosed;
        jumble.BindLiveRepairs(_model);
        jumble.Surface.RepairSectionOpened += OnSectionOpened;
        jumble.Surface.RepairRequested += OnAskButton;
        jumble.Surface.RepairStopped += OnStopButton;
        jumble.RepairStepMoving = StepMoving;
        frame.TreeExiting += Detach;
        if (feed.Last is { } last) _model.FollowReceipt(last);
        _model.FollowContext(jumble.Source.State.Mode, jumble.Naming.Named, D02.ShellJumble.StateDigest, (ulong)Math.Max(0, jumble.Source.State.Revision));
    }

    public void Detach()
    {
        if (_feed is { } feed)
        {
            feed.Received -= OnReceipt;
            feed.Closed -= OnClosed;
        }
        if (_jumble is { } jumble)
        {
            jumble.Surface.RepairSectionOpened -= OnSectionOpened;
            jumble.Surface.RepairRequested -= OnAskButton;
            jumble.Surface.RepairStopped -= OnStopButton;
            jumble.RepairStepMoving = null;
            jumble.BindLiveRepairs(null);
        }
        if (_frame is { } frame && GodotObject.IsInstanceValid(frame)) frame.TreeExiting -= Detach;
        _parsing = null;
        _model.ForgetSolve();
        (_owner, _frame, _feed, _jumble) = (null, null, null, null);
    }

    public bool Handles(string command) => _owner != null && JumbleRepairs.Handles(command);

    public string? Unavailable(string command, string? argument) =>
        _owner is not { } owner ? SessionRows.NoSession : _model.WhyAsk(argument, owner.KeysWaiting);

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_owner is null || _frame is not { } frame || _jumble is not { } jumble) return;
        if (asked == null) { frame.Say("Repair list needs the solver's press.", true); return; }
        int? cap = jumble.Naming.Named;
        if (argument != null)
        {
            var (parsed, err) = CapNaming.Parse(argument);
            if (err != null) { frame.Say(err, true); return; }
            cap = parsed;
        }
        if (cap is not int target) { frame.Say("Name a cap first.", true); return; }
        AskCap(target, asked);
    }

    public void Step()
    {
        if (_parsing is { } pending && pending.Task.IsCompleted)
        {
            _parsing = null;
            _model.ApplyParsed(pending.Generation, pending.Task.GetAwaiter().GetResult());
        }
        if (_model.Phase == RepairPhase.Running && _owner is { KeysWaiting: false } owner)
        {
            double now = Time.GetTicksMsec() / 1000.0;
            if (now >= _nextProgress)
            {
                _nextProgress = now + ProgressInterval;
                if (owner.ReadJobsForRepairs() is { } json) _model.TakeProgress(json);
            }
        }
    }

    public void FollowContext(bool jumble, int? named, string digest, ulong revision) =>
        _model.FollowContext(jumble, named, digest, revision);

    public void ForgetSolve()
    {
        _parsing = null;
        _model.ForgetSolve();
    }

    public string? BusyNotice(CommandReceipt? receipt) => receipt == null ? null : _model.BusyNotice(receipt);

    private void OnSectionOpened(UserEvent asked)
    {
        if (_jumble is { } jumble && _model.ShouldAskOnOpen(jumble.Source.State.Mode, jumble.Naming.Named) && jumble.Naming.Named is int cap)
            AskCap(cap, asked);
    }

    private void OnAskButton(UserEvent asked)
    {
        if (_jumble is { } jumble && jumble.Naming.Named is int cap) AskCap(cap, asked);
    }

    private void OnStopButton(UserEvent asked)
    {
        if (_owner is not { } owner || !_model.BeginCancel(asked, out ulong job)) return;
        owner.CancelRepairJob(job, out bool cancelled, out string? why);
        _model.CancelEnded(cancelled, why);
    }

    private void AskCap(int cap, UserEvent asked)
    {
        if (_owner is not { } owner || _frame is not { } frame || _jumble is not { } jumble) return;
        if (owner.PrepareRepairs() is { } busy) { frame.Say(busy, true); return; }
        _model.FollowContext(jumble.Source.State.Mode, jumble.Naming.Named, D02.ShellJumble.StateDigest, (ulong)Math.Max(0, jumble.Source.State.Revision));
        if (_model.BeginAsk(cap, asked, owner.KeysWaiting) is not { } ask)
        {
            if (_model.WhyAsk(CapNaming.Cell(cap), owner.KeysWaiting) is { } why) frame.Say(why, true);
            return;
        }
        _nextProgress = 0;
        D02.ShellJumble.Table?.Compare.Listing(cap);
        var (sent, command) = owner.SendRepairAsk(ask.Row, ask.Args, asked);
        if (_model.Sent(sent, command) is { } fetch) StartFetch(fetch);
    }

    private void OnReceipt(CommandReceipt receipt)
    {
        if (_model.FollowReceipt(receipt) is { } fetch) StartFetch(fetch);
    }

    private void OnClosed() => ForgetSolve();

    private void StartFetch(RepairFetch fetch)
    {
        if (_owner is not { } owner) return;
        string? raw = owner.ReadRepairResult(fetch.Command, fetch.Request, fetch.Digest);
        if (string.IsNullOrEmpty(raw))
        {
            _model.ApplyParsed(fetch.Generation, new RepairParsed(null, false, "The repair list could not be read."));
            return;
        }
        _parsing = (fetch.Generation, _model.ParseAsync(fetch, raw));
    }

    private bool[]? StepMoving(int cap, RepairRow row, int step) =>
        step == 1 && _jumble is { } jumble
            ? _owner?.ReadTwistMoving(cap, row.X, (ulong)Math.Max(0, jumble.Source.State.Revision))
            : null;
}

public partial class Shell
{
    internal string? PrepareRepairs() => ((ISessionHost)this).Prepare();

    internal (SentCall Sent, string? Command) SendRepairAsk(string row, string args, UserEvent asked)
    {
        if (Gate is not { } gate) return (new SentCall(SentState.NotSent, Why: SessionRows.NoSession), null);
        SentCall sent = gate.Send(row, args, asked);
        return (sent, ((ISessionHost)this).Command);
    }

    internal void CancelRepairJob(ulong job, out bool cancelled, out string? why)
    {
        cancelled = false;
        why = null;
        if (_hostLibrary is not { } library || _host == IntPtr.Zero) { why = SessionRows.NoSession; return; }
        if (library.CancelJob(_host, HostLibrary.JobSession, job, out cancelled) != HostLibrary.Ok)
            why = library.LastError(_host);
        FollowSolve();
        TakeReceipts();
    }

    internal string? ReadRepairResult(string command, string request, string digest) =>
        _hostLibrary is { } library && _host != IntPtr.Zero && library.JobResult(_host, command, request, digest) == HostLibrary.Ok
            ? library.Answer(_host) : null;

    internal string? ReadJobsForRepairs() =>
        !KeysWaiting && _hostLibrary is { } library && _host != IntPtr.Zero && library.Jobs(_host) == HostLibrary.Ok
            ? library.Answer(_host) : null;

    internal bool[]? ReadTwistMoving(int cap, int item, ulong revision) =>
        !KeysWaiting && _hostLibrary is { } library && _host != IntPtr.Zero
        && library.TwistTransform(_host, (uint)cap, (ulong)item, out var row, out ulong at) == HostLibrary.Ok
        && row != null && at == revision
            ? row.Moving.Select(b => b != 0).ToArray() : null;
}
