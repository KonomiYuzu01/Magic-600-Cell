using System;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static IShellAdapter Crossing { get; } = new CrossingAdapter();
    internal static CrossingAdapter CrossingTurn => (CrossingAdapter)Crossing;
}

/// <summary>
/// K2: crossing into Jumble (<see cref="SolveCrossing.OnRow"/>) and back out (<see cref="SolveCrossing.OffRow"/>)
/// inside one opening, and committing a jumbling menu turn (<see cref="JumbleTurnRow.Row"/>) from the typed row,
/// Local's slice offer, or a held seat chord through one shared session path.
/// </summary>
internal sealed class CrossingAdapter : IShellAdapter
{
    private readonly SolveCrossing _crossing = new();
    private AdapterSeat? _seat;

    public string? Missing => null;

    internal string? LayerRevision => _crossing.Present?.Revision();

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

    public bool Handles(string command, string? argument) => SolveCrossing.Handles(command) || JumbleTurnRow.Handles(command);

    public string? Unavailable(string command, string? argument) =>
        _seat is null ? SessionRows.NoSession
        : JumbleTurnRow.Handles(command) ? JumbleTurnRow.Why(argument, _crossing.Present, NamedCap(), _seat.Waits())
        : _crossing.Why(command, argument, _seat.Waits());

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat)
        {
            return;
        }
        if (JumbleTurnRow.Handles(command))
        {
            var (cap, item, bad) = JumbleTurnRow.Parse(argument, NamedCap());
            if (bad is { } whyBad)
            {
                Say(seat, command, whyBad);
                return;
            }
            // The one way to turn: the press shows it, and the same once more makes it.
            if (ShellAdapters.Steps.Takes) ShellAdapters.Steps.Put(cap, item, asked); else CommitMenuTurn(cap, item, null, asked);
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

    /// <summary>The commit of the turn that Local's slice offered and the solver said yes to, and of a run that has no steps. still: the turn waited
    /// and is sent at once now, so it has no sweep.</summary>
    internal void CommitMenuTurn(int cap, int item, string? pinnedRevision, UserEvent? asked, bool still = false) =>
        Turn(JumbleTurnRow.Row, cap, item, pinnedRevision, null, asked, still);

    /// <summary>The Console's Again on a turn of the full puzzle: the same turn once more, at the state that it meets, with the rotation
    /// that its receipt has.</summary>
    internal void TurnAgain(CommandReceipt done, UserEvent asked)
    {
        // It is shown first, as every turn is.
        if (ShellAdapters.Steps.Takes && FullTurn.Why(_crossing.Present, false) == null) ShellAdapters.Steps.Put(done.Letters[0].Cap, done.Letters[0].Item, asked);
        else Turn(FullTurn.Row, done.Letters[0].Cap, done.Letters[0].Item, null, done.Args, asked, false);
    }

    private void Turn(string row, int cap, int item, string? pinnedRevision, string? rotation, UserEvent? asked, bool still)
    {
        if (_seat is not { } seat)
        {
            return;
        }
        if (asked == null)
        {
            Say(seat, row, SessionGate.SolverOnly);
            return;
        }
        if (seat.Registry.Commands.TryGetValue(row, out var cmd) && D02.ShellExplore.State.Gate(cmd) is { } paused)
        {
            Say(seat, row, paused);
            return;
        }
        if (seat.Prepare() is { } busy)
        {
            Say(seat, row, busy);
            return;
        }
        var moment = _crossing.Present;
        if ((rotation == null ? JumbleTurnRow.CanCommit(moment, cap, item, seat.Waits()) : FullTurn.Why(moment, seat.Waits())) is { } why)
        {
            Say(seat, row, why);
            return;
        }
        string rev = moment!.Revision();
        if (pinnedRevision != null && pinnedRevision != rev)
        {
            Say(seat, row, SolveCrossing.Stale);
            return;
        }
        if (seat.Library != null && seat.Host != IntPtr.Zero)
        {
            D02.ShellTurn.ArmCap(seat.Library, seat.Host, cap, item);
        }
        int saidBefore = seat.Frame.Said;
        var sent = seat.Send(row, rotation ?? JumbleTurnRow.Args(cap, item, pinnedRevision ?? rev), asked);
        seat.Follow();
        if (sent.Receipt is { Outcome: CommandOutcome.Committed } committed)
        {
            D02.ShellTurn.Committed(committed.EngineRevision, still || !D02.ShellMotion.Sweeps);
            D02.ShellStyle.Committed(committed.EngineRevision);
            return;
        }
        D02.ShellTurn.Refused();
        if (JumbleTurnRow.AnswerNotice(sent, seat.Frame.Said != saidBefore) is { } words)
        {
            Say(seat, row, words);
        }
    }

    private static int? NamedCap() => D02.ShellJumble.Host?.Naming.Named;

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
