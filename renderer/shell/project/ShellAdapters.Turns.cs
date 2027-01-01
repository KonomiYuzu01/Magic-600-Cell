using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2 Q4.1: the ring of turns at the selected piece. The rules are in <see cref="TurnRing"/>. An entry is a turn as a key is one
/// (<see cref="StepsAdapter.Put"/>): the first press puts it, and the ring stands again for the second.</summary>
internal sealed partial class PieceAdapter
{
    private RadialOverlay? _ring;
    private ulong _opened;

    private string? WhyNoRing(string? argument) => _seat?.Feed.Last?.Moment is null ? SessionRows.NoSession
        : argument != null ? TurnRing.Read(argument) is null ? "nothing to do for " + argument : null
        : D02.ShellSlice.Previews ? TurnRing.TurnStands
        : D02.ShellPick.NowAt(_adopted)?.Cell is null ? TurnRing.NoCell : null;

    private void Ring(string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat) return;
        if (TurnRing.Read(argument) is { } turn)
        {
            ShellAdapters.Steps.Put(turn.Cell, turn.Item, asked);
            // The overlay closes before it says what was chosen.
            if (ShellAdapters.Steps.Model?.Row.Loose != null) Callable.From(() => { if (_seat == seat && ShellAdapters.Steps.Model?.Row.Loose != null) Stand(seat, asked, turn.Item); }).CallDeferred();
            return;
        }
        Stand(seat, asked, null);
    }

    private void Stand(AdapterSeat seat, UserEvent? asked, int? item)
    {
        if (D02.ShellPick.NowAt(_adopted) is not { Cell: { } cell } picked) return;
        // In the pane that the piece was picked in; before the model is read, in the middle of the window.
        PieceBox inside = new(0, 0, seat.Frame.Size.X, seat.Frame.Size.Y), keep = inside with { Width = 0, Height = 0 };
        if (Model() is { } model)
            foreach (var pane in seat.Panes(model).Panes.OrderByDescending(pane => Own(pane, picked)).Take(1))
            {
                inside = Inside(pane);
                keep = PieceBox.Of(Round(cell, model, pane)) ?? keep;
            }
        if (_ring is null)
        {
            _ring = seat.Frame.Overlays.GetChildren().OfType<RadialOverlay>().First();
            // A press beside the ring takes the loose step back with it. Esc closes the ring alone, and the next one takes the step back.
            _ring.Closed += () => { if (_ring?.Menu?.Id == TurnRing.Row && Input.IsMouseButtonPressed(MouseButton.Left)) ShellAdapters.Steps.Escape(); };
        }
        _opened = _adopted;
        _ring.OpenBeside(TurnRing.Menu(cell, D02.ShellGrip.Model.NumbersOf(cell)), inside, keep, asked is not { Kind: "click" }, item is { } at ? TurnRing.At(at) : 0);
    }

    // Each step of a frame: the steps draw the turn that the ring points at, and nothing where it points at none.
    private void StepRing(AdapterSeat seat, HostLibrary library, ulong adopted)
    {
        bool open = _ring is { IsOpen: true, Menu.Id: TurnRing.Row };
        // Another puzzle: what the ring showed is of the one before.
        if (open && _opened != adopted) { _ring!.Close(); open = false; }
        ShellAdapters.Steps.Pointed = open && _ring is { Pointed: >= 0 and var at } ? TurnRing.Read(_ring.Menu!.Entries[at].Argument) : null;
        if (open && ShellAdapters.Steps.PointedAtNone) _ring!.Say(TurnRing.NoPicture);
    }

    /// <summary>Where the cells and the stickers stand, for the grips of a held cap; null until it is read.</summary>
    internal CorePlaces? Places => Model();

    // The ghost of the turns is the steps' now (ShellAdapters.Steps.cs). ShellAdapters.Piece.cs still clears these two, which stay empty.
    private readonly TurnGhost<HostLibrary.TwistRow> _ghost = new();
#pragma warning disable CS0414
    private (int Cell, int Item)? _made;
#pragma warning restore CS0414
}
