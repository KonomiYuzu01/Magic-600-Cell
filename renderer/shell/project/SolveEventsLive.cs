using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// The window's one stream of events (K2 SM-02, hook 4 of docs/progress/1.0/k2-wiring-1-plan.md). It holds the <see cref="SolveEvents"/> of
/// the open solve, gives it the receipts, the jobs, the preview and the revision on the screen, and makes another one at each
/// switch. A part of the window that wants to know of an event says so once, by <see cref="Begins"/>.
/// </summary>
internal sealed class SolveEventsLive : ISolveReader
{
    private readonly List<Action<SolveEvents>> _listeners = new();
    private AdapterSeat? _seat;
    private SolveEvents _now = new("", "");

    /// <summary>Calls <paramref name="listens"/> with the events of the open solve now, and with those of each later one when it
    /// opens. It subscribes there to what it wants, and lets go of what it kept of the solve before.</summary>
    public void Begins(Action<SolveEvents> listens)
    {
        _listeners.Add(listens);
        listens(_now);
    }

    public void Attach(AdapterSeat seat)
    {
        _seat = seat;
        seat.Feed.Received += Take;
        // A run of the environment's session has it open already, and its receipts are read.
        if (seat.Feed.Last is { } last)
        {
            Drop(new SolveOpening(last.Session, last.Epoch, null));
            _now.Begin(last);
        }
    }

    /// <summary>The window's end: nobody listens any more.</summary>
    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= Take;
        }
        _seat = null;
        _listeners.Clear();
        _now.End();
    }

    /// <summary>The window goes over to <paramref name="next"/>, or to no solve. Where that is another opening, the events so far, what
    /// waited for its picture and whoever listened to them go with the solve that is left.</summary>
    public void Drop(SolveOpening next)
    {
        Go(_now.After(next.Session, next.Epoch));
    }

    /// <summary>The answer of m6h_receipts that the feed takes next.</summary>
    public void Read(string? receipts)
    {
        if (receipts is not null)
        {
            Go(_now.AfterReset(receipts));
            _now.Read(receipts);
        }
    }

    // Null: the same solve goes on.
    private void Go(SolveEvents? next)
    {
        if (next is null)
        {
            return;
        }
        _now = next;
        foreach (var listens in _listeners)
        {
            Safe.Raise(listens, _now);
        }
    }

    /// <summary>One process step of the window, after its 3D frame.</summary>
    public void Step(ulong adopted)
    {
        if (_seat is not { Library: { } library } seat)
        {
            return;
        }
        _now.Step(adopted, this, D02.ShellTurn.Runs || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);
        var jobs = seat.Feed.Jobs;
        _now.Jobs(jobs.Live, job => End(jobs, job));
        // Where the next turn goes has no revision: a receipt that moved nothing may have changed it.
        if (!seat.Waits() && _now.AsksRoute() && library.KeyFacts(seat.Host, out var facts) == HostLibrary.Ok)
        {
            _now.Route(facts.Route == 0 ? null : (facts.Route & HostLibrary.RouteDraft) != 0);
        }
        if (ShellAdapters.Steps.Model is { } steps)
        {
            _now.Shadow(steps.Row, steps.State);
        }
        // The host is asked only after a change of what the window shows of a preview, for a limited number of steps, and never
        // while a key is on its way.
        if (D02.ShellPreview.Record is { } model && !seat.Waits() && _now.AsksPreview(model.Pending?.Id, model.Pending?.Status, model.Done)
            && library.PreviewState(seat.Host) == HostLibrary.Ok && HostPreview.Read(library.Answer(seat.Host)) is { } preview)
        {
            _now.Preview(preview);
        }
    }

    /// <summary>The host ends the keys on their way before it answers, and one of them may open another solve
    /// (<see cref="HistoryAdapter.Read"/>).</summary>
    public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
    {
        if (_seat is not { Library: { } library } seat)
        {
            return request.Failed(SessionRows.NoSession);
        }
        var answer = library.SolveRead(seat.Host, request, present);
        return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;
    }

    private void Take(CommandReceipt receipt) => _now.Take(receipt);

    // How a job of a view or of the research ended, by the host's record of it.
    private static TaskState End(SessionJobs jobs, SessionJob job) =>
        jobs.Results.Any(result => (result.Owner, result.Job) == (job.Owner, job.Job)) ? TaskState.Ok
            : (job.Owner == "view" ? jobs.ViewEnd?.Invoke(job.Job) : job.Owner == "research" ? jobs.ResearchEnd?.Invoke(job.Job) : null) ?? TaskState.Unknown;
}
