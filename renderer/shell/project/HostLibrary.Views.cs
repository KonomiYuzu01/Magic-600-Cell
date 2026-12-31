using System;
using System.Collections.Generic;
using Magic600.Chrome;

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
        "m6h_own_view_give",
        "m6h_own_view_again",
        "m6h_own_view_hold",
        "m6h_own_view_pick_input",
        "m6h_own_view_leave",
        "m6h_own_view_pose_tree",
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

    /// <summary>Gives the script that waits under <paramref name="number"/> what the solver clicked: <see cref="Answer"/> says in
    /// "ready" whether its row is to be sent directly after this call.</summary>
    public int OwnViewGive(IntPtr host, ulong number, OwnGift gift) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, ulong, ulong, uint, ulong, int>)_exports["m6h_own_view_give"])(host, number, gift.Drawing, gift.Id, gift.Revision);

    /// <summary>Keeps the inputs of the last run of <paramref name="row"/>, or with "" of the script that ran last, for the run that
    /// is asked for next: <see cref="Answer"/> has its "row".</summary>
    public int OwnViewAgain(IntPtr host, string row)
    {
        var bytes = System.Text.Encoding.UTF8.GetBytes(row);
        fixed (byte* first = bytes)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, int>)_exports["m6h_own_view_again"])(host, first, (nuint)bytes.Length);
        }
    }

    /// <summary>Ends the wait, 0 for whatever waits. With <paramref name="last"/> only the last input is taken back, whose run did
    /// not start.</summary>
    public int OwnViewLeave(IntPtr host, ulong number, bool last) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, ulong, uint, int>)_exports["m6h_own_view_leave"])(host, number, last ? 1u : 0u);

    /// <summary>The controls of the script <paramref name="row"/> show <paramref name="values"/>, a JSON array with a whole number or null for
    /// each of its parameters. With <paramref name="run"/> the run that is asked for next has them (<see cref="OwnView.Ready"/>).
    /// <see cref="Unavailable"/>: ask for that later.</summary>
    public int OwnViewHold(IntPtr host, string row, string values, bool run)
    {
        var bytes = System.Text.Encoding.UTF8.GetBytes(row);
        var given = System.Text.Encoding.UTF8.GetBytes(values);
        fixed (byte* first = bytes, value = given)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, uint, int>)_exports["m6h_own_view_hold"])(
                host, first, (nuint)bytes.Length, value, (nuint)given.Length, run ? 1u : 0u);
        }
    }

    /// <summary>The next click fills the control <paramref name="at"/> of the script <paramref name="row"/>, counted from 0. It takes the
    /// place of what waited, and runs nothing.</summary>
    public int OwnViewPickInput(IntPtr host, string row, int at)
    {
        var bytes = System.Text.Encoding.UTF8.GetBytes(row);
        fixed (byte* first = bytes)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, uint, int>)_exports["m6h_own_view_pick_input"])(host, first, (nuint)bytes.Length, (uint)at);
        }
    }

    /// <summary>Starts a pose-tree job for <paramref name="piece"/> (written name or piece id) and side (<paramref name="right"/>
    /// false for left, true for right). Returns immediately with its job number in <paramref name="job"/>.</summary>
    public int OwnViewPoseTree(IntPtr host, string piece, bool right, out ulong job)
    {
        ulong id = 0;
        var bytes = System.Text.Encoding.UTF8.GetBytes(piece);
        fixed (byte* first = bytes)
        {
            int code = ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, uint, ulong*, int>)_exports["m6h_own_view_pose_tree"])(
                host, first, (nuint)bytes.Length, right ? 1u : 0u, &id);
            job = id;
            return code;
        }
    }
}
