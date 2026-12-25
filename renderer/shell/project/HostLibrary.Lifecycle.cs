using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

/// <summary>
/// K2's package P2, the session's lifecycle: the declarations of the exports in renderer/bridge/host/src/lifecycle.rs.
/// tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> LifecycleExports = new string[]
    {
        "m6h_lifecycle",
        "m6h_session_inventory",
    };

    /// <summary>
    /// Asks for the open solve, or runs one lifecycle row: <paramref name="request"/> is the JSON that lifecycle.rs
    /// describes. <see cref="Answer"/> gives the open solve, with the receipt of a row that ran; read it before any other
    /// call.
    /// </summary>
    public int Lifecycle(IntPtr host, string request) => Request(host, "m6h_lifecycle", request);

    /// <summary>
    /// Writes the editor's documents into the open solve's folder: <paramref name="request"/> is {"revision",
    /// "inventory"}, with the revision that <see cref="Lifecycle"/> gave last. <see cref="Answer"/> gives the open solve.
    /// </summary>
    public int SessionInventory(IntPtr host, string request) => Request(host, "m6h_session_inventory", request);

    private int Request(IntPtr host, string export, string request)
    {
        var r = Encoding.UTF8.GetBytes(request);
        fixed (byte* rb = r)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, int>)_exports[export])(host, rb, (nuint)r.Length);
        }
    }
}
