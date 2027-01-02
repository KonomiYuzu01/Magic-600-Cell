using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static ModulesAdapter Modules { get; } = new();
}

/// <summary>
/// The list of the program's modules and the solver's own copies of them (K2 gap 26w). Every decision is <see cref="ModuleDesk"/>'s; the
/// adapter joins it to the host, the editor's field, the save of a script and the customisations' preview. Its one row opens the list.
/// </summary>
internal sealed class ModulesAdapter : IShellAdapter, IModulesWindow
{
    private AdapterSeat? _seat;
    private OwnModulesSheet? _sheet;
    private ModuleDesk? _desk;

    public string? Missing => null;
    public bool Handles(string command, string? argument) => command is OwnModules.OpenRow or OwnModules.SaveRow or OwnModules.PackageRow or OwnTools.RunRow or OwnTools.ShowRow or OwnTools.StageRow or OwnTools.PauseRow;
    // In safe mode the window lays nothing, so there is no list either.
    public string? Unavailable(string command, string? argument) => ShellAdapters.Overlay.Session.Off
        ?? (command == OwnTools.PauseRow && ShellAdapters.Notebook.Paused == null ? "no notebook is in hand" : command is OwnModules.SaveRow or OwnTools.StageRow && ShellAdapters.Editor.Panel?.InHand == null ? "no script is open in the editor" : command is OwnTools.RunRow or OwnTools.ShowRow && string.IsNullOrWhiteSpace(argument) ? "type a name in the finder" : null);

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (asked == null) { Say(SessionGate.SolverOnly, true); return; }
        if (command == OwnModules.SaveRow) { ShellAdapters.Editor.Panel?.SaveToLibrary(); return; }
        if (command == OwnTools.PauseRow) { ShellAdapters.Notebook.Paused = ShellAdapters.Notebook.Paused != true; return; }
        if (command == OwnTools.StageRow) { Stage(); return; }
        if (command == OwnTools.RunRow) { if (ShellAdapters.Notebook.RunScript(argument ?? "") is { } not) Say(not, true); return; }
        if (command == OwnTools.ShowRow)
        {
            if ((ShellAdapters.Editor.Panel is { } panel ? panel.Tools.Choose(argument) : SessionRows.NoSession) is { } none) Say(none, true); else _seat?.Frame.ShowPart(Parts.ScriptPanel);
            return;
        }
        if (command == OwnModules.PackageRow) { Package(argument); return; }
        _sheet?.Show(_desk?.List, Samples);
        _desk?.Look();
    }

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || ShellAdapters.Overlay.Session.Off != null) return;
        (_seat, _desk, _sheet) = (seat, new ModuleDesk(this), new OwnModulesSheet(() => seat.Frame.Tokens));
        _sheet.Pressed += _desk.Press;
        _sheet.Package += () => { _sheet?.Close(); Package(null); };
        _desk.Changed += () => { _sheet?.Refresh(_desk?.List, Samples); Safe.Raise(Changed); };
        seat.Frame.Overlays.AddChild(_sheet);
    }

    // The examples of the puzzle that is open now: the other one's do not run there.
    private IReadOnlyList<ModuleLine> Samples =>
        OwnModules.Samples(ShellAdapters.Editor.Examples, _seat?.Feed.Last?.Moment is { Mode: SolveCrossing.JumbleOn });

    /// <summary>The list as it was read last, for the shelf of the tools, and the question for it.</summary>
    public ModuleList? List => _desk?.List;
    public void Look() => _desk?.Look();
    /// <summary>The list was read anew: what the editor says of its text may be another thing now.</summary>
    public event Action? Changed;

    /// <summary>What a text is in the solver's library (P7.34). The list is asked for once by this; every save and press reads it anew.</summary>
    public string Line(string text, string digest)
    {
        if (_desk is not { } desk || OwnModules.NameOf(text) == null) return "";
        if (desk.List == null && !_looked) { _looked = true; desk.Look(); }
        return desk.List is { } list ? OwnLibrary.Line(list.Library, text, digest) : "";
    }

    /// <summary>Shows a stage in the third view: by its name and its text, and why not, or null. The pane of P10 takes its place once it is there.</summary>
    public Func<string, string, string?> ThirdView { get; set; } = (name, text) => ShellAdapters.Own.Show(name, text);

    /// <summary>P7.46: the stage that the text in hand describes.</summary>
    public void Stage()
    {
        if (ShellAdapters.Editor.Panel?.InHand is not { } text) return;
        if (ThirdView(OwnModules.NameOf(text) ?? "stage", text) is { } why) Say(RowWords.Plain(why) ?? why, true);
    }

    public void Save(string text) => _desk?.Save(text);
    /// <summary>Runs <paramref name="runs"/> once the solver's consent for the open script of another author stands (P7.40).</summary>
    public void Consent(string digest, Action runs) => _desk?.Script(digest, runs);

    private QuestionSheet? _asks;
    void IModulesWindow.Consents(ConsentAsk ask, Action agrees)
    {
        if (_seat is not { } seat) return;
        _sheet?.Close();
        if (_asks == null) seat.Frame.Overlays.AddChild(_asks = new QuestionSheet(() => seat.Frame.Tokens));
        _asks.Ask(ConsentAsk.Question, ask.Lines(), [], new(ConsentAsk.AgreeWord, agrees), null, ConsentAsk.DeclineWord);
    }

    void IModulesWindow.Withdrawn(string digest)
    {
        ShellAdapters.Views.Withdrawn();
        ShellAdapters.Own.Withdrawn(digest);
        ShellAdapters.Editor.Panel?.Withdrawn();
    }

    // P7.38: one local file. What it is, the host says; nothing of it runs here.
    private const long Most = 2 << 20;
    private void Package(string? path)
    {
        if (_seat is not { } seat) return;
        if (path == null) { FileDialogs.Ask(seat, OwnModules.PackageRow, new FileQuestion(FileAsk.Open, OwnModules.PackageTitle, null, new FileKind("Packages", ".json"), new FileKind("All files", ".*")), files => { if (files.Count > 0) Package(files[0]); }); return; }
        try
        {
            if (new System.IO.FileInfo(path).Length > Most) { Say($"{System.IO.Path.GetFileName(path)} has more than 2 MiB, so it is no package.", true); return; }
            _desk?.Package(System.IO.File.ReadAllText(path));
        }
        catch (Exception error) when (error is System.IO.IOException or UnauthorizedAccessException or ArgumentException or NotSupportedException) { Say($"{System.IO.Path.GetFileName(path)} cannot be read.", true); }
    }

    /// <summary>P11.9: notifies Settings when the list of modules and consents refreshes.</summary>
    public event Action? Changed;

    /// <summary>P11.9: active consents for packages of others, or why they cannot be listed.</summary>
    public (IReadOnlyList<Consent>? All, string? Why) Consents()
    {
        if (ShellAdapters.Overlay.Session.Off is { } off) return (null, off);
        if (_desk == null) return (null, SessionRows.NoSession);
        return _desk.List == null ? (Array.Empty<Consent>(), null) : (_desk.List.Consents, null);
    }

    /// <summary>P11.9: withdraws one consent via m6h_overlay_copies on the solver's press.</summary>
    public string? Withdraw(Consent consent, UserEvent? asked)
    {
        if (asked == null) return SessionGate.SolverOnly;
        if (ShellAdapters.Overlay.Session.Off is { } off) return off;
        if (_desk == null) return SessionRows.NoSession;
        string? immediate = null;
        _desk.Withdraw(consent, why => immediate = why);
        return immediate;
    }

    /// <summary>The program's own modules by their names, for a field that names one (P4.8). They are asked for once.</summary>
    public IReadOnlyList<string> Names()
    {
        if (_desk is not { } desk) return [];
        if (desk.List is null && !_looked) { _looked = true; desk.Look(); }
        return desk.List?.Lines.Where(line => !line.Under && line.Presses.Any(press => press.Module == line.Name)).Select(line => line.Name).ToArray() ?? [];
    }
    private bool _looked;

    public void Step(ulong adopted) => _desk?.Step();
    public void Detach() => (_seat, _desk, _sheet, _looked, _asks) = (null, null, null, false, null);

    /// <summary>The solver's press on "Keep as" in the editor. <paramref name="lineage"/> is what the host says that the text is a copy
    /// of, as a JSON array.</summary>
    public void Keep(string lineage) => _desk?.Keep(JsonSerializer.Deserialize<string[]>(lineage) ?? []);

    (string? Answer, string? Why) IModulesWindow.Ask(string request)
    {
        if (_seat is not { Library: { } library } seat) return (null, SessionRows.NoSession);
        // A request ends the keys on their way, and one of them may open another solve. To go over to it asks the host again, so what
        // this call answered is taken first.
        var taken = library.OverlayCopies(seat.Host, request) == HostLibrary.Ok;
        var told = taken ? library.Answer(seat.Host) : RowWords.Plain(library.LastError(seat.Host));
        seat.Follow();
        return taken ? (told, null) : (null, told);
    }

    string? IModulesWindow.Opening => _seat?.Feed.Last?.Opening;
    string? IModulesWindow.Script => ShellAdapters.Services.Shows?.Held?.Text;
    IReadOnlyList<(string Name, string Text)> IModulesWindow.Scripts =>
        ShellAdapters.Services.Set.Documents.Where(one => one.Kind == DocumentKind.Script && one.Held?.Text != null).Select(one => (one.Name, one.Held!.Text!)).ToArray();

    string? IModulesWindow.Fresh(string text)
    {
        var why = ShellAdapters.Services.Fresh(text);
        if (why == null) _sheet?.Close();
        return why;
    }

    string? IModulesWindow.Own(string text)
    {
        var why = ShellAdapters.Services.Fresh(text, () => ShellAdapters.Editor.Own(text));
        if (why == null)
        {
            _sheet?.Close();
        }
        return why;
    }

    void IModulesWindow.Save(Action<string?> then) => ShellAdapters.Services.Save(then);

    void IModulesWindow.Prepare(string request, string name, IReadOnlyList<string> scripts)
    {
        // The preview stands in the frame, which the list covers.
        _sheet?.Close();
        ShellAdapters.Overlay.Session.PrepareModule(request, name, scripts);
    }

    public void Say(string words, bool warns) => _seat?.Frame.Say(words, warns);
}
