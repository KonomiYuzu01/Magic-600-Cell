using System.Collections.Generic;

namespace Magic600.Shell;

/// <summary>
/// K2's package P8, the research session: the declarations of the exports in renderer/bridge/host/src/research.rs.
/// tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> ResearchExports = new string[]
    {
    };
}
