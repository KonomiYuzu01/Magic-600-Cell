using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> FilmsExports = new string[]
        { "m6h_film_open", "m6h_film_at", "m6h_film_state", "m6h_film_close" };
    private static readonly IReadOnlyList<string> PastExports = new string[]
        { "m6h_bind_references", "m6h_set_pane_record", "m6h_pick_record_request", "m6h_pick_record_poll" };

    public int FilmOpen(IntPtr host, string view) => Request(host, "m6h_film_open", view);
    public int FilmAt(IntPtr host, string view, uint position)
    {
        var id = Encoding.UTF8.GetBytes(view);
        fixed (byte* p = id)
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, uint, int>)_exports["m6h_film_at"])(host, p, (nuint)id.Length, position);
    }
    public int FilmState(IntPtr host, string view) => Request(host, "m6h_film_state", view);
    public int FilmClose(IntPtr host, string view) => Request(host, "m6h_film_close", view);

    public int BindReferences(IntPtr host, IReadOnlyList<IntPtr> functions)
    {
        var table = new IntPtr[functions.Count];
        for (var i = 0; i < table.Length; i++) table[i] = functions[i];
        fixed (IntPtr* p = table)
            return ((delegate* unmanaged[Cdecl]<IntPtr, IntPtr*, nuint, int>)_exports["m6h_bind_references"])(host, p, (nuint)(table.Length * sizeof(IntPtr)));
    }
    public int SetPaneRecord(IntPtr host, uint pane, string view)
    {
        var id = Encoding.UTF8.GetBytes(view);
        fixed (byte* p = id)
            return ((delegate* unmanaged[Cdecl]<IntPtr, uint, byte*, nuint, int>)_exports["m6h_set_pane_record"])(host, pane, p, (nuint)id.Length);
    }
    public int PickRecordRequest(IntPtr host, uint x, uint y, out ulong ticket)
    {
        ulong t = 0;
        var code = ((delegate* unmanaged[Cdecl]<IntPtr, uint, uint, ulong*, int>)_exports["m6h_pick_record_request"])(host, x, y, &t);
        ticket = t;
        return code;
    }
    public int PickRecordPoll(IntPtr host, ulong ticket) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, ulong, int>)_exports["m6h_pick_record_poll"])(host, ticket);
}
