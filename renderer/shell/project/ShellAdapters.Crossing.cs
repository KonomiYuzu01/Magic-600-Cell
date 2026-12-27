using System;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static IShellAdapter Crossing { get; } = new CrossingAdapter();
}

/// <summary>
/// K2: crossing into Jumble (<see cref="SolveCrossing.OnRow"/>) and back out (<see cref="SolveCrossing.OffRow"/>)
/// inside one opening. Sends once through <see cref="SessionGate"/> with the open solve's revision; never retries on
/// its own and never gates <c>jumble.off</c> locally on off-lattice pieces.
/// </summary>
internal sealed class CrossingAdapter : IShellAdapter
{
    private readonly SolveCrossing _crossing = new();
    private AdapterSeat? _seat;

    public string? Missing => null;

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero)
        {
            return;
        }
        _seat = seat;
        seat.Feed.Received += Take;
        seat.Feed.Closed += _crossing.Close;
        if (seat.Feed.Last is { } last)
        {
            _crossing.Take(last);
        }
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= Take;
            seat.Feed.Closed -= _crossing.Close;
        }
        _crossing.Close();
        _seat = null;
    }

    public bool Handles(string command, string? argument) => SolveCrossing.Handles(command);

    public string? Unavailable(string command, string? argument) =>
        _seat is null ? SessionRows.NoSession : _crossing.Why(command, argument, _seat.Waits());

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat)
        {
            return;
        }
        if (seat.Prepare() is { } busy)
        {
            Say(seat, command, busy);
            return;
        }
        var press = _crossing.Press(command, argument, seat.Waits());
        if (press.Why is { } why)
        {
            Say(seat, command, why);
            return;
        }
        var sent = seat.Send(press.Row!, press.Args!, asked);
        var (notice, _) = _crossing.Sent(press.Row!, sent);
        if (notice is { } words)
        {
            Say(seat, press.Row!, words);
        }
    }

    private void Take(CommandReceipt receipt)
    {
        _crossing.Take(receipt);
        if (SolveCrossing.LogLine(receipt) is { } line)
        {
            _seat?.Feed.Console.Log(line);
        }
    }

    private static void Say(AdapterSeat seat, string row, string why) =>
        seat.Frame.Say($"{seat.Registry.Commands[row].Label}: {RowWords.Plain(why) ?? why}", true);
}
