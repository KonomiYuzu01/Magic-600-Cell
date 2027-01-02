using System;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package P4: the history of the open solve. The host keeps it (HostLibrary.Readings.cs), and
/// <see cref="SolveHistory"/> has the rules.</summary>
internal interface IHistoryAdapter : IShellAdapter, ISolveReader
{
    /// <summary>The History dock of this frame. The sample window has a dock of its own and never asks.</summary>
    Control Dock(ChromeFrame frame, CommandRegistry registry);
    /// <summary>The macros that the entries name are read.</summary>
    void Redraw();

    /// <summary>P3: the open solve as a tree of goals, lines and stretches, which the time line and the full list draw. Null in the
    /// sample window and before the panels stand.</summary>
    SolveTree? Tree { get; }

    /// <summary>Whether a part that draws <see cref="Tree"/> is in sight, and whether the part that commits is, which names the open
    /// goal. While neither is, nothing of the tree is read.</summary>
    Func<bool>? TreeSeen { get; set; }
    Func<bool>? GoalSeen { get; set; }
}

internal static partial class ShellAdapters
{
    public static IHistoryAdapter History { get; } = new HistoryAdapter();
}

/// <summary>Brings the receipts and one page a frame to <see cref="SolveHistory"/>, and sends what a press comes to by the one
/// way to the session (<see cref="SessionGate"/>).</summary>
internal sealed class HistoryAdapter : IHistoryAdapter, ISolveReader
{
    private SolveHistory _history = new();
    private SolveHistoryPanel? _panel;
    private readonly NextSteps _next = new(() => (long)Engine.GetFramesDrawn());
    private StepButtons? _steps;
    private AdapterSeat? _seat;
    // What the solver did for the press that may be sent some frames later.
    private UserEvent? _by;

    public string? Missing => null;
    public SolveTree? Tree { get; private set; }
    public Func<bool>? TreeSeen { get; set; }
    public Func<bool>? GoalSeen { get; set; }

    public Control Dock(ChromeFrame frame, CommandRegistry registry)
    {
        _history = new SolveHistory();
        _panel = new SolveHistoryPanel(_history, () => frame.Tokens, Label(registry))
        {
            Unavailable = (row, argument) => _seat is not { } seat ? SessionRows.NoSession : registry.Commands.ContainsKey(row) ? seat.Why(row, argument) : RowWords.NotBuilt,
            MacroOf = record => ShellAdapters.Macros.Macro(record),
            Next = undo => _next.Words(undo, Label(registry)),
        };
        Tree = ShellChrome.SampleOn ? null : new SolveTree(new TreeHost(this), Label(registry));
        return _panel;
    }

    private static Func<string, string?> Label(CommandRegistry registry) => row => registry.Commands.TryGetValue(row, out var command) ? command.Label : null;

    public void Redraw() => _panel?.Refresh();

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero || _panel is not { } panel)
        {
            return;
        }
        _seat = seat;
        panel.Command += Press;
        seat.Feed.Received += Take;
        seat.Feed.Closed += CloseAll;
        seat.Frame.Rebuilt += panel.Refresh;
        seat.Frame.Recoloured += panel.Refresh;
        Place(seat);
        ShellAdapters.Past.Attach(seat, _history.StepOf, () => _history.Opened, PresentEntry, _history.Compare);
        _history.Changed += ShellAdapters.Past.Redraw;
        ShellAdapters.Own.Attach(seat);
        if (seat.Feed.Last is { } last)
        {
            _history.Take(last);
            Tree?.Take(last);
            _next.Take(last, Label(seat.Registry));
        }
        panel.Refresh();
    }

    public void Detach()
    {
        _history.Changed -= ShellAdapters.Past.Redraw;
        ShellAdapters.Past.Detach();
        ShellAdapters.Own.Detach();
        if (_seat is { } seat && _panel is { } panel)
        {
            panel.Command -= Press;
            seat.Feed.Received -= Take;
            seat.Feed.Closed -= CloseAll;
            seat.Frame.Rebuilt -= panel.Refresh;
            seat.Frame.Recoloured -= panel.Refresh;
            _next.Changed -= SayNext;
            if (_steps is { } steps)
            {
                seat.Frame.Rebuilt -= steps.Dress;
                seat.Frame.Recoloured -= steps.Dress;
                if (GodotObject.IsInstanceValid(steps)) steps.QueueFree();
            }
        }
        _steps = null;
        _history.Close();
        Tree?.Close();
        _next.Close();
        (_seat, _panel, Tree, TreeSeen, GoalSeen) = (null, null, null, null, null);
    }

    // Beside the place in the history, which counts the same steps.
    private void Place(AdapterSeat seat)
    {
        _steps = new StepButtons(() => seat.Frame.Tokens, undo => _next.Words(undo, Label(seat.Registry)), row => RowGate.Tip(seat.Why, row, null), row => Press(row, null));
        var bar = seat.Frame.BarTools;
        bar.AddChild(_steps);
        if (bar.GetNodeOrNull("PositionReadout") is { } place) bar.MoveChild(_steps, place.GetIndex());
        seat.Frame.Rebuilt += _steps.Dress;
        seat.Frame.Recoloured += _steps.Dress;
        _next.Changed += SayNext;
    }

    private void SayNext() { _panel?.SayNext(); _steps?.Refresh(); }

    public bool Handles(string command, string? argument) => SolveHistory.Handles(command, argument) || (!ShellChrome.SampleOn && ShellAdapters.Past.Handles(command, argument));
    public string? Unavailable(string command, string? argument) => !ShellChrome.SampleOn && ShellAdapters.Past.Handles(command, argument) ? ShellAdapters.Past.Unavailable(command, argument) : _history.Why(command, argument);

    /// <summary>At most one page, after the frame is submitted, and none while the dock is out of sight, a turn moves or a key
    /// is on its way or waits for its turn: a reading ends the keys, and the list can wait.</summary>
    public void Step(ulong adopted)
    {
        // A long return first: its words have been on the screen, and the frame after this one comes when the host is done.
        if (_seat is { } seat && _history.Go(seat.Prepare) is { } press)
        {
            Send(seat, SolveHistory.ReturnRow, press, _by);
        }
        _history.Watch(_panel?.IsVisibleInTree() == true);
        bool seen = _panel?.IsVisibleInTree() == true, waits = D02.ShellTurn.Runs || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0;
        _history.Step(this, !seen || waits);
        // The dock's own page names the two steps as well, so nothing is read twice while it is in sight.
        if (_next.Due && !waits && (!seen || _history.Moves.Stands)) _next.Step(this, _history.Present, _history.Moves is { Stands: true, Shown: { } page } ? page : null);
        ShellAdapters.Past.Step(waits);
        // After the frame was drawn, so the words of a question have been on the screen when its answer comes.
        Tree?.Step(TreeSeen?.Invoke() == true, waits, GoalSeen?.Invoke() == true);
    }

    // What the tree asks of the session: the readings of this adapter, and its rows by the same gate as every other press.
    private sealed class TreeHost(HistoryAdapter of) : IRailHost
    {
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => of.Read(request, present);
        public string? Prepare() => of._seat is { } seat ? seat.Prepare() : SessionRows.NoSession;
        public SentCall Send(string row, string args, bool confirms) => of._seat is { } seat
            ? seat.Send(row, args, UserEvent.Click("history tree") with { Confirms = confirms }) : new SentCall(SentState.NotSent, Why: SessionRows.NoSession);
        public void Say(string row, string why)
        {
            if (of._seat is { } seat) seat.Frame.Say($"{(seat.Registry.Commands.TryGetValue(row, out var command) ? command.Label : row)}: {RowWords.Plain(why)}", true);
        }
    }

    /// <summary>K2 P2: the host ends the keys on their way before it answers, and one of them may open another solve. The window
    /// goes over to it before the answer is used.</summary>
    public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
    {
        if (_seat is not { Library: { } library } seat)
        {
            return request.Failed(SessionRows.NoSession);
        }
        var answer = library.SolveRead(seat.Host, request, present);
        return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;
    }

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (!ShellChrome.SampleOn && ShellAdapters.Past.Handles(command, argument)) { ShellAdapters.Past.Execute(command, argument, asked); return; }
        if (command == SolveHistory.ShowRow)
        {
            // The moves are all that the dock shows.
            return;
        }
        if (command == SolveHistory.ToggleRow)
        {
            _history.Toggle(argument);
            if (_history.Opened is { } chosen) ShellAdapters.Past.SelectionChanged(chosen);
            return;
        }
        if (_seat is not { } seat)
        {
            return;
        }
        if (command == SolveHistory.OpenRow)
        {
            Open(seat);
            return;
        }
        if (command == SolveHistory.MarkRow && argument is null && _panel is { } panel)
        {
            if (seat.Prepare() is { } busy)
            {
                Say(seat, command, busy);
                return;
            }
            ShellAdapters.Reveal(seat, command, () => _panel, OpenPanel, () =>
            {
                _history.Name();
                ShellAdapters.Focus(panel.PlaceName);
            });
            return;
        }
        if (_history.Opens(command, argument))
        {
            ShellAdapters.Reveal(seat, command, () => _panel, OpenPanel, () => _history.Hold(command, argument, why =>
            {
                if (why is null) Carry(command, argument, asked);
                else Say(seat, command, why);
            }));
            return;
        }
        Carry(command, argument, asked);
    }

    private void Carry(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat)
        {
            return;
        }
        // The keys on their way come first: what they did is in the receipts, and the press is not for that solve.
        if (seat.Prepare() is { } busy)
        {
            Say(seat, command, busy);
            return;
        }
        _by = asked;
        Send(seat, command, _history.Press(command, argument, this), asked);
        if (_history.Asked != null && _panel?.IsVisibleInTree() != true)
        {
            ShellAdapters.Reveal(seat, command, () => _panel, OpenPanel, () => { });
        }
    }

    // The panel has no field for the keys, so they stay where they are: with the focus on its list, an arrow key would go on to a field.
    private void Open(AdapterSeat seat)
    {
        if (_panel?.IsVisibleInTree() == true)
        {
            seat.Frame.Say(SolveHistoryWords.Stands);
            return;
        }
        ShellAdapters.Reveal(seat, SolveHistory.OpenRow, () => _panel, OpenPanel, () => { });
    }

    private static void OpenPanel(ChromeFrame frame) => frame.Reveal(DockSide.Right, "history");

    private void Send(AdapterSeat seat, string command, SolvePress press, UserEvent? asked)
    {
        if (press.Why is { } why)
        {
            Say(seat, command, why);
        }
        else if (press.Copy is { } text)
        {
            DisplayServer.ClipboardSet(text);
            seat.Frame.Say(SolveHistoryWords.Copied(press.Entry));
        }
        else if (press is { Letters: { } letters, Args: { } word })
        {
            ShellAdapters.Macros.Name(word, letters);
        }
        else if (press is { Row: { } row, Args: { } args })
        {
            var sent = seat.Send(row, args, asked is null ? null : asked with { Confirms = press.Confirms });
            // A receipt says its own refusal.
            if (_history.Sent(press, sent) is { } not && sent.Receipt is null)
            {
                Say(seat, row, not);
            }
        }
    }

    // The button names the next step, and the press is for that one: what is on its way until the row runs may be another.
    private void Press(string row, string? argument)
    {
        var press = UserEvent.Click("history");
        _seat?.Run(row, argument, argument is null && row is SessionRows.Undo or SessionRows.Redo ? press with { Step = _next.Named(row == SessionRows.Undo) } : press);
    }

    private void CloseAll() { _history.Close(); Tree?.Close(); _next.Close(); ShellAdapters.Past.Closed(); }
    // The entry where the solve stands now, or 0 at its start. The list says it while it is read; out of sight it is not, and is asked.
    private long? PresentEntry() => _history.Moves is { Stands: true, Shown: { } page } ? page.At
        : _history.Present is { } present && Read(SolveRequests.History(false, 1), present) is SolveTold<SolveHistoryPage> told ? told.Value.At : null;

    private void Take(CommandReceipt receipt)
    {
        _history.Take(receipt);
        Tree?.Take(receipt);
        ShellAdapters.Past.Take(receipt);
        string? stepped = _seat is { } seat ? _next.Take(receipt, Label(seat.Registry)) : null;
        if ((stepped ?? SolveHistory.Jumped(receipt)) is { } words)
        {
            _seat?.Frame.Say(words);
        }
    }

    private static void Say(AdapterSeat seat, string row, string why) => seat.Frame.Say($"{seat.Registry.Commands[row].Label}: {RowWords.Plain(why)}", true);
}
