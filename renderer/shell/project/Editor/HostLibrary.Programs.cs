using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

namespace Magic600.Shell;

/// <summary>
/// K2's package P6, the solver's own programs: the declarations of the exports in renderer/bridge/host/src/programs.rs.
/// The first call resolves each export, unless <see cref="Load"/> did.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> ProgramsExports = new string[]
    {
        "m6h_set_program",
        "m6h_program_text",
        "m6h_program_result",
        "m6h_program_ends",
        "m6h_restore_program",
        "m6h_known_text",
        "m6h_run_share",
    };

    /// <summary>
    /// Hands over the program that the editor library activated, its answer's program as JSON. The host checks it again
    /// for the author class that it keeps for the document (<see cref="ProgramText"/>) and then runs its rows' jobs in
    /// the process that <paramref name="runtime"/> names; empty for none.
    /// </summary>
    public int SetProgram(IntPtr host, string program, string runtime)
    {
        var p = Encoding.UTF8.GetBytes(program);
        var r = Encoding.UTF8.GetBytes(runtime);
        fixed (byte* pb = p)
        fixed (byte* rb = r)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, int>)Program("m6h_set_program"))(
                host, p.Length == 0 ? null : pb, (nuint)p.Length, r.Length == 0 ? null : rb, (nuint)r.Length);
        }
    }

    /// <summary>
    /// Says that the editor's document changed: to the text with <paramref name="digest"/>, or empty when the digest is
    /// not known yet, by the route <paramref name="route"/>: typed, imported, forked or opened. <paramref name="lineage"/> is a
    /// JSON array: for forked of module names, the parent first, and for opened of the id of the session's script alone; otherwise
    /// it is empty. A run in progress is void from then on.
    /// </summary>
    public int ProgramText(IntPtr host, string digest, string route, string lineage)
    {
        var d = Encoding.UTF8.GetBytes(digest);
        var r = Encoding.UTF8.GetBytes(route);
        var l = Encoding.UTF8.GetBytes(lineage);
        fixed (byte* db = d)
        fixed (byte* rb = r)
        fixed (byte* lb = l)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, byte*, nuint, int>)Program(
                "m6h_program_text"))(host, d.Length == 0 ? null : db, (nuint)d.Length, r.Length == 0 ? null : rb,
                (nuint)r.Length, l.Length == 0 ? null : lb, (nuint)l.Length);
        }
    }

    /// <summary><see cref="Answer"/> gives the session's token, the newest run and the last valid result.</summary>
    public int ProgramResult(IntPtr host) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, int>)Program("m6h_program_result"))(host);

    /// <summary><see cref="Answer"/> gives the open session's token and the ends of its last runs after the one with the
    /// number <paramref name="after"/>, where that is a number of the session <paramref name="session"/>; of another open
    /// session it gives all.</summary>
    public int ProgramEnds(IntPtr host, ulong session, ulong after) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, ulong, ulong, int>)Program("m6h_program_ends"))(host, session, after);

    /// <summary>Makes a version active again that was active when the solve was closed: its program from a new check of its text, and what the
    /// window kept of it (<c>ActiveScript.Kept</c>), without which the host refuses it. It runs nothing, and the editor's document stays.</summary>
    public int RestoreProgram(IntPtr host, string program, string runtime, string kept)
    {
        var p = Encoding.UTF8.GetBytes(program);
        var r = Encoding.UTF8.GetBytes(runtime);
        var k = Encoding.UTF8.GetBytes(kept);
        fixed (byte* pb = p)
        fixed (byte* rb = r)
        fixed (byte* kb = k)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, byte*, nuint, int>)Program("m6h_restore_program"))(
                host, pb, (nuint)p.Length, r.Length == 0 ? null : rb, (nuint)r.Length, kb, (nuint)k.Length);
        }
    }

    /// <summary>Whose the text with <paramref name="digest"/> is, as <see cref="ProgramText"/> answers it, while the editor's document stays
    /// as it is.</summary>
    public int KnownText(IntPtr host, string digest)
    {
        var d = Encoding.UTF8.GetBytes(digest);
        fixed (byte* db = d)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, int>)Program("m6h_known_text"))(host, db, (nuint)d.Length);
        }
    }

    /// <summary>Gives the run <paramref name="job"/> that stands still at a limit one more share of it, for one press of the solver.
    /// <paramref name="share"/> is the number that the run's answer names, so a press for an earlier question gives nothing.</summary>
    public int RunShare(IntPtr host, ulong job, ulong share) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, ulong, ulong, int>)Program("m6h_run_share"))(host, job, share);

    private IntPtr Program(string export)
    {
        if (!_exports.TryGetValue(export, out var address))
        {
            address = NativeLibrary.GetExport(_library, export);
            _exports[export] = address;
        }
        return address;
    }
}
