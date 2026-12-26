using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

/// <summary>
/// K2's package P8, the research session: the declarations of the exports in renderer/bridge/host/src/research.rs.
/// tests/test_renderer_shell.py checks the list against that file. Each call answers at once (<see cref="Answer"/>); what it
/// started is a job, whose end <see cref="ResearchStatus"/> tells.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> ResearchExports = new string[]
    {
        "m6h_research_open",
        "m6h_research_close",
        "m6h_research_grant_read",
        "m6h_research_grant_write",
        "m6h_research_palette",
        "m6h_research_invoke",
        "m6h_research_read",
        "m6h_research_status",
    };

    /// <summary>Begins to open the folder: a new session in an empty or a new one, or <paramref name="again"/> the one in it.</summary>
    public int OpenResearch(IntPtr host, string folder, bool again)
    {
        var f = Encoding.UTF8.GetBytes(folder);
        fixed (byte* fb = f)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, uint, int>)_exports["m6h_research_open"])(host, fb, (nuint)f.Length, again ? 1u : 0u);
        }
    }

    /// <summary>Closes the session. It waits for the session's worker.</summary>
    public int CloseResearch(IntPtr host) => Plain(host, "m6h_research_close");
    public int ResearchStatus(IntPtr host) => Plain(host, "m6h_research_status");
    public int ResearchPalette(IntPtr host) => Plain(host, "m6h_research_palette");

    /// <summary>Gives the session a file under its name in the archive, to read or to write.</summary>
    public int GrantResearch(IntPtr host, string name, string path, bool write) => Pair(host, write ? "m6h_research_grant_write" : "m6h_research_grant_read", name, path);

    /// <summary>What the command that a receipt names has read, and whether that is of the present state.</summary>
    public int ReadResearch(IntPtr host, string command, string request) => Pair(host, "m6h_research_read", command, request);

    public int InvokeResearch(IntPtr host, string row, string args)
    {
        var r = Encoding.UTF8.GetBytes(row);
        var a = Encoding.UTF8.GetBytes(args);
        ulong job;
        fixed (byte* rb = r)
        fixed (byte* ab = a)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, ulong*, int>)_exports["m6h_research_invoke"])(host, rb, (nuint)r.Length, ab, (nuint)a.Length, &job);
        }
    }

    private int Plain(IntPtr host, string export) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports[export])(host);

    private int Pair(IntPtr host, string export, string first, string second)
    {
        var f = Encoding.UTF8.GetBytes(first);
        var s = Encoding.UTF8.GetBytes(second);
        fixed (byte* fb = f)
        fixed (byte* sb = s)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, int>)_exports[export])(host, fb, (nuint)f.Length, sb, (nuint)s.Length);
        }
    }
}
