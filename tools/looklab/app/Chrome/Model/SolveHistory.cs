using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2 wiring package P4: the history of the open solve, as the host keeps it (SolveRequests.History and .Action). The window
// counts nothing here and makes no entry of its own. This file draws nothing and calls no host: the shell gives it the
// receipts, the reader and one step a frame, and sends what a press comes to.

// How the host is asked: m6h_solve_read in the shell, its recorded answers in the tests.
public interface ISolveReader
{
    SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class;
}

// One of the solve's two lists. What it shows is of one reading, from the newest entry on, so nothing is missing, doubled or
// out of order in it. After a change it reads the first page again, and goes on until the entries that the solver looks at are
// in; the older rows stand till then, and nothing can be asked of them.
public sealed class SolveList
{
    // How often a reading that the solve has outrun is begun again before the solver is told.
    public const int Tries = 3;
    private readonly bool layout;
    private readonly int limit;
    private SolveHistoryPage? making;
    private bool due = true, more;
    // changes: how often the list was put aside. One that changed under a reading leaves that reading's answer.
    private int tries, changes;
    private long last;

    internal SolveList(bool layout, int limit) { this.layout = layout; this.limit = limit; }

    public SolveHistoryPage? Shown { get; private set; }
    // Why the list, or the part of it behind the last row, could not be read. A list that failed has no rows and is not empty.
    public SolveRefusal? Untold { get; private set; }
    // The number of the entry at the top of what the solver sees, or 0 while that is the newest one.
    public long Place { get; private set; }
    // Whether the rows are of the solve as it stands: only then something can be asked of an entry.
    public bool Stands => Shown != null && !due && making == null;
    internal bool Wants => due || making != null || more;

    // The solver scrolled: the numbers of the first (0 for the newest) and the last entry that they see.
    public void Seen(long first, long last) => (Place, this.last) = (first, last);
    // The solver came to the last row.
    public void More() => more |= Stands && Untold == null && Shown!.Next != null;

    internal void Due(bool counted = false)
    {
        changes++;
        if (!counted) tries = 0;
        (due, more, making, Untold) = (true, false, null, null);
    }

    internal void Forget() { Due(); Shown = null; Seen(0, 0); }

    // The receipt does not say where the solve stands, so nothing can be read of it.
    internal void Fail() { Forget(); (due, Untold) = (false, new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable)); }

    // Asks for one page. Whether the panel shows something else now.
    internal bool Step(ISolveReader reader, SolveMoment present)
    {
        SolveHistoryPage? after = due ? null : making ?? Shown;
        int before = changes;
        SolveAnswer<SolveHistoryPage> answer = reader.Read(SolveRequests.History(layout, limit, after), present);
        if (changes != before) return true;
        SolveHistoryPage? whole = answer is SolveTold<SolveHistoryPage> told ? after == null ? told.Value : after.With(told.Value) : null;
        if (whole == null)
        {
            SolveRefusal why = (answer as SolveUntold<SolveHistoryPage>)?.Reason ?? new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable);
            if (why.Code == SolveRequests.Stale && ++tries < Tries) { Due(counted: true); return true; }
            // The pages that stand stay where only the next one failed.
            if (making != null || after == null || why.Code == SolveRequests.Stale) Shown = null;
            (due, more, making, Untold) = (false, false, null, why);
            return true;
        }
        (due, more) = (false, false);
        if (whole.Next != null && Place != 0 && whole.Entries[^1].Entry > last) { making = whole; return false; }
        (Shown, making, Untold, tries) = (whole, null, null, 0);
        return true;
    }
}

// What the window asks the solver before it sends: how many steps a jump takes, and that protected orbits are let go (Lets).
// It is of one reading, and goes with it. Drawn: a frame has shown it. A press before that agrees to nothing.
public sealed record HistoryQuestion(string Reading, bool Layout, long Entry, string Action, long Steps, bool Back, bool Lets, bool Drawn = false)
{
    public string Text => (Action switch
    {
        "undo" => $"Undo entry {Number(Entry)}?", "redo" => $"Redo entry {Number(Entry)}?",
        _ => Go + (Entry == 0 ? " to the start?" : $" to entry {Number(Entry)}?"),
    }) + (Lets ? " It lets go of protected orbits." : "");
    public string Row => Action switch { "undo" => Layout ? "layout.undo" : SessionRows.Undo, "redo" => Layout ? "layout.redo" : SessionRows.Redo, _ => SolveHistory.RollRow };
    public string Yes => Action switch { "undo" => "Undo", "redo" => "Redo", _ => Go };
    // The argument of the second press names what the solver agreed to.
    public string Argument => SolveHistory.Of(Entry) + ":" + Number(Steps);
    private string Go => (Back ? "Go back " : "Go forward ") + SolveHistory.Counted(Steps, "step");
    private static string Number(long n) => n.ToString(CultureInfo.InvariantCulture);
}

// What a press came to: a row to send with exactly these args, a text for the clipboard, a refusal, or, with none of them, a
// question (SolveHistory.Asked).
public sealed record SolvePress(long Entry, bool Layout, string? Row = null, string? Args = null, bool Confirms = false, string? Copy = null, string? Why = null, long? Letters = null);

public sealed class SolveHistory
{
    public const int PageSize = 50;
    public const string ShowRow = "history.show", ToggleRow = "history.entry.toggle", RollRow = "session.rollback", PartialRow = "session.undo.partial";
    public const string Again = "the history is being read again", NeedsEntry = "choose an entry in History", NoEntry = "the history has no such entry",
        NotAsked = "look at the question again", NoCount = "how many steps it takes is not known", NoText = "this word cannot be written as text";
    private static readonly Regex Named = new(@"\Ahistory:([0-9]{1,18})(?::([0-9]{1,18}))?\z", RegexOptions.CultureInvariant);

    public SolveHistory(int limit = PageSize) { Moves = new SolveList(false, limit); Layout = new SolveList(true, limit); }

    public SolveList Moves { get; }
    public SolveList Layout { get; }
    public bool ShowsLayout { get; private set; }
    public SolveList Showing => ShowsLayout ? Layout : Moves;
    // Where the window knows the solve to stand: the newest receipt's moment, or null while none is open.
    public SolveMoment? Present { get; private set; }
    // The entry whose tools are open, by its number.
    public long? Opened { get; private set; }
    public HistoryQuestion? Asked { get; private set; }
    // The other end of a stretch that is saved as a macro: the solver's own mark.
    public long? Marked { get; private set; }
    // The last press that was not carried out, until the solve changes or the next press.
    public (long Entry, bool Layout, string Why)? Refused { get; private set; }
    public event Action? Changed;

    public static string Of(long entry) => HistoryWord.Prefix + entry.ToString(CultureInfo.InvariantCulture);
    public static string Counted(long n, string what) => n.ToString(CultureInfo.InvariantCulture) + " " + what + (n == 1 ? "" : "s");

    // The rows that take an entry, each with the list and the action it stands for.
    private static (bool Layout, string Action)? ActionOf(string row) => row switch
    {
        SessionRows.Undo => (false, "undo"), SessionRows.Redo => (false, "redo"), PartialRow => (false, "partial"), RollRow => (false, "rollback"),
        HistoryWord.CopyRow => (false, "copy"), PreviewWords.BuildRow => (false, "preview"), LibraryModel.SaveRow => (false, "save"), "layout.undo" => (true, "undo"), "layout.redo" => (true, "redo"), _ => null,
    };

    // Whether a row with this argument is the history's. The three that need an entry are its without one too, to say so.
    public static bool Handles(string row, string? argument) =>
        row is ShowRow or ToggleRow or PartialRow or RollRow or HistoryWord.CopyRow || ActionOf(row) != null && HistoryWord.Names(argument);

    // ----- the solve -----

    // Each receipt: whatever it is of, the lists are read again. Another opening leaves nothing of the one before it. Rows that
    // stand till then are not drawn anew for it (a turn may start with this frame): a press on them is refused with its reason.
    public void Take(CommandReceipt receipt)
    {
        if (receipt.Moment?.Opening != Present?.Opening) Forget();
        bool same = Showing.Shown != null && Asked == null && Refused == null;
        (Present, Asked, Refused) = (receipt.Moment, null, null);
        Moves.Due(); Layout.Due();
        if (Present == null) { Moves.Fail(); Layout.Fail(); }
        if (!same || Present == null) Safe.Raise(Changed);
    }

    public void Close() { Forget(); Safe.Raise(Changed); }

    private void Forget()
    {
        (Present, Asked, Refused, Opened, Marked) = (null, null, null, null, null);
        Moves.Forget(); Layout.Forget();
    }

    // Once a frame, after it was drawn: at most one page is read, and none while a turn moves or a key is on its way (waits).
    public void Step(ISolveReader reader, bool waits)
    {
        if (Asked is { Drawn: false } asked) Asked = asked with { Drawn = true };
        if (waits || Present is not { } present || !Showing.Wants || !Showing.Step(reader, present)) return;
        if (Asked != null && Asked.Reading != Showing.Shown?.Reading) Asked = null;
        Safe.Raise(Changed);
    }

    // The solver asked for a reading that failed once more.
    public void ReadAgain() { Showing.Due(); Safe.Raise(Changed); }

    public void Show(bool layout)
    {
        if (ShowsLayout == layout) return;
        (ShowsLayout, Asked, Refused, Opened) = (layout, null, null, null);
        Safe.Raise(Changed);
    }

    public void Toggle(string? argument)
    {
        if (Read(argument) is not { Entry: var entry }) return;
        (Opened, Asked, Refused) = (Opened == entry ? null : entry, null, null);
        Safe.Raise(Changed);
    }

    public void Stay() { Asked = null; Safe.Raise(Changed); }
    public void Mark(long entry) { Marked = Marked == entry ? null : entry; Safe.Raise(Changed); }
    // What a save of this entry takes: from the marked one to it, or it alone.
    public (long First, long Last) Stretch(long entry) => (Math.Min(entry, Marked ?? entry), Math.Max(entry, Marked ?? entry));

    // ----- what can be done with an entry -----

    // What the page says of an action for an entry, or null where it does not have the entry. Entry 0 is the start.
    // A jump that stopped goes on to its entry also while that stands on a page that is not read yet: the host says how.
    private static SolveAction? Hint(SolveHistoryPage page, long entry, string action)
    {
        if (entry == 0) return action == "rollback" ? page.Start : null;
        if (page.Entries.FirstOrDefault(one => one.Entry == entry) is { } row) return row.Actions.GetValueOrDefault(action);
        return action == "rollback" && page.Rollback is { } left && left.Target == entry ? left.Resume : null;
    }

    // The steps of a rollback as the host gives them, or null. The window never counts them.
    public long? Steps(long entry) => Moves.Shown is { } page ? Hint(page, entry, "rollback")?.Steps : null;

    private static (long Entry, long? Agreed)? Read(string? argument) => argument != null && Named.Match(argument.Trim()) is { Success: true } m
        ? (long.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture), m.Groups[2].Success ? long.Parse(m.Groups[2].Value, CultureInfo.InvariantCulture) : null) : null;

    // Why a row of the history cannot run now, in words, or null.
    public string? Why(string row, string? argument)
    {
        if (row == ShowRow) return argument is null or "moves" or "layout" ? null : NoEntry;
        if (Read(argument) is not { } named) return NeedsEntry;
        if (Present == null) return SessionRows.NoSession;
        if (row == ToggleRow) return null;
        (bool layout, string action) = ActionOf(row)!.Value;
        SolveList list = layout ? Layout : Moves;
        if (!list.Stands) return Again;
        if (Hint(list.Shown!, named.Entry, action) is not { } hint) return named.Entry == 0 && action is "undo" or "partial" ? SessionRows.NothingToUndo : NoEntry;
        return hint.Refusal?.Why ?? (action == "rollback" && Steps(named.Entry) == null ? NoCount : null);
    }

    // One press on a row for an entry. The host is asked by the entry's number and the reading that the rows are of; what it says
    // is sent as it came. Where the solve has changed since, nothing is sent: the list is read again, and the solver presses again.
    public SolvePress Press(string row, string? argument, ISolveReader reader)
    {
        HistoryQuestion? stood = Asked;
        (Asked, Refused) = (null, null);
        (bool layout, string action) = ActionOf(row)!.Value;
        (long entry, long? agreed) = Read(argument) ?? (0, null);
        SolveList list = layout ? Layout : Moves;
        SolvePress No(string why) { Refused = (entry, layout, why); Safe.Raise(Changed); return new SolvePress(entry, layout, Why: why); }
        if (Why(row, argument) is { } why) return No(why);
        HistoryQuestion? agreedTo = agreed == null ? null : stood is { Drawn: true } && (stood.Layout, stood.Entry, stood.Action, (long?)stood.Steps) == (layout, entry, action, agreed) ? stood : null;
        if (agreed != null && agreedTo == null) return No(NotAsked);
        SolveMoment present = Present!;
        (long first, long last) = action == "save" ? Stretch(entry) : (entry, entry);
        SolveAnswer<SolveAction> answer = reader.Read(SolveRequests.Action(list.Shown!, last, action, from: first == last ? null : first), present);
        // The reading ended a key that changed the solve: the entry is of the one before.
        if (Present != present || !list.Stands) return new SolvePress(entry, layout, Why: SolveRequests.Changed);
        if (answer is not SolveTold<SolveAction> { Value: var told })
        {
            SolveRefusal untold = ((SolveUntold<SolveAction>)answer).Reason;
            if (untold.Code == SolveRequests.Stale) list.Due();
            return No(untold.Why);
        }
        if (told.Refusal is { } refusal) return No(refusal.Why);
        if (action == "copy") return Text(told.Recipe) is { } text ? new SolvePress(entry, layout, Copy: text) : No(NoText);
        if (told.Row == null || told.Args == null) return No(SessionFeed.Unreadable);
        // The library asks for the name, and that is the agreement.
        if (action == "save") { Marked = null; Safe.Raise(Changed); return new SolvePress(entry, layout, told.Row, told.Args, Letters: told.Letters ?? 0); }
        bool jump = action == "rollback";
        if ((jump ? told.Steps ?? Steps(entry) : 1) is not { } steps) return No(NoCount);
        if (jump || told.Confirm)
        {
            var question = new HistoryQuestion(list.Shown!.Reading, layout, entry, action, steps, entry < list.Shown!.At, told.Confirm);
            if (agreedTo == null) { Asked = question; Safe.Raise(Changed); return new SolvePress(entry, layout); }
            if (agreedTo with { Drawn = false } != question) return No(NotAsked);
        }
        Safe.Raise(Changed);
        return new SolvePress(entry, layout, told.Row, told.Confirm ? Confirmed(told.Args) : told.Args, agreedTo != null);
    }

    // Why a call did not run, or null where it ran or runs on.
    internal static string? NotRun(SentCall sent) => sent switch
    {
        { State: SentState.Running } or { Receipt.Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect } => null,
        { State: SentState.NotSent } => sent.Why ?? SessionRows.NoSession,
        { Receipt: { Outcome: not CommandOutcome.Unknown } ended } => ended.Message ?? SolveAction.NotNow,
        _ => SessionFeed.OutcomeUnknown,
    };

    // What became of the call that a press sent: the words, or null where it ran or runs on. A receipt says its own refusal.
    public string? Sent(SolvePress press, SentCall sent)
    {
        if (RowWords.Plain(NotRun(sent)) is not { } words) return null;
        Refused = (press.Entry, press.Layout, words);
        Safe.Raise(Changed);
        return words;
    }

    // A jump is said with the steps that the receipt counts.
    public static string? Jumped(CommandReceipt receipt) => receipt is { Row: RollRow, Steps: > 0, Way: HistoryWay.Undo or HistoryWay.Redo }
        ? (receipt.Way == HistoryWay.Undo ? "Went back " : "Went forward ") + Counted(receipt.Steps, "step") : null;

    private static string Confirmed(string args)
    {
        JsonObject with = JsonNode.Parse(args)!.AsObject();
        with["confirm"] = true;
        return with.ToJsonString();
    }

    // The turns of a recipe in the literal form of the language, or null where a step of it is no word.
    private static string? Text(string? recipe)
    {
        if (recipe == null) return null;
        using JsonDocument document = J.Parse(recipe);
        JsonElement[] steps = document.RootElement.EnumerateArray().ToArray();
        return steps.Any(step => step.GetProperty("kind").GetString() != "word") ? null
            : "word[" + string.Join(", ", steps.SelectMany(step => step.GetProperty("moves").EnumerateArray()).Select(turn => turn.GetInt32().ToString("+0;-0", CultureInfo.InvariantCulture))) + "]";
    }
}

// What a row of the list says of its entry.
public static class SolveHistoryWords
{
    public const string Reading = "Reading the history", NoSolve = "No session is open", None = "No entry yet", NoStep = "No layout step yet", Start = "Start of the session", ReadAgain = "Read again", Stay = "Stay";
    public static string Failed(SolveRefusal why) => "The history cannot be read: " + why.Why;
    public static string RestFailed(SolveRefusal why) => "The rest of the history cannot be read: " + why.Why;
    public static string Copied(long entry) => "Copied the moves of entry " + entry.ToString(CultureInfo.InvariantCulture);
    public static string Stopped(SolveRollback left) => $"The jump stopped after {left.Landed.ToString(CultureInfo.InvariantCulture)} of {SolveHistory.Counted(left.Of, "step")}";

    // What the entry was. label gives a row's display name, or null for one that the window does not have.
    public static string Name(SolveEntry entry, Func<string, string?> label) => entry.Class switch
    {
        "word" or "jumble_word" => SolveHistory.Counted(entry.Letters, "turn"),
        "turn" => "Turn", "jumble_turn" => "Jumble turn", "jumble_on" => "Jumble on", "jumble_off" => "Jumble off",
        "partial_undo" when entry.Partial is { } inside => $"{SolveHistory.Counted(entry.Letters, "turn")} back inside entry {inside.Entry.ToString(CultureInfo.InvariantCulture)}",
        _ => (entry.Row == null ? entry.Notice : label(entry.Row)) ?? "Change",
    };

    // Its number, where its word came from, what became of it, and when it was made, where a note of the host says so.
    public static string Detail(SolveEntry entry, TimeZoneInfo zone) => string.Join(" \u00b7 ", new[]
    {
        entry.Entry.ToString(CultureInfo.InvariantCulture), Origin(entry.Origin), State(entry), Time(entry.Utc, zone),
    }.Where(part => part != null));

    public static string? Origin(SolveOrigin? origin) => origin?.Kind switch
    {
        "macro" => $"macro {(origin.Record ?? "").Split('/', 2)[^1]}, version {origin.Version?.ToString(CultureInfo.InvariantCulture)}",
        "script" => origin.Document == null ? "script" : "script " + origin.Document,
        "scramble" when origin.Seed is { } seed => "scramble, seed " + seed.ToString(CultureInfo.InvariantCulture),
        "typed" or "repair" or "import" or "scramble" => origin.Kind,
        // A way of the program's table, which the solver picked from the list, and what else the word has.
        "way" => "way from the table" + (origin.From is { } around ? " around " + (Origin(around) ?? "other turns") : ""),
        "part" => $"first {origin.First?.ToString(CultureInfo.InvariantCulture)} of {SolveHistory.Counted(origin.Of ?? 0, "turn")}" + (Origin(origin.From) is { } from ? ", " + from : ""),
        _ => null,
    };

    // The macro that an origin names, also as a part of it.
    public static IEnumerable<string> Macros(SolveOrigin? origin) => origin == null ? Array.Empty<string>() : origin is { Kind: "macro", Record: { } record } ? new[] { record } : Macros(origin.From);

    public static string? State(SolveEntry entry) => entry.State switch
    {
        "applied" => null, "undone" => "undone", "not_undoable" => "cannot be undone",
        var ended => entry.EndedBy is { } by ? $"{ended} by entry {by.ToString(CultureInfo.InvariantCulture)}" : ended,
    };

    public static string? Time(string? utc, TimeZoneInfo zone) => DateTime.TryParse(utc, CultureInfo.InvariantCulture, DateTimeStyles.AdjustToUniversal | DateTimeStyles.AssumeUniversal, out DateTime at)
        ? TimeZoneInfo.ConvertTimeFromUtc(at, zone).ToString("yyyy-MM-dd HH:mm", CultureInfo.InvariantCulture) : null;
}
