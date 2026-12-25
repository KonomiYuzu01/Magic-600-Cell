using System.Collections.Generic;

namespace Magic600.Shell;

/// <summary>
/// K2's package P2, the session's lifecycle: the declarations of the exports in renderer/bridge/host/src/lifecycle.rs.
/// tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> LifecycleExports = new string[]
    {
        "m6h_lifecycle",
        "m6h_session_inventory",
    };
}
