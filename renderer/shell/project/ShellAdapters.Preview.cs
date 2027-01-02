using System.Linq;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static PreviewAdapter Preview { get; } = new();
}

/// <summary>The round of the ADR changes, P2: the preview in the two views, its slider and the part that commits it. <see cref="ShellPreview"/> has the
/// whole of it. This class gives it the receipts before the row of steps has them, since that reads what the pair of views says of its preview, and
/// takes the rows that are about what stands there.</summary>
internal sealed class PreviewAdapter : IShellAdapter
{
    // The steps of the window for which a look waits for the host's word about the piece.
    private const int Patience = 300;
    private AdapterSeat? _seat;
    private HeldPiece? _held;
    private HeldLine? _line;
    private HeldLineUi? _ui;
    private (HeldThing Thing, int Left)? _look;

    public string? Missing => null;

    public void Attach(AdapterSeat seat)
    {
        if (ShellPreview.PartsOf(seat.Frame) is null) return;
        _seat = seat;
        // The receipt that opened the solve can be older than this frame.
        if (seat.Feed.Last is { } last) ShellPreview.Opened(last);
        seat.Feed.Received += Took;
        if (ShellPreview.Back is not { } held) return;
        _held = held;
        _line = new HeldLine(held);
        // The one place where Look is heard. Nothing else that is held back turns a view.
        held.Looked += Look;
        var ui = _ui = new HeldLineUi(_line, () => seat.Frame.Tokens, () => { if (seat.Frame.Choice?.Back(false, seat.Frame.LocalHide.Hidden) is { } view) seat.Frame.Choose(view); });
        seat.Frame.OnViews.AddChild(ui);
        seat.Frame.Recoloured += ui.Dress;
        seat.Frame.Rebuilt += ui.Dress;
    }

    private void Took(CommandReceipt receipt)
    {
        ShellPreview.Took(receipt);
        // No preview stands for a refused word, so only its job has the whole answer.
        if (receipt is { Outcome: CommandOutcome.Refused, Row: PreviewWords.BuildRow, Command: { } command, Request: { } request } && _seat is { Library: { } library } seat
            && library.JobResult(seat.Host, command, request, "") == HostLibrary.Ok) ShellPreview.WordHeld(library.Answer(seat.Host));
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= Took;
            if (_ui is { } ui) { seat.Frame.Recoloured -= ui.Dress; seat.Frame.Rebuilt -= ui.Dress; }
        }
        if (_held is { } held) held.Looked -= Look;
        (_seat, _held, _line, _ui, _look) = (null, null, null, null, null);
    }

    private void Look(HeldThing thing) => _look = (thing, Patience);

    public void Step(ulong adopted)
    {
        if (_seat is not { } seat || _ui is not { } ui || !GodotObject.IsInstanceValid(ui)) return;
        if ((ShellAdapters.Piece as PieceAdapter)?.Places is not { } places) return;
        if (ui.Wants)
        {
            var panes = seat.Panes(places).Panes;
            ui.Step(panes.Select(pane => new PieceBox(pane.Rect.Position.X, pane.Rect.Position.Y, pane.Rect.Size.X, pane.Rect.Size.Y)).ToArray(), () =>
            {
                if ((ShellPreview.TurnedCap ?? _held?.Reasons.SelectMany(reason => reason.Things).Where(thing => thing.Kind == HeldKind.Cap).Select(thing => (int?)thing.Id).FirstOrDefault()) is not { } cap) return null;
                foreach (var pane in panes)
                    if (places.SeenCell(cap, pane.View) is { Kind: not PlaceKind.None, X: >= 0 and <= 1, Y: >= 0 and <= 1 } at) return (pane.Rect.Position.X + at.X * pane.Rect.Size.X, pane.Rect.Position.Y + at.Y * pane.Rect.Size.Y);
                return null;
            });
        }
        if (_look is { } look) Turn(seat, places, look.Thing, look.Left, adopted);
    }

    // Look: Global turns to the cap, or to where the piece stands in the picture that the views have.
    private void Turn(AdapterSeat seat, CorePlaces places, HeldThing thing, int left, ulong adopted)
    {
        // What was held back is gone meanwhile, and the line with it.
        if (_held?.Reasons.Any(reason => reason.Things.Contains(thing)) != true) { _look = null; return; }
        int? cell = thing.Kind == HeldKind.Cap ? thing.Id : null; string? also = null;
        if (cell is null && ShellPreview.Standing(thing.Id) is { Place: { } place } standing)
        {
            cell = places.SlotOf(place) / CorePlaces.StickersPerCell;
            if (!standing.Whole) also = "the word is between its ends, and Global turns to where the piece stands in the puzzle now";
        }
        if (cell is null)
        {
            // A question would wait for a key on its way.
            if (seat.Library is not { } library || seat.Waits()) { _look = left > 0 ? (thing, left - 1) : null; return; }
            var answer = library.PiecePlaces(seat.Host, adopted, [thing.Id]) == HostLibrary.Ok ? library.Answer(seat.Host) : null;
            if (seat.Follow()) { _look = null; return; }
            if (answer is null || PiecePlaces.Read(answer, adopted, [thing.Id])?.Places is not [var at])
            {
                _look = left > 0 ? (thing, left - 1) : null;
                if (_look is null) seat.Frame.Say($"{thing.Name}: the session did not say where it stands, so Global did not turn", true);
                return;
            }
            if (at.Slots is not { Count: > 0 } slots) { _look = null; seat.Frame.Say($"{thing.Name} stands between the cells now, so Global did not turn", true); return; }
            cell = slots[0] / CorePlaces.StickersPerCell;
        }
        _look = null;
        string where = thing.Kind == HeldKind.Cap ? thing.Name : $"{thing.Name}, on {CapNaming.Cell(cell.Value)}";
        if (seat.Panes(places).Panes.All(pane => pane.Name != "Global")) seat.Frame.Say($"{where}: Global is not on the screen", true);
        else if (!ShellAdapters.Find.Toward(seat, cell.Value)) seat.Frame.Say($"{where}, outside Global's picture", true);
        else seat.Frame.Say(also is null ? where : $"{where}: {also}");
    }

    public bool Handles(string command, string? argument) => _seat != null && (_line != null && HeldLine.Handles(command) || ShellPreview.Takes(command, argument));

    public string? Unavailable(string command, string? argument) => HeldLine.Handles(command) ? _line?.Reason : ShellPreview.Here is { } preview ? preview.Unavailable(command, argument) : SessionRows.NoSession;

    /// <summary>A question that nobody sees would wait and act later: the part comes into sight first.</summary>
    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (HeldLine.Handles(command)) { _line?.Open(); _ui?.Ask(); return; }
        if (_seat is not { } seat || ShellPreview.Here is not { } preview) return;
        if (command == CommitHand.PolicyRow) ShellAdapters.Reveal(seat, command, () => ShellPreview.PartsOf(seat.Frame)?.Commit, frame => frame.ShowPart(Parts.Commit), () => preview.Execute(command, argument, asked));
        else preview.Execute(command, argument, asked);
    }
}
