using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2 wiring package P4: the window's readings of the open solve, which the host makes (renderer/bridge/host/src/readings.rs,
// version 1): the pages of its histories, what may be done with an entry, the macro library, the chosen macro and the
// draft's phases. This file writes the requests and reads the answers. It draws nothing and calls no host. The window makes
// no list of its own from receipts.

// The moment that a reading is of: the opening of the solve, which the host gives none twice, and the revision there. Two
// readings with the same moment tell the same solve in the same state. The present one is the newest receipt's
// (CommandReceipt.Moment): the opening of a solve gives a receipt too.
public sealed record SolveMoment(string Opening, string Session, long Epoch, string Identity, string Mode, string Head, long State, long Workspace, long Protection, string Digest)
{
    // The moment of the opening at a revision as the host writes one, or null where the text is none.
    public static SolveMoment? Of(string opening, string revision) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = J.Parse(revision);
        return Of(opening, document.RootElement);
    });

    internal static SolveMoment Of(string opening, JsonElement r)
    {
        if (string.IsNullOrEmpty(opening)) throw J.Error("opening", "a revision is of an opening");
        string Text(string field) => r.GetProperty(field).GetString() ?? throw J.Error(field, "a text is missing");
        long Number(string field) => r.GetProperty(field).GetInt64();
        return new(opening, Text("session"), Number("epoch"), Text("identity"), Text("mode"), Text("head"), Number("state"), Number("workspace"), Number("protection"), Text("digest"));
    }

    // The revision, as a row that reads the present state names it.
    public string Revision() => JsonSerializer.Serialize(new { session = Session, epoch = Epoch, identity = Identity, mode = Mode, head = Head, state = State, workspace = Workspace, protection = Protection, digest = Digest });
}

// A place that the solver marked, by the action that saved it: how many turns a return is and which orbits it makes better or
// worse, or Why there is none now. The Newest has the name; an older place of the name stays.
public sealed record SolveMark(long Saved, string Name, string Reference, bool Newest, long Entry, long? Finished, string? Utc, long Turns, string Better, string Worse, string? Why);

// Why the host, or this file, gives something not: the code and the words for the screen.
public sealed record SolveRefusal(string Code, string Why);

// What the host told, or why it told nothing. Only SolveTold has a value, so a reading that failed can never be taken for an
// empty list.
public abstract record SolveAnswer<T> where T : class;
public sealed record SolveTold<T>(SolveMoment Of, T Value) : SolveAnswer<T> where T : class;
public sealed record SolveUntold<T>(SolveRefusal Reason) : SolveAnswer<T> where T : class;

// One request and the reader of its answer.
public sealed record SolveRequest<T>(string Json, Func<JsonElement, T> Value) where T : class
{
    // What the answer says of the solve that stands at the present moment. An answer to another request, of another version or
    // of another opening, epoch or revision is refused, and so is one of which any part does not read.
    public SolveAnswer<T> Read(string answer, SolveMoment present) => CommandReceipt.Tried<SolveAnswer<T>>(() =>
    {
        using JsonDocument document = J.Parse(answer);
        JsonElement root = document.RootElement;
        CommandReceipt.Checked(root, "reading");
        if (!JsonNode.DeepEquals(JsonNode.Parse(root.GetProperty("request").GetRawText()), JsonNode.Parse(Json)))
            return Untold(SolveRequests.Foreign, SolveRequests.OfAnother);
        SolveMoment of = SolveMoment.Of(root.GetProperty("opening").GetString()!, root.GetProperty("revision"));
        if (of != present) return Untold(SolveRequests.Stale, SolveRequests.Changed);
        JsonElement value = root.GetProperty("value");
        if (SolveRequests.Refusal(root.GetProperty("refused")) is { } refusal) return new SolveUntold<T>(refusal);
        return value.ValueKind == JsonValueKind.Object ? new SolveTold<T>(of, Value(root)) : null;
    }) ?? Untold(SolveRequests.Unread, SessionFeed.Unreadable);

    // The call itself failed and gave no answer; why is the host's reason, if it has one.
    public SolveAnswer<T> Failed(string? why) => Untold(SolveRequests.Unread, RowWords.Plain(string.IsNullOrWhiteSpace(why) ? null : why) ?? SessionFeed.Unreadable);

    private static SolveUntold<T> Untold(string code, string why) => new(new SolveRefusal(code, why));
}

// What may be done, or why it cannot be (Refusal). Row and Args are what the window sends for it, Args as JSON text; Confirm
// says that the solver is asked first and that the args then have "confirm": true. A page only says whether a word can be
// copied or previewed; Recipe, and the row's args, come with the answer of SolveRequests.Action.
public sealed record SolveAction(string? Row, string? Args, bool Confirm, string? Recipe, SolveRefusal? Refusal)
{
    // The layer's hints give a code alone where they have no sentence. These are its words; another code keeps the last one.
    internal static readonly IReadOnlyDictionary<string, string> Words = new Dictionary<string, string>
    {
        ["KN5:stale.undo_superseded"] = "not possible from where the solve stands now",
        ["KN5:input.retained_tool_needs_jumble_off"] = "it needs Jumble off",
        ["KN2:protection.orbit_would_move"] = "it would move a protected orbit",
        ["KN5:capability.commits_paused"] = ExploreState.CommitRefusal,
        ["KN5:busy.commit_in_flight"] = "another step is still being saved",
        ["KN5:unknown_outcome.read_only_recovery"] = "the solve can only be read now",
    };
    public const string NotNow = "not possible now";

    public bool Can => Refusal == null;
    // How many steps a rollback takes, and how many turns a macro would have, where the host says so. The window never counts them itself.
    public long? Steps { get; init; } public long? Letters { get; init; }

    internal static SolveRefusal Hint(string reason) => Regex.IsMatch(reason, @"\A[A-Z]+[0-9]+:[a-z_]+\.[a-z_]+\z", RegexOptions.CultureInvariant)
        ? new(reason, Words.GetValueOrDefault(reason, NotNow)) : new("", RowWords.Plain(reason) ?? NotNow);
}

// Where the word or the change of an entry came from: turn, typed, macro, script, repair, import, way, part or workspace, each
// with the fields of its kind. From is what a part is of, or what a way stands around, whose kind is unknown where nobody knows it.
public sealed record SolveOrigin(string Kind, string? Record, long? Version, string? Document, string? Source, long? First, long? Of, SolveOrigin? From)
{
    /// <summary>A scramble's own numbers, which the host recorded.</summary>
    public long? Length { get; init; }
    public long? Seed { get; init; }
}
public sealed record SolvePlace(long Entry, long Applied);
public sealed record SolveWitness(string? Literal, string Before, string After);

// One entry of a history. Entry is its stable number, by which alone something is asked of it (SolveRequests.Action); its
// place in the list says nothing. State: applied, undone, not_undoable, or how it ended, with the entry EndedBy.
public sealed record SolveEntry(long Entry, string Class, string? Row, string State, long? EndedBy, long Letters, string? Utc, SolveOrigin? Origin,
    SolveWitness? Witness, SolvePlace? Partial, IReadOnlyDictionary<string, SolveAction> Actions, string? Notice, string? Import = null)
{
    // The line of the solve on which it stands (solve.tree). Only the moves have one.
    public long? Line { get; init; }
}

// A rollback that the last step belongs to: Landed of Of steps to the entry Target are done, and Resume goes on with it.
public sealed record SolveRollback(long Order, string? Gesture, string Direction, long Landed, long Of, long? Target, SolveAction? Resume);

// One page of a history, the newest entry first. At is the entry that the head stands at, 0 for the start; Reading and Next
// ask for the page after it, and Next is null on the last one; Before is the Next that this page was asked for with. Unrecorded
// says that times are missing because their notes could not be written.
public sealed record SolveHistoryPage(bool Layout, long? Before, IReadOnlyList<SolveEntry> Entries, long? Next, long At, SolvePlace? Inside, SolveAction Undo, SolveAction Redo, SolveAction? Start,
    SolveRollback? Rollback, string? Unrecorded, string Reading)
{
    // This page with the one that was asked for after it; null for any other page, so that a list skips and repeats nothing.
    public SolveHistoryPage? With(SolveHistoryPage later) => later.Layout == Layout && later.Reading == Reading && Next != null && later.Before == Next
        ? this with { Entries = Entries.Concat(later.Entries).ToArray(), Next = later.Next } : null;
}

public sealed record SolveWord(string Alphabet, long Length, string Literal);

// A macro of the library. Reference is what macro.select and macro.add take, as JSON text. Word is null where the record gives
// no macro, and Refusal says why the draft does not take it now; one without a word always has a refusal. Effect is what all its
// turns do together, as the host's text of [orbit, pieces, stickers], or null: not known, or, while Pending, still worked out.
// Sockets: the list that macro.socket.set keeps with its name, as the host's text, which SocketForm.Of reads.
public sealed record SolveMacro(string Record, long Version, string Name, string Reference, SolveWord? Word, SolveRefusal? Refusal,
    SolveMacroOrigin? Origin = null, string? Saved = null, SolveMacroTile? Tile = null, string Note = "", string? Effect = null, bool Pending = false, string Sockets = "[]");
// How it was saved, from which phase or entries, whether a program had a part in it, how many ways of the program's table it has,
// and whether a program that had a part in it read the state (Q9.5).
public sealed record SolveMacroOrigin(string Kind, string? Phase, long? First, long? Last, bool Program, int Ways, string? Import = null, bool ReadState = false)
{
    /// <summary>Of a copy: the change that made it, in the form that a row takes it, or null where it does not read.</summary>
    public string? Transform { get; init; }
    // The macro that it is a changed copy of, whatever its kind says (macro.variant.create), or null.
    public SolveVariant? Variant { get; init; }
}
// What a changed copy was made from, and how: turned (by Rotation), undone, or brought to a reference word. Other: in a way that this
// window does not know.
public enum VariantWay { Other, Inverse, Rotation, Reference }
public sealed record SolveVariant(string Record, long Version, VariantWay Way, int Rotation = 0);
public sealed record SolveMacroTile(int Lit, int Colour);
// One turn of a macro's word: its letter, the cell that it turns, and how.
public sealed record SolveTurn(int Letter, int Cell, string Turn);

// One page of the library, in the order of the names. After is the Next that it was asked for with.
public sealed record SolveLibraryPage(string? After, IReadOnlyList<SolveMacro> Macros, string? Next, string Reading)
{
    public SolveLibraryPage? With(SolveLibraryPage later) => later.Reading == Reading && Next != null && later.After == Next
        ? this with { Macros = Macros.Concat(later.Macros).ToArray(), Next = later.Next } : null;
}

// The chosen macro. Both are null where none is chosen; Gone says that the one that was chosen changed or went since.
public sealed record SolveChoice(SolveMacro? Macro, SolveRefusal? Gone);

// One part of a phase: the turns that the solver entered, or a kept word or macro at its version. Inverse: it stands there inverted.
public sealed record SolvePart(IReadOnlyList<int>? Letters, string? Record, long? Version, bool Inverse = false);

// One phase of the draft. Refusal says why it gives no word; else Turns counts it. Parts or Letters are null, and Notice says
// so, where they are too long to list.
public sealed record SolvePhase(string Phase, string Record, IReadOnlyList<SolvePart>? Parts, long? Turns, IReadOnlyList<int>? Letters, SolveRefusal? Refusal, string? Notice);
public sealed record SolveRecordingDraft(string Record, string Digest, long Turns, IReadOnlyList<int>? Letters);
public sealed record SolveRecording(string Name, long? Steps, SolveRecordingDraft? Draft);
public sealed record SolveRecordingState(string? Capturing, long CapturedSteps, IReadOnlyList<SolveRecording> Items);
// Committed: how many turns were just committed from it, or null once a new step is drafted.
public sealed record SolvePhases(SolvePhase Prepare, SolvePhase Core, SolvePhase Cleanup, SolveRecordingState? Recordings = null, long? Committed = null);

public sealed record SolveTimeReading(long? Seconds, bool Running, string? Since, bool Interrupted, string? Notice = null);

// The requests, each with the reader of its value. Every field that an answer must have is asked for: one that is missing makes
// the whole answer unread.
public static class SolveRequests
{
    public const int PageLimit = 200;
    public const string Stale = "KN5:stale.revision_changed", Foreign = "foreign", Unread = "unread";
    public const string Changed = "the solve changed after this was read", OfAnother = "the answer is to another request";

    // A page of the move history or the layout history; after a page, the one that goes on behind it.
    public static SolveRequest<SolveHistoryPage> History(bool layout, int limit = PageLimit, SolveHistoryPage? after = null)
    {
        string history = layout ? "layout" : "moves", from = after == null ? "null" : Text(after.Next ?? throw new ArgumentException("that page is the last one", nameof(after)));
        return new($"{{\"read\":\"history.page\",\"history\":\"{history}\",\"limit\":{Text(limit)},\"before\":{from},\"at\":{after?.Reading ?? "null"}}}", root =>
        {
            JsonElement page = root.GetProperty("value"), head = page.GetProperty("head");
            SolveEntry[] entries = page.GetProperty("entries").EnumerateArray().Select(Entry).ToArray();
            long? next = Number(page, "next"), before = after?.Next;
            foreach (SolveEntry entry in entries)
            {
                if (entry.Entry <= 0 || entry.Entry >= before) throw J.Error("entries", "an entry stands twice or out of its order");
                before = entry.Entry;
            }
            if (next != null && (entries.Length == 0 || next != before)) throw J.Error("next", "the cursor is not the last entry");
            long at = head.GetProperty("entry").GetInt64();
            if (at != 0 && entries.Length == 0) throw J.Error("entries", "the head stands at an entry and the page has none");
            return new SolveHistoryPage(layout, after?.Next, entries, next, at, layout ? null : Place(head.GetProperty("inside")),
                Action(head.GetProperty("undo")), Action(head.GetProperty("redo")), layout ? null : Action(head.GetProperty("start")), Rollback(page.GetProperty("rollback")),
                page.GetProperty("unrecorded") is { ValueKind: JsonValueKind.Object } left ? left.GetProperty("notice").GetString() : null, root.GetProperty("reading").GetRawText());
        });
    }

    // The newest step of the desk's history (ADR-D01.14), as a page of one entry. Nothing is asked of its entry here.
    public static SolveRequest<SolveHistoryPage> Desk() => new("{\"read\":\"history.page\",\"history\":\"desk\",\"limit\":1,\"before\":null,\"at\":null}", root =>
    {
        JsonElement page = root.GetProperty("value"), head = page.GetProperty("head");
        return new SolveHistoryPage(false, null, page.GetProperty("entries").EnumerateArray().Select(Entry).ToArray(), Number(page, "next"), head.GetProperty("entry").GetInt64(), null,
            Action(head.GetProperty("undo")), Action(head.GetProperty("redo")), null, null, null, root.GetProperty("reading").GetRawText());
    });

    // What "undo", "redo", "rollback", "partial", "copy", "preview", "save" or "branch" is for the entry of that page. Entry 0 is
    // the start, for a rollback only. keep is how many turns of the entry a partial undo leaves; from, the first entry of a save.
    public static SolveRequest<SolveAction> Action(SolveHistoryPage page, long entry, string action, long? keep = null, long? from = null) => new(
        $"{{\"read\":\"history.action\",\"history\":\"{(page.Layout ? "layout" : "moves")}\",\"at\":{page.Reading},\"entry\":{Text(entry)},\"action\":{JsonSerializer.Serialize(action)}{(keep is { } turns ? ",\"move\":" + Text(turns) : "")}{(from is { } first ? ",\"from\":" + Text(first) : "")}}}",
        root => Action(root.GetProperty("value")));

    public static SolveRequest<SolveLibraryPage> Library(int limit = PageLimit, SolveLibraryPage? after = null)
    {
        string from = after == null ? "null" : JsonSerializer.Serialize(after.Next ?? throw new ArgumentException("that page is the last one", nameof(after)));
        return new($"{{\"read\":\"macro.library\",\"limit\":{Text(limit)},\"after\":{from},\"at\":{after?.Reading ?? "null"}}}", root =>
        {
            JsonElement page = root.GetProperty("value");
            SolveMacro[] macros = page.GetProperty("macros").EnumerateArray().Select(Macro).ToArray();
            string? next = Words(page, "next");
            if (macros.Select(macro => macro.Record).Append(after?.Next).Distinct().Count() != macros.Length + 1) throw J.Error("macros", "a macro stands twice");
            if (next != null && (macros.Length == 0 || macros[^1].Record != next)) throw J.Error("next", "the cursor is not the last macro");
            return new SolveLibraryPage(after?.Next, macros, next, root.GetProperty("reading").GetRawText());
        });
    }

    // The turns of a macro after the first ones, as many as a page has: next says where they end.
    public static SolveRequest<SolveTurn[]> Word(string macro, int after) => new($"{{\"read\":\"macro.word\",\"macro\":{macro},\"after\":{Text(after)},\"limit\":1000}}", root =>
        root.GetProperty("value") is var page && page.GetProperty("turns").EnumerateArray().Select(turn => new SolveTurn(turn.GetProperty("letter").GetInt32(), turn.GetProperty("cell").GetInt32(), turn.GetProperty("turn").GetString()!)).ToArray() is var turns
            && turns.Length > 0 && after + turns.Length == (Number(page, "next") ?? page.GetProperty("length").GetInt64()) ? turns : throw J.Error("turns", "the page does not end where it says"));

    public static readonly SolveRequest<SolveChoice> Selected = new("{\"read\":\"macro.selected\"}", root =>
    {
        JsonElement value = root.GetProperty("value"), macro = value.GetProperty("macro");
        return new SolveChoice(macro.ValueKind == JsonValueKind.Null ? null : Macro(macro), Refusal(value.GetProperty("refusal")));
    });

    public static readonly SolveRequest<SolvePhases> Phases = new("{\"read\":\"draft.phases\"}", root =>
    {
        JsonElement value = root.GetProperty("value");
        SolvePhase[] phases = value.GetProperty("phases").EnumerateArray().Select(Phase).ToArray();
        if (!phases.Select(phase => phase.Phase).SequenceEqual(new[] { "Prepare", "Core", "Cleanup" })) throw J.Error("phases", "the draft has three phases");
        SolveRecordingState? recordings = value.TryGetProperty("recordings", out JsonElement rec) ? Recordings(rec) : null;
        return new SolvePhases(phases[0], phases[1], phases[2], recordings, value.TryGetProperty("committed", out JsonElement turns) && turns.ValueKind != JsonValueKind.Null ? turns.GetInt64() : null);
    });

    // The marked places, the newest first, as many as a page has.
    public static readonly SolveRequest<SolveMark[]> Marks = new($"{{\"read\":\"checkpoints\",\"limit\":{PageLimit},\"after\":null}}", root =>
        root.GetProperty("value").GetProperty("marks").EnumerateArray().Select(Mark).ToArray());

    public static readonly SolveRequest<SolveTimeReading> Time = new("{\"read\":\"solve.time\"}", root =>
    {
        JsonElement v = root.GetProperty("value"); long? seconds = Number(v, "seconds"); bool running = v.GetProperty("running").GetBoolean();
        if (seconds < 0 || (running && seconds == null)) throw J.Error("seconds", "invalid solve time");
        return new SolveTimeReading(seconds, running, Words(v, "since"), v.GetProperty("interrupted").GetBoolean(), Notice(v));
    });

    private static SolveMark Mark(JsonElement of)
    {
        JsonElement way = of.GetProperty("return");
        string? why = way.TryGetProperty("unavailable", out JsonElement none) ? none.GetString() ?? throw J.Error("return", "a reason is missing") : null;
        string Orbits(string side) => why != null ? "" : Runs(way.GetProperty(side).EnumerateArray().Select(orbit => orbit.GetInt32()));
        return new(of.GetProperty("saved").GetInt64(), Words(of, "name")!, of.GetProperty("checkpoint").GetRawText(), of.GetProperty("current").GetBoolean(), of.GetProperty("entry").GetInt64(),
            Number(of, "finished"), Words(of, "utc"), why == null ? way.GetProperty("turns").GetInt64() : 0, Orbits("better"), Orbits("worse"), why);
    }

    // Numbers in their order, a run of three or more by its ends: 0 to 4, 7.
    private static string Runs(IEnumerable<int> numbers) => string.Join(", ", numbers.Select((n, at) => (N: n, Run: n - at)).GroupBy(one => one.Run, one => one.N)
        .Select(run => run.Count() < 3 ? string.Join(", ", run) : $"{run.First()} to {run.Last()}"));

    internal static SolveRefusal? Refusal(JsonElement of)
    {
        if (of.ValueKind == JsonValueKind.Null) return null;
        return new(of.GetProperty("code").GetString()!, RowWords.Plain(of.GetProperty("message").GetString()) ?? throw J.Error("message", "a reason is missing"));
    }

    private static string Text(long value) => value.ToString(CultureInfo.InvariantCulture);
    private static string? Words(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: not JsonValueKind.Null } text ? text.GetString() : null;
    private static long? Number(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: not JsonValueKind.Null } number ? number.GetInt64() : null;
    private static string? Notice(JsonElement of) => of.TryGetProperty("notice", out JsonElement notice) ? notice.GetString() : null;
    private static IReadOnlyList<int>? Letters(JsonElement of) => of.ValueKind == JsonValueKind.Null ? null : of.EnumerateArray().Select(letter => letter.GetInt32()).ToArray();
    private static SolvePlace? Place(JsonElement of) => of.ValueKind == JsonValueKind.Null ? null : new(of.GetProperty("entry").GetInt64(), of.GetProperty("applied").GetInt64());

    private static SolveAction Action(JsonElement of)
    {
        string? Raw(string field) => of.TryGetProperty(field, out JsonElement value) ? value.GetRawText() : null;
        if (of.TryGetProperty("unavailable", out JsonElement why)) return new(null, null, false, null, SolveAction.Hint(why.GetString()!));
        string? row = of.TryGetProperty("row", out JsonElement named) ? named.GetString() : null, recipe = Raw("recipe");
        // A page's hint for a word names its entry, and the answer has the word itself.
        if (row == null && recipe == null && Raw("entry") == null) throw J.Error("action", "it neither can be done nor says why");
        return new(row, Raw("args"), of.TryGetProperty("confirm", out JsonElement confirm) && confirm.GetBoolean(), recipe, null)
            { Steps = of.TryGetProperty("steps", out JsonElement steps) ? steps.GetInt64() : null, Letters = of.TryGetProperty("letters", out JsonElement letters) ? letters.GetInt64() : null };
    }

    internal static SolveOrigin? Origin(JsonElement of)
    {
        if (of.ValueKind == JsonValueKind.Null) return null;
        string? Given(string field) => of.TryGetProperty(field, out JsonElement value) ? value.GetString() : null;
        long? Count(string field) => of.TryGetProperty(field, out JsonElement value) ? value.GetInt64() : null;
        return new(of.GetProperty("kind").GetString()!, Given("record"), Count("version"), Given("document"), Given("source"), Count("first"), Count("of"),
            of.TryGetProperty("from", out JsonElement from) ? Origin(from) ?? new("unknown", null, null, null, null, null, null, null) : null) { Length = Count("length"), Seed = Count("seed") };
    }

    private static SolveEntry Entry(JsonElement e)
    {
        JsonElement witness = e.GetProperty("witness");
        var actions = e.GetProperty("actions").EnumerateObject().ToDictionary(action => action.Name, action => Action(action.Value));
        return new(e.GetProperty("entry").GetInt64(), e.GetProperty("class").GetString()!, Words(e, "row"), e.GetProperty("state").GetString()!, Number(e, "ended_by"), e.GetProperty("letters").GetInt64(),
            Words(e, "utc"), Origin(e.GetProperty("origin")),
            witness.ValueKind == JsonValueKind.Null ? null : new(Words(witness, "literal"), witness.GetProperty("pre").GetString()!, witness.GetProperty("post").GetString()!),
            Place(e.GetProperty("partial")), actions, Notice(e), MacroFiles.ReadImport(e)) { Line = e.TryGetProperty("line", out _) ? Number(e, "line") : null };
    }

    private static SolveRollback? Rollback(JsonElement of) => of.ValueKind == JsonValueKind.Null ? null
        : new(of.GetProperty("order").GetInt64(), Words(of, "gesture"), of.GetProperty("direction").GetString()!, of.GetProperty("landed").GetInt64(), of.GetProperty("of").GetInt64(), Number(of, "target"),
            of.GetProperty("resume") is { ValueKind: JsonValueKind.Object } resume ? Action(resume) : null);

    private static SolveMacro Macro(JsonElement m)
    {
        JsonElement reference = m.GetProperty("reference"), word = m.GetProperty("word");
        SolveRefusal? refusal = Refusal(m.GetProperty("refusal"));
        if (word.ValueKind == JsonValueKind.Null && refusal == null) throw J.Error("macros", "a macro without a word says why");
        return new(reference.GetProperty("record").GetString()!, reference.GetProperty("version").GetInt64(), m.GetProperty("name").GetString()!, reference.GetRawText(),
            word.ValueKind == JsonValueKind.Null ? null : new(word.GetProperty("alphabet").GetString()!, word.GetProperty("length").GetInt64(), word.GetProperty("literal").GetString()!), refusal,
            MacroOrigin(m.GetProperty("origin"), m.GetProperty("ways").GetArrayLength(), MacroFiles.ReadImport(m)), Words(m, "saved"), m.GetProperty("tile") is { ValueKind: JsonValueKind.Object } tile ? new(tile.GetProperty("lit").GetInt32(), tile.GetProperty("colour").GetInt32()) : null,
            m.GetProperty("note").GetString()!, m.GetProperty("effect") is { ValueKind: JsonValueKind.Array } effect ? effect.GetRawText() : null, m.GetProperty("pending").GetBoolean(), SocketForm.Json(SocketForm.Read(m.GetProperty("sockets"))));
    }

    private static SolveMacroOrigin? MacroOrigin(JsonElement of, int ways, string? rowImport = null)
    {
        if (of.ValueKind == JsonValueKind.Null) return rowImport == null ? null : new("", null, null, null, false, ways, rowImport);
        JsonElement? entries = of.GetProperty("entries") is { ValueKind: JsonValueKind.Object } some ? some : null;
        return new(of.GetProperty("kind").GetString()!, Words(of, "phase"), entries?.GetProperty("first").GetInt64(), entries?.GetProperty("last").GetInt64(), of.GetProperty("label").ValueKind != JsonValueKind.Null, ways, rowImport ?? MacroFiles.ReadImport(of),
            of.GetProperty("label") is { ValueKind: JsonValueKind.Object } label && label.TryGetProperty("read_state", out JsonElement read) && read.ValueKind == JsonValueKind.True)
            { Variant = of.TryGetProperty("variant", out JsonElement variant) && variant.ValueKind != JsonValueKind.Null ? Variant(variant) : null, Transform = of.TryGetProperty("variant", out JsonElement made) && made.ValueKind != JsonValueKind.Null ? Asked(made.GetProperty("transform")) : null };
    }

    // A way that is none of the engine's is Other: the library is read, and nobody is told a way that is not the copy's.
    private static SolveVariant Variant(JsonElement of)
    {
        JsonElement how = of.GetProperty("transform"); int turned = 0;
        JsonProperty? only = how.ValueKind == JsonValueKind.Object && how.EnumerateObject().ToArray() is [var one] ? one : null;
        VariantWay way = how.ValueKind == JsonValueKind.String && how.GetString() == "inverse" ? VariantWay.Inverse
            : only is { Name: "rotation", Value.ValueKind: JsonValueKind.Number } turn && turn.Value.TryGetInt32(out turned) && turned is >= 0 and < StencilRequests.Rotations ? VariantWay.Rotation
            : only is { Name: "reference", Value.ValueKind: JsonValueKind.Array } ? VariantWay.Reference : VariantWay.Other;
        return new(of.GetProperty("record").GetString()!, of.GetProperty("version").GetInt64(), way, way == VariantWay.Rotation ? turned : 0);
    }

    // A record keeps a reference word as the one part that a phase of the draft would have, or as none; a row takes a macro at its version or turns.
    private static string? Asked(JsonElement how)
    {
        if (how.ValueKind != JsonValueKind.Object || !how.TryGetProperty("reference", out JsonElement parts) || parts.ValueKind != JsonValueKind.Array) return how.GetRawText();
        if (parts.GetArrayLength() == 0) return "{\"reference\":{\"recipe\":[]}}";
        if (parts.GetArrayLength() > 1 || parts[0].ValueKind != JsonValueKind.Object) return null;
        JsonElement part = parts[0];
        return part.TryGetProperty("record", out JsonElement record) && part.TryGetProperty("version", out JsonElement version) ? $"{{\"reference\":{{\"record\":{record.GetRawText()},\"version\":{version.GetRawText()}}}}}"
            : part.TryGetProperty("letters", out JsonElement letters) ? $"{{\"reference\":{{\"recipe\":[{{\"kind\":\"word\",\"moves\":{letters.GetRawText()}}}]}}}}" : null;
    }

    private static SolvePhase Phase(JsonElement p)
    {
        JsonElement parts = p.GetProperty("parts");
        SolvePart[]? listed = parts.ValueKind == JsonValueKind.Null ? null : parts.EnumerateArray().Select(part => part.TryGetProperty("letters", out JsonElement letters)
            ? new SolvePart(Letters(letters), null, null, Inverted(part)) : new SolvePart(null, part.GetProperty("record").GetString()!, part.GetProperty("version").GetInt64(), Inverted(part))).ToArray();
        // The host gives the field only where it is true.
        static bool Inverted(JsonElement part) => part.TryGetProperty("inverse", out JsonElement inverse) && inverse.GetBoolean();
        var phase = new SolvePhase(p.GetProperty("phase").GetString()!, p.GetProperty("record").GetString()!, listed, Number(p, "turns"), Letters(p.GetProperty("letters")),
            Refusal(p.GetProperty("refusal")), Words(p, "notice"));
        bool whole = phase.Refusal != null || phase.Turns is { } turns && (phase.Letters?.Count ?? turns) == turns && (phase.Letters != null || phase.Notice != null);
        return whole && (listed != null || phase.Notice != null) ? phase : throw J.Error("phases", "a phase is not whole and does not say so");
    }

    private static SolveRecordingState Recordings(JsonElement r)
    {
        JsonElement cap = r.GetProperty("capturing");
        (string? name, long steps) = cap.ValueKind == JsonValueKind.Null ? (null, 0L) : (cap.GetProperty("name").GetString()!, cap.GetProperty("steps").GetInt64());
        SolveRecording[] items = r.GetProperty("items").EnumerateArray().Select(item =>
        {
            JsonElement d = item.GetProperty("draft");
            SolveRecordingDraft? draft = d.ValueKind == JsonValueKind.Null ? null : new(d.GetProperty("record").GetString()!, d.GetProperty("digest").GetString()!, d.GetProperty("turns").GetInt64(), Letters(d.GetProperty("letters")));
            return new SolveRecording(item.GetProperty("name").GetString()!, Number(item, "steps"), draft);
        }).ToArray();
        return new(name, steps, items);
    }
}
