using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Text.Json;

namespace Magic600.Chrome;

// The round of the ADR changes, P4 (ADR-D01.64 and .88): the solver's own plan of the 35 orbits, as the host keeps it for a solve.
// All of it is the solver's. No tile gets a place, no orbit is named as the next one and no tool takes the place of another one
// here. This file draws nothing.

// What the solver wrote down as the tool of an orbit: a macro at its version, or a module. Missing: the host finds it no more, or null
// where nobody can say.
public sealed record PlanTool(string? Record, long? Version, string? Module, string Name, bool? Missing)
{
    public static PlanTool Macro(string record, long version) => new(record, version, null, record[(record.IndexOf('/') + 1)..], null);
    public static PlanTool Own(string module) => new(null, null, module, module.Split('@')[0], null);
    internal string Json => Module != null ? $"{{\"module\":{JsonSerializer.Serialize(Module)}}}" : $"{{\"record\":{JsonSerializer.Serialize(Record)},\"version\":{PlanForm.Text(Version!.Value)}}}";
}

// The places of buffer A and buffer B. One of them may still be open.
public sealed record PlanBuffers(int? A, int? B)
{
    public bool Whole => A != null && B != null;
    internal string Json => A == null && B == null ? "null" : $"[{Side(A)},{Side(B)}]";
    private static string Side(int? place) => place is { } at ? PlanForm.Text(at) : "null";
}

// One orbit. Left, Lock and Seconds are null where they are not known, and never nought then.
public sealed record PlanTile(int Orbit, int? Left, int Pieces, OrbitLock? Lock, string? Note, PlanTool? Tool, PlanBuffers? Buffers, bool Aside, long? Seconds)
{
    public bool? Finished => Left is { } left ? left == 0 : null;
}

// The first orbit of the solver's order that is neither finished nor put aside, by the host.
public sealed record PlanNext(int Orbit, string? Note, PlanTool? Tool, PlanBuffers? Buffers);

// The plan of one solve, which Record names, at its version: 0 while nothing is written. Tiles by the numbers of the orbits. Told: whether
// the sheet after a finished orbit is to come, or null while the solver has not said it.
public sealed record PlanReading(string Record, long Version, IReadOnlyList<int> Order, IReadOnlyList<PlanTile> Tiles, PlanNext? Next, string? Tomorrow, bool? Told, long? SecondsElsewhere);

// One edit: the field, the orbit that it is of (null for the three that are the whole plan's), and what it is to be, as JSON text.
public sealed record PlanEdit(string Set, int? Orbit, string To)
{
    public static PlanEdit Order(IReadOnlyList<int> order) => new("order", null, PlanForm.Numbers(order));
    public static PlanEdit Note(int orbit, string? note) => new("note", orbit, PlanForm.Words(note));
    public static PlanEdit Tool(int orbit, PlanTool? tool) => new("tool", orbit, tool?.Json ?? "null");
    public static PlanEdit Buffers(int orbit, PlanBuffers? buffers) => new("buffers", orbit, buffers?.Json ?? "null");
    public static PlanEdit Aside(int orbit, bool aside) => new("aside", orbit, PlanForm.Switch(aside));
    public static PlanEdit Tomorrow(string? line) => new("tomorrow", null, PlanForm.Words(line));
    public static PlanEdit Told(bool told) => new("told", null, PlanForm.Switch(told));

    internal string Json => $"{{\"set\":\"{Set}\"{(Orbit is { } orbit ? ",\"orbit\":" + PlanForm.Text(orbit) : "")},\"to\":{To}}}";

    // What the field is in a plan, written as To is.
    internal string In(PlanReading plan) => Set switch
    {
        "order" => PlanForm.Numbers(plan.Order),
        "tomorrow" => PlanForm.Words(plan.Tomorrow),
        "told" => plan.Told is { } told ? PlanForm.Switch(told) : "null",
        "note" => PlanForm.Words(plan.Tiles[Orbit!.Value].Note),
        "tool" => plan.Tiles[Orbit!.Value].Tool?.Json ?? "null",
        "buffers" => plan.Tiles[Orbit!.Value].Buffers?.Json ?? "null",
        "aside" => PlanForm.Switch(plan.Tiles[Orbit!.Value].Aside),
        _ => throw new InvalidOperationException(Set),
    };
}

// The one place that knows the form of the plan: the reading solve.plan, and the arguments of the two rows
// (rust/c600-command/src/layer/plan.rs).
public static class PlanForm
{
    public const string SetRow = "solve.plan.set", TakeRow = "solve.plan.take";
    // The most edits of one press, and the most characters of a text.
    public const int Edits = 64, Most = 500;

    internal static string Text(long number) => number.ToString(CultureInfo.InvariantCulture);
    internal static string Switch(bool on) => on ? "true" : "false";
    internal static string Words(string? words) => string.IsNullOrEmpty(words) ? "null" : JsonSerializer.Serialize(NotebookPage.Whole(words));
    internal static string Numbers(IReadOnlyList<int> orbits) => orbits.Count == 0 ? "null" : $"[{string.Join(",", orbits.Select(orbit => Text(orbit)))}]";
    // As the host counts them.
    public static int Length(string words) => words.EnumerateRunes().Count();

    public static string Set(IReadOnlyList<PlanEdit> edits) => edits.Count is > 0 and <= Edits ? $"{{\"plan\":[{string.Join(",", edits.Select(edit => edit.Json))}]}}"
        : throw new ArgumentException($"one press makes 1 to {Edits} edits", nameof(edits));

    // For the orbit that is next in the plan that the solver saw. Its receipt names the tool that was taken.
    public static string Take(PlanReading seen, int orbit, bool tool, bool buffers, bool confirm = false) =>
        $"{{\"plan\":{{\"record\":{JsonSerializer.Serialize(seen.Record)},\"version\":{Text(seen.Version)}}},\"orbit\":{Text(orbit)},\"tool\":{Switch(tool)},\"buffers\":{Switch(buffers)}{(confirm ? ",\"confirm\":true" : "")}}}";

    public static readonly SolveRequest<PlanReading> Request = new("""{"read":"solve.plan"}""", root =>
    {
        JsonElement value = root.GetProperty("value"), plan = value.GetProperty("plan");
        PlanTile[] tiles = value.GetProperty("tiles").EnumerateArray().Select(Tile).ToArray();
        if (tiles.Length != OrbitAtlas.Count || tiles.Where((tile, at) => tile.Orbit != at).Any()) throw J.Error("tiles", "35 orbits by their numbers required");
        int[] order = value.GetProperty("order").EnumerateArray().Select(Orbit).ToArray();
        if (order.Distinct().Count() != order.Length) throw J.Error("order", "an orbit has two places");
        var read = new PlanReading(Said(plan, "record") ?? throw J.Error("plan", "a plan is of a solve"), Count(plan, "version") ?? throw J.Error("plan", "a plan has a version"), order, tiles,
            Next(value.GetProperty("next")), Said(value, "tomorrow"), Ticked(value, "told"), Count(value, "seconds_elsewhere"));
        if (tiles.Any(tile => tile.Seconds == null != (read.SecondsElsewhere == null))) throw J.Error("seconds", "the time is known for some orbits only");
        if (read.Version == 0 && (order.Length > 0 || read.Tomorrow != null || read.Told != null || tiles.Any(tile => tile is not { Note: null, Tool: null, Buffers: null, Aside: false })))
            throw J.Error("plan", "nothing was written, and the plan says something");
        Follows(read);
        return read;
    });

    // Next is the first one of the order that is neither finished nor put aside. Where it is not known which orbits are finished, the host may
    // name one that may be it, and none only while no orbit of the order is known to be unfinished.
    private static void Follows(PlanReading plan)
    {
        PlanTile[] open = plan.Order.Select(orbit => plan.Tiles[orbit]).Where(tile => !tile.Aside && tile.Left != 0).ToArray();
        int sure = Array.FindIndex(open, tile => tile.Left != null);
        PlanTile[] may = sure < 0 ? open : open[..(sure + 1)];
        if (plan.Next is not { } next) { if (sure >= 0) throw J.Error("next", "an orbit of the order is open, and none is next"); return; }
        if (may.FirstOrDefault(tile => tile.Orbit == next.Orbit) is not { } own) throw J.Error("next", "it is not the first open one of the order");
        if ((own.Note, own.Tool, own.Buffers) != (next.Note, next.Tool, next.Buffers)) throw J.Error("next", "its tile says something else");
    }

    private static PlanTile Tile(JsonElement of)
    {
        int pieces = of.GetProperty("pieces").GetInt32(); long? left = Count(of, "left");
        if (pieces <= 0 || left > pieces) throw J.Error("left", "a count contradicts itself");
        OrbitLock held = of.GetProperty("lock").GetString() switch { "none" => OrbitLock.None, "partial" => OrbitLock.Partial, "whole" => OrbitLock.Whole, _ => throw J.Error("lock", "none, partial or whole required") };
        return new PlanTile(Orbit(of.GetProperty("orbit")), (int?)left, pieces, held, Said(of, "note"), Tool(of.GetProperty("tool")), Buffers(of.GetProperty("buffers")), of.GetProperty("aside").GetBoolean(), Count(of, "seconds"));
    }

    private static PlanNext? Next(JsonElement of) => of.ValueKind == JsonValueKind.Null ? null
        : new PlanNext(Orbit(of.GetProperty("orbit")), Said(of, "note"), Tool(of.GetProperty("tool")), Buffers(of.GetProperty("buffers")));

    private static PlanTool? Tool(JsonElement of)
    {
        if (of.ValueKind == JsonValueKind.Null) return null;
        string name = Said(of, "name") ?? throw J.Error("tool", "a tool has no name"); bool? missing = Ticked(of, "missing");
        bool module = of.TryGetProperty("module", out _), macro = of.TryGetProperty("record", out _);
        if (module == macro || macro && missing == null) throw J.Error("tool", "a tool is a macro, which is there or not, or a module");
        return module ? new PlanTool(null, null, Said(of, "module") ?? throw J.Error("tool", "a module has no name"), name, missing)
            : new PlanTool(Said(of, "record") ?? throw J.Error("tool", "a macro has no record"), Count(of, "version") ?? throw J.Error("tool", "a macro has no version"), null, name, missing);
    }

    private static PlanBuffers? Buffers(JsonElement of)
    {
        if (of.ValueKind == JsonValueKind.Null) return null;
        int?[] sides = of.EnumerateArray().Select(side => side.ValueKind == JsonValueKind.Null ? (int?)null : side.GetInt32()).ToArray();
        return sides.Length == 2 && sides[0] != sides[1] && !sides.Any(side => side < 0) ? new PlanBuffers(sides[0], sides[1]) : throw J.Error("buffers", "two different places, of which one may be open");
    }

    private static int Orbit(JsonElement of) => of.GetInt32() is >= 0 and < OrbitAtlas.Count and int id ? id : throw J.Error("orbit", "no orbit has this number");
    private static string? Said(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: not JsonValueKind.Null } words ? words.GetString() is { Length: > 0 } said ? said : null : null;
    private static bool? Ticked(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: not JsonValueKind.Null } tick ? tick.GetBoolean() : null;
    private static long? Count(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: not JsonValueKind.Null } number ? number.GetInt64() is >= 0 and var count ? count : throw J.Error(field, "a count below nought") : null;
}

// The solver's order of the orbits, which has only those that the solver placed.
public static class SolverOrder
{
    public const string Placed = "In my order", Unplaced = "Not placed";

    // The orbit at a gap of the order as it is shown: 0 is before the first one, and the count of them is behind the last one.
    public static IReadOnlyList<int> Put(IReadOnlyList<int> order, int orbit, int gap)
    {
        if (orbit is < 0 or >= OrbitAtlas.Count) throw new ArgumentOutOfRangeException(nameof(orbit));
        gap = Math.Clamp(gap, 0, order.Count);
        return [.. order.Take(gap).Where(other => other != orbit), orbit, .. order.Skip(gap).Where(other => other != orbit)];
    }

    // One place earlier (-1) or later (1). At either end, and without a place, the order stays as it is.
    public static IReadOnlyList<int> Move(IReadOnlyList<int> order, int orbit, int by)
    {
        int at = Enumerable.Range(0, order.Count).FirstOrDefault(i => order[i] == orbit, -1), to = at + Math.Sign(by);
        return at < 0 || to < 0 || to >= order.Count ? order : Put(order, orbit, to > at ? to + 1 : to);
    }

    public static IReadOnlyList<int> Without(IReadOnlyList<int> order, int orbit) => order.Where(other => other != orbit).ToArray();

    // The placed ones with their numbers, and apart from them the others in the rail's order, which have none.
    public static (IReadOnlyList<(int Number, int Orbit)> Placed, IReadOnlyList<int> Others) Groups(IReadOnlyList<int> order, IReadOnlyList<int> rail) =>
        (order.Select((orbit, at) => (at + 1, orbit)).ToArray(), rail.Where(orbit => !order.Contains(orbit)).ToArray());
}

// The shell behind the plan. Send gives a row the opening that it is for (Expect); Say puts a refusal on the status line.
public interface IPlanHost : ISolveReader
{
    string? Prepare();
    SentCall Send(string row, string args, string expect);
    void Say(string row, string why);
    Unsent Unsent { get; }
}

// A text of a plan: the note of an orbit, or (Orbit null) the line for tomorrow. It names the opening of its solve, so that what is typed in a
// field goes nowhere else, whatever is open by then: a backup that was brought back, or a rescued copy, has the session and the plan of its original.
// A text that is left when its solve closes stays in Unsaved. Where the solve is opened again, only the solver can say that it is that one and no copy.
public sealed record PlanText(string Opening, string Session, string Plan, int? Orbit);

// The plan of the open solve, what the solver changes in it, and their texts until the host has them. Every edit is for the plan that the
// solver saw: the keys on their way come first, then the plan is read again and compared, and after the edit it is read once more.
public sealed class OrbitPlan(IPlanHost host)
{
    public const string NotYet = "not known yet", HasPlace = "It has its place already", Meanwhile = "the plan changed meanwhile; look at it and try again",
        OtherSolve = "another solve is open now", OtherWords = "these words belong to another solve";
    // From how many characters on their count is shown.
    public const int Near = 450;

    // Was: what the field showed when the solver began, which alone may be written over. Kept: what the host took of it since the plan was
    // read last, or null. Sent: that is this text, so there is nothing to save.
    private sealed record Draft(string Text, string Was, string? Kept = null, string? Why = null) { public bool Sent => Kept == Text; }
    private readonly Dictionary<PlanText, Draft> drafts = new();
    private readonly SolveOne<PlanReading> plan = new(PlanForm.Request);
    private SolveMoment? present;
    // The text that is on its way, and its words from the moment on at which they went. Its draft is not taken out meanwhile: what is typed back
    // under it is an edit, whatever the host had before.
    private (PlanText Key, string? Went)? going;

    public event Action? Changed;

    // The plan as it was read last. What in it is of an earlier moment only Tile, Next and SecondsElsewhere say.
    public PlanReading? Shown => plan.Shown;
    public bool Now => plan.Stands;
    public string? Note => present == null ? SessionRows.NoSession : Shown == null ? plan.Untold?.Why ?? SolveRail.NotRead : null;
    public IReadOnlyList<int> Order => Shown?.Order ?? [];
    public bool? Told => Shown?.Told;

    // After a change, and until the plan is read again, what the solver wrote stands and what the host counted does not.
    public PlanTile? Tile(int orbit) => Shown?.Tiles[orbit] is not { } tile ? null : Now ? tile
        : tile with { Left = null, Lock = null, Seconds = null, Tool = tile.Tool == null ? null : tile.Tool with { Missing = null } };
    public PlanNext? Next => Now ? Shown!.Next : null;
    public long? SecondsElsewhere => Now ? Shown!.SecondsElsewhere : null;

    // A receipt says where the solve stands. An edit of the plan is in no history, so its rows count whatever the moment says.
    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        if (now != null && now == was && plan.Untold == null && receipt.Row is not (PlanForm.SetRow or PlanForm.TakeRow)) return;
        if (now == null || was == null || (now.Opening, now.Session, now.Epoch) != (was.Opening, was.Session, was.Epoch)) plan.Forget(); else plan.Due();
        present = now;
        if (now == null) plan.Fail(new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable));
        Safe.Raise(Changed);
    }

    // The solve is closed. Texts that are not saved stay with their solve (Unsaved).
    public void Close() { present = null; plan.Forget(); Safe.Raise(Changed); }

    // Once a frame: at most one reading, only after a change, and none while nothing of the plan is in sight (seen), or a turn moves or a key
    // is on its way (waits).
    public void Step(bool seen, bool waits)
    {
        if (seen && !waits && plan.Wants && present is { } at) Reads(at);
    }

    private void Reads(SolveMoment at)
    {
        bool changed = plan.Step(host, at);
        if (at == present) changed |= Tidy();
        if (changed) Safe.Raise(Changed);
    }

    // Where the plan is read as it stands, what it has is no draft any more. Whether one went.
    private bool Tidy()
    {
        bool went = false;
        if (Now)
            foreach (var (key, draft) in drafts.Where(one => Of(one.Key)).ToArray())
                if (going?.Key != key && (draft.Sent || draft.Text == Stored(key))) went |= drafts.Remove(key);
                else drafts[key] = draft with { Kept = null };
        return went;
    }

    // ----- the order, and what an orbit has beside its note -----

    public bool Put(int orbit, int gap) => Orders(order => SolverOrder.Put(order, orbit, gap));
    public bool Move(int orbit, int by) => Orders(order => SolverOrder.Move(order, orbit, by));
    public bool Without(int orbit) => Orders(order => SolverOrder.Without(order, orbit));
    public bool PutLast(int orbit)
    {
        if (!Order.Contains(orbit)) return Put(orbit, Order.Count);
        host.Say(PlanForm.SetRow, HasPlace);
        return false;
    }

    private bool Orders(Func<IReadOnlyList<int>, IReadOnlyList<int>> to) => Set(PlanEdit.Order(to(Order)));

    // All of the edits or none. Whether the plan now says what they say; otherwise the reason was said.
    public bool Set(params PlanEdit[] edits)
    {
        if (Shown is not { } seen || present is not { } at)
        {
            // What the solver did not see is not changed. It is read now, for the next press.
            host.Say(PlanForm.SetRow, Note!);
            if (present is { } open) Reads(open);
            return false;
        }
        bool told = false;
        string? why = Settled(at.Opening, at.Session, seen.Record);
        if (why == null && !edits.All(edit => edit.In(Shown!) == edit.To)) why = edits.All(edit => edit.In(Shown!) == edit.In(seen)) ? Sends(edits, out _, out told) : Meanwhile;
        if (why != null && !told) host.Say(PlanForm.SetRow, why);
        return why == null;
    }

    // The keys on their way come first, and then the plan is read as it stands. Null: it is Shown, and is still that of this solve. Or why not.
    private string? Settled(string opening, string session, string solve)
    {
        if (host.Prepare() is { } not) return not;
        // A turn that ends under the reading leaves its answer, and is no change of the plan.
        for (int tries = 0; ; tries++)
        {
            if (present is not { } at) return SessionRows.NoSession;
            if ((at.Opening, at.Session) != (opening, session)) return OtherSolve;
            if (tries == SolveList.Tries) return SolveRail.Moved;
            Reads(at);
            if (present == at && !plan.Wants) break;
        }
        return Shown is not { } now ? plan.Untold?.Why ?? SolveRail.NotRead : now.Record != solve ? OtherSolve : null;
    }

    // Why the edits did not go, or null: the plan says what they say. told: a receipt says the reason itself.
    private string? Sends(PlanEdit[] edits, out bool busy, out bool told)
    {
        SentCall sent = host.Send(PlanForm.SetRow, PlanForm.Set(edits), Expect.Opening(present!.Opening));
        string? why = SolveHistory.NotRun(sent);
        (busy, told) = (sent.Busy, why != null && sent.Receipt != null);
        if (why != null) return why;
        plan.Due();
        if (present is { } after) Reads(after);
        return null;
    }

    // ----- the texts -----

    // The text of the open solve that a field is for, or null while the plan is not read. A field keeps it for as long as it is typed in.
    public PlanText? Text(int? orbit) => Shown is { } read && present is { } at ? new PlanText(at.Opening, at.Session, read.Record, orbit) : null;
    public PlanText? Tomorrow => Text(null);

    private bool Of(PlanText key) => Shown?.Record == key.Plan && present is { } at && (at.Opening, at.Session) == (key.Opening, key.Session);
    private static PlanEdit Edit(PlanText key, string? words) => key.Orbit is { } orbit ? PlanEdit.Note(orbit, words) : PlanEdit.Tomorrow(words);

    // What the host has, or null where it is the text of a solve that is not open.
    public string? Stored(PlanText key) => !Of(key) ? null : (key.Orbit is { } orbit ? Shown!.Tiles[orbit].Note : Shown!.Tomorrow) ?? "";
    // What the field shows: what is typed, and else what the host has.
    public string Words(PlanText key) => drafts.TryGetValue(key, out Draft? typed) ? typed.Text : Stored(key) ?? "";
    // Why what is typed is not kept yet, or null.
    public string? Why(PlanText key) => drafts.TryGetValue(key, out Draft? typed) ? typed.Why ?? (host.Unsent.Of(key) != null ? host.Unsent.Why : null) : null;
    // "460 of 500", near the end and over it.
    public string? Count(PlanText key) => PlanForm.Length(Words(key)) is >= Near and var length ? $"{PlanForm.Text(length)} of {PlanForm.Text(PlanForm.Most)}" : null;

    // What is typed and not kept, with its whole text, for the question before the program ends.
    public IReadOnlyList<(PlanText Text, string Name, string Words)> Unsaved => drafts.Where(one => !one.Value.Sent)
        .Select(one => (one.Key, one.Key.Orbit is { } orbit ? "Note of " + OrbitAtlas.Name(orbit) : "Line for tomorrow", one.Value.Text)).ToArray();

    public void Type(PlanText key, string words)
    {
        // Half a letter, from a broken paste, could only be kept as another text than it is.
        words = NotebookPage.Whole(words);
        if (words == Words(key)) return;
        host.Unsent.Let(key);
        drafts.TryGetValue(key, out Draft? had);
        string? kept = had?.Kept;
        // Back at what the host has, and not at what it only had when the solver began.
        if (kept == null && going?.Key != key && words == Stored(key)) drafts.Remove(key);
        else drafts[key] = new Draft(words, kept ?? had?.Was ?? Stored(key) ?? "", kept);
        Safe.Raise(Changed);
    }

    // The solver gives up what they typed. Where the words went already, the field shows what it showed before them, and that is to be saved.
    // Where the host kept some since the plan was read, it shows those.
    public void Let(PlanText key)
    {
        host.Unsent.Let(key);
        if (!drafts.TryGetValue(key, out Draft? had)) return;
        if (going is { Went: not null } now && now.Key == key) drafts[key] = new Draft(had.Was, had.Was);
        else if (had.Kept is { } kept) drafts[key] = new Draft(kept, kept, kept);
        else drafts.Remove(key);
        Safe.Raise(Changed);
    }

    // The solver leaves the field. What the host does not take stays in it with the reason.
    public void Save(PlanText key)
    {
        if (!drafts.TryGetValue(key, out Draft? typed) || typed.Sent) return;
        host.Unsent.Give(key, Unsaved.First(one => one.Text == key).Name, typed.Text, _ => Goes(key));
        Safe.Raise(Changed);
    }

    // Why the words wait for the session, or null: they went, or they stand in their field with the reason.
    private string? Goes(PlanText key)
    {
        if (!drafts.TryGetValue(key, out Draft? typed) || typed.Sent) return null;
        bool busy = false; string? why, went = null, tried = null;
        going = (key, null);
        try
        {
            why = Settled(key.Opening, key.Session, key.Plan);
            // What goes is what stands in the field now, whatever it was when the solver left it. It may be nothing any more.
            if (why == null && drafts.TryGetValue(key, out typed) && typed.Text != Stored(key))
            {
                tried = typed.Text;
                if (PlanForm.Length(tried) is > PlanForm.Most and var length) why = $"{PlanForm.Text(length)} characters: at most {PlanForm.Text(PlanForm.Most)} can be kept";
                else if (Stored(key) != typed.Was) why = Meanwhile;
                else
                {
                    going = (key, tried);
                    why = Sends([Edit(key, tried)], out busy, out _);
                    if (why == null) went = tried;
                }
            }
        }
        finally { going = null; }
        if (why == OtherSolve) why = OtherWords;
        // The solver may have typed on under the send, or given it up.
        if (drafts.TryGetValue(key, out Draft? still))
        {
            if (went != null) drafts[key] = still with { Was = went, Kept = went, Why = null };
            else if (still.Kept == null && still.Text == Stored(key)) drafts.Remove(key);
            else if (why != null && still.Text == (tried ?? still.Text)) drafts[key] = still with { Why = RowWords.Plain(why), Was = why == Meanwhile ? Stored(key) ?? still.Was : still.Was };
            Tidy();
        }
        return busy ? why : null;
    }
}
