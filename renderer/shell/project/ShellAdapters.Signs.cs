using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2 (Q12.1): the signs of the marks that a view does not show (<see cref="EdgeSigns"/>), and the way to them.</summary>
internal interface ISignsAdapter : IShellAdapter
{
    /// <summary>Whether a sign lies under a point of the window: a left press there is the sign's.</summary>
    bool Has(Vector2 at);
}

internal static partial class ShellAdapters
{
    public static ISignsAdapter Signs { get; } = new SignsAdapter();
}

/// <summary>It marks nothing itself: it takes what the window marks now, from the parts that do. The signs are worked out again only
/// when a view, a mark or the state is another. Going to a mark turns or moves a view and chooses nothing.</summary>
internal sealed class SignsAdapter : ISignsAdapter
{
    // A view on its way: from where, to where, and what this set last. The solver's own hand on the view ends it where it stands.
    private sealed record Glide(ulong View, ViewEase Ease, double[]? Turn, double[] Pole, Vector2 From, Vector2 To, Vector2 Pane)
    {
        public double[] Q { get; set; } = [];
        public Vector2 Pan { get; set; }
    }

    private const string NotRead = "the model's places are still being read";
    private readonly Dictionary<string, string> _last = new();
    private AdapterSeat? _seat;
    private EdgeSignsUi? _ui;
    private Glide? _glide;
    // The mark whose cell Local was sent to, until Local draws that cell.
    private UnseenMark? _local;
    private string? _opening;
    private ulong _adopted;
    private int _drawn;

    public string? Missing => null;

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero) return;
        _seat = seat;
        var ui = _ui = new EdgeSignsUi(() => seat.Frame.Tokens, () => seat.Frame.Keys?.KeysFor(EdgeSigns.Row, null) ?? "", Go);
        seat.Frame.Overlays.AddChild(ui);
        seat.Frame.Overlays.MoveChild(ui, 0);
        seat.Frame.Rebuilt += Again;
        seat.Frame.Recoloured += Again;
        D02.ShellPick.PlacesChanged += Again;
    }

    public void Detach()
    {
        if (_seat is { } seat) { seat.Frame.Rebuilt -= Again; seat.Frame.Recoloured -= Again; D02.ShellPick.PlacesChanged -= Again; }
        Forget();
        (_seat, _ui, _opening) = (null, null, null);
    }

    // The words, the colours or the place of a piece are another: the next step looks again.
    private void Again() => _drawn = 0;
    private void Forget() { _last.Clear(); (_glide, _local, _drawn) = (null, null, 0); D02.ShellLocal.Plan.Go(null); }

    public bool Has(Vector2 at) => _ui is { } ui && GodotObject.IsInstanceValid(ui) && ui.Has(at);

    public void Step(ulong adopted)
    {
        if (_seat is not { } seat || _ui is not { } ui || !GodotObject.IsInstanceValid(ui)) return;
        _adopted = adopted;
        // A receipt that does not say where the solve stands is no other solve.
        var last = seat.Feed.Last;
        if (last is null or { Moment: not null } && last?.Moment?.Opening != _opening) { Forget(); _opening = last?.Moment?.Opening; }
        // The model's places are read when something is marked first.
        if (!Marked && ui.Signs.Count == 0 && _glide is null || ShellAdapters.Strip.Places() is not { } tables) return;
        Arrive(seat, tables.Core);
        Move();
        var (views, _, panes) = seat.Panes(tables.Core);
        var on = D03.RowsA.Look is not { } look || !GodotObject.IsInstanceValid(look) || look.Look.EdgeSigns;
        var hash = new HashCode();
        hash.Add(views); hash.Add(on); hash.Add(adopted); hash.Add(D02.ShellPick.Selection); hash.Add(ShellAdapters.Find.Slots);
        hash.Add(ShellAdapters.Views.Marked); hash.Add(D02.ShellPreview.FewMovingAt(adopted)); hash.Add(seat.Frame.Tokens);
        foreach (var one in ShellAdapters.Strip.Marked) hash.Add(one);
        foreach (var view in new[] { seat.Frame.Global, seat.Frame.Local }) hash.Add(Badges(view));
        var now = hash.ToHashCode();
        if (now == _drawn) return;
        _drawn = now;
        var signs = new List<(string, EdgeSign)>();
        var marks = on ? Marks(tables) : [];
        PieceBox[] taken = [.. new[] { seat.Frame.Global, seat.Frame.Local }.Select(Badges).OfType<PieceBox>()];
        if (marks.Count > 0)
            foreach (var pane in panes.Where(pane => pane.Name is ViewChoice.Global or ViewChoice.Local))
                signs.AddRange(EdgeSigns.Put(Away(tables.Core, pane, panes, marks), Box(pane.Rect), seat.Frame.Tokens.Px("space.2"), ui.Room, taken).Select(sign => (pane.Name, sign)));
        if (signs.Count > 0 || ui.Signs.Count > 0) ui.Show(signs);
    }

    // The marks that a view does not show. Local's raw chart has a second picture, of the other side: what stands there is in sight.
    private static IReadOnlyList<UnseenMark> Away(CorePlaces core, D02.ShellGrip.GripPane pane, IReadOnlyList<D02.ShellGrip.GripPane> panes, IReadOnlyList<SignMark> marks) =>
        [.. EdgeSigns.Of(core, pane.View, marks).Where(one => !panes.Any(other => other.Name.StartsWith(pane.Name + " ", StringComparison.Ordinal) && marks[one.Mark].Slots.Any(slot => core.Place(slot, other.View) != null)))];

    private static PieceBox Box(Rect2 rect) => new(rect.Position.X, rect.Position.Y, rect.Size.X, rect.Size.Y);

    // The badges that stand in a view's picture.
    private static PieceBox? Badges(ViewFrame? view) =>
        view != null && GodotObject.IsInstanceValid(view) && view.Marks.IsVisibleInTree() && view.Marks.GetChildCount() > 0 ? Box(view.Marks.GetGlobalRect()) : null;

    private bool Marked => D02.ShellPick.Selection is not null || ShellAdapters.Strip.Marked.Count > 0 || ShellAdapters.Find.Slots is not null
        || ShellAdapters.Views.Marked.Count > 0 || D02.ShellPreview.FewMovingAt(_adopted).Length > 0;

    // What the window marks now, each part in its own order. A piece off the lattice has no sticker in a cell, and so no sign.
    private IReadOnlyList<SignMark> Marks(StripPlaces tables)
    {
        var marks = new List<SignMark>();
        void Add(string id, string name, IEnumerable<int>? slots) { if (slots?.Order().ToArray() is { Length: > 0 } at) marks.Add(new(id, name, at)); }
        IReadOnlyList<int>? Stands(int piece) => D02.ShellPick.Places.Of(piece) is { } place && place.Revision == _adopted ? place.Slots : null;
        if (D02.ShellPick.Selection is { } chosen) Add("chosen", "Chosen piece " + PlaceNames.Piece((int)chosen.Piece), Stands((int)chosen.Piece));
        foreach (var (slot, position) in ShellAdapters.Strip.Marked)
            Add(slot, slot switch { "target" => "Target", "buffer_a" => "Buffer A", "buffer_b" => "Buffer B", "wanted" => "Wanted", _ => "Chosen place" }, tables.Slots(position));
        Add("found", "Found place", ShellAdapters.Find.Slots);
        foreach (var mark in ShellAdapters.Views.Marked) if (mark.Place is { } place) Add($"script {mark.Row} {mark.Piece}", mark.Label is { Length: > 0 } label ? label : "The script's mark", tables.Slots(place));
        foreach (var piece in D02.ShellPreview.FewMovingAt(_adopted)) Add("preview " + piece, "The preview moves " + PlaceNames.Piece(piece), Stands(piece));
        return marks;
    }

    public bool Handles(string command, string? argument) => _seat != null && command == EdgeSigns.Row;

    public string? Unavailable(string command, string? argument) => _opening == null ? SessionRows.NoSession
        : argument is not (null or ViewPresets.Global or ViewPresets.Local) ? "nothing to do for " + argument
        : !Marked ? EdgeSigns.NoMark : ShellAdapters.Strip.Places() is not { } tables ? NotRead : Pane(View(argument), tables.Core) is null ? View(argument) + " has no whole picture now" : null;

    public void Execute(string command, string? argument, UserEvent? asked) => Go(View(argument), null);

    // The view that was named, else the one that was chosen last.
    private string View(string? argument) => argument == ViewPresets.Global ? ViewChoice.Global : argument == ViewPresets.Local ? ViewChoice.Local
        : _seat?.Frame.Choice?.Last is ViewChoice.Local && !_seat.Frame.LocalHide.Hidden ? ViewChoice.Local : ViewChoice.Global;

    private D02.ShellGrip.GripPane? Pane(string view, CorePlaces core)
    {
        if (_seat is { } seat) foreach (var pane in seat.Panes(core).Whole) if (pane.Name == view) return pane;
        return null;
    }

    // Goes to the next mark that the view does not show: of these, or of all.
    private void Go(string view, IReadOnlyList<string>? of)
    {
        if (_seat is not { } seat || ShellAdapters.Strip.Places() is not { } tables || Pane(view, tables.Core) is not { } pane) return;
        var marks = Marks(tables);
        var unseen = Away(tables.Core, pane, seat.Panes(tables.Core).Whole, marks).Where(one => of == null || of.Contains(one.Id)).ToArray();
        if (EdgeSigns.Next(unseen, marks, _last.GetValueOrDefault(view)) is not { } to) { seat.Frame.Say(EdgeSigns.AllSeen(view), true); return; }
        _last[view] = to.Id;
        (_glide, _local) = (null, null);
        if (view == ViewChoice.Local) { _local = to; D02.ShellLocal.Plan.Go(to.Cell); }
        else if (D02.ShellHopf.Drawn != D02.ShellHopf.Chain) Bring(pane, tables.Core, to, false);
        else
        {
            // The sticker itself comes to the front, and so to the middle of the picture.
            double[] pole = tables.Core.Home(to.Slot, pane.View.CellShrink); var length = Math.Sqrt(pole.Sum(x => x * x));
            Start(new(HostLibrary.View, new(0), [.. D02.ShellJumble.Camera.Q], [.. pole.Select(x => x / length)], D02.ShellJumble.Pan.Offset(HostLibrary.View), Vector2.Zero, pane.Rect.Size));
        }
    }

    // Local takes its cell by number alone, so its picture is the new cell's at once, and comes in from the side where the mark was.
    private void Arrive(AdapterSeat seat, CorePlaces core)
    {
        if (_local is not { } to) return;
        if (D02.ShellLocal.Plan.Went != to.Cell || Pane(ViewChoice.Local, core) is not { } pane) { _local = null; return; }
        if (core.Front(pane.View) != to.Cell) return;
        _local = null;
        Bring(pane, core, to, true);
    }

    // Moves a picture that does not turn in its pane, as Ctrl+drag moves it and no further, until the mark is in it.
    private void Bring(D02.ShellGrip.GripPane pane, CorePlaces core, UnseenMark to, bool comes)
    {
        ulong view = pane.Name == ViewChoice.Local ? HostLibrary.Local : HostLibrary.View;
        var (at, size, from, factor) = (core.Seen(to.Slot, pane.View), pane.Rect.Size, D02.ShellJumble.Pan.Offset(view), D02.ShellJumble.Zoom.Factor(view));
        var (x, y) = at.Kind == PlaceKind.None ? (0, 0) : SolveFind.Into(at);
        var goal = D02.ShellPan.Clamp(from + new Vector2((float)x, (float)y) * size, size, factor);
        var by = (goal - from) / size;
        if (at.Kind == PlaceKind.None || at.X + by.X is < 0 or > 1 || at.Y + by.Y is < 0 or > 1) _seat?.Frame.Say($"{to.Name}: on {CapNaming.Cell(to.Cell)}, outside {pane.Name}'s picture", true);
        if (comes && to.Side is { } side) from = D02.ShellPan.Clamp(goal + new Vector2((float)side.X, (float)side.Y) * size / 2, size, factor);
        Start(new(view, new(0), null, [], from, goal, size));
    }

    private void Start(Glide glide)
    {
        var (seconds, curve) = D02.ShellTurn.MotionRow?.Invoke(MotionUses.ViewTransition) ?? (0, []);
        glide.Ease.Retarget(1, D02.ShellMotion.Now, seconds, curve);
        Set(_glide = glide);
    }

    private void Move()
    {
        if (_glide is not { } glide) return;
        var (camera, pan) = (D02.ShellJumble.Camera, D02.ShellJumble.Pan);
        if (glide.Ease.Drawn >= 1 || camera.Dragging || pan.Dragging || !camera.Q.AsSpan().SequenceEqual(glide.Q) || pan.Offset(glide.View) != glide.Pan) _glide = null;
        else if (glide.Ease.Step(D02.ShellMotion.Now, false)) Set(glide);
    }

    private static void Set(Glide glide)
    {
        var (camera, pan, share) = (D02.ShellJumble.Camera, D02.ShellJumble.Pan, glide.Ease.Drawn);
        if (glide.Turn is { } from) { SolveFind.Toward(from, glide.Pole, share).CopyTo(camera.Q, 0); camera.Dirty = true; }
        pan.Move(glide.View, glide.From.Lerp(glide.To, (float)share) - pan.Offset(glide.View), glide.Pane, D02.ShellJumble.Zoom.Factor(glide.View));
        (glide.Q, glide.Pan) = ([.. camera.Q], pan.Offset(glide.View));
    }
}
