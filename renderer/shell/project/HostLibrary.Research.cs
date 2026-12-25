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
        "m6h_research_open",
        "m6h_research_close",
        "m6h_research_grant_read",
        "m6h_research_grant_write",
        "m6h_research_palette",
        "m6h_research_invoke",
        "m6h_research_read",
        "m6h_research_status",
    };
}
