using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> FilmsExports = new string[]
        { "m6h_film_open", "m6h_film_at", "m6h_film_seek", "m6h_film_play", "m6h_film_stop", "m6h_film_state", "m6h_film_close" };
    private static readonly IReadOnlyList<string> PastExports = new string[]
        { "m6h_bind_references", "m6h_set_pane_record", "m6h_pick_record_request", "m6h_pick_record_poll" };

    public int FilmOpen(IntPtr host, string view) => Request(host, "m6h_film_open", view);
    public int FilmAt(IntPtr host, string view, uint position)
    {
        var id = Encoding.UTF8.GetBytes(view);
        fixed (byte* p = id)
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, uint, int>)_exports["m6h_film_at"])(host, p, (nuint)id.Length, position);
    }
    /// <summary>Goes to the state after a step of the solve (0 is where it began), or after the journal's action with that number.</summary>
    public int FilmSeek(IntPtr host, string view, bool action, ulong number)
    {
        var id = Encoding.UTF8.GetBytes(view);
        fixed (byte* p = id)
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, uint, ulong, int>)_exports["m6h_film_seek"])(host, p, (nuint)id.Length, action ? 1u : 0u, number);
    }
    /// <summary>Replays from where the record stands. millis: the time of the whole record; 0 is one minute.</summary>
    public int FilmPlay(IntPtr host, string view, uint millis)
    {
        var id = Encoding.UTF8.GetBytes(view);
        fixed (byte* p = id)
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, uint, int>)_exports["m6h_film_play"])(host, p, (nuint)id.Length, millis);
    }
    public int FilmStop(IntPtr host, string view) => Request(host, "m6h_film_stop", view);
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
