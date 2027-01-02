using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// Typed jumble.twist.menu row parsing, validation, argument building, and refusal reporting.
public static class JumbleTurnRow
{
    public const string Row = "jumble.twist.menu";
    public const int MinItem = 1, MaxItem = 59;
    public const string NeedsJumble = "Jumble is off.";
    public const string NeedsCap = "no cap is named; name a cap or write a cell such as C58 17";
    public const string BadCell = "cell must be C1 to C600";
    public const string BadItem = "turn item must be 1 to 59";
    public const string Usage = "expected a turn item (1 to 59), or a cell and item (such as C58 17)";

    public static bool Handles(string row) => row == Row;

    // Parses "C58:17", "C58 17", or "17" (using namedCap). Cells are C1..C600 (cap + 1); items are 1..59.
    public static (int Cap, int Item, string? Why) Parse(string? argument, int? namedCap)
    {
        if (string.IsNullOrWhiteSpace(argument)) return (0, 0, Usage);
        string[] parts = argument.Trim().Split(new[] { ':', ' ', '\t' }, StringSplitOptions.RemoveEmptyEntries);
        if (parts.Length == 1)
        {
            if (!TryItem(parts[0], out int item)) return (0, 0, BadItem);
            return namedCap is int cap ? (cap, item, null) : (0, 0, NeedsCap);
        }
        if (parts.Length == 2)
        {
            var (parsedCap, capError) = CapNaming.Parse(parts[0]);
            if (parsedCap is not int cap) return (0, 0, capError ?? BadCell);
            if (!TryItem(parts[1], out int item)) return (0, 0, BadItem);
            return (cap, item, null);
        }
        return (0, 0, Usage);
    }

    public static string? Why(string? argument, SolveMoment? moment, int? namedCap, bool waiting)
    {
        if (moment == null) return SessionRows.NoSession;
        if (moment.Mode != SolveCrossing.JumbleOn) return NeedsJumble;
        if (waiting) return SolveCrossing.Busy;
        if (argument == null) return null;
        return Parse(argument, namedCap).Why;
    }

    public static string? CanCommit(SolveMoment? moment, int cap, int item, bool waiting) =>
        moment == null ? SessionRows.NoSession
        : moment.Mode != SolveCrossing.JumbleOn ? NeedsJumble
        : waiting ? SolveCrossing.Busy
        : cap < 0 || cap >= CapLayout.Caps ? BadCell
        : item < MinItem || item > MaxItem ? BadItem
        : null;

    public static string Args(int cap, int item, string revisionJson) =>
        $"{{\"cap\":{cap.ToString(CultureInfo.InvariantCulture)},\"letter\":{item.ToString(CultureInfo.InvariantCulture)},\"revision\":{revisionJson}}}";

    // Ensures no row answer is ever dropped without words when the feed did not already speak.
    public static string? AnswerNotice(SentCall sent, bool feedSpoke)
    {
        if (sent.Receipt is { Outcome: CommandOutcome.Committed }) return null;
        if (feedSpoke && sent.Receipt != null) return null;
        if (sent.State == SentState.Running) return "Turn is running.";
        if (sent.Receipt is { } receipt)
            return RowWords.Plain(receipt.Message) ?? (receipt.Outcome == CommandOutcome.Unknown ? SessionFeed.OutcomeUnknown : "Refused.");
        return RowWords.Plain(SolveHistory.NotRun(sent)) ?? SessionFeed.OutcomeUnknown;
    }

    private static bool TryItem(string text, out int item) =>
        int.TryParse(text, NumberStyles.None, CultureInfo.InvariantCulture, out item) && item is >= MinItem and <= MaxItem;
}

// PlainTurn: the seat key was let go alone, and the solver's own keyboard has a turn on it.
public enum SeatAct { Pass, Consume, Commit, PlainRelease, PlainTurn, Refuse }

// Words: of a refused press, what is said in place of the turn.
public readonly record struct SeatResult(SeatAct Act, int Item = 0, string? Chord = null, string? PlainKey = null, string? Words = null);

// Held seat keys (Z, X, C, S) in a live Jumble solve: holding a seat key and pressing one of its retained
// second keys commits that item once; releasing the seat key without a second key preserves its plain press.
// K2 (run 1, A-13): a key that types is the held seat's, whatever it is. One that makes no turn is refused with the reason and
// goes on to no other command: X+J was J, a turn of the grip's cap.
public sealed class LiveSeatHold
{
    public const string NoCap = "No cap is named: name one first, then a seat key turns it.", Record = "Close the solve's record first, then a seat key turns.",
        Preview = "A preview waits: commit or cancel it first, then a seat key turns.";
    private readonly HashSet<string> downSecond = new(StringComparer.Ordinal);
    private string? cancelledKey;
    private bool used;

    public SeatEntry? Held { get; private set; }
    public bool Active => Held != null;
    // ADR-D02.42: the held seat's keys with the orders of their turns. The seat key's own turn has no key in a live solve: alone
    // it runs its plain row.
    public string? Words => Held is not { } held ? null
        : held.Label + " (" + held.Key + " held) · second key and the order of its turn: " + string.Join(" · ", held.Twists.Where(t => t.With != null)
            .Select(t => Legend(t.With!) + " " + t.Order.ToString(CultureInfo.InvariantCulture)));

    // A seat key that was let go alone and has no row of its own.
    public static string Alone(SeatKeys seats, string key) => $"{key} is a seat key: hold it and press a second key, {Seconds(seats)}";
    // Whether a seat key that comes up alone runs its row. Never one that locks a place or puts it into a block: who held the key for a
    // turn and thought better of it asked for neither. With Jumble off the key is no seat's, and then it is the row's.
    public static bool RunsAlone(string? row) => row != null && !row.StartsWith("protection.", StringComparison.Ordinal) && !row.StartsWith("block.", StringComparison.Ordinal);
    private static string Seconds(SeatKeys seats) => string.Join(" ", seats.Retained.Select(r => Legend(r.Key)));
    private static string Legend(string key) => KeyMapModel.Rows.SelectMany(row => row).FirstOrDefault(k => k.Key == key).Legend ?? key;

    // Maps W3C physical key codes (KeyChord.Code) to keymap.json's seat/retained key names.
    public static string? NormalizeKey(string? code, string? keyName)
    {
        if (code != null)
        {
            if (code.Length == 4 && code.StartsWith("Key", StringComparison.Ordinal)) return code.Substring(3);
            return code switch
            {
                "Quote" => "Apostrophe",
                "Backquote" => "QuoteLeft",
                "Semicolon" or "Comma" or "Period" or "Slash" or "BracketLeft" or "BracketRight" or "Minus" or "Equal" => code,
                _ => null,
            };
        }
        return keyName;
    }

    // The keys that a held seat answers: the letters and the signs. Any other key ends the hold and does what it does.
    private static bool Types(string? key) => key is { Length: 1 } or "Apostrophe" or "QuoteLeft" or "Semicolon" or "Comma" or "Period" or "Slash"
        or "BracketLeft" or "BracketRight" or "Minus" or "Equal";

    // here: the seat keys are the seats' now (the jumbled puzzle, the keyboard in a view). why: what keeps every seat from turning;
    // the hold goes on, so that its second key is answered with it. modified: Ctrl, Alt or Meta is down. bound: the window's key map
    // has a row for the key. turns: the session turns by the key alone.
    public SeatResult Key(SeatKeys? seats, string? key, bool pressed, bool echo, bool modified, bool here, string? why = null, bool shift = false, bool bound = false, bool turns = false)
    {
        // A second key is spent until it comes up. One that goes down anew came up where nobody here saw it (a field had the keys).
        if (key != null && downSecond.Contains(key))
        {
            if (!pressed || !echo) downSecond.Remove(key);
            if (!pressed || echo) return new(SeatAct.Consume);
        }
        if (!pressed && key != null && cancelledKey == key)
        {
            cancelledKey = null;
            return new(SeatAct.Consume);
        }
        if (Held is { } held)
        {
            if (key == held.Key)
            {
                if (pressed) return new(SeatAct.Consume);
                bool wasUsed = used;
                (Held, used) = (null, false);
                return wasUsed ? new(SeatAct.Consume) : new(turns ? SeatAct.PlainTurn : SeatAct.PlainRelease, PlainKey: held.Key);
            }
            if (!pressed) return new(SeatAct.Pass);
            if (modified || seats == null || !here || !Types(key)) { Cancel(); return new(SeatAct.Pass); }
            if (echo) return new(SeatAct.Consume);
            used = true;
            if (seats.OfKey(key!) != null) { Cancel(); return Refuse(key!, $"{held.Key} and {key} are both seat keys: hold only one."); }
            if (held.Twists.FirstOrDefault(t => t.With == key) is not { } twist)
                return Refuse(key!, $"{held.Key}+{Legend(key!)} is no turn. {held.Label}'s second keys: {Seconds(seats)}");
            if (shift) return Refuse(key!, $"Press {held.Key}+{Legend(key!)} without Shift.");
            if (why != null) return Refuse(key!, why);
            downSecond.Add(key!);
            return new(SeatAct.Commit, twist.Item, held.Key + "+" + key);
        }
        if (!pressed || modified || shift || !here || seats == null || key == null) return new(SeatAct.Pass);
        if (seats.OfKey(key) is { } seat)
        {
            if (echo) return new(SeatAct.Consume);
            (Held, used, cancelledKey) = (seat, false, null);
            return new(SeatAct.Consume);
        }
        if (echo || bound || turns || seats.Retained.All(r => r.Key != key)) return new(SeatAct.Pass);
        // A second key without its seat: the hold ended under it, or there was none.
        if (cancelledKey is { } ended)
        {
            cancelledKey = null;
            return Refuse(key, $"The hold of {ended} has ended: press {ended} again, then {Legend(key)}.");
        }
        // The session has a row for these two, and its receipt says what became of it.
        if (key is "Minus" or "Equal") return new(SeatAct.Pass);
        return Refuse(key, $"{Legend(key)} turns only while a seat key is held: {string.Join(", ", seats.Held.Select(h => h.Key))}.");
    }

    // The key is spent: neither its repeats nor its release say or do anything.
    private SeatResult Refuse(string key, string words)
    {
        downSecond.Add(key);
        return new(SeatAct.Refuse, Words: words);
    }

    // Ends a hold when workspace, solve, mode, or named cap changes; the seat key's eventual release runs nothing.
    public void Cancel()
    {
        if (Held is { } held) cancelledKey = held.Key;
        (Held, used) = (null, false);
    }

    // Ends everything on window focus loss (hardware key releases may never arrive).
    public void Reset()
    {
        (Held, used, cancelledKey) = (null, false, null);
        downSecond.Clear();
    }
}

// What the window stands in while a key of Local's cut slice goes down or up. Here: the keyboard is in a view. Local: Local is the view
// that was chosen. Bar: why the cap has no preview. Shown: Local's line names the clear turn. Record: the record's window stands.
// Preview: a word's preview waits. Button: a button in the view has the focus, which Enter presses where no turn is clear.
public readonly record struct SliceNow(bool Here = false, bool Local = false, bool Hidden = false, bool Jumble = true, bool Named = true, bool Shown = false, bool Record = false,
    bool Preview = false, bool Button = false, bool Raw = false, int? Cap = null, ulong Revision = 0, string? Bar = null);

public enum SliceAct { Pass, Quiet, Say, ItemUp, ItemDown, Split, Join, Hold, LetGo, Commit }

public readonly record struct SliceKey(SliceAct Act, string? Words = null);

// The keys of Local's cut slice (ADR-D02.17): what one does now, by its code in KeyChord. K2 (run 1, A-12): Enter ran nothing and said
// nothing while no turn was ready, so the solver took the turn for made. Each press that Local takes and that does nothing has one
// sentence here, and a repeat has none.
public static class SliceKeys
{
    public const string RawView = "The raw view previews no turn: press Home to leave it.", Hidden = "Local is hidden, so no turn is previewed there.",
        NoCap = "Local draws no cap yet, so there is no turn to preview.", JumbleOff = "Jumble is off, so Local previews no turn.",
        LetGoFirst = "Let go of " + CutSlice.PreviewKey + " first.", LetGoToCheck = LetGoFirst + " Its turn is checked then.",
        NotNamed = "No cap is named, so no turn is ready: name Local's cap first.", RecordStands = "Close the solve's record first, then press Enter.",
        PreviewWaits = "A preview waits: commit or cancel it first.",
        ItemZero = "Menu item 0 turns nothing: press Shift+↑ for another.",
        Gone = "The cap or the state has changed, so nothing was checked: hold " + CutSlice.PreviewKey + " again.",
        Moved = "The cap or the state has changed since the check: hold " + CutSlice.PreviewKey + " again.";

    public static SliceKey Of(CutSlice slice, SliceNow now, string? code, bool pressed, bool echo, bool shift, bool other)
    {
        bool up = code == "ArrowUp", down = code == "ArrowDown", split = code == CutSlice.SplitKey;
        string? closed = Closed(now), stop = closed ?? (now.Jumble ? null : JumbleOff);
        SliceKey Say(string words) => echo ? new(SliceAct.Quiet) : new(SliceAct.Say, words);
        if (shift && !other && (up || down))
        {
            if (!pressed) return new(down && (slice.Previewing ?? slice.Barred) != null ? SliceAct.LetGo : SliceAct.Quiet);
            if (stop != null) return Say(stop);
            if (slice.Previewing != null) return Say(LetGoFirst);
            return new(up ? SliceAct.ItemUp : SliceAct.ItemDown);
        }
        if (code == "Enter" && !shift && !other)
        {
            if (!pressed || !now.Here || !now.Local && !Busy(slice, now)) return new(SliceAct.Pass);
            if (echo) return new(SliceAct.Quiet);
            return Enter(slice, now, stop) is not { } why ? new(SliceAct.Commit) : now.Button ? new(SliceAct.Pass) : Say(why);
        }
        if (!split && !down || pressed && (shift || other)) return new(SliceAct.Pass);
        if (!pressed) return new(split ? SliceAct.Join : SliceAct.LetGo);
        if (echo) return new(SliceAct.Quiet);
        if (split) return closed != null ? Say(closed) : new(SliceAct.Split);
        return stop != null ? Say(stop) : new(SliceAct.Hold);
    }

    // ADR round, P1: whether Enter in a view is Local's and not the row of steps'. A turn that is on its way in Local, clear or refused, has
    // it; and where the row has nothing to make (row) and no preview waits, Local says what its next turn needs.
    public static bool HasEnter(CutSlice slice, SliceNow now, bool row) => now.Jumble && now.Here && (Busy(slice, now) || now.Local && !row && !now.Preview);

    private static string? Closed(SliceNow now) => now.Raw ? RawView : now.Hidden ? Hidden : now.Cap == null ? NoCap : null;

    // Whether a turn is previewed, checked, clear or refused: Enter asks about it then, whichever view was chosen.
    private static bool Busy(CutSlice slice, SliceNow now) =>
        (slice.InAir ?? slice.Barred) != null || slice.Ready != null || slice.Told(now.Cap, now.Revision) != null;

    // Why Enter makes no turn, or null where the turn that Local's line names is clear for this cap and this state.
    private static string? Enter(CutSlice slice, SliceNow now, string? stop)
    {
        if (stop != null) return stop;
        if ((slice.Previewing ?? slice.Barred) != null) return LetGoToCheck;
        if (slice.Checking is { } turn) return StillChecked(turn.Twist);
        if (slice.Ready is { } ready && ready.Cap == now.Cap && ready.Revision == now.Revision)
            return now.Record ? RecordStands : now.Shown ? null : $"{PinnedMenu.Turn(ready.Cap, ready.Item)} is clear now: press Enter again.";
        if (slice.Told(now.Cap, now.Revision) is { } told) return told;
        if (now.Preview) return PreviewWaits;
        if (!now.Named) return NotNamed;
        if (now.Bar != null) return $"Cap {CapNaming.Cell(now.Cap!.Value)}: {now.Bar}";
        return slice.Item == 0 ? ItemZero : $"No turn is ready: hold {CutSlice.PreviewKey} to see {PinnedMenu.Turn(now.Cap!.Value, slice.Item)}, and let go to have it checked.";
    }

    private static string StillChecked(NamedTwist twist) => $"{PinnedMenu.Turn(twist.Cap, twist.Item)} is still being checked: press Enter once Local's line says that it is clear.";

    // Once the preview key is down: why nothing is previewed. A blocked cap has its answer when the key comes up.
    public static string? Held(CutSlice slice, int cap) => slice.Previewing is { } turn ? (turn.Item == 0 ? ItemZero : null)
        : slice.Barred != null || slice.Refusal is not { Length: > 0 } why ? null : char.IsLower(why[0]) ? $"Cap {CapNaming.Cell(cap)}: {why}" : why;

    // Once the turn that was let go is judged: the check that ended without a verdict although nothing moved.
    public static string? Ended(CutSlice slice, LetGo? turn, int? cap, ulong revision) =>
        turn is { Twist: { Item: > 0 } twist } && twist.Cap == cap && turn.Revision == revision && slice.Ready == null && slice.Told(cap, revision) == null
            ? $"{PinnedMenu.Turn(twist.Cap, twist.Item)} was not checked: hold {CutSlice.PreviewKey} again." : null;
}
