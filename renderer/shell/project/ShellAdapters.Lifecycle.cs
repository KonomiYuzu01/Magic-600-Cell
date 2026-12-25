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
    /// the session the environment names (M600_SESSION_DIR and M600_TWIST_MENU, as every measured run does), or none.
    /// </summary>
    OpenedSession? Start(HostLibrary library, IntPtr host) => null;

    /// <summary>Whether a solve in a folder of its own is open. Its close compares the solve with its journal, so the shell
    /// runs it off the main thread and hands its answer to <see cref="Tells"/>.</summary>
    bool Durable => false;

    /// <summary>Gives the lifecycle the window's open documents, whose unsaved text a close asks about and a switch keeps in
    /// the solve it leaves. The part that holds the documents calls it once.</summary>
    void Texts(Func<DocumentSet?> open) { }

    /// <summary>The fixture file that the open practice copy was made from, or null while no copy is open.</summary>
    string? Fixture => null;

    /// <summary>Asks for a practice copy of <paramref name="fixture"/> as session.practice does. <paramref name="opened"/>
    /// runs once the solver has confirmed that question and the copy is open; any other answer drops it.</summary>
    void Practise(string fixture, Action opened) { }

    /// <summary>The window was asked to close and nothing has ended yet. True while the solver is asked about unsaved text:
    /// the window stays, and <paramref name="close"/> asks for the close again once the solver chose to go on.</summary>
    bool Holds(Action close) => false;

    /// <summary>The window closes: every posted key is answered and the session is still open. Its correctness control, where
    /// a run asks for one, follows on a worker thread.</summary>
    void Closing(HostLibrary library, IntPtr host) { }

    /// <summary>The close of a <see cref="Durable"/> solve ended. True when the solver must be told how, because it was not
    /// whole or nobody knows: the window comes back, and <paramref name="quit"/> ends it at the solver's answer.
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
    // Why the solve the window started with did not open, or the host's notice about it, until the frame stands and says it.
    private string? _notice;
    // A receipt opened a session: after the adapter's own calls the switch is done already, after any other it is not.
    private bool _opened;
    private Action? _close, _quit;
    private Func<DocumentSet?>? _texts;
    // What follows a practice copy, with the question that asks for the copy.
    private (SolveQuestion Question, Action Opened)? _practises;

    public string? Missing => null;
    public bool Durable => _lifecycle?.Open.IsOpen == true;
    public string? Fixture => _lifecycle?.Fixture;

    public bool Handles(string command, string? argument) => SessionLifecycle.Handles(command);

    public string? Unavailable(string command, string? argument) =>
        _lifecycle is { } lifecycle ? lifecycle.Reason(command, argument) : command == SessionLifecycle.Exit ? null : SessionRows.NoSession;

    public OpenedSession? Start(HostLibrary library, IntPtr host)
    {
        static string? Named(string name) => System.Environment.GetEnvironmentVariable(name) is { Length: > 0 } value ? value : null;
        string? folder = Named("M600_SESSION_DIR"), menu = Named("M600_TWIST_MENU");
        var lifecycle = _lifecycle = new SessionLifecycle(new SolveHost(library, host), menu) { Documents = () => _texts?.Invoke() };
        if (ShellChrome.SampleOn || !SessionLifecycle.Names(folder, Named("M600_SESSION_FIXTURE")))
        {
            lifecycle.Measured = folder != null && menu != null;
            return null;
        }
        // The host's reason or its notice may name a folder of the solver's, which the shell's own line would take for a
        // development name (RowWords.Plain), so the adapter says it. A solve that did not open has revision 0.
        _notice = lifecycle.Start(folder!).Words;
        return new OpenedSession(lifecycle.Open.EngineRevision);
    }

    public void Attach(AdapterSeat seat)
    {
        _seat = seat;
        if (_lifecycle is not { } lifecycle || ShellChrome.SampleOn)
        {
            return;
        }
        lifecycle.Label = row => seat.Registry.Commands[row].Label;
        _sheet = new SolveQuestionSheet(() => seat.Frame.Tokens);
        _sheet.Answered += Answered;
        seat.Frame.Overlays.AddChild(_sheet);
        seat.Feed.Received += receipt => _opened |= receipt.Opens;
        D02.ShellSession.Practice(lifecycle.Open.Practice);
        if (_notice is { } notice)
        {
            _notice = null;
            seat.Frame.Say(notice, true);
        }
    }

    public void Texts(Func<DocumentSet?> open) => _texts = open;

    public void Detach()
    {
        _seat = null;
        _lifecycle = null;
        _sheet = null;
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
        var call = lifecycle.Run(command, argument, asked);
        switch (call.End)
        {
            case SolveEnd.Asked:
                _sheet?.Ask(lifecycle.Question!);
                break;
            case SolveEnd.Leaves:
                Leave(seat);
                break;
            case SolveEnd.Switched:
                Switched(seat, lifecycle);
                if (call.Words is { } notice)
                {
                    seat.Frame.Say(notice, true);
                }
                break;
            default:
                Refuse(seat, command, call.Words!);
                break;
        }
    }

    public void Practise(string fixture, Action opened)
    {
        if (_seat is not { } seat || _lifecycle is not { } lifecycle)
        {
            return;
        }
        var before = lifecycle.Question;
        seat.Run(SessionLifecycle.Practice, fixture, null);
        _practises = lifecycle.Question is { Asks: SolveAsks.Row, Row: SessionLifecycle.Practice } asked && !ReferenceEquals(asked, before)
            ? (asked, opened) : null;
    }

    /// <summary>The host switched without this adapter: an undo of session.new went back to the solve before it.</summary>
    public void Step(ulong adopted)
    {
        if (!_opened || _seat is not { } seat || _lifecycle is not { Measured: false } lifecycle)
        {
            return;
        }
        _opened = false;
        if (lifecycle.Follow() is null)
        {
            Switched(seat, lifecycle);
        }
    }

    public bool Holds(Action close)
    {
        if (_sheet is not { } sheet || _lifecycle?.AskUnsaved() is not { } question)
        {
            return false;
        }
        _close = close;
        sheet.Ask(question);
        return true;
    }

    public bool Tells(bool answered, bool stays, string error, string check, Action quit)
    {
        if (_lifecycle is not { Open.IsOpen: true } lifecycle || lifecycle.Closed(answered, stays, error, check) is not { } question)
        {
            return false;
        }
        GD.PushWarning($"{question.Title}. {string.Join(" ", question.Lines)}");
        if (_seat is not { } seat || _sheet is not { } sheet)
        {
            return false;
        }
        if (!stays)
        {
            seat.Switched(0);
            Clear(lifecycle);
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
                if (lifecycle.Fixture != null)
                {
                    opened?.Invoke();
                }
                break;
            case SolveAsks.Unsaved:
                var (closes, why) = lifecycle.AnswerUnsaved(word);
                if (why != null)
                {
                    Refuse(seat, question.Row, why);
                }
                else if (closes)
                {
                    _close?.Invoke();
                }
                break;
            case SolveAsks.Ended when word == SessionLifecycle.CloseWord:
                _quit?.Invoke();
                break;
            default:
                lifecycle.Decline();
                break;
        }
    }

    private static void Refuse(AdapterSeat seat, string command, string why) =>
        seat.Frame.Say($"{seat.Registry.Commands[command].Label}: {why}", true);

    // The shell forgets the earlier session's preview, keys, jobs and history (AdapterSeat.Switched); the rest goes here.
    private void Switched(AdapterSeat seat, SessionLifecycle lifecycle)
    {
        seat.Switched(lifecycle.Open.EngineRevision);
        // The switch's own opening receipt has been read by now.
        _opened = false;
        Clear(lifecycle);
    }

    private void Clear(SessionLifecycle lifecycle)
    {
        _sheet?.Close();
        D02.ShellPick.Clear();
        D02.ShellPick.Point(null);
        D02.ShellCards.Clear();
        D02.ShellGrip.Drop();
        D02.ShellSlice.FocusLost();
        D02.ShellExplore.State.Set(false);
        D02.ShellJumble.Host?.Naming.Unname();
        D02.ShellJumble.Host?.LocalCap.Forget();
        D02.ShellSession.Restart();
        D02.ShellSession.Practice(lifecycle.Open.Practice);
    }

    /// <summary>The host's two calls. Every refusal goes to the log whole, with the host's code.</summary>
    private sealed class SolveHost : ISolveHost
    {
        private readonly HostLibrary _library;
        private readonly IntPtr _host;

        public SolveHost(HostLibrary library, IntPtr host)
        {
            _library = library;
            _host = host;
        }

        public (bool Taken, string Answer, string Why) Lifecycle(string request) => Take("m6h_lifecycle", _library.Lifecycle(_host, request));

        public (bool Taken, string Answer, string Why) Inventory(string request) =>
            Take("m6h_session_inventory", _library.SessionInventory(_host, request));

        private (bool Taken, string Answer, string Why) Take(string call, int code)
        {
            if (code == HostLibrary.Ok)
            {
                return (true, _library.Answer(_host), "");
            }
            var why = _library.LastError(_host);
            GD.PushWarning($"{call}: {code}: {why}");
            return (false, "", why);
        }
    }
}

/// <summary>A question of <see cref="SessionLifecycle"/>: a sheet inside the window in the form of the consent sheet, its title,
/// its lines and one button for each answer. The first button takes the keyboard. Leaving the sheet (Escape, or a click
/// beside it) gives the last answer.</summary>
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
