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

// The list of the solve's moves. What it shows is of one reading, from the newest entry on, so nothing is missing, doubled or
// out of order in it. After a change it reads the first page again, and goes on until the entries that the solver looks at are
// in; the older rows stand till then, and nothing can be asked of them.
public sealed class SolveList
{
    // How often a reading that the solve has outrun is begun again before the solver is told.
    public const int Tries = 3;
    private readonly int limit;
    private SolveHistoryPage? making;
    private bool due = true, more;
    // changes: how often the list was put aside. One that changed under a reading leaves that reading's answer.
    private int tries, changes;
    private long last;

    internal SolveList(int limit) => this.limit = limit;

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
        SolveAnswer<SolveHistoryPage> answer = reader.Read(SolveRequests.History(false, limit, after), present);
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
public sealed record HistoryQuestion(string Reading, long Entry, string Action, long Steps, bool Back, bool Lets, bool Drawn = false, SolveMark? Mark = null)
{
    public string Text => (Action switch
    {
        "undo" => $"Undo entry {Number(Entry)}?", "redo" => $"Redo entry {Number(Entry)}?",
        "return" => $"Return to \u201c{Mark!.Name}\u201d: {SolveHistory.Counted(Steps, "turn")}." + Orbits("More", Mark.Better) + Orbits("Fewer", Mark.Worse)
            + " Roles, filters, layout and locks stay as they are now. One undo takes it back." + (Steps < SolveHistory.LongWay ? "" : SolveHistory.TakesLong),
        "mark" => $"\u201c{Mark!.Name}\u201d is the place at entry {Number(Entry)}. Give the name to this place? The older place stays.",
        _ => Go + (Entry == 0 ? " to the start?" : $" to entry {Number(Entry)}?"),
    }) + (Lets ? " It lets go of protected orbits." : "");
    public string Row => Action switch { "undo" => SessionRows.Undo, "redo" => SessionRows.Redo, "return" => SolveHistory.ReturnRow,
        "mark" => SolveHistory.MarkRow, _ => SolveHistory.RollRow };
    public string Yes => Action switch { "undo" => "Undo", "redo" => "Redo", "return" => "Return", "mark" => "Mark this place", _ => Go };
    // The argument of the second press names what the solver agreed to.
    public string Argument => Action == "mark" ? SolveHistory.Agreed + Mark!.Name : SolveHistory.Of(Mark?.Saved ?? Entry) + ":" + Number(Steps);
    private static string Orbits(string side, string orbits) => orbits.Length == 0 ? "" : $" {side} pieces home in orbit{(orbits.Contains(' ') ? "s" : "")} {orbits}.";
    private string Go => (Back ? "Go back " : "Go forward ") + SolveHistory.Counted(Steps, "step");
    private static string Number(long n) => n.ToString(CultureInfo.InvariantCulture);
}

// What a press came to: a row to send with exactly these args, a text for the clipboard, a refusal, or, with none of them, a
// question (SolveHistory.Asked).
public sealed record SolvePress(long Entry, string? Row = null, string? Args = null, bool Confirms = false, string? Copy = null, string? Why = null, long? Letters = null);

public sealed class SolveHistory
{
    public const int PageSize = 50;
    public const string OpenRow = "session.history", ShowRow = "history.show", ToggleRow = "history.entry.toggle", RollRow = "session.rollback", PartialRow = "session.undo.partial", MarkRow = "session.checkpoint.save", ReturnRow = "session.checkpoint.restore";
    // Before a name that the solver was asked about. No name has it, so the first press on a taken one agrees to nothing.
    internal const string Agreed = "\n", NeedsMark = "choose a marked place in History";
    // A return is one act of the host, which it does beside the frame when it takes long: 14 s for the longest one (3,000,000
    // turns). From so many turns on it is said first, and sent when its words have stood on the screen for some frames.
    public const long LongWay = 100_000;
    public const int ShownFrames = 4;
    internal const string TakesLong = " That takes a while.";
    public const string Again = "the history is being read again", Shut = "History was closed", NeedsEntry = "choose an entry in History", NoEntry = "the history has no such entry",
        NotAsked = "look at the question again", NoCount = "how many steps it takes is not known", NoText = "this word cannot be written as text",
        NoLayout = "the layout has no history: a layout is stored under a name, and Reset brings it back";
    public const int Patience = 240;
    private static readonly Regex Named = new(@"\Ahistory:([0-9]{1,18})(?::([0-9]{1,18}))?\z", RegexOptions.CultureInvariant);

    public SolveHistory(int limit = PageSize) => Moves = new SolveList(limit);

    public SolveList Moves { get; }
    // Where the window knows the solve to stand: the newest receipt's moment, or null while none is open.
    public SolveMoment? Present { get; private set; }
    // The entry whose tools are open, by its number.
    public long? Opened { get; private set; }
    public HistoryQuestion? Asked { get; private set; }
    // The other end of a stretch that is saved as a macro: the solver's own mark.
    public long? Marked { get; private set; }
    // The last press that was not carried out, until the solve changes or the next press.
    public (long Entry, string Why)? Refused { get; private set; }
    public int RefusalNumber { get; private set; }
    private (long, string) Refusal(long entry, string why)
    {
        RefusalNumber++;
        return (entry, why);
    }
    // The marked places, or why they could not be read; whether the solver names one; and the long return that is on its way.
    public IReadOnlyList<SolveMark> Marks { get; private set; } = Array.Empty<SolveMark>();
    public string? Unmarked { get; private set; }
    public bool Naming { get; private set; }
    public string? Going => way?.Words;
    // The entry whose state stands beside the present one (0 for the start), or null.
    public long? Compared { get; private set; }
    public void Compare(long? entry) { if (Compared == entry) return; Compared = entry; Safe.Raise(Changed); }
    // How many steps the newest receipt counts, the entry of the one that stands with its number, and the last one that StepOf counted.
    private int steps;
    private (long Entry, int? Step) stands, counted;
    // Which step of how many an entry is, for the words over its state: the receipt counts the steps, and the rows that are read
    // already say how many of them are later. Null where they do not reach the entry, or where it is no step. Nothing is read for it.
    public (int? Step, int Total) StepOf(long entry)
    {
        if (entry == 0 || entry == stands.Entry) return (entry == 0 ? 0 : stands.Step, steps);
        if (Moves is { Stands: true, Shown: { } page })
        {
            int later = 0;
            foreach (SolveEntry row in page.Entries)
            {
                bool step = row.State is "applied" or "undone";
                if (row.Entry == entry) { counted = (entry, step ? steps - later : null); break; }
                if (step) later++;
            }
        }
        // While the list is read again, a step keeps its number.
        return (counted.Entry == entry ? counted.Step : null, steps);
    }
    private (SolvePress Press, string Words, int Frames)? way;
    private bool unread;
    private bool watched = true;
    private (string Row, string? Argument, Action<string?> Then, int Left)? held;
    public event Action? Changed;

    public void Watch(bool seen)
    {
        if (watched && !seen) EndRefusal(RefusalNumber);
        watched = seen;
    }

    public void EndRefusal(int number)
    {
        if (number != RefusalNumber || Refused == null) return;
        Refused = null;
        Safe.Raise(Changed);
    }

    public static string Of(long entry) => HistoryWord.Prefix + entry.ToString(CultureInfo.InvariantCulture);
    public static string Counted(long n, string what) => n.ToString(CultureInfo.InvariantCulture) + " " + what + (n == 1 ? "" : "s");

    // The rows that take an entry, each with the action it stands for.
    private static string? ActionOf(string row) => row switch
    {
        SessionRows.Undo => "undo", SessionRows.Redo => "redo", PartialRow => "partial", RollRow => "rollback",
        HistoryWord.CopyRow => "copy", PreviewWords.BuildRow => "preview", LibraryModel.SaveRow => "save", _ => null,
    };

    // Whether a row with this argument is the history's. The three that need an entry are its without one too, to say so.
    public static bool Handles(string row, string? argument) =>
        row is OpenRow or ShowRow or ToggleRow or PartialRow or RollRow or MarkRow or ReturnRow or HistoryWord.CopyRow || ActionOf(row) != null && HistoryWord.Names(argument);

    // ----- the solve -----

    // Each receipt: whatever it is of, the list is read again. Another opening leaves nothing of the one before it. Rows that
    // stand till then are not drawn anew for it (a turn may start with this frame): a press on them is refused with its reason.
    public void Take(CommandReceipt receipt)
    {
        // The host works out each way at every reading. A solve without a mark is read once, and again when one is made.
        bool other = receipt.Moment?.Opening != Present?.Opening;
        Action<string?>? waited = other ? held?.Then : null;
        unread |= other || Marks.Count > 0 || Unmarked != null || receipt.Row == MarkRow;
        if (other) Forget();
        Naming &= receipt is not { Row: MarkRow, Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect };
        bool same = watched && Moves.Shown != null && Asked == null && Refused == null && way == null;
        (Present, Asked, Refused, way) = (receipt.Moment, null, way == null ? null : Refusal(0, SessionGate.Changed), null);
        (steps, stands) = (receipt.Moves.Length, (NextSteps.Target(receipt.Moves.Undo) ?? 0, receipt.Moves.Cursor));
        Moves.Due();
        if (Present == null) Moves.Fail();
        if (!same || Present == null) Safe.Raise(Changed);
        waited?.Invoke(SessionRows.OtherSession);
    }

    public void Close() { Forget(); Safe.Raise(Changed); }

    private void Forget()
    {
        (Present, Asked, Refused, Opened, Marked, way, held) = (null, null, null, null, null, null, null);
        (Marks, Unmarked, Naming) = (Array.Empty<SolveMark>(), null, false);
        (steps, stands, counted) = (0, default, default);
        Moves.Forget();
    }

    // Once a frame, after it was drawn: at most one page is read, and none while a turn moves or a key is on its way (waits). The
    // panel draws a question at once, also then: it is on the screen as soon as the list is (Watch).
    public void Step(ISolveReader reader, bool waits)
    {
        if (watched && Asked is { Drawn: false } asked) Asked = asked with { Drawn = true };
        bool changed = false;
        if (!waits && Present is { } present)
        {
            if (Moves.Wants) changed = Moves.Step(reader, present);
            else if (unread)
            {
                unread = false;
                SolveAnswer<SolveMark[]> told = reader.Read(SolveRequests.Marks, present);
                // A key that ended under the reading changed the solve: the marks are read once more.
                if (!(unread |= Present != present))
                {
                    (Marks, Unmarked) = ((told as SolveTold<SolveMark[]>)?.Value ?? Array.Empty<SolveMark>(), (told as SolveUntold<SolveMark[]>)?.Reason.Why);
                    changed = true;
                }
            }
            if (changed)
            {
                if (Asked != null && Asked.Reading != Moves.Shown?.Reading) Asked = null;
                Safe.Raise(Changed);
            }
        }
        if (held is not var (row, argument, then, left)) return;
        string? why = watched ? Reason(row, argument) : Shut; bool waiting = why == Again;
        if (watched && (waits || waiting && left > 0)) { if (!waits) held = (row, argument, then, left - 1); return; }
        held = null;
        then(watched && !waiting ? null : why);
        Safe.Raise(Changed);
    }

    // The solver asked for a reading that failed once more.
    public void ReadAgain() { Moves.Due(); unread = true; Safe.Raise(Changed); }

    public void Toggle(string? argument)
    {
        if (Read(argument) is not { Entry: var entry }) return;
        (Opened, Asked, Refused) = (Opened == entry ? null : entry, null, null);
        Safe.Raise(Changed);
    }

    // No to the question about a name lets the solver write another one.
    public void Stay() { Refused = null; (Asked, Naming) = (null, Naming && Asked != null); Safe.Raise(Changed); }
    public void Name() { (Asked, Refused, Naming) = (null, null, true); Safe.Raise(Changed); }
    public void Mark(long entry) { Refused = null; Marked = Marked == entry ? null : entry; Safe.Raise(Changed); }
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

    // Whether History has to open before this row: while the dock is out of sight nothing is read, and a question must be seen.
    public bool Opens(string row, string? argument) => !watched && held == null && row is not (OpenRow or ShowRow or ToggleRow)
        && Reason(row, argument) is var why && (why == Again || why == null && row is MarkRow or ReturnRow or RollRow);

    // The row runs once, as soon as History is read with the dock in sight.
    public void Hold(string row, string? argument, Action<string?> then)
    {
        if (held != null) then(Again); else held = (row, argument, then, Patience);
    }

    // Why a row of the history cannot run now, in words, or null. That History is closed is no reason.
    public string? Why(string row, string? argument) => row is OpenRow or ShowRow ? Reason(row, argument) : held != null ? Again : Opens(row, argument) ? null : Reason(row, argument);

    private string? Reason(string row, string? argument)
    {
        if (row == OpenRow) return null;
        if (row == ShowRow) return argument is null or "moves" ? null : argument == "layout" ? NoLayout : NoEntry;
        if (row is MarkRow or ReturnRow)
            return Present == null ? SessionRows.NoSession : row == MarkRow ? null : unread ? Again : Unmarked ?? (MarkOf(row, argument) is { } mark ? mark.Why : NeedsMark);
        if (Read(argument) is not { } named) return NeedsEntry;
        if (Present == null) return SessionRows.NoSession;
        if (row == ToggleRow) return null;
        string action = ActionOf(row)!;
        if (!Moves.Stands) return Again;
        if (Hint(Moves.Shown!, named.Entry, action) is not { } hint) return named.Entry == 0 && action is "undo" or "partial" ? SessionRows.NothingToUndo : NoEntry;
        return hint.Refusal?.Why ?? (action == "rollback" && Steps(named.Entry) == null ? NoCount : null);
    }

    // One press on a row for an entry. The host is asked by the entry's number and the reading that the rows are of; what it says
    // is sent as it came. Where the solve has changed since, nothing is sent: the list is read again, and the solver presses again.
    public SolvePress Press(string row, string? argument, ISolveReader reader)
    {
        HistoryQuestion? stood = Asked;
        (Asked, Refused, way) = (null, null, null);
        if (row is MarkRow or ReturnRow) return Place(row, argument, stood);
        string action = ActionOf(row)!; SolveList list = Moves;
        (long entry, long? agreed) = Read(argument) ?? (0, null);
        SolvePress No(string why) { Refused = Refusal(entry, why); Safe.Raise(Changed); return new SolvePress(entry, Why: why); }
        if (Why(row, argument) is { } why) return No(why);
        HistoryQuestion? agreedTo = agreed == null ? null : stood is { Drawn: true } && (stood.Entry, stood.Action, (long?)stood.Steps) == (entry, action, agreed) ? stood : null;
        if (agreed != null && agreedTo == null) return No(NotAsked);
        SolveMoment present = Present!;
        (long first, long last) = action == "save" ? Stretch(entry) : (entry, entry);
        SolveAnswer<SolveAction> answer = reader.Read(SolveRequests.Action(list.Shown!, last, action, from: first == last ? null : first), present);
        // The reading ended a key that changed the solve: the entry is of the one before.
        if (Present != present || !list.Stands) return new SolvePress(entry, Why: SolveRequests.Changed);
        if (answer is not SolveTold<SolveAction> { Value: var told })
        {
            SolveRefusal untold = ((SolveUntold<SolveAction>)answer).Reason;
            if (untold.Code == SolveRequests.Stale) list.Due();
            return No(untold.Why);
        }
        if (told.Refusal is { } refusal) return No(refusal.Why);
        if (action == "copy") return Text(told.Recipe) is { } text ? new SolvePress(entry, Copy: text) : No(NoText);
        if (told.Row == null || told.Args == null) return No(SessionFeed.Unreadable);
        // The library asks for the name, and that is the agreement.
        if (action == "save") { Marked = null; Safe.Raise(Changed); return new SolvePress(entry, told.Row, told.Args, Letters: told.Letters ?? 0); }
        bool jump = action == "rollback";
        if ((jump ? told.Steps ?? Steps(entry) : 1) is not { } steps) return No(NoCount);
        if (jump || told.Confirm)
        {
            var question = new HistoryQuestion(list.Shown!.Reading, entry, action, steps, entry < list.Shown!.At, told.Confirm);
            if (agreedTo == null) { Asked = question; Safe.Raise(Changed); return new SolvePress(entry); }
            if (agreedTo with { Drawn = false } != question) return No(NotAsked);
        }
        Safe.Raise(Changed);
        return new SolvePress(entry, told.Row, told.Confirm ? Confirmed(told.Args) : told.Args, agreedTo != null);
    }

    private SolveMark? MarkOf(string row, string? argument) => row == MarkRow ? Marks.FirstOrDefault(one => one.Name == argument?.TrimStart(Agreed[0]))
        : Marks.FirstOrDefault(one => one.Saved == Read(argument)?.Entry || one.Reference == argument);

    // A return, and a name that another place has, are asked first. Only the answer to a question that a frame has shown is sent.
    private SolvePress Place(string row, string? argument, HistoryQuestion? stood)
    {
        if (Why(row, argument) is { } why) return No(why);
        SolveMark? mark = MarkOf(row, argument);
        HistoryQuestion? asked = mark == null ? null : new(Moves.Shown?.Reading ?? "", mark.Entry, row == ReturnRow ? "return" : "mark", mark.Turns, false, false, true, mark);
        bool agreed = Read(argument)?.Agreed != null || argument?.StartsWith(Agreed, StringComparison.Ordinal) == true;
        if (agreed && (stood != asked || argument != asked?.Argument)) return No(NotAsked);
        if (asked != null && !agreed) { Asked = asked with { Drawn = false }; Safe.Raise(Changed); return new SolvePress(0); }
        string args = row == ReturnRow ? $"{{\"checkpoint\":{mark!.Reference}}}" : $"{{\"name\":{JsonSerializer.Serialize(mark?.Name ?? argument)},\"revision\":{Present!.Revision()}}}";
        var press = new SolvePress(0, row, agreed ? Confirmed(args) : args, agreed);
        if (mark?.Turns >= LongWay && row == ReturnRow)
            (way, press) = ((press, $"Returning to \u201c{mark.Name}\u201d: {Counted(mark.Turns, "turn")}.{TakesLong}", ShownFrames), new SolvePress(0));
        Safe.Raise(Changed);
        return press;
    }

    private SolvePress No(string why) { (Refused, way) = (Refusal(0, why), null); Safe.Raise(Changed); return new SolvePress(0, Why: why); }

    // Once a frame: the long return, when its words have stood long enough. The keys on their way come first; where one of them
    // changed the solve, Take has let the return go and said so.
    public SolvePress? Go(Func<string?> prepare)
    {
        if (way is not { } waits) return null;
        if (waits.Frames > 0) { way = waits with { Frames = waits.Frames - 1 }; return null; }
        if (prepare() is { } busy) return No(busy);
        (SolvePress? press, way) = (way?.Press, null);
        return press;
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
        Refused = Refusal(press.Entry, words);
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
    internal static string? Text(string? recipe)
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
    public const string Reading = "Reading the history", NoSolve = "No session is open", None = "No entry yet", Start = "Start of the session", ReadAgain = "Read again", Stay = "Stay", Stands = "History is open already";
    public static string Failed(SolveRefusal why) => "The history cannot be read: " + why.Why;
    public static string RestFailed(SolveRefusal why) => "The rest of the history cannot be read: " + why.Why;
    public static string Copied(long entry) => "Copied the moves of entry " + entry.ToString(CultureInfo.InvariantCulture);
    public static string Stopped(SolveRollback left) => $"The jump stopped after {left.Landed.ToString(CultureInfo.InvariantCulture)} of {SolveHistory.Counted(left.Of, "step")}";

    // What the entry was. label gives a row's display name, or null for one that the window does not have.
    public static string Name(SolveEntry entry, Func<string, string?> label) => entry.Class switch
    {
        "word" or "jumble_word" => SolveHistory.Counted(entry.Letters, "turn"),
        "turn" => "Turn", "jumble_turn" => "Jumble turn", "jumble_on" => "Jumble on", "jumble_off" => "Jumble off",
        "return" => "Return to a marked place, " + SolveHistory.Counted(entry.Letters, "turn"),
        "partial_undo" when entry.Partial is { } inside => $"{SolveHistory.Counted(entry.Letters, "turn")} back inside entry {inside.Entry.ToString(CultureInfo.InvariantCulture)}",
        _ => (entry.Row == null ? entry.Notice : label(entry.Row)) ?? "Change",
    };

    // The step as the button that undoes or repeats it says it: a commit is told from what else made turns.
    public static string Step(SolveEntry entry, Func<string, string?> label) => (entry.Row == PreviewWords.CommitRow ? "commit, " : "") + Name(entry, label);

    // Its number, where its word came from, what became of it, and when it was made, where a note of the host says so.
    public static string Detail(SolveEntry entry, TimeZoneInfo zone) => string.Join(" \u00b7 ", new[]
    {
        entry.Entry.ToString(CultureInfo.InvariantCulture), Origin(entry.Origin), MacroFiles.ImportLabel(entry.Import), State(entry), Time(entry.Utc, zone),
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

    // Where a marked place is, how far, how many orbits were finished there, and when it was marked.
    public static string Detail(SolveMark mark, TimeZoneInfo zone) => string.Join(" \u00b7 ", new[]
    {
        mark.Entry == 0 ? "start" : "entry " + mark.Entry.ToString(CultureInfo.InvariantCulture), mark.Why == null ? SolveHistory.Counted(mark.Turns, "turn") + " away" : null,
        mark.Finished is { } n ? n.ToString(CultureInfo.InvariantCulture) + " of 35 orbits finished" : null, Time(mark.Utc, zone), mark.Newest ? null : "older place of this name",
    }.Where(part => part != null));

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
