using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.Editor;

namespace Magic600.Shell;

/// <summary>K2's package V1: what the solver's own programs draw. The host's exports are declared in HostLibrary.Views.cs,
/// the panel's rules are in <see cref="OwnView"/>.</summary>
internal interface IViewsAdapter : IShellAdapter
{
    /// <summary>P7.41: what another author drew goes at once, since the solver took a consent back.</summary>
    void Withdrawn();

    /// <summary>Esc: a script waits for a click no more. False when none did.</summary>
    bool Escape();

    /// <summary>Whether a script waits for a click, as the views last read it.</summary>
    bool Waits { get; }

    /// <summary>The marks of a script that stand on the puzzle now.</summary>
    IReadOnlyList<PuzzleMark> Marked { get; }

    /// <summary>The controls of the active scripts (K2, the owner's pick Q9.3 a). A turn of one goes to the host in the next frame, and runs the
    /// script where it only reads.</summary>
    ScriptInputs Inputs { get; }

    /// <summary>The parameter that the next click on the puzzle fills, with the row of its script, or null.</summary>
    (string Row, string Name)? Wants { get; }

    /// <summary>The next click on the puzzle is for the control <paramref name="at"/> of the script <paramref name="row"/>. Why not, or null.</summary>
    string? Picks(string row, int at);
}

internal static partial class ShellAdapters
{
    public static IViewsAdapter Views { get; } = new ViewsAdapter();
}

/// <summary>Script panel 1 shows the drawing. Each frame asks the host for one number, and only another number is read
/// further (<see cref="OwnView.Follow"/>): no frame waits for a program or its layout, which the host makes on the run's own
/// thread. A script that waits for a piece, a place or an orbit gets the solver's next click, and the row program.again runs the
/// last script once more with its inputs. The turn of a script's control runs it too, where it only reads. All of them send the script's own
/// row; none commits.</summary>
internal sealed class ViewsAdapter : IViewsAdapter
{
    private const string Panel = "slot.1", AgainRow = OwnView.AgainRow, Line = "OwnViewAsks";
    private readonly OwnView _view = new();
    private readonly PuzzleMarksOverlay _marks = new();
    private AdapterSeat? _seat;
    private D02.ShellOwnView? _panel;
    private Asked? _host;
    // The mark whose details are on the panel.
    private (ulong Generation, int Mark) _picked = (0, -1);
    // What the views say of the script that waits, or null while they are to be told again.
    private string? _line;
    // The run that the solver asked for again, until what they chose before it is settled.
    private (string Row, UserEvent? By)? _wish;

    public ScriptInputs Inputs { get; } = new();

    public string? Missing => null;

    public IReadOnlyList<PuzzleMark> Marked => _marks.Shown;

    public bool Handles(string command, string? argument) => _seat != null && (command == AgainRow || command == OwnView.PoseTreeRow);

    public string? Unavailable(string command, string? argument)
    {
        if (command == OwnView.PoseTreeRow)
        {
            if (_seat?.Feed.Last?.Moment is not { } moment) return SessionRows.NoSession;
            if (moment.Mode == "jumble_off") return "Jumble is off";
            return OwnView.ParsePoseTreeArgument(argument, D02.ShellPick.Selection?.Piece).Error;
        }
        return _view.NoAgain;
    }

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (command == OwnView.PoseTreeRow)
        {
            PoseTree(argument);
            return;
        }
        if (_view.NoAgain is { } why)
        {
            _seat?.Frame.Say(RowWords.Plain(why), true);
            return;
        }
        _wish = ("", asked);
    }

    private void PoseTree(string? argument)
    {
        if (_seat is not { Library: { } library } seat) return;
        if ((seat.Prepare() ?? ShellAdapters.Services.Held()) is { } no)
        {
            seat.Frame.Say(RowWords.Plain(no), true);
            return;
        }
        (string? piece, bool right, string? error) = OwnView.ParsePoseTreeArgument(argument, D02.ShellPick.Selection?.Piece);
        if (error != null || piece == null)
        {
            seat.Frame.Say(RowWords.Plain(error ?? "select a piece or name one"), true);
            return;
        }
        if (library.OwnViewPoseTree(seat.Host, piece, right, out _) != HostLibrary.Ok)
        {
            seat.Frame.Say(RowWords.Plain(library.LastError(seat.Host)), true);
            return;
        }
        // The solver asked for the tree, so the panel that shows it opens, over the fold too.
        seat.Frame.Reveal(DockSide.Right, Panel);
    }

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero)
        {
            return;
        }
        _seat = seat;
        _host = new Asked(seat.Library, seat.Host);
        _marks.Attach(seat);
        _panel = new D02.ShellOwnView(_view, () => seat.Frame.Tokens, Run, Stop, Share, Source, ToggleMarks, () => _marks.Hidden);
        // P7.45: the tool that the solver opened by its name stands over what it drew.
        Control stands = _panel;
        if (ShellAdapters.Editor.Panel is { } editor)
        {
            var column = new VBoxContainer { Name = "ScriptPanelTool", SizeFlagsVertical = Control.SizeFlags.ExpandFill };
            column.AddChild(editor.ToolHead());
            _panel.SizeFlagsVertical = Control.SizeFlags.ExpandFill;
            column.AddChild(_panel);
            stands = column;
        }
        seat.Frame.SetContent(Panel, stands);
        seat.Frame.Recoloured += _panel.Refresh;
        seat.Frame.Recoloured += Undress;
        seat.Frame.Rebuilt += Undress;
    }

    public void Detach()
    {
        _marks.Detach(_seat);
        _view.Forget();
        Inputs.Forget();
        if (_seat is { } seat && _panel is { } panel)
        {
            Tell(seat);
            seat.Frame.Recoloured -= panel.Refresh;
            seat.Frame.Recoloured -= Undress;
            seat.Frame.Rebuilt -= Undress;
            Dress(seat);
        }
        (_seat, _panel, _host, _picked, _line, _wish) = (null, null, null, (0, -1), null, null);
    }

    public void Step(ulong adopted)
    {
        if (_seat is not { Library: { } library } seat || _panel is not { } panel || _host is not { } host)
        {
            return;
        }
        if (_view.Follow(host))
        {
            Inputs.Read(_view.Inputs, _view.Asks != null);
            _view.Stood(Now);
            panel.Refresh();
            Tell(seat);
        }
        Pick(library, seat, panel);
        _marks.Step(seat, _view, adopted);
        _view.Clicked(D02.ShellPick.Pressed.Count, D02.ShellPick.Pressed.Found is { } chosen ? (chosen.Piece, chosen.Revision) : null, D02.ShellPick.Pressed.Found?.Slot);
        Dress(seat);
        Shares(library, seat);
        // What the solver chose before a run is the run's: a click that has not come back, a piece that is being found, and the
        // host's word of either, which would void a run that reads the solver's choices. Behind a long act nothing waits: what comes
        // then is refused.
        if (seat.Busy() == null && (seat.Waits() || D02.ShellPick.Picking || ShellAdapters.Find.Seeks || !ShellAdapters.Filters.Told))
        {
            return;
        }
        Give(library, seat);
        Again(library, seat);
        Turned(library, seat);
    }

    // The turn of a control: the host has its value at once and says from then on of the drawing that it is of another one, and the script's
    // row is sent when nothing runs.
    private void Turned(HostLibrary library, AdapterSeat seat)
    {
        var now = Time.GetTicksMsec() / 1000.0;
        if (Inputs.Next(now, _view.Run is { Status: "running" }, _view.Run is { Stopped: true }) is not { } wish)
        {
            return;
        }
        var no = wish.Run ? seat.Busy() ?? ShellAdapters.Services.Held() : null;
        wish = wish with { Run = wish.Run && no == null };
        var code = library.OwnViewHold(seat.Host, wish.Row, wish.Values, wish.Run);
        if (code == HostLibrary.Unavailable)
        {
            Inputs.Later(now);
            return;
        }
        if (code != HostLibrary.Ok)
        {
            Inputs.Refused(wish);
            seat.Frame.Say(RowWords.Plain($"{OwnView.Name(wish.Row)}: {library.LastError(seat.Host)}"), true);
            return;
        }
        Inputs.Took(wish, now);
        if (no != null)
        {
            Inputs.Drop();
            seat.Frame.Say(RowWords.Plain($"{OwnView.Name(wish.Row)}: {no}"), true);
        }
        else if (wish.Run && OwnView.Ready(library.Answer(seat.Host)) is { } row && !Sent(seat, row, UserEvent.Click("script input")))
        {
            library.OwnViewLeave(seat.Host, 0, false);
        }
    }

    // The gift goes to the script that waits, and with the last one its row is sent.
    private void Give(HostLibrary library, AdapterSeat seat)
    {
        if (_view is not { Asks: { } asks, Gift: { } gift })
        {
            return;
        }
        if ((seat.Busy() ?? ShellAdapters.Services.Held()) is { } no)
        {
            _view.Took();
            seat.Frame.Say(RowWords.Plain(no), true);
            return;
        }
        var code = library.OwnViewGive(seat.Host, asks.Number, gift);
        if (code == HostLibrary.Unavailable)
        {
            return;
        }
        _view.Took();
        if (code != HostLibrary.Ok)
        {
            seat.Frame.Say(RowWords.Plain($"{OwnView.Name(asks.Row)}: {library.LastError(seat.Host)}"), true);
            return;
        }
        if (OwnView.Ready(library.Answer(seat.Host)) == null)
        {
            Inputs.Clicked(asks.Row);
        }
        if (OwnView.Ready(library.Answer(seat.Host)) is { } row && !Sent(seat, row, UserEvent.Click("script input")))
        {
            library.OwnViewLeave(seat.Host, asks.Number, true);
        }
    }

    // Both views say what the script that waits wants, or that a run stands still, for the solver looks there.
    private void Dress(AdapterSeat seat)
    {
        var (words, tip) = _view.Asks is { } asks ? (asks.Text, asks.More) : _view.StandsText is { } stands ? (stands, OwnView.ShareTip) : ("", "");
        if (words == _line)
        {
            return;
        }
        _line = words;
        foreach (var view in new[] { seat.Frame.Global, seat.Frame.Local })
        {
            ViewLine.Set(view, Line, words.Length == 0 ? null : words, tip, seat.Frame.Tokens.C("state.pending"));
        }
    }

    private void Undress() => _line = null;

    // Q1.4: the band above the views says that a script's drawing is out of date. The panel beside them says why.
    private void Tell(AdapterSeat seat) => seat.Frame.States.Say(Special.Drawing, StateBand.Drawing(_view.Stale), () => seat.Frame.RunRow(AgainRow));

    public bool Waits => _view.Asks != null;

    public (string Row, string Name)? Wants => _view.Asks is { } asks ? (asks.Row, asks.Name) : null;

    public string? Picks(string row, int at)
    {
        if (_seat is not { Library: { } library } seat)
        {
            return SessionRows.NoSession;
        }
        return (seat.Prepare() ?? ShellAdapters.Services.Held()) is { } no ? RowWords.Plain(no)
            : library.OwnViewPickInput(seat.Host, row, at) == HostLibrary.Ok ? null : RowWords.Plain($"{OwnView.Name(row)}: {library.LastError(seat.Host)}");
    }

    public bool Escape()
    {
        // The turn that waits behind a run goes with the stop of that run, for which the same press goes on.
        Inputs.Drop();
        if (_seat is not { Library: { } library } seat || _view.Asks is not { } asks)
        {
            return false;
        }
        // A refusal leaves the script to wait for its click.
        if (library.OwnViewLeave(seat.Host, asks.Number, false) != HostLibrary.Ok)
        {
            seat.Frame.Say(RowWords.Plain(library.LastError(seat.Host)), true);
        }
        return true;
    }

    // Runs a script once more with the inputs that the host kept: the one of a row, or with "" the one that ran last.
    private void Again(HostLibrary library, AdapterSeat seat)
    {
        if (_wish is not var (of, asked))
        {
            return;
        }
        _wish = null;
        if ((seat.Prepare() ?? ShellAdapters.Services.Held()) is { } no)
        {
            seat.Frame.Say(RowWords.Plain(no), true);
            return;
        }
        if (library.OwnViewAgain(seat.Host, of) != HostLibrary.Ok)
        {
            seat.Frame.Say(RowWords.Plain(library.LastError(seat.Host)), true);
            return;
        }
        if (OwnView.Ready(library.Answer(seat.Host)) is { } row && !Sent(seat, row, asked))
        {
            library.OwnViewLeave(seat.Host, 0, false);
        }
    }

    // The one way to a run: the script's own row, with the solver's action behind it. Whether it runs.
    private static bool Sent(AdapterSeat seat, string row, UserEvent? asked)
    {
        var sent = seat.Send(row, "{}", asked);
        if (sent.State == SentState.NotSent)
        {
            seat.Frame.Say(RowWords.Plain(sent.Why ?? SessionRows.NoSession), true);
        }
        return sent.State == SentState.Running;
    }

    private void ToggleMarks()
    {
        _marks.ToggleHidden();
        _panel?.Refresh();
    }

    // The details follow the focus. While keys hold the session the host cannot say them, and the next frame asks again.
    private void Pick(HostLibrary library, AdapterSeat seat, D02.ShellOwnView panel)
    {
        var at = (_view.Drawing?.Generation ?? 0, _view.Focus);
        if (at == _picked)
        {
            return;
        }
        if (at.Focus < 0)
        {
            panel.Details = Array.Empty<string>();
        }
        else
        {
            var code = library.OwnViewPick(seat.Host, at.Item1, (uint)_view.Drawing!.Marks[at.Focus].Row);
            if (code == HostLibrary.Unavailable)
            {
                panel.Details = Array.Empty<string>();
                return;
            }
            panel.Details = code == HostLibrary.Ok ? _view.Details(library.Answer(seat.Host)) : new[] { library.LastError(seat.Host) };
        }
        _picked = at;
    }

    public void Withdrawn()
    {
        if (_seat is not { } seat || !_view.Withdraw()) return;
        _panel?.Refresh();
        Tell(seat);
    }

    // Runs the program that drew once more, with the marked rows or with its last inputs: the solver pressed the panel's button.
    // What it runs is OwnView.Again, asked of the host as it is after the keys on their way. The rows are given directly before
    // the run, and forgotten when no run came of it.
    private void Run(bool marked)
    {
        if (_seat is not { Library: { } library } seat || _panel is not { } panel || _host is not { } host)
        {
            return;
        }
        if (seat.Prepare() is { } busy)
        {
            seat.Frame.Say(busy, true);
            return;
        }
        if (_view.Follow(host))
        {
            panel.Refresh();
            Tell(seat);
        }
        if (_view.Again is not { } row)
        {
            return;
        }
        var asked = UserEvent.Click("own view");
        if (!marked)
        {
            _wish = (row, asked);
            return;
        }
        if ((_view.NoInput ?? ShellAdapters.Services.Held()) is { } no)
        {
            seat.Frame.Say(RowWords.Plain(no), true);
            return;
        }
        var generation = _view.Drawing?.Generation ?? 0;
        if (library.OwnViewInput(seat.Host, generation, _view.Marked.Select(one => (uint)one).ToArray()) != HostLibrary.Ok)
        {
            seat.Frame.Say(RowWords.Plain(library.LastError(seat.Host)), true);
            return;
        }
        if (!Sent(seat, row, asked))
        {
            library.OwnViewInput(seat.Host, generation, Array.Empty<uint>());
        }
    }

    // ADR-D01.4 item 4: the script that drew, at the line that drew the mark in focus. The host knows the line only while no key
    // is on its way.
    private void Source()
    {
        if (_seat is not { Library: { } library } seat || _view.Drawing is not { } drawing)
        {
            return;
        }
        var no = seat.Prepare();
        string? pick = null;
        if (no == null && _view.Focus >= 0)
        {
            var told = library.OwnViewPick(seat.Host, drawing.Generation, (uint)drawing.Marks[_view.Focus].Row) == HostLibrary.Ok;
            pick = told ? library.Answer(seat.Host) : null;
            no = told ? null : library.LastError(seat.Host);
        }
        if ((no ?? D02.ShellDocuments.Open(drawing, pick)) is { } why)
        {
            seat.Frame.Say(RowWords.Plain(why), true);
        }
    }

    private static double Now => Time.GetTicksMsec() / 1000.0;

    // The press of "Run on". The next frame hands it over.
    private void Share()
    {
        _view.GiveShare(Now);
        _panel?.Refresh();
    }

    // One press gives the run that stands still one share. It waits for the keys on their way.
    private void Shares(HostLibrary library, AdapterSeat seat)
    {
        if (_view.Share is not var (job, share))
        {
            return;
        }
        var no = seat.Busy() ?? ShellAdapters.Services.Held();
        var code = no == null ? library.RunShare(seat.Host, job, share) : HostLibrary.Ok;
        if (code == HostLibrary.Unavailable)
        {
            return;
        }
        var why = no ?? (code == HostLibrary.Ok ? null : library.LastError(seat.Host));
        _view.TookShare(why == null);
        if (why != null)
        {
            _panel?.Refresh();
            seat.Frame.Say(RowWords.Plain(why), true);
        }
    }

    private void Stop()
    {
        if (!_view.Stops)
        {
            Escape();
        }
        else if (_seat is { } seat && _view.BusyJob is { } id && seat.Feed.Jobs.Named(id) is { } job)
        {
            Inputs.Drop();
            seat.Feed.Jobs.Stop(job);
        }
    }

    // The host's answers about the solver's own views, as the panel's rules ask for them.
    private sealed class Asked : IOwnViewHost
    {
        private readonly HostLibrary _library;
        private readonly IntPtr _handle;

        public Asked(HostLibrary library, IntPtr handle) => (_library, _handle) = (library, handle);

        public bool Status(ref ulong change) => _library.OwnViewStatus(_handle, ref change) == HostLibrary.Ok;

        public (string? Answer, bool Later) Read()
        {
            var code = _library.OwnViewRead(_handle);
            return (code == HostLibrary.Ok ? _library.Answer(_handle) : null, code == HostLibrary.Unavailable);
        }

        public string? Drawing(ulong generation) =>
            _library.OwnViewDrawing(_handle, generation) == HostLibrary.Ok ? _library.Answer(_handle) : null;
    }
}
