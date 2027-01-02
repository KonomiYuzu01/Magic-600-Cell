using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

// The ends of jobs that come while the call which begins one is still under way. A job may be over before its call returns (SessionGate.Send), and only then is
// its number known: until then each end waits here, and none is lost and none is taken for a failure.
internal sealed class EarlyEnds<T>
{
    private List<T>? held;

    /// <summary>Whether this end waits for a call that is under way.</summary>
    public bool Keep(T end) { if (held == null) return false; held.Add(end); return true; }

    /// <summary>The call, and the ends that came meanwhile, for their turn once its job is known.</summary>
    public SentCall Around(Func<SentCall> send, out IReadOnlyList<T> ends)
    {
        List<T>? before = held; var mine = new List<T>();
        (held, ends) = (mine, mine);
        try { return send(); } finally { held = before; }
    }

    /// <summary>The number of the job that a call began, also of one that was over at once, or null.</summary>
    public static ulong? Job(SentCall call) => call.State == SentState.NotSent ? null : call.Job;
}
