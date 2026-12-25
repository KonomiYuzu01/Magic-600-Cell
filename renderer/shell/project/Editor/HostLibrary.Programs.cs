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
    };

    /// <summary>
    /// Hands over the program that the editor library activated, its answer's program as JSON. The host checks it again
    /// for its author class and then runs its row's jobs in the process that <paramref name="runtime"/> names; empty
    /// for none.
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

    /// <summary>Says which document the editor shows, by the digest of its text; another one voids a result.</summary>
    public int ProgramText(IntPtr host, string digest)
    {
        var d = Encoding.UTF8.GetBytes(digest);
        fixed (byte* db = d)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, int>)Program("m6h_program_text"))(
                host, d.Length == 0 ? null : db, (nuint)d.Length);
        }
    }

    /// <summary><see cref="Answer"/> gives the newest run and the last valid result.</summary>
    public int ProgramResult(IntPtr host) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, int>)Program("m6h_program_result"))(host);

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
