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

    /// <summary>The question of a log's import into the open solve, one for the window's whole life. Sample mode has one of its
    /// own.</summary>
    LogImport Question { get; }

    /// <summary>The open solve's texts, for a switch of the solve, or null before the frame stands.</summary>
    ISolveTexts? Solve { get; }

    /// <summary>The gate stands: the documents' rows go through it with what the solver saw, and it asks <see cref="Held"/>.
    /// <paramref name="losses"/> is what the window would lose beside the documents, at a close (true) or at a switch of the solve.
    /// </summary>
    void Follows(SessionGate gate, Func<bool, IReadOnlyList<Loss>> losses);

    /// <summary>What <see cref="Follows"/> was given, as it is now.</summary>
    IReadOnlyList<Loss> AtStake(bool closes);

    /// <summary>Why a step that would leave the field's text behind waits, or null: the session refused a text and the solver has
    /// not chosen yet.</summary>
    string? Held();

    /// <summary>Shows another open document (<see cref="SessionServices.Select"/>).</summary>
    string? Select(string id);

    /// <summary>The one way out: whether the window may close now. The solver is asked about what would be lost before anything is
    /// done, and it may close once they decided on that and the session keeps every text. Until then a question stands in the window, and
    /// <paramref name="again"/> closes the window anew after that decision. Another close asks anew and decides nothing. A
    /// measured run asks nobody (<see cref="ILifecycleAdapter.Passes"/>).</summary>
    bool Leaves(Action again);

    /// <summary>A question of the lifecycle about a row that gives unsaved texts up (<see cref="SolveQuestion.Texts"/>), in the
    /// sheet that a close asks in. <paramref name="yes"/> runs at the press of its yes, and <paramref name="left"/> once it is left
    /// in any other way.</summary>
    void Asks(SolveQuestion question, Action yes, Action left);

    /// <summary>The window goes over to another solve. The question that stands is about the earlier one, and so is what the
    /// solver decided on it.</summary>
    void Switched();

    /// <summary>The window loses the front (<see cref="SessionServices.KeepNow"/>).</summary>
    void LeavesFront();

    /// <summary>The main views the window draws now. Called when it changes and once at the start.</summary>
    void Views(bool global, bool local);

    /// <summary>The editor's code field, or null when the editor is gone.</summary>
    void Edits(CodeText? field);

    /// <summary>The solver changed the text of that field.</summary>
    void Typed();

    /// <summary>The open script that the field shows as the session has it, or null (<see cref="ScriptField.Shows"/>).</summary>
    Document? Shows { get; }

    /// <summary>What the field shows, by its id: the same, or the cell of a notebook.</summary>
    string? Script { get; }

    /// <summary>A new script with a text that the host gave (<see cref="ScriptField.Fresh"/>): null, or why there is none.</summary>
    string? Fresh(string text, Action? own = null);

    /// <summary>Saves the field's script as the rows do, where it is not saved. <paramref name="then"/> gets null once it is, or why it
    /// is not; it is not called after a file dialog that the solver left.</summary>
    void Save(Action<string?> then);

    /// <summary>What the solver chose for a text that the session refused.</summary>
    void Copy();
    void Take();

    /// <summary>Sends a row of the editor's list for the session that the window shows.</summary>
    SentCall Invoke(string row);

    /// <summary>The host took a version of a module of the solver's own (m6h_set_program). It names the version with each step
    /// of the module that a recording takes.</summary>
    void Activated();

    /// <summary>Whether the window has the documents of the open session as they are now.</summary>
    bool Read { get; }

    /// <summary>The services of the open window, for the parts that show its documents (P7), or null before the frame stands.</summary>
    SessionServices? Now { get; }

    /// <summary>The documents, the box or one of their texts changed.</summary>
    event Action? Listed;
}

internal static partial class ShellAdapters
{
    public static IServicesAdapter Services { get; } = new ServicesAdapter();

    /// <summary>The solver's texts that wait for the session, of every part of the window.</summary>
    public static Unsent Unsent => OfTheWindow.Unsent;
    // Whichever adapter is made first finds it.
    private static class OfTheWindow { internal static readonly Unsent Unsent = new(); }

    /// <summary>What the solver typed or records and the session does not have: a close loses it, and so does another solve.</summary>
    public static IReadOnlyList<Loss> Typed() =>
        Draft.Unentered.Concat(Record.Unsaved).Concat(Filters.Unentered).Select(one => new Loss(one.Name, Of: one.Of)).Concat(Macros.Recording is { } recording ? new[] { new Loss(recording.Name, Of: recording.Of) } : Array.Empty<Loss>())
            .Concat((Rail.Plan?.Unsaved ?? []).Select(one => new Loss(one.Name, Of: $"{one.Name}: {one.Words}"))).ToArray();
}

/// <summary>
/// The session's services in the window (K2 wiring package P3): it carries the rows of <see cref="SessionServices"/> and is
/// the one place that calls the services' exports.
/// </summary>
internal sealed class ServicesAdapter : IServicesAdapter
{
    private const string OpenRow = "file.document.open", SaveAsRow = "file.document.save_as", CloseRow = "file.document.close";
    private AdapterSeat? _seat;
    private SessionGate? _gate;
    private Func<bool, IReadOnlyList<Loss>>? _losses;
    private SessionServices? _services;
    private CodeText? _code;
    private QuestionSheet? _sheet;
    private MacroFilesSheet? _macroSheet;
    // The question that the solver just decided on, until the close that follows from it.
    private Parting? _decided;

    public string? Missing => null;
    public DocumentSet Set { get; } = SessionServices.Documents();
    public LogImport Question { get; } = new();
    public ISolveTexts? Solve { get; private set; }

    public bool Handles(string command, string? argument) => SessionServices.Handles(command) && !ShellAdapters.Third.Handles(command, argument);

    // Beside the services' own rows the window brings Escape here while the question of an import stands. Escape closes that
    // question, once no overlay is open, and does nothing else then.
    bool IShellAdapter.Handles(string command, string? argument) => Handles(command, argument) || Escapes(command);

    private bool Escapes(string command) => command == KeyMapModel.StopRow && Question.Asking != null && _seat?.Frame.OpenOverlay == null;

    public string? Unavailable(string command, string? argument) =>
        _services is not { } services ? SessionRows.NoSession : Escapes(command) || services.Closing(command, argument) != null ? null : services.Reason(command, argument);

    public void Follows(SessionGate gate, Func<bool, IReadOnlyList<Loss>> losses)
    {
        (_gate, _losses) = (gate, losses);
        gate.Guard = Held;
    }

    public IReadOnlyList<Loss> AtStake(bool closes) => _losses?.Invoke(closes) ?? ShellAdapters.Typed();

    public void Attach(AdapterSeat seat)
    {
        _seat = seat;
        if (ShellChrome.SampleOn || seat.Library is not { } library || seat.Host == IntPtr.Zero)
        {
            return;
        }
        var services = _services = new SessionServices(Set, seat.Feed, new ServiceHost(library, seat, _gate!), Question, ShellAdapters.Unsent);
        services.Gather = ShellAdapters.Surfaces.Settle;
        services.ExportTargets = ShellAdapters.Macros.ExportTargets;
        services.Certified = ShellAdapters.Macros.Certified;
        services.KnownMacros = ShellAdapters.Macros.KnownNames;
        services.Macros.Changed += () => ShowMacroSheet(services, seat);
        services.Field.Edited += ShellAdapters.Lifecycle.ScriptEdited;
        services.Exits = ShellAdapters.Lifecycle.Exits;
        services.Copy = () => ShellAdapters.Lifecycle.Open is { Copy: true } copy ? copy.Folder : null;
        services.Drops = () => AtStake(false);
        Solve = new SolveTexts(services);
        Edits(_code);
        services.Said += (refused, words) =>
            seat.Frame.Say(refused == null ? words : $"{seat.Registry.Commands[refused].Label}: {RowWords.Plain(words)}", refused != null);
        ShellAdapters.Lifecycle.Texts(Solve);
    }

    public void Detach()
    {
        (_seat, _gate, _losses, _services, Solve) = (null, null, null, null, null);
        (_sheet, _decided) = (null, null);
        _macroSheet = null;
        ShellAdapters.Unsent.Clear();
        ShellAdapters.Lifecycle.Texts(null);
    }

    public void Execute(string command, string? argument, UserEvent? asked) => Execute(command, argument, asked, _ => { });

    // `done` gets how often the window had spoken before the row ran (ChromeFrame.Said).
    private void Execute(string command, string? argument, UserEvent? asked, Action<int> done)
    {
        if (_services is not { } services)
        {
            return;
        }
        if (Escapes(command))
        {
            (command, argument) = (LogImport.Row, LogImport.CancelWord);
        }
        if (command == OpenRow && services.Searches(argument))
        {
            D02.ShellDocuments.Search(argument!);
            return;
        }
        if (asked != null && services.Closing(command, argument) is { } text && _seat is { } over)
        {
            AskClose(services, over, text);
            return;
        }
        // A program names its files; the solver may choose them.
        if (asked != null && _seat is { } seat && services.Choose(command, argument, seat.Registry.Commands[command].Label, () => FileDialogs.Files.DialogConfirmed) is var (question, chosen))
        {
            FileDialogs.Ask(seat, command, question, paths =>
            {
                // The answer comes later: the window may have another host by then.
                if (ReferenceEquals(_services, services))
                {
                    var before = seat.Frame.Said;
                    chosen(paths[0]);
                    Ran(services, command);
                    done(before);
                }
            }, SessionServices.Typed);
            return;
        }
        var spoke = _seat?.Frame.Said ?? 0;
        services.Run(command, argument, asked);
        Ran(services, command);
        done(spoke);
    }

    public string? Fresh(string text, Action? own = null)
    {
        if (_services is not { } services)
        {
            return SessionRows.NoSession;
        }
        var why = services.Field.Fresh(text, UserEvent.Click("modules"), own);
        Ran(services, "file.document.new");
        return why;
    }

    public void Save(Action<string?> then)
    {
        if (_services is not { } services || Shows is not { Held: { } script })
        {
            then(SessionRows.NoSession);
            return;
        }
        // The row says itself why it did not save; that reason goes on, or the next words would hide it.
        void Ends(int before) => then(!services.Unsaved.Any(script.Is) ? null
            : _seat?.Frame is { Message: { } why } frame && frame.Said != before ? why : "the script is not saved");
        if (services.Unsaved.Any(script.Is))
        {
            Execute(script.File == null ? SaveAsRow : "file.document.save", null, UserEvent.Click("editor"), Ends);
            return;
        }
        Ends(0);
    }

    private void Ran(SessionServices services, string command)
    {
        Show(services, DocumentSet.Handles(command));
        if (services.Asks)
        {
            // The palette that ran the row opens once more with its refusal, and the question comes over it.
            Callable.From(AskFile).CallDeferred();
        }
    }

    public void Step(ulong adopted)
    {
        if (_services is { } services)
        {
            services.Notebooks.Step();
            services.Settle();
            Show(services, false);
            // A line that nobody asked for takes the place of no other.
            if (_seat?.Frame is { Message: null } frame && services.TakeLine() is { } line)
            {
                frame.Say(line);
            }
            // A question that a job's end raised waits for whatever is open.
            if (services.Asks && _seat?.Frame.OpenOverlay == null)
            {
                AskFile();
            }
        }
    }

    // One question for each file that is there. Only the answer that says so writes over it.
    private void AskFile()
    {
        if (_services is { } services && _seat is { } seat && services.TakeQuestion() is { } file)
        {
            Sheet(seat).Ask(QuestionSheet.Replace, new[] { file.Words }, Array.Empty<QuestionSheet.Row>(),
                new(QuestionSheet.ReplaceWord, () => services.Replace(file, UserEvent.Click("replace file"))), () => services.Left(file));
        }
    }

    // The solver saves the text first, drops it or keeps the document open. Only the text that the question named is dropped.
    private void AskClose(SessionServices services, AdapterSeat seat, HeldDocument text) =>
        Ask(seat, QuestionSheet.Drop, Array.Empty<string>(), new[] { new Loss(services.Name(text), text.Id) }, new(QuestionSheet.DropWord, () =>
        {
            if (!ReferenceEquals(_services, services))
            {
                return;
            }
            if (services.Drop(text, UserEvent.Click("close in a question")) is { } now)
            {
                AskClose(services, seat, now);
                return;
            }
            Ran(services, CloseRow);
        }), stay: QuestionSheet.KeepWord);

    private QuestionSheet Sheet(AdapterSeat seat)
    {
        if (_sheet == null)
        {
            seat.Frame.Overlays.AddChild(_sheet = new QuestionSheet(() => seat.Frame.Tokens));
        }
        return _sheet;
    }

    private void ShowMacroSheet(SessionServices services, AdapterSeat seat)
    {
        if (!ReferenceEquals(_services, services)) return;
        if (_macroSheet == null && services.Macros.Shown != null)
        {
            _macroSheet = new MacroFilesSheet(services.Macros, () => seat.Frame.Tokens);
            _macroSheet.Confirmed += () => Execute(MacroFiles.ImportRow, MacroFiles.ConfirmWord, UserEvent.Click(MacroFiles.SheetInput));
            seat.Frame.Overlays.AddChild(_macroSheet);
        }
        _macroSheet?.Sync();
    }

    public string? Held() => _services?.Field.Held();

    public string? Select(string id) => _services is { } services ? services.Select(id) : SessionRows.NoSession;

    public bool Leaves(Action again)
    {
        if (_services is not { } services || _seat is not { } seat)
        {
            return true;
        }
        var parting = services.Leave(UserEvent.Click("window close"), AtStake(true), _decided, ShellAdapters.Lifecycle.Passes);
        _decided = null;
        if (parting.Goes)
        {
            return true;
        }
        Ask(seat, QuestionSheet.Leave, parting.Words, parting.Losses, new(QuestionSheet.LeaveWord, () =>
        {
            _decided = parting;
            again();
        }), ShellAdapters.Lifecycle.Stays);
        return false;
    }

    public void Asks(SolveQuestion question, Action yes, Action left)
    {
        if (_services is { } services && _seat is { } seat)
        {
            Ask(seat, question.Title, question.Lines, question.Texts.Select(text => new Loss(services.Name(text), text.Id)).ToArray(), new(question.Answers[0], yes), left);
        }
    }

    public void LeavesFront() => _services?.KeepNow();

    public void Switched()
    {
        _decided = null;
        _sheet?.Close();
    }

    // One question about what a yes would lose or save: each thing by its name under the heading that says which, with what the
    // solver can do for it first.
    private void Ask(AdapterSeat seat, string title, IReadOnlyList<string> words, IReadOnlyList<Loss> losses, QuestionSheet.Way yes, Action? left = null, string stay = QuestionSheet.StayWord)
    {
        var saveAs = seat.Registry.Commands[SaveAsRow].Label;
        Sheet(seat).Ask(title, words, Loss.Under(losses).SelectMany(part => part.Things.Select(loss => new QuestionSheet.Row(loss.Words,
            loss.SaveAs is { } document ? new(saveAs, () => SaveAs(document)) : loss.Copies ? new(ScriptField.CopyLabel, () => Copies(loss.Of)) : null)).Prepend(new(part.Heading, null))), yes, left, stay);

        // The file dialog asks for the path; the row's own answer says what became of it.
        void SaveAs(string document) => Execute(SaveAsRow, document + ":", UserEvent.Click("save as in a question"));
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

    public void Typed() => _services?.Field.Typed();

    public Document? Shows => _services?.Field.Shows;

    public string? Script => Shows?.Id ?? _services?.Field.Cell?.Id;

    public void Copy() => _services?.Field.Copy(DisplayServer.ClipboardSet);

    private void Copies(string text)
    {
        if (_services?.Notebooks.Copy(text, DisplayServer.ClipboardSet) != true) Copy();
    }

    public void Take() => _services?.Take();

    public SentCall Invoke(string row) =>
        _gate?.Send(row, "{}", UserEvent.Click("editor list")) ?? new SentCall(SentState.NotSent, Why: SessionRows.NoSession);

    public void Activated() => _services?.Activated();

    public bool Read => _services is { Read: true };

    public SessionServices? Now => _services;

    public event Action? Listed;

    private void Show(SessionServices services, bool forward)
    {
        if (services.TakeChange())
        {
            D02.ShellDocuments.Refresh(forward);
            D02.ShellSession.Recorded();
            Safe.Raise(Listed);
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

        public bool Waits => _seat.Waits();

        public (bool Taken, string Answer, string Why) LookAtBox() => Take("m6h_look_at_box", _library.LookAtBox(_host));

        public ulong KeepTexts(bool now) => _library.KeepTexts(_host, now, out var news) == HostLibrary.Ok ? news : 0;

        public (bool Taken, string Answer, string Why) Services() => Take("m6h_services", _library.Services(_host));

        public (bool Taken, string Answer, string Why) OpenFolder(string folder) => Take("m6h_open_folder", _library.OpenFolder(_host, folder));

        public (bool Taken, string Answer, string Why) Documents() => Take("m6h_documents", _library.Documents(_host));

        public (bool Taken, string Answer, string Why) Document(string document) => Take("m6h_document", _library.Document(_host, document));

        public (bool Taken, string Answer, string Why) DocumentFile(string document) => Take("m6h_document_file", _library.DocumentFile(_host, document));

        public (bool Taken, string Answer, string Why) Choose(string expect, string digest, string version) =>
            Take("m6h_choose_document_on", _library.ChooseDocumentOn(_host, expect, digest, version));

        public (bool Taken, string Answer, string Why) Edit(string expect, string contents)
        {
            var code = _library.EditDocumentOn(_host, expect, contents, out var answer);
            return Done("m6h_edit_document_on", code) with { Answer = answer };
        }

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

/// <summary>One question to the solver, about a close of the window, a switch of the solve or a file that is there: a sheet inside
/// the window in the form of the consent sheet, with each thing by its name and what can be done for it beside it. Leaving the sheet
/// answers no. The list of the things scrolls, so the two answers stay in view with any number of them.</summary>
internal sealed partial class QuestionSheet : ChromeOverlay
{
    public const string Leave = "Close the window?", LeaveWord = "Close", Replace = "Replace the file?", ReplaceWord = "Replace", StayWord = "Cancel",
        Drop = "Close the document?", DropWord = "Discard", KeepWord = "Keep";
    private const float Share = .36f, Top = .18f;

    /// <summary>What a button of the sheet says and does.</summary>
    public sealed record Way(string Word, Action Does);

    /// <summary>One thing that the question names, and what can be done for it, or a heading over the next ones.</summary>
    public sealed record Row(string Words, Way? Way);

    private readonly VBoxContainer _column = new(), _rows = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly ScrollContainer _scroll = new() { FollowFocus = true, SizeFlagsVertical = SizeFlags.ExpandFill };
    private readonly HFlowContainer _answers = new() { Alignment = FlowContainer.AlignmentMode.End };
    private readonly Label _title = ChromeWidgets.Text("", "QuestionTitle", true);
    // What an end without the yes does.
    private Action? _left;

    public QuestionSheet(Func<TokenSet> tokens) : base(tokens, Share, Top)
    {
        Name = "QuestionSheet";
        Panel.SetAnchorsAndOffsetsPreset(LayoutPreset.TopLeft);
        Panel.AddChild(_column);
        _column.AddChild(_title);
        _column.AddChild(_scroll);
        _scroll.AddChild(_rows);
        _column.AddChild(new HSeparator());
        _column.AddChild(_answers);
        Resized += Place;
        _rows.MinimumSizeChanged += Place;
        _column.MinimumSizeChanged += Place;
        Closed += Left;
    }

    public void Ask(string title, IEnumerable<string> words, IEnumerable<Row> rows, Way yes, Action? left = null, string stay = StayWord)
    {
        // The question that still stands goes for this one.
        Left();
        foreach (var child in _rows.GetChildren().Concat(_answers.GetChildren()))
        {
            child.GetParent().RemoveChild(child);
            child.QueueFree();
        }
        _title.Text = _title.TooltipText = title;
        var lines = words as IReadOnlyList<string> ?? words.ToArray();
        foreach (var line in lines)
        {
            _rows.AddChild(Line(line));
        }
        foreach (var one in Loss.WithoutRepeatHeadings(lines, rows, row => row.Way == null ? row.Words : null))
        {
            var row = new HBoxContainer();
            row.AddChild(Line(one.Words));
            if (one.Way is { } way)
            {
                row.AddChild(Answer(way));
            }
            _rows.AddChild(row);
        }
        var stays = Answer(new(stay, () => { }));
        _answers.AddChild(stays);
        _answers.AddChild(Answer(yes, true));
        _left = left;
        Open();
        Place();
        _scroll.ScrollVertical = 0;
        stays.GrabFocus();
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

    // As high as its contents, and no higher than the window: then the list between the title and the answers scrolls. In a narrow
    // window it is as wide as the help card, or as the window.
    private void Place()
    {
        if (!IsOpen)
        {
            return;
        }
        var least = Panel.GetCombinedMinimumSize();
        var (y, height) = FrameFit.Sheet((int)Size.Y, (int)Math.Ceiling(least.Y + _rows.GetCombinedMinimumSize().Y), Top);
        Panel.Size = new Vector2(Math.Max(least.X, Math.Min(Size.X, Math.Max(Size.X * Share, 15 * Tokens().Px("row.height")))), height);
        Panel.Position = new Vector2(Math.Max(0, (Size.X - Panel.Size.X) / 2), y);
    }

    private static Label Line(string words)
    {
        var line = ChromeWidgets.Text(words);
        line.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        line.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        return line;
    }

    private void Left()
    {
        var left = _left;
        _left = null;
        left?.Invoke();
    }

    // Each answer ends the question first: what it does may ask another one.
    private Button Answer(Way way, bool yes = false)
    {
        var button = ChromeWidgets.Tool(way.Word, way.Word);
        button.Name = "Answer" + way.Word.Replace(" ", "", StringComparison.Ordinal);
        button.FocusMode = FocusModeEnum.All;
        bool drawn = false;
        button.Draw += () => drawn = true;
        button.Pressed += () =>
        {
            if (!drawn || !button.IsVisibleInTree()) return;
            _left = yes ? null : _left;
            Close();
            way.Does();
        };
        return button;
    }
}

public partial class Shell
{
    // What the last m6h_invoke_on answered.
    private string? _answer;

    (bool Taken, ulong Job, string? Why) ISessionHost.InvokeOn(string row, string args, string expect)
    {
        var library = _hostLibrary!;
        _command = _answer = null;
        _runs = _kept = false;
        if (_chrome?.Registry.Commands.TryGetValue(row, out var command) == true && command.Kind == "commit") _own.Wrote();
        if (library.Act(_host, expect, row, args, out var job, out var ticket) != HostLibrary.Ok)
        {
            var why = library.LastError(_host);
            FollowSolve();
            _kept = why != Told(why);
            return (false, 0, Told(why));
        }
        if (_runs = ticket != 0)
        {
            Runs(row, ticket);
            FollowSolve();
            return (true, 0, null);
        }
        _answer = library.Answer(_host);
        // K2 P2: the host ends the keys on their way before it takes the row, and the row itself may open another solve.
        FollowSolve();
        if (ServiceAnswers.IsStale(_answer))
        {
            return (false, 0, SessionGate.Changed);
        }
        _command = CommandReceipt.CommandOf(_answer);
        return (true, job, null);
    }

    string? ISessionHost.Answer => _answer;

    /// <summary>What a close of the window (<paramref name="closes"/>) or a switch of the solve would lose beside the documents, by the
    /// one list of both (<see cref="AtStake"/>).</summary>
    private IReadOnlyList<Loss> Losses(bool closes)
    {
        // What waited for the session goes now, where that is free, and is not lost then.
        if (closes) ShellAdapters.Unsent.Go();
        return AtStake.Of(repairPreview?.Held, ShellAdapters.Typed(), _chrome?.Feed.Jobs.Live ?? Array.Empty<SessionJob>(),
            row => _chrome!.Registry.Commands.TryGetValue(row, out var command) ? command.Label : null, closes ? OfTheWindow() : null);
    }

    // What goes on after a switch of the solve and ends with the window alone.
    private static IEnumerable<Loss> OfTheWindow()
    {
        // The claims are of the research, whatever solve is open.
        foreach (var claim in ShellAdapters.Research.Unsaved)
        {
            yield return claim;
        }
        // Where the settings keep the look, the next start has it again.
        if (D02.ShellJumble.TuningHost is { } tuning && IsInstanceValid(tuning) && tuning.Model.Pending && ShellAdapters.Overlay.Session.Settings?.Brings("theme.knob") != true)
        {
            yield return new Loss("A change of the appearance that was tried and not saved");
        }
        // K2 C2: the solver's changes of the layouts, the keys and the appearance that are not kept.
        foreach (var lost in ShellAdapters.Overlay.Session.Lost)
        {
            yield return lost;
        }
    }
}
