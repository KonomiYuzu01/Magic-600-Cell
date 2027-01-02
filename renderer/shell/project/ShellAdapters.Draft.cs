using System;
using System.Collections.Generic;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static DraftAdapter Draft { get; } = new();
}

/// <summary>How the row of steps is judged (<see cref="CommitCheck"/>), and the check of what the session's record holds of it (ADR-D01.12), for
/// which <see cref="SolveDraft"/> has the rules. The steps themselves are <see cref="StepsAdapter"/>'s. They show the chip with its question below
/// them (<see cref="Below"/>) until the part `commit` stands in this window, which has the same (P2).</summary>
internal sealed class DraftAdapter : IShellAdapter, IDraftHost
{
    private SolveDraft? _model;
    private CommitCheck? _check;
    private CheckLine? _line;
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
        _check = new CommitCheck();
        return _line = new CheckLine(_check, () => frame.Tokens, (argument, asked) => _seat?.Run(SolveDraft.PolicyRow, argument, asked));
    }

    /// <summary>The macros of the steps are read.</summary>
    public void Redraw() => ShellAdapters.Steps.Redraw();

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero || _model is not { } model)
        {
            return;
        }
        _seat = seat;
        seat.Feed.Received += model.Take;
        seat.Feed.Closed += model.Close;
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
        if (_seat is { } seat && _model is { } model)
        {
            seat.Feed.Received -= model.Take;
            seat.Feed.Closed -= model.Close;
            model.Changed -= Marked;
        }
        if (_bar is { } bar) bar.DraftMark = null;
        (_bar, _mark) = (null, null);
        // The host ends: no call of it from here on.
        _seat = null;
        _model?.Close();
        (_model, _check, _line) = (null, null, null);
    }

    public void Step(ulong adopted)
    {
        if (_seat is not { } seat) return;
        bool seen = _line?.IsVisibleInTree() == true, waits = D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0;
        _model?.Step(seen, waits, _bar is { Model: { Pending: null, Working: null } } bar && bar.IsVisibleInTree());
        if (seen && !waits) Judge(seat);
    }

    public bool Handles(string command, string? argument) => _seat != null && command is SolveDraft.PolicyRow or SolveDraft.CheckRow;

    public string? Unavailable(string command, string? argument) => _model is not { } model ? SessionRows.NoSession
        : command == SolveDraft.PolicyRow ? CommitCheck.Reason(argument, _seat?.Feed.Last?.Moment) : model.Why(command, argument);

    /// <summary>A question that nobody sees would wait and act later: the steps come into sight first.</summary>
    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is { } seat && command == SolveDraft.PolicyRow)
            ShellAdapters.Reveal(seat, command, () => _line, ShellAdapters.OpenSteps, () => Policy(seat, argument, asked));
        else Carry(command, argument, asked);
    }

    private void Carry(string command, string? argument, UserEvent? asked)
    {
        _asked = asked;
        try { _model?.Press(command, argument); } finally { _asked = null; }
    }

    private void Judge(AdapterSeat seat) => _check?.Step(this, seat.Feed.Last?.Moment, D02.ShellPreview.HeldId, ((IDraftHost)this).Result);

    /// <summary>The question about the policy, and its answer. The keys on their way come first, and a press is for the solve that the solver saw.</summary>
    private void Policy(AdapterSeat seat, string? argument, UserEvent? asked)
    {
        var before = seat.Feed.Last?.Moment?.Opening;
        var why = seat.Prepare();
        if (seat.Feed.Last?.Moment?.Opening != before) why = SessionRows.OtherSession;
        if (why is null)
        {
            Judge(seat);
            why = _check?.Press(argument, args =>
            {
                var sent = seat.Send(SolveDraft.PolicyRow, args, asked is null ? null : asked with { Confirms = true });
                // A receipt says its own refusal.
                return sent.Receipt is null ? RowWords.Plain(SolveHistory.NotRun(sent)) : null;
            });
        }
        if (why is not null) Say(SolveDraft.PolicyRow, why);
    }

    string? IDraftHost.Prepare() => _seat is { } seat ? seat.Prepare() : SessionRows.NoSession;

    SentCall IDraftHost.Send(string row, string args) => _seat is { } seat ? seat.Send(row, args, _asked) : new SentCall(SentState.NotSent, Why: SessionRows.NoSession);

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
