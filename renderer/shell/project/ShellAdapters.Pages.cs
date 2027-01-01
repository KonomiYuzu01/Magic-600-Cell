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

/// <summary>The pages of the chosen piece and of the pinned ones (<see cref="PiecePages"/>). <c>drawn</c> is the selected piece where
/// the frame draws it.</summary>
internal sealed class PagesAdapter(Func<D02.ShellPick.Picked?> drawn) : PieceHost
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
        _view = new PiecePageView(_model, () => frame.Tokens, (row, argument) => Seat?.Run(row, argument, UserEvent.Click(Press)), Say);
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
        Choose(model);
        // The facts of a cap are a jumbled state's, and so are its cards.
        view.Caps(D02.ShellCards.Hand, D02.ShellJumble.Feed.State.Mode);
        Reaches(view);
        model.Step(view.On && view.IsVisibleInTree(), Waits);
    }

    /// <summary>Which place and which piece a row or a button without a name means (<see cref="PiecePages.Meant"/>). A key can come
    /// before the step that takes the last click, so the choice is taken first.</summary>
    public PieceMeant Meant()
    {
        if (Seat is null || _model is not { } model) return default;
        Choose(model);
        return model.Meant(drawn() is { Slot: { } slot } seen && ShellAdapters.Strip.Places()?.Position((int)slot) is { } place ? ((int)seen.Piece, place, seen.Revision) : null);
    }

    private void Choose(PiecePages model)
    {
        var place = ShellAdapters.Rail is { Listed: true, Chosen: { } listed } ? listed : null;
        var now = (place, place is null && D02.ShellPick.Selection is { } picked ? (int?)picked.Piece : null, D02.ShellPick.Clicks);
        if (now == _chose) return;
        // The same piece chosen again brings its page to the front, and the same place does not.
        var (was, had, _) = _chose;
        _chose = now;
        if (place is null || !ReferenceEquals(was, place) || had != now.Item2) model.Choose(now.Item2, place?.Position);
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
