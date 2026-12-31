using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

/// <summary>
/// K2: "Import from 0.4": the declarations of the exports in renderer/bridge/host/src/lifecycle/import.rs, whose requests,
/// answers and codes docs/progress/1.0/k2-import-host.md gives. tests/test_renderer_shell.py checks the list against that
/// file. The window that calls them is not built yet.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> ImportExports = new string[]
    {
        "m6h_import_look",
        "m6h_import_start",
        "m6h_import_state",
    };

    /// <summary>
    /// Begins a look at what the solver chose, in place of the look before it: <paramref name="request"/> is {"source"}, or
    /// {} to end that one. It runs beside the frame and changes nothing; <see cref="ImportState"/> tells what it found.
    /// </summary>
    public int ImportLook(IntPtr host, string request) => Request(host, "m6h_import_look", request);

    /// <summary>
    /// Begins the import of one 0.4 solve beside the frame: <paramref name="request"/> is {"source", "session"?, "menu"?,
    /// "again"?}. <paramref name="job"/> gets its number, a job of <see cref="JobImport"/> that ends in one receipt, or 0
    /// when the request is refused. The open solve stays open; the new one is opened as every other one.
    /// </summary>
    public int ImportStart(IntPtr host, string request, out ulong job)
    {
        var r = Encoding.UTF8.GetBytes(request);
        job = 0;
        fixed (byte* rb = r)
        fixed (ulong* jb = &job)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, ulong*, int>)_exports["m6h_import_start"])(host, rb, (nuint)r.Length, jb);
        }
    }

    /// <summary>Asks for the look and the import, running or ended: <see cref="Answer"/> gives {"version", "look",
    /// "import"}.</summary>
    public int ImportState(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_import_state"])(host);
}
