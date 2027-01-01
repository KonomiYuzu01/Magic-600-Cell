using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The round of the ADR changes, P5: what the parts `piece` and `locks` have from the window. Both belong to
/// <see cref="PieceAdapter"/>, which brings them the steps and the rows.</summary>
internal abstract class PieceHost : IRailHost
{
    protected AdapterSeat? Seat { get; private set; }
    protected abstract string Press { get; }
    protected bool Waits => Seat is not { } seat || D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0;

    public virtual void Attach(AdapterSeat seat) => Seat = seat;
    public virtual void Detach() => Seat = null;

    public string? Prepare() => Seat is { } seat ? seat.Prepare() : SessionRows.NoSession;

    public SentCall Send(string row, string args, bool confirms) => Seat is { } seat
        ? seat.Send(row, args, UserEvent.Click(Press) with { Confirms = confirms }) : new SentCall(SentState.NotSent, Why: SessionRows.NoSession);

    private string Label(AdapterSeat seat, string row) => seat.Registry.Commands.TryGetValue(row, out var command) ? command.Label : row;
    public void Say(string row, string why) { if (Seat is { } seat) seat.Frame.Say($"{Label(seat, row)}: {RowWords.Plain(why)}", true); }
    public void Tell(string row, string words) { if (Seat is { } seat) seat.Frame.Say($"{Label(seat, row)}: {words}"); }

    /// <summary>The host ends the keys on their way before it answers, and one of them may open another solve. The window goes
    /// over to it before the answer is used.</summary>
    public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
    {
        if (Seat is not { Library: { } library } seat) return request.Failed(SessionRows.NoSession);
        var answer = library.SolveRead(seat.Host, request, present);
        return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;
    }

    // A part that comes with its first content, and comes again with it after another solve.
    protected void Reaches(IPartControl part) { if (part.Filled && Seat is { } seat && seat.Frame.Needs is { } needs && needs.Waits(part.Id)) needs.Reach(part.Id); }
}

/// <summary>The pages of the chosen piece and of the pinned ones (<see cref="PiecePages"/>).</summary>
internal sealed class PagesAdapter : PieceHost
{
    private PiecePages? _model;
    private PiecePageView? _view;
    // What was chosen last: a place in the list of the opened orbit's page, or a piece, and the click that did it.
    private (OrbitPlace? Place, int? Piece, int Click) _chose;

    protected override string Press => "piece page";
    public PiecePages? Model => _model;

    public IPartControl? Part(ChromeFrame frame)
    {
        // A run that is watched or measured keeps its window as it is.
        if (ShellChrome.SampleOn || !D02.ShellJumble.Solving) return null;
        _model = new PiecePages(this, new PieceSight(D02.ShellPick.Places.Of, D02.ShellPick.Places.Refused, slot => ShellAdapters.Strip.Places()?.Position(slot)));
        // The dock that the cards had is this part's place from now on, and frees what it still holds then.
        var cards = D02.ShellCards.Hand;
        ChromeWidgets.Detach(cards);
        _view = new PiecePageView(_model, () => frame.Tokens, (row, argument, asked) => Seat?.Run(row, argument, asked), Say);
        _view.Caps(cards, false);
        return _view;
    }

    public override void Attach(AdapterSeat seat)
    {
        if (_model is not { } model || _view is not { } view) return;
        base.Attach(seat);
        seat.Feed.Received += model.Take;
        seat.Feed.Closed += model.Close;
        seat.Frame.Recoloured += view.Dress;
        seat.Frame.Rebuilt += view.Dress;
        D02.ShellPick.PlacesChanged += model.Placed;
        if (seat.Feed.Last is { } last) model.Take(last);
    }

    public override void Detach()
    {
        if (Seat is { } seat && _model is { } model && _view is { } view)
        {
            seat.Feed.Received -= model.Take;
            seat.Feed.Closed -= model.Close;
            seat.Frame.Recoloured -= view.Dress;
            seat.Frame.Rebuilt -= view.Dress;
            D02.ShellPick.PlacesChanged -= model.Placed;
        }
        _model?.Close();
        (_model, _view, _chose) = (null, null, default);
        base.Detach();
    }

    /// <summary>Another solve is open: its pages begin with nothing chosen.</summary>
    public void Forget() => _chose = default;

    public void Step()
    {
        if (Seat is null || _model is not { } model || _view is not { } view || !GodotObject.IsInstanceValid(view)) return;
        var place = ShellAdapters.Rail is { Listed: true, Chosen: { } listed } ? listed : null;
        var now = (place, place is null && D02.ShellPick.Selection is { } picked ? (int?)picked.Piece : null, D02.ShellPick.Clicks);
        if (now != _chose)
        {
            // The same piece chosen again brings its page to the front, and the same place does not.
            var (was, had, _) = _chose;
            _chose = now;
            if (place is null || !ReferenceEquals(was, place) || had != now.Item2) model.Choose(now.Item2, place?.Position);
        }
        // The facts of a cap are a jumbled state's, and so are its cards.
        view.Caps(D02.ShellCards.Hand, D02.ShellJumble.Feed.State.Mode);
        Reaches(view);
        model.Step(view.On && view.IsVisibleInTree(), Waits);
    }

    private const string Show = ObjectRows.InspectRow, Clear = "card.reference.clear";

    public bool Handles(string command, string? argument) => Seat != null && _model is { } model && (command is PiecePageView.FollowRow or Show or PiecePageView.ReferenceRow or Clear
        || command == PiecePageView.LetGoRow && (Page(model, argument) is { } page ? model.IsPinned(page) : !D02.ShellJumble.Feed.State.Mode));

    // A page by its id, as piece-7 and place-7; without one it is the page in front.
    private static PiecePage? Page(PiecePages model, string? id) => string.IsNullOrWhiteSpace(id) ? model.Front : model.Tabs.FirstOrDefault(page => page.Id == id.Trim());
    private static int? Typed(string? argument) => int.TryParse(argument?.Trim(), System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out var piece) && piece < CorePlaces.Pieces ? piece : null;

    public string? Unavailable(string command, string? argument) => _model is not { } model ? SessionRows.NoSession : command switch
    {
        PiecePageView.FollowRow => !string.IsNullOrWhiteSpace(argument) && Typed(argument) is null ? "a piece has a number below 177120" : argument is null && model.Front is null ? PiecePages.ChooseFirst : null,
        Show => model.Front is null ? PiecePages.ChooseFirst : null,
        PiecePageView.LetGoRow => Page(model, argument) is { } page && model.IsPinned(page) ? null : "this page is not pinned",
        PiecePageView.ReferenceRow => model.Tabs.Count == 0 && !D02.ShellJumble.Feed.State.Mode ? PiecePages.ChooseFirst : null,
        Clear => model.HasReference || D02.ShellCards.HasReference ? null : "no reference state is set",
        _ => null,
    };

    public void Execute(string command, string? argument)
    {
        if (Seat is not { } seat || _model is not { } model) return;
        string? why = null;
        switch (command)
        {
            case PiecePageView.FollowRow: why = Typed(argument) is { } piece ? model.Pin(piece) : model.Pin(model.Front); break;
            case PiecePageView.LetGoRow: if (Page(model, argument) is { } page) model.LetGo(page); break;
            // With Jumble on the cards of the caps keep the same moment beside the pages.
            case PiecePageView.ReferenceRow: why = model.Tabs.Count == 0 ? null : model.SetReference(); if (D02.ShellJumble.Feed.State.Mode) D02.ShellCards.Refer(argument); break;
            case Clear: model.ClearReference(); D02.ShellCards.Refer(null, false); break;
        }
        if (why != null) Say(command, why);
        else if (_view?.Filled == true) seat.Frame.ShowPart(Parts.Piece);
    }
}

/// <summary>The locks (<see cref="LockLayers"/>).</summary>
internal sealed class LocksAdapter(Func<PiecePages?> pages) : PieceHost
{
    private LockLayers? _model;
    private LocksPanel? _view;
    private PressQuestion? _asked;
    // The preview that stands, of which the host is asked once what it would touch.
    private ulong? _preview;
    private bool _due;

    protected override string Press => "locks";
    public LockLayers? Model => _model;

    /// <summary>What a point of the window is on the surface of the views, and in which view (Shell.SurfacePoint and ViewAt). Null
    /// until the shell gives it: then no lock can be dropped on a piece, and the drop says so.</summary>
    public Func<Vector2, (uint X, uint Y, ulong? View)?>? At { get; set; }

    public IPartControl? Part(ChromeFrame frame)
    {
        if (ShellChrome.SampleOn || !D02.ShellJumble.Solving) return null;
        _model = new LockLayers(this, () => frame.States.Has(Special.Practice));
        _view = new LocksPanel(_model, () => frame.Tokens, () => pages()?.What ?? LockHolds.None, () => pages()?.Group ?? (false, []));
        _view.Dropped += Drop;
        return _view;
    }

    public override void Attach(AdapterSeat seat)
    {
        if (_model is not { } model || _view is not { } view) return;
        base.Attach(seat);
        seat.Feed.Received += model.Take;
        seat.Feed.Closed += model.Close;
        seat.Frame.Recoloured += view.Dress;
        seat.Frame.Rebuilt += view.Dress;
        ShellAdapters.Lifecycle.Events.Begins(events => events.Happened += Happened);
        if (seat.Feed.Last is { } last) model.Take(last);
    }

    public override void Detach()
    {
        if (Seat is { } seat && _model is { } model && _view is { } view)
        {
            seat.Feed.Received -= model.Take;
            seat.Feed.Closed -= model.Close;
            seat.Frame.Recoloured -= view.Dress;
            seat.Frame.Rebuilt -= view.Dress;
        }
        _model?.Close();
        (_model, _view, _asked, _preview, _due) = (null, null, null, null, false);
        base.Detach();
    }

    /// <summary>Another solve is open: the preview that stood was the earlier one's.</summary>
    public void Forget() => (_preview, _due) = (null, false);

    private void Happened(IReadOnlyList<SolveEvent> events)
    {
        if (_model is not { } model) return;
        foreach (var one in events)
        {
            switch (one.Kind)
            {
                case SolveKind.PreviewShown: (_preview, _due) = (one.Preview, one.Preview != null); break;
                case SolveKind.PreviewDropped or SolveKind.PreviewStale: (_preview, _due) = (null, false); model.Preview(null, null); break;
                case SolveKind.BlockJoined: Tell(LockLayers.BlockRow, LockLayers.Joined(null)); break;
            }
        }
    }

    public void Step()
    {
        if (Seat is not { Library: { } library } seat || _model is not { } model || _view is not { } view || !GodotObject.IsInstanceValid(view)) return;
        if (_due && !Waits && _preview is { } id)
        {
            _due = false;
            var answer = library.PreviewResult(seat.Host, id) == HostLibrary.Ok ? library.Answer(seat.Host) : null;
            // The question may have ended a key that opened another solve.
            if (!seat.Follow() && _preview == id) model.Preview(id, answer is null ? null : LockTouch.OfPreview(answer));
        }
        // What asks comes into sight, whichever key or button the act was.
        if (!ReferenceEquals(_asked, model.Question))
        {
            _asked = model.Question;
            if (_asked != null) seat.Frame.ShowPart(Parts.Locks);
        }
        Reaches(view);
        view.Step();
        model.Step(view.On && view.IsVisibleInTree(), Waits);
    }

    // The sticker under the point says which piece, as a click there does; nothing is chosen by it.
    private void Drop(string? layer, Vector2 point)
    {
        if (Seat is not { } seat || _model is not { } model) return;
        if (At?.Invoke(point) is not var (x, y, view) || view is null) { Say(LockLayers.SaveRow, "drop it on a piece in a view"); return; }
        var revision = ((ulong?)seat.Feed.Last?.EngineRevision, seat.Feed.Last?.Moment);
        D02.ShellPick.GripClick(x, y, pick =>
        {
            if (Seat != seat || _model != model) return true;
            if (revision != ((ulong?)seat.Feed.Last?.EngineRevision, seat.Feed.Last?.Moment)) Say(LockLayers.SaveRow, SolveRail.Moved);
            else if (pick is null) Say(LockLayers.SaveRow, "no piece is there");
            else model.Drop(layer, (int)pick.Piece, pick.Slot is { } slot ? ShellAdapters.Strip.Places()?.Position((int)slot) : null);
            return true;
        }, view);
    }

    /// <summary>The button at a piece: the piece goes into a layer, and never its place.</summary>
    public void Lock(int piece) => _model?.ProtectPiece(piece);

    // The place that the page of the chosen piece is about: where it stays, or where its piece is now.
    private int? Place => ShellAdapters.Rail is { Listed: true, Chosen: { } listed } ? listed.Position
        : ShellAdapters.Piece.Picked is { Slot: { } slot } ? ShellAdapters.Strip.Places()?.Position(slot) : null;

    public bool Handles(string command, string? argument) => Seat != null && _model != null && command is LockLayers.PlaceRow or LockLayers.FreeRow or LockLayers.BlockRow or LockLayers.HomeBlockRow or LockLayers.UnblockRow
        or LockLayers.SaveRow or LockLayers.SwitchRow or LockLayers.RemoveRow or LockLayers.GroupRow;

    public string? Unavailable(string command, string? argument) => _model is not { } model ? SessionRows.NoSession
        : command is LockLayers.SaveRow or LockLayers.SwitchRow or LockLayers.RemoveRow or LockLayers.GroupRow or LockLayers.PlaceRow or LockLayers.FreeRow && !model.Built ? LockLayers.OrbitsOnly : null;

    public void Execute(string command, string? argument)
    {
        if (Seat is not { } seat || _model is not { } model || _view is not { } view) return;
        if (command is LockLayers.PlaceRow or LockLayers.FreeRow or LockLayers.BlockRow or LockLayers.HomeBlockRow or LockLayers.UnblockRow) { model.AtPlace(command, argument, Place); return; }
        // The rows of a layer are acts on the one that is chosen in the part, which comes into sight for them.
        seat.Frame.ShowPart(Parts.Locks);
        view.Do(command, argument);
    }
}
