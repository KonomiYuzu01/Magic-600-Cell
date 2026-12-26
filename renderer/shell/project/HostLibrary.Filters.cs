using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

/// <summary>
/// K2's package P5, the stored filter: the declarations of the exports in renderer/bridge/host/src/filters.rs.
/// tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> FiltersExports = new string[]
    {
        "m6h_filters",
        "m6h_filter_serial",
        "m6h_filter_prepare",
        "m6h_filter_members",
        "m6h_filter_mask",
        "m6h_filter_context",
    };

    /// <summary>The low two bits of a piece in the applied filter's mask are one of <see cref="FilterLeftOut"/>,
    /// <see cref="FilterWork"/> and <see cref="FilterReference"/>; the other bits are added to them.</summary>
    public const byte FilterLeftOut = 0, FilterWork = 1, FilterReference = 2, FilterScope = 3;

    /// <summary>The piece's orbit is protected, the open preview moves it, the protection refuses that, and the solver
    /// selected it.</summary>
    public const byte FilterProtected = 4, FilterPreview = 8, FilterBlocked = 16, FilterSelected = 32;

    /// <summary>Reads all that a filter panel shows; <see cref="Answer"/> gives {"version", "opening", "revision", "context",
    /// "presets", "candidate", "draft", "layer", "counting", "previews", "applied", "saved"}.</summary>
    public int Filters(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_filters"])(host);

    /// <summary>Gives a number that is another one whenever <see cref="Filters"/> may answer something else. It is for every
    /// frame, and <see cref="Unavailable"/> while a key is under way: ask again with the next frame.</summary>
    public int FilterSerial(IntPtr host, out ulong serial)
    {
        serial = 0;
        fixed (ulong* ptr = &serial)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, ulong*, int>)_exports["m6h_filter_serial"])(host, ptr);
        }
    }

    /// <summary>
    /// Makes the editor's candidate from <paramref name="request"/>, {"text"}, {"rules"} or {"conditions"}, and writes nothing.
    /// <see cref="Answer"/> gives {"refused": null, "revision", "candidate"}, or why the text is refused; the candidate before
    /// it stands then.
    /// </summary>
    public int FilterPrepare(IntPtr host, string request) => Named(host, "m6h_filter_prepare", request);

    /// <summary>Lists the places that a number of a filter counts, and what is in them; <see cref="Answer"/> gives {"refused":
    /// null, "revision", "total", "from", "members"}, or why there is no such list of the present state.</summary>
    public int FilterMembers(IntPtr host, string request) => Named(host, "m6h_filter_members", request);

    /// <summary>
    /// Writes one byte for each piece to <paramref name="mask"/>, which holds one for every piece of the model, and the engine
    /// revision that it is of. <see cref="Unavailable"/> writes nothing: ask again after a pump, and keep no older mask as the
    /// present one.
    /// </summary>
    public int FilterMask(IntPtr host, string request, byte[] mask, out ulong revision)
    {
        var bytes = Encoding.UTF8.GetBytes(request);
        revision = 0;
        fixed (byte* text = bytes)
        fixed (byte* rows = mask)
        fixed (ulong* of = &revision)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, uint, ulong*, int>)_exports["m6h_filter_mask"])(host, text,
                (nuint)bytes.Length, rows, (uint)mask.Length, of);
        }
    }

    /// <summary>Says what "active", "buffer" and "selected" mean in a filter, by {"working_orbit", "selected_piece",
    /// "reference_buffers"} in <paramref name="request"/>, each if it changes. <see cref="Answer"/> gives {"refused": null,
    /// "context", "let_go"}. The working orbit is a press of orbit.switch: an entry of the history, whose let_go says which
    /// roles went, or null. The other two write no entry, and none changes a filter.</summary>
    public int FilterContext(IntPtr host, string request) => Named(host, "m6h_filter_context", request);
}
