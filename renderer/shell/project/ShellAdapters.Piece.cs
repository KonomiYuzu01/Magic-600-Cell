using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2: where the pieces that the window shows are now, and the buttons beside the selected one. The host's export
/// is declared in HostLibrary.Place.cs, the rules are in <see cref="PiecePlaces"/> and <see cref="PieceButtons"/>.</summary>
internal interface IPieceAdapter : IShellAdapter
{
    /// <summary>Another solve is open, or none: no button of the earlier one stays, and a press on one is none.</summary>
    void Forget();

    /// <summary>The selected piece and the slot of its picked sticker, none off the lattice, in the state that the views draw.</summary>
    (int Piece, int? Slot)? Picked { get; }

    /// <summary>The parts `piece` and `locks` (<see cref="ShellParts.Brought"/>), or null where this window has none.</summary>
    IPartControl? Pages(ChromeFrame frame);
    IPartControl? Locks(ChromeFrame frame);

    /// <summary>The pieces of the pages, whose places the window asks for.</summary>
    IEnumerable<int> Followed { get; }

    /// <summary>The layers as the part `locks` has read them, for the shelf of the groups, or null.</summary>
    LockList? Locked { get; }

    /// <summary>What the views light up: the slots that the touched layers hold, and the whole orbits that are locked by themselves.</summary>
    (IReadOnlyList<int> Slots, IReadOnlyList<int> Orbits) Touched { get; }

    /// <summary>P3: the closed layers that hold the way to another step of the solve. They light up like those of a refused act.</summary>
    void Holds(IReadOnlyList<LockTouch> way);

    /// <summary>What a point of the window is on the surface of the views, and in which view (<see cref="LocksAdapter.At"/>).</summary>
    Func<Vector2, (uint X, uint Y, ulong? View)?>? At { set; }

    /// <summary>P11.4: sets the cap on pinned piece pages (1 to 8).</summary>
    void SetCap(int cap);
}

internal static partial class ShellAdapters
{
    public static IPieceAdapter Piece { get; } = new PieceAdapter();
}

/// <summary>Each step asks the host at most one question, and only for a piece whose place in this picture nothing has said yet
/// (<see cref="D02.ShellPick.Follow"/>). The buttons run rows that are there without them, and choose nothing.</summary>
internal sealed partial class PieceAdapter : IPieceAdapter
{
    private readonly PieceButtons _buttons = new();
    private AdapterSeat? _seat;
    private PieceButtonsUi? _strip;
    // The model's geometry, which is read once, on a thread of its own, when a piece is first selected.
    private Task<CorePlaces>? _model;
    private ulong _adopted;
    private readonly PagesAdapter _pages;
    private readonly LocksAdapter _locks;

    public PieceAdapter()
    {
        _pages = new PagesAdapter(() => D02.ShellPick.NowAt(_adopted));
        _locks = new LocksAdapter(_pages);
    }

    public IPartControl? Pages(ChromeFrame frame) => _pages.Part(frame);
    public IPartControl? Locks(ChromeFrame frame) => _locks.Part(frame);
    public IEnumerable<int> Followed => _pages.Model?.Wanted ?? [];
    public LockList? Locked => _locks.Model?.Known;
    public (IReadOnlyList<int> Slots, IReadOnlyList<int> Orbits) Touched => _locks.Model?.Lit ?? ([], []);
    public void Holds(IReadOnlyList<LockTouch> way) => _locks.Model?.Holds(way);
    public Func<Vector2, (uint X, uint Y, ulong? View)?>? At { set => _locks.At = value; }
    public void SetCap(int cap) => _pages.Model?.SetCap(cap);

    public string? Missing => null;

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero)
        {
            return;
        }
        _seat = seat;
        var strip = _strip = new PieceButtonsUi(_buttons, () => seat.Frame.Tokens, Why, Press);
        seat.Frame.OnViews.AddChild(strip); seat.Frame.OnViews.MoveChild(strip, 0);
        seat.Frame.OnLook(strip.Dress);
        seat.Frame.Rebuilt += strip.Refresh;
        _pages.Attach(seat);
        _locks.Attach(seat);
    }

    public void Detach()
    {
        if (_seat is { } seat && _strip is { } strip)
        {
            seat.Frame.OffLook(strip.Dress);
            seat.Frame.Rebuilt -= strip.Refresh;
        }
        _pages.Detach();
        _locks.Detach();
        _buttons.Clear();
        (_seat, _strip, _ring, _adopted) = (null, null, null, 0);
    }

    public (int Piece, int? Slot)? Picked => D02.ShellPick.NowAt(_adopted) is { } now ? ((int)now.Piece, (int?)now.Slot) : null;

    public void Forget()
    {
        _pages.Forget();
        _locks.Forget();
        _buttons.Clear();
        _opened = 0;
        if (_strip is { } strip && GodotObject.IsInstanceValid(strip)) strip.Show(null);
    }

    public void Step(ulong adopted)
    {
        if (_seat is not { Library: { } library } seat || _strip is not { } strip || !GodotObject.IsInstanceValid(strip))
        {
            return;
        }
        _adopted = adopted;
        StepRing(seat, library, adopted);
        D02.ShellPick.Follow(adopted, seat.Waits(), (revision, pieces) =>
        {
            var answer = library.PiecePlaces(seat.Host, revision, pieces) == HostLibrary.Ok ? library.Answer(seat.Host) : null;
            // The question may have ended a key that opened another solve: the answer is not of that one.
            return seat.Follow() ? null : answer;
        });
        _pages.Step();
        _locks.Step();
        var on = D03.RowsA.Look is not { } look || !GodotObject.IsInstanceValid(look) || look.Look.PieceButtons;
        var picked = on ? D02.ShellPick.NowAt(adopted) : null;
        var place = picked is null ? null : D02.ShellPick.Places.Of((int)picked.Piece);
        var held = !_buttons.Pressing && Input.GetMouseButtonMask() != 0 || D02.ShellTurn.Runs;
        if (picked is null || place is not { Slots: { } slots } || Model() is not { } model)
        {
            if (_buttons.Follow(null, 0, held, on, Now, () => null)) strip.Show(null);
            return;
        }
        var (views, panes, _) = seat.Panes(model);
        // Another sticker of the piece, or one in the other view, moves the buttons as another view does.
        var seen = HashCode.Combine(views, picked.View, picked.Sticker);
        if (_buttons.Follow((place.Piece, adopted), seen, held, on, Now, () => strip.Placed(room => Beside(panes, model, slots, picked, room)))) strip.Show(_buttons.Box);
    }

    private static double Now => Time.GetTicksUsec() / 1e6;

    private static bool Own(D02.ShellGrip.GripPane pane, D02.ShellPick.Picked picked) => pane.Name == "Global" == (picked.View != HostLibrary.Local);
    private static PieceBox Inside(D02.ShellGrip.GripPane pane) => new(pane.Rect.Position.X, pane.Rect.Position.Y, pane.Rect.Size.X, pane.Rect.Size.Y);

    // The middles of the stickers that a view draws of a cell.
    private static (double X, double Y)[] Round(int cell, CorePlaces model, D02.ShellGrip.GripPane pane) =>
        Enumerable.Range(cell * CorePlaces.StickersPerCell, CorePlaces.StickersPerCell).Select(slot => model.Place(slot, pane.View)).OfType<(double X, double Y)>()
            .Select(at => (pane.Rect.Position.X + at.X * pane.Rect.Size.X, pane.Rect.Position.Y + at.Y * pane.Rect.Size.Y)).ToArray();

    // In the view that the piece was picked in, else in the other one, where that draws the piece and has the room.
    private static PieceBox? Beside(IReadOnlyList<D02.ShellGrip.GripPane> panes, CorePlaces model,
        IReadOnlyList<int> slots, D02.ShellPick.Picked picked, Vector2 room)
    {
        foreach (var pane in panes.OrderByDescending(pane => Own(pane, picked)))
        {
            var inside = Inside(pane);
            // The picked sticker comes first: where the whole piece leaves no room, the buttons stand beside that one.
            var stickers = slots.OrderByDescending(slot => slot == picked.Slot).Select(slot => PieceBox.Around(model.Corners(slot, pane.View), inside)).OfType<PieceBox>().ToArray();
            if (PieceButtons.Beside(stickers, room.X, room.Y, inside, picked.Cell is { } cell ? Round(cell, model, pane) : null) is { } box) return box;
        }
        return null;
    }

    private CorePlaces? Model()
    {
        _model ??= Task.Run(() => CorePlaces.Load(System.Environment.GetEnvironmentVariable("M600_ASSETS")!));
        return _model.IsCompletedSuccessfully ? _model.Result : null;
    }

    // The Target's row says only at the press why the selection names none, so its reason is asked where the row takes it from.
    private string? Why(PieceButton button, int piece) => _seat?.Why(PieceButtons.Row(button), PieceButtons.Argument(button, piece))
        ?? (button == PieceButton.Target && !ShellAdapters.Strip.Ordinary ? D02.ShellJumble.WhyNoTarget(out _) : null);

    // One press, for the piece that the buttons stood for when it began and stand for still. The row itself refuses, and says so.
    private void Press(PieceButton button, int piece)
    {
        if (_seat is not { } seat || D02.ShellPick.NowAt(_adopted)?.Piece != piece)
        {
            return;
        }
        // The button names its own piece, also while the opened orbit's page has a position chosen, which the bare row would take.
        var (frame, said, own) = (seat.Frame, seat.Frame.Said, button == PieceButton.Lock || button == PieceButton.Target && ShellAdapters.Strip.Ordinary);
        if (button == PieceButton.Target && ShellAdapters.Strip.Ordinary) ShellAdapters.Strip.NamePiece(piece, () => D02.ShellPick.NowAt(_adopted)?.Piece == piece);
        else if (button == PieceButton.Lock) _locks.Lock(piece);
        else seat.Run(PieceButtons.Row(button), PieceButtons.Argument(button, piece), UserEvent.Click("piece buttons"));
        // Q3.1: a row counts its button's use itself; here none ran.
        if (own && !CallResult.Refused(said, (frame.Said, frame.Message, frame.MessageWarns))) frame.Tokens.ButtonNames.Use(PieceButtons.Row(button));
    }

    // K2 task M3: the key of the Target takes the selected piece home. The page of an opened orbit has it while a position is chosen
    // from its list, and with Jumble on it names a cap (ShellJumble).
    private static bool Homes(string command, string? argument) =>
        command == SolveStrip.TargetRow && argument == null && ShellAdapters.Strip.Ordinary && !ShellAdapters.Rail.Listed;

    public bool Handles(string command, string? argument) => _seat != null && (Homes(command, argument) || command == TurnRing.Row || command == PieceButtons.SwitchRow && GodotObject.IsInstanceValid(D03.RowsA.Look)
        || _pages.Handles(command, argument) || _locks.Handles(command, argument));

    public string? Unavailable(string command, string? argument) => _pages.Handles(command, argument) ? _pages.Unavailable(command, argument)
        : _locks.Handles(command, argument) ? _locks.Unavailable(command, argument) : command == SolveStrip.TargetRow ? ShellAdapters.Strip.Unavailable(command, argument) : command == TurnRing.Row ? WhyNoRing(argument) : argument is null or "on" or "off" ? null : "nothing to do for " + argument;

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_pages.Handles(command, argument)) _pages.Execute(command, argument);
        else if (_locks.Handles(command, argument)) _locks.Execute(command, argument);
        else if (command == TurnRing.Row) Ring(argument, asked);
        else if (command != SolveStrip.TargetRow) D03.RowsSettings.Edit("piece_buttons", asked, D03.RowsA.Look!, a => a.PieceButtons = argument == null ? !a.PieceButtons : argument == "on", true, false);
        else if (D02.ShellPick.Selection is not { Piece: var piece }) ShellAdapters.Strip.Say(SolveStrip.TargetRow, SolveStrip.PickOne);
        else ShellAdapters.Strip.NamePiece((int)piece, () => D02.ShellPick.Selection?.Piece == piece);
    }
}
