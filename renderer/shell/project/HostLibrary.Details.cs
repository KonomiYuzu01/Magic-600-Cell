using System;
using System.Collections.Generic;

namespace Magic600.Shell;

/// <summary>
/// K2's package P7, one cap or one question of the open jumbled solve in detail: the declaration of the export in
/// renderer/bridge/host/src/jumble/mod.rs. tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> DetailsExports = new string[]
    {
        "m6h_jumble_observe",
    };

    /// <summary>Asks one of the five questions in <paramref name="request"/>, or how far its answer is. <see cref="Answer"/> holds
    /// what there is; it waits for nothing, so the window asks again until the state is no longer pending.</summary>
    public int JumbleDetail(IntPtr host, string request) => Request(host, "m6h_jumble_observe", request);
}
