using System;
using System.Collections.Generic;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static DraftAdapter Draft { get; } = new();
}

/// <summary>K2 gap package 7: the second step of solving: Prepare, Core and Cleanup, and where the turning keys write.
/// <see cref="SolveDraft"/> has the rules, and <see cref="DraftLine"/> draws it as it draws the sample's. This class brings the
/// receipts and at most one reading a frame to the first and sends what a press comes to, by the one way to the session
/// (<see cref="SessionGate"/>).</summary>
internal sealed class DraftAdapter : IPartAdapter, IDraftHost
{
    private SolveDraft? _model;
    private DraftLine? _line;
    private AdapterSeat? _seat;
    private Func<string, bool>? _held;
    // The solver's action behind the row that runs now, or null for a call that none stands behind: the session takes none of those.
    private UserEvent? _asked;
    private CommitBar? _bar;
    private (string Text, string Tip, string Colour)? _mark;

    public string? Missing => null;
    /// <summary>What a close of the window or a switch of the solve would lose here, by name.</summary>
    public IReadOnlyList<(string Name, string Of)> Unentered => _model?.Unentered ?? Array.Empty<(string, string)>();
    /// <summary>The typed words with their phases, for a switch that nobody was asked about (<see cref="LifecycleAdapter"/>).</summary>
    public IReadOnlyList<(string Phase, string Text)> Typed => _model?.Typed ?? Array.Empty<(string, string)>();
    public void Type(IReadOnlyList<(string Phase, string Text)> words)
    {
        foreach (var (phase, text) in words) _model?.Type(phase, text);
    }
    public IReadOnlyList<string>? Steps(HostWord word) => _model?.Steps(word);

    public Control? Part(ChromeFrame frame, CommandRegistry registry)
    {
        // A run that is watched or measured keeps the size of its views.
        if (!D02.ShellJumble.Solving) return null;
        _model = new SolveDraft(this, row => registry.Commands.TryGetValue(row, out var command) ? command.Label : null);
        return _line = new DraftLine(_model, () => frame.Tokens) { MacroOf = record => ShellAdapters.Macros.Macro(record) };
    }

    /// <summary>The macros that the phases name are read.</summary>
    public void Redraw() => _line?.Refresh();

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero || _model is not { } model || _line is not { } line)
        {
            return;
        }
        _seat = seat;
        line.Command += Press;
        seat.Feed.Received += model.Take;
        seat.Feed.Closed += model.Close;
        seat.Frame.Rebuilt += line.Refresh;
        seat.Frame.Recoloured += line.Refresh;
        var held = _held = seat.Frame.KeyHeldBack;
        seat.Frame.KeyHeldBack = key => held?.Invoke(key) == true || DraftLine.InText(seat.Frame, key);
        _bar = seat.Frame.FindChild("CommitBar", true, false) as CommitBar;
        if (_bar is { } bar) bar.DraftMark = () => model.Mark;
        model.Changed += Marked;
        if (seat.Feed.Last is { } last)
        {
            model.Take(last);
        }
    }

    private void Marked()
    {
        if (_bar is { } bar && _model?.Mark is var mark && mark != _mark) { _mark = mark; bar.Refresh(); }
    }

    public void Detach()
    {
        if (_seat is { } seat && _model is { } model && _line is { } line)
        {
            line.Command -= Press;
            seat.Feed.Received -= model.Take;
            seat.Feed.Closed -= model.Close;
            seat.Frame.Rebuilt -= line.Refresh;
            seat.Frame.Recoloured -= line.Refresh;
            seat.Frame.KeyHeldBack = _held;
            model.Changed -= Marked;
        }
        if (_bar is { } bar) bar.DraftMark = null;
        (_bar, _mark) = (null, null);
        // The host ends: no call of it from here on.
        _seat = null;
        _model?.Close();
        (_model, _line) = (null, null);
    }

    public void Step(ulong adopted)
    {
        if (_seat is { } seat) _model?.Step(_line?.IsVisibleInTree() == true, D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0,
            _bar is { Model: { Pending: null, Working: null } } bar && bar.IsVisibleInTree());
    }

    public bool Handles(string command, string? argument) => _seat != null && SolveDraft.Handles(command, argument);

    public string? Unavailable(string command, string? argument) => _model is not { } model ? SessionRows.NoSession : model.Why(command, argument);

    /// <summary>A question that nobody sees would wait and act later, and a field out of sight takes no key: the steps come into
    /// sight first.</summary>
    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is { } seat && (command == SolveDraft.PolicyRow || command == SolveDraft.EditRow && argument is null))
            ShellAdapters.Reveal(seat, command, () => _line, ShellAdapters.OpenSteps, () => Carry(command, argument, asked));
        else Carry(command, argument, asked);
    }

    private void Carry(string command, string? argument, UserEvent? asked)
    {
        _asked = asked;
        try { _model?.Press(command, argument); } finally { _asked = null; }
        // The field that this press opened takes the next keys, once it stands. Where a view stays chosen over a press on a panel (a
        // measured or scripted run), the keys after a click are the view's.
        if (_model?.Takes(command, argument) is { } phase && _line is { } line && (argument is null || _seat?.Frame.Choice is not { Kept: true }))
            Callable.From(() => { if (GodotObject.IsInstanceValid(line)) line.FocusField(phase); }).CallDeferred();
    }

    private void Press(string row, string? argument) => _seat?.Run(row, argument, UserEvent.Click("draft"));

    string? IDraftHost.Prepare() => _seat is { } seat ? seat.Prepare() : SessionRows.NoSession;

    SentCall IDraftHost.Send(string row, string args, bool confirms) => _seat is { } seat
        ? seat.Send(row, args, _asked is null ? null : _asked with { Confirms = confirms }) : new SentCall(SentState.NotSent, Why: SessionRows.NoSession);

    public void Say(string row, string why)
    {
        if (_seat is { } seat) seat.Frame.Say($"{seat.Registry.Commands[row].Label}: {RowWords.Plain(why)}", true);
    }

    public void Tell(string words) => _seat?.Frame.Say(words);

    /// <summary>The facts of a press now: what the next key carries to the session, so the switch shows no other route.</summary>
    int IDraftHost.Route() => _seat is { Library: { } library } seat && library.KeyFacts(seat.Host, out var facts) == HostLibrary.Ok ? (int)facts.Route : 0;

    HostPreview? IDraftHost.Preview() => _seat is { Library: { } library } seat && library.PreviewState(seat.Host) == HostLibrary.Ok ? HostPreview.Read(library.Answer(seat.Host)) : null;

    string? IDraftHost.Result(ulong preview) => _seat is { Library: { } library } seat && library.PreviewResult(seat.Host, preview) == HostLibrary.Ok ? library.Answer(seat.Host) : null;

    string? IDraftHost.Checked(string command, string request, string digest) => _seat is { Library: { } library } seat && library.JobResult(seat.Host, command, request, digest) == HostLibrary.Ok ? library.Answer(seat.Host) : null;

    /// <summary>The library says its phase on the status line. Where no press chose it, the line that stood there comes back.</summary>
    void IDraftHost.Library(string phase, bool quiet)
    {
        if (_seat is not { Frame: { } frame }) return;
        var (message, warns) = (frame.Message, frame.MessageWarns);
        ShellAdapters.Macros.Execute(SolveMacros.PhaseRow, phase, null);
        if (!quiet) return;
        frame.Unsay();
        if (message is { Length: > 0 }) frame.Say(message, warns);
    }

    void IDraftHost.OpenLibrary() => ShellAdapters.Macros.Execute(SolveMacros.OpenRow, null, null);

    string? IDraftHost.Naming(string phase)
    {
        string argument = SolveMacros.PhasePrefix + phase;
        if (ShellAdapters.Macros.Unavailable(SolveDraft.SaveRow, argument) is { } why) return why;
        ShellAdapters.Macros.Execute(SolveDraft.SaveRow, argument, UserEvent.Click("draft"));
        return null;
    }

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
}
