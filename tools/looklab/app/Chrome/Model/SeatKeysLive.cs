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

public enum SeatAct { Pass, Consume, Commit, PlainRelease }

public readonly record struct SeatResult(SeatAct Act, int Item = 0, string? Chord = null, string? PlainKey = null);

// Held seat keys (Z, X, C, S) in a live Jumble solve: holding a seat key and pressing one of its retained
// second keys commits that item once; releasing the seat key without a second key preserves its plain press.
public sealed class LiveSeatHold
{
    private readonly HashSet<string> downSecond = new(StringComparer.Ordinal);
    private string? cancelledKey;
    private bool used;

    public SeatEntry? Held { get; private set; }
    public bool Active => Held != null;
    // ADR-D02.42: the held seat's keys with the orders of their turns. The seat key's own turn has no key in a live solve: alone
    // it runs its plain row.
    public string? Words => Held is not { } held ? null
        : held.Label + " (" + held.Key + " held) · second key and the order of its turn: " + string.Join(" · ", held.Twists.Where(t => t.With != null)
            .Select(t => KeyMapModel.Rows.SelectMany(row => row).First(k => k.Key == t.With).Legend + " " + t.Order.ToString(CultureInfo.InvariantCulture)));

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

    public SeatResult Key(SeatKeys? seats, string? key, bool pressed, bool echo, bool modified, bool canCommit)
    {
        if (key != null && downSecond.Contains(key))
        {
            if (!pressed) downSecond.Remove(key);
            return new(SeatAct.Consume);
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
                return wasUsed ? new(SeatAct.Consume) : new(SeatAct.PlainRelease, PlainKey: held.Key);
            }
            if (!pressed) return new(SeatAct.Pass);
            if (modified || seats == null || !canCommit) { Cancel(); return new(SeatAct.Pass); }
            if (key != null && seats.OfKey(key) != null) { Cancel(); return new(SeatAct.Consume); }
            if (key != null && held.Twists.FirstOrDefault(t => t.With == key) is { } twist)
            {
                if (echo) return new(SeatAct.Consume);
                used = true;
                downSecond.Add(key);
                return new(SeatAct.Commit, twist.Item, held.Key + "+" + key);
            }
            Cancel();
            return new(SeatAct.Pass);
        }
        if (!pressed || modified || !canCommit || seats == null || key == null) return new(SeatAct.Pass);
        if (seats.OfKey(key) is not { } seat) return new(SeatAct.Pass);
        if (echo) return new(SeatAct.Consume);
        (Held, used, cancelledKey) = (seat, false, null);
        return new(SeatAct.Consume);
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
