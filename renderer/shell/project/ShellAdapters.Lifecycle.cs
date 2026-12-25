using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The session a window starts with. <paramref name="Revision"/> is the engine revision it opened at, or 0 for no
/// session; <paramref name="Why"/> is what the solver is told when it did not open, or null.</summary>
internal sealed record OpenedSession(ulong Revision, string? Why = null);

/// <summary>K2's package P2, the session's lifecycle: new, resume, reset, practice and exit. The host's exports are
/// declared in HostLibrary.Lifecycle.cs.</summary>
internal interface ILifecycleAdapter : IShellAdapter
{
    /// <summary>The session at the window's start, before the frame stands. Null leaves the start to the shell, which opens
    /// the session of a measured run (M600_MEASURED or sample data, with M600_SESSION_DIR and M600_TWIST_MENU).
    /// Revision 0: the lifecycle opens the solve that M600_SESSION_DIR names itself, once the frame stands and can show what
    /// the host says about it, or the solver makes or resumes one there.
    /// </summary>
    OpenedSession? Start(HostLibrary library, IntPtr host) => null;

    /// <summary>Whether a solve in a folder of its own is open. Its close compares the solve with its journal, so the shell
    /// runs it off the main thread and hands its answer to <see cref="Tells"/>.</summary>
    bool Durable => false;

    /// <summary>The solve that is open.</summary>
    OpenSolve Open => OpenSolve.None;

    /// <summary>The folder of the open solve, a measured run's included, or null while none is open. What the window keeps with
    /// a solve is written there, and to no folder that was read before.</summary>
    string? Folder => null;

    /// <summary>The host answered m6h_receipts with this. Where its newest receipt is of another opening than
    /// <see cref="Open"/>, the window is changed to the solve that the host has, whole and before this returns true
    /// (<see cref="AdapterSeat.Switched"/>).</summary>
    bool Follows(string? receipts) => false;

    /// <summary>Why the window has no solve although the host went over to one: that one could not be read. Each call of
    /// <see cref="Follows"/> asks for it again then, at most once in a frame, and needs no receipts.</summary>
    string? Unread => null;

    /// <summary>Whether the window closes past what a close would ask the solver: a measured run waits for nobody. The log
    /// says what was passed.</summary>
    bool Passes(Parting parting) => false;

    /// <summary>The host did not close the session, for <paramref name="error"/>. Whether a measured run leaves unsaved text with
    /// that.</summary>
    bool Abandons(bool stays, string error) => false;

    /// <summary>What the window exits with (<see cref="SessionLifecycle.ExitCode"/>).</summary>
    int ExitCode => 0;

    /// <summary>Gives the lifecycle the open solve's texts: a switch asks about the unsaved ones and carries the answer out
    /// through them. The part that holds the documents calls it when it is attached, and with null when it goes.</summary>
    void Texts(ISolveTexts? texts) { }

    /// <summary>The fixture file that the open practice copy was made from, or null while no copy is open.</summary>
    string? Fixture => null;

    /// <summary>Asks for a practice copy of <paramref name="fixture"/> as session.practice does. <paramref name="opened"/>
    /// runs once the solver's answer has opened the copy; an answer that opens none drops it.</summary>
    void Practise(string fixture, Action opened) { }

    /// <summary>The window closes: every posted key is answered and the session is still open. Its correctness control, where
    /// a run asks for one, follows on a worker thread.</summary>
    void Closing(HostLibrary library, IntPtr host) { }

    /// <summary>The close of the session ended. True when the solver must be told how, because the host kept it open, over
    /// unsaved text for one, or a <see cref="Durable"/> solve was not whole or nobody knows: the window comes back, and
    /// <paramref name="quit"/> ends it at the solver's answer. A measured run is told nothing and ends.
    /// <paramref name="answered"/>: the host gave the record <paramref name="check"/>, else <paramref name="error"/> says why
    /// not, and <paramref name="stays"/> that the solve is still open.</summary>
    bool Tells(bool answered, bool stays, string error, string check, Action quit) => false;
}

internal static partial class ShellAdapters
{
    public static ILifecycleAdapter Lifecycle { get; } = new LifecycleAdapter();
}

/// <summary>
/// The solve's lifecycle in the window (K2 wiring package P2): it carries the rows of <see cref="SessionLifecycle"/>, asks
/// its questions in <see cref="SolveQuestionSheet"/> and clears the window after each switch of the session.
/// </summary>
internal sealed class LifecycleAdapter : ILifecycleAdapter
{
    private AdapterSeat? _seat;
    private SessionLifecycle? _lifecycle;
    private SolveQuestionSheet? _sheet;
    private Action? _quit;
    // Given by the part that holds the documents, once the frame stands.
    private ISolveTexts? _texts;
    // What follows a practice copy, with the question that asks for the copy.
    private (SolveQuestion Question, Action Opened)? _practises;

    public string? Missing => null;
    public bool Durable => _lifecycle?.Open.IsOpen == true;
    public OpenSolve Open => _lifecycle?.Open ?? OpenSolve.None;
    public string? Folder => _lifecycle?.Folder;
    public string? Fixture => _lifecycle?.Fixture;
    public string? Unread => _lifecycle?.Unread;
    public int ExitCode => _lifecycle?.ExitCode ?? 0;

    public bool Handles(string command, string? argument) => SessionLifecycle.Handles(command);

    public string? Unavailable(string command, string? argument) =>
        _lifecycle is { } lifecycle ? lifecycle.Reason(command, argument) : command == SessionLifecycle.Exit ? null : SessionRows.NoSession;

    public OpenedSession? Start(HostLibrary library, IntPtr host)
    {
        static string? Named(string name) => System.Environment.GetEnvironmentVariable(name) is { Length: > 0 } value ? value : null;
        string? folder = Named("M600_SESSION_DIR"), menu = Named("M600_TWIST_MENU");
        LetGo();
        var lifecycle = _lifecycle = new SessionLifecycle(new SolveHost(library, host), menu) { Frame = Engine.GetProcessFrames, Texts = () => _texts };
        // The launcher's switch for every run that brings a session of its own. Any other window is the solver's.
        var measured = ShellChrome.SampleOn || Named("M600_MEASURED") == "1";
        lifecycle.Begins(measured, folder);
        if (measured)
        {
            return null;
        }
        // The host forgets its notice about a cut last step once it was read, and only the frame can show it: Attach opens
        // the solve. A window without the frame leaves it closed.
        if (folder != null && Named("M600_CHROME") != "1")
        {
            GD.PushWarning("the solve stays closed: a window without the frame cannot show how it opened");
        }
        return new OpenedSession(0);
    }

    public void Attach(AdapterSeat seat)
    {
        _seat = seat;
        if (_lifecycle?.StartedWith(seat.Library, seat.Host) != true)
        {
            LetGo();
        }
        if (_lifecycle is not { } lifecycle || ShellChrome.SampleOn)
        {
            return;
        }
        lifecycle.Label = row => seat.Registry.Commands[row].Label;
        lifecycle.Changed = () => Switched(seat, lifecycle);
        _sheet = new SolveQuestionSheet(() => seat.Frame.Tokens);
        _sheet.Answered += Answered;
        seat.Frame.Overlays.AddChild(_sheet);
        D02.ShellSession.Practice(lifecycle.Open.Practice);
        if (lifecycle.Start() is { } started)
        {
            // The host's reason or its notice may name a folder of the solver's, which the shell's own line would take for a
            // development name (RowWords.Plain), so the adapter says it.
            Ended(seat, started);
        }
    }

    public void Texts(ISolveTexts? texts) => _texts = texts;

    public void Detach()
    {
        LetGo();
        _seat = null;
        _sheet = null;
    }

    // The host ends, or it is not the one that this lifecycle started with: nothing here reaches it or answers for it.
    private void LetGo()
    {
        _lifecycle?.LetGo();
        _lifecycle = null;
        (_quit, _practises) = (null, null);
    }

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat)
        {
            return;
        }
        if (_lifecycle is not { } lifecycle)
        {
            Leave(seat);
            return;
        }
        // What the row says is shown, and it goes on from there.
        var call = lifecycle.Run(command, argument, asked);
        if (call is { End: SolveEnd.Asked or SolveEnd.Refused, Words: { } why })
        {
            Refuse(seat, command, why);
        }
        switch (call.End)
        {
            case SolveEnd.Asked when call.Words != null:
                // The palette that ran the row opens once more with what was said, and the question comes over it.
                Callable.From(() => Ask(seat, lifecycle)).CallDeferred();
                break;
            case SolveEnd.Asked:
                Ask(seat, lifecycle);
                break;
            case SolveEnd.Leaves:
                Leave(seat);
                break;
            case SolveEnd.Switched:
                Ended(seat, call);
                break;
        }
    }

    // The standing question. One that gives texts up names each of them, in the sheet of a close (IServicesAdapter.Asks).
    private void Ask(AdapterSeat seat, SessionLifecycle lifecycle)
    {
        if (lifecycle.Question is not { } question)
        {
            return;
        }
        if (question.Texts.Count == 0)
        {
            _sheet?.Ask(question);
            return;
        }
        ShellAdapters.Services.Asks(question, () => Answered(question, (SessionLifecycle.ConfirmWord, UserEvent.Click(SessionLifecycle.QuestionInput))),
            () => Answered(question, (SessionLifecycle.CancelWord, null)));
    }

    public void Practise(string fixture, Action opened)
    {
        if (_seat is not { } seat || _lifecycle is not { } lifecycle)
        {
            return;
        }
        var before = lifecycle.Question;
        seat.Run(SessionLifecycle.Practice, fixture, null);
        _practises = lifecycle.Question is { Row: SessionLifecycle.Practice } asked && !ReferenceEquals(asked, before)
            ? (asked, opened) : null;
    }

    public bool Follows(string? receipts)
    {
        if (_seat is not { } seat || _lifecycle is not { } lifecycle)
        {
            return false;
        }
        var switched = lifecycle.Follows(receipts, out var why);
        // The frame drops a line after some seconds. This one is said again for as long as the solve does not read.
        if (why is not null && (switched || seat.Frame.Message is null))
        {
            seat.Frame.Say(why, true);
        }
        return switched;
    }

    public bool Passes(Parting parting)
    {
        if (_lifecycle?.Passes(parting) is not { } line)
        {
            return false;
        }
        GD.PushWarning($"a measured run asks nobody and closes: {line}");
        return true;
    }

    public bool Abandons(bool stays, string error) => _lifecycle?.Abandons(stays, error) == true;

    public bool Tells(bool answered, bool stays, string error, string check, Action quit)
    {
        if (_lifecycle is not { } lifecycle || lifecycle.Closed(answered, stays, error, check) is not { } question)
        {
            return false;
        }
        GD.PushWarning($"{question.Title}. {string.Join(" ", question.Lines)}");
        if (_sheet is not { } sheet)
        {
            return false;
        }
        _quit = quit;
        sheet.Ask(question);
        return true;
    }

    // The close request that the window's own button gives: the shell answers it as it answers that one.
    private static void Leave(AdapterSeat seat)
    {
        var tree = seat.Frame.GetTree();
        tree.Root.PropagateNotification((int)Node.NotificationWMCloseRequest);
        if (tree.AutoAcceptQuit)
        {
            tree.Quit();
        }
    }

    // A press of the sheet's button carries its user event on; leaving the sheet carries none.
    private void Answered(SolveQuestion question, (string Word, UserEvent? Pressed) answer)
    {
        var (word, pressed) = answer;
        if (_seat is not { } seat || _lifecycle is not { } lifecycle)
        {
            return;
        }
        var opened = _practises is { } practises && ReferenceEquals(practises.Question, question) ? practises.Opened : null;
        _practises = null;
        switch (question.Asks)
        {
            case SolveAsks.Row when word == SessionLifecycle.ConfirmWord:
                seat.Run(question.Row, SessionLifecycle.ConfirmArgument, pressed);
                Practised(lifecycle, opened);
                break;
            case SolveAsks.Ended when word == SessionLifecycle.CloseWord:
                _quit?.Invoke();
                break;
            // Another question may stand by now.
            default:
                if (ReferenceEquals(lifecycle.Question, question))
                {
                    lifecycle.Decline();
                }
                break;
        }
    }

    // What follows a practice copy runs once the copy is open, and waits on where the row asks again.
    private void Practised(SessionLifecycle lifecycle, Action? opened)
    {
        if (opened == null)
        {
            return;
        }
        if (lifecycle.Fixture != null)
        {
            opened();
        }
        else if (lifecycle.Question is { Row: SessionLifecycle.Practice } asked)
        {
            _practises = (asked, opened);
        }
    }

    private static void Refuse(AdapterSeat seat, string command, string why) =>
        seat.Frame.Say($"{seat.Registry.Commands[command].Label}: {why}", true);

    // The host opened a solve or refused to, and what it says is shown. The window has followed it by now.
    private static void Ended(AdapterSeat seat, SolveCall call)
    {
        if (call.Words is { } words)
        {
            seat.Frame.Say(words, true);
        }
    }

    // SessionLifecycle.Changed: the earlier solve's marks, picks and words go first, so that nothing the shell then reads meets
    // them. The shell forgets that session's preview, keys, jobs and history and takes the next one over (AdapterSeat.Switched).
    private void Switched(AdapterSeat seat, SessionLifecycle lifecycle)
    {
        Clear(seat, lifecycle);
        seat.Switched(lifecycle.Open.EngineRevision);
    }

    private void Clear(AdapterSeat seat, SessionLifecycle lifecycle)
    {
        _sheet?.Close();
        ShellAdapters.Services.Switched();
        seat.Frame.Unsay();
        D02.ShellPick.Retire();
        D02.ShellStatus.Switched(lifecycle.Open.Folder, lifecycle.Open.PracticeOf);
        D02.ShellCards.Clear();
        D02.ShellGrip.Drop();
        D02.ShellSlice.Forget();
        D02.ShellExplore.State.Set(false);
        D02.ShellJumble.Host?.ForgetSolve();
        D02.ShellTint.Switched(lifecycle.Folder);
        D02.ShellSession.Restart();
        D02.ShellSession.Practice(lifecycle.Open.Practice);
        if (!lifecycle.Open.Practice)
        {
            D03.RowsE.Leave();
        }
    }

    /// <summary>The host's call. Every refusal goes to the log whole, with the host's code.</summary>
    private sealed class SolveHost : ISolveHost
    {
        private readonly HostLibrary _library;
        private readonly IntPtr _host;
        // A solve that does not read is asked for in every frame: the log has each reason for it once.
        private string? _unread;

        public SolveHost(HostLibrary library, IntPtr host)
        {
            _library = library;
            _host = host;
        }

        public bool Is(object? library, IntPtr handle) => ReferenceEquals(library, _library) && handle == _host;

        public (bool Taken, string Answer, string Why) Lifecycle(string request)
        {
            var code = _library.Lifecycle(_host, request);
            if (code == HostLibrary.Ok)
            {
                _unread = null;
                return (true, _library.Answer(_host), "");
            }
            var why = _library.LastError(_host);
            if (request != "{}" || why != _unread)
            {
                GD.PushWarning($"m6h_lifecycle: {code}: {why}");
            }
            _unread = why;
            return (false, "", why);
        }
    }
}

/// <summary>A question of <see cref="SessionLifecycle"/>: a sheet inside the window in the form of the consent sheet, its title,
/// its lines and one button for each answer, the first of which takes the keyboard. Leaving the sheet (Escape, or a click beside it)
/// gives the last answer.</summary>
internal sealed partial class SolveQuestionSheet : ChromeOverlay
{
    private SolveQuestion? _question;

    /// <summary>The solver's answer, with the press that gave it, or null where the solver left the sheet.</summary>
    public event Action<SolveQuestion, (string Word, UserEvent? Pressed)>? Answered;

    public SolveQuestionSheet(Func<TokenSet> tokens) : base(tokens, .36f, .18f)
    {
        Name = "SolveQuestionSheet";
        Closed += () => Answer(null, null);
    }

    public void Ask(SolveQuestion question)
    {
        // A question that still stands is replaced here as SessionLifecycle has replaced it: it gets no answer.
        foreach (var child in Panel.GetChildren())
        {
            Panel.RemoveChild(child);
            child.QueueFree();
        }
        var column = new VBoxContainer();
        Panel.AddChild(column);
        column.AddChild(ChromeWidgets.Text(question.Title, "TitleLabel", true));
        foreach (var line in question.Lines)
        {
            var words = ChromeWidgets.Text(line);
            words.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            words.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            column.AddChild(words);
        }
        column.AddChild(new HSeparator());
        var row = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.End };
        column.AddChild(row);
        foreach (var word in question.Answers)
        {
            var button = ChromeWidgets.Tool(word, word);
            button.Name = "SolveQuestion" + word;
            button.FocusMode = FocusModeEnum.All;
            button.Pressed += () => Answer(word, UserEvent.Click(SessionLifecycle.QuestionInput));
            row.AddChild(button);
        }
        _question = question;
        Open();
        row.GetChildren().OfType<Button>().First().GrabFocus();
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

    private void Answer(string? word, UserEvent? pressed)
    {
        if (_question is not { } question)
        {
            return;
        }
        _question = null;
        Close();
        Safe.Raise(Answered, question, (word ?? question.Answers[^1], pressed));
    }
}
