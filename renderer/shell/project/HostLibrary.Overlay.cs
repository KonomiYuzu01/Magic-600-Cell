using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

/// <summary>
/// K2's package C1, the customisation overlay: the declarations of the exports in renderer/bridge/host/src/overlay.rs.
/// tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> OverlayExports = new string[]
    {
        "m6h_overlay_open",
        "m6h_overlay_state",
        "m6h_overlay_shown",
        "m6h_overlay_lay",
        "m6h_overlay_preview",
        "m6h_overlay_undo",
        "m6h_overlay_commit",
        "m6h_overlay_copies",
    };

    /// <summary>The name of the first missing overlay export, or null when every one is resolved.</summary>
    public string? MissingOverlayExport()
    {
        foreach (var name in OverlayExports)
        {
            if (!_exports.ContainsKey(name))
            {
                return name;
            }
        }
        return null;
    }

    /// <summary>
    /// Opens the solver's overlay in <paramref name="folder"/> once in the handle's life. With
    /// <paramref name="safeMode"/> true nothing is read or written there, and every later write is refused.
    /// <see cref="Answer"/> gives the state JSON and any one-time damage notice.
    /// </summary>
    public int OverlayOpen(IntPtr host, string folder, bool safeMode)
    {
        if (!_exports.TryGetValue("m6h_overlay_open", out var fn))
        {
            return Unavailable;
        }
        var bytes = Encoding.UTF8.GetBytes(folder);
        fixed (byte* ptr = bytes)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, uint, int>)fn)(
                host, bytes.Length == 0 ? null : ptr, (nuint)bytes.Length, safeMode ? 1u : 0u);
        }
    }

    /// <summary>
    /// Reads the overlay's current state into <see cref="Answer"/> and publishes any pending layout undo or redo step.
    /// </summary>
    public int OverlayState(IntPtr host)
    {
        if (!_exports.TryGetValue("m6h_overlay_state", out var fn))
        {
            return Unavailable;
        }
        return ((delegate* unmanaged[Cdecl]<IntPtr, int>)fn)(host);
    }

    /// <summary>
    /// Lays the open overlay over the <paramref name="product"/> description (<c>magic600-overlay-product</c>) and
    /// writes the laid layouts, keymap override, look values and dropped entries to <see cref="Answer"/>.
    /// </summary>
    public int OverlayLay(IntPtr host, string product)
    {
        if (!_exports.TryGetValue("m6h_overlay_lay", out var fn))
        {
            return Unavailable;
        }
        var bytes = Encoding.UTF8.GetBytes(product);
        fixed (byte* ptr = bytes)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, int>)fn)(
                host, bytes.Length == 0 ? null : ptr, (nuint)bytes.Length);
        }
    }

    /// <summary>
    /// Answers one <paramref name="request"/> about the solver's own copies of shipped modules in <see cref="Answer"/>:
    /// <c>list</c>, <c>copy</c>, <c>text</c>, <c>check</c>, <c>keep</c> or <c>remove</c> gives <c>{"number"}</c> at once, and
    /// <c>take</c> the finished answer with that number, once. <c>stands</c> is answered at once. None of them puts a copy in use:
    /// <see cref="OverlayPreview"/> takes <c>{"tool": {"replaces", "module", "digest"}}</c> and <c>{"shipped": name or null}</c>.
    /// </summary>
    public int OverlayCopies(IntPtr host, string request)
    {
        if (!_exports.TryGetValue("m6h_overlay_copies", out var fn))
        {
            return Unavailable;
        }
        var bytes = Encoding.UTF8.GetBytes(request);
        fixed (byte* ptr = bytes)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, int>)fn)(
                host, bytes.Length == 0 ? null : ptr, (nuint)bytes.Length);
        }
    }

    /// <summary>
    /// Prepares a preview of an overlay file, of one made of the file that a window had read (<c>{"base", "to"}</c>, refused once
    /// another window has written), of what a run asked for (<c>{"run", "layout"}</c>), or <c>{"retry": true}</c>, without writing anything. Writes the preview id to <paramref name="id"/> and the diff JSON to <see cref="Answer"/>.
    /// </summary>
    public int OverlayPreview(IntPtr host, string request, out ulong id)
    {
        id = 0;
        if (!_exports.TryGetValue("m6h_overlay_preview", out var fn))
        {
            return Unavailable;
        }
        var bytes = Encoding.UTF8.GetBytes(request);
        ulong previewId = 0;
        int code;
        fixed (byte* ptr = bytes)
        {
            code = ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, ulong*, int>)fn)(
                host, bytes.Length == 0 ? null : ptr, (nuint)bytes.Length, &previewId);
        }
        id = previewId;
        return code;
    }

    /// <summary>
    /// Confirms that the frame has shown the layout of an answer: <paramref name="confirmation"/> is
    /// <c>{"layout", "token"}</c>, both as they were delivered. Writes the state JSON to <see cref="Answer"/>, as
    /// <see cref="OverlayState"/> does.
    /// </summary>
    public int OverlayShown(IntPtr host, string confirmation)
    {
        if (!_exports.TryGetValue("m6h_overlay_shown", out var fn))
        {
            return Unavailable;
        }
        var bytes = Encoding.UTF8.GetBytes(confirmation);
        fixed (byte* ptr = bytes)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, int>)fn)(
                host, bytes.Length == 0 ? null : ptr, (nuint)bytes.Length);
        }
    }

    /// <summary>
    /// Prepares a preview returning to the overlay before the last write. Writes the preview id to
    /// <paramref name="id"/> and the diff JSON to <see cref="Answer"/>.
    /// </summary>
    public int OverlayUndo(IntPtr host, out ulong id)
    {
        id = 0;
        if (!_exports.TryGetValue("m6h_overlay_undo", out var fn))
        {
            return Unavailable;
        }
        ulong previewId = 0;
        var code = ((delegate* unmanaged[Cdecl]<IntPtr, ulong*, int>)fn)(host, &previewId);
        id = previewId;
        return code;
    }

    /// <summary>
    /// Commits the confirmed preview <paramref name="id"/>, puts it in force, and writes the laid answer (with
    /// <c>layout</c> and <c>token</c> when it shows one) to <see cref="Answer"/>.
    /// </summary>
    public int OverlayCommit(IntPtr host, ulong id)
    {
        if (!_exports.TryGetValue("m6h_overlay_commit", out var fn))
        {
            return Unavailable;
        }
        return ((delegate* unmanaged[Cdecl]<IntPtr, ulong, int>)fn)(host, id);
    }
}
