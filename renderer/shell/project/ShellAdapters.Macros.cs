using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package P4: the macro library of the open solve and the draft. The host keeps both (HostLibrary.Readings.cs),
/// and <see cref="SolveMacros"/> has the rules.</summary>
internal interface IMacrosAdapter : IShellAdapter
{
    /// <summary>The Library dock of this frame. The sample window has a library of its own and never asks.</summary>
    Control Dock(ChromeFrame frame, CommandRegistry registry);

    /// <summary>The macro of a record, for its tile beside its name in another panel, or null while it is not read.</summary>
    SolveMacro? Macro(string record);
    void Redraw();
    /// <summary>What a recording that still runs is called in the question before a close or another solve, or null.</summary>
    (string Name, string Of)? Recording { get; }
    /// <summary>Asks for the name of a macro from entries of the history: the args and the turns that the host gave.</summary>
    void Name(string args, long letters);
    /// <summary>Opens the Library's naming question filled with a literal word, or returns one sentence why it is not one.</summary>
    string? NameWord(string? text, string? emptyWhy = null);
    (System.Collections.Generic.IReadOnlyList<SolveMacro> Macros, string? Why) ExportTargets();
    System.Collections.Generic.IEnumerable<string> KnownNames();
}

internal static partial class ShellAdapters
{
    public static IMacrosAdapter Macros { get; } = new MacrosAdapter();
}

/// <summary>Brings the receipts and one reading a frame to <see cref="SolveMacros"/>. A press in the dock, a key, the palette
/// and a row's menu all come to <see cref="Execute"/>, which sends what the press comes to by the one way to the session
/// (<see cref="SessionGate"/>).</summary>
internal sealed class MacrosAdapter : IMacrosAdapter, ISolveReader
{
    private SolveMacros _macros = new();
    private SolveMacrosPanel? _panel;
    private AdapterSeat? _seat;

    public string? Missing => null;

    public Control Dock(ChromeFrame frame, CommandRegistry registry)
    {
        _macros = new SolveMacros();
        _macros.Told += () => { ShellAdapters.History.Redraw(); ShellAdapters.Draft.Redraw(); };
        _panel = new SolveMacrosPanel(_macros, () => frame.Tokens)
        {
            Unavailable = (row, argument) => _seat is not { } seat ? SessionRows.NoSession : registry.Commands.ContainsKey(row) ? seat.Why(row, argument) : RowWords.NotBuilt,
            RailOrder = () => ShellAdapters.Rail.Order,
        };
        return _panel;
    }

    public SolveMacro? Macro(string record) => _macros.Macro(record);
    public (System.Collections.Generic.IReadOnlyList<SolveMacro> Macros, string? Why) ExportTargets() => _macros.ExportTargets();
    public System.Collections.Generic.IEnumerable<string> KnownNames() => _macros.List.Shown?.Macros.Select(m => m.Name) ?? Array.Empty<string>();
    public void Redraw() => _panel?.Refresh();
    public void Name(string args, long letters)
    {
        if (_seat is not { } seat || _panel is not { } panel) return;
        ShellAdapters.Reveal(seat, SolveMacros.OpenRow, () => _panel, OpenPanel, () =>
        {
            _macros.Name(args, letters);
            ShellAdapters.Focus(panel.NameField);
        });
    }

    public string? NameWord(string? text, string? emptyWhy = null)
    {
        if (text == null) return emptyWhy ?? SolveMacros.BadWord;
        if (_seat is not { } seat || _panel is not { } panel || _macros.Present == null) return SessionRows.NoSession;
        var (_, _, _, why) = SolveMacros.ParseWord(text);
        if (why != null) return why;
        ShellAdapters.Reveal(seat, SolveMacros.OpenRow, () => _panel, OpenPanel, () =>
        {
            if (_macros.NameWord(text) is { } late) seat.Frame.Say($"Save to Library: {RowWords.Plain(late)}", true);
            else ShellAdapters.Focus(panel.NameField);
        });
        return null;
    }

    private static void OpenPanel(ChromeFrame frame) => frame.Reveal(DockSide.Left, "library");

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero || _panel is not { } panel)
        {
            return;
        }
        _seat = seat;
        panel.Command += Press;
        panel.Menu += Menu;
        seat.Feed.Received += _macros.Take;
        seat.Feed.Closed += _macros.Close;
        seat.Frame.Rebuilt += panel.Refresh;
        seat.Frame.Recoloured += panel.Refresh;
        if (seat.Feed.Last is { } last)
        {
            _macros.Take(last);
        }
        panel.Refresh();
    }

    public void Detach()
    {
        if (_seat is { } seat && _panel is { } panel)
        {
            panel.Command -= Press;
            panel.Menu -= Menu;
            seat.Feed.Received -= _macros.Take;
            seat.Feed.Closed -= _macros.Close;
            seat.Frame.Rebuilt -= panel.Refresh;
            seat.Frame.Recoloured -= panel.Refresh;
        }
        _macros.Close();
        (_seat, _panel) = (null, null);
    }

    public (string Name, string Of)? Recording => _macros.Unstopped(this);

    public bool Handles(string command, string? argument) =>
        SolveMacros.Handles(command, argument) || (command == SolveCrossing.OnRow && _macros.Recordings.Capturing != null);

    public string? Unavailable(string command, string? argument) => _seat is null ? SessionRows.NoSession
        : command == SolveCrossing.OnRow && _macros.Recordings.Capturing != null ? ShellAdapters.Crossing.Unavailable(command, argument)
        : _macros.Why(command, argument);

    /// <summary>At most one reading, after the frame is submitted, and none while the dock is out of sight, a turn moves or a
    /// key is on its way or waits for its turn.</summary>
    public void Step(ulong adopted) => _macros.Step(this, _panel?.IsVisibleInTree() == true, D02.ShellTurn.Runs || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);

    /// <summary>The host ends the keys on their way before it answers, and one of them may open another solve. The window goes
    /// over to it before the answer is used.</summary>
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
        if (_seat is not { } seat)
        {
            return;
        }
        if (command == SolveMacros.OpenRow && _panel is { } panel)
        {
            ShellAdapters.Reveal(seat, command, () => _panel, OpenPanel, () => ShellAdapters.Focus(panel.Filter));
            return;
        }
        if (command == SolveMacros.PhaseRow)
        {
            _macros.Activate(argument);
            seat.Frame.Say(SolveMacroWords.Goes(_macros.Active));
            return;
        }
        // Nothing is read while the Library is closed, so it opens first. The row waits there for the reading, and runs once.
        if (_macros.Opens(command, argument))
        {
            ShellAdapters.Reveal(seat, command, () => _panel, OpenPanel, () => _macros.Hold(command, argument, why =>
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
        if (_seat is not { } seat) return;
        // The keys on their way come first: what they did is in the receipts, and a row that they changed is not asked for.
        if (seat.Prepare() is { } busy)
        {
            Say(seat, command, busy);
            return;
        }
        bool crossing = command == SolveCrossing.OnRow && _macros.Recordings.Capturing != null;
        string? crossingArg = argument;
        if (crossing) (command, argument) = (RecordingCall.Stop, SolveRecordings.RecPrefix + _macros.Recordings.Capturing);
        SentCall Send(string row, string args, bool confirms) => seat.Send(row, args, asked is null ? null : asked with { Confirms = confirms });
        HostPreview? Preview() => seat.Library is { } library && library.PreviewState(seat.Host) == HostLibrary.Ok ? HostPreview.Read(library.Answer(seat.Host)) : null;
        if (SolveMacros.OfBlock(argument))
        {
            _macros.Change(argument!, (row, args) => Send(row, args, false), Preview);
            return;
        }
        var press = _macros.Press(command, argument);
        if (press.Why is { } why)
        {
            Say(seat, command, why);
        }
        else if (press is { Row: { } row, Args: { } args })
        {
            var sent = Send(row, args, press.Confirms);
            if (_macros.Sent(press, sent) is { } done)
            {
                seat.Frame.Say(done);
            }
            else if (press.Copy != null)
            {
                _macros.Copied((of, with) => Send(of, with, false), Preview);
            }
            // A receipt says its own refusal.
            else if (sent.Receipt is null && _macros.Refused is { } not)
            {
                Say(seat, row, not);
            }
            if (crossing && _macros.Recordings.Capturing == null)
            {
                ShellAdapters.Crossing.Execute(SolveCrossing.OnRow, crossingArg, asked);
            }
        }
    }

    private void Press(string row, string? argument) => _seat?.Run(row, argument, UserEvent.Click("library"));

    /// <summary>The menu of a macro's row, in the window's one context menu, whose choice runs as every row does.</summary>
    private void Menu(string argument, Vector2 at)
    {
        if (_seat is { Frame.Keys: { } keys } seat && seat.Frame.Overlays.GetChildren().OfType<ContextMenuOverlay>().FirstOrDefault() is { } menu && _macros.Menu(argument) is { Count: > 0 } entries)
        {
            menu.Open(new ContextMenu(new RadialMenu("macro", "Macro", entries), null), keys, at);
        }
    }

    private static void Say(AdapterSeat seat, string row, string why) => seat.Frame.Say($"{seat.Registry.Commands[row].Label}: {RowWords.Plain(why)}", true);
}
