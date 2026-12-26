using System;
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

    /// <summary>The pieces of the jumbled puzzle, whose pose numbers <see cref="ObservationPoses"/> copies.</summary>
    private const int ObservedPieces = 177_120;

    /// <summary>The number of the present observation of the open jumbled solve, which this question starts where there is none.
    /// <see cref="Answer"/> holds it only while the number is not <paramref name="known"/>. It waits for nothing, and names no
    /// cap: the answer has every cap's class.</summary>
    public int Observation(IntPtr host, ulong known, out ulong number)
    {
        ulong n = 0;
        var code = ((delegate* unmanaged[Cdecl]<IntPtr, uint, ulong, ulong*, int>)_exports["m6h_observation"])(host, None, known, &n);
        number = n;
        return code;
    }

    /// <summary>Each piece's row among the poses of the observation <paramref name="number"/>, or null once another one is the
    /// present one.</summary>
    public int[]? ObservationPoses(IntPtr host, ulong number)
    {
        var poses = new int[ObservedPieces];
        uint count = 0;
        int code;
        fixed (int* rows = poses)
        {
            code = ((delegate* unmanaged[Cdecl]<IntPtr, ulong, uint*, uint, uint*, int>)_exports["m6h_observation_poses"])(host, number, (uint*)rows, ObservedPieces, &count);
        }
        return code == Ok && count == ObservedPieces ? poses : null;
    }
}
