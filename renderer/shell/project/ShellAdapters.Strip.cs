using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2 gap package 6: what the strip does for the page of the opened orbit.</summary>
internal interface IStripAdapter : IPartAdapter
{
    /// <summary>A press that names a role goes the way of the strip's own (<see cref="SolveStrip.Name"/>).</summary>
    void Name(string row, string args, Func<bool> stands);

    /// <summary>K2 task M3: the selected piece is wanted at its home (<see cref="SolveStrip.NamePiece"/>).</summary>
    void NamePiece(int piece, Func<bool> stands);

    /// <summary>Says why a row of the roles did nothing.</summary>
    void Say(string row, string why);

    /// <summary>Whether the roles are named on this strip: not with Jumble on, where the key of the Target names a cap.</summary>
    bool Ordinary { get; }

    /// <summary>Whether the host still reads a typed name: nothing was sent yet.</summary>
    bool Reads { get; }

    /// <summary>The model's own tables, or null while they are read.</summary>
    StripPlaces? Places();

    /// <summary>The positions that have a mark of the strip or of the orbit page in the views now.</summary>
    IReadOnlyList<(string Slot, int Position)> Marked { get; }
}

internal static partial class ShellAdapters
{
    public static IStripAdapter Strip { get; } = new StripAdapter();
}

/// <summary>K2 gap package 8, the first step of solving: the Target, the wanted piece and the buffers of the open solve, the ways
/// under the Target, and their marks in the views. <see cref="SolveStrip"/> has the rules, and <see cref="RelationStrip"/>
/// draws it as it draws the sample's. This brings the receipts and at most one reading a frame, and sends what a press comes
/// to by the one way to the session (<see cref="SessionGate"/>).</summary>
internal sealed class StripAdapter : IStripAdapter, IRailHost
{
    private const string OnALine = "press Use on one of the ways under the Target";
    private SolveStrip? _model;
    private RelationStrip? _strip;
    private AdapterSeat? _seat;
    private StripMarks? _marks;
    // The model's own tables, which are read once, on a thread of their own, when the first role is named.
    private Task<StripPlaces>? _tables;
    private bool _told;
    // What the marks were last placed for, and the item whose absence from a view was said.
    private int _drawn;
    private string? _sought;

    public string? Missing => null;

    public Control? Part(ChromeFrame frame, CommandRegistry registry)
    {
        // A run that is watched or measured keeps its window as it is.
        if (!D02.ShellJumble.Solving) return null;
        _model = new SolveStrip(this, position => Tables()?.Orbit(position)) { Choice = Choice };
        // The names of the pieces come from the same tables, and a view names a piece before any role is there.
        _ = Tables();
        return _strip = new RelationStrip(_model, () => frame.Tokens, _ => 0);
    }

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero || _model is not { } model || _strip is not { } strip)
        {
            return;
        }
        _seat = seat;
        var marks = _marks = new StripMarks(() => seat.Frame.Tokens);
        seat.Frame.Overlays.AddChild(marks);
        seat.Frame.Overlays.MoveChild(marks, 0);
        seat.Feed.Received += model.Take;
        seat.Feed.Closed += model.Close;
        seat.Frame.Rebuilt += Again;
        seat.Frame.Recoloured += strip.Recolour;
        seat.Frame.Recoloured += marks.QueueRedraw;
        if (seat.Feed.Last is { } last)
        {
            model.Take(last);
        }
    }

    public void Detach()
    {
        if (_seat is { } seat && _model is { } model && _strip is { } strip && _marks is { } marks)
        {
            seat.Feed.Received -= model.Take;
            seat.Feed.Closed -= model.Close;
            seat.Frame.Rebuilt -= Again;
            seat.Frame.Recoloured -= strip.Recolour;
            seat.Frame.Recoloured -= marks.QueueRedraw;
        }
        _model?.Close();
        (_seat, _model, _strip, _marks, _drawn, _sought, Marked) = (null, null, null, null, 0, null, []);
    }

    private void Again() => _strip?.Refresh(false);

    // What the solver chose last: a place in the list of the opened orbit's page, or the piece that is selected in a view.
    private StripChoice? Choice()
    {
        if (ShellAdapters.Rail is { Listed: true, Chosen: { } place }) return new(null, place.Position, () => ReferenceEquals(ShellAdapters.Rail.Chosen, place));
        return ShellAdapters.Piece.Picked is { } picked ? new(picked.Piece, picked.Slot is { } slot ? Tables()?.Position(slot) : null, () => ShellAdapters.Piece.Picked == picked) : null;
    }

    /// <summary>At most one reading, after the frame is submitted, and none while the strip is out of sight, a turn moves or a
    /// key is on its way or waits for its turn. The marks follow the views in every frame.</summary>
    public void Step(ulong adopted)
    {
        if (_seat is not { } seat || _model is not { } model || _strip is not { } strip) return;
        var seen = strip.IsVisibleInTree();
        model.Step(seen, D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);
        if (_tables is { IsCompleted: true } read && !_told)
        {
            _told = true;
            if (read.Exception is { } error) GD.PushError($"the strip has no table of the positions: {error.InnerException?.Message}");
            else PlaceNames.Take(read.Result);
            model.Placed();
        }
        if (_marks is not { } marks || !GodotObject.IsInstanceValid(marks)) return;
        // The position that is chosen on the opened orbit's page has its mark beside the strip's.
        var chosen = ShellAdapters.Rail.Chosen;
        var named = seen ? model.Marks() : [];
        Marked = chosen is null ? named : [.. named, (SolveOrbit.Mark, chosen.Position)];
        Mark(seat, model, marks, Marked, strip.Linked, chosen);
    }

    public void Name(string row, string args, Func<bool> stands) => _model?.Name(row, args, stands);

    public void NamePiece(int piece, Func<bool> stands) => _model?.NamePiece(piece, stands);

    public bool Ordinary => _seat != null && _model?.Ordinary == true;

    public bool Reads => _model?.Reads == true;

    public StripPlaces? Places() => Tables();

    public IReadOnlyList<(string Slot, int Position)> Marked { get; private set; } = [];

    private StripPlaces? Tables()
    {
        _tables ??= Task.Run(() => StripPlaces.Load(System.Environment.GetEnvironmentVariable("M600_ASSETS")!));
        return _tables.IsCompletedSuccessfully ? _tables.Result : null;
    }

    // Each mark stands on the first sticker of its position that a view draws. They are placed again when a view moved.
    private void Mark(AdapterSeat seat, SolveStrip model, StripMarks marks, IReadOnlyList<(string Slot, int Position)> named, string? linked, OrbitPlace? chosen)
    {
        // What the solver pressed last, in the strip or on the page, is stressed and is looked for in both views.
        var slot = chosen is null ? model.Pressed : SolveOrbit.Mark;
        var pressed = chosen is null ? model.Pressed : $"Position {PlaceNames.Place(chosen.Position)}";
        if (named.Count == 0)
        {
            if (_drawn != 0) marks.Put([]);
            (_drawn, _sought) = (0, pressed is null ? null : _sought);
            return;
        }
        if (Tables() is not { } tables) return;
        var (views, _, panes) = seat.Panes(tables.Core);
        var now = named.Aggregate(HashCode.Combine(views, linked, pressed), HashCode.Combine);
        if (now == _drawn && _sought == pressed) return;
        _drawn = now;
        var placed = panes.SelectMany(pane => named.Select(one => (Pane: pane.Name, one.Slot, At: Spot(tables, pane, one.Position)))).ToArray();
        marks.Put(placed.Where(one => one.At is not null).Select(one => (one.Slot, one.At!.Value, one.Slot == slot || one.Slot == linked)).ToArray());
        if (_sought == pressed) return;
        _sought = pressed;
        // No view turns for a press, so one that does not draw the place is named. Local may have more than one pane.
        var without = placed.Where(one => one.Slot == slot).GroupBy(one => one.Pane.Split(' ')[0]).Where(view => view.All(one => one.At is null)).Select(view => view.Key).ToArray();
        if (without.Length > 0) seat.Frame.Say($"{(slot == SolveOrbit.Mark ? pressed : model.Cells().Single(cell => cell.Slot == slot).Word)}: not in sight in {string.Join(" and ", without)}", true);
    }

    private static Vector2? Spot(StripPlaces tables, D02.ShellGrip.GripPane pane, int position)
    {
        foreach (var slot in tables.Slots(position))
        {
            if (tables.Core.Place(slot, pane.View) is { } at) return pane.Rect.Position + new Vector2((float)at.X, (float)at.Y) * pane.Rect.Size;
        }
        return null;
    }

    // The rows of Next are answered here as soon as the host says anything of it.
    private static bool Next(string command) => command is SolveStrip.KeepRow or SolveStrip.ActivateRow or SolveStrip.ClearNextRow;

    public bool Handles(string command, string? argument) => _seat != null && (Next(command) && _model?.KeepsNext == true || command is SetupSearch.Search or SetupSearch.Use or SolveStrip.BufferRow || command == SolveStrip.TargetRow && argument != null);

    public string? Unavailable(string command, string? argument) => _model is not { } model ? SessionRows.NoSession : Next(command) ? null : command == SetupSearch.Use ? model.NoUse ?? OnALine
        : command is SolveStrip.TargetRow or SolveStrip.BufferRow ? !model.Ordinary ? SolveRail.JumbleOff : !SolveStrip.Steps(argument) ? null : command == SolveStrip.BufferRow ? SolveStrip.ChooseOne : SolveStrip.PickOne
        : SolveStrip.Way(argument) == null ? "nothing to do for " + argument : null;

    /// <summary>A typed search is the press on its button, whose list stands under the Target in the steps: they come into sight
    /// first. A typed role is the one that its name names.</summary>
    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (command == SolveStrip.KeepRow) _model?.KeepNext();
        else if (command == SolveStrip.ClearNextRow) _model?.ClearNext();
        // What is asked before the solver goes to another orbit stands in the steps.
        else if (command == SolveStrip.ActivateRow) { if (_seat is { } own) ShellAdapters.Reveal(own, command, () => _strip, ShellAdapters.OpenSteps, () => _model?.ActivateNext()); }
        else if (command is SolveStrip.TargetRow or SolveStrip.BufferRow) _model?.Type(command, argument);
        else if (_seat is { } seat) ShellAdapters.Reveal(seat, command, () => _strip, ShellAdapters.OpenSteps, () => _model?.Search(SolveStrip.Way(argument)!));
    }

    string? IRailHost.Prepare() => _seat is { } seat ? seat.Prepare() : SessionRows.NoSession;

    SentCall IRailHost.Send(string row, string args, bool confirms) => _seat is { } seat
        ? seat.Send(row, args, UserEvent.Click("relation strip") with { Confirms = confirms }) : new SentCall(SentState.NotSent, Why: SessionRows.NoSession);

    public void Say(string row, string why)
    {
        if (_seat is { } seat) seat.Frame.Say($"{seat.Registry.Commands[row].Label}: {RowWords.Plain(why)}", true);
    }

    public void Tell(string row, string words) => _seat?.Frame.Say($"{_seat.Registry.Commands[row].Label}: {words}");

    /// <summary>The host ends the keys on their way before it answers, and one of them may open another solve. The window goes
    /// over to it before the answer is used.</summary>
    public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
    {
        if (_seat is not { Library: { } library } seat)
        {
            return request.Failed(SessionRows.NoSession);
        }
        var answer = library.SolveRead(seat.Host, request, present);
        return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;
    }
}

/// <summary>The marks of the strip over the two views, drawn by the window and not by the render core. They take no press.</summary>
internal sealed partial class StripMarks : Control
{
    private readonly Func<TokenSet> _tokens;
    private IReadOnlyList<(string Slot, Vector2 At, bool Stressed)> _marks = [];

    public StripMarks(Func<TokenSet> tokens)
    {
        (_tokens, Name, MouseFilter) = (tokens, "StripMarks", MouseFilterEnum.Ignore);
        SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
    }

    public void Put(IReadOnlyList<(string Slot, Vector2 At, bool Stressed)> marks)
    {
        _marks = marks;
        QueueRedraw();
    }

    public override void _Draw()
    {
        var t = _tokens();
        float size = t.Px("icon.small") * 1.2f;
        foreach (var (slot, at, stressed) in _marks)
        {
            // The chosen position of the orbit page has the ring alone, which no named place looks like.
            if (slot == SolveOrbit.Mark)
            {
                DrawArc(at, size, 0, Mathf.Tau, 32, t.C("window.background", .7f), 4, true);
                DrawArc(at, size, 0, Mathf.Tau, 32, t.C("strip.link"), 1.5f, true);
                continue;
            }
            // The ground of the window under each line keeps a mark readable on a sticker of its own colour.
            StripGlyphs.Mark(this, GetThemeDefaultFont(), slot, at, size + (slot == "wanted" ? 5 : 0), t.C("window.background", .7f), stressed ? 6 : 4, beside: true);
            StripGlyphs.Mark(this, GetThemeDefaultFont(), slot, at, size, t.C("anchor." + slot), stressed ? 3 : 1.6f, beside: true);
            if (stressed) DrawArc(at, size, 0, Mathf.Tau, 32, t.C("strip.link"), 1.5f, true);
        }
    }
}
