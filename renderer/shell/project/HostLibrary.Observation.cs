using System.Collections.Generic;

namespace Magic600.Shell;

/// <summary>
/// K2's package P7, the live observation of the open jumbled solve: the declarations of the exports in
/// renderer/bridge/host/src/observation.rs. tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> ObservationExports = new string[]
    {
        "m6h_observation",
        "m6h_observation_poses",
    };
}
