using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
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
    public static FileChoice Files { get; } = new(Show, PracticeWindow.Own ? null : Kept(Used), folder => { if (!PracticeWindow.Own) Keep(Used, folder); });

    // W4.12: a practice copy's window begins where the copy has its own files, and keeps no last folder for the program.
    private static string? CopyFiles => PracticeWindow.Own && ShellAdapters.Lifecycle.Open.Folder is { } copy && SessionServices.CopyFolders(copy) is { Length: > 0 } own
        ? Path.Combine(copy, "files", own.Length == 1 ? own[0] : "") : null;

    /// <summary>Asks for files for a row. Where no dialog shows, the row's own line in the palette takes the path.</summary>
    public static void Ask(AdapterSeat seat, string row, FileQuestion question, Action<IReadOnlyList<string>> chosen, Func<string, bool, (string? Path, string? Why)>? resolve = null)
    {
        if (Files.Ask(question, chosen) is not { } why) return;
        seat.Frame.Say(why, true);
        if (why == FileChoice.NoDialog) seat.Frame.Overlays.GetChildren().OfType<CommandPalette>().FirstOrDefault()?.Open(new TypedPath(row, question, chosen, SessionServices.StartFolder, resolve));
    }

    /// <summary>Whether the window runs inside a solver-agent unit, where no native file dialog may open.</summary>
    public static bool InUnit => System.Environment.GetEnvironmentVariable(UnitSignals.Variable) == "1";

    private static string? Show(FileQuestion question, string? folder, Action<IReadOnlyList<string>, int> answer)
    {
        // A unit's solver sees only the program's window, and the system's dialog would show the person's own folders.
        if (!DisplayServer.HasFeature(DisplayServer.Feature.NativeDialogFile) || System.Environment.GetEnvironmentVariable(UnitSignals.Variable) == "1")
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
        var error = DisplayServer.FileDialogShow(question.Title, Directory.Exists(folder) ? folder : CopyFiles ?? Documents, question.Name ?? "", false, mode, kinds,
            Callable.From((bool chosen, string[] paths, int kind) => answer(chosen ? paths : Array.Empty<string>(), kind)));
        return error == Error.Ok ? null : FileChoice.NoDialog;
    }

    /// <summary>Whether the window can go now, or goes once the dialog is gone (<see cref="FileChoice.Leaves"/>).</summary>
    public static bool Leaves(Action again) => Files.Leaves(again, Close, step => ((SceneTree)Engine.GetMainLoop()).CreateTimer(.1).Timeout += step);

    // WM_CLOSE, posted, to the system dialogs of this process that are seen: the file dialog and its own question over it.
    private static bool Close()
    {
        var there = false;
        for (IntPtr at = 0; (at = FindWindowExW(0, at, "#32770", null)) != 0;)
            if (GetWindowThreadProcessId(at, out var process) != 0 && process == System.Environment.ProcessId && IsWindowVisible(at)) there |= PostMessageW(at, 0x0010, 0, 0);
        return there;
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string name, string? title);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr window);

    [DllImport("user32.dll")]
    private static extern bool PostMessageW(IntPtr window, uint message, IntPtr wide, IntPtr data);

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
