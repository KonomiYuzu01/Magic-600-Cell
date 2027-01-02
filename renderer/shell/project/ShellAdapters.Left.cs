using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static LeftAdapter Left { get; } = new();
}

/// <summary>K2 W3: marks over both views on the pieces that are left when only the colours are restored (<see cref="LeftPieces"/> has the
/// rules). It sends nothing to the session and chooses nothing: it reads what the pointer is on and what is selected.</summary>
internal sealed class LeftAdapter : IShellAdapter, ISolveReader
{
    private const string LineName = "LeftPiecesLine";
    private readonly LeftPieces _model = new();
    private readonly Func<int, int, (double X, double Y)?> _spot;
    private AdapterSeat? _seat;
    private LeftMarks? _marks;
    private LeftSpots? _spots;
    private IReadOnlyList<D02.ShellGrip.GripPane> _panes = [];
    private string? _line;

    public LeftAdapter() => _spot = (pane, place) => _spots!.At(place, _panes[pane].View) is { } at
        ? (_panes[pane].Rect.Position.X + at.X * _panes[pane].Rect.Size.X, _panes[pane].Rect.Position.Y + at.Y * _panes[pane].Rect.Size.Y) : null;

    public string? Missing => null;
    public bool Handles(string command, string? argument) => _seat != null && command == LeftPieces.Row;
    public string? Unavailable(string command, string? argument) => argument != null ? "nothing to do for " + argument : _model.Unavailable;
    public void Execute(string command, string? argument, UserEvent? asked) => _model.Toggle();

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero) return;
        _seat = seat;
        var marks = _marks = new LeftMarks(() => seat.Frame.Tokens);
        // Under the squares of the strip, Wanted's dot and the ring of a found place, which stand there already.
        seat.Frame.OnViews.AddChild(marks); seat.Frame.OnViews.MoveChild(marks, 0);
        seat.Feed.Received += _model.Take;
        seat.Feed.Closed += _model.Close;
        seat.Frame.Rebuilt += Recolour;
        seat.Frame.Recoloured += Recolour;
        ShellAdapters.Lifecycle.Events.Begins(events => events.Shown += Happened);
        if (seat.Feed.Last is { } last) _model.Take(last);
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= _model.Take;
            seat.Feed.Closed -= _model.Close;
            seat.Frame.Rebuilt -= Recolour;
            seat.Frame.Recoloured -= Recolour;
        }
        _model.Close();
        (_seat, _marks, _spots, _panes, _line) = (null, null, null, [], null);
    }

    private void Happened(SolveEvent one, bool stands)
    {
        if (_seat is not null) _model.Show(one, stands, ShellAdapters.Lifecycle.Open.Copy);
    }

    private void Recolour()
    {
        _marks?.QueueRedraw();
        if (_seat is { } seat) Say(seat);
    }

    /// <summary>At most one reading, after the frame is submitted, and none while a turn moves or a key is on its way.</summary>
    public void Step(ulong adopted)
    {
        if (_seat is not { } seat || _marks is not { } marks || !GodotObject.IsInstanceValid(marks)) return;
        _model.Step(this, D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);
        // The receipts of the host's answer may have closed the window's solve.
        if (_seat is null) return;
        var views = 0L;
        var drawn = _model.Drawn(adopted) && _model.Pieces != null && !Elsewhere(adopted);
        if (drawn && ShellAdapters.Strip.Places() is { } tables)
        {
            _spots ??= new LeftSpots(tables);
            (views, _, _panes) = seat.Panes(tables.Core);
        }
        else drawn = false;
        var pointed = D02.ShellPick.HoverAtPointer is { } hover && hover.Revision == adopted ? (int?)hover.Piece : null;
        if (_model.Place(drawn, views, _panes.Count, _spot, pointed, (int?)D02.ShellPick.Selection?.Piece)) marks.Put(_model.Picture);
        if (_model.Line != _line) Say(seat);
    }

    // Whether the views show pieces elsewhere than the state has them: a turn on its way to the state, a preview's outcome or a step that is
    // only laid on, a turn under the hand or at the ring, and the slice's own preview. Whoever draws a turn in another way has to be named here.
    private static bool Elsewhere(ulong adopted) => D02.ShellTurn.Runs || D02.ShellPreview.Pair is { Picks: PairPicks.Piece }
        || ShellAdapters.Steps.Carried is not null || D02.ShellSlice.MovingAt(adopted) is not null;

    // While the numbers of a new state are read the line stays, empty, so that the views keep their size.
    private void Say(AdapterSeat seat)
    {
        _line = _model.Line;
        ViewLine.Set(seat.Frame.Global, LineName, _line is { Length: > 0 } ? _line : null, _line, seat.Frame.Tokens.C("text.dim"), keep: _line != null);
    }

    /// <summary>The host ends the keys on their way before it answers, and one of them may open another solve. The window goes over to it
    /// before the answer is used.</summary>
    public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
    {
        if (_seat is not { Library: { } library } seat) return request.Failed(SessionRows.NoSession);
        var answer = library.SolveRead(seat.Host, request, present);
        return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;
    }
}

/// <summary>An open diamond on each piece that is left, four ticks round the place where one of them belongs, and a dashed line between the two.
/// Their strokes and their size are those of the marks of an own tool (<see cref="PuzzleMarksLayer"/>). They take no press.</summary>
internal sealed partial class LeftMarks : Control
{
    private readonly Func<TokenSet> _tokens;
    private LeftPicture _picture = LeftPicture.None;

    public LeftMarks(Func<TokenSet> tokens)
    {
        (_tokens, Name, MouseFilter) = (tokens, "LeftMarks", MouseFilterEnum.Ignore);
        SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
    }

    public void Put(LeftPicture picture) { _picture = picture; QueueRedraw(); }

    public override void _Draw()
    {
        if (_picture.Pieces.Count + _picture.Homes.Count == 0) return;
        TokenSet t = _tokens();
        float size = t.Px("icon.small") * .72f;
        Color ground = t.C("window.background", .7f), left = t.C("severity.warning"), home = t.C("severity.ok");
        foreach (var link in _picture.Links)
        {
            Vector2 from = new((float)link.FromX, (float)link.FromY), to = new((float)link.ToX, (float)link.ToY);
            DrawDashedLine(from, to, ground, 3.7f, 5, true); DrawDashedLine(from, to, home, 1.5f, 5, true);
        }
        foreach (var mark in _picture.Pieces)
        {
            Vector2 at = new((float)mark.X, (float)mark.Y);
            float d = mark.Stressed ? size * 1.2f : size;
            Vector2[] diamond = [at + new Vector2(0, -d), at + new Vector2(d, 0), at + new Vector2(0, d), at + new Vector2(-d, 0), at + new Vector2(0, -d)];
            DrawPolyline(diamond, ground, mark.Stressed ? 5.2f : 4, true); DrawPolyline(diamond, left, mark.Stressed ? 2.8f : 1.8f, true);
        }
        foreach (var (x, y) in _picture.Homes)
            foreach (Vector2 way in new[] { Vector2.Up, Vector2.Right, Vector2.Down, Vector2.Left })
            {
                Vector2 at = new((float)x, (float)y), near = at + way * (size * .42f), far = at + way * (size * 1.2f);
                DrawLine(near, far, ground, 4, true); DrawLine(near, far, home, 1.8f, true);
            }
    }
}
