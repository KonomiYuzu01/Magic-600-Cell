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
        "m6h_look_at_box",
        "m6h_document",
        "m6h_document_file",
        "m6h_choose_document_on",
        "m6h_edit_document_on",
        "m6h_keep_texts",
        "m6h_invoke_on",
        "m6h_bind_document_on",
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

    /// <summary>Reads the open documents; <see cref="Answer"/> gives {"version", "opening", "folders", "session_file",
    /// "documents", "drafts", "keeping"}; the last is why the unsaved documents cannot be written now, or null.</summary>
    public int Documents(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_documents"])(host);

    /// <summary>Begins a look at the disk for the files in the box, beside the frame; <see cref="Answer"/> gives {"version", "looking"}.
    /// <see cref="Documents"/> has what it found in "box" once its "looking" is false.</summary>
    public int LookAtBox(IntPtr host) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6h_look_at_box"])(host);

    /// <summary>Reads the open document <paramref name="document"/>; <see cref="Answer"/> gives {"version", "opening",
    /// "document", "number", "kind", "file", "sha256", "edit", "dirty", "readable", "contents"}, with null contents when its
    /// bytes are no text.</summary>
    public int Document(IntPtr host, string document) => Named(host, "m6h_document", document);

    /// <summary>Reads the open document <paramref name="document"/> with its file as that is now: <see cref="Answer"/> gives what
    /// <see cref="Document"/> gives and "disk", null without a file, else {"contents", "sha256"}, with null contents when the file is
    /// no text.</summary>
    public int DocumentFile(IntPtr host, string document) => Named(host, "m6h_document_file", document);

    /// <summary>The solver saw the document of <paramref name="expect"/> and its file with the digest <paramref name="sha256"/>, and
    /// goes on with one of the two texts: "text", the document's own, or "file". No file is written. <see cref="Answer"/> gives the
    /// document as it is then, or a code, where the document or its file is another by now and nothing was done.</summary>
    public int ChooseDocumentOn(IntPtr host, string expect, string sha256, string version)
    {
        var e = Encoding.UTF8.GetBytes(expect);
        var s = Encoding.UTF8.GetBytes(sha256);
        var v = Encoding.UTF8.GetBytes(version);
        fixed (byte* eb = e)
        fixed (byte* sb = s)
        fixed (byte* vb = v)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, byte*, nuint, int>)_exports["m6h_choose_document_on"])(host, eb,
                (nuint)e.Length, sb, (nuint)s.Length, vb, (nuint)v.Length);
        }
    }

    /// <summary>
    /// Makes <paramref name="contents"/> the contents of the open document that <paramref name="expect"/> describes as the
    /// solver saw it (<see cref="Magic600.Chrome.Expect"/>). Nothing is written to a file. <paramref name="answer"/> gives the
    /// document as it is then, or the code of why nothing was done. The host makes no change that it has no room to answer, so
    /// an answer that did not fit is asked for again with the same expectation.
    /// </summary>
    public int EditDocumentOn(IntPtr host, string expect, string contents, out string answer)
    {
        var e = Encoding.UTF8.GetBytes(expect);
        var c = Encoding.UTF8.GetBytes(contents);
        var room = new byte[4096];
        int code;
        uint size;
        do
        {
            size = 0;
            fixed (byte* eb = e)
            fixed (byte* cb = c)
            fixed (byte* rb = room)
            {
                code = ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, byte*, uint, uint*, int>)_exports["m6h_edit_document_on"])(host, eb,
                    (nuint)e.Length, c.Length == 0 ? null : cb, (nuint)c.Length, rb, (uint)room.Length, &size);
            }
        }
        while (code == InvalidArgument && size > room.Length && (room = new byte[size]).Length > 0);
        answer = code == Ok && size > 0 && size <= room.Length ? Encoding.UTF8.GetString(room, 0, (int)size - 1) : "";
        return code;
    }

    /// <summary>The host writes the unsaved documents into the solve's folder by itself, shortly after each change. With
    /// <paramref name="now"/> it does so at once. <paramref name="news"/> is another number each time that <see cref="Documents"/>
    /// has something new to tell of it. It waits for nothing and changes no <see cref="Answer"/>.</summary>
    public int KeepTexts(IntPtr host, bool now, out ulong news)
    {
        fixed (ulong* told = &news)
        {
            *told = 0;
            return ((delegate* unmanaged[Cdecl]<IntPtr, uint, ulong*, int>)_exports["m6h_keep_texts"])(host, now ? 1u : 0u, told);
        }
    }

    /// <summary>Invokes a row as <see cref="Invoke"/> does, where the session and the document are as
    /// <paramref name="expect"/> says. Else <see cref="Answer"/> gives a code and no command, and nothing was done.</summary>
    public int InvokeOn(IntPtr host, string expect, string row, string args, out ulong job)
    {
        var e = Encoding.UTF8.GetBytes(expect);
        var r = Encoding.UTF8.GetBytes(row);
        var a = Encoding.UTF8.GetBytes(args);
        job = 0;
        fixed (byte* eb = e)
        fixed (byte* rb = r)
        fixed (byte* ab = a)
        fixed (ulong* jb = &job)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, byte*, nuint, ulong*, int>)_exports["m6h_invoke_on"])(host, eb,
                (nuint)e.Length, rb, (nuint)r.Length, a.Length == 0 ? null : ab, (nuint)a.Length, jb);
        }
    }

    /// <summary>Says which document a posted key's row is about, as the solver sees it. No key of the present map has such a
    /// row, so nothing calls it yet.</summary>
    public int BindDocumentOn(IntPtr host, string expect) => Named(host, "m6h_bind_document_on", expect);

    /// <summary>Says that the active version of the user module <paramref name="module"/> is the closure
    /// <paramref name="digest"/> (64 lowercase hexadecimal digits), or none when it is empty, for a module whose rows this
    /// process runs itself. <see cref="SetProgram"/> says it for a program that the host runs, so nothing here calls
    /// it.</summary>
    public int ActiveModule(IntPtr host, string module, string digest)
    {
        var m = Encoding.UTF8.GetBytes(module);
        var d = Encoding.UTF8.GetBytes(digest);
        fixed (byte* mb = m)
        fixed (byte* db = d)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, int>)_exports["m6h_active_module"])(host, mb,
                (nuint)m.Length, d.Length == 0 ? null : db, (nuint)d.Length);
        }
    }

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
}
