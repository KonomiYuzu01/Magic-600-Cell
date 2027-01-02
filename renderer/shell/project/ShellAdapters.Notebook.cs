using System;
using System.Linq;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.Editor;

namespace Magic600.Shell;

/// <summary>K2 P7: the part <c>notebook</c> (<see cref="NotebookView"/>): the pages of the open notebooks (<see cref="NotebookField"/>), with the live
/// editor of the window in the script cell in hand, or alone for a script file.</summary>
internal interface INotebookAdapter : IShellAdapter
{
    /// <summary>The part, or null where this window has no live editor. Made once for a frame.</summary>
    IPartControl? Part(ChromeFrame frame);

    /// <summary>Goes to a cell of a notebook that is open or comes now.</summary>
    void ToCell(string file, string cell);

    /// <summary>P7.44: runs an open script by the word of its tab, where its text is checked, is the solver's own and has one command; else it is opened at the
    /// reason. Why it did neither, or null.</summary>
    string? RunScript(string word);

    /// <summary>P7.30: whether the cells of the notebook in hand that only read wait for the solver, or null where none is.</summary>
    bool? Paused { get; set; }
}

internal static partial class ShellAdapters
{
    public static INotebookAdapter Notebook { get; } = new NotebookAdapter();
}

internal sealed partial class NotebookAdapter : INotebookAdapter, INotebookSeat
{
    private const string NewRow = "file.document.new", OpenRow = "file.document.open";
    private AdapterSeat? _seat;
    private EditorPanel? _panel;
    private NotebookDesk? _desk;
    private NotebookView? _view;
    private NotebookField? _field;
    private NotebookField.Sheet? _was;
    // The cell to go to once its notebook is shown.
    private (string File, string Cell)? _goes;

    public string? Missing => null;

    public IPartControl? Part(ChromeFrame frame)
    {
        if (ShellChrome.SampleOn || !D02.ShellJumble.Solving || ShellAdapters.Editor.Panel is not { } panel) return null;
        _panel = panel;
        _desk = new NotebookDesk(this);
        return _view = new NotebookView(_desk, this, () => frame.Tokens, panel.Live());
    }

    public void Attach(AdapterSeat seat)
    {
        _seat = seat;
        if (_view is not { } view || _panel is not { } panel || ShellAdapters.Services.Now is not { } services) return;
        var field = _field = services.Notebooks;
        field.Reader = text => new NotebookReader(panel.Library, System.Text.Encoding.UTF8.GetBytes(text));
        Runs(seat, panel, field);
        field.Changed += Told;
        field.Edited += ShellAdapters.Lifecycle.ScriptEdited;
        ShellAdapters.Services.Listed += Told;
        panel.Ending = End;
        panel.Place = (ShowsPlace, KeepsPlace);
        panel.RunsCell = () => _desk?.Key("Ctrl+Enter");
        seat.Frame.OnLook(view.Dress);
        Told();
    }

    public void Detach()
    {
        if (_seat is { } seat && _view is { } view)
        {
            ShellAdapters.Services.Listed -= Told;
            seat.Frame.OffLook(view.Dress);
        }
        End();
        (_seat, _panel, _desk, _view, _was, _goes) = (null, null, null, null, null, null);
    }

    // The reader's library ends: no page outlives it.
    private void End()
    {
        if (_field is not { } field) return;
        RunsNoMore();
        _field = null;
        field.Changed -= Told;
        field.Edited -= ShellAdapters.Lifecycle.ScriptEdited;
        field.Close();
    }

    private void Told()
    {
        if (_view is not { } view || !GodotObject.IsInstanceValid(view) || _desk is not { } desk) return;
        if (!ReferenceEquals(_was, _field?.Now)) { _was = _field?.Now; desk.Forget(); _pictures?.Again(); }
        if (_goes is { } goes && _field?.Now is { } now && ShellAdapters.Services.Set.Active.Path == goes.File) { _goes = null; now.Page.Choose(goes.Cell); }
        view.Again();
    }

    public void ToCell(string file, string cell)
    {
        _goes = (file, cell);
        _seat?.Run(OpenRow, file, UserEvent.Click("box"));
        Told();
        _seat?.Frame.ShowPart(Parts.Notebook);
        _view?.Keys();
    }

    // The place in the text of the cell that the live editor shows.
    private CellPlace? ShowsPlace() => _field?.Now is { } now && now.Page.Find(now.Page.Chosen) is { Kind: PageCellKind.Script } cell ? now.Page.Place(cell.Id) : null;
    private void KeepsPlace(string script, CellPlace place) { if (_field?.Now is { } now) now.Page.Put(script[(script.LastIndexOf('\n') + 1)..], place); }

    // ----- what the page asks -----

    private SessionServices? Services => ShellAdapters.Services.Now;
    public NotebookPage? Page => _field?.Now?.Page;
    public bool Script => _field?.Now == null && _field?.Missing == null && ShellAdapters.Services.Shows != null;
    public bool Any => _field?.Now != null || _field?.Missing != null || Script;
    string? INotebookSeat.Missing => _field?.Missing;
    public string Name => _field?.Now != null || _field?.Missing != null ? ShellAdapters.Services.Set.Active.Name : ShellAdapters.Services.Shows?.Name ?? "";
    public string? Stops => _field?.Now?.Why;
    public bool Refused => _field?.Now?.Stops == true;
    public double Clock => _field?.Clock() ?? 0;
    public void Copy() { if (_field is { Now.Refused.Text: { } text } field) field.Copy(text, DisplayServer.ClipboardSet); }
    public void Take() { if (_field is { Now: { } sheet } field) field.Take(sheet); }
    public void New(string kind) => _seat?.Run(NewRow, kind, UserEvent.Click("notebook"));
    public void Made(string text) => ShellAdapters.Editor.Begins(text);
    public void Say(string words, bool warns) => _seat?.Frame.Say(words, warns);

    public void AsNotebook()
    {
        if (ShellAdapters.Services.Shows is not { } script || Services is not { } services) return;
        string text = script.Text, name = script.Name;
        if (services.Done(NewRow, "notebook", UserEvent.Click("notebook")) is { } not) { Say(RowWords.Plain(not) ?? not, true); return; }
        services.Settle();
        if (_field?.Now?.Page is not { Problem: null, Cells.Count: 0 } page) return;
        string module = NotebookDesk.Module(new PageCell("", PageCellKind.Script, "script") { Text = text, Module = System.IO.Path.GetFileNameWithoutExtension(name) });
        if (page.Insert(0, PageCellKind.Script, text, module) is { } why) Say(why.Why, true);
    }

    public void Alone(string cell)
    {
        if (Page?.Find(cell) is not { } of) return;
        // The script's class is the one that the host has for these bytes: the cell's own, and nobody's word makes it better.
        if (ShellAdapters.Services.Fresh(Page.Shown(of.Id)) is { } why) Say(RowWords.Plain(why) ?? why, true);
    }
}
