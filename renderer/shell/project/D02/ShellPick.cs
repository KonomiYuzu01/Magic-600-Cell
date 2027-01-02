using System;
using System.Collections.Generic;
using System.Linq;
using System.Globalization;
using System.Text.Json;
using Godot;

namespace Magic600.Shell.D02;

/// <summary>
/// The views' shared pick context behind M600_D02=1 (ADR-D02 build step B17; ADR-D01.41 and .67): one selection and
/// one hover for every view, set by the core's ID pass through the host (host version 14, m6h_pick_request and
/// m6h_pick_poll). A click selects the piece of the sticker under the pointer, in Global or Local; a click on no
/// sticker clears the selection. Moving the pointer over a view hovers, at most one pick in flight and one every
/// <see cref="HoverEvery"/>. A pick whose frame drew a revision the head has since left is dropped (the host answers it
/// stale), so the selection never names a piece by an older state. Selection and hover are linked across the views: both
/// views read this one context. Nothing here commits or changes the session.
/// </summary>
public static class ShellPick
{
    /// <summary>How often a moving pointer asks for a hover pick, at most.</summary>
    public static readonly TimeSpan HoverEvery = TimeSpan.FromMilliseconds(80);

    /// <summary>A picked sticker: its piece, the sticker's home slot, the slot it occupies (none off the lattice), the
    /// view it was picked in and the revision the picked frame drew.</summary>
    public sealed record Picked(uint Piece, uint Sticker, uint? Slot, bool Lattice, ulong View, ulong Revision)
    {
        /// <summary>The cell the sticker occupies (ADR-D02: a cap is named by its cell), or none off the lattice.</summary>
        public int? Cell => Slot is uint slot ? (int)(slot / 433) : null;

        /// <summary>ADR-D01.10: the picture was a preview's at another stop than "before". The piece is the one that was seen there, and the click gives
        /// no place: where the piece is in the puzzle is another place than the one under the pointer.</summary>
        public bool InPreview { get; init; }

        /// <summary>The cell where that picture had the sticker, for the key that turns its cap, or null where it was on its way.</summary>
        public int? Seen { get; init; }
    }

    /// <summary>The selection, or none.</summary>
    public static Picked? Selection { get; private set; }

    /// <summary>How many clicks have selected something or nothing: a click on what is selected already is one more.</summary>
    public static int Clicks { get; private set; }

    /// <summary>The clicks on the puzzle itself, and what the last one hit. A piece that was named, or that a row went on to
    /// (<see cref="Choose"/>), is none: a script that waits for a click takes nothing else.</summary>
    public static (int Count, Picked? Found) Pressed { get; private set; }

    /// <summary>Goes on by one at each click, and once more where that click picks nothing: as long as it stands, the piece that a
    /// click picks is the one that a press after it was for.</summary>
    public static int Count { get; private set; }

    /// <summary>K2: whether a click has not come back yet, so that the selection is not the one that the solver means.</summary>
    public static bool Picking => _click is not null || Pending.Exists(p => p.HoverAt is null && !p.Retired);

    /// <summary>K2: where the host says that the selected piece and the followed ones are in the picture that is shown.</summary>
    public static Magic600.Chrome.PiecePlaces Places { get; } = new();

    /// <summary>K2: raised when a place came or went (<see cref="Places"/>).</summary>
    public static event Action? PlacesChanged;

    /// <summary>K2: the selected sticker where it is at <paramref name="revision"/>: as it was picked there, or as the host says
    /// since a turn. None while neither says it: a place of another revision is never given.</summary>
    public static Picked? NowAt(ulong revision) => Selection is not { } picked ? null
        : picked.Revision == revision && !picked.InPreview ? picked
        : Places.Of((int)picked.Piece) is { } place && place.Revision == revision
            ? picked with { Slot = (uint?)place.SlotOf((int)picked.Sticker), Lattice = place.Lattice, Revision = revision, InPreview = false } : null;

    /// <summary>The chosen sticker for the key that turns its cap (<see cref="Magic600.Chrome.TurnCap"/>). What was picked in a preview is where that
    /// picture had it for as long as one stands, and where the puzzle has it after that.</summary>
    public static Magic600.Chrome.ChosenCap? CapAt(ulong adopted)
    {
        if (Selection is not { } picked) return null;
        bool there = picked.InPreview && picked.Revision == adopted && ShellPreview.Pair is { Picks: not Magic600.Chrome.PairPicks.State };
        int? cell = there ? picked.Seen : NowAt(adopted)?.Cell;
        return new(picked.Piece, picked.Sticker, cell, there && cell is null);
    }

    /// <summary>How many clicks were made or came to nothing, and how many pieces were named.</summary>
    public static int Made => Count + Clicks;

    // The host says where a preview has the sticker. A turn alone is drawn over the puzzle as it stands, and the host does not know it: what it
    // carries is on its way, but for the stickers of the turned cell, which stay in it.
    private static int? SeenIn(HostLibrary.Pick pick, (int Cap, byte[] Pieces)? alone)
    {
        if (pick.Slot == HostLibrary.None) return null;
        int cell = (int)(pick.Slot / 433);
        return alone is { } turn && turn.Cap != cell && turn.Pieces[pick.Piece] != 0 ? null : cell;
    }

    private static (int Cap, byte[] Pieces)? Alone => ShellPreview.StateInViews ? ShellAdapters.Steps.Carried : null;

    // What a pick takes of the picture that stands now: the one that the answer is about.
    private static bool PiecesOnly => ShellPreview.Pair is { Picks: Magic600.Chrome.PairPicks.Piece };

    /// <summary>K2: once a step, asks the host for the places that the window lacks (<see cref="Magic600.Chrome.PiecePlaces.Follow"/>).</summary>
    public static void Follow(ulong adopted, bool busy, Func<ulong, int[], string?> ask)
    {
        var wanted = new List<int>(ShellCards.Followed);
        if (Selection is { } picked) wanted.Insert(0, (int)picked.Piece);
        // The pieces that a preview moves are marked, and have a sign where they are out of sight, while one question holds them all.
        if (ShellPreview.FewMovingAt(adopted) is { Length: > 0 } moving && wanted.Union(moving).Count() <= Magic600.Chrome.PiecePlaces.Most) wanted.AddRange(moving);
        if (Places.Follow(adopted, wanted, busy, ask)) PlacesChanged?.Invoke();
    }

    /// <summary>The hovered sticker, or none.</summary>
    public static Picked? Hover { get; private set; }

    /// <summary>Raised when the selection or the hover changes.</summary>
    public static event Action? Changed;

    /// <summary>ADR-D02 B17: raised when a click sets a different inspector selection.</summary>
    public static event Action? SelectionChanged;

    /// <summary>K2 P4-02: raised when a click picked nothing because the picture had changed before its answer came: the
    /// revision, or the views' places. It names the view that was clicked.</summary>
    public static event Action<ulong?>? ClickLost;

    /// <summary>Clicks asked, answered with a hit, answered with none, and dropped as stale (for the run's dump).</summary>
    public static (int Asked, int Hits, int Misses, int Stale) Counts => (_asked, _hits, _misses, _stale);

    private static readonly List<(ulong Ticket, (uint X, uint Y)? HoverAt, Func<Picked?, bool>? Take, ulong? View, bool Retired, bool PieceOnly, (int Cap, byte[] Pieces)? Alone)> Pending = new();
    private static (uint X, uint Y, Func<Picked?, bool>? Take, ulong? View)? _click;
    private static (uint X, uint Y)? _hover;
    private static DateTime _hoverAt = DateTime.MinValue;
    private static int _asked, _hits, _misses, _stale, _dropped;
    private static ulong? _askedTicket, _completedTicket;

    /// <summary>A click at a surface pixel: the next frame asks the ID pass there.</summary>
    public static void Click(uint x, uint y, ulong? view = null) => Ask((x, y, null, view));

    private static void Ask((uint X, uint Y, Func<Picked?, bool>? Take, ulong? View) click)
    {
        Count++;
        _click = click;
    }

    /// <summary>The pointer at a surface pixel, or off every view (null clears the hover).</summary>
    public static void Point((uint X, uint Y)? at)
    {
        if (at is null && Hover is not null)
        {
            Hover = null;
            _pickedHoverAt = null;
            Changed?.Invoke();
        }
        _hover = at;
    }

    /// <summary>K2 gap package 12: the solver named a piece, or a place (null). It is a click on its sticker, or on none, and the
    /// clicks before it pick nothing any more.</summary>
    public static void Choose(Picked? found)
    {
        DropClicks();
        Clicks++;
        if (Selection == found) return;
        Selection = found;
        SelectionChanged?.Invoke();
        Changed?.Invoke();
    }

    /// <summary>Clears the selection (a key or the chrome may ask for it).</summary>
    public static void Clear()
    {
        if (Selection is not null)
        {
            Selection = null;
            SelectionChanged?.Invoke();
            Changed?.Invoke();
        }
    }

    /// <summary>K2 P2: no click that was made so far picks any more, neither the one that waits for a frame nor those on their
    /// way: their picks are polled to their end, for the host keeps each until then. The selection and the hover stay. A
    /// switch of the solve asks for this, and a reset of the view may: its answers would be the earlier camera's.</summary>
    public static void DropClicks()
    {
        if (Picking) Count++;
        _click = null;
        for (var i = 0; i < Pending.Count; i++)
        {
            if (Pending[i].HoverAt is null)
            {
                Pending[i] = Pending[i] with { Take = null, Retired = true };
            }
        }
    }

    /// <summary>K2 P2: another solve is open. The selection and the hover were the earlier one's, and so are the clicks
    /// (<see cref="DropClicks"/>) and every pick on its way: none gives a selection, a hover or a grip any more.</summary>
    public static void Retire()
    {
        DropClicks();
        for (var i = 0; i < Pending.Count; i++)
        {
            Pending[i] = Pending[i] with { Take = null, Retired = true };
        }
        Places.Clear();
        Point(null);
        _pickedHoverAt = null;
        Clear();
    }

    /// <summary>
    /// Once per frame, after the frame was submitted: asks the waiting click (and a hover, when due and none is in
    /// flight) on the newest frame, then polls every live pick. Answers whether the selection or hover changed.
    /// </summary>
    public static bool Step(HostLibrary library, IntPtr host)
    {
        var changed = false;
        if (_click is { } click)
        {
            var code = library.PickRequest(host, click.X, click.Y, out var ticket);
            if (code == HostLibrary.Ok)
            {
                Pending.Add((ticket, null, click.Take, click.View, false, PiecesOnly, Alone));
                _askedTicket = ticket;
                _asked++;
            }
            // ADR-D02 B17: keep the click until a current frame's ID resources are ready.
            if (code != HostLibrary.Unavailable)
            {
                _click = null;
            }
        }
        var now = DateTime.UtcNow;
        if (_hover is { } hover && now - _hoverAt >= HoverEvery && !Pending.Exists(p => p.HoverAt != null && !p.Retired)
            && library.PickRequest(host, hover.X, hover.Y, out var hoverTicket) == HostLibrary.Ok)
        {
            Pending.Add((hoverTicket, hover, null, null, false, PiecesOnly, Alone));
            _hoverAt = now;
        }
        for (var i = Pending.Count - 1; i >= 0; i--)
        {
            var (t, hoverAt, take, clicked, retired, pieceOnly, alone) = Pending[i];
            bool isClick = hoverAt == null;
            if (library.PickPoll(host, t, out var pick) != HostLibrary.Ok)
            {
                Pending.RemoveAt(i);
                if (isClick && !retired)
                {
                    Count++;
                    ClickLost?.Invoke(clicked);
                }
                continue;
            }
            if (pick.State == HostLibrary.PickPending)
            {
                continue;
            }
            Pending.RemoveAt(i);
            if (retired)
            {
                continue;
            }
            if (pick.State == HostLibrary.PickStale)
            {
                if (isClick)
                {
                    _stale++;
                    Count++;
                    ClickLost?.Invoke(clicked);
                }
                continue;
            }
            // Checkpoint C3.9 (F2): a click's reply is taken only from the view the click resolved to (B18c,
            // ViewPanes.Takes): while the surface lags a layout change, a reply naming another view is dropped.
            if (isClick && clicked is { } view && !Magic600.Chrome.ViewPanes.Takes(Name(view), Name(pick.View)))
            {
                _dropped++;
                Count++;
                ClickLost?.Invoke(view);
                continue;
            }
            var picked = pick.Hit == 1
                ? new Picked(pick.Piece, pick.Sticker, pieceOnly || pick.Slot == HostLibrary.None ? null : pick.Slot, pick.Lattice == 1,
                    pick.View, pick.EngineRevision) { InPreview = pieceOnly, Seen = pieceOnly ? SeenIn(pick, alone) : null }
                : null;
            if (isClick)
            {
                _completedTicket = t;
                if (picked is null)
                {
                    _misses++;
                }
                else
                {
                    _hits++;
                }
                if (take?.Invoke(picked) != true)
                {
                    Clicks++;
                    Pressed = (Pressed.Count + 1, picked);
                    if (Selection != picked)
                    {
                        Selection = picked;
                        SelectionChanged?.Invoke();
                        changed = true;
                    }
                }
            }
            else if (hoverAt == _hover)
            {
                _pickedHoverAt = hoverAt;
                if (t != _askedBeforeMove) _viewMoved = false;
                if (Hover != picked)
                {
                    Hover = picked;
                    changed = true;
                }
            }
        }
        if (changed)
        {
            Changed?.Invoke();
        }
        return changed;
    }

    private static (uint X, uint Y)? _pickedHoverAt;

    /// <summary>The hover ID at the pointer's current pixel, once its pick has returned.</summary>
    public static Picked? HoverAtPointer => _pickedHoverAt == _hover ? Hover : null;

    /// <summary>ADR-D03 D18: the hover ID at <paramref name="at"/>, when the pointer rests on that pixel and its pick
    /// has returned. A press that no motion brought to its pixel (a script's, a pen's) reads no hover from another, and
    /// after <see cref="ViewMoved"/> none is read until a hover asked on a later frame returns.</summary>
    public static Picked? HoverAt((uint X, uint Y) at) => _hover == at && !_viewMoved ? HoverAtPointer : null;

    private static bool _viewMoved;
    private static ulong? _askedBeforeMove;

    /// <summary>ADR-D03 D18: the shell sent a view's camera, zoom or pan, so the hover pick in hand, and one still in
    /// flight, show the picture before it. <see cref="HoverAt"/> answers none until a later hover returns; the
    /// hover's outline and <see cref="HoverAtPointer"/> keep their 80 ms rule.</summary>
    public static void ViewMoved()
    {
        _viewMoved = true;
        _askedBeforeMove = null;
        foreach (var asked in Pending)
            if (asked.HoverAt != null) _askedBeforeMove = asked.Ticket;
    }

    /// <summary>A click whose confirmed hit can take the direct-twist route before selection.</summary>
    public static void GripClick(uint x, uint y, Func<Picked?, bool> take, ulong? view = null) => Ask((x, y, take, view));

    /// <summary>
    /// A D02 script's <c>click</c> step, <c>{"click": [fx, fy]}</c>: a left click at fractions fx, fy of the Global
    /// opening's width and height, through the shell's input. Answers the step's name for the run's dump.
    /// </summary>
    public static string ScriptClick(Rect2 opening, JsonElement click, bool local = false) => ScriptClick(opening, click, local, false);

    /// <summary>ADR-D03 C10: the same click, with Ctrl held through it where <paramref name="ctrl"/> is set (<c>"ctrl": true</c>).</summary>
    public static string ScriptClick(Rect2 opening, JsonElement click, bool local, bool ctrl)
    {
        var fx = click[0].GetSingle();
        var fy = click[1].GetSingle();
        var at = opening.Position + new Vector2(opening.Size.X * fx, opening.Size.Y * fy);
        Input.ParseInputEvent(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = true, Position = at, GlobalPosition = at, ButtonMask = MouseButtonMask.Left, CtrlPressed = ctrl });
        Input.ParseInputEvent(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = false, Position = at, GlobalPosition = at, CtrlPressed = ctrl });
        return "click " + fx.ToString(CultureInfo.InvariantCulture) + " " + fy.ToString(CultureInfo.InvariantCulture)
            + (local ? " in local" : "") + (ctrl ? " ctrl" : "");
    }

    // F2: the pane layout's name of a host view (ViewPanes' "Global" and "Local").
    private static string Name(ulong view) => view == HostLibrary.Local ? "Local" : view == HostLibrary.View ? "Global" : $"view {view}";

    /// <summary>Writes the pick context into a D02 run's screen dump (the d02_run.py pick check reads it).</summary>
    public static void Dump(Utf8JsonWriter json)
    {
        json.WriteStartObject("pick");
        Write(json, "selection", Selection);
        Write(json, "hover", Hover);
        json.WriteNumber("clicked", Count);
        json.WriteNumber("asked", _asked);
        json.WriteNumber("hits", _hits);
        json.WriteNumber("misses", _misses);
        json.WriteNumber("stale", _stale);
        json.WriteNumber("dropped", _dropped);
        if (_askedTicket is ulong asked) json.WriteNumber("asked_ticket", asked);
        if (_completedTicket is ulong completed) json.WriteNumber("completed_ticket", completed);
        json.WriteEndObject();
    }

    private static void Write(Utf8JsonWriter json, string name, Picked? picked)
    {
        if (picked is null)
        {
            json.WriteNull(name);
            return;
        }
        json.WriteStartObject(name);
        json.WriteNumber("piece", picked.Piece);
        json.WriteNumber("sticker", picked.Sticker);
        if (picked.Slot is uint slot)
        {
            json.WriteNumber("slot", slot);
        }
        else
        {
            json.WriteNull("slot");
        }
        json.WriteBoolean("lattice", picked.Lattice);
        json.WriteNumber("view", picked.View);
        json.WriteNumber("revision", picked.Revision);
        json.WriteEndObject();
    }
}
