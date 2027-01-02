using System;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static ObservationAdapter Observation { get; } = new();
}

/// <summary>K2's package P7, what the window knows of the open jumbled solve. The host's exports are declared in
/// HostLibrary.Observation.cs, the rules are in <see cref="LiveReads"/>, and D02.ShellJumble gives the one record to the totals,
/// the cap map, the tint, the focus layers, the inspector and the cards. It carries out no row.</summary>
internal sealed class ObservationAdapter : IShellAdapter
{
    private AdapterSeat? _seat;
    private Asked? _host;

    public string? Missing => null;

    /// <summary>W5.8: the window's single call site into <c>m6h_jumble_observe</c>, shared with <see cref="CapFactsAdapter"/>.</summary>
    public string? Detail(string request) => _host?.Detail(request);

    public void Attach(AdapterSeat seat)
    {
        if (!D02.ShellJumble.Solving || seat.Library is not { } library || seat.Host == IntPtr.Zero)
        {
            return;
        }
        (_seat, _host) = (seat, new Asked(library, seat.Host));
        seat.Feed.Received += D02.ShellJumble.Received;
    }

    /// <summary>One question a frame. The host answers at once with what is there; a worker of its own computes it.</summary>
    public void Step(ulong adopted)
    {
        if (_host is { } host)
        {
            D02.ShellJumble.Follow(host);
        }
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= D02.ShellJumble.Received;
        }
        (_seat, _host) = (null, null);
        D02.ShellJumble.ForgetHost();
    }

    private sealed class Asked(HostLibrary library, IntPtr host) : ICapDetailHost
    {
        public CapFactsModel? Facts => ShellAdapters.CapFacts.Model;

        public CapStraddlerFlight? Flight => ShellAdapters.CapFacts.Flight;

        public ulong? Ask(ulong known) => library.Observation(host, known, out var number) == HostLibrary.Ok ? number : null;

        public string Answer() => library.Answer(host);

        public int[]? Poses(ulong number) => library.ObservationPoses(host, number);

        public string? Detail(string request) => library.JumbleDetail(host, request) == HostLibrary.Ok ? library.Answer(host) : null;
    }
}
