using System;
using System.Collections.Generic;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2, where a piece is now: the declaration of the export in renderer/bridge/host/src/place.rs.
/// tests/test_renderer_shell.py checks the list against that file. <see cref="PiecePlaces"/> reads the answers.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> PlaceExports = new string[]
    {
        "m6h_piece_places",
    };

    /// <summary>Asks where some pieces are (at most <see cref="PiecePlaces.Most"/>) in the picture of <paramref name="revision"/>.
    /// It waits for nothing. The answer is <see cref="Answer"/>'s.</summary>
    public int PiecePlaces(IntPtr host, ulong revision, int[] pieces)
    {
        fixed (int* list = pieces)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, ulong, uint*, uint, int>)_exports["m6h_piece_places"])(
                host, revision, (uint*)list, (uint)pieces.Length);
        }
    }
}
