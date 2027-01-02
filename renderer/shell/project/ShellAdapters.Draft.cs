using System;
using System.Collections.Generic;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static DraftAdapter Draft { get; } = new();
}

/// <summary>The check of what the session's record holds of the row of steps (ADR-D01.12), for which <see cref="SolveDraft"/> has the rules. The steps
/// themselves are <see cref="StepsAdapter"/>'s, and how the preview is judged is said where it is committed (<see cref="PreviewAdapter"/>).</summary>
internal sealed class DraftAdapter : IShellAdapter, IDraftHost
{
    private SolveDraft? _model;
    private AdapterSeat? _seat;
    // The solver's action behind the row that runs now, or null for a call that none stands behind: the session takes none of those.
    private UserEvent? _asked;

    public string? Missing => null;
    /// <summary>What a close of the window or a switch of the solve would lose here, by name: with Jumble on, the steps that no record has.</summary>
    public IReadOnlyList<(string Name, string Of)> Unentered => ShellAdapters.Steps.Unkept;
    /// <summary>No word is typed here any more.</summary>
    public IReadOnlyList<(string Phase, string Text)> Typed => [];
    public void Type(IReadOnlyList<(string Phase, string Text)> words) { }
    public IReadOnlyList<string>? Steps(HostWord word) => _model?.Steps(word);

    /// <summary>The steps stand in this window. Asked once, before <see cref="Attach"/>.</summary>
    public void Make(Func<string, string?> label) => _model = new SolveDraft(this, label);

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
        if (seat.Feed.Last is { } last)
        {
            model.Take(last);
        }
    }

    public void Detach()
    {
        if (_seat is { } seat && _model is { } model)
        {
            seat.Feed.Received -= model.Take;
            seat.Feed.Closed -= model.Close;
        }
        // The host ends: no call of it from here on.
        _seat = null;
        _model?.Close();
        _model = null;
    }

    public void Step(ulong adopted)
    {
        if (_seat is not { } seat) return;
        _model?.Step(ShellAdapters.Steps.Seen, D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);
    }

    public bool Handles(string command, string? argument) => _seat != null && command == SolveDraft.CheckRow;

    public string? Unavailable(string command, string? argument) => _model is { } model ? model.Why(command, argument) : SessionRows.NoSession;

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        _asked = asked;
        try { _model?.Press(command, argument); } finally { _asked = null; }
    }

    public string? Prepare() => _seat is { } seat ? seat.Prepare() : SessionRows.NoSession;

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
