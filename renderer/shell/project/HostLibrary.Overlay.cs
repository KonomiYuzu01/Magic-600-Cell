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
        "m6h_overlay_open",
        "m6h_overlay_state",
        "m6h_overlay_shown",
        "m6h_overlay_lay",
        "m6h_overlay_preview",
        "m6h_overlay_undo",
        "m6h_overlay_commit",
    };
}
