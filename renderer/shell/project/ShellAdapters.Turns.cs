using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2 Q4.1: the ring of turns at the selected piece. The rules are in <see cref="TurnRing"/> and <see cref="TurnGhost{T}"/>;
/// a turn goes the way of its own row (twist.apply, the draft's, or Jumble's), which judges it.</summary>
internal sealed partial class PieceAdapter
{
    private readonly TurnGhost<HostLibrary.TwistRow> _ghost = new();
    private RadialOverlay? _ring;
    // The turn that was made from the ring stands as it was shown until the picture has it.
    private (int Cell, int Item)? _made;
    private ulong _opened;

    private bool Jumbled => _seat?.Feed.Last?.Moment?.Mode == SolveCrossing.JumbleOn;

    // The draft's phase that a turn joins now, or null while turns are made at once.
    private string? Phase() => !Jumbled && _seat is { Library: { } library } seat && library.KeyFacts(seat.Host, out var facts) == HostLibrary.Ok && facts.Route > HostLibrary.RouteDraft
        ? SolveDraft.Names[(int)(facts.Route - HostLibrary.RouteDraft) - 1] : null;

    private string? WhyNoRing(string? argument) => _seat?.Feed.Last?.Moment is null ? SessionRows.NoSession
        : argument != null ? TurnRing.Read(argument) is null ? "nothing to do for " + argument : null
        : D02.ShellSlice.Previews ? TurnRing.TurnStands
        : D02.ShellPick.NowAt(_adopted)?.Cell is null ? TurnRing.NoCell : null;

    private void Ring(string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat) return;
        if (TurnRing.Read(argument) is { } turn) { Make(seat, turn, asked); return; }
        if (D02.ShellPick.NowAt(_adopted) is not { Cell: { } cell } picked) return;
        // In the pane that the piece was picked in; before the model is read, in the middle of the window.
        PieceBox inside = new(0, 0, seat.Frame.Size.X, seat.Frame.Size.Y), keep = inside with { Width = 0, Height = 0 };
        if (Model() is { } model)
            foreach (var pane in seat.Panes(model).Panes.OrderByDescending(pane => Own(pane, picked)).Take(1))
            {
                inside = Inside(pane);
                keep = PieceBox.Of(Round(cell, model, pane)) ?? keep;
            }
        _ring = seat.Frame.Overlays.GetChildren().OfType<RadialOverlay>().First();
        _opened = _adopted;
        _ring.OpenBeside(TurnRing.Menu(cell, Phase(), D02.ShellGrip.Model.NumbersOf(cell)), inside, keep, asked is not { Kind: "click" });
    }

    private void Make(AdapterSeat seat, (int Cell, int Item) turn, UserEvent? asked)
    {
        var (before, phase) = (seat.Feed.Last, Phase());
        bool shown = _ghost.Of is { } of && (of.Cell, of.Item) == turn;
        if (Jumbled) ShellAdapters.CrossingTurn.CommitMenuTurn(turn.Cell, turn.Item, null, asked, shown);
        else
        {
            string row = phase is null ? SolveDraft.TurnRow : SolveDraft.AppendRow;
            var command = seat.Registry.Commands[row];
            int said = seat.Frame.Said;
            var why = asked is null ? SessionGate.SolverOnly : D02.ShellExplore.State.Gate(command) ?? seat.Prepare();
            if (why is null)
            {
                var sent = seat.Send(row, TurnRing.Args(turn.Cell, turn.Item, phase), asked);
                seat.Follow();
                why = JumbleTurnRow.AnswerNotice(sent, seat.Frame.Said != said);
            }
            if (why != null) seat.Frame.Say($"{command.Label}: {RowWords.Plain(why)}", true);
        }
        if (shown && phase is null && seat.Feed.Last is { Outcome: CommandOutcome.Committed } last && last != before) (_made, _opened) = (turn, _adopted);
    }

    // Each step of a frame while the ring stands or a turn of it is drawn, and nothing in any other.
    private void StepRing(AdapterSeat seat, HostLibrary library, ulong adopted)
    {
        bool open = _ring is { IsOpen: true, Menu.Id: TurnRing.Row };
        if (_opened != adopted)
        {
            // Another puzzle: what the ring showed is of the one before.
            if (open) _ring!.Close();
            (open, _made) = (false, null);
        }
        if (!open && _made is null && _ghost.Of is null) return;
        var aimed = D02.ShellTurn.Runs ? null : open && _ring is { Pointed: >= 0 and var at } ? TurnRing.Read(_ring.Menu!.Entries[at].Argument) : _made;
        var (seconds, curve) = D02.ShellTurn.MotionRow?.Invoke("twist.preview") ?? (0, []);
        bool none = _ghost.Step(aimed, adopted, Now, seconds, time => MotionTable.Ease(curve, time), (cell, item) =>
        {
            int code = library.TurnTransform(seat.Host, (uint)cell, (ulong)item, out var row, out var revision);
            return !seat.Follow() && code == HostLibrary.Ok && revision == adopted ? row : null;
        }, (row, phase) => library.SetTransform(seat.Host, row?.Revision ?? 0, row?.Plane, -(row?.Angle ?? 0), row?.Moving, row is null ? 0 : phase));
        if (none && open) _ring!.Say(TurnRing.NoPicture);
    }
}
