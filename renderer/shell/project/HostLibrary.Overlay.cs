using System.Collections.Generic;

namespace Magic600.Shell;

/// <summary>
/// K2's package C1, the customisation overlay: the declarations of the exports in renderer/bridge/host/src/overlay.rs.
/// tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> OverlayExports = new string[]
    {
    };
}
