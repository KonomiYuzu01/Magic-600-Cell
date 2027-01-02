using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Magic600.Chrome;

// The round of the ADR changes, P3 (ADR-D01.15, .16 and .72, revision 7): the open solve as one tree, which the time line below the views and the
// full list both draw. The engine says which lines, goals and stretches there are, how far a step is and what an undo of a goal goes back to
// (solve.tree); the steps are those of the move history (history.page), each with its line. The program names no goal, ends none and calls no line
// the one to take. This file draws nothing.

// A version of a record, as an act names it.
public sealed record TreeRef(string Record, long Version)
{
    public string Json => $"{{\"record\":{JsonSerializer.Serialize(Record)},\"version\":{Version.ToString(CultureInfo.InvariantCulture)}}}";
    internal static TreeRef Of(JsonElement of) => new(of.GetProperty("record").GetString() is { Length: > 0 } record ? record : throw J.Error("record", "a record has no name"), of.GetProperty("version").GetInt64());
}

// A line and a step on its way.
public sealed record TreePlace(long Line, long Step);

// One line, by the number of the action that opened it. Leaves: the older line and the step after which it left that one, or null for the first
// line of a solve. Steps and Turns are its own, from there to its Head.
public sealed record TreeLine(long Line, TreePlace? Leaves, TreeRef? Branch, string? Name, long Head, long Steps, long Turns, bool Dropped)
{
    public string Key => SolveTree.LineKey(Line);
    public string Called => Name ?? TreeWords.Line(Line);
}

// What a goal has on one line.
public sealed record TreeSpan(long Line, long First, long Last, long Steps, long Turns);

// A goal: the steps made after the action From, up to the action To or, while it is open, to the last. Undo: the action to go back to, so that all of
// its steps here are undone and no other is. Later: the first step in the way of that. Why: why there is neither.
public sealed record TreeGoal(TreeRef Goal, string Name, string? Done, long From, long? To, long? Undo, long? Later, string? Why, IReadOnlyList<TreeSpan> On)
{
    public string Key => Goal.Record;
    public bool Open => To == null;
    public bool Has(long made) => made > From && (To is not { } to || made <= to);
}

// A marked stretch of a line, both ends included. One without a name is told from another one by its record alone.
public sealed record TreeStretch(TreeRef Stretch, string? Name, long Line, long First, long Last, long Turns)
{
    public string Key => Stretch.Record;
    public string Called => Name ?? $"steps {TreeWords.Number(First)} to {TreeWords.Number(Last)}";
}

// Lines, goals and stretches of the open solve, in the order in which they begin. From is the Next that the page was asked for with. Current: where the
// solver is, and Stands: the line that counts.
public sealed record TreePage(long From, IReadOnlyList<TreeLine> Lines, IReadOnlyList<TreeGoal> Goals, IReadOnlyList<TreeStretch> Stretches, TreePlace Current, long Stands, long? Next, string Reading)
{
    // This page with the one that was asked for after it, or null for any other page: nothing stands twice and nothing is left out.
    public TreePage? With(TreePage later) => Next != null && later.From == Next && later.Reading == Reading && (later.Current, later.Stands) == (Current, Stands)
        && !Lines.Select(one => one.Key).Concat(Goals.Select(one => one.Key)).Concat(Stretches.Select(one => one.Key)).Intersect(later.Lines.Select(one => one.Key).Concat(later.Goals.Select(one => one.Key)).Concat(later.Stretches.Select(one => one.Key))).Any()
        ? this with { Lines = Lines.Concat(later.Lines).ToArray(), Goals = Goals.Concat(later.Goals).ToArray(), Stretches = Stretches.Concat(later.Stretches).ToArray(), Next = later.Next } : null;

    // The lines stand in the order of their numbers.
    public TreeLine? Line(long? line)
    {
        if (line is not { } n) return null;
        int low = 0, high = Lines.Count; while (low < high) { int middle = (low + high) / 2; if (Lines[middle].Line < n) low = middle + 1; else high = middle; }
        return low < Lines.Count && Lines[low].Line == n ? Lines[low] : null;
    }
    // Whether the whole tree holds together: each line leaves an older one that is there, and so are the two that are marked.
    internal bool Sound => Line(Current.Line) != null && Line(Stands) != null && Lines.Select(one => one.Line).ToHashSet() is var all && Lines.All(one => one.Leaves == null || one.Leaves.Line < one.Line && all.Contains(one.Leaves.Line));
}

// How far a step is: the steps back and forward, and the turns of both. Held: the closed locks in the way, of which the engine may name the holder alone.
// Why: why the solver cannot go there, or, of a way that is possible, what they find out only when they go.
public sealed record TreeWay(long Step, long Back, long Forward, long Turns, long Crossings, IReadOnlyList<LockTouch> Held, bool Possible, string? Why)
{
    public string Words => (Back > 0 && Forward > 0 ? $"back {SolveHistory.Counted(Back, "step")} and forward {TreeWords.Number(Forward)}" : Forward > 0 ? "forward " + SolveHistory.Counted(Forward, "step") : Back > 0 ? "back " + SolveHistory.Counted(Back, "step") : "there")
        + ", " + SolveHistory.Counted(Turns, "turn");
    public string Jumbles => Crossings == 0 ? "" : Crossings == 1 ? " Jumble changes on the way." : $" Jumble changes {TreeWords.Number(Crossings)} times on the way.";
}

// The form of solve.tree, here and nowhere else. The answers that the host gives are recorded in renderer/bridge/host/tests/data/solve-tree.json.
public static class TreeRequests
{
    public const int PageLimit = 500;

    public static SolveRequest<TreePage> Page(TreePage? after = null, int limit = PageLimit)
    {
        long from = after == null ? 0 : after.Next ?? throw new ArgumentException("that page is the last one", nameof(after));
        return new(after == null ? $"{{\"read\":\"solve.tree\",\"from\":null,\"limit\":{TreeWords.Number(limit)}}}" : $"{{\"read\":\"solve.tree\",\"from\":{TreeWords.Number(from)},\"limit\":{TreeWords.Number(limit)},\"at\":{after.Reading}}}", root =>
        {
            JsonElement value = root.GetProperty("value"), here = value.GetProperty("current"); long? next = Number(value, "next");
            TreeLine[] lines = value.GetProperty("lines").EnumerateArray().Select(LineOf).ToArray(); Follows("lines", lines.Select(one => one.Line), from, next, true);
            TreeGoal[] goals = GoalsOf(value, from, next);
            TreeStretch[] stretches = value.GetProperty("stretches").EnumerateArray().Select(StretchOf).ToArray(); Follows("stretches", stretches.Select(one => one.First), from, next, false);
            if (stretches.DistinctBy(one => one.Key).Count() != stretches.Length) throw J.Error("stretches", "a stretch stands twice");
            if (next != null && lines.Length + goals.Length + stretches.Length == 0) throw J.Error("next", "a page without a row goes on");
            return new TreePage(from, lines, goals, stretches, new TreePlace(here.GetProperty("line").GetInt64(), here.GetProperty("step").GetInt64()), value.GetProperty("stands").GetInt64(), next, root.GetProperty("reading").GetRawText());
        });
    }

    public static SolveRequest<TreeWay> Way(long step) => new($"{{\"read\":\"solve.tree\",\"way\":{TreeWords.Number(step)}}}", root =>
    {
        JsonElement value = root.GetProperty("value"); long Count(string field) => value.GetProperty(field).GetInt64() is >= 0 and var n ? n : throw J.Error(field, "a count is under 0");
        bool possible = value.GetProperty("possible").GetBoolean(); string? why = RowWords.Plain(Words(value, "why"));
        if (!possible && why == null) throw J.Error("why", "a way is possible, or there is a reason");
        return new TreeWay(step, Count("back"), Count("forward"), Count("turns"), Count("crossings"), value.GetProperty("held").EnumerateArray().Select(Holder).ToArray(), possible, why);
    });

    private static LockTouch Holder(JsonElement of)
    {
        var (layer, orbit) = LockRequests.Holder(of);
        return new LockTouch(layer, orbit, LockRequests.NameOf(of, orbit), of.TryGetProperty("step", out JsonElement step) && step.ValueKind == JsonValueKind.Number ? step.GetInt32() : null,
            of.TryGetProperty("pieces", out JsonElement pieces) ? pieces.EnumerateArray().Select(piece => piece.GetInt32()).ToArray() : [], of.TryGetProperty("more", out JsonElement more) ? more.GetInt32() : 0, LockRequests.Unjudged(of));
    }

    private static TreeLine LineOf(JsonElement of)
    {
        JsonElement leaves = of.GetProperty("leaves"), branch = of.GetProperty("branch");
        return new(of.GetProperty("line").GetInt64(), leaves.ValueKind == JsonValueKind.Null ? null : new TreePlace(leaves.GetProperty("line").GetInt64(), leaves.GetProperty("after").GetInt64()),
            branch.ValueKind == JsonValueKind.Null ? null : TreeRef.Of(branch), Words(of, "name"), of.GetProperty("head").GetInt64(), of.GetProperty("steps").GetInt64(), of.GetProperty("turns").GetInt64(), of.GetProperty("dropped").GetBoolean());
    }

    private static TreeGoal[] GoalsOf(JsonElement value, long from, long? next)
    {
        TreeGoal[] goals = value.GetProperty("goals").EnumerateArray().Select(of =>
        {
            var goal = new TreeGoal(TreeRef.Of(of.GetProperty("goal")), of.GetProperty("name").GetString() is { Length: > 0 } name ? name : throw J.Error("name", "a goal has no name"), Words(of, "done"), of.GetProperty("from").GetInt64(), Number(of, "to"),
                Number(of, "undo"), Number(of, "later"), RowWords.Plain(Words(of, "why")), of.GetProperty("on").EnumerateArray().Select(on => new TreeSpan(on.GetProperty("line").GetInt64(), on.GetProperty("first").GetInt64(), on.GetProperty("last").GetInt64(), on.GetProperty("steps").GetInt64(), on.GetProperty("turns").GetInt64())).ToArray());
            if ((goal.Undo != null ? 1 : 0) + (goal.Later != null ? 1 : 0) + (goal.Why != null ? 1 : 0) != 1) throw J.Error("undo", "a goal has one of the three: an undo, a later step or a reason");
            return goal.To < goal.From ? throw J.Error("to", "a goal ends before it begins") : goal;
        }).ToArray();
        Follows("goals", goals.Select(one => one.From), from, next, false);
        return goals.DistinctBy(one => one.Key).Count() == goals.Length ? goals : throw J.Error("goals", "a goal stands twice");
    }

    private static TreeStretch StretchOf(JsonElement of) => new(TreeRef.Of(of.GetProperty("stretch")), Words(of, "name"), of.GetProperty("line").GetInt64(), of.GetProperty("first").GetInt64(), of.GetProperty("last").GetInt64(), of.GetProperty("turns").GetInt64());

    // The rows of a page begin at its From or later, in their order, and before the next page.
    private static void Follows(string field, IEnumerable<long> begins, long from, long? next, bool once)
    {
        long before = from; bool first = true;
        foreach (long at in begins)
        {
            if (at < before || once && !first && at == before || at >= next) throw J.Error(field, "a row is not in its place");
            (before, first) = (at, false);
        }
    }

    private static string? Words(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: not JsonValueKind.Null } text ? text.GetString() is { Length: > 0 } words ? words : null : null;
    private static long? Number(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: not JsonValueKind.Null } number ? number.GetInt64() : null;
}

// The tree as the host tells it. Pages are put together out of sight, so a part of the tree never looks like the whole; the older one stands till then.
internal sealed class TreeReading
{
    private TreePage? making;
    private int tries, changes;

    public TreePage? Shown { get; private set; }
    public SolveRefusal? Untold { get; private set; }
    public bool Wants { get; private set; } = true;
    // How many pages were of use.
    public long Taken { get; private set; }

    public void Due() { (Wants, making, tries) = (true, null, 0); changes++; }
    public void Forget() { Due(); (Shown, Untold) = (null, null); }
    public void Fail(SolveRefusal why) { Forget(); (Wants, Untold) = (false, why); }

    // Asks for one page. Whether there is something else to show.
    public bool Step(ISolveReader reader, SolveMoment present)
    {
        int before = changes;
        SolveAnswer<TreePage> answer = reader.Read(TreeRequests.Page(making), present);
        // What changed under the reading leaves its answer.
        if (changes != before) return false;
        TreePage? page = answer is SolveTold<TreePage> told ? making == null ? told.Value : making.With(told.Value) : null;
        if (page is { Next: not null }) { making = page; Taken++; return false; }
        if (page?.Sound == true) { Taken++; (Shown, Untold, making, Wants, tries) = (page, null, null, false, 0); return true; }
        SolveRefusal why = (answer as SolveUntold<TreePage>)?.Reason ?? new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable);
        making = null;
        if (why.Code == SolveRequests.Stale && ++tries < SolveList.Tries) return false;
        (Shown, Untold, Wants) = (null, why, false);
        return true;
    }
}

// A list, the newest first, that grows at both ends and of which the newest ones can be taken off again.
internal sealed class Ends<T>
{
    // Both grow away from where they meet. Of the older part as many as gone were taken off.
    private readonly List<T> newer = new(), older = new();
    private int gone;

    public int Count => newer.Count + older.Count - gone;
    public T this[int at] => at < newer.Count ? newer[newer.Count - 1 - at] : older[at - newer.Count + gone];
    public void PutNew(T one) => newer.Add(one);
    public void PutOld(T one) => older.Add(one);
    public void TakeNew() { if (newer.Count > 0) newer.RemoveAt(newer.Count - 1); else older[gone++] = default!; }
    public void Clear() { newer.Clear(); older.Clear(); gone = 0; }
}

// What some rows have together, of the ones that an undo or a redo reaches.
internal readonly record struct StepSum(long Steps, long Turns, long Crossings, long Moves)
{
    public static StepSum Of(SolveEntry row) => SolveSteps.Live(row) ? new(1, row.Letters, SolveSteps.Crosses(row) ? 1 : 0, SolveSteps.Moves(row) ? 1 : 0) : default;
    public static StepSum operator +(StepSum one, StepSum other) => new(one.Steps + other.Steps, one.Turns + other.Turns, one.Crossings + other.Crossings, one.Moves + other.Moves);
    public static StepSum operator -(StepSum one, StepSum other) => new(one.Steps - other.Steps, one.Turns - other.Turns, one.Crossings - other.Crossings, one.Moves - other.Moves);
}

// The steps of the shown way, or those of one line that are not on it, the newest first, and how many of them and of their turns count for a goal: a step
// back inside a step leaves that one with the turns that stay.
internal sealed class StepLine
{
    public static readonly StepLine None = new();
    private readonly Ends<SolveEntry> steps = new();
    // What those above each place have, and behind the last one what all have. Only a difference says something.
    private readonly Ends<(long Steps, long Turns)> counts = new();

    public StepLine() => counts.PutOld((0, 0));

    // The step whose turns this one has: a step back inside one belongs with that one.
    public static long Made(SolveEntry step) => step.Partial?.Entry ?? step.Entry;
    private static (long Steps, long Turns) Stays(SolveEntry step, SolveEntry? newer) { long turns = newer?.Partial is { } inside && inside.Entry == Made(step) ? 0 : step.Partial?.Applied ?? step.Letters; return turns > 0 ? (1, turns) : (0, 0); }
    private void Counts(SolveEntry step, SolveEntry? newer) { var ((count, turns), (steps_, turns_)) = (Stays(step, newer), counts[0]); counts.PutNew((steps_ - count, turns_ - turns)); }

    public int Count => steps.Count;
    public SolveEntry this[int place] => steps[place];

    public void PutOld(SolveEntry step) { var ((count, turns), (steps_, turns_)) = (Stays(step, Count > 0 ? steps[Count - 1] : null), counts[Count]); steps.PutOld(step); counts.PutOld((steps_ + count, turns_ + turns)); }
    public void PutNew(SolveEntry step)
    {
        if (Count > 0) { counts.TakeNew(); Counts(steps[0], step); }
        steps.PutNew(step); Counts(step, null);
    }
    public void TakeNew()
    {
        steps.TakeNew(); counts.TakeNew();
        if (Count > 0) { counts.TakeNew(); Counts(steps[0], null); }
    }

    // What the steps from one place up to another one have.
    public (long Steps, long Turns) Counted(int low, int high) => low < high ? (counts[high].Steps - counts[low].Steps, counts[high].Turns - counts[low].Turns) : (0, 0);
    // The first place with a step up to this number, or with one whose turns were made up to it.
    public int From(long entry, bool made = false) { int low = 0, high = Count; while (low < high) { int middle = (low + high) / 2; if ((made ? Made(steps[middle]) : steps[middle].Entry) > entry) low = middle + 1; else high = middle; } return low; }
    public int PlaceOf(long entry) => From(entry) is var at && at < Count && steps[at].Entry == entry ? at : -1;
    // The steps of a goal.
    public (int Low, int High) Reach(TreeGoal goal) => (From(goal.To ?? long.MaxValue, true), From(goal.From, true));
}

// The rows of the history, the newest first, and each sorted to the shown way or to its own line beside it. They change at their two ends alone, so older
// rows, a commit and another way each cost what they bring and not what is there already.
internal sealed class StepRows
{
    private readonly Ends<SolveEntry> rows = new();
    // What those above each place have, and behind the last one what all have. Only a difference says something.
    private readonly Ends<StepSum> sums = new();
    private readonly Dictionary<long, StepLine> beside = new();
    // The lines of the shown way, each up to the step after which the way left it, and what its solve begins with.
    private IReadOnlyDictionary<long, long> passes = new Dictionary<long, long>();
    private long start = -1;

    public StepRows() => sums.PutOld(default);

    // It counts what changed here. Changing is raised before that, while a list of these rows is still right.
    public int Edition { get; private set; }
    public Action? Changing { get; set; }

    public int Count => rows.Count;
    public SolveEntry this[int at] => rows[at];
    public StepLine Way { get; private set; } = new();
    public IEnumerable<KeyValuePair<long, StepLine>> Lines => beside;
    public StepLine Beside(long line) => beside.GetValueOrDefault(line, StepLine.None);
    public StepSum Sum(int low, int high) => sums[high] - sums[low];
    // The place of the first row with this number or an older one.
    public int From(long entry) { int low = 0, high = Count; while (low < high) { int middle = (low + high) / 2; if (rows[middle].Entry > entry) low = middle + 1; else high = middle; } return low; }
    public int IndexOf(long entry) => From(entry) is var at && at < Count && rows[at].Entry == entry ? at : -1;

    // An act that only went somewhere, and what the solve begins with, are no steps of a line.
    private StepLine? LineOf(SolveEntry row)
    {
        if (SolveSteps.Moves(row) || row.Entry == start) return null;
        long line = row.Line!.Value; if (passes.TryGetValue(line, out long upto) && row.Entry <= upto) return Way;
        return beside.TryGetValue(line, out StepLine? own) ? own : beside[line] = new();
    }
    private void Put(SolveEntry row) { sums.PutNew(sums[0] - StepSum.Of(row)); rows.PutNew(row); LineOf(row)?.PutNew(row); }
    private void TakeNew() { LineOf(rows[0])?.TakeNew(); rows.TakeNew(); sums.TakeNew(); }
    private void Changes() { Changing?.Invoke(); Edition++; }

    public void Clear() { if (Count == 0) return; Changes(); rows.Clear(); sums.Clear(); sums.PutOld(default); beside.Clear(); Way = new(); }
    public void Older(IEnumerable<SolveEntry> page) { Changes(); foreach (SolveEntry row in page) { sums.PutOld(sums[Count] + StepSum.Of(row)); rows.PutOld(row); LineOf(row)?.PutOld(row); } }
    // These in the place of the newest ones, of which so many go.
    public void Newer(IReadOnlyList<SolveEntry> page, int go) { Changes(); for (; go > 0; go--) TakeNew(); for (int i = page.Count - 1; i >= 0; i--) Put(page[i]); }

    // Another way is shown, or the same one goes on upon another line: the rows above where the two part are sorted again.
    public void Sort(IReadOnlyDictionary<long, long> way, long begins)
    {
        long parts = begins == start ? long.MaxValue : -1;
        foreach (var (line, upto) in way) if (!passes.TryGetValue(line, out long had)) parts = Math.Min(parts, line - 1); else if (had != upto) parts = Math.Min(parts, Math.Min(had, upto));
        foreach (long line in passes.Keys) if (!way.ContainsKey(line)) parts = Math.Min(parts, line - 1);
        if (parts == long.MaxValue) return;
        Changes(); var again = new SolveEntry[From(parts)];
        for (int i = 0; i < again.Length; i++) { again[i] = rows[0]; TakeNew(); }
        (passes, start) = (way, begins);
        for (int i = again.Length - 1; i >= 0; i--) Put(again[i]);
    }
}

// The steps of the move history, from the newest one down and without a hole: what is not read yet is always the older rest. An entry keeps its
// number for good. Of its state only the newest ones change: an undo or a redo moves the head, a commit ends what could be redone. So after a commit
// one short page is read, and after an undo none. Whatever else changed the counts of the receipt is read again from the top.
internal sealed class SolveSteps
{
    private const int First = 50;
    private static readonly IReadOnlyDictionary<string, SolveAction> None = new Dictionary<string, SolveAction>();
    // What is under this number is not read yet; null: nothing is.
    private long? below = long.MaxValue;
    // Of the rows, those up to this number are as the host has them now.
    private long fresh = -1;
    // The newest pages that were read and do not stand in the rows yet: the last one without its rows, and the rows of all.
    private SolveHistoryPage? making;
    private readonly List<SolveEntry> made = new();
    private SolveMoment? doubted;
    private int tries, changes;
    private long last, older;

    public StepRows Rows { get; } = new();
    // How many pages were of use.
    public long Taken { get; private set; }
    public long Head { get; private set; }
    public int Cursor { get; private set; }
    public int Length { get; private set; }
    // Whether the newest page has to be read.
    public bool Due { get; private set; } = true;
    public SolveRefusal? Untold { get; private set; }
    // A jump that stopped on its way, as the newest page tells it.
    public SolveRollback? Stopped { get; private set; }
    public string? Reading { get; private set; }
    public bool Wants => Untold == null && (Due || below != null);
    public bool Whole => !Due && below == null;
    public int Count => Rows.Count;
    // How many of the older steps that an undo or a redo reaches are not read yet, and whether none is. A newer step that is on its way is none of these.
    public long Unread => Count == 0 ? Length : older;
    public bool Down => below == null;

    public static bool Live(SolveEntry entry) => entry.State is "applied" or "undone";
    public static bool Crosses(SolveEntry entry) => entry.Class is "jumble_on" or "jumble_off";
    // An entry that went to another step: by a return to a mark or a change of the line. It is no step of a way.
    public static bool Moves(SolveEntry entry) => entry.Class == "return" || entry.Row is SolveTree.SelectRow or SolveTree.OpenRow;

    // A row with the state that it has while the solver is at this step.
    public static SolveEntry Now(SolveEntry row, long head) => Live(row) && (row.Entry <= head ? "applied" : "undone") is var state && state != row.State ? row with { State = state } : row;

    public void Forget() { Rows.Clear(); (below, fresh, last, Head, Cursor, Length, Stopped, doubted) = (long.MaxValue, -1, 0, 0, 0, 0, null, null); Top(-1); }
    public void Fail(SolveRefusal why) { Forget(); (Due, Untold) = (false, why); }
    private void Top(long valid) { (Due, fresh, making, tries, Untold, Reading) = (true, Math.Min(Due ? fresh : long.MaxValue, valid), null, 0, null, null); changes++; }
    // The rows do not fit to what the host says: all are read again.
    public void Doubt() => Top(-1);

    // Each receipt. moved: the solve is at another moment now.
    public void Take(CommandReceipt receipt, bool moved)
    {
        bool follows = receipt.Sequence == last + 1, rolled = receipt.Row == SolveHistory.RollRow; last = receipt.Sequence;
        (int cursor, int length, long head) = (receipt.Moves.Cursor, receipt.Moves.Length, NextSteps.Target(receipt.Moves.Undo) ?? 0);
        (int cursorWas, int lengthWas, long headWas) = (Cursor, Length, Head); (Cursor, Length, Head) = (cursor, length, head);
        if (moved) { changes++; (Reading, making, tries) = (null, null, 0); }
        // The host forgets a jump that stopped with the next step, also where no page is read for it.
        if (!rolled && (cursor, length, head) != (cursorWas, lengthWas, headWas)) Stopped = null;
        long valid = Due ? fresh : long.MaxValue;
        // What could not be read is tried again when the solve is at another moment.
        if (!follows || moved && Untold != null) Top(-1);
        else if ((cursor, length, head) == (cursorWas, lengthWas, headWas)) { if (rolled) Top(long.MaxValue); }
        // Back or forward among the steps that are known. Their number says so, and where all of them are in, their count too.
        else if (length == lengthWas && (head == 0 ? cursor == 0 : head <= valid && Rows.IndexOf(head) is >= 0 and var at && Live(Rows[at])) && (Due || head < (below ?? 0) || Rows.Sum(0, Rows.From(head)).Steps == length - cursor)) { if (rolled) Top(long.MaxValue); }
        else if (cursor == cursorWas + 1 && length == cursor && (Count == 0 || head > Rows[0].Entry)) Top(headWas);
        else Top(-1);
    }

    // Reads one page: the newest ones until they meet what stands, and then the older rest. at: a reading of the present moment.
    public bool Step(ISolveReader reader, SolveMoment present, string? at)
    {
        if (!Due && (at ?? Reading) == null) Top(long.MaxValue);
        int before = changes; bool top = Due;
        SolveHistoryPage? after = top ? making : SolveTree.PageAt((at ?? Reading)!, below);
        SolveAnswer<SolveHistoryPage> answer = reader.Read(SolveRequests.History(false, top && making == null && fresh >= 0 ? First : SolveRequests.PageLimit, after), present);
        // A key that ended under the reading has a receipt of its own.
        if (changes != before) return false;
        SolveHistoryPage? page = answer is SolveTold<SolveHistoryPage> told ? top && making != null ? (making with { Entries = [] }).With(told.Value) : told.Value : null;
        // A step without its line has no place in the tree.
        if (page?.Entries.Any(entry => entry.Line == null) == true) page = null;
        if (page == null)
        {
            SolveRefusal why = (answer as SolveUntold<SolveHistoryPage>)?.Reason ?? new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable);
            making = null;
            if (why.Code == SolveRequests.Stale && ++tries < SolveList.Tries) { Reading = null; return false; }
            // Rows of an earlier state never stand for the present ones.
            if (top) { Rows.Clear(); below = long.MaxValue; }
            (Due, Untold) = (false, why);
            return true;
        }
        Reading = page.Reading; Taken++;
        IEnumerable<SolveEntry> kept = page.Entries.Select(entry => entry with { Actions = None, Witness = null });
        if (!top) { Rows.Older(kept); below = page.Next; }
        else
        {
            if (making == null) made.Clear();
            made.AddRange(kept);
            // They go on until they meet a row that stands as it was, or until the last page.
            if (Count > 0 && page.Next is { } end && end > fresh) { making = page; return false; }
            int stands = page.Next is { } next ? Rows.From(next - 1) : Count;
            if (stands == Count) below = page.Next;
            Rows.Newer(made, stands); made.Clear();
            (Due, making, fresh, Stopped) = (false, null, long.MaxValue, page.Rollback is { } left && left.Landed < left.Of ? left : null);
        }
        long all = Rows.Sum(0, Count).Steps; (tries, older) = (0, Math.Max(0, Length - all));
        if (all > Length || below == null && (all != Length || Length - Rows.Sum(0, Rows.From(Head)).Steps != Cursor))
        {
            if (doubted == present) { (Due, Untold) = (false, new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable)); return true; }
            doubted = present; Top(-1);
        }
        return true;
    }

    // Whether the rows reach down to this number. What is under them may be on the solver's own way or on another.
    public bool Reach(long entry) => !Due && entry >= (below ?? 0);

    // What an undo or a redo of each step up to this one does, 0 being the start. Null: it is none that they reach, or the rows do not reach it.
    // Plain: none of them went to another line.
    public (TreeWay Way, bool Plain)? Between(long entry)
    {
        if (!Reach(entry) || Head < (below ?? 0)) return null;
        int to = entry == 0 ? Count : Rows.IndexOf(entry), here = Rows.From(Head);
        if (to < 0 || entry != 0 && !Live(Rows[to])) return null;
        StepSum sum = Rows.Sum(Math.Min(to, here), Math.Max(to, here));
        return (new TreeWay(entry, to > here ? sum.Steps : 0, to > here ? 0 : sum.Steps, sum.Turns, sum.Crossings, [], true, null), sum.Moves == 0);
    }
}

// Stretch, Recording and Place stand in the lists beside the steps: a marked stretch, a recording of the older form and a marked place.
public enum TreeRowKind { Goal, NoGoal, Step, Fork, Unread, Start, Elsewhere, Stretch, Recording, Place }

// What a goal's row offers: to undo the goal as a whole, or else to go to its start.
public enum GoalOffer { None, Undo, Start }

// One row of the list. Key: goal/3, step/118, line/0, or none/goal/3 for the steps without a goal that follow those of goal 3. Depth 1 and more: on
// another line than the one that is shown. Why: why a goal is not undone as a whole. Late: after the place where the solver is. Marks are words, so no colour alone tells a line. Inside: a closed row has the chosen step in it.
public sealed record TreeRow(TreeRowKind Kind, string Key, int Depth, string Words, string Detail, IReadOnlyList<string> Marks, bool Here, bool Late, bool Chosen, bool Inside, bool Folded, SolveEntry? Entry = null, TreeGoal? Goal = null, TreeLine? Line = null, GoalOffer Offer = GoalOffer.None, string? Why = null);

// What the solver finds by a part of a name or of a note, in the order of the list. All: false while there are steps that are not read yet.
public sealed record TreeFound(IReadOnlyList<string> Keys, bool All);

// The field in which the solver writes a name: of a goal, a line or a stretch by its key, or of a new goal (null). Was: the name that it has now.
// Done: of a new goal, the words for when it is done, which may be empty.
public sealed record TreeField(string? Key, string Was, string Text, string Done = "");

// A line beside the shown way, for the time line. Its steps follow the place From one by one, and On is the one of these that it leaves, or -1 for the
// way itself. Read: how many of its steps are read.
public sealed record TreeSide(TreeLine Line, int On, long From, long Steps, int Read);

// Where a step stands on the time line: on the way (-1) or on a line beside it, and at which place.
public readonly record struct TreeSpot(int Side, long Place);

// The steps of a goal on the time line, by their places from 1 on. First is after Last where it has none here.
public sealed record TreeReach(TreeGoal Goal, long First, long Last);

// The way that is shown, with the goals on it, and what leaves it. It is made anew when a page comes or the solver goes somewhere, and not for a fold. It
// goes over the lines and the goals and not over the steps, and it is of the rows as they are now: once those change, a new one is made.
internal sealed class TreeWays
{
    // Steps: those of the line that are not on the way.
    internal sealed record Fork(TreeLine Line, int Depth, int At, StepLine Steps) { public string Key => Line.Key; }

    // Due: the newest rows are still to come.
    private readonly (StepRows Rows, int Edition, long Head, bool Due, bool Down, TreePage? Page, long? Shown, bool All) from;
    private readonly List<Fork> forks = new();
    private readonly Dictionary<long, int> forkOf = new();
    private readonly (int Low, int High)[] reach;
    // The lines of the way, each up to the step after which the way left it.
    private readonly Dictionary<long, long> passes = new();

    public StepRows Rows => from.Rows;
    public long Head => from.Head;
    // Whether no step of the solve is missing.
    public bool Whole { get; }
    // Whether every row of the history is read, also those of earlier solves.
    public bool Down => from.Down;
    // What the solve begins with: the number of its first action, or 0 for the start of the session. It is the place 0 and no step.
    public long Start { get; }
    // How many steps are of the solves before this one and after it, which only an undo or a redo reaches.
    public int Earlier { get; }
    public int Later { get; }
    // The steps of the way by their places on it, from the newest one on.
    public StepLine Way { get; } = StepLine.None;
    public IReadOnlyList<Fork> Forks => forks;
    public TreeGoal[] Goals { get; }
    // The last step that the way of the shown line has together with the way to where the solver is.
    public long Meets { get; }
    // The step at which the solver stands. It is the one that they are at, or where they only opened a line, the one that they opened it after. Null
    // while the rows that say which of the two it is are not read.
    public long? Stand { get; }

    public static TreeWays Of(TreeWays? had, SolveSteps steps, TreePage? page, long? shown, bool all) => (steps.Rows, steps.Rows.Edition, steps.Head, steps.Due, steps.Down, page, shown, all) is var from && had != null && had.from.Equals(from) ? had : new(from);

    private TreeWays((StepRows Rows, int Edition, long Head, bool Due, bool Down, TreePage? Page, long? Shown, bool All) from)
    {
        this.from = from; Goals = from.Page?.Goals.ToArray() ?? []; Meets = from.Head; reach = new (int, int)[Goals.Length];
        if (from.Page is { } page && page.Line(from.Shown) is { } line)
        {
            // The way of a line: its own steps, and those of the older lines up to where it left each.
            long limit = long.MaxValue;
            for (TreeLine? one = line; one != null; one = page.Line(one.Leaves?.Line)) { Start = one.Line; passes[one.Line] = limit; limit = Math.Min(limit, one.Leaves?.Step ?? 0); }
            Rows.Sort(passes, Start); this.from.Edition = Rows.Edition; Way = Rows.Way;
            foreach (var (number, own) in Rows.Lines) if (page.Line(number) == null) { if (number < page.Lines[0].Line) Earlier += own.Count; else Later += own.Count; }
            Lines(page, line); Meets = MeetsOf(page); Stand = StandOf(page);
            Whole = Down || Rows.Count > 0 && Rows[Rows.Count - 1].Entry <= Start;
        }
        // The goal of a step is the one that was open when its turns were made; a step back inside one belongs with that one.
        for (int goal = 0; goal < Goals.Length; goal++) reach[goal] = Way.Reach(Goals[goal]);
    }

    public Fork? ForkOf(long step) => Rows.IndexOf(step) is >= 0 and var at && At(Rows[at].Line!.Value) is >= 0 and var fork && forks[fork].Steps.PlaceOf(step) >= 0 ? forks[fork] : null;
    // Which fork a line is, or -1.
    public int At(long line) => forkOf.GetValueOrDefault(line, -1);
    public int GoalOf(long step) => PlaceOf(step) is { } at ? Array.FindIndex(reach, one => at >= one.Low && at < one.High) : -1;
    public (int Low, int High) Reach(int goal) => reach[goal];

    // The places on the way, from the newest step on.
    public int? PlaceOf(long step) => Way.PlaceOf(step) is >= 0 and var at ? at : null;
    public long StepAt(int place) => Way[place].Entry;

    // What a goal has on the way, and on each line beside it. On the way the rows are counted. The engine counts by line, so where the way leaves a line
    // inside the goal it does not say what is on which side; and of a step that a step back took the place of, it has only that one. Its numbers stand till
    // the rows are read, the newest and down to the goal's first step, and where they do not say it either: null.
    public ((long Steps, long Turns) Here, IReadOnlyList<(long Line, long Steps, long Turns)> Beside)? CountOf(TreeGoal goal)
    {
        bool Parts(TreeSpan on) => passes.TryGetValue(on.Line, out long upto) && on.Last > upto;
        bool read = !from.Due && (Whole || Rows.Count > 0 && Rows[Rows.Count - 1].Entry <= goal.From + 1); if (!read && goal.On.Any(Parts)) return null;
        (long Steps, long Turns) here = (0, 0); var beside = new List<(long, long, long)>();
        foreach (TreeSpan on in goal.On)
        {
            if (!passes.ContainsKey(on.Line)) { beside.Add((on.Line, on.Steps, on.Turns)); continue; }
            here = (here.Steps + on.Steps, here.Turns + on.Turns);
            if (Parts(on) && Rows.Beside(on.Line) is var own && own.Reach(goal) is var (low, high) && own.Counted(low, high) is { Steps: > 0 } rest) beside.Add((on.Line, rest.Steps, rest.Turns));
        }
        if (read) { (int low, int high) = Way.Reach(goal); here = Way.Counted(low, high); }
        return (here, beside);
    }

    // Every other line leaves the way at one place, by itself or with the line that it leaves. Each stands below that one, or where that one has no
    // row, below the next one that has.
    private void Lines(TreePage page, TreeLine shown)
    {
        var roots = new List<(TreeLine Line, int At)>(); var on = new Dictionary<long, List<TreeLine>>();
        foreach (TreeLine one in page.Lines)
        {
            if (one == shown) continue;
            if (passes.TryGetValue(one.Line, out long upto)) roots.Add((one, Way.From(upto)));
            else if (one.Leaves is not { } from) roots.Add((one, Way.Count));
            else if (passes.TryGetValue(from.Line, out long left) && from.Step <= left) roots.Add((one, Way.From(from.Step)));
            else if (on.TryGetValue(from.Line, out var others)) others.Add(one);
            else on[from.Line] = [one];
        }
        roots.Sort((one, other) => (one.At, -one.Line.Line).CompareTo((other.At, -other.Line.Line)));
        var next = new Stack<(TreeLine Line, int Depth)>();
        foreach (var (root, at) in roots)
        {
            next.Push((root, 0));
            while (next.TryPop(out var top))
            {
                var (one, depth) = top;
                // A line of which the way has every step needs no row, unless it is one that the solver looks for: where they are, the one that counts, or a named one.
                if ((from.All || !one.Dropped) && (one.Line == page.Stands || one.Line == page.Current.Line || one.Name != null || !(passes.TryGetValue(one.Line, out long upto) && one.Head <= upto)))
                {
                    forkOf[one.Line] = forks.Count; forks.Add(new Fork(one, depth++, at, Rows.Beside(one.Line)));
                }
                if (on.TryGetValue(one.Line, out var others)) for (int i = others.Count - 1; i >= 0; i--) next.Push((others[i], depth));
            }
        }
    }

    private long MeetsOf(TreePage page)
    {
        long step = page.Current.Step, upto;
        for (TreeLine? line = page.Line(page.Current.Line); line != null && !passes.TryGetValue(line.Line, out upto); line = page.Line(line.Leaves?.Line)) step = line.Leaves?.Step ?? 0;
        return passes.TryGetValue(page.Current.Line, out upto) ? Math.Min(step, upto) : step;
    }

    // An act that only opened a line is no step: the solver stands where they did that. The line says after which step its way left the older one,
    // and where the first thing on it was a step back inside an older step, that is the one before that step.
    private long? StandOf(TreePage page)
    {
        long step = page.Current.Step;
        while (page.Line(step) is { Leaves: { } left })
        {
            int at = Rows.IndexOf(step);
            // Its row is still to come, or there is none.
            if (at < 0) return Rows.Count > 0 && step < Rows[0].Entry && (Down || step > Rows[Rows.Count - 1].Entry) ? step : null;
            if (!SolveSteps.Moves(Rows[at])) return step;
            SolveEntry? first = Way.From(step) is > 0 and var above && Way[above - 1].Line == step ? Way[above - 1] : Rows.Beside(step) is { Count: > 0 } own ? own[own.Count - 1] : null;
            // The first thing on the line may be among the rows that are still to come.
            if (first == null && from.Due) return null;
            if (first?.Partial is not { Entry: var inside } || inside >= step) { step = left.Step; continue; }
            while (++at < Rows.Count && Rows[at].Entry >= inside && StepLine.Made(Rows[at]) != inside) { }
            if (at == Rows.Count && !Down) return null;
            step = at < Rows.Count && Rows[at].Entry >= inside ? Rows[at].Entry : left.Step;
        }
        return step;
    }
}

// Which row stands where. It is made anew when one of these is or a row is opened, and only looked up while it is drawn. Steps that follow each other are
// one part, so it goes over the heads and the lines and not over the steps.
internal sealed class TreeLayout
{
    // First: its first row. At: of a goal its place, and of steps without one the place of the goal before them, from 1 on, or 0 for the first ones; of a
    // line and of its steps the fork, and of steps of the way -1. From: the place of its first step.
    private readonly record struct Part(int First, TreeRowKind Kind, int At, int From = 0);

    private readonly List<Part> parts = new();
    private readonly Dictionary<string, int> named = new(StringComparer.Ordinal);
    private readonly int[] hidden;
    // From this place on the steps of the way begin at this row, or are all folded into it. And by a fork, its row or the one that it is folded into.
    private readonly List<(int From, int Row, bool Folded)> runs = new();
    private readonly (int Row, bool Open)[] lines;

    public TreeWays Ways { get; }
    public int Count { get; private set; }

    // folded: whether the head with this key is closed; the goal is null for steps without one. opened: whether the steps of another line are listed.
    public TreeLayout(TreeWays ways, Func<string, TreeGoal?, bool> folded, Func<string, bool> opened)
    {
        int goals = ways.Goals.Length;
        Ways = ways; (hidden, lines) = (new int[2 * goals + 1], new (int, bool)[ways.Forks.Count]);
        int next = 0, fork = 0;
        int Add(TreeRowKind kind, int at, int rows = 1, int from = 0) { int first = Count; if (rows > 0) parts.Add(new(first, kind, at, from)); Count += rows; return first; }
        void Forks(int upto, int folds)
        {
            for (; fork < ways.Forks.Count && ways.Forks[fork].At <= upto; fork++)
            {
                TreeWays.Fork one = ways.Forks[fork]; bool open = folds < 0 && opened(one.Key);
                int row = named[one.Key] = folds >= 0 ? folds : Add(TreeRowKind.Fork, fork); lines[fork] = (row, open);
                if (open) Add(TreeRowKind.Step, fork, one.Steps.Count);
            }
        }
        void Shows(int upto)
        {
            while (next < upto)
            {
                Forks(next, -1); int end = fork < ways.Forks.Count ? Math.Min(upto, ways.Forks[fork].At) : upto;
                runs.Add((next, Add(TreeRowKind.Step, -1, end - next, next), false)); next = end;
            }
        }
        void Head(TreeRowKind kind, int at, TreeGoal? goal, int high)
        {
            int had = fork; string key = KeyOf(kind, at, 0); int head = named[key] = Add(kind, at);
            if (!folded(key, goal)) { Shows(high); return; }
            if (high <= next) return;
            Forks(high - 1, head); hidden[HeadOf(kind, at)] = fork - had;
            runs.Add((next, head, true)); next = high;
        }
        // Steps without a goal have a head of their own once the solve has goals, so that none looks like a part of the one above it.
        void Loose(int at, int high) { if (goals == 0) Shows(high); else if (high > next) Head(TreeRowKind.NoGoal, at, null, high); }
        if (ways.Later > 0) Add(TreeRowKind.Elsewhere, 1);
        for (int goal = goals - 1; goal >= 0; goal--) { (int low, int high) = ways.Reach(goal); Loose(goal + 1, low); Head(TreeRowKind.Goal, goal, ways.Goals[goal], high); }
        Loose(0, ways.Way.Count); Forks(int.MaxValue, -1);
        if (ways.Whole) named[SolveTree.StepKey(ways.Start)] = Add(TreeRowKind.Start, 0);
        if (!ways.Down) Add(TreeRowKind.Unread, 0); else if (ways.Earlier > 0) Add(TreeRowKind.Elsewhere, 0);
    }

    private int HeadOf(TreeRowKind kind, int at) => kind == TreeRowKind.Goal ? at : Ways.Goals.Length + at;
    private int PartOf(int row) { int low = 0, high = parts.Count; while (high - low > 1) { int middle = (low + high) / 2; if (parts[middle].First <= row) low = middle; else high = middle; } return low; }

    // The row of a key, or of what it is folded into; -1 where there is none.
    public int RowOf(string key)
    {
        if (named.TryGetValue(key, out int row)) return row;
        if (SolveTree.StepOf(key) is not { } step) return -1;
        if (Ways.PlaceOf(step) is { } place)
        {
            int low = 0, high = runs.Count; while (high - low > 1) { int middle = (low + high) / 2; if (runs[middle].From <= place) low = middle; else high = middle; }
            return runs[low] is { Folded: false } run ? run.Row + place - run.From : runs[low].Row;
        }
        if (Ways.Rows.IndexOf(step) is not (>= 0 and var at) || Ways.At(Ways.Rows[at].Line!.Value) is not (>= 0 and var fork) || Ways.Forks[fork].Steps.PlaceOf(step) is not (>= 0 and var own)) return -1;
        return lines[fork] is { Open: true } line ? line.Row + 1 + own : lines[fork].Row;
    }

    public bool Shows(string key) => RowOf(key) is >= 0 and var row && KeyOf(row) == key;
    public string KeyOf(int row) => parts[PartOf(row)] is var part ? KeyOf(part.Kind, part.At, part.From + row - part.First) : "";
    private string KeyOf(TreeRowKind kind, int at, int step) => kind switch
    {
        TreeRowKind.Goal => Ways.Goals[at].Key, TreeRowKind.NoGoal => SolveTree.LooseKey(at == 0 ? null : Ways.Goals[at - 1]), TreeRowKind.Fork => Ways.Forks[at].Key,
        TreeRowKind.Step => SolveTree.StepKey(StepsOf(at)[step].Entry), TreeRowKind.Start => SolveTree.StepKey(Ways.Start), TreeRowKind.Elsewhere => at == 0 ? "solves/before" : "solves/after", _ => "unread",
    };
    private StepLine StepsOf(int at) => at < 0 ? Ways.Way : Ways.Forks[at].Steps;
    public (TreeRowKind Kind, SolveEntry? Entry, int Goal, TreeWays.Fork? Fork) At(int row) => parts[PartOf(row)] switch
    {
        { Kind: TreeRowKind.Goal, At: var goal } => (TreeRowKind.Goal, null, goal, null), { Kind: TreeRowKind.Fork, At: var fork } => (TreeRowKind.Fork, null, -1, Ways.Forks[fork]),
        { Kind: TreeRowKind.Step } steps => (TreeRowKind.Step, SolveSteps.Now(StepsOf(steps.At)[steps.From + row - steps.First], Ways.Head), -1, steps.At < 0 ? null : Ways.Forks[steps.At]), var one => (one.Kind, null, one.At, null),
    };
    // How many lines are in a closed head.
    public int Hidden(int row) => parts[PartOf(row)] is var part ? hidden[HeadOf(part.Kind, part.At)] : 0;
    // The steps of the way under a head without a goal.
    public (int Low, int High) Loose(int at) => (at == Ways.Goals.Length ? 0 : Ways.Reach(at).High, at == 0 ? Ways.Way.Count : Ways.Reach(at - 1).Low);

    // The rows by which a list that is made after this one finds its place again: some from this one on and then the first ones of some parts, since the
    // steps of a part go together. They are kept by their keys, as the rows of this list end with it.
    public void Hold(int row, List<(string Key, int Row)> held)
    {
        const int some = 32; int part = PartOf(row);
        for (int to = Math.Min(Count, row + some); row < to; row++) held.Add((KeyOf(row), row));
        for (int to = Math.Min(parts.Count, part + some); part < to; part++) if (parts[part].First >= row) held.Add((KeyOf(parts[part].First), parts[part].First));
    }
}

// The tree of the open solve: what is shown, the choice, and the acts. Each act goes to the host as the solver pressed it, for the solve that they saw.
// What goes to another step is asked first, with its turns. The chosen step, the folds and the place in the list are kept by their numbers.
public sealed class SolveTree
{
    public const string BeginRow = "solve.goal.begin", NameRow = "solve.goal.name", EndRow = "solve.goal.end";
    public const string OpenRow = "session.branch.open", SelectRow = "session.branch.select", LineNameRow = "session.branch.name", TakeRow = "session.branch.take", DropRow = "session.branch.drop";
    public const string StretchRow = "recording.stretch.set", RollRow = SolveHistory.RollRow;
    // How many readings that brought nothing, or that the solve ran away from, a press waits for. Those that bring something end by themselves.
    private const int Most = 12;

    // steps: the act needs the steps too, and not the lines, goals and stretches alone.
    private sealed record Asking(PressQuestion Question, string Row, bool Steps, Action Act, bool Drawn = false);

    private readonly IRailHost host;
    private readonly Func<string, string?> label;
    private readonly TreeReading plan = new();
    private readonly SolveSteps steps = new();
    private readonly Dictionary<string, bool> folds = new(StringComparer.Ordinal);
    private readonly HashSet<string> opened = new(StringComparer.Ordinal);
    private readonly Dictionary<long, SolveAnswer<TreeWay>> ways = new();
    private readonly Dictionary<long, string> said = new(), notes = new();
    // What is listed. It is due once something changed, and made when it is asked for, so what nobody sees costs nothing. held: till then the rows by
    // which the list finds its place again, as they stood.
    private TreeLayout layout = null!;
    private bool due = true;
    private readonly List<(string Key, int Row)> held = new();
    private SolveMoment? present;
    private string? reading, over;
    private long? looks, seeks;
    private bool hidden, follows = true;
    private Asking? asked;

    // label: a row's display name, for the words of a step.
    public SolveTree(IRailHost host, Func<string, string?>? label = null) { (this.host, this.label) = (host, label ?? (_ => null)); steps.Rows.Changing = Hold; }

    public event Action? Changed;

    internal static string LineKey(long line) => "line/" + TreeWords.Number(line);
    private const string Loose = "none/";
    // The steps without a goal that follow those of this one, or the first ones of the solve.
    internal static string LooseKey(TreeGoal? after) => Loose + (after?.Key ?? "first");
    public static string StepKey(long step) => "step/" + TreeWords.Number(step);
    public static long? StepOf(string? key) => key?.StartsWith("step/", StringComparison.Ordinal) == true && long.TryParse(key.AsSpan(5), NumberStyles.None, CultureInfo.InvariantCulture, out long step) ? step : null;
    private static long? LineOf(string? key) => key?.StartsWith("line/", StringComparison.Ordinal) == true && long.TryParse(key.AsSpan(5), NumberStyles.None, CultureInfo.InvariantCulture, out long line) ? line : null;
    internal static SolveHistoryPage PageAt(string reading, long? next = null) => new(false, null, [], next, 0, null, Nothing, Nothing, null, null, null, reading);
    private static readonly SolveAction Nothing = new(null, null, false, null, new SolveRefusal("", SolveAction.NotNow));

    // ----- what is there -----

    // Both parts come with the first step.
    public bool Filled => steps.Length > 0 || steps.Count > 0 || plan.Shown is { Goals.Count: > 0 };
    // Whether a part of it is still to be read, for who reads something beside it.
    public bool Reading => present != null && (plan.Wants || steps.Wants);
    public SolveMoment? Present => present;
    // The reading that the rows are of, with which the host is asked about one of them.
    public string? ReadingOf => reading;
    // Whether what is shown is of an earlier state, or a part of it is on its way.
    public bool Stale => present != null && (plan.Wants && plan.Shown != null || steps.Due && steps.Count > 0);
    public string? Note => present == null ? SessionRows.NoSession : steps.Untold is { } steps_ ? SolveHistoryWords.Failed(steps_) : plan.Untold is { } goals ? TreeWords.TreeUnread + goals.Why : steps.Due && steps.Count == 0 ? SolveHistoryWords.Reading
        : Stale ? SolveRail.EarlierState : null;
    public string? Stopped => steps.Stopped is { } left ? SolveHistoryWords.Stopped(left) : null;

    public IReadOnlyList<TreeLine> Lines => plan.Shown?.Lines ?? [];
    public IReadOnlyList<TreeGoal> Goals => plan.Shown?.Goals ?? [];
    public IReadOnlyList<TreeStretch> Stretches => plan.Shown?.Stretches ?? [];
    public TreeGoal? Open => Goals.FirstOrDefault(goal => goal.Open);
    // Two lines that are never mixed up: the one on which the solver is, and the one that counts. Null while the host does not say.
    public long? HereLine => plan.Shown?.Current.Line;
    public long? CountsLine => plan.Shown?.Stands;
    // The step at which the solver stands. Null: it is not known yet, since they may only have opened a line, which the history alone tells.
    public long? Here => plan.Shown == null ? null : Ways.Stand;
    // What the solve begins with, as a step that the solver can go to: a scramble or a reset, or 0 for the start of the session.
    public long Start => Ways.Start;
    // Whether the goals are known, for the part that commits (D01.66), which names the open one. Without that no goal is open and none is missing.
    public bool Knows => plan.Shown != null;
    // The line whose way is shown: the solver's own, or the one that they look at.
    public long? ShownLine => plan.Shown?.Line(looks)?.Line ?? HereLine;
    // How many lines are hidden, which the head of the list says.
    public int HiddenLines => Lines.Count(line => line.Dropped);
    public string HiddenWords => HiddenLines == 0 ? "" : TreeWords.Number(HiddenLines) + " " + TreeWords.Hidden;
    public bool ShowsHidden => hidden;
    // The closed locks that held the last way that was asked for. They light up.
    public IReadOnlyList<LockTouch> Held { get; private set; } = [];

    // ----- the solve -----

    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        if (now == null || now.Opening != was?.Opening) Forget();
        present = now;
        if (now == null) { var why = new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable); plan.Fail(why); steps.Fail(why); Redraw(); return; }
        // What was asked, and how far a step is, was of the state before.
        if (now != was) { (reading, asked, Held) = (null, null, []); ways.Clear(); plan.Due(); }
        steps.Take(receipt, now != was);
        if (now != was || steps.Due) Redraw();
    }

    public void Close() { Forget(); Redraw(); }

    private void Forget()
    {
        (Field, present, reading, asked, Held, looks, seeks, Chosen, Dragged, hidden, over, top, follows) = (null, null, null, null, [], null, null, null, null, false, null, 0, true);
        folds.Clear(); opened.Clear(); ways.Clear(); said.Clear(); notes.Clear(); plan.Forget(); steps.Forget(); held.Clear(); due = true;
    }

    // Once a frame, after it was drawn: at most one reading, and none while a turn moves or a key is on its way (waits) or the parts are out of
    // sight (seen). The older steps come in page by page, and till then the last row says that they are missing. goal: the part that commits is in
    // sight and names the open goal, for which the steps are not read.
    public void Step(bool seen, bool waits, bool goal = false)
    {
        if (!seen)
        {
            if (goal && !waits && plan.Wants && present is { } now && Reads(now)) Redraw();
            return;
        }
        if (asked is { Drawn: false } question) asked = question with { Drawn = true };
        if (waits || present is not { } at) return;
        if (plan.Wants || steps.Wants) { if (Reads(at)) Redraw(); return; }
        if ((Dragged ?? StepOf(Chosen)) is not { } step || step == Here || ways.ContainsKey(step) || steps.Between(step) is { Plain: true }) return;
        Way(step, at); Safe.Raise(Changed);
    }

    private bool Reads(SolveMoment at)
    {
        bool other;
        if (plan.Wants) { other = plan.Step(host, at); if (present == at && plan is { Wants: false, Shown: { } page }) reading = page.Reading; }
        else { other = steps.Step(host, at, reading); if (present == at) reading = steps.Reading ?? reading; }
        // What was drawn since the receipt is of the older one.
        if (other) Hold();
        if (other && seeks is { } step && present == at) Reveal(step);
        return other;
    }

    // How far a step is, as the engine counts it; or why it does not say.
    private SolveAnswer<TreeWay> Way(long step, SolveMoment at)
    {
        if (ways.TryGetValue(step, out var known)) return known;
        SolveAnswer<TreeWay> told = host.Read(TreeRequests.Way(step), at);
        return present == at ? ways[step] = told : told;
    }

    // ----- what is shown -----

    private TreeLayout Made() => new(TreeWays.Of(layout?.Ways, steps, plan.Shown, ShownLine, hidden), Folded, opened.Contains);
    private TreeLayout Laid
    {
        get
        {
            if (!due) return layout;
            layout = Made(); due = false;
            foreach (var (key, row) in held) if (layout.RowOf(key) is >= 0 and var now) { top = Math.Max(0, top + now - row); break; }
            held.Clear();
            return layout;
        }
    }
    private TreeWays Ways => Laid.Ways;

    // The list is due. What the pointer is on stays under it, whatever came above it; away from the pointer the list stays at the newest step or,
    // where the solver went down in it, at the row at its top.
    private void Hold()
    {
        if (due) return;
        due = true;
        if ((over != null ? layout.RowOf(over) : follows ? -1 : Math.Min((int)top, layout.Count - 1)) is >= 0 and var from) layout.Hold(from, held);
    }

    private void Redraw() { Hold(); Safe.Raise(Changed); }

    // The row at the top of the list, in rows. It may be beyond what fills the list while the pointer is on a row of it.
    public double Top { get { _ = Laid; return top; } }
    private double top;
    public void Scroll(double to) { _ = Laid; top = Math.Max(0, to); follows = top == 0; }
    // The row under the pointer, or null once it left the list.
    public void Over(string? key)
    {
        if (over == key) return;
        _ = Laid; over = key;
        if (key == null && follows && top != 0) { top = 0; Safe.Raise(Changed); }
    }

    public int Count => Laid.Count;
    public IReadOnlyList<TreeRow> Range(int first, int count) => Enumerable.Range(Math.Max(0, first), Math.Max(0, Math.Min(count, Laid.Count - Math.Max(0, first)))).Select(Row).ToArray();
    // The row of a key, or the closed one that it is in; -1 where there is none.
    public int RowOf(string key) => Laid.RowOf(key);

    private TreeRow Row(int row)
    {
        var (kind, entry, goal, fork) = Laid.At(row); string key = Laid.KeyOf(row); bool chosen = key == Chosen;
        bool inside = !chosen && Chosen != null && kind is TreeRowKind.Goal or TreeRowKind.NoGoal or TreeRowKind.Fork && Laid.RowOf(Chosen!) == row;
        switch (kind)
        {
            case TreeRowKind.Goal:
                TreeGoal of = Ways.Goals[goal]; return new(kind, key, 0, of.Name, With(CountsOf(of), row), [.. of.Open ? [TreeWords.Open] : Array.Empty<string>(), .. Within(row)], Within(row).Contains(TreeWords.Here), false, chosen, inside, Folded(of), Goal: of, Offer: Offers(of), Why: WhyNoUndo(of));
            case TreeRowKind.NoGoal:
                return new(kind, key, 0, TreeWords.NoGoalHead, With(LooseWords(goal), row), Within(row), Within(row).Contains(TreeWords.Here), false, chosen, inside, Folded(key, null));
            case TreeRowKind.Fork:
                TreeLine line = fork!.Line; bool missing = !Ways.Down && steps.Count > 0 && line.Line < steps.Rows[steps.Count - 1].Entry;
                return new(kind, key, fork.Depth + 1, line.Called, TreeWords.Counted(line.Steps, line.Turns) + (missing && opened.Contains(key) ? " \u00b7 " + TreeWords.RestUnread : ""), Marks(line), Holds(line, row), true, chosen, inside, !opened.Contains(key), Line: line);
            case TreeRowKind.Step:
                bool here = entry!.Entry == Here;
                return new(kind, key, fork == null ? 0 : fork.Depth + 1, SolveHistoryWords.Name(entry, label), TreeWords.Number(entry.Entry), here ? [TreeWords.Here] : [], here, fork != null || entry.Entry > Ways.Meets, chosen, false, false, entry);
            case TreeRowKind.Start:
                // A scramble or a reset is the start of its solve, and its row says which it was.
                bool begins = Here == Ways.Start; SolveEntry? with = steps.Rows.IndexOf(Ways.Start) is >= 0 and var first ? SolveSteps.Now(steps.Rows[first], Ways.Head) : null;
                return new(kind, key, 0, with == null ? SolveHistoryWords.Start : TreeWords.StartOfSolve, with == null ? "" : SolveHistoryWords.Name(with, label) + (SolveHistoryWords.Origin(with.Origin) is { } from ? " \u00b7 " + from : ""), begins ? [TreeWords.Here] : [], begins, false, chosen, false, false, with);
            case TreeRowKind.Elsewhere:
                return new(kind, key, 0, goal == 0 ? TreeWords.Before(Ways.Earlier) : TreeWords.After(Ways.Later), "", [], false, goal != 0, false, false, false);
            default:
                return new(kind, key, 0, steps.Unread > 0 ? TreeWords.Unread(steps.Unread) : TreeWords.RestUnread, "", [], false, false, false, false, false);
        }
    }

    // The row of a goal, a line, a stretch or a step by itself, for a list that is not the tree: what was found, and the stretches.
    public TreeRow? Brief(string key)
    {
        bool chosen = key == Chosen;
        if (Goals.FirstOrDefault(one => one.Key == key) is { } goal) return new(TreeRowKind.Goal, key, 0, goal.Name, CountsOf(goal), goal.Open ? [TreeWords.Open] : [], false, false, chosen, false, false, Goal: goal, Offer: Offers(goal), Why: WhyNoUndo(goal));
        if (LineFor(key) is { } line) return new(TreeRowKind.Fork, key, 0, line.Called, TreeWords.Counted(line.Steps, line.Turns), Marks(line), line.Line == HereLine, false, chosen, false, false, Line: line);
        if (Stretches.FirstOrDefault(one => one.Key == key) is { } stretch) return new(TreeRowKind.Stretch, key, 0, stretch.Called, SolveHistory.Counted(stretch.Turns, "turn"), stretch.Line == ShownLine ? [] : ["on " + (plan.Shown?.Line(stretch.Line)?.Called ?? TreeWords.Line(stretch.Line))], false, false, chosen, false, false);
        if (StepOf(key) is { } step && EntryOf(step) is { } entry) return new(TreeRowKind.Step, key, 0, SolveHistoryWords.Name(entry, label), TreeWords.Number(step), step == Here ? [TreeWords.Here] : [], step == Here, Ways.PlaceOf(step) == null || step > Ways.Meets, chosen, false, false, entry);
        return null;
    }

    private IReadOnlyList<string> Marks(TreeLine line) => new[] { line.Line == HereLine ? TreeWords.Here : null, line.Line == CountsLine ? TreeWords.Counts : null, line.Dropped ? TreeWords.Hidden : null }.OfType<string>().ToArray();
    // Whether a closed row of a line has the place where the solver is.
    private bool Holds(TreeLine line, int row) => line.Line == HereLine && !opened.Contains(line.Key) && (Here is not { } step || Laid.RowOf(StepKey(step)) is var at && (at == row || at < 0));
    // What a closed head has in it: where the solver is and the line that counts are always in sight.
    private IReadOnlyList<string> Within(int row)
    {
        bool In(string? key) => key != null && Laid.RowOf(key) == row;
        return new[] { Here is { } step && In(StepKey(step)) || HereLine is { } here && In(LineKey(here)) ? TreeWords.Here : null, CountsLine is { } counts && In(LineKey(counts)) ? TreeWords.Counts : null }.OfType<string>().ToArray();
    }
    // The words of the line that is shown, for the head of the list.
    public IReadOnlyList<string> ShownMarks => plan.Shown?.Line(ShownLine) is { } line ? Marks(line) : [];

    // What a goal has on the way that is shown, and then on each other line by its name, since a count is of its line.
    public string CountsOf(TreeGoal goal)
    {
        // While the rows that decide it are not read, a part is not said to be all.
        if (Ways.CountOf(goal) is not var (here, other)) return "";
        if (here.Steps == 0 && other.Count == 0) return goal.Open ? TreeWords.NoStepYet : TreeWords.NoStep;
        return string.Join(" \u00b7 ", (here.Steps == 0 ? [] : new[] { TreeWords.Counted(here.Steps, here.Turns) })
            .Concat(other.Select(on => TreeWords.Counted(on.Steps, on.Turns) + " on " + (plan.Shown?.Line(on.Line)?.Called ?? TreeWords.Line(on.Line)))));
    }

    // With the lines that are out of sight in a closed head.
    private string With(string counts, int row) => Laid.Hidden(row) is not (> 0 and var lines) ? counts : (counts.Length == 0 ? "" : counts + " \u00b7 ") + SolveHistory.Counted(lines, "line") + " in it";

    // What the steps without a goal have, as the engine counts a goal.
    private string LooseWords(int at)
    {
        (int low, int high) = Laid.Loose(at); if (high == Ways.Way.Count && !Ways.Whole) return "";
        var (count, turns) = Ways.Way.Counted(low, high);
        return TreeWords.Counted(count, turns);
    }

    // What the row of a goal offers. Where the goal has no step on the shown way there is nowhere to go.
    public GoalOffer Offers(TreeGoal goal) => goal.Undo != null ? GoalOffer.Undo : Array.FindIndex(Ways.Goals, one => one.Key == goal.Key) is >= 0 and var at && Ways.Reach(at) is var (low, high) && high > low ? GoalOffer.Start : GoalOffer.None;

    // Why a goal is not undone as a whole, or null where it can be.
    public static string? WhyNoUndo(TreeGoal goal) => goal.Undo != null ? null : goal.Later is { } later ? $"Step {TreeWords.Number(later)} follows it." : goal.Why;

    // Finished goals are closed and an open one is open, until the solver says otherwise of one.
    public bool Folded(TreeGoal goal) => Folded(goal.Key, goal);
    private bool Folded(string key, TreeGoal? goal) => folds.TryGetValue(key, out bool folded) ? folded : goal is { Open: false };

    // Opens or closes a goal, the steps without one, or another line in the list.
    public void Toggle(string key)
    {
        if (Goals.FirstOrDefault(goal => goal.Key == key) is { } one) folds[key] = !Folded(one);
        else if (key.StartsWith(Loose, StringComparison.Ordinal)) folds[key] = !Folded(key, null);
        else if (!opened.Remove(key)) opened.Add(key);
        Redraw();
    }

    // Left and Right on the chosen row: they close and open a head. Left on a step goes to the head that it stands under. False: the row has nothing to
    // close or open, and the key is not used.
    public bool Fold(bool close)
    {
        if (Chosen is not { } key || Laid.RowOf(key) is not (>= 0 and var row) || Laid.KeyOf(row) != key) return false;
        bool head = Laid.At(row).Kind is TreeRowKind.Goal or TreeRowKind.NoGoal or TreeRowKind.Fork;
        if (head && Row(row).Folded != close) { Toggle(key); return true; }
        if (!close || Laid.At(row) is not { Kind: TreeRowKind.Step, Fork: var fork }) return false;
        while (--row >= 0) if (Laid.At(row) is var above && (fork == null ? above.Kind is TreeRowKind.Goal or TreeRowKind.NoGoal : above.Kind == TreeRowKind.Fork)) { Choose(Laid.KeyOf(row)); return true; }
        return false;
    }

    public void ShowHidden(bool show) { if (hidden == show) return; hidden = show; Redraw(); }
    // Shows the way of another line, or the solver's own again (null). It goes nowhere.
    public void Look(long? line) { looks = line == HereLine ? null : line; Redraw(); }

    // ----- the choice -----

    // The chosen row by its key, which the time line and the list share.
    public string? Chosen { get; private set; }
    public void Choose(string? key) { seeks = null; if (Chosen == key) return; (Chosen, Held) = (key, []); Safe.Raise(Changed); }
    public void Choose(long step) => Choose(StepKey(step));

    // Arrows in the list: the next row that is shown.
    public void Move(int rows)
    {
        bool Said(int row) => Laid.At(row).Kind is TreeRowKind.Unread or TreeRowKind.Elsewhere;
        int first = 0, last = Laid.Count - 1; while (first <= last && Said(first)) first++; while (last >= first && Said(last)) last--;
        if (last < first) return;
        int now = Chosen == null ? -1 : Laid.RowOf(Chosen), to = now >= 0 ? Math.Clamp(now + rows, first, last) : Here is { } here ? Laid.RowOf(StepKey(here)) : -1;
        if (to >= 0) Choose(Laid.KeyOf(to));
    }

    // Arrows on the time line: the next step of the way, whatever is folded. Forward is later.
    public void Walk(int forward)
    {
        if (Ways.Way.Count == 0) return;
        int now = StepOf(Chosen) is { } step && (step == Ways.Start ? Ways.Way.Count : Ways.PlaceOf(step)) is { } at ? at : Here is not { } here ? -1 : here == Ways.Start ? Ways.Way.Count : Ways.PlaceOf(here) ?? 0, to = Math.Clamp(now - forward, 0, Ways.Whole ? Ways.Way.Count : Ways.Way.Count - 1);
        if (now < 0) return;
        Choose(to == Ways.Way.Count ? Ways.Start : Ways.StepAt(to));
    }

    // Looks a step up by its number: what it is folded into opens, and it is chosen. Null, or why there is none; one that is not read yet is chosen when it comes.
    public string? Reveal(long step)
    {
        (seeks, string key) = (null, StepKey(step));
        bool none = step == Ways.Start ? !Ways.Whole : steps.Rows.IndexOf(step) < 0;
        if (none && (steps.Whole || steps.Untold != null)) return steps.Untold?.Why ?? TreeWords.NoStepOf;
        if (none) { seeks = step; return TreeWords.Late; }
        for (int folds_ = 0; folds_ < 2 && Made() is var now && !now.Shows(key) && now.RowOf(key) is >= 0 and var row; folds_++)
            if (now.At(row).Kind is TreeRowKind.Goal or TreeRowKind.NoGoal) folds[now.KeyOf(row)] = false; else opened.Add(now.KeyOf(row));
        if (!Made().Shows(key)) return plan.Shown is { } page && steps.Rows.IndexOf(step) is >= 0 and var found && page.Line(steps.Rows[found].Line) == null ? TreeWords.OtherSolve : HiddenLines > 0 && !hidden ? TreeWords.ShowFirst : TreeWords.NotInList;
        (Chosen, Held) = (key, []); Redraw();
        return null;
    }

    // The words that the solver wrote to single steps (solve.record).
    public void Notes(SolveRecord? record)
    {
        notes.Clear();
        foreach (RecordStep step in (record?.Finished ?? []).Concat(record?.Elsewhere ?? [])) if (step.Words is { Length: > 0 } words) notes[step.Entry] = words;
    }

    public string? NoteOf(long step) => notes.GetValueOrDefault(step);

    // What has this text in its name or its note: goals with their words for when they are done, lines, stretches and steps.
    public TreeFound Find(string text)
    {
        if (text.Trim() is not { Length: > 0 } part) return new([], true);
        bool Has(string? words) => words?.Contains(part, StringComparison.OrdinalIgnoreCase) == true;
        var found = new List<(long At, string Key)>();
        found.AddRange(Goals.Where(goal => Has(goal.Name) || Has(goal.Done)).Select(goal => (goal.To ?? long.MaxValue, goal.Key)));
        found.AddRange(Lines.Where(line => Has(line.Called)).Select(line => (line.Line, line.Key)));
        found.AddRange(Stretches.Where(stretch => Has(stretch.Called)).Select(stretch => (stretch.Last, stretch.Key)));
        for (int i = 0; i < steps.Count; i++)
        {
            SolveEntry step = steps.Rows[i];
            // What no row shows is not found: a step of another solve, and an act that only went somewhere.
            if (plan.Shown?.Line(step.Line) == null || SolveSteps.Moves(step)) continue;
            if (!said.TryGetValue(step.Entry, out string? words)) said[step.Entry] = words = string.Join("\n", TreeWords.Number(step.Entry), SolveHistoryWords.Name(step, label), SolveHistoryWords.Origin(step.Origin), step.Notice);
            if (Has(words) || notes.TryGetValue(step.Entry, out string? note) && Has(note)) found.Add((step.Entry, StepKey(step.Entry)));
        }
        return new(found.OrderByDescending(one => one.At).Select(one => one.Key).ToArray(), steps.Whole && plan is { Wants: false, Shown: not null });
    }

    // ----- the time line -----

    // How many steps the way has, with those that are not read yet, and which of them a step is, from 1 on; 0 is the start. The lane of the
    // remaining pieces uses the same places.
    public long Total => Missing + Ways.Way.Count;
    public long? PlaceOf(long step) => step == Ways.Start ? 0 : Ways.PlaceOf(step) is { } place ? Total - place : null;
    public long? StepAt(long place) => place == 0 ? Ways.Start : place > Missing && place <= Total ? Ways.StepAt((int)(Total - place)) : null;
    // Whether every step of the solve is read. Till then Total and the places are a first guess: the host counts the unread steps of other lines too.
    public bool Placed => Ways.Whole;
    // The steps before this place are not read yet.
    public long Missing => Ways.Whole ? 0 : steps.Unread;
    // The steps of the way that are after the place where the solver is: a redo goes over them.
    public long Meets => Total - Ways.Way.From(Ways.Meets);

    // The lines beside the way, each in its place. They are made anew with the way and not for a picture.
    public IReadOnlyList<TreeSide> Sides
    {
        get
        {
            TreeWays now = Ways; if (ReferenceEquals(sidesOf, now) && sidesTotal == Total) return sides;
            (sidesOf, sidesTotal) = (now, Total); var made = new List<TreeSide>();
            foreach (TreeWays.Fork fork in now.Forks)
            {
                int on = fork.Line.Leaves is { } left ? now.At(left.Line) : -1, at = on >= 0 && on < made.Count ? now.Forks[on].Steps.PlaceOf(fork.Line.Leaves!.Step) : -1;
                made.Add(at >= 0 ? new(fork.Line, on, made[on].From + now.Forks[on].Steps.Count - at, Math.Max(fork.Steps.Count, 0), fork.Steps.Count) : new(fork.Line, -1, Total - fork.At, fork.Steps.Count, fork.Steps.Count));
            }
            return sides = made;
        }
    }
    private IReadOnlyList<TreeSide> sides = [];
    private TreeWays? sidesOf;
    private long sidesTotal;
    public long? StepOn(TreeSpot spot) => spot.Side < 0 ? StepAt(spot.Place) : spot.Side < Ways.Forks.Count && Ways.Forks[spot.Side].Steps is var own && Sides[spot.Side] is var side && spot.Place > side.From && spot.Place <= side.From + own.Count ? own[(int)(side.From + own.Count - spot.Place)].Entry : null;
    public TreeSpot? SpotOf(long step) => PlaceOf(step) is { } place ? new(-1, place) : Ways.ForkOf(step) is { } fork && Ways.At(fork.Line.Line) is var at ? new(at, Sides[at].From + fork.Steps.Count - fork.Steps.PlaceOf(step)) : null;
    // The row of a step as the history has it, and the goal that it was made in.
    public SolveEntry? EntryOf(long step) => steps.Rows.IndexOf(step) is >= 0 and var at ? SolveSteps.Now(steps.Rows[at], steps.Head) : null;
    public TreeGoal? GoalOf(long step) => Ways.GoalOf(step) is >= 0 and var goal ? Ways.Goals[goal] : null;
    // The steps of a line beside the way that are its own, the first and the last, or null while they are not read.
    public (long First, long Last)? OwnSteps(long line) => Ways.At(line) is >= 0 and var at && Ways.Forks[at].Steps is { Count: > 0 } own && (Ways.Whole || own.Count >= Ways.Forks[at].Line.Steps) ? (own[own.Count - 1].Entry, own[0].Entry) : null;
    // What a line or a goal is called, by its key, or null where there is none.
    public string? NameOf(string? key) => key == null ? null : Goals.FirstOrDefault(goal => goal.Key == key)?.Name ?? (LineOf(key) is { } line ? plan.Shown?.Line(line)?.Called : Stretches.FirstOrDefault(one => one.Key == key)?.Called ?? (StepOf(key) is { } step ? step == 0 ? SolveHistoryWords.Start : step == Ways.Start ? TreeWords.StartOfSolve : "step " + TreeWords.Number(step) : null));
    public TreeLine? LineFor(string? key) => LineOf(key) is { } line ? plan.Shown?.Line(line) : null;

    public IReadOnlyList<TreeReach> Reaches => Ways.Goals.Select((goal, at) => new TreeReach(goal, Total - Ways.Reach(at).High + 1, Total - Ways.Reach(at).Low)).ToArray();

    // The step that the solver drags their place to. Nothing else happens until they let go.
    public long? Dragged { get; private set; }
    public void Drag(long step) { if (Dragged == step) return; (Dragged, asked) = (step, null); Safe.Raise(Changed); }
    // inside: it ended on the line. Outside of it, and with Esc (Leave), nothing is asked and nothing changes.
    public void Drop(bool inside)
    {
        if (Dragged is not { } step) return;
        Dragged = null;
        if (inside && step != Here) Go(step);
        Safe.Raise(Changed);
    }
    public void Leave() { if (Dragged == null && asked == null) return; (Dragged, asked) = (null, null); Safe.Raise(Changed); }

    // How far a step is, as far as it is known without asking the host.
    public TreeWay? Far(long step) => steps.Between(step) is { Plain: true, Way: var way } ? way : ways.TryGetValue(step, out var told) ? (told as SolveTold<TreeWay>)?.Value : null;
    // What stands at the pointer while the solver drags: the step, its goal and the turns to it.
    public string? Pointer => Dragged is not { } step ? null : string.Join(" \u00b7 ", new[] { step == 0 ? SolveHistoryWords.Start : step == Ways.Start ? TreeWords.StartOfSolve : "step " + TreeWords.Number(step), Ways.GoalOf(step) is >= 0 and var goal ? Ways.Goals[goal].Name : null,
        step == Here ? TreeWords.Here : Far(step)?.Words ?? TreeWords.FarUnknown }.OfType<string>());

    // ----- the acts -----

    public PressQuestion? Question => asked?.Question;

    // The keys on their way come first, and then the tree as it stands: a press is for the solve that the solver saw. False: why was said.
    // rows: it needs the steps too. here: it needs the step at which the solver stands.
    private bool Settled(string row, bool rows = false, bool here = false)
    {
        string? opening = present?.Opening, why = host.Prepare();
        bool Lost() => (rows || here) && plan.Shown != null && Here == null;
        bool Lacks() => plan.Wants || rows && steps is { Due: true, Untold: null } || steps.Wants && Lost();
        if (why == null && present != null && present.Opening == opening)
        {
            bool other = false;
            for (int lost = 0; lost < Most && Lacks() && present is { } at;)
            {
                long taken = plan.Taken + steps.Taken; other |= Reads(at);
                if (present != at || plan.Taken + steps.Taken == taken) lost++;
            }
            if (Lacks()) why = SolveRail.Moved;
            if (other) Redraw();
        }
        why = present?.Opening != opening ? SessionRows.OtherSession : present == null ? SessionRows.NoSession : why
            ?? (plan.Shown == null ? plan.Untold?.Why ?? SolveRail.NotRead : rows || Lost() ? steps.Untold?.Why : null);
        if (why == null) return true;
        host.Say(row, why);
        return false;
    }

    private void Ask(string row, bool rows, string words, string yes, string leave, Action act) { asked = new(new PressQuestion(words, [yes], leave), row, rows, act); Safe.Raise(Changed); }

    // The solver's answer: 0 for yes, anything else leaves all as it is. A yes counts only for words that a frame has shown, and for the solve that
    // they were of: one that changed meanwhile took the question away, and then nothing is sent.
    public void Answer(int? which)
    {
        if (asked is not { } question) return;
        if (which != 0) { asked = null; Safe.Raise(Changed); return; }
        if (!question.Drawn) { host.Say(question.Row, SolveHistory.NotAsked); return; }
        if (!Settled(question.Row, question.Steps)) { asked = null; Safe.Raise(Changed); return; }
        if (!ReferenceEquals(asked?.Question, question.Question)) { host.Say(question.Row, SolveRail.Moved); return; }
        asked = null; question.Act(); Safe.Raise(Changed);
    }

    // A row that is about no step of the tree, such as the recorder's. The keys on their way come first.
    public bool Run(string row, string args) => Settled(row) && Send(row, args);

    // agreed: the same row with the yes to the locks, for a way to the start. It goes without that yes first: over the start the host would take it for a
    // yes to leaving the solve as well, which is a question of its own (P3.9). Where only the locks ask, the solver has answered already.
    private bool Send(string row, string args, bool confirms = false, string? agreed = null)
    {
        string? opening = present?.Opening; asked = null;
        SentCall sent = host.Send(row, args, confirms); string? not = SolveHistory.NotRun(sent);
        if (agreed != null && present?.Opening == opening && sent.Receipt is { Outcome: CommandOutcome.Refused, Code: "KN5:input.confirmation_required" }) return Send(row, agreed, true);
        // A receipt says its own refusal.
        if (not != null && sent.Receipt is null) host.Say(row, not);
        if (present?.Opening != opening) return false;
        Safe.Raise(Changed);
        return not == null;
    }

    private bool No(string row, string why) { host.Say(row, why); return false; }

    // To a step: back or forward over the solver's own steps, or a change to another line. The question has the turns of what will be done.
    public void Go(long step)
    {
        if (!Settled(RollRow, true)) return;
        if (step == Here) { No(RollRow, TreeWords.There); return; }
        if (!steps.Reach(step)) { No(RollRow, TreeWords.Late); return; }
        if (steps.Between(step) is { Plain: true, Way: var own }) { Roll(step, own, true, null); return; }
        if (Possible(SelectRow, step) is not { } way) return;
        Ask(SelectRow, false, $"Go {way.Words}?{Where(step)}{way.Jumbles}{Unsure(way)}", TreeWords.Go, TreeWords.Stay, () => Send(SelectRow, $"{{\"head\":{TreeWords.Number(step)},\"confirm\":true}}", true));
    }

    // What the solver finds out only when they go: a way can be so long that the locks are not asked before.
    private static string Unsure(TreeWay way) => way.Why is { } why ? " " + why : "";

    // Which line another step is on, where that is not the solver's own.
    private string Where(long step) => (Ways.ForkOf(step)?.Line ?? (ShownLine != HereLine && step > Ways.Meets ? plan.Shown?.Line(ShownLine) : null)) is { } line ? $" It is on \u201c{line.Called}\u201d." : "";

    // Goes on with a jump that stopped.
    public void GoOn() { if (steps.Stopped?.Target is { } target) Go(target); }

    // The way as the engine counts it, where the solver can go it. Otherwise why not was said, and the locks that hold it light up.
    private TreeWay? Possible(string row, long step)
    {
        // A press asks again where the host did not say before.
        if (ways.TryGetValue(step, out var before) && before is SolveUntold<TreeWay>) ways.Remove(step);
        SolveMoment at = present!; SolveAnswer<TreeWay> told = Way(step, at);
        if (present != at) { No(row, SolveRail.Moved); return null; }
        if (told is not SolveTold<TreeWay> { Value: var way }) { No(row, ((SolveUntold<TreeWay>)told).Reason.Why); return null; }
        if (way.Possible) return way;
        Held = way.Held; No(row, way.Why!); Safe.Raise(Changed);
        return null;
    }

    // own: what the steps of this undo or redo have. plain: none of them went to another line, so their turns are those of the way; otherwise the
    // engine's count of the way is said.
    private void Roll(long step, TreeWay own, bool plain, TreeGoal? goal)
    {
        if (Possible(RollRow, step) is not { } far) return;
        SolveMoment at = present!; TreeWay way = plain ? own : far;
        SolveAnswer<SolveAction> answer = host.Read(SolveRequests.Action(PageAt(reading ?? "null"), step, "rollback"), at);
        if (present != at) { No(RollRow, SolveRail.Moved); return; }
        if (answer is not SolveTold<SolveAction> { Value: var told }) { No(RollRow, ((SolveUntold<SolveAction>)answer).Reason.Why); return; }
        if (told.Refusal is { } refusal) { No(RollRow, refusal.Why); return; }
        if (told is not { Row: RollRow, Args: { } args, Steps: { } count }) { No(RollRow, SessionFeed.Unreadable); return; }
        // The engine would do another number of steps than the words say.
        if (count != own.Back + own.Forward) { steps.Doubt(); No(RollRow, SolveRail.Moved); return; }
        string more = (plain ? "" : TreeWords.Acts(own)) + way.Jumbles + Unsure(far) + (told.Confirm ? TreeWords.LetsGo : "");
        string bare = args; bool start = told.Confirm && step == Ways.Start;
        if (told.Confirm) { JsonObject with = JsonNode.Parse(args)!.AsObject(); with["confirm"] = true; args = with.ToJsonString(); }
        if (goal == null) Ask(RollRow, true, $"Go {way.Words}?{more}", TreeWords.Go, TreeWords.Stay, () => { if (start) Send(RollRow, bare, false, args); else Send(RollRow, args, told.Confirm); });
        else Ask(RollRow, true, $"Undo \u201c{goal.Name}\u201d? It goes {way.Words}.{more}", "Undo goal", "Keep it", () => { if (start) Send(RollRow, bare, false, args); else Send(RollRow, args, told.Confirm); });
    }

    // ----- goals -----

    private TreeGoal? Goal(string row, string key) { if (Goals.FirstOrDefault(goal => goal.Key == key) is { } one) return one; No(row, TreeWords.NoGoal); return null; }

    // What the solver is told where they write the name of a new goal: it ends the one that is open.
    public string? BeginNote => Open is { } open ? $"This ends \u201c{open.Name}\u201d." : null;

    public bool Begin(string name, string? done = null)
    {
        if (!Settled(BeginRow)) return false;
        if (name.Trim() is not { Length: > 0 } called) return No(BeginRow, TreeWords.GoalNeedsName);
        return Send(BeginRow, $"{{\"name\":{JsonSerializer.Serialize(called)}{(done?.Trim() is { Length: > 0 } words ? ",\"done\":" + JsonSerializer.Serialize(words) : "")}}}");
    }

    public bool NameGoal(string key, string name)
    {
        if (!Settled(NameRow) || Goal(NameRow, key) is not { } goal) return false;
        if (name.Trim() is not { Length: > 0 } called) return No(NameRow, TreeWords.GoalNeedsName);
        if (called == goal.Name) return No(NameRow, TreeWords.SameName);
        return Send(NameRow, $"{{\"goal\":{goal.Goal.Json},\"name\":{JsonSerializer.Serialize(called)}}}");
    }

    // The name that the solver writes, until they enter it or leave it. Steps that come meanwhile leave it as it is.
    public TreeField? Field { get; private set; }
    // What the field of a new goal says beside itself.
    public string? FieldNote => Field is { Key: null } ? BeginNote : null;

    // A field for the name of a new goal. What was written in it already stays.
    public void NewGoal() { if (Field is { Key: null }) return; Field = new(null, "", ""); Safe.Raise(Changed); }

    // A field for another name of a goal, a line or a stretch, with the one that it has. False: this is none of them, and the key is not used.
    public bool Rename(string? key)
    {
        string? was = Goals.FirstOrDefault(goal => goal.Key == key)?.Name ?? (LineOf(key) is { } line && plan.Shown?.Line(line) is { } one ? one.Name ?? "" : Stretches.FirstOrDefault(stretch => stretch.Key == key) is { } marked ? marked.Name ?? "" : null);
        if (key == null || was == null) return false;
        if (Field?.Key != key) { Field = new(key, was, was); Safe.Raise(Changed); }
        return true;
    }

    public void WriteDone(string text) { if (Field is { Key: null } field && field.Done != text) Field = field with { Done = text }; }
    public void Write(string text) { if (Field is { } field && field.Text != text) Field = field with { Text = text }; }
    public void LeaveField() { if (Field == null) return; Field = null; Safe.Raise(Changed); }

    // Enter in the field. The name that stood there changes nothing. A name that is refused stays, so that the solver can mend it.
    public void EnterField()
    {
        if (Field is not { } field) return;
        if (field.Key != null && field.Text.Trim() == field.Was) { LeaveField(); return; }
        bool done = field.Key == null ? Begin(field.Text, field.Done) : LineOf(field.Key) is { } line ? NameLine(line, field.Text) : Stretches.Any(one => one.Key == field.Key) ? NameStretch(field.Key, field.Text) : NameGoal(field.Key, field.Text);
        if (done && ReferenceEquals(Field, field)) LeaveField();
    }

    // Ends the goal that the solver saw open. One that they did not see is left.
    public void End(string? key = null)
    {
        string? saw = key ?? Open?.Key;
        if (!Settled(EndRow)) return;
        if (saw == null) { No(EndRow, TreeWords.NoneOpen); return; }
        if (Goal(EndRow, saw) is not { } goal) return;
        if (!goal.Open) No(EndRow, TreeWords.Ended); else Send(EndRow, $"{{\"goal\":{goal.Goal.Json}}}");
    }

    // All steps of a goal at once, where the engine says to which action that goes back.
    public void UndoGoal(string key)
    {
        if (!Settled(RollRow, true) || Goal(RollRow, key) is not { } goal) return;
        if (goal.Undo is not { } to) No(RollRow, WhyNoUndo(goal)!);
        else if (steps.Between(to) is not { } own) No(RollRow, TreeWords.Late);
        else Roll(to, own.Way, own.Plain, goal);
    }

    // To the place before the first step of a goal, which undoes what follows it as well.
    public void GoStart(string key)
    {
        if (!Settled(RollRow, true) || Goal(RollRow, key) is not { } goal) return;
        (int low, int before) = Ways.Reach(Array.FindIndex(Ways.Goals, one => one.Key == goal.Key));
        if (before == low) No(RollRow, goal.Why ?? TreeWords.NotOnLine);
        else if (before < Ways.Way.Count) Go(Ways.StepAt(before)); else if (Ways.Whole) Go(Ways.Start); else No(RollRow, TreeWords.Late);
    }

    // What the row of a goal offers, pressed.
    public void Press(GoalOffer offer, string key) { if (offer == GoalOffer.Undo) UndoGoal(key); else if (offer == GoalOffer.Start) GoStart(key); }

    // Delete on the chosen row: the question of its undo, or why there is none. False: it is no goal, and the key is not used.
    public bool Delete() { if (Goals.FirstOrDefault(goal => goal.Key == Chosen) is not { } goal) return false; UndoGoal(goal.Key); return true; }

    // ----- lines -----

    private TreeLine? LineAt(string row, long line) { if (plan.Shown?.Line(line) is { } one) return one; No(row, TreeWords.NoLine); return null; }

    // Goes to a step and begins a line there, which the solver may name.
    public void OpenLine(long step, string? name = null)
    {
        if (!Settled(OpenRow, here: true)) return;
        string args = $"{{\"at\":{TreeWords.Number(step)}{(name?.Trim() is { Length: > 0 } called ? ",\"name\":" + JsonSerializer.Serialize(called) : "")}}}";
        if (step == Here) { Send(OpenRow, args); return; }
        if (Possible(OpenRow, step) is { } way) Ask(OpenRow, false, $"Open a line at step {TreeWords.Number(step)}? It goes {way.Words}.{way.Jumbles}{Unsure(way)}", "Open", TreeWords.Stay, () => Send(OpenRow, args));
    }

    // An empty name takes the solver's name away again.
    public bool NameLine(long line, string name)
    {
        if (!Settled(LineNameRow) || LineAt(LineNameRow, line) is not { } one) return false;
        if (name.Trim() == (one.Name ?? "")) return No(LineNameRow, one.Name == null ? TreeWords.Unnamed : TreeWords.SameLineName);
        return Send(LineNameRow, $"{{\"line\":{TreeWords.Number(line)},\"name\":{JsonSerializer.Serialize(name.Trim())}}}");
    }

    public void TakeLine(long line)
    {
        if (!Settled(TakeRow) || LineAt(TakeRow, line) is not { } one) return;
        if (line == CountsLine) No(TakeRow, TreeWords.CountsAlready); else if (one.Dropped) No(TakeRow, TreeWords.ShowFirst); else Send(TakeRow, $"{{\"line\":{TreeWords.Number(line)}}}");
    }

    // Why a line cannot be hidden, or null where it can be.
    public string? WhyKept(long line) => line == HereLine ? TreeWords.YouAreHere : line == CountsLine ? TreeWords.ItCounts : null;

    // The steps that a line beside the way has of its own, as one preview. It goes nowhere and commits nothing.
    public void Prepare(long line)
    {
        const string row = PreviewWords.BuildRow;
        if (!Settled(row, true) || LineAt(row, line) is not { } one) return;
        if (one.Steps == 0) { No(row, TreeWords.NoOwnStep); return; }
        if (OwnSteps(line) is not var (first, last)) { No(row, Ways.Whole ? TreeWords.OnYourWay : TreeWords.Late); return; }
        Send(row, $"{{\"draft\":{{\"history\":{{\"first\":{TreeWords.Number(first)},\"last\":{TreeWords.Number(last)}}}}}}}");
    }

    public void HideLine(long line, bool hide = true)
    {
        if (!Settled(DropRow) || LineAt(DropRow, line) is not { } one) return;
        if (hide && WhyKept(line) is { } why) No(DropRow, why);
        else if (one.Dropped == hide) No(DropRow, hide ? TreeWords.HiddenAlready : TreeWords.ShownAlready);
        else Send(DropRow, $"{{\"line\":{TreeWords.Number(line)},\"on\":{(hide ? "true" : "false")}}}");
    }

    // ----- a single step -----

    // What the engine gives for one act on a step: its turns as text, as a preview or as a word for the shelf.
    public SolveAction? Act(long step, string action, string row, long? keep = null)
    {
        if (!Settled(row, true)) return null;
        SolveMoment at = present!; SolveAnswer<SolveAction> answer = host.Read(SolveRequests.Action(PageAt(reading ?? "null"), step, action, keep), at);
        string? why = present != at ? SolveRail.Moved : answer is SolveUntold<SolveAction> untold ? untold.Reason.Why : ((SolveTold<SolveAction>)answer).Value.Refusal?.Why;
        if (why == null) return ((SolveTold<SolveAction>)answer).Value;
        No(row, why);
        return null;
    }

    // A step as a preview that the solver commits, or not.
    public void Play(long step) { if (Act(step, "preview", PreviewWords.BuildRow) is { Row: { } row, Args: { } args }) Send(row, args); }

    // Back inside the last step, to the place after so many of its turns.
    public void Inside(long step, long keep, long of)
    {
        const string row = SolveHistory.PartialRow;
        if (keep >= of) { No(row, TreeWords.There); return; }
        if (Act(step, "partial", row, keep) is not { Row: { } sends, Args: { } args } told) return;
        if (told.Confirm) { JsonObject with = JsonNode.Parse(args)!.AsObject(); with["confirm"] = true; args = with.ToJsonString(); }
        Ask(row, true, $"Go back {SolveHistory.Counted(of - keep, "turn")} inside step {TreeWords.Number(step)}?" + (told.Confirm ? TreeWords.LetsGo : ""), TreeWords.Go, TreeWords.Stay, () => Send(sends, args, told.Confirm));
    }

    // ----- stretches -----

    private TreeStretch? StretchAt(string row, string key) { if (Stretches.FirstOrDefault(stretch => stretch.Key == key) is { } one) return one; No(row, TreeWords.NoStretch); return null; }

    // The row takes a mark as a whole: both ends also for a new name, and neither where the mark goes away. Without a name its text is empty.
    private static string Marked(TreeRef? stretch, long line, string? name, (long First, long Last)? ends) =>
        $"{{{(stretch == null ? "" : $"\"stretch\":{stretch.Json},")}\"line\":{TreeWords.Number(line)},\"name\":{JsonSerializer.Serialize(name ?? "")}{(ends is var (first, last) ? $",\"first\":{TreeWords.Number(first)},\"last\":{TreeWords.Number(last)}" : "")}}}";

    // Marks the steps between two of the way that is shown, whichever of them the solver pressed first.
    public void Mark(long one, long other, string? name = null)
    {
        if (!Settled(StretchRow, true)) return;
        if (Ways.PlaceOf(one) == null || Ways.PlaceOf(other) == null) No(StretchRow, TreeWords.SameLine);
        else Send(StretchRow, Marked(null, ShownLine!.Value, name?.Trim(), (Math.Min(one, other), Math.Max(one, other))));
    }

    public bool NameStretch(string key, string name)
    {
        if (!Settled(StretchRow) || StretchAt(StretchRow, key) is not { } one) return false;
        if (name.Trim() == (one.Name ?? "")) return No(StretchRow, one.Name == null ? TreeWords.Unnamed : TreeWords.SameStretchName);
        return Send(StretchRow, Marked(one.Stretch, one.Line, name.Trim(), (one.First, one.Last)));
    }

    // Moves one end to another step of its line. An end never goes over the other one.
    public void MoveEnd(string key, bool last, long step)
    {
        if (!Settled(StretchRow, true) || StretchAt(StretchRow, key) is not { } one) return;
        (long First, long Last) ends = last ? (one.First, step) : (step, one.Last);
        if (ends == (one.First, one.Last)) return;
        if (one.Line != ShownLine || Ways.PlaceOf(step) == null) No(StretchRow, TreeWords.SameLine);
        else if (ends.First > ends.Last) No(StretchRow, TreeWords.OverTheOther);
        else Send(StretchRow, Marked(one.Stretch, one.Line, one.Name, ends));
    }

    public void RemoveStretch(string key)
    {
        if (!Settled(StretchRow) || StretchAt(StretchRow, key) is not { } one) return;
        Ask(StretchRow, false, $"Take the mark \u201c{one.Called}\u201d away? Its steps stay.", "Take away", "Keep it", () => Send(StretchRow, Marked(one.Stretch, one.Line, one.Name, null)));
    }

    // A stretch as a macro: the row and its arguments, to which the library adds the name that the solver gives.
    public SolvePress Shelf(string key)
    {
        const string save = LibraryModel.SaveRow;
        if (!Settled(save) || StretchAt(save, key) is not { } one) return new SolvePress(0, Why: TreeWords.NoStretch);
        SolveMoment at = present!; SolveAnswer<SolveAction> answer = host.Read(SolveRequests.Action(PageAt(reading ?? "null"), one.Last, "save", from: one.First == one.Last ? null : one.First), at);
        string? why = present != at ? SolveRail.Moved : answer is SolveUntold<SolveAction> untold ? untold.Reason.Why : ((SolveTold<SolveAction>)answer).Value.Refusal?.Why;
        if (why != null) { No(save, why); return new SolvePress(one.Last, Why: why); }
        SolveAction told = ((SolveTold<SolveAction>)answer).Value;
        return new SolvePress(one.Last, told.Row, told.Args, Letters: told.Letters);
    }

    // As .6cs, and as a preview. These rows take a name, so a stretch needs one that no other has.
    public void CopyStretch(string key) { if (Alone(RecordingCall.Convert, key) is { } name) Send(RecordingCall.Convert, $"{{\"recording\":{JsonSerializer.Serialize(name)},\"target\":\"source\"}}"); }
    public void PlayStretch(string key) { if (Alone(RecordingCall.Play, key) is { } name) Send(RecordingCall.Play, $"{{\"recording\":{JsonSerializer.Serialize(name)}}}"); }

    private string? Alone(string row, string key)
    {
        if (!Settled(row) || StretchAt(row, key) is not { } one) return null;
        if (one.Name != null && Stretches.Count(stretch => stretch.Name == one.Name) == 1) return one.Name;
        No(row, one.Name == null ? TreeWords.StretchNeedsName : TreeWords.TwoOfTheName);
        return null;
    }
}

public static class TreeWords
{
    public const string Here = "here", Counts = "counts", Open = "open", Hidden = "hidden", Go = "Go", Stay = "Stay", Late = "the steps down to there are still being read", RestUnread = "older steps are not read yet";
    public const string NotInList = "this step is not in the list", NoStep = "no steps", NoStepYet = "no steps yet", NoGoalHead = "no goal", StartOfSolve = "Start of the solve", FarUnknown = "how far is not known yet", TreeUnread = "The lines of the solve cannot be read: ";
    // The engine's own sentences, said before it is asked.
    public const string There = "You are there already.", NoStepOf = "There is no such step.", NoLine = "There is no such line.", ShowFirst = "This line is hidden. Show it again first.", YouAreHere = "You are on this line.", OtherSolve = "This is in another solve.", ItCounts = "This is the line that counts.";
    public const string NoGoal = "There is no such goal in this session.", NoneOpen = "No goal is open.", Ended = "This goal has ended already.", SameName = "This goal has this name already.";
    public const string GoalNeedsName = "a goal needs a name", CountsAlready = "this line counts already", HiddenAlready = "this line is hidden already", ShownAlready = "this line is shown already", SameLineName = "this line has this name already", Unnamed = "it has no name",
        NotOnLine = "this goal has no step on the line that is shown", NoStretch = "that stretch has gone", SameStretchName = "this stretch has this name already",
        SameLine = "both ends are steps of the line that is shown", OverTheOther = "one end cannot go over the other one", StretchNeedsName = "give the stretch a name first", TwoOfTheName = "two stretches have this name; give one of them another name first", LetsGo = " It opens what is locked.", NoOwnStep = "this line has no step of its own", OnYourWay = "its steps are on the line that is shown";

    internal static string Number(long n) => n.ToString(CultureInfo.InvariantCulture);
    public static string Line(long line) => "line " + Number(line);
    public static string Counted(long steps, long turns) => SolveHistory.Counted(steps, "step") + ", " + SolveHistory.Counted(turns, "turn");
    public static string Unread(long n) => SolveHistory.Counted(n, "older step") + (n == 1 ? " is" : " are") + " not read yet";
    // Of a way over acts that went to another step or line, which an undo or a redo takes one by one.
    public static string Acts(TreeWay own) => $" It {(own.Back > 0 ? "undoes" : "redoes")} {SolveHistory.Counted(own.Back + own.Forward, "act")}, also those that went to another step.";
    public static string Before(int n) => SolveHistory.Counted(n, "step") + " of an earlier solve";
    public static string After(int n) => SolveHistory.Counted(n, "step") + " of a later solve";

    // What an import, or the check of a log before it, leaves in the file: the engine's own sentence, or null where nothing stays.
    public static string? LeftOut(string? answer) => string.IsNullOrEmpty(answer) ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument document = J.Parse(answer); JsonElement root = document.RootElement;
        return root.ValueKind == JsonValueKind.Object && root.TryGetProperty("left_out", out JsonElement left) && left.ValueKind == JsonValueKind.Object && root.TryGetProperty("message", out JsonElement said) && said.ValueKind == JsonValueKind.String ? said.GetString() : null;
    });
}
