using System;
using System.Collections.Generic;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static CapFactsAdapter CapFacts { get; } = new();
}

/// <summary>K2 W5: live cap facts and named-cap card covers sharing the host's single detailed-observation worker
/// with <see cref="CapStraddlers"/>.</summary>
internal sealed class CapFactsAdapter : IShellAdapter
{
    private readonly CapFactsModel _model = new();
    private readonly CapStraddlerFlight _flight = new();
    private AdapterSeat? _seat;
    private ulong _adopted;

    public string? Missing => null;

    internal CapFactsModel Model => _model;
    internal CapStraddlerFlight Flight => _flight;

    public CapFactsAdapter()
    {
        _model.Changed += OnModelChanged;
    }

    public IReadOnlyList<CardField> CardCovers(int cap) =>
        _model.CardCoversFields(cap, D02.ShellJumble.Feed.State.Mode);

    public void Attach(AdapterSeat seat)
    {
        if (!D02.ShellJumble.Solving || seat.Library is null || seat.Host == IntPtr.Zero) return;
        _seat = seat;
        seat.Feed.Closed += ForgetSolve;
        SyncStand();
    }

    public void Step(ulong adopted)
    {
        if (_seat is null) return;
        _adopted = adopted;
        SyncStand();
        if (_model.At is not { } at) return;
        bool cardOpen = _model.Named is int cap && D02.ShellCards.HasOpenCardFor(cap);
        bool busy = _flight.Busy(at, _model.Named);
        _model.Follow(ShellAdapters.Observation.Detail, busy, cardOpen);
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Closed -= ForgetSolve;
        }
        _seat = null;
        ForgetSolve();
    }

    private void ForgetSolve()
    {
        _flight.Clear();
        _model.Stand(null, null);
    }

    private void SyncStand()
    {
        JumbleState state = D02.ShellJumble.Feed.State;
        string opening = D02.ShellJumble.Live.Opening is { Length: > 0 } liveOpen ? liveOpen : _seat?.Feed.Last?.Opening ?? "";
        string digest = D02.ShellJumble.StateDigest;
        JumbleHead? head = state.Mode && opening.Length > 0 && digest.Length > 0
            ? new JumbleHead(opening, (ulong)Math.Max(0, state.Revision), digest)
            : null;
        int? named = D02.ShellJumble.Host?.Naming.Named;
        _model.Stand(head, named);
    }

    private void OnModelChanged() => D02.ShellCards.RefreshLive();
}
