using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// What is known of one place of the dial. Unknown: its check failed, or none was made.
public enum DialState { Rest, Unknown, Checking, Undecided, Possible, Blocked }
public enum BlockerKind { Cap, Piece }
public sealed record DialBlocker(BlockerKind Kind, int Id, string Label);

// One of the 60 places round the named cap (ADR-D02.6): its fixed place on the dial, the menu's item that stands there, its group
// (0 to 4, or -1 in a menu whose groups have no names), and the cycles and the angle that give its mark a shape, where the menu is
// known. Pieces: what lies across the cut, at a blocked place whose check named it.
public sealed record DialPlace(int At, int Item, int Group, string? GroupName, string? Cycles, int? Angle, DialState State, IReadOnlyList<int> Pieces)
{
    public string Word => State switch
    {
        DialState.Rest => "rest", DialState.Checking => "checking", DialState.Undecided => "undecided", DialState.Possible => "possible", DialState.Blocked => "blocked", _ => "not known",
    };
}

// The 60 twists of the named cap round a dial (ADR-D02.6). A place never moves: not by the state, not by a check, not by another cap.
// Taking a twist gives a loose step and nothing else. It does not wait for a check, and nothing is taken without the solver's press.
// No place is marked above another one, and the dial names no cap.
public sealed class TwistDial
{
    public const int Count = CutSlice.MenuItems, GroupSize = 12;
    public const string NoCap = "Name a cap first.", NoPlace = "Choose a twist first.", Resting = "Rest turns nothing.", Keeps = "Keeps the lattice";

    private readonly (int Item, int Group, string? Name)[] order;
    private readonly int[] placeOf = new int[Count];
    private readonly SeatKeys? seats;
    private readonly string menu, pin;
    private readonly SliceAnswer?[] answers = new SliceAnswer?[Count];
    private bool capBlocked;
    private IReadOnlyList<int> capPieces = Array.Empty<int>();
    private string? lastOpening;

    public JumbleHead? At { get; private set; }
    public int? Cap { get; private set; }
    public ulong? Locks { get; private set; }
    public int? Chosen { get; private set; }
    // The number that is being typed; it goes with the next move of another kind.
    public string Typed { get; private set; } = "";
    public event Action? Changed;

    // For the menu that the seats belong to: the 12 twists that keep the lattice, then the four seats, each in the menu's order. Any
    // other menu keeps its order 0 to 59, and its groups have no names.
    public TwistDial(SeatKeys? keys, string menu = PinnedMenu.Identity, string pin = PinnedMenu.Pin)
    {
        (this.menu, this.pin) = (menu, pin);
        seats = keys?.MenuIdentity == menu ? keys : null;
        order = seats == null
            ? Enumerable.Range(0, Count).Select(item => (item, -1, (string?)null)).ToArray()
            : seats.Retained.Select(r => r.Item).Append(RepairRow.Identity).Order().Select(item => (item, 0, (string?)Keeps))
                .Concat(seats.Held.SelectMany(seat => seat.Twists.Select(t => t.Item).Order().Select(item => (item, seat.Seat, (string?)seat.Label)))).ToArray();
        if (!order.Select(o => o.Item).Order().SequenceEqual(Enumerable.Range(0, Count))) throw new FormatException("the dial needs each of the menu's 60 items once");
        for (int at = 0; at < Count; at++) placeOf[order[at].Item] = at;
    }

    public IReadOnlyList<DialPlace> Places => Enumerable.Range(0, Count).Select(Place).ToArray();
    public DialPlace? Choice => Chosen is int at ? Place(at) : null;
    public int PlaceOf(int item) => placeOf[item];

    public DialPlace Place(int at)
    {
        (int item, int group, string? name) = order[at];
        (string Cycles, int Angle)? form = menu == PinnedMenu.Identity && pin == PinnedMenu.Pin ? PinnedMenu.Item(item) : null;
        (DialState state, IReadOnlyList<int> pieces) = StateOf(item);
        return new(at, item, group, name, form?.Cycles, form?.Angle, state, pieces);
    }

    private (DialState, IReadOnlyList<int>) StateOf(int item)
    {
        IReadOnlyList<int> none = Array.Empty<int>();
        if (item == RepairRow.Identity) return (DialState.Rest, none);
        return answers[item] switch
        {
            { State: SliceState.Checked, Allowed: true } => (DialState.Possible, none),
            { State: SliceState.Checked } no => (DialState.Blocked, no.Crossing is { Count: > 0 } by ? by : capPieces),
            _ when capBlocked => (DialState.Blocked, capPieces),
            { State: SliceState.Undecided } => (DialState.Undecided, none),
            { State: SliceState.Pending } => (DialState.Checking, none),
            _ => (DialState.Unknown, none),
        };
    }

    // The named cap, the state on the screen and the number of the solve's locks. Any other one takes every check away. Within the same
    // solve the chosen place stays across commits; switching to another solve or leaving Jumble clears both the chosen place and typed digits (P8.3).
    public void Stand(int? named, JumbleHead? at, ulong? locks)
    {
        if ((Cap, At, Locks) == (named, at, locks)) return;
        bool switched = (At != null && at?.Opening != At.Opening) || (at != null && lastOpening != null && at.Opening != lastOpening);
        if (Cap != named || switched) Typed = "";
        if (switched) Chosen = null;
        if (at != null) lastOpening = at.Opening;
        (Cap, At, Locks, capBlocked, capPieces) = (named, at, locks, false, Array.Empty<int>());
        Array.Clear(answers);
        Safe.Raise(Changed);
    }

    // Wraps the window's own way of checking one twist, for TwistStretch.Step and for a turn that was let go: each answer goes to its
    // place in the same call. So an answer cannot stand at another cap or another state.
    public Func<int, int, SliceAnswer> Watching(Func<int, int, SliceAnswer> ask) => (cap, item) =>
    {
        (int? Cap, JumbleHead? At, ulong? Locks) asked = (Cap, At, Locks);
        SliceAnswer answer = ask(cap, item);
        if (asked.Cap == cap && asked == (Cap, At, Locks) && Set(item, answer)) Safe.Raise(Changed);
        return answer;
    };

    // The checks of a seat, where the page of the named cap has them for this cap and this state.
    public void Read(CapFactsModel facts)
    {
        if (At == null || facts.At != At || facts.Named != Cap || facts.Page is not { Kind: CapFactKind.Seat } page) return;
        bool news = false;
        foreach ((int item, SliceAnswer check) in page.Checks) news |= Set(item, check);
        if (news) Safe.Raise(Changed);
    }

    // The class of the named cap at a state, with the pieces across its cut as far as they are known. A blocked cap bars its 59 twists.
    // Any other class says nothing about one twist: "possible" comes only from that twist's own check.
    public void Read(int cap, JumbleHead at, CapClass named, IReadOnlyList<int>? pieces = null)
    {
        if (Cap != cap || At != at) return;
        (bool Blocked, IReadOnlyList<int> Pieces) next = named == CapClass.Blocked ? (true, pieces ?? Array.Empty<int>()) : (false, Array.Empty<int>());
        if (capBlocked == next.Blocked && capPieces.SequenceEqual(next.Pieces)) return;
        (capBlocked, capPieces) = next;
        Safe.Raise(Changed);
    }

    // An exact answer stands. A second question about the same twist can only name the pieces that the first one did not name, and
    // one that is on its way, fails or stops at its limit takes nothing away.
    private bool Set(int item, SliceAnswer answer)
    {
        if (item is <= RepairRow.Identity or >= Count || answer.State == SliceState.Gone || answers[item] == answer) return false;
        if (answers[item] is { State: SliceState.Checked } had && !(answer.State == SliceState.Checked && !had.Allowed && !answer.Allowed && had.Crossing is not { Count: > 0 })) return false;
        if (answers[item]?.State == SliceState.Undecided && answer.State != SliceState.Checked) return false;
        answers[item] = answer;
        return true;
    }

    // The dial begins at the top and goes round clockwise, one place every 6 degrees.
    public static double Turned(int at) => at * Math.Tau / Count;

    // The place under a point, from the dial's middle (x to the right, y down); none in the middle itself.
    public static int? Under(double x, double y)
    {
        if (!double.IsFinite(x) || !double.IsFinite(y) || (x, y) == (0, 0)) return null;
        double turned = Math.Atan2(x, -y);
        return (int)Math.Round((turned < 0 ? turned + Math.Tau : turned) / (Math.Tau / Count), MidpointRounding.AwayFromZero) % Count;
    }

    public void Choose(int at, UserEvent asked)
    {
        bool typed = Typed.Length > 0;
        Typed = "";
        Go(at, asked, typed);
    }

    // An arrow: 1 is the next place, 12 the same place of the next group.
    public void Move(int by, UserEvent asked) => Choose(Chosen is int at ? (((at + by) % Count) + Count) % Count : by > 0 ? 0 : Count - 1, asked);

    // A digit of an item's number, 1 to 59. A digit that no longer fits begins the next number.
    public void Digit(int digit, UserEvent asked)
    {
        if (digit is < 0 or > 9) return;
        string next = Typed + digit.ToString(CultureInfo.InvariantCulture);
        if (next.Length > 2 || int.Parse(next, CultureInfo.InvariantCulture) >= Count) next = digit.ToString(CultureInfo.InvariantCulture);
        if (next == "0") return;
        Typed = next;
        Go(placeOf[int.Parse(next, CultureInfo.InvariantCulture)], asked, true);
    }

    private void Go(int at, UserEvent asked, bool always = false)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (at is < 0 or >= Count) throw new ArgumentOutOfRangeException(nameof(at), "places are 0 to 59");
        if (Chosen == at && !always) return;
        Chosen = at; Safe.Raise(Changed);
    }

    // Whether a key is a seat's: held, it gives a second key its twist.
    public bool IsSeat(string key) => seats?.OfKey(key) != null;

    // The seat key of one of the four held-seat groups (1 to 4), or null.
    public string? SeatKeyOf(int group) => seats != null && group is >= 1 and <= SeatKeys.Seats ? seats.Seat(group).Key : null;

    // The key chord legend for a place (retained key, or seat+second key), or null where none is bound.
    public string? KeyOf(DialPlace place)
    {
        if (seats == null || place.Item == RepairRow.Identity) return null;
        if (place.Group == 0) return seats.Retained.FirstOrDefault(r => r.Item == place.Item) is { Key: { Length: > 0 } k } ? KeyLegend(k) : null;
        if (place.Group is >= 1 and <= SeatKeys.Seats && seats.Seat(place.Group) is { } seat
            && seat.Twists.FirstOrDefault(t => t.Item == place.Item) is { With: { Length: > 0 } second })
            return seat.Key + "+" + KeyLegend(second);
        return null;
    }

    private static string KeyLegend(string key) => KeyMapModel.Rows.SelectMany(row => row).FirstOrDefault(k => k.Key == key).Legend ?? key;

    // The caps and pieces that block this place, each a target for "Look" in Local (P8.14); empty for non-blocked places.
    public IReadOnlyList<DialBlocker> Blockers(DialPlace place)
    {
        if (place.State != DialState.Blocked || Cap is not int cap) return Array.Empty<DialBlocker>();
        var list = new List<DialBlocker> { new(BlockerKind.Cap, cap, "Cap " + CapNaming.Cell(cap)) };
        if (answers[place.Item]?.Check?.TwistedCap is int twisted && twisted >= 0 && twisted < CapLayout.Caps && twisted != cap)
            list.Add(new(BlockerKind.Cap, twisted, "Cap " + CapNaming.Cell(twisted)));
        foreach (int piece in place.Pieces.Take(ExitRefusal.Listed))
            list.Add(new(BlockerKind.Piece, piece, PlaceNames.Listed(piece)));
        return list;
    }

    // The item of a twist key, with a seat's key held or none; null where the key is no twist.
    public int? ItemOf(string? held, string key) => seats == null ? null
        : held == null ? seats.Retained.FirstOrDefault(r => r.Key == key)?.Item : seats.OfKey(held)?.Twists.FirstOrDefault(t => t.With == key)?.Item;

    // Enter: the chosen twist goes to the row of steps as a loose step. The same again gives the same turn again, and it is the row that
    // takes this as "yes". Null when the row took it, else the sentence that says why not. The checks are of the state on the screen, and
    // the engine judges a row turn by turn: a kept step can open what is blocked here. So a blocked place says what blocks it only while no
    // step is kept; after one, the turn goes to the row, and its picture decides.
    public string? Take(UserEvent asked, IStepsHost steps)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (Typed.Length > 0) { Typed = ""; Safe.Raise(Changed); }
        if (At == null) return LiveJumble.Off + ".";
        if (Cap is not int cap) return NoCap;
        if (Choice is not { } place) return NoPlace;
        if (place.State == DialState.Rest) return Resting;
        if (place.State == DialState.Blocked && steps.Row.Steps.Count == 0) return Blocks(place);
        return steps.Put(StepTurns.Of(cap, place.Item, Name(place)), asked);
    }

    // A press on a place, and a twist key: the place is chosen and taken.
    public string? Press(int at, UserEvent asked, IStepsHost steps) { Choose(at, asked); return Take(asked, steps); }

    public string? Key(string? held, string key, UserEvent asked, IStepsHost steps) => ItemOf(held, key) is int item ? Press(placeOf[item], asked, steps) : null;

    // The twist's name at the named cap, as the whole window writes one.
    public string Name(DialPlace place) => place.Item == RepairRow.Identity ? "rest" : Cap is int cap ? PinnedMenu.Turn(cap, place.Item, menu, pin) : place.Cycles ?? "item " + place.Item.ToString(CultureInfo.InvariantCulture);

    // What blocks a place, or null at every other place.
    public string? Blocks(DialPlace place) => place.State != DialState.Blocked || Cap is not int cap ? null : place.Pieces.Count switch
    {
        0 => $"Blocked: a piece lies across the cut of cap {CapNaming.Cell(cap)}.",
        1 => $"Blocked: 1 piece lies across the cut of cap {CapNaming.Cell(cap)}: {PlaceNames.Listed(place.Pieces[0])}.",
        var n => $"Blocked: {LiveJumble.N(n)} pieces lie across the cut of cap {CapNaming.Cell(cap)}: {string.Join(" ", place.Pieces.Take(ExitRefusal.Listed).Select(PlaceNames.Listed))}{(n > ExitRefusal.Listed ? $" and {LiveJumble.N(n - ExitRefusal.Listed)} more" : "")}.",
    };

    // The place for a reader of the screen and for its tip.
    public string Words(DialPlace place) => $"{place.Item.ToString(CultureInfo.InvariantCulture)} · {Name(place)}" + (place.State == DialState.Rest ? "" : " · " + place.Word);

    // The checks are of the state on the screen. A turn after kept steps begins at another one, so what the dial says names its state then.
    public static string? Speaks(StepsRow row) => row.Steps.Count switch { 0 => null, 1 => "Before your kept step", var n => $"Before your {n.ToString(CultureInfo.InvariantCulture)} kept steps" };
    public string Words(DialPlace place, StepsRow row) => Words(place) + (Speaks(row) is { } of && place.State is not (DialState.Rest or DialState.Unknown) ? " " + char.ToLowerInvariant(of[0]) + of[1..] : "");
    // The state's own word with the same addition, for the middle of the dial.
    public static string Says(DialPlace place, StepsRow row) => place.State == DialState.Rest ? Resting : place.Word + (Speaks(row) is { } of && place.State != DialState.Unknown ? " " + char.ToLowerInvariant(of[0]) + of[1..] : "");

    // The place of the loose step that lies in the row, where it is a twist of the named cap.
    public int? Loose(StepsRow row) => StepTurns.Read(row.Loose?.Word, true) is var (cap, item) && cap == Cap ? placeOf[item] : null;

    // Every how many places a number has room on a ring, so that no two numbers touch: 1 where all 60 have it.
    public static int Every(double radius, double wide)
    {
        foreach (int step in new[] { 1, 2, 3, 4, 6 }) if (2 * radius * Math.Sin(Math.PI * step / Count) >= wide) return step;
        return GroupSize;
    }

    // One letter of a word as the host's preview and its question `after` take it (renderer/bridge/host/tests/jumble_observe.rs,
    // letters_json): the turn of the session's own menu by its item.
    internal static void WriteLetter(Utf8JsonWriter to, int cap, int item, string menu = PinnedMenu.Identity, string pin = PinnedMenu.Pin)
    {
        to.WriteStartObject();
        to.WriteNumber("cap", cap);
        to.WriteStartObject("letter");
        to.WriteString("request", FormattableString.Invariant($"LX9B1|M|{menu}|{pin}|{item}\n"));
        to.WriteStartObject("operation"); to.WriteString("kind", "menu_direct"); to.WriteEndObject();
        to.WriteStartObject("menu"); to.WriteString("set", menu); to.WriteString("order", pin); to.WriteEndObject();
        to.WriteEndObject();
        to.WriteEndObject();
    }
}
