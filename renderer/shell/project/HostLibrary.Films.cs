using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> FilmsExports = new string[]
        { "m6h_film_open", "m6h_film_at", "m6h_film_state", "m6h_film_close" };

    public int FilmOpen(IntPtr host, string view) => Request(host, "m6h_film_open", view);
    public int FilmAt(IntPtr host, string view, uint position)
    {
        var id = Encoding.UTF8.GetBytes(view);
        fixed (byte* p = id)
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, uint, int>)_exports["m6h_film_at"])(host, p, (nuint)id.Length, position);
    }
    public int FilmState(IntPtr host, string view) => Request(host, "m6h_film_state", view);
    public int FilmClose(IntPtr host, string view) => Request(host, "m6h_film_close", view);
}
