using System;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2, gap 16: the research window on the host's research session. The rules are in ResearchDesk, which knows no window; this
/// is its host (each call answers at once), its file dialogs, and the one file that keeps where the last research folder is.
/// A path goes from a dialog to the host and to that file, and nowhere else.
/// </summary>
internal sealed class ResearchLive : IResearchHost
{
    private readonly HostLibrary _library;
    private readonly IntPtr _host;
    private readonly AdapterSeat _seat;
    private readonly ResearchPane _pane;
    private FileDialog? _dialog;
    public ResearchDesk Desk { get; }

    public ResearchLive(AdapterSeat seat, HostLibrary library, ResearchPane pane)
    {
        (_seat, _library, _host, _pane) = (seat, library, seat.Host, pane);
        Desk = new ResearchDesk(this, (words, warns) => seat.Frame.Say(words, warns), DisplayServer.ClipboardSet) { LastFolder = Kept() };
        Desk.Opened += Keep;
        pane.Asked += Act;
        pane.Take(Desk);
    }

    // Beside the folder of the customisations, so that a run with its own folder has its own last research too.
    private static string KeptFile => OverlaySession.ResolveFolder(System.Environment.GetEnvironmentVariable(OverlaySession.FolderVariable), OS.GetUserDataDir()).TrimEnd('/', '\\') + "-research.txt";

    private static string? Kept()
    {
        try { return File.Exists(KeptFile) && File.ReadAllText(KeptFile).Trim() is { Length: > 0 } folder ? folder : null; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    private void Keep(string folder)
    {
        try { File.WriteAllText(KeptFile, folder); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { _seat.Frame.Say("Research: the folder is not remembered", true); }
    }

    private void Act(string action)
    {
        switch (action)
        {
            case ResearchDesk.OpenAction: Choose(FileDialog.FileModeEnum.OpenDir, "Research folder", files => Desk.Open(files[0], Session(files[0]) == true)); break;
            case ResearchDesk.LastAction: Desk.OpenLast(); break;
            case ResearchDesk.CloseAction: Desk.Close(); break;
            case ResearchDesk.StopAction: Desk.Halt(); break;
            case ResearchDesk.FilesAction: Choose(FileDialog.FileModeEnum.OpenFiles, "Files", files => Desk.Add(files)); break;
            case ResearchDesk.ImportAction: Choose(FileDialog.FileModeEnum.OpenFile, "Manifest", files => Desk.ImportBy(files[0])); break;
            case ResearchDesk.AgainAction when Desk.Model is { } model: Desk.Read(ResearchRows.RowOf(model.Tab)); break;
        }
    }

    // A folder with a session's journal is opened again; the host says what is wrong with any other that is not empty.
    public bool? Session(string folder) => !Directory.Exists(folder) ? null : File.Exists(Path.Combine(folder, "journal")) || File.Exists(Path.Combine(folder, "research", "session"));

    // One dialog at a time. What it gives is for the opening that it was asked in: after a close it is dropped.
    private void Choose(FileDialog.FileModeEnum mode, string title, Action<string[]> chosen, string? name = null)
    {
        Dismiss();
        var opening = Desk.Model;
        _dialog = new FileDialog { FileMode = mode, Access = FileDialog.AccessEnum.Filesystem, UseNativeDialog = true, Title = title };
        void Take(string[] files) { if (ReferenceEquals(Desk.Model, opening) && files.Length > 0) chosen(files); }
        _dialog.DirSelected += folder => Take(new[] { folder });
        _dialog.FileSelected += file => Take(new[] { file });
        _dialog.FilesSelected += Take;
        _seat.Frame.AddChild(_dialog);
        if (name != null) _dialog.CurrentFile = name;
        _dialog.PopupCentered(new Vector2I(720, 480));
    }

    private void Dismiss()
    {
        if (GodotObject.IsInstanceValid(_dialog)) _dialog!.QueueFree();
        _dialog = null;
    }

    public string? Unavailable(string row, string? argument) => row is ResearchRows.Open or ResearchRows.Copy && Desk.Phase == DeskPhase.Open ? null : Desk.Unavailable(row);

    public void Execute(string row, string? argument)
    {
        if (Desk.Model is not { } model) return;
        if (row == ResearchDesk.Import) Act(ResearchDesk.ImportAction);
        else if (model.Exported(row, argument) is { } export) Choose(FileDialog.FileModeEnum.SaveFile, "Save", files => Desk.Export(row, export.Subject, files[0]), export.File);
        else
        {
            var (done, words) = model.Execute(row, argument);
            _seat.Frame.Say(words, !done);
        }
        // As with the sample: a research row that is run from another layout brings its pane into view.
        if (!_pane.IsVisibleInTree()) _seat.Run("workspace.set", "layout:analyse", null);
    }

    public void Shut()
    {
        _pane.Asked -= Act;
        Dismiss();
        Desk.Shut();
    }

    private ResearchReply Told(int code) => code == HostLibrary.Ok ? new(_library.Answer(_host), null) : new(null, _library.LastError(_host));
    ResearchReply IResearchHost.Open(string folder, bool again) => Told(_library.OpenResearch(_host, folder, again));
    ResearchReply IResearchHost.Close() => Told(_library.CloseResearch(_host));
    ResearchReply IResearchHost.Grant(string name, string path, bool write) => Told(_library.GrantResearch(_host, name, path, write));
    ResearchReply IResearchHost.Palette() => Told(_library.ResearchPalette(_host));
    ResearchReply IResearchHost.Invoke(string row, string args) => Told(_library.InvokeResearch(_host, row, args));
    ResearchReply IResearchHost.Read(string command, string request) => Told(_library.ReadResearch(_host, command, request));
    ResearchReply IResearchHost.Status() => Told(_library.ResearchStatus(_host));

    ResearchReply IResearchHost.Cancel(ulong job)
    {
        var told = Told(_library.CancelJob(_host, HostLibrary.JobResearch, job, out _));
        // The solve's jobs end by the same call, so the shell looks for another solve after it, whoever's job it was.
        _seat.Follow();
        return told;
    }
}
