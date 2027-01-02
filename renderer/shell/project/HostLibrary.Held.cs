using System;
using System.Collections.Generic;

namespace Magic600.Shell;

/// <summary>
/// K2, why a turn has no picture: the declaration of the export in renderer/bridge/host/src/held.rs.
/// tests/test_renderer_shell.py checks the list against that file. <see cref="Magic600.Chrome.HeldPiece"/> reads the answers.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> HeldExports = new string[]
    {
        "m6h_turn_held",
    };

    /// <summary>What holds the turn <paramref name="item"/> at cap <paramref name="cap"/> from the head: the closed layers with their pieces, or the cut
    /// that is crossed. It turns nothing. The answer is <see cref="Answer"/>'s.</summary>
    public int TurnHeld(IntPtr host, uint cap, ulong item) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, uint, ulong, int>)_exports["m6h_turn_held"])(host, cap, item);
}
