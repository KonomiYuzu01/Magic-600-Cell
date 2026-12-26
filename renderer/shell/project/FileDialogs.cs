using System;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2 P4-30: the system's file dialog, for the documents and the research alike. The rules are in <see cref="FileChoice"/>, which
/// knows no window. The dialog has a thread of its own (the engine's native one), so the frames go on; the engine takes its answer
/// between two frames. A path goes from the dialog to who asked, and its folder to one small file of this machine.
/// </summary>
internal static class FileDialogs
{
    private const string Used = "files";

    /// <summary>Where the first dialog opens. Without a folder the system shows the program's own, where nobody's files are.</summary>
    private static string Documents => System.Environment.GetFolderPath(System.Environment.SpecialFolder.MyDocuments);

    /// <summary>The window's one chooser: whoever asks, one dialog stands at a time.</summary>
    public static FileChoice Files { get; } = new(Show, Kept(Used), folder => Keep(Used, folder));

    private static string? Show(FileQuestion question, string? folder, Action<System.Collections.Generic.IReadOnlyList<string>, int> answer)
    {
        if (!DisplayServer.HasFeature(DisplayServer.Feature.NativeDialogFile))
        {
            return FileChoice.NoDialog;
        }
        var mode = question.Ask switch
        {
            FileAsk.Folder => DisplayServer.FileDialogMode.OpenDir,
            FileAsk.OpenMany => DisplayServer.FileDialogMode.OpenFiles,
            FileAsk.Save => DisplayServer.FileDialogMode.SaveFile,
            _ => DisplayServer.FileDialogMode.OpenFile,
        };
        var kinds = question.Kinds.Select(kind => string.Join(",", kind.Endings.Select(end => "*" + end)) + ";" + kind.Words).ToArray();
        var error = DisplayServer.FileDialogShow(question.Title, Directory.Exists(folder) ? folder : Documents, question.Name ?? "", false, mode, kinds,
            Callable.From((bool chosen, string[] paths, int kind) => answer(chosen ? paths : Array.Empty<string>(), kind)));
        return error == Error.Ok ? null : FileChoice.NoDialog;
    }

    /// <summary>The folder that was kept under a name, or null. It lies beside the folder of the customisations, so that a run with
    /// its own folder has its own last folders too.</summary>
    public static string? Kept(string name)
    {
        try { return File.Exists(FileOf(name)) && File.ReadAllText(FileOf(name)).Trim() is { Length: > 0 } folder ? folder : null; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    /// <summary>Keeps a folder under a name. Whether it is kept.</summary>
    public static bool Keep(string name, string folder)
    {
        try { File.WriteAllText(FileOf(name), folder); return true; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
    }

    private static string FileOf(string name) =>
        OverlaySession.ResolveFolder(System.Environment.GetEnvironmentVariable(OverlaySession.FolderVariable), OS.GetUserDataDir()).TrimEnd('/', '\\') + $"-{name}.txt";
}
