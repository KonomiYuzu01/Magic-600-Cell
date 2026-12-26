using System;
using System.Collections.Generic;

namespace Magic600.Shell;

/// <summary>
/// K2's package V1, the solver's own views: the declarations of the exports in renderer/bridge/host/src/own_views.rs.
/// tests/test_renderer_shell.py checks the list against that file. None of them waits for a run.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> ViewsExports = new string[]
    {
        "m6h_own_view_status",
        "m6h_own_view_read",
        "m6h_own_view_drawing",
        "m6h_own_view_pick",
        "m6h_own_view_input",
    };

    /// <summary>The number of the last change of what the solver's programs drew, 0 without a session. While a batch of keys
    /// holds the session, <paramref name="change"/> stays as it is.</summary>
    public int OwnViewStatus(IntPtr host, ref ulong change)
    {
        fixed (ulong* number = &change)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, ulong*, int>)_exports["m6h_own_view_status"])(host, number);
        }
    }

    /// <summary>The newest run and the drawing that is shown: <see cref="Answer"/> has them.</summary>
    public int OwnViewRead(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_own_view_read"])(host);

    /// <summary>The whole drawing <paramref name="generation"/>, or a refusal when it is no longer shown.</summary>
    public int OwnViewDrawing(IntPtr host, ulong generation) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, ulong, int>)_exports["m6h_own_view_drawing"])(host, generation);

    /// <summary>What the mark of <paramref name="row"/> is and where the program drew it.</summary>
    public int OwnViewPick(IntPtr host, ulong generation, uint row) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, ulong, uint, int>)_exports["m6h_own_view_pick"])(host, generation, row);

    /// <summary>Keeps the marked rows for the run that is asked for next; none forgets them.</summary>
    public int OwnViewInput(IntPtr host, ulong generation, uint[] rows)
    {
        fixed (uint* first = rows)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, ulong, uint*, nuint, int>)_exports["m6h_own_view_input"])(host, generation, first, (nuint)rows.Length);
        }
    }
}
