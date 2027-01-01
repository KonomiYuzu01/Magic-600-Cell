using System;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2, gap 16: the research window on the host's research session. The rules are in ResearchDesk, which knows no window; this
/// is its host (each call answers at once), and what it asks the window's file dialog for (<see cref="FileDialogs"/>). A path
/// goes from the dialog to the host, and the folder of the last research to a file of its own, and nowhere else.
/// </summary>
internal sealed class ResearchLive : IResearchHost
{
    private readonly HostLibrary _library;
    private readonly IntPtr _host;
    private readonly AdapterSeat _seat;
    private readonly ResearchPane _pane;
    private bool _shut;
    public ResearchDesk Desk { get; }

    public ResearchLive(AdapterSeat seat, HostLibrary library, ResearchPane pane)
    {
        (_seat, _library, _host, _pane) = (seat, library, seat.Host, pane);
        Desk = new ResearchDesk(this, (words, warns) => seat.Frame.Say(words, warns), DisplayServer.ClipboardSet)
        {
            LastFolder = FileDialogs.Kept(Last),
            UnitMode = FileDialogs.InUnit,
            UnitRoot = SessionServices.StartFolder,
            Replaces = (words, yes) => ShellAdapters.Services.Asks(new SolveQuestion(SolveAsks.Row, ResearchRows.Save, QuestionSheet.Replace, new[] { words },
                new[] { QuestionSheet.ReplaceWord, QuestionSheet.StayWord }), () => { if (!_shut) yes(); }, () => { }),
        };
        Desk.Opened += Keep;
        pane.Asked += Act;
        pane.Take(Desk);
    }

    // The name that the folder of the last research is kept under.
    private const string Last = "research";

    private void Keep(string folder)
    {
        if (!FileDialogs.Keep(Last, folder)) _seat.Frame.Say("Research: the folder is not remembered", true);
    }

    private void Act(string action)
    {
        switch (action)
        {
            case ResearchDesk.OpenAction: Choose(ResearchDesk.OpenRow, FileAsk.Folder, "Research folder", files => Desk.Open(files[0], Session(files[0]) == true)); break;
            case ResearchDesk.LastAction: Desk.OpenLast(); break;
            case ResearchDesk.CloseAction: Desk.Close(); break;
            case ResearchDesk.StopAction: Desk.Halt(); break;
            case ResearchDesk.FilesAction: Choose(ResearchDesk.FilesRow, FileAsk.OpenMany, "Files", files => Desk.Add(files)); break;
            case ResearchDesk.AllAction: Desk.AddAll(); break;
            case ResearchDesk.ImportAction:
                if (Desk.Unavailable(ResearchDesk.Import) is { } busy) _seat.Frame.Say("Research: " + busy, true);
                else Choose(ResearchDesk.Import, FileAsk.Open, "Manifest", files => Desk.ImportBy(files[0]));
                break;
            case ResearchDesk.AgainAction when Desk.Model is { } model: Desk.Read(ResearchRows.RowOf(model.Tab)); break;
        }
    }

    // A folder with a session's journal is opened again; the host says what is wrong with any other that is not empty.
    public bool? Session(string folder) => !Directory.Exists(folder) ? null : File.Exists(Path.Combine(folder, "journal")) || File.Exists(Path.Combine(folder, "research", "session"));

    // What the dialog gives is for the opening that it was asked in: after a close it is dropped.
    private void Choose(string row, FileAsk ask, string title, Action<string[]> chosen, string? name = null)
    {
        var opening = Desk.Model;
        Desk.UnitRoot = SessionServices.StartFolder;
        FileDialogs.Ask(_seat, row, new FileQuestion(ask, title, name), files => { if (!_shut && ReferenceEquals(Desk.Model, opening)) chosen(files.ToArray()); }, Desk.PathOf);
    }

    public string? Unavailable(string row, string? argument) => row is ResearchRows.Open or ResearchRows.Copy && Desk.Phase == DeskPhase.Open ? null : Desk.Unavailable(row);

    public void Execute(string row, string? argument)
    {
        Desk.UnitRoot = SessionServices.StartFolder;
        if (row == ResearchDesk.OpenRow)
        {
            if (string.IsNullOrWhiteSpace(argument)) Act(ResearchDesk.OpenAction);
            else Desk.OpenTyped(argument);
        }
        else if (Desk.Model is not { } model) return;
        else if (row == ResearchDesk.FilesRow)
        {
            if (string.IsNullOrWhiteSpace(argument)) Act(ResearchDesk.FilesAction);
            else Desk.AddTyped(argument);
        }
        else if (row == ResearchDesk.Import)
        {
            if (string.IsNullOrWhiteSpace(argument)) Act(ResearchDesk.ImportAction);
            else Desk.ImportTyped(argument);
        }
        else if (model.Exported(row, argument) is { } export) Choose(row, FileAsk.Save, "Save", files => Desk.Export(row, export.Subject, files[0], FileDialogs.Files.DialogConfirmed), export.File);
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
        _shut = true;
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
