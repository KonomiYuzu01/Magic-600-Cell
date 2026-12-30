using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

/// <summary>
/// K2, an act that takes long: the declarations of the exports in renderer/bridge/host/src/acts.rs.
/// tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> ActsExports = new string[]
    {
        "m6h_act",
        "m6h_act_state",
    };

    /// <summary>Invokes a row as <see cref="InvokeOn"/> does. One that takes long runs on beside the frame:
    /// <paramref name="ticket"/> is its number then, which <see cref="KeyPoll"/> answers, else 0.</summary>
    public int Act(IntPtr host, string expect, string row, string args, out ulong job, out ulong ticket)
    {
        var (e, r, a) = (Encoding.UTF8.GetBytes(expect), Encoding.UTF8.GetBytes(row), Encoding.UTF8.GetBytes(args));
        job = ticket = 0;
        fixed (byte* eb = e, rb = r, ab = a)
        fixed (ulong* jb = &job, tb = &ticket)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, byte*, nuint, ulong*, ulong*, int>)_exports["m6h_act"])(host, eb,
                (nuint)e.Length, rb, (nuint)r.Length, a.Length == 0 ? null : ab, (nuint)a.Length, jb, tb);
        }
    }

    /// <summary>Asks for the act that takes long; <see cref="Answer"/> gives what <see cref="Magic600.Chrome.LongAct"/> reads. It
    /// waits for nothing.</summary>
    public int ActState(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_act_state"])(host);
}
