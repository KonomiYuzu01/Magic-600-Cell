using System;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package P4: the history of the open solve. The host keeps it (HostLibrary.Readings.cs), and
/// <see cref="SolveHistory"/> has the rules.</summary>
internal interface IHistoryAdapter : IShellAdapter, ISolveReader
{
    /// <summary>The History dock of this frame. The sample window has a dock of its own and never asks.</summary>
    Control Dock(ChromeFrame frame, CommandRegistry registry, LayoutHistory window);
    /// <summary>The macros that the entries name are read.</summary>
    void Redraw();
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
    private AdapterSeat? _seat;
    // What the solver did for the press that may be sent some frames later.
    private UserEvent? _by;

    public string? Missing => null;

    public Control Dock(ChromeFrame frame, CommandRegistry registry, LayoutHistory window)
    {
        _history = new SolveHistory();
        _panel = new SolveHistoryPanel(_history, window, () => frame.Tokens, row => registry.Commands.TryGetValue(row, out var command) ? command.Label : null)
        {
            Unavailable = (row, argument) => _seat is not { } seat ? SessionRows.NoSession : registry.Commands.ContainsKey(row) ? seat.Why(row, argument) : RowWords.NotBuilt,
            MacroOf = record => ShellAdapters.Macros.Macro(record),
        };
        return _panel;
    }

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
        ShellAdapters.Past.Attach(seat, DescribeEntry, () => _history.ShowsLayout ? null : _history.Opened, PresentEntry);
        ShellAdapters.Own.Attach(seat);
        if (seat.Feed.Last is { } last)
        {
            _history.Take(last);
        }
        panel.Refresh();
    }

    public void Detach()
    {
        ShellAdapters.Past.Detach();
        ShellAdapters.Own.Detach();
        if (_seat is { } seat && _panel is { } panel)
        {
            panel.Command -= Press;
            seat.Feed.Received -= Take;
            seat.Feed.Closed -= CloseAll;
            seat.Frame.Rebuilt -= panel.Refresh;
            seat.Frame.Recoloured -= panel.Refresh;
        }
        _history.Close();
        (_seat, _panel) = (null, null);
    }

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
        _history.Step(this, _panel?.IsVisibleInTree() != true || D02.ShellTurn.Runs || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);
        ShellAdapters.Past.Step(D02.ShellTurn.Runs || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);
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
            _history.Show(argument == "layout");
            return;
        }
        if (command == SolveHistory.ToggleRow)
        {
            _history.Toggle(argument);
            if (!_history.ShowsLayout && _history.Opened is { } chosen) ShellAdapters.Past.SelectionChanged(chosen);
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
                _history.Show(false);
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

    private void Press(string row, string? argument) => _seat?.Run(row, argument, UserEvent.Click("history"));

    private void CloseAll() { _history.Close(); ShellAdapters.Past.Closed(); }
    // The entry where the solve stands now, or 0 at its start. The list says it while it is read; out of sight it is not, and is asked.
    private long? PresentEntry() => _history.Moves is { Stands: true, Shown: { } page } ? page.At
        : _history.Present is { } present && Read(SolveRequests.History(false, 1), present) is SolveTold<SolveHistoryPage> told ? told.Value.At : null;
    private (int? Step, int Total) DescribeEntry(long entry)
    {
        if (_history.Moves is not { Stands: true, Shown: { Next: null } page }) return (null, 0);
        for (int i = 0; i < page.Entries.Count; i++) if (page.Entries[i].Entry == entry) return (page.Entries.Count - i, page.Entries.Count);
        return (null, page.Entries.Count);
    }

    private void Take(CommandReceipt receipt)
    {
        _history.Take(receipt);
        ShellAdapters.Past.Take(receipt);
        if (SolveHistory.Jumped(receipt) is { } words)
        {
            _seat?.Frame.Say(words);
        }
    }

    private static void Say(AdapterSeat seat, string row, string why) => seat.Frame.Say($"{seat.Registry.Commands[row].Label}: {RowWords.Plain(why)}", true);
}
