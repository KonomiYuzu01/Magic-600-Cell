using System;
using System.Collections.Generic;
using System.IO;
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

    /// <summary>The mode changed within the open solve: (old mode, new mode), told once per adoption.</summary>
    event Action<string?, string?>? ModeChanged { add { } remove { } }

    /// <summary>What happens in it, for every part of the window that shows or sounds it (SolveEventsLive.cs).</summary>
    SolveEventsLive Events { get; }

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

    /// <summary>The session's exit goes out, which stops the solve's clock; and the solver stays all the same, so that the clock goes
    /// on (<see cref="SolveTime.Stays"/>).</summary>
    void Exits() { }
    void Stays() { }

    /// <summary>The host did not close the session, for <paramref name="error"/>. Whether a measured run leaves unsaved text with
    /// that.</summary>
    bool Abandons(bool stays, string error) => false;

    /// <summary>What the window exits with (<see cref="SessionLifecycle.ExitCode"/>).</summary>
    int ExitCode => 0;

    /// <summary>Gives the lifecycle the open solve's texts: a switch asks about the unsaved ones, and names in its request
    /// those that the solver gives up. The part that holds the documents calls it when it is attached, and with null when it goes.</summary>
    void Texts(ISolveTexts? texts) { }

    /// <summary>The fixture file that the open practice copy was made from, or null while no copy is open.</summary>
    string? Fixture => null;

    /// <summary>Opens a practice copy of <paramref name="fixture"/> as session.practice does. <paramref name="opened"/>
    /// runs once the copy is open (at once where nothing would be lost, or after the solver's answer).</summary>
    void Practise(string fixture, Action opened, UserEvent? asked = null) { }

    /// <summary>Requests the window's close via the same path as its close button.</summary>
    void Leave() { }

    /// <summary>The host refused a key, or the <paramref name="row"/> with these <paramref name="args"/>, with <paramref name="why"/>. Where it
    /// is an undo that would leave the solve, the solver is asked the one question about it (W12.4), and this is true.</summary>
    bool Leaves(string why, string? row = null, string? args = null) => false;

    /// <summary>The solver edited a script in the open solve.</summary>
    void ScriptEdited() { }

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
    // The two bodies of a new solve's question, read once. They are the model's, and no solve's.
    private PuzzleChoice? _bodies;
    // What tells the sounds of the open solve's events.
    private ReceiptSounds? _heard;
    private SolveTime? _time;
    // Whether the line of an opening stands above the views: it goes with the opening, however that ended.
    private bool _opens;
    private static double Now => Time.GetTicksMsec() / 1000.0;

    public string? Missing => null;
    public bool Durable => _lifecycle?.Open.IsOpen == true;
    public OpenSolve Open => _lifecycle?.Open ?? OpenSolve.None;
    public string? Folder => _lifecycle?.Folder;
    public string? Fixture => _lifecycle?.Fixture;
    public string? Unread => _lifecycle?.Unread;
    public int ExitCode => _lifecycle?.ExitCode ?? 0;
    public SolveEventsLive Events { get; } = new();
    public event Action<string?, string?>? ModeChanged;

    // The events wait for their picture here. A switch of the solve does not: it is made where the comparison finds it.
    void IShellAdapter.Step(ulong adopted)
    {
        Events.Step(adopted);
        // The other packages' step comes first: it is still about the window as it was.
        if (_opens || _lifecycle?.Starts == true)
        {
            Callable.From(OpensLast).CallDeferred();
        }
    }

    // A plain start opens the last solve, and the solver another one, once the window shows a frame and while nothing lies over it.
    // A press of the line that says so stops it.
    private void OpensLast()
    {
        if (_seat is not { } seat || _lifecycle is not { } lifecycle || Engine.GetFramesDrawn() == 0 || seat.Frame.OpenOverlay is not null)
        {
            return;
        }
        var came = lifecycle.Step();
        // By its name: the views are built anew with the frame.
        var readouts = seat.Frame.Global.Readouts;
        var line = readouts.GetNodeOrNull<Button>("OpensLast");
        if (lifecycle.Opening is not { } opening)
        {
            line?.QueueFree();
            _opens = false;
        }
        else if (line is null)
        {
            line = ChromeWidgets.Tool(lifecycle.OpeningWords!, "");
            (line.Name, line.AutowrapMode, line.Alignment) = ("OpensLast", TextServer.AutowrapMode.WordSmart, HorizontalAlignment.Left);
            line.Pressed += lifecycle.StopOpening;
            readouts.AddChild(line);
            _opens = true;
        }
        else
        {
            line.Text = lifecycle.OpeningWords!;
        }
        if (came?.End == SolveEnd.Listed)
        {
            ShellAdapters.Solves.Show(came.Words);
        }
        else if (came is not null)
        {
            if (came is { End: SolveEnd.Refused, Words: { } why })
            {
                Refuse(seat, SessionLifecycle.Resume, why);
            }
            else
            {
                Ended(seat, came);
            }
            if (came.End == SolveEnd.Asked)
            {
                Ask(seat, lifecycle);
            }
        }
    }

    public bool Handles(string command, string? argument) =>
        SessionLifecycle.Handles(command) || (_time is not null && SolveTime.Handles(command));

    public string? Unavailable(string command, string? argument) =>
        _time is not null && SolveTime.Handles(command) ? _time.Unavailable(command, argument)
        : _lifecycle is { } lifecycle ? lifecycle.Reason(command, argument)
        : command == SessionLifecycle.Exit ? null : SessionRows.NoSession;

    private static string? Named(string name) => System.Environment.GetEnvironmentVariable(name) is { Length: > 0 } value ? value : null;

    public OpenedSession? Start(HostLibrary library, IntPtr host)
    {
        string? folder = Named("M600_SESSION_DIR"), menu = Named("M600_TWIST_MENU");
        LetGo();
        var lifecycle = _lifecycle = new SessionLifecycle(new SolveHost(library, host), menu) { CopyWindow = PracticeWindow.Own, Frame = Engine.GetProcessFrames, Drops = () => ShellAdapters.Services.AtStake(false), Texts = () => _texts };
        // The launcher's switch for every run that brings a session of its own. Any other window is the solver's.
        var measured = ShellChrome.SampleOn || Named("M600_MEASURED") == "1";
        lifecycle.Begins(measured, folder);
        lifecycle.Beside = ShellAdapters.Practice.For(measured);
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
        lifecycle.ModeChanged += OnModeChanged;
        lifecycle.Listed = ShellAdapters.Solves.Folder;
        lifecycle.Damaged = ShellAdapters.Solves.Whole;
        lifecycle.Mixer = new MixHost(seat, () => Mixes(seat, lifecycle));
        seat.Feed.Received += receipt => lifecycle.Mix?.Take(receipt);
        _sheet = new SolveQuestionSheet(() => seat.Frame.Tokens, Bodies, lifecycle.Choose);
        _sheet.Answered += Answered;
        // The mix goes on by one step in each frame of its question. How it ended is asked once nothing else is.
        _sheet.Framed = () =>
        {
            _time?.Step(Now, seat.Waits(), seat.Busy());
            lifecycle.StepMix();
            if (lifecycle.Mix is { Live: false } && seat.Frame.OpenOverlay is null)
            {
                Mixes(seat, lifecycle);
            }
        };
        seat.Frame.Overlays.AddChild(_sheet);
        if (seat.Library is not null && seat.Host != IntPtr.Zero)
        {
            _time = new SolveTime(new TimeHost(seat, () => _lifecycle?.Folder), TimeZoneInfo.Local);
            seat.Feed.Received += TakeTime; seat.Feed.Closed += CloseTime;
            D02.ShellSession.Bind(_time);
            if (seat.Feed.Last is { } last) _time.Take(last);
        }
        Listen(seat, lifecycle);
        Marked(seat, lifecycle);
        if (lifecycle.Start() is { } started)
        {
            // The host's reason or its notice may name a folder of the solver's, which the shell's own line would take for a
            // development name (RowWords.Plain), so the adapter says it.
            Ended(seat, started);
            // The solve that the start names is damaged.
            if (started.End == SolveEnd.Asked)
            {
                Callable.From(() => Ask(seat, lifecycle)).CallDeferred();
            }
        }
        _time?.Step(Now, seat.Waits(), seat.Busy());
    }

    public void Texts(ISolveTexts? texts) => _texts = texts;
    public void ScriptEdited() => _time?.ScriptEdited();
    public void Exits() => _time?.Exits();
    public void Stays() => _time?.Stays();

    // A mix that still runs ends with the window, and leaves the solve solved and its draft empty. Nothing more is asked about it.
    // The practice copy's window is asked to close, and nobody waits for it.
    public void Closing(HostLibrary library, IntPtr host)
    {
        _lifecycle?.Mix?.Leave();
        _lifecycle?.Unmix();
        ShellAdapters.Practice.Leaves();
    }

    // Every view and the title say whether this is a practice copy.
    private static void Marked(AdapterSeat seat, SessionLifecycle lifecycle)
    {
        var window = seat.Frame.GetWindow();
        window.Title = PracticeWindow.Titled(window.Title, lifecycle.InCopy);
        D02.ShellSession.Practice(lifecycle.InCopy);
        ShellAdapters.Overlay.Whose();
    }

    public void Detach()
    {
        LetGo();
        _seat = null;
        _sheet = null;
    }

    private void TakeTime(CommandReceipt receipt) => _time?.Take(receipt, _lifecycle?.Mixed(receipt) == true);
    private void CloseTime() => _time?.Close();

    // SM-02, SM-12: what happens in the solve goes by the table of sound events to a sink that plays nothing yet. A table that
    // does not read leaves the window without sounds and stops nothing else.
    private void Listen(AdapterSeat seat, SessionLifecycle lifecycle)
    {
        Events.Attach(seat);
        try
        {
            var folder = ShellChrome.DesignFolder() ?? throw new IOException("no design folder");
            var motions = MotionTable.Parse(File.ReadAllText(Path.Combine(folder, "motion.json")), seat.Frame.Tokens.System);
            var table = SoundTable.Parse(File.ReadAllText(Path.Combine(folder, "sound-events.json")), motions);
            var sounds = new Sounds(table, new SilentSink(), () => Time.GetTicksMsec() / 1000.0) { Open = () => lifecycle.Open.IsOpen ? lifecycle.Open.Opening : null };
            Events.Begins(events =>
            {
                _heard?.Dispose();
                _heard = new ReceiptSounds(events, table, () => D02.ShellJumble.Feed.State.Mode);
                _heard.Happened += sounds.Take;
            });
        }
        catch (Exception ex)
        {
            GD.PushWarning($"the window has no sounds: {ex.Message}");
        }
    }

    private PuzzleChoice Bodies()
    {
        if (_bodies is { } read)
        {
            return read;
        }
        _bodies = PuzzleChoice.Load(Named("M600_ASSETS"), Named("M600_TWIST_MENU"), out var why);
        if (why is not null)
        {
            GD.PushWarning($"a new solve is chosen without its picture: {why}");
        }
        return _bodies;
    }

    // The host ends, or it is not the one that this lifecycle started with: nothing here reaches it or answers for it.
    private void LetGo()
    {
        _lifecycle?.LetGo();
        _lifecycle = null;
        if (_seat is { } seat) { seat.Feed.Received -= TakeTime; seat.Feed.Closed -= CloseTime; }
        D02.ShellSession.Bind(null); _time?.Close(); _time = null;
        Events.Detach();
        _heard?.Dispose();
        _heard = null;
        (_quit, _practises) = (null, null);
    }

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat)
        {
            return;
        }
        if (_time is { } time && SolveTime.Handles(command)) { time.Press(command, asked, Now, seat.Waits()); return; }
        if (_lifecycle is not { } lifecycle)
        {
            if (asked == null) Refuse(seat, command, SessionGate.SolverOnly);
            else Leave(seat);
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
                Mixes(seat, lifecycle);
                break;
            case SolveEnd.Beside:
                Ended(seat, call);
                break;
            case SolveEnd.Listed:
                ShellAdapters.Solves.Show();
                break;
        }
    }

    // What there is to say of the mix now: its question, or the window's line once the solve is mixed whole. A mix that ended waits
    // for what else is open.
    private void Mixes(AdapterSeat seat, SessionLifecycle lifecycle)
    {
        if (lifecycle.Mix is not { } mix)
        {
            return;
        }
        if (lifecycle.Mixing is not { } question)
        {
            lifecycle.Unmix();
            _sheet?.Close();
            seat.Frame.Say(mix.Words is { } words ? "Mixed: " + words : "Mixed", false);
        }
        else if (mix.Live || seat.Frame.OpenOverlay is not { } other || other == _sheet)
        {
            _sheet?.Ask(question);
        }
    }

    // The standing question. One that gives something up is asked in the sheet of a close (IServicesAdapter.Asks).
    private void Ask(AdapterSeat seat, SessionLifecycle lifecycle)
    {
        if (lifecycle.Question is not { } question)
        {
            return;
        }
        if (!question.Loses)
        {
            _sheet?.Ask(question);
            return;
        }
        ShellAdapters.Services.Asks(question, () => Answered(question, (question.Answers[0], UserEvent.Click(SessionLifecycle.QuestionInput))),
            () => Answered(question, (SessionLifecycle.CancelWord, null)));
    }

    public bool Leaves(string why, string? row = null, string? args = null)
    {
        if (_seat is not { } seat || _lifecycle is not { Measured: false } lifecycle || lifecycle.Leaves(why, row, args) is not { } call)
        {
            return false;
        }
        if (call.End != SolveEnd.Asked)
        {
            Refuse(seat, row ?? SessionLifecycle.Undo, call.Words ?? SessionLifecycle.Plain(why));
            return true;
        }
        // What ran the row closes first, and the question stands over nothing else.
        Callable.From(() => Ask(seat, lifecycle)).CallDeferred();
        return true;
    }

    public void Practise(string fixture, Action opened, UserEvent? asked = null)
    {
        if (_seat is not { } seat || _lifecycle is not { } lifecycle)
        {
            return;
        }
        var before = lifecycle.Question;
        seat.Run(SessionLifecycle.Practice, fixture, asked);
        if (lifecycle.Fixture != null)
        {
            _practises = null;
            opened();
            return;
        }
        _practises = lifecycle.Question is { Row: SessionLifecycle.Practice } asks && !ReferenceEquals(asks, before)
            ? (asks, opened) : null;
    }

    public void Leave()
    {
        if (_seat is { } seat) Leave(seat);
    }

    public bool Follows(string? receipts)
    {
        if (_seat is not { } seat || _lifecycle is not { } lifecycle)
        {
            return false;
        }
        Events.Read(receipts);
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
            // The two rows of the history are the session's. Their yes goes to the solve that they leave.
            case SolveAsks.Row when word == question.Answers[0] && SessionLifecycle.Crosses(question.Row):
                Execute(question.Row, SessionLifecycle.ConfirmArgument, pressed);
                break;
            case SolveAsks.Row when word == question.Answers[0]:
                seat.Run(question.Row, SessionLifecycle.ConfirmArgument, pressed);
                Practised(lifecycle, opened);
                break;
            case SolveAsks.Ended when word == SessionLifecycle.CloseWord:
                _quit?.Invoke();
                break;
            // The exit went out before the session was closed.
            case SolveAsks.Ended:
                Stays();
                break;
            case SolveAsks.Mix when word == SessionLifecycle.StopWord:
                // A press that stops nothing finds what is there, once whatever closed the question is done.
                if (lifecycle.Mix?.Stop() == false)
                {
                    Callable.From(() => Mixes(seat, lifecycle)).CallDeferred();
                }
                break;
            // The question comes back where the close is taken back.
            case SolveAsks.Mix when word == lifecycle.Label(SessionLifecycle.Exit):
                seat.Run(SessionLifecycle.Exit, null, pressed);
                break;
            case SolveAsks.Mix when word != SessionLifecycle.CloseWord && pressed is { } again:
                lifecycle.Mix?.Again(again);
                break;
            case SolveAsks.Mix:
                lifecycle.Unmix();
                break;
            // Another question may stand by now.
            default:
                if (ReferenceEquals(lifecycle.Question, question))
                {
                    lifecycle.Decline();
                    // A start that stopped at a damaged solve has nothing open: the list stands where the question stood.
                    if (question.Rescue is not null && !lifecycle.Open.IsOpen)
                    {
                        Callable.From(() => ShellAdapters.Solves.Show()).CallDeferred();
                    }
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

    private void OnModeChanged(string? oldMode, string? newMode) => ModeChanged?.Invoke(oldMode, newMode);

    // SessionLifecycle.Changed: the earlier solve's marks, picks and words go first, so that nothing the shell then reads meets
    // them. The shell forgets that session's preview, keys, jobs and history and takes the next one over (AdapterSeat.Switched).
    private void Switched(AdapterSeat seat, SessionLifecycle lifecycle)
    {
        // Where the host left the solve by itself, nobody said yes to losing a typed word: it goes along into the same phase.
        var typed = lifecycle.ByHost ? ShellAdapters.Draft.Typed : Array.Empty<(string, string)>();
        var filter = lifecycle.Unasked ? ShellAdapters.Filters.Typed : ("", "");
        Clear(seat, lifecycle);
        seat.Switched(lifecycle.Open.EngineRevision);
        ShellAdapters.Draft.Type(typed);
        ShellAdapters.Filters.Type(filter);
    }

    private void Clear(AdapterSeat seat, SessionLifecycle lifecycle)
    {
        _sheet?.Close();
        Events.Drop(lifecycle.Open.Opening);
        ShellAdapters.Services.Switched();
        ShellAdapters.Own.Close();
        ShellAdapters.Third.CloseSolve();
        seat.Frame.Unsay();
        D02.ShellPick.Retire();
        D02.ShellStatus.Switched(lifecycle.Open.Folder, lifecycle.Open.PracticeOf);
        D02.ShellCards.Clear();
        D02.ShellGrip.Drop();
        D02.ShellSlice.Forget();
        D02.ShellExplore.State.Set(false);
        D02.ShellJumble.Host?.ForgetSolve();
        D02.ShellTint.Switched(lifecycle.Folder);
        _time?.Clear();
        D02.ShellSession.Restart();
        Marked(seat, lifecycle);
        if (!lifecycle.Open.Practice)
        {
            D03.RowsE.Leave();
        }
    }

    private sealed class TimeHost(AdapterSeat seat, Func<string?> folder) : ISolveTimeHost
    {
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class =>
            seat.Library is not { } lib ? request.Failed(SessionRows.NoSession)
            : lib.SolveRead(seat.Host, request, present) is var ans && seat.Follow() ? request.Failed(SessionRows.OtherSession) : ans;
        public SentCall Send(string row, string args, UserEvent? asked, string expect) => seat.SendOn(row, args, asked, expect);
        public void Say(string words, bool warns) => seat.Frame.Say(words, warns);
        public void Unsay(Func<string, bool> match) => seat.Frame.Unsay(match);

        public bool StoppedByHand(string session) => StoppedClock.Read(folder(), session);
        public string? KeepStoppedByHand(string session, bool stopped) => StoppedClock.Keep(folder(), session, stopped);
    }

    /// <summary>The window as the mix of a new solve meets it.</summary>
    private sealed class MixHost : IMixHost
    {
        private readonly AdapterSeat _seat;
        private readonly Action _tells;

        public MixHost(AdapterSeat seat, Action tells) => (_seat, _tells) = (seat, tells);

        public string? Opening => _seat.Feed.Last is { Opening.Length: > 0 } last ? last.Opening : null;
        public double Now => Time.GetTicksMsec() / 1000.0;
        public SentCall Send(string row, string args, UserEvent asked, string expect) => _seat.SendOn(row, args, asked, expect);
        // The host's answer would wait for a key that is on its way.
        public HostPreview? Preview() => !_seat.Waits() && _seat.Library is { } library && library.PreviewState(_seat.Host) == HostLibrary.Ok
            ? HostPreview.Read(library.Answer(_seat.Host)) : null;
        public (ulong Done, ulong Total)? Progress(ulong job) => !_seat.Waits() && _seat.Library is { } library && library.Jobs(_seat.Host) == HostLibrary.Ok
            ? SolveMix.ReadProgress(library.Answer(_seat.Host), job) : null;
        public string? JobResult(string command, string request, string digest) => !_seat.Waits() && _seat.Library is { } library && library.JobResult(_seat.Host, command, request, digest) == HostLibrary.Ok
            ? library.Answer(_seat.Host) : null;
        public string? PreviewResult(ulong id) => !_seat.Waits() && _seat.Library is { } library && library.PreviewResult(_seat.Host, id) == HostLibrary.Ok
            ? library.Answer(_seat.Host) : null;
        public SolveTold<SolveHistoryPage>? Head() => !_seat.Waits() && _seat.Library is { } library && _seat.Feed.Last?.Moment is { } present
            && library.SolveRead(_seat.Host, SolveRequests.History(false, 1), present) is var answer && !_seat.Follow() ? answer as SolveTold<SolveHistoryPage> : null;
        public SolveTold<SolveHistoryPage>? Desk() => !_seat.Waits() && _seat.Library is { } library && _seat.Feed.Last?.Moment is { } present
            && library.SolveRead(_seat.Host, SolveRequests.Desk(), present) is var answer && !_seat.Follow() ? answer as SolveTold<SolveHistoryPage> : null;
        public string? Held() => _seat.Why(D02.ShellPreview.CommitRow, null);
        // The sheet may be closing right now, or another one opening.
        public void Tell() => Callable.From(_tells).CallDeferred();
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

        // Why a start opens nothing may name a folder of the solver's: the window says it, and the log does not.
        public (ulong Job, string? Answer, string? Why) Begin(string request) =>
            _library.LifecycleStart(_host, request, out var job) == HostLibrary.Ok ? (job, _library.Answer(_host), null) : (0, null, _library.LastError(_host));

        // A host that is busy says nothing of the job, which goes on.
        public (bool Stands, ulong Done, ulong Total)? At(ulong job) =>
            _library.Jobs(_host) == HostLibrary.Ok ? SessionLifecycle.ReadCourse(_library.Answer(_host), job) : (false, 0, 0);

        public void Drop(ulong job)
        {
            _library.CancelJob(_host, HostLibrary.JobOpening, job, out _);
            // The host is followed where this is called: SessionLifecycle.Stops goes on with its Follow().
        }

        public (string? Answer, string? Why) Take(ulong job, string? givesUp) =>
            (givesUp == null ? _library.LifecycleTake(_host, job) : _library.Lifecycle(_host, SessionLifecycle.Taking(job, givesUp))) == HostLibrary.Ok ? (_library.Answer(_host), null)
            : _library.LastError(_host) is var why && why.StartsWith(ServiceAnswers.Busy, StringComparison.Ordinal) ? (null, null) : (null, why);
    }
}

/// <summary>A question of <see cref="SessionLifecycle"/>: a sheet inside the window in the form of the consent sheet, its title,
/// its lines and one button for each answer, the first of which takes the keyboard (<see cref="SolveQuestion.Begins"/>: the one that stays, where a yes loses something). Leaving the sheet (Escape, or a click beside it)
/// gives the last answer. The question of a new solve shows its two bodies too (<see cref="PuzzleBodyView"/>), and how the solve
/// starts (<see cref="SolveStartView"/>).</summary>
internal sealed partial class SolveQuestionSheet : ChromeOverlay
{
    private readonly Func<PuzzleChoice> _bodies;
    private readonly Func<SolveQuestion, string, MixWish?, SolveQuestion?> _choose;
    private SolveQuestion? _question;
    private VBoxContainer? _lines;

    /// <summary>The solver's answer, with the press that gave it, or null where the solver left the sheet.</summary>
    public event Action<SolveQuestion, (string Word, UserEvent? Pressed)>? Answered;

    /// <summary>Runs in each frame of the window, whether a question stands or not.</summary>
    public Action? Framed { get; set; }

    public override void _Process(double delta) => Framed?.Invoke();

    /// <param name="tokens">The tokens in use.</param>
    /// <param name="bodies">The two bodies that the puzzle of a new solve is chosen by.</param>
    /// <param name="choose">Puts the chosen puzzle and its start into the question that stands (<see cref="SessionLifecycle.Choose"/>).</param>
    public SolveQuestionSheet(Func<TokenSet> tokens, Func<PuzzleChoice> bodies, Func<SolveQuestion, string, MixWish?, SolveQuestion?> choose) : base(tokens, .36f, .18f)
    {
        (_bodies, _choose) = (bodies, choose);
        Name = "SolveQuestionSheet";
        Closed += () => Answer(null, null);
    }

    public void Ask(SolveQuestion question)
    {
        // A count that goes on changes the lines alone: a button that is built anew loses the press that is on it.
        if (IsOpen && _lines is { } standing && question.OnlyLinesOf(_question))
        {
            _question = question;
            Tell(standing, question);
            return;
        }
        // A question that still stands is replaced here as SessionLifecycle has replaced it: it gets no answer.
        foreach (var child in Panel.GetChildren())
        {
            Panel.RemoveChild(child);
            child.QueueFree();
        }
        var column = new VBoxContainer();
        column.AddChild(ChromeWidgets.Text(question.Title, "QuestionTitle", true));
        var row = new HFlowContainer { Alignment = FlowContainer.AlignmentMode.End };
        Button? begins = null;
        foreach (var word in question.Answers)
        {
            var button = ChromeWidgets.Tool(word, word);
            button.Name = "SolveQuestion" + word;
            if (question.Begins == word) begins = button;
            button.FocusMode = FocusModeEnum.All;
            // A replaced question detaches its buttons. A count update deliberately keeps them.
            bool drawn = false;
            button.Draw += () => drawn = true;
            void Answer(string choice, UserEvent press)
            {
                if (drawn && button.IsVisibleInTree()) this.Answer(choice, press);
            }
            button.Pressed += () => Answer(word, UserEvent.Click(SessionLifecycle.QuestionInput));
            row.AddChild(button);
        }
        var first = row.GetChildren().OfType<Button>().First();
        if (question.Leads)
        {
            first.ThemeTypeVariation = ControlSlots.MainTool;
        }
        var lines = new VBoxContainer();
        Tell(lines, question);
        if (question.Puzzle is { } puzzle)
        {
            var starts = new SolveStartView(first, mix => Choose(_question?.Puzzle, mix, lines));
            column.AddChild(Bodies(puzzle, lines, first, starts));
            column.AddChild(starts);
            starts.Of(puzzle);
        }
        column.AddChild(lines);
        column.AddChild(new HSeparator());
        Sheet(column, row);
        (_question, _lines) = (question, lines);
        Open();
        (begins ?? first).GrabFocus();
    }

    private static void Tell(Control place, SolveQuestion question)
    {
        foreach (var child in place.GetChildren())
        {
            place.RemoveChild(child);
            child.QueueFree();
        }
        foreach (var line in question.Lines)
        {
            var words = ChromeWidgets.Text(line);
            words.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            words.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            place.AddChild(words);
        }
    }

    // The choice goes into the question, whose lines say it in words, and only the question's own button sends it.
    private void Choose(string? puzzle, MixWish? mix, Control lines)
    {
        if (_lines == lines && _question is { } asks && puzzle != null && (asks.Puzzle, asks.Mix) != (puzzle, mix) && _choose(asks, puzzle, mix) is { } now)
        {
            _question = now;
            Tell(lines, now);
        }
    }

    // SM-07: the body that is nudged is the one that is chosen.
    private Control Bodies(string puzzle, Control lines, Button confirm, SolveStartView starts)
    {
        var choice = _bodies();
        choice.Begin(puzzle);
        choice.Changed += () =>
        {
            if (_question is { } asks && asks.Puzzle != choice.Chosen.Puzzle)
            {
                Choose(choice.Chosen.Puzzle, asks.Mix, lines);
                starts.Of(choice.Chosen.Puzzle);
            }
        };
        var place = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.Center };
        foreach (var body in choice.Bodies)
        {
            var column = new VBoxContainer();
            column.AddChild(new PuzzleBodyView(Tokens, choice, body, () => confirm.GrabFocus()) { Name = "PuzzleBody" + body.Caption });
            var caption = ChromeWidgets.Text(body.Caption);
            caption.HorizontalAlignment = HorizontalAlignment.Center;
            column.AddChild(caption);
            place.AddChild(column);
        }
        return place;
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
        Safe.Raise(Answered, question, (word ?? question.Stays, pressed));
    }
}

/// <summary>How a new solve starts, on its question: solved, which is chosen beforehand, or mixed. The turns and the seed of the mix
/// stand under More, and either may stay empty. A number that the host would not take keeps the question's Confirm off, with the
/// reason beside it; so does a puzzle that cannot be mixed with the choice itself.</summary>
internal sealed partial class SolveStartView : VBoxContainer
{
    private readonly Button _solved = Choice("Solved"), _mixed = Choice("Mixed"), _more = Choice("More"), _confirm;
    private readonly LineEdit _turns = Field("Turns", MixWish.Usual.ToString("N0", System.Globalization.CultureInfo.InvariantCulture)), _seed = Field("Seed", "random");
    private readonly Label _turnsLabel = ChromeWidgets.Text(MixWay.Standard.Field);
    private readonly HBoxContainer _fields = new();
    private readonly Label _why = ChromeWidgets.Text("");
    private readonly Action<MixWish?> _chosen;
    private MixWay? _way;

    /// <param name="confirm">The question's Confirm.</param>
    /// <param name="chosen">Takes the solver's choice: how the solve is mixed, or null for solved.</param>
    public SolveStartView(Button confirm, Action<MixWish?> chosen)
    {
        (_confirm, _chosen) = (confirm, chosen);
        _solved.ButtonGroup = _mixed.ButtonGroup = new ButtonGroup();
        _solved.ButtonPressed = true;
        var row = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.Center };
        foreach (var button in new[] { _solved, _mixed, _more })
        {
            button.Pressed += Take;
            row.AddChild(button);
        }
        foreach (var (field, label) in new[] { (_turns, _turnsLabel), (_seed, ChromeWidgets.Text(_seed.Name)) })
        {
            field.TextChanged += _ => Take();
            field.TextSubmitted += _ => _confirm.GrabFocus();
            _fields.AddChild(label);
            _fields.AddChild(field);
        }
        _why.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        AddChild(row);
        AddChild(_fields);
        AddChild(_why);
    }

    /// <summary>The question is about this puzzle now.</summary>
    public void Of(string puzzle)
    {
        var missing = SessionLifecycle.NoMix(puzzle);
        _way = SessionLifecycle.WayOf(puzzle);
        _turnsLabel.Text = (_way ?? MixWay.Standard).Field;
        _mixed.Disabled = missing is not null;
        _mixed.TooltipText = missing ?? _mixed.Text;
        if (missing is not null)
        {
            _solved.ButtonPressed = true;
        }
        Take();
    }

    private void Take()
    {
        string? why = null;
        var mixed = _mixed.ButtonPressed;
        var mix = mixed ? MixWish.Read(_turns.Text, _seed.Text, out why, _way) : null;
        _more.Visible = mixed;
        _fields.Visible = mixed && _more.ButtonPressed;
        _why.Text = why ?? (_mixed.Disabled ? $"{_mixed.Text}: {_mixed.TooltipText}" : "");
        _why.Visible = _why.Text.Length > 0;
        _confirm.Disabled = why is not null;
        if (why is null)
        {
            _chosen(mix);
        }
    }

    private static Button Choice(string word)
    {
        var button = ChromeWidgets.Tool(word, word, true);
        button.Name = "SolveStart" + word;
        button.FocusMode = FocusModeEnum.All;
        return button;
    }

    private static LineEdit Field(string name, string empty) => new PlainField { Name = name, PlaceholderText = empty, SizeFlagsHorizontal = SizeFlags.ExpandFill };
}

/// <summary>One of the two bodies on the question of a new solve (SM-07): a drag of the pointer turns it, Left and Right take it to
/// its next stop, and Enter chooses it and gives the keyboard back to the question's Confirm. It draws the body in the still outline
/// of its slot. How it looks and moves is the art round's; until then a body that is let go stands at its stop at once.</summary>
internal sealed partial class PuzzleBodyView : Control
{
    private const int Rows = 6;
    private readonly Func<TokenSet> _tokens;
    private readonly PuzzleChoice _choice;
    private readonly PuzzleBody _body;
    private readonly Action _chosen;
    private bool _held;

    public PuzzleBodyView(Func<TokenSet> tokens, PuzzleChoice choice, PuzzleBody body, Action chosen)
    {
        (_tokens, _choice, _body, _chosen) = (tokens, choice, body, chosen);
        FocusMode = FocusModeEnum.All;
        CustomMinimumSize = Vector2.One * (Rows * tokens().Px("row.height"));
        choice.Changed += QueueRedraw;
    }

    private float Radius => Math.Max(1, Math.Min(Size.X, Size.Y) / 2 - _tokens().Px("space.2"));

    public override void _GuiInput(InputEvent @event)
    {
        switch (@event)
        {
            case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true }:
                _held = true;
                _choice.Choose(_body);
                break;
            case InputEventMouseButton { ButtonIndex: MouseButton.Left }:
                LetGo();
                break;
            // The near side of the body stays under the pointer. A release that the window did not hear lets go too.
            case InputEventMouseMotion motion when _held && (motion.ButtonMask & MouseButtonMask.Left) != 0:
                _choice.Turn(_body, motion.Relative.X / Radius);
                break;
            case InputEventMouseMotion when _held:
                LetGo();
                break;
            case InputEventKey { Pressed: true, Echo: false, Keycode: Key.Left or Key.Right } key:
                _choice.Step(_body, key.Keycode == Key.Right ? 1 : -1);
                break;
            // One press is one step. A held arrow stays with the body, or the focus would walk off to another control.
            case InputEventKey { Pressed: true, Echo: true, Keycode: Key.Left or Key.Right }:
                break;
            case InputEventKey { Pressed: true, Echo: false, Keycode: Key.Enter or Key.KpEnter or Key.Space }:
                _choice.Choose(_body);
                _chosen();
                break;
            default:
                return;
        }
        AcceptEvent();
    }

    private void LetGo()
    {
        _held = false;
        _choice.Settle(_body);
        _chosen();
    }

    public override void _Notification(int what)
    {
        if (what == NotificationFocusEnter || what == NotificationFocusExit)
        {
            QueueRedraw();
        }
    }

    public override void _Draw()
    {
        var tokens = _tokens();
        float line = Math.Max(1, tokens.Px("border.width")), strong = Math.Max(line, tokens.Px("focus.width"));
        var chosen = _choice.Chosen == _body;
        DrawRect(new Rect2(Vector2.Zero, Size).Grow(-strong), tokens.C(chosen ? "selection.background" : "control.border"), false, chosen ? strong : line);
        if (HasFocus())
        {
            DrawRect(new Rect2(Vector2.Zero, Size), tokens.C("control.focus"), false, line);
        }
        Lines(_body.Edges(true), "text.off", line);
        Lines(_body.Lines(), "text.dim", line);
        Lines(_body.Edges(), "text", line);
    }

    private void Lines(IReadOnlyList<(double X, double Y)> ends, string token, float width)
    {
        if (ends.Count > 0)
        {
            DrawMultiline(ends.Select(at => Size / 2 + new Vector2((float)at.X, -(float)at.Y) * Radius).ToArray(), _tokens().C(token), width);
        }
    }
}
