using System;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2, gap 16 &amp; P9: the research window on the host's research session. The rules are in ResearchDesk and ClaimPages,
/// which know no window; this is their host (each call answers at once), and what it asks the window's file dialog for
/// (<see cref="FileDialogs"/>). A path goes from the dialog to the host, and the folder of the last research to a file
/// of its own, and nowhere else.
/// </summary>
internal sealed class ResearchLive : IResearchHost
{
    private readonly HostLibrary _library;
    private readonly IntPtr _host;
    private readonly AdapterSeat _seat;
    private readonly ResearchPane _pane;
    private readonly ClaimPageView? _view;
    private bool _shut;
    public ResearchDesk Desk { get; }

    public ResearchLive(AdapterSeat seat, HostLibrary library, ResearchPane pane, ClaimPageView? view = null)
    {
        (_seat, _library, _host, _pane, _view) = (seat, library, seat.Host, pane, view);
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
        if (_view is { } claimView)
        {
            // Frame.Put freed the old pane that ShellChrome wired; wire this owned pane and the claim part here.
            pane.Command += RunPane;
            claimView.Command += RunView;
            claimView.Bind(Desk);
            _seat.Frame.OnLook(claimView.Dress);
        }
    }

    // The name that the folder of the last research is kept under.
    private const string Last = "research";

    private void RunPane(string row, string? argument) => _seat.Run(row, argument, UserEvent.Click("research pane"));
    private void RunView(string row, string? argument, UserEvent asked) => _seat.Run(row, argument, asked);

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
            case ResearchDesk.CloseAction: _view?.Settle(); Desk.Close(); break;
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

    public string? Unavailable(string row, string? argument)
    {
        if (ShellAdapters.Surfaces.Refuses(Surfaces.Analysis, row, argument) is { } mainOnly) return mainOnly;
        if (row is ResearchRows.Open or ResearchRows.Copy && Desk.Phase == DeskPhase.Open) return null;
        if (Desk.Unavailable(row) is { } deskWhy) return deskWhy;
        if (row == ClaimRows.Edit && Desk.Claims is { } claims) return claims.Edit(argument).Why;
        return null;
    }

    public void Execute(string row, string? argument, UserEvent? asked = null)
    {
        if (ShellAdapters.Surfaces.Refuses(Surfaces.Analysis, row, argument) is { } mainOnly)
        {
            _seat.Frame.Say("Research: " + mainOnly, true);
            return;
        }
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
        else if (row == ClaimRows.Make)
        {
            ExecuteMake(argument, asked);
        }
        else if (row == ClaimRows.Edit)
        {
            ExecuteEdit(argument, asked);
        }
        else if (_view != null && ClaimView.Of(row, argument) is { } targetTab)
        {
            if (targetTab == ClaimTab.Claims)
            {
                _view.ShowTab(ClaimTab.Claims);
            }
            else
            {
                string? forward = targetTab == ClaimTab.Archive ? null : argument;
                var (done, words) = model.Execute(row, forward);
                _seat.Frame.Say(words, !done);
                _view.ShowTab(targetTab);
            }
        }
        else if (_view != null && row == ResearchRows.Claims && !string.IsNullOrWhiteSpace(argument) && Desk.Claims is { } own && own.Has(argument.Trim()))
        {
            _view.Settle();
            own.Open(argument.Trim());
            _view.ShowTab(ClaimTab.Claims);
        }
        else if (model.Exported(row, argument) is { } export)
        {
            Choose(row, FileAsk.Save, "Save", files => Desk.Export(row, export.Subject, files[0], FileDialogs.Files.DialogConfirmed), export.File);
        }
        else
        {
            var (done, words) = model.Execute(row, argument);
            _seat.Frame.Say(words, !done);
            if (done && row == ResearchRows.Claims && _view != null) _view.ShowTab(ClaimTab.Archive);
        }
        // As with the sample: a research row that is run from another layout brings its pane into view.
        if (!(_view?.IsVisibleInTree() ?? _pane.IsVisibleInTree())) _seat.Run("workspace.set", "layout:analyse", null);
    }

    private void ExecuteMake(string? argument, UserEvent? asked)
    {
        if (Desk.Claims is not { } claims) return;
        if (asked == null) { _seat.Frame.Say("Research: " + SessionGate.SolverOnly, true); return; }
        _view?.Settle();
        string words = (argument ?? "").Trim();
        if (words.Equals(ClaimView.FileWord, StringComparison.OrdinalIgnoreCase))
        {
            Choose(ClaimRows.Make, FileAsk.Open, "Claim from file", files => MakeFromFile(files[0], asked));
            return;
        }
        if (words.StartsWith(ClaimView.ExampleWord, StringComparison.OrdinalIgnoreCase))
        {
            _seat.Frame.Say("Research: " + RowWords.NotBuilt, true);
            return;
        }
        claims.New(asked, words);
        _view?.ShowTab(ClaimTab.Claims);
        _view?.FocusSentence();
    }

    private void MakeFromFile(string path, UserEvent asked)
    {
        if (Desk.Claims is not { } claims) return;
        try
        {
            byte[] bytes = File.ReadAllBytes(path);
            ClaimOrigin.File origin = ClaimOrigin.Of(path, bytes);
            claims.New(asked, "", origin);
            _view?.ShowTab(ClaimTab.Claims);
            _view?.FocusSentence();
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            _seat.Frame.Say("Research: the file could not be read", true);
        }
    }

    private void ExecuteEdit(string? argument, UserEvent? asked)
    {
        if (Desk.Claims is not { } claims) return;
        if (asked == null) { _seat.Frame.Say("Research: " + SessionGate.SolverOnly, true); return; }
        _view?.Settle();
        var (id, act, why) = claims.Edit(argument);
        if (why != null) { _seat.Frame.Say("Research: " + why, true); return; }
        if (act == ClaimPages.PictureAct) { _seat.Frame.Say("Research: " + RowWords.NotBuilt, true); return; }
        if (claims.Do(id, act, asked) is { } refused) _seat.Frame.Say("Research: " + refused, true);
        _view?.ShowTab(ClaimTab.Claims);
    }

    public void Step(double seconds)
    {
        Desk.Step(seconds);
        if (Desk.Claims is { } claims)
        {
            claims.Shown(_view?.ClaimsShown ?? false);
            claims.Step(seconds);
        }
        _view?.Step();
    }

    public void Shut()
    {
        _view?.Settle();
        _pane.Asked -= Act;
        if (_view is { } claimView)
        {
            _pane.Command -= RunPane;
            claimView.Command -= RunView;
            _seat.Frame.OffLook(claimView.Dress);
            claimView.Detach();
        }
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
