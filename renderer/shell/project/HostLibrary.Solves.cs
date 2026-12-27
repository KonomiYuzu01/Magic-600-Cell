using System;
using System.Collections.Generic;

namespace Magic600.Shell;

/// <summary>
/// K2 gap package 18, the list of the user's solves: the declaration of the export in renderer/bridge/host/src/solves.rs.
/// tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> SolvesExports = new string[]
    {
        "m6h_solve_list",
    };

    /// <summary>Asks for one page of the solves, or how far it is. <see cref="Answer"/> holds what there is; it waits for nothing, so
    /// the window asks again until the status is no longer pending.</summary>
    public int SolveList(IntPtr host, string request) => Request(host, "m6h_solve_list", request);
}
