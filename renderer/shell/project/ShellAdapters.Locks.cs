using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The locks (<see cref="LockLayers"/>).</summary>
internal sealed class LocksAdapter(Func<PiecePages?> pages) : PieceHost
{
    private LockLayers? _model;
    private LocksPanel? _view;
    private PressQuestion? _asked;
    // The preview that stands, of which the host is asked once what it would touch. The events of the open solve hear of it.
    private ulong? _preview;
    private SolveEvents? _events;
    private bool _due;
    // How many steps more the part is asked to come into sight. One that has just got its first content has a seat only after the next layout.
    private int _brings;
    private const int Steps = 30;

    protected override string Press => "locks";
    public LockLayers? Model => _model;

    /// <summary>What a point of the window is on the surface of the views, and in which view (Shell.SurfacePoint and ViewAt). Null
    /// until the shell gives it: then no lock can be dropped on a piece, and the drop says so.</summary>
    public Func<Vector2, (uint X, uint Y, ulong? View)?>? At { get; set; }

    public IPartControl? Part(ChromeFrame frame)
    {
        if (ShellChrome.SampleOn || !D02.ShellJumble.Solving) return null;
        _model = new LockLayers(this);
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
        ShellAdapters.Lifecycle.Events.Begins(events => { _events = events; events.Happened += Happened; });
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
        (_model, _view, _asked, _preview, _due, _events, _brings) = (null, null, null, null, false, null, 0);
        base.Detach();
    }

    /// <summary>Another solve is open: the preview that stood was the earlier one's, and so was a line that was being typed.</summary>
    public void Forget()
    {
        (_preview, _due, _brings) = (null, false, 0);
        _view?.Forget();
    }

    private void Happened(IReadOnlyList<SolveEvent> events)
    {
        if (_model is not { } model) return;
        foreach (var one in events)
        {
            switch (one.Kind)
            {
                case SolveKind.PreviewShown: (_preview, _due) = (one.Preview, one.Preview != null); break;
                case SolveKind.PreviewDropped or SolveKind.PreviewStale: (_preview, _due) = (null, false); model.Preview(null, null); break;
                case SolveKind.BlockJoined: Tell(LockLayers.BlockRow, LockLayers.Joined(one.Block)); break;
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
            if (!seat.Follow() && _preview == id)
            {
                var touched = answer is null ? null : LockTouch.OfPreview(answer);
                model.Preview(id, touched);
                if (touched is { Count: > 0 }) _events?.Touched(id);
            }
        }
        // What asks comes into sight, whichever key or button the act was.
        if (!ReferenceEquals(_asked, model.Question))
        {
            _asked = model.Question;
            if (_asked != null) _brings = Steps;
        }
        if (_brings > 0)
        {
            _brings--;
            if (view.On && view.IsVisibleInTree()) _brings = 0;
            else if (view.Filled) seat.Frame.ShowPart(Parts.Locks);
        }
        Reaches(view);
        view.Step();
        model.Step(view.On && view.IsVisibleInTree(), Waits);
    }

    // The sticker under the point says which piece, as a click there does; nothing is chosen by it.
    private void Drop(string? layer, Vector2 point)
    {
        if (Seat is not { } seat || _model is not { } locks) return;
        if (At?.Invoke(point) is not var (x, y, view) || view is null) { Say(LockLayers.SaveRow, "drop it on a piece in a view"); return; }
        var revision = ((ulong?)seat.Feed.Last?.EngineRevision, seat.Feed.Last?.Moment);
        D02.ShellPick.GripClick(x, y, pick =>
        {
            if (Seat != seat || _model != locks) return true;
            if (revision != ((ulong?)seat.Feed.Last?.EngineRevision, seat.Feed.Last?.Moment)) Say(LockLayers.SaveRow, SolveRail.Moved);
            else if (pick is null) Say(LockLayers.SaveRow, "no piece is there");
            else locks.Drop(layer, (int)pick.Piece, pick.Slot is { } slot ? ShellAdapters.Strip.Places()?.Position((int)slot) : null);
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
        _brings = Steps;
        view.Do(command, argument);
    }
}
