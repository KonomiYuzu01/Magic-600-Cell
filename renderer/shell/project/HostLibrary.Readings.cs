using System;
using System.Collections.Generic;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2's package P4, what the window reads of the open solve: the declaration of the export in
/// renderer/bridge/host/src/readings.rs. tests/test_renderer_shell.py checks the list against that file. The requests and
/// the readers of their answers are <see cref="SolveRequests"/>.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> ReadingsExports = new string[]
    {
        "m6h_solve_read",
    };

    /// <summary>
    /// Reads the open solve, which stands at <paramref name="present"/> as the window knows it from the newest receipt
    /// (<see cref="CommandReceipt.Moment"/>). The answer of another solve, epoch or revision is refused, and so is a call
    /// that fails: neither has a value. The reading changes nothing; it waits only for a batch of keys that is under way.
    /// </summary>
    public SolveAnswer<T> SolveRead<T>(IntPtr host, SolveRequest<T> request, SolveMoment present) where T : class =>
        Request(host, "m6h_solve_read", request.Json) == Ok ? request.Read(Answer(host), present) : request.Failed(LastError(host));
}
