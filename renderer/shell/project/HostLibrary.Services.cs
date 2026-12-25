using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

/// <summary>
/// K2's package P3, the session's services: the declarations of the exports in renderer/bridge/host/src/services.rs.
/// tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> ServicesExports = new string[]
    {
        "m6h_services",
        "m6h_open_folder",
        "m6h_documents",
        "m6h_document",
        "m6h_edit_document",
        "m6h_active_module",
        "m6h_views",
    };

    /// <summary>Asks which of the session's services are there; <see cref="Answer"/> gives {"version", "services"}, each
    /// null when it is there, else {"code", "message"}.</summary>
    public int Services(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_services"])(host);

    /// <summary>
    /// Opens the folder at the absolute path <paramref name="folder"/>, which the solver named, to the session's
    /// documents. <see cref="Answer"/> gives {"version", "folder"}: a file in it is named folder/path. The folders are the
    /// open session's, so another session needs them again.
    /// </summary>
    public int OpenFolder(IntPtr host, string folder) => Named(host, "m6h_open_folder", folder);

    /// <summary>Reads the open documents; <see cref="Answer"/> gives {"version", "folders", "session_file", "documents"}.
    /// </summary>
    public int Documents(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_documents"])(host);

    /// <summary>Reads the open document <paramref name="document"/>; <see cref="Answer"/> gives {"version", "document",
    /// "kind", "file", "sha256", "dirty", "contents"}, with null contents when its bytes are no text.</summary>
    public int Document(IntPtr host, string document) => Named(host, "m6h_document", document);

    /// <summary>Makes <paramref name="contents"/> the contents of the open document <paramref name="document"/>. Nothing is
    /// written to a file.</summary>
    public int EditDocument(IntPtr host, string document, string contents) => Pair(host, "m6h_edit_document", document, contents);

    /// <summary>Says that the active version of the user module <paramref name="module"/> is the closure
    /// <paramref name="digest"/> (64 lowercase hexadecimal digits), or none when it is empty. The versions are the open
    /// session's, so another session needs them again.</summary>
    public int ActiveModule(IntPtr host, string module, string digest) => Pair(host, "m6h_active_module", module, digest);

    /// <summary>Reads the session's views; <see cref="Answer"/> gives {"version", "views"}, Global and Local first.</summary>
    public int Views(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_views"])(host);

    private int Named(IntPtr host, string export, string name)
    {
        var n = Encoding.UTF8.GetBytes(name);
        fixed (byte* nb = n)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, int>)_exports[export])(host, nb, (nuint)n.Length);
        }
    }

    private int Pair(IntPtr host, string export, string name, string value)
    {
        var n = Encoding.UTF8.GetBytes(name);
        var v = Encoding.UTF8.GetBytes(value);
        fixed (byte* nb = n)
        fixed (byte* vb = v)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, int>)_exports[export])(host, nb,
                (nuint)n.Length, v.Length == 0 ? null : vb, (nuint)v.Length);
        }
    }
}
