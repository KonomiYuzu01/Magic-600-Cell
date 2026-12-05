using System.Collections.Generic;

namespace Magic600.Chrome;

// D02-09: a held seat key. Holding it shows the seat's twist keys and makes them releasable; it releases nothing. A
// twist check is requested only when the solver releases one of the held twists (CR-19's chord, or a test driver
// standing in for the solver's keys), one release per call.
public sealed class SeatHold
{
    private readonly SortedSet<int> keys = new();

    // The twist items the held seat offers, in item order; empty while no seat is held.
    public IReadOnlyCollection<int> Keys => keys;
    public bool Held => keys.Count > 0;

    // Holds the seat with these twist items; a held seat's earlier keys are replaced. No release is made.
    public void Hold(IEnumerable<int> items)
    {
        keys.Clear();
        foreach (int item in items) keys.Add(item);
    }

    public void Clear() => keys.Clear();

    // The solver releases one held twist: the kept list takes the release and the jobs queue its check. Answers the
    // release, or null when no seat is held, the item is not one of its keys, or no cap's checks are kept.
    public long? Release(int item, KeptChecks? checks, SampleJobs jobs)
    {
        if (checks == null || !keys.Contains(item)) return null;
        long release = checks.Release(item);
        jobs.Request(release, item);
        return release;
    }
}
