using System;
using System.Collections.Generic;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static DraftAdapter Draft { get; } = new();
}

/// <summary>How the row of steps is judged, and the check of what the session's record holds of it (ADR-D01.12). <see cref="SolveDraft"/> has
/// the rules. The steps themselves are <see cref="StepsAdapter"/>'s, and it shows this line below them (<see cref="Below"/>) until Commit has
/// it (P2).</summary>
internal sealed class DraftAdapter : IShellAdapter, IDraftHost
{
    private SolveDraft? _model;
    private PolicyLine? _line;
    private AdapterSeat? _seat;
    // The solver's action behind the row that runs now, or null for a call that none stands behind: the session takes none of those.
    private UserEvent? _asked;
    private CommitBar? _bar;
    private (string Text, string Tip, string Colour)? _mark;

    public string? Missing => null;
    /// <summary>What a close of the window or a switch of the solve would lose here, by name: with Jumble on, the steps that no record has.</summary>
    public IReadOnlyList<(string Name, string Of)> Unentered => ShellAdapters.Steps.Unkept;
    /// <summary>No word is typed here any more.</summary>
    public IReadOnlyList<(string Phase, string Text)> Typed => [];
    public void Type(IReadOnlyList<(string Phase, string Text)> words) { }
    public IReadOnlyList<string>? Steps(HostWord word) => _model?.Steps(word);

    /// <summary>The line below the steps. Asked once, before <see cref="Attach"/>.</summary>
    public Control Below(ChromeFrame frame, Func<string, string?> label)
    {
        _model = new SolveDraft(this, label);
        return _line = new PolicyLine(_model, () => frame.Tokens);
    }

    /// <summary>The macros of the steps are read.</summary>
    public void Redraw() => ShellAdapters.Steps.Redraw();

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero || _model is not { } model || _line is not { } line)
        {
            return;
        }
        _seat = seat;
        line.Command += Press;
        model.Changed += line.Refresh;
        seat.Feed.Received += model.Take;
        seat.Feed.Closed += model.Close;
        seat.Frame.Rebuilt += line.Refresh;
        seat.Frame.Recoloured += line.Refresh;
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
            model.Changed -= line.Refresh;
            seat.Feed.Received -= model.Take;
            seat.Feed.Closed -= model.Close;
            seat.Frame.Rebuilt -= line.Refresh;
            seat.Frame.Recoloured -= line.Refresh;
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

    public bool Handles(string command, string? argument) => _seat != null && command is SolveDraft.PolicyRow or SolveDraft.CheckRow;

    public string? Unavailable(string command, string? argument) => _model is not { } model ? SessionRows.NoSession : model.Why(command, argument);

    /// <summary>A question that nobody sees would wait and act later: the steps come into sight first.</summary>
    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is { } seat && command == SolveDraft.PolicyRow)
            ShellAdapters.Reveal(seat, command, () => _line, ShellAdapters.OpenSteps, () => Carry(command, argument, asked));
        else Carry(command, argument, asked);
    }

    private void Carry(string command, string? argument, UserEvent? asked)
    {
        _asked = asked;
        try { _model?.Press(command, argument); } finally { _asked = null; }
    }

    private void Press(string row, string? argument) => _seat?.Run(row, argument, UserEvent.Click("steps"));

    string? IDraftHost.Prepare() => _seat is { } seat ? seat.Prepare() : SessionRows.NoSession;

    SentCall IDraftHost.Send(string row, string args, bool confirms) => _seat is { } seat
        ? seat.Send(row, args, _asked is null ? null : _asked with { Confirms = confirms }) : new SentCall(SentState.NotSent, Why: SessionRows.NoSession);

    public void Say(string row, string why)
    {
        if (_seat is { } seat) seat.Frame.Say($"{seat.Registry.Commands[row].Label}: {RowWords.Plain(why)}", true);
    }

    public void Tell(string words) { if (!ShellAdapters.Steps.TookPart) _seat?.Frame.Say(words); }

    /// <summary>The keys have one way, so there is no other route and no phase to tell the library of.</summary>
    int IDraftHost.Route() => 0;
    void IDraftHost.Library(string phase, bool quiet) { }
    void IDraftHost.OpenLibrary() { }
    string? IDraftHost.Naming(string phase) => null;

    HostPreview? IDraftHost.Preview() => _seat is { Library: { } library } seat && library.PreviewState(seat.Host) == HostLibrary.Ok ? HostPreview.Read(library.Answer(seat.Host)) : null;

    string? IDraftHost.Result(ulong preview) => _seat is { Library: { } library } seat && library.PreviewResult(seat.Host, preview) == HostLibrary.Ok ? library.Answer(seat.Host) : null;

    string? IDraftHost.Checked(string command, string request, string digest) => _seat is { Library: { } library } seat && library.JobResult(seat.Host, command, request, digest) == HostLibrary.Ok ? library.Answer(seat.Host) : null;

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
