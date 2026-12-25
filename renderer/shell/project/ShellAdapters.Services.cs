using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package P3, the session's services: documents, recorder and views. The host's exports are declared in
/// HostLibrary.Services.cs.</summary>
internal interface IServicesAdapter : IShellAdapter
{
    /// <summary>The open documents of the session's store, one set for the window's whole life: it is empty but for the
    /// session while none is open. Sample mode has a set of its own.</summary>
    DocumentSet Set { get; }

    /// <summary>The open solve's texts, for a switch of the solve, or null before the frame stands.</summary>
    ISolveTexts? Solve { get; }

    /// <summary>The gate stands: the documents' rows go through it with what the solver saw, and it asks <see cref="Held"/>.
    /// <paramref name="losses"/> is what the window's other parts would lose at a close.</summary>
    void Follows(SessionGate gate, Func<IReadOnlyList<Loss>> losses);

    /// <summary>Why a step that would leave the field's text behind waits, or null: the session refused a text and the solver has
    /// not chosen yet.</summary>
    string? Held();

    /// <summary>Shows another open document (<see cref="SessionServices.Select"/>).</summary>
    string? Select(string id);

    /// <summary>The one way out: whether the window may close now. It may once the session keeps every text and nothing else would
    /// be lost, or once the solver decided on exactly what the question named. Until then a question stands in the window, and
    /// <paramref name="again"/> closes the window anew after that decision. Another close asks anew and decides nothing.</summary>
    bool Leaves(Action again);

    /// <summary>The main views the window draws now. Called when it changes and once at the start.</summary>
    void Views(bool global, bool local);

    /// <summary>The editor's code field, or null when the editor is gone.</summary>
    void Edits(CodeText? field);

    /// <summary>The solver changed the text of that field.</summary>
    void Typed();

    /// <summary>What the solver chose for a text that the session refused.</summary>
    void Copy();
    void Take();

    /// <summary>Sends a row of the editor's list for the session that the window shows.</summary>
    SentCall Invoke(string row);

    /// <summary>The solver activated a version of a module of their own: <paramref name="digest"/> is the closure that
    /// m6e_activate took. A recording names it with each step of the module.</summary>
    void Activated(string module, string digest);
}

internal static partial class ShellAdapters
{
    public static IServicesAdapter Services { get; } = new ServicesAdapter();
}

/// <summary>
/// The session's services in the window (K2 wiring package P3): it carries the rows of <see cref="SessionServices"/> and is
/// the one place that calls the services' exports.
/// </summary>
internal sealed class ServicesAdapter : IServicesAdapter
{
    private const string OpenRow = "file.document.open", SaveAsRow = "file.document.save_as";
    private AdapterSeat? _seat;
    private SessionGate? _gate;
    private Func<IReadOnlyList<Loss>>? _losses;
    private SessionServices? _services;
    private CodeText? _code;
    private LeaveSheet? _sheet;
    // The question that the solver just decided on, until the close that follows from it.
    private Parting? _decided;

    public string? Missing => null;
    public DocumentSet Set { get; } = SessionServices.Documents();
    public ISolveTexts? Solve { get; private set; }

    public bool Handles(string command, string? argument) => SessionServices.Handles(command);

    public string? Unavailable(string command, string? argument) =>
        _services is { } services ? services.Reason(command, argument) : SessionRows.NoSession;

    public void Follows(SessionGate gate, Func<IReadOnlyList<Loss>> losses)
    {
        (_gate, _losses) = (gate, losses);
        gate.Guard = Held;
    }

    public void Attach(AdapterSeat seat)
    {
        _seat = seat;
        if (ShellChrome.SampleOn || seat.Library is not { } library || seat.Host == IntPtr.Zero)
        {
            return;
        }
        var services = _services = new SessionServices(Set, seat.Feed, new ServiceHost(library, seat, _gate!));
        Solve = new SolveTexts(services);
        Edits(_code);
        services.Said += (refused, words) =>
            seat.Frame.Say(refused == null ? words : $"{seat.Registry.Commands[refused].Label}: {RowWords.Plain(words)}", refused != null);
        // P2's part, at the join of the two branches:
        // ShellAdapters.Lifecycle.Texts(Solve);
    }

    public void Detach() => (_seat, _gate, _services, Solve) = (null, null, null, null);

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_services is not { } services)
        {
            return;
        }
        if (command == OpenRow && services.Searches(argument))
        {
            D02.ShellDocuments.Search(argument!);
            return;
        }
        services.Run(command, argument, asked);
        Show(services, DocumentSet.Handles(command));
    }

    public void Step(ulong adopted)
    {
        if (_services is { } services)
        {
            services.Settle();
            Show(services, false);
        }
    }

    public string? Held() => _services?.Field.Held();

    public string? Select(string id) => _services is { } services ? services.Select(id) : SessionRows.NoSession;

    public bool Leaves(Action again)
    {
        if (_services is not { } services || _seat is not { } seat)
        {
            return true;
        }
        var parting = services.Leave(UserEvent.Click("window close"), _losses!(), _decided);
        _decided = null;
        if (parting.Goes)
        {
            return true;
        }
        if (parting.Mark == null)
        {
            seat.Frame.Say(string.Join(" · ", parting.Words), true);
            return false;
        }
        if (_sheet == null)
        {
            seat.Frame.Overlays.AddChild(_sheet = new LeaveSheet(() => seat.Frame.Tokens));
        }
        _sheet.Ask(parting, seat.Registry.Commands[SaveAsRow].Label, SaveAs, Copy, () =>
        {
            _decided = parting;
            again();
        });
        return false;

        // The line asks for the path; the row's own answer says what became of it.
        void SaveAs(string document)
        {
            if (seat.Frame.Overlays.GetChildren().OfType<CommandPalette>().FirstOrDefault() is { } palette)
            {
                palette.Open();
                palette.Type($"> {SaveAsRow} {document}:");
                palette.Query.CaretColumn = palette.Query.Text.Length;
            }
        }
    }

    public void Views(bool global, bool local) => _services?.ViewsChanged();

    public void Edits(CodeText? field)
    {
        _code = field;
        if (_services is { } services)
        {
            services.Field.Code = field;
        }
        else
        {
            field?.Show(new ScriptView(field.Empty, SessionRows.NoSession, true, false));
        }
    }

    public void Typed() => _services?.Field.Read();

    public void Copy() => _services?.Field.Copy(DisplayServer.ClipboardSet);

    public void Take() => _services?.Take();

    public SentCall Invoke(string row) =>
        _gate?.Send(row, "{}", UserEvent.Click("editor list")) ?? new SentCall(SentState.NotSent, Why: SessionRows.NoSession);

    public void Activated(string module, string digest) => _services?.Activated(module, digest);

    private static void Show(SessionServices services, bool forward)
    {
        if (services.TakeChange())
        {
            D02.ShellDocuments.Refresh(forward);
            D02.ShellSession.Recorded();
        }
    }

    /// <summary>The host behind <see cref="SessionServices"/>.</summary>
    private sealed class ServiceHost : IServiceHost
    {
        private readonly HostLibrary _library;
        private readonly IntPtr _host;
        private readonly AdapterSeat _seat;
        private readonly SessionGate _gate;

        public ServiceHost(HostLibrary library, AdapterSeat seat, SessionGate gate) => (_library, _host, _seat, _gate) = (library, seat.Host, seat, gate);

        public string? Prepare() => _seat.Prepare();

        public (bool Taken, string Answer, string Why) Services() => Take("m6h_services", _library.Services(_host));

        public (bool Taken, string Answer, string Why) OpenFolder(string folder) => Take("m6h_open_folder", _library.OpenFolder(_host, folder));

        public (bool Taken, string Answer, string Why) Documents() => Take("m6h_documents", _library.Documents(_host));

        public (bool Taken, string Answer, string Why) Document(string document) => Take("m6h_document", _library.Document(_host, document));

        public (bool Taken, string Answer, string Why) Edit(string expect, string contents)
        {
            var code = _library.EditDocumentOn(_host, expect, contents, out var answer);
            return Done("m6h_edit_document_on", code) with { Answer = answer };
        }

        public (bool Taken, string Answer, string Why) ActiveModule(string module, string digest) =>
            Done("m6h_active_module", _library.ActiveModule(_host, module, digest));

        public (bool Taken, string Answer, string Why) Views() => Take("m6h_views", _library.Views(_host));

        public (bool Taken, string Answer, string Why) Result(string command, string request, string digest) =>
            Take("m6h_job_result", _library.JobResult(_host, command, request, digest));

        public SentCall Send(string row, string args, UserEvent? asked, string expect) => _gate.Send(row, args, asked, expect);

        // The answer is read at once: the next call replaces it.
        private (bool Taken, string Answer, string Why) Take(string call, int code) =>
            code == HostLibrary.Ok ? (true, _library.Answer(_host), "") : Done(call, code);

        // A call that has no answer of its own: the last one is another call's and is not read.
        private (bool Taken, string Answer, string Why) Done(string call, int code)
        {
            if (code == HostLibrary.Ok)
            {
                return (true, "", "");
            }
            var why = _library.LastError(_host);
            GD.PushWarning($"{call}: {code}: {why}");
            return (false, "", why);
        }
    }
}

/// <summary>What closing the window would lose: a sheet inside the window in the form of the consent sheet, with each thing by its
/// name and what can be done for it beside it. Leaving the sheet keeps the window.</summary>
internal sealed partial class LeaveSheet : ChromeOverlay
{
    public const string Title = "Close the window?", Lost = "This would be lost:", StayWord = "Cancel", LeaveWord = "Close";

    public LeaveSheet(Func<TokenSet> tokens) : base(tokens, .36f, .18f) => Name = "LeaveSheet";

    public void Ask(Parting parting, string saveAs, Action<string> saves, Action copies, Action leaves)
    {
        foreach (var child in Panel.GetChildren())
        {
            Panel.RemoveChild(child);
            child.QueueFree();
        }
        var column = new VBoxContainer();
        Panel.AddChild(column);
        column.AddChild(ChromeWidgets.Text(Title, "TitleLabel", true));
        foreach (var words in parting.Losses.Count > 0 ? parting.Words.Append(Lost) : parting.Words)
        {
            column.AddChild(Line(words));
        }
        foreach (var loss in parting.Losses)
        {
            var row = new HBoxContainer();
            row.AddChild(Line(loss.Words));
            if (loss.SaveAs is { } document)
            {
                row.AddChild(Answer(saveAs, () => saves(document)));
            }
            if (loss.Copies)
            {
                row.AddChild(Answer(ScriptField.CopyLabel, copies));
            }
            column.AddChild(row);
        }
        column.AddChild(new HSeparator());
        var answers = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.End };
        column.AddChild(answers);
        var stay = Answer(StayWord, () => { });
        answers.AddChild(stay);
        answers.AddChild(Answer(LeaveWord, leaves));
        Open();
        stay.GrabFocus();
    }

    public override bool Key(string key)
    {
        if (key != "Escape")
        {
            return false;
        }
        Close();
        return true;
    }

    private static Label Line(string words)
    {
        var line = ChromeWidgets.Text(words);
        line.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        line.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        return line;
    }

    // Each answer ends the question first: what it does may ask another one.
    private Button Answer(string word, Action does)
    {
        var button = ChromeWidgets.Tool(word, word);
        button.Name = "Leave" + word.Replace(" ", "", StringComparison.Ordinal);
        button.FocusMode = FocusModeEnum.All;
        button.Pressed += () =>
        {
            Close();
            does();
        };
        return button;
    }
}

public partial class Shell
{
    (bool Taken, ulong Job, string? Why) ISessionHost.InvokeOn(string row, string args, string expect)
    {
        var library = _hostLibrary!;
        _command = null;
        if (library.InvokeOn(_host, expect, row, args, out var job) != HostLibrary.Ok)
        {
            return (false, 0, library.LastError(_host));
        }
        var answer = library.Answer(_host);
        if (ServiceAnswers.IsStale(answer))
        {
            return (false, 0, SessionGate.Changed);
        }
        _command = CommandReceipt.CommandOf(answer);
        return (true, job, null);
    }

    /// <summary>What a close of the window would lose beside the documents (K2 P3): each part of the window adds its own here, by
    /// name. A view's job makes only a picture.</summary>
    private IReadOnlyList<Loss> Losses()
    {
        var lost = new List<Loss>();
        if (repairPreview is { Pending: true })
        {
            lost.Add(new Loss("A preview that is not committed"));
        }
        if (_chrome is { } chrome)
        {
            lost.AddRange(chrome.Feed.Jobs.Live.Where(job => job.Owner != "view").Select(job =>
                new Loss("A running job: " + (job.Row is { } row && chrome.Registry.Commands.TryGetValue(row, out var command) ? command.Label : $"{job.Owner} job {job.Job}"))));
        }
        if (D02.ShellJumble.TuningHost is { } tuning && IsInstanceValid(tuning) && tuning.Model.Pending)
        {
            lost.Add(new Loss("A change of the appearance that was tried and not saved"));
        }
        return lost;
    }
}
