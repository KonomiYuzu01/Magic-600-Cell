using System;
using System.Text;
using Magic600.Chrome;

namespace Magic600.Shell.Editor;

/// <summary>
/// One open notebook of the editor library (renderer/bridge/editor/src/notebook.rs), as <see cref="NotebookPage"/> asks for it. The library
/// must stay loaded until this is disposed.
/// </summary>
internal sealed class NotebookReader : INotebookReader
{
    private readonly EditorLibrary _library;
    private IntPtr _notebook;

    /// <summary>Opens the file with these bytes, also one that does not read: <see cref="Opened"/> then says why.</summary>
    public NotebookReader(EditorLibrary library, ReadOnlySpan<byte> file)
    {
        _library = library;
        Opened = Told(library.NotebookOpen(file, out _notebook));
    }

    public NotebookAnswer Opened { get; }

    public NotebookAnswer Edit(string edit) => Told(_library.NotebookEdit(_notebook, edit));

    /// <summary>Null where there is no file to save: an empty text is never one.</summary>
    public string? Text => _library.NotebookText(_notebook) is { Length: > 0 } text ? text : null;

    private NotebookAnswer Told(int code) => code switch
    {
        EditorLibrary.Ok => new NotebookAnswer(_library.NotebookAnswer(_notebook), null),
        EditorLibrary.Refused => new NotebookAnswer(null, NotebookProblem.Read(_library.NotebookError(_notebook))),
        // Nothing was made, and the page keeps what was typed.
        _ => new NotebookAnswer(null, new NotebookProblem(null, 1, "the notebook's reader stopped: " + _library.NotebookError(_notebook))),
    };

    public void Dispose()
    {
        _library.NotebookClose(_notebook);
        _notebook = IntPtr.Zero;
    }
}
