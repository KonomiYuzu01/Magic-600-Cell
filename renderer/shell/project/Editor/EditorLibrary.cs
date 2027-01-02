using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

namespace Magic600.Shell.Editor;

/// <summary>
/// The shell's editor library (c600_shell_editor.dll, built from renderer/bridge/editor; LP4-3, a draft): the document
/// with EV1's editor services and the editor's user modules with an explicit check and an explicit activation. It runs
/// nothing: the program that <see cref="Activate"/> answers goes to the host library, which runs it. It shares no object
/// with the host library: <see cref="EditorPanel"/> carries the JSON between them. tests/test_renderer_shell.py checks
/// <see cref="Exports"/>, the version and the codes against the Rust source.
/// </summary>
public sealed unsafe class EditorLibrary : IDisposable
{
    /// <summary>The C interface this shell speaks; the library's m6e_abi_version must answer it.</summary>
    public const uint AbiVersion = 6;

    public const int Ok = 0;
    public const int InvalidArgument = 1;
    /// <summary>A service, the module set or a binding refused; <see cref="LastError"/> gives {"code", "detail"}.
    /// </summary>
    public const int Refused = 2;
    /// <summary>The library did not start.</summary>
    public const int RuntimeRefused = 3;
    public const int Poisoned = 6;

    /// <summary><see cref="Create"/>'s units: Godot's columns count scalars (code points).</summary>
    public const uint UnitsUtf8 = 0;
    public const uint UnitsUtf16 = 1;
    public const uint UnitsScalar = 2;

    /// <summary>The library's exports, in the order the Rust source declares them: lib.rs, then notebook.rs.</summary>
    public static readonly IReadOnlyList<string> Exports = new[]
    {
        "m6e_abi_version",
        "m6e_create",
        "m6e_set_text",
        "m6e_edit",
        "m6e_diagnose",
        "m6e_complete",
        "m6e_set_author",
        "m6e_set_modules",
        "m6e_check",
        "m6e_activate",
        "m6e_answer",
        "m6e_last_error",
        "m6e_examples",
        "m6e_destroy",
        "m6e_notebook_open",
        "m6e_notebook_edit",
        "m6e_notebook_text",
        "m6e_notebook_answer",
        "m6e_notebook_last_error",
        "m6e_notebook_close",
    };

    private IntPtr _library;
    private readonly Dictionary<string, IntPtr> _exports;

    private EditorLibrary(IntPtr library, Dictionary<string, IntPtr> exports)
    {
        _library = library;
        _exports = exports;
    }

    /// <summary>
    /// Loads the library from an absolute path, resolves every export and checks the version. A missing export or
    /// another version unloads the library and throws.
    /// </summary>
    public static EditorLibrary Load(string path)
    {
        if (!System.IO.Path.IsPathFullyQualified(path))
        {
            throw new ArgumentException("the editor library needs an absolute path", nameof(path));
        }
        var library = NativeLibrary.Load(path);
        try
        {
            var exports = new Dictionary<string, IntPtr>();
            foreach (var name in Exports)
            {
                if (!NativeLibrary.TryGetExport(library, name, out var address))
                {
                    throw new EntryPointNotFoundException($"the editor library does not export {name}");
                }
                exports[name] = address;
            }
            var version = ((delegate* unmanaged[Cdecl]<uint>)exports["m6e_abi_version"])();
            if (version != AbiVersion)
            {
                throw new NotSupportedException($"the editor library speaks version {version}, the shell {AbiVersion}");
            }
            return new EditorLibrary(library, exports);
        }
        catch
        {
            NativeLibrary.Free(library);
            throw;
        }
    }

    /// <summary>Creates a handle whose document counts positions in <paramref name="units"/>.</summary>
    public int Create(uint units, out IntPtr editor)
    {
        var created = IntPtr.Zero;
        var code = ((delegate* unmanaged[Cdecl]<uint, IntPtr*, int>)_exports["m6e_create"])(units, &created);
        editor = created;
        return code;
    }

    /// <summary>Replaces the buffer; <see cref="Answer"/> gives {"digest"}.</summary>
    public int SetText(IntPtr editor, string text) => WithText(editor, "m6e_set_text", text);

    /// <summary>Replaces [start, end) in the declared units with <paramref name="text"/>.</summary>
    public int Edit(IntPtr editor, ulong start, ulong end, string text)
    {
        var t = Encoding.UTF8.GetBytes(text);
        fixed (byte* tb = t)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, ulong, ulong, byte*, nuint, int>)_exports["m6e_edit"])(
                editor, start, end, t.Length == 0 ? null : tb, (nuint)t.Length);
        }
    }

    /// <summary>
    /// Diagnoses the buffer; <see cref="Answer"/> gives the verdict, the exports, the exported commands with their places
    /// and the diagnostics.
    /// </summary>
    public int Diagnose(IntPtr editor) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6e_diagnose"])(editor);

    /// <summary>Completes at <paramref name="position"/>; <see cref="Answer"/> gives the candidates.</summary>
    public int Complete(IntPtr editor, ulong position) =>
        ((delegate* unmanaged[Cdecl]<IntPtr, ulong, int>)_exports["m6e_complete"])(editor, position);

    /// <summary>Says which copies stand in the place of built-in modules: the host's answer to <see cref="ScriptImports.Ask"/>, or empty for none.</summary>
    public int SetModules(IntPtr editor, string stands) => WithText(editor, "m6e_set_modules", stands);

    /// <summary>
    /// Says who wrote the document: own (the default), forked_built_in with <paramref name="lineage"/> (a JSON array of
    /// module names, the parent first; otherwise empty), imported or unknown. A later check admits its entries in that
    /// class; the host keeps the class of its own (<see cref="HostLibrary.ProgramText"/>).
    /// </summary>
    public int SetAuthor(IntPtr editor, string author, string lineage)
    {
        var a = Encoding.UTF8.GetBytes(author);
        var l = Encoding.UTF8.GetBytes(lineage);
        fixed (byte* ab = a)
        fixed (byte* lb = l)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, nuint, int>)_exports["m6e_set_author"])(
                editor, a.Length == 0 ? null : ab, (nuint)a.Length, l.Length == 0 ? null : lb, (nuint)l.Length);
        }
    }

    /// <summary>
    /// Checks the buffer with every exported command as an entry (every exported function when it has no command);
    /// <see cref="Answer"/> gives the entries, the candidate and its check reference. Nothing activates.
    /// </summary>
    public int Check(IntPtr editor) => ((delegate* unmanaged[Cdecl]<IntPtr, int>)_exports["m6e_check"])(editor);

    /// <summary>
    /// Activates the checked candidate of <paramref name="module"/> when its active version is
    /// <paramref name="expected"/> (32 bytes, or empty for none): the explicit switch. <see cref="Answer"/> gives the
    /// active version's program, for <see cref="HostLibrary.SetProgram"/>.
    /// </summary>
    public int Activate(IntPtr editor, string module, ReadOnlySpan<byte> expected, ReadOnlySpan<byte> candidate,
        ReadOnlySpan<byte> reference)
    {
        if ((expected.Length is not (0 or 32)) || candidate.Length != 32 || reference.Length != 32)
        {
            throw new ArgumentException("a digest is 32 bytes");
        }
        var m = Encoding.UTF8.GetBytes(module);
        fixed (byte* mb = m)
        fixed (byte* eb = expected)
        fixed (byte* cb = candidate)
        fixed (byte* rb = reference)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, byte*, byte*, byte*, int>)_exports["m6e_activate"])(
                editor, mb, (nuint)m.Length, expected.Length == 0 ? null : eb, cb, rb);
        }
    }

    /// <summary>The JSON answer of the last call that gives one.</summary>
    public string Answer(IntPtr editor) => Text(editor, "m6e_answer");

    /// <summary>The reason for the last failed call: {"code", "detail"} after <see cref="Refused"/>.</summary>
    public string LastError(IntPtr editor) => Text(editor, "m6e_last_error");

    /// <summary>The example scripts: a JSON array of {"name", "puzzle", "text"}. It asks no handle, so the worker may have it.</summary>
    public string Examples()
    {
        var call = (delegate* unmanaged[Cdecl]<byte*, uint, uint*, int>)_exports["m6e_examples"];
        uint size = 0;
        call(null, 0, &size);
        var buffer = new byte[size];
        fixed (byte* b = buffer)
        {
            return size > 0 && call(b, size, &size) == Ok ? Encoding.UTF8.GetString(buffer, 0, (int)size - 1) : "[]";
        }
    }

    /// <summary>Frees a handle.</summary>
    public void Destroy(IntPtr editor) => ((delegate* unmanaged[Cdecl]<IntPtr, void>)_exports["m6e_destroy"])(editor);

    /// <summary>Opens the notebook whose file has these bytes. There is a handle also where it answers <see cref="Refused"/>, since the file
    /// does not read.</summary>
    public int NotebookOpen(ReadOnlySpan<byte> file, out IntPtr notebook)
    {
        var opened = IntPtr.Zero;
        int code;
        fixed (byte* fb = file)
        {
            code = ((delegate* unmanaged[Cdecl]<byte*, nuint, IntPtr*, int>)_exports["m6e_notebook_open"])(fb, (nuint)file.Length, &opened);
        }
        notebook = opened;
        return code;
    }

    /// <summary>Makes one edit, whole or not at all; <see cref="NotebookAnswer"/> gives what it changed.</summary>
    public int NotebookEdit(IntPtr notebook, string edit) => WithText(notebook, "m6e_notebook_edit", edit);

    /// <summary>The file as it is now, or empty for a notebook that did not read.</summary>
    public string NotebookText(IntPtr notebook) => Text(notebook, "m6e_notebook_text");

    /// <summary>The JSON answer of the last opening or edit that was made.</summary>
    public string NotebookAnswer(IntPtr notebook) => Text(notebook, "m6e_notebook_answer");

    /// <summary>Why the last call failed: {"cell", "line", "why"} after <see cref="Refused"/>, otherwise plain text.</summary>
    public string NotebookError(IntPtr notebook) => Text(notebook, "m6e_notebook_last_error");

    /// <summary>Frees a notebook's handle.</summary>
    public void NotebookClose(IntPtr notebook) => ((delegate* unmanaged[Cdecl]<IntPtr, void>)_exports["m6e_notebook_close"])(notebook);

    private int WithText(IntPtr editor, string export, string text)
    {
        var t = Encoding.UTF8.GetBytes(text);
        fixed (byte* tb = t)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, int>)_exports[export])(
                editor, t.Length == 0 ? null : tb, (nuint)t.Length);
        }
    }

    private string Text(IntPtr editor, string export)
    {
        var call = (delegate* unmanaged[Cdecl]<IntPtr, byte*, uint, uint*, int>)_exports[export];
        uint size = 0;
        call(editor, null, 0, &size);
        if (size == 0)
        {
            return string.Empty;
        }
        var buffer = new byte[size];
        fixed (byte* b = buffer)
        {
            if (call(editor, b, size, &size) != Ok)
            {
                return string.Empty;
            }
        }
        return Encoding.UTF8.GetString(buffer, 0, (int)size - 1);
    }

    public void Dispose()
    {
        if (_library != IntPtr.Zero)
        {
            NativeLibrary.Free(_library);
            _library = IntPtr.Zero;
        }
    }
}
