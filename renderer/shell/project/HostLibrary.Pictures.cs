using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

/// <summary>
/// Package P7-H3, the pictures of a notebook: the declarations of the exports in renderer/bridge/host/src/pictures.rs, whose text
/// has every request and answer. tests/test_renderer_shell.py checks the list against that file. A picture is an object of its
/// own: <see cref="PictureNew"/>, <see cref="PictureBytes"/> and <see cref="PictureFree"/> take no host and may be called from any
/// thread, so neither a file nor the clipboard nor a decoder is waited for on the frame's thread. The other three are of the
/// frame's thread and wait for nothing.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> PicturesExports = new string[]
    {
        "m6h_picture_new",
        "m6h_picture_bytes",
        "m6h_picture_free",
        "m6h_picture_read",
        "m6h_picture_add",
        "m6h_picture_take",
    };

    /// <summary>
    /// Makes an object with a copy of <paramref name="bytes"/>, for <see cref="PictureAdd"/>. It refuses no bytes: what is no
    /// picture is the answer to the add. The caller frees it, as soon as it likes after the add.
    /// </summary>
    public int PictureNew(ReadOnlySpan<byte> bytes, out IntPtr picture)
    {
        var made = IntPtr.Zero;
        int code;
        fixed (byte* b = bytes)
        {
            code = ((delegate* unmanaged[Cdecl]<byte*, nuint, IntPtr*, int>)_exports["m6h_picture_new"])(b, (nuint)bytes.Length, &made);
        }
        picture = made;
        return code;
    }

    /// <summary>The bytes of a picture, without a copy. They are there until <see cref="PictureFree"/>, and not after it.</summary>
    public int PictureBytes(IntPtr picture, out ReadOnlySpan<byte> bytes)
    {
        byte* at = null;
        nuint length = 0;
        var code = ((delegate* unmanaged[Cdecl]<IntPtr, byte**, nuint*, int>)_exports["m6h_picture_bytes"])(picture, &at, &length);
        // A picture has at most 16 MiB.
        bytes = code == Ok ? new ReadOnlySpan<byte>(at, (int)length) : default;
        return code;
    }

    /// <summary>Frees a picture; zero does nothing. An add that has it goes on.</summary>
    public void PictureFree(IntPtr picture) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, void>)_exports["m6h_picture_free"])(picture);

    /// <summary>
    /// Asks for the picture that a cell of an open notebook has: <paramref name="request"/> is {"opening", "document", "number",
    /// "name", "sha256"}. <see cref="PictureTake"/> answers under <paramref name="ticket"/>.
    /// </summary>
    public int PictureRead(IntPtr host, string request, out ulong ticket) => RequestJob(host, "m6h_picture_read", request, out ticket);

    /// <summary>
    /// Asks for <paramref name="picture"/> to come into an open notebook with a cell of its own: <paramref name="request"/> is
    /// {"opening", "document", "number", "name", "caption", "after"}, with the id of the cell that it follows or null as "after".
    /// <see cref="PictureTake"/> answers under <paramref name="ticket"/>.
    /// </summary>
    public int PictureAdd(IntPtr host, string request, IntPtr picture, out ulong ticket)
    {
        var r = Encoding.UTF8.GetBytes(request);
        ulong given = 0;
        int code;
        fixed (byte* rb = r)
        {
            code = ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, IntPtr, ulong*, int>)_exports["m6h_picture_add"])(
                host, rb, (nuint)r.Length, picture, &given);
        }
        ticket = given;
        return code;
    }

    /// <summary>
    /// The next answer to a read or an add, in <see cref="Answer"/>: {"version", "ticket", "waits", …}. The window asks in every
    /// frame while "waits" is true, and again in the same frame while "ticket" is not null. <paramref name="picture"/> is the
    /// object of a picture that is whole, for the caller to free, and zero otherwise. The cell of a new picture comes into the
    /// notebook's text in this call, so text that was typed there is sent before it.
    /// </summary>
    public int PictureTake(IntPtr host, out IntPtr picture)
    {
        var made = IntPtr.Zero;
        var code = ((delegate* unmanaged[Cdecl]<IntPtr, IntPtr*, int>)_exports["m6h_picture_take"])(host, &made);
        picture = made;
        return code;
    }
}
