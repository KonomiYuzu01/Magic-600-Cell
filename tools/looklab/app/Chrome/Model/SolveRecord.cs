using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 gap package 11w: the record of a solve, without the window that draws it (Ui/RecordView.cs). The host works out all of it
// (renderer/bridge/host/src/readings.rs, solve.record); what it gives as null is not known, and is said to be not known here.

// A step that finished orbits, or, among SolveRecord.Elsewhere, one that has words and finishes nothing now.
public sealed record RecordStep(long Entry, string? Utc, IReadOnlyList<(int Orbit, long Pieces)> Orbits, string? Words);
// What words or a file are of: a step of a solve, or the whole solve.
public readonly record struct RecordPlace(long Solve, long? Entry);
// A line on which the solve stands finished, where that is neither the line that counts nor the one where the solver is: its number, the
// solver's name for it or null, and the step that finished it.
public sealed record RecordLine(long Line, string? Name, long Entry, string? Utc);

public sealed record SolveRecord(long Solve, bool Jumble, string? Start, bool Practice, bool? Complete, IReadOnlyList<RecordStep>? Finished, IReadOnlyList<RecordStep> Elsewhere,
    string? Words, string File, long? Days, long? Turns, IReadOnlyList<(string Name, long Times)>? Macros)
{
    // When its last step was made: the day in the name of its file.
    public string? Last { get; init; }
    // P11: how many steps the solver made in it.
    public long? Commits { get; init; }
    // P3.28: where it stands finished beside the line of this record, or null. P3.29: how many turns only other lines have.
    public RecordLine? FinishedOn { get; init; }
    public long Tried { get; init; }
    public const string Row = "session.completion", Note = "solve.record.note", Export = "file.solve.record.export";

    public static SolveRequest<SolveRecord> Request(long solve) => new($"{{\"read\":\"solve.record\",\"solve\":{RecordText.Plain(solve)}}}", root =>
    {
        JsonElement r = root.GetProperty("value");
        long? number(string name) => r.GetProperty(name) is { ValueKind: not JsonValueKind.Null } given ? given.GetInt64() : null;
        return new SolveRecord(r.GetProperty("solve").GetInt64(), r.GetProperty("puzzle").GetString() == "jumble-on", r.GetProperty("start").GetString(), r.GetProperty("practice").GetBoolean(),
            r.GetProperty("complete") is { ValueKind: not JsonValueKind.Null } whole ? whole.GetBoolean() : null, Steps(r.GetProperty("finished")), Steps(r.GetProperty("elsewhere"))!, Said(r),
            r.GetProperty("file").GetString()!, number("days"), number("turns"), All(r.GetProperty("macros"), one => (one.GetProperty("name").GetString()!, one.GetProperty("times").GetInt64())))
            { Last = r.GetProperty("last").GetString(), Commits = r.TryGetProperty("commits", out JsonElement made) && made.ValueKind == JsonValueKind.Number ? made.GetInt64() : null,
                FinishedOn = r.TryGetProperty("finished_on", out JsonElement on) && on.ValueKind == JsonValueKind.Object ? new(on.GetProperty("line").GetInt64(), on.GetProperty("name").GetString(), on.GetProperty("entry").GetInt64(), on.GetProperty("utc").GetString()) : null,
                Tried = r.TryGetProperty("tried", out JsonElement tried) && tried.ValueKind == JsonValueKind.Number ? tried.GetInt64() : 0 };
    });

    private static T[]? All<T>(JsonElement list, Func<JsonElement, T> one) => list.ValueKind == JsonValueKind.Null ? null : list.EnumerateArray().Select(one).ToArray();
    private static string? Said(JsonElement of) => of.GetProperty("words") is { ValueKind: not JsonValueKind.Null } words ? words.GetProperty("text").GetString() : null;
    private static RecordStep[]? Steps(JsonElement steps) => All(steps, one => new RecordStep(one.GetProperty("entry").GetInt64(), one.GetProperty("utc").GetString(),
        one.TryGetProperty("orbits", out JsonElement orbits) ? All(orbits, of => (of.GetProperty("orbit").GetInt32(), of.GetProperty("pieces").GetInt64()))! : Array.Empty<(int, long)>(), Said(one)));

    // Solved: every label home by the host, in a solve that the host saw start mixed. From home or from an unknown start it is not.
    public bool Whole => Complete == true && Start == "mixed";
    public RecordStep? Step(long? entry) => entry == null ? null : (Finished ?? Array.Empty<RecordStep>()).Concat(Elsewhere).FirstOrDefault(step => step.Entry == entry);
}

// The record in words.
public static class RecordText
{
    public const string Sentence = "A true milestone in human capabilities, congratulations", Reading = "Reading the record\u2026", NotWhole = "This solve is not solved now: its record is in the layout Finish",
        NoteHere = "write them in the record itself", FileHere = "press \u201cSave as file\u201d in the record", OtherSolve = "nothing was saved: the file was chosen for another solve",
        WordsFirst = "nothing was saved: your words could not be kept first",
        OtherWords = "Not saved: these words are for another solve", GoneStep = "Not saved: this step finishes nothing now";
    private const string Dot = " \u00b7 ", Home = "home from the start";

    internal static string Plain(long n) => n.ToString(CultureInfo.InvariantCulture);
    internal static string Number(long n) => n.ToString("N0", CultureInfo.InvariantCulture);
    private static string Copy(bool practice) => practice ? "Practice copy" + Dot : "";
    private static string Known(long? n, string one) => n is { } count ? Number(count) + " " + one + (count == 1 ? "" : "s") : one + "s not known";

    public static string Solved(bool practice) => $"{Copy(practice)}Solved{Dot}{Number(CorePlaces.Slots)} labels checked";
    public static string Colours(long? left, bool practice) => $"{Copy(practice)}Colours restored{Dot}{(left is { } n ? Known(n, "piece") + " not at home" : "how many pieces are not at home is not known")}";
    // leaves: the step at which a line leaves the one before it, where that is read. A solve that is finished on another line is finished, and
    // says where (owner, 1 January 2027).
    public static string On(string? name, long? leaves) => name is { Length: > 0 } ? $"Finished on the line \u201c{name}\u201d" : leaves is { } step ? $"Finished on a line from step {Plain(step)}" : "Finished on another line";
    public static string Head(SolveRecord r, Func<long, long?>? leaves = null) => Copy(r.Practice) + (r.Jumble ? "Jumble on" + Dot : "") + (r.Whole ? Solved(false) : r.FinishedOn is { } other ? On(other.Name, leaves?.Invoke(other.Line)) : r.Complete switch
    {
        null => "Whether it is solved is not known",
        true => "Every label is home" + Dot + (r.Start == null ? "how this solve started is not known" : "this solve did not start mixed"),
        _ => r.Finished == null ? "How many orbits are finished is not known" : $"{r.Finished.Sum(step => step.Orbits.Count)} of {OrbitAtlas.Count} orbits finished",
    });
    public static string Counts(SolveRecord r) => Known(r.Days, "day") + Dot + Known(r.Turns, "turn") + (r.Tried > 0 ? $". {Number(r.Tried)} more {(r.Tried == 1 ? "was" : "were")} tried on other lines." : "");
    public static string Macros(SolveRecord r) => r.Macros == null ? "Macros: not known" : r.Macros.Count == 0 ? "No macro used" : "";
    public static string Used(string name, long times) => $"{name}, used {Known(times, "time")}";
    // What was home when the solve began stands at the entry that is the solve itself, and was not finished in it.
    public static string Ends(SolveRecord r) => r.Finished == null ? "Finished orbits: not known" : r.Finished.Where(step => step.Entry != r.Solve).ToArray() is not [var first, ..] done ? "No orbit finished yet"
        : $"First {Orbits(first)}{Dot}last {Orbits(done[^1])}";
    private static string Orbits(RecordStep step) => OrbitAtlas.Name(step.Orbits[0].Orbit) + (step.Orbits.Count > 1 ? " +" + Plain(step.Orbits.Count - 1) : "");
    private static string When(SolveRecord r, RecordStep step, TimeZoneInfo zone) => step.Entry == r.Solve ? Home : SolveHistoryWords.Time(step.Utc, zone) ?? "date not known";
    public static string Tip(SolveRecord r, RecordStep step, int orbit, TimeZoneInfo zone) =>
        OrbitAtlas.Name(orbit) + Dot + Known(step.Orbits.First(one => one.Orbit == orbit).Pieces, "piece") + Dot + When(r, step, zone) + (step.Words is { } said ? "\n" + said : "");
    public static string Title(SolveRecord r, RecordPlace place, TimeZoneInfo zone) => place.Solve != r.Solve ? "Words for another solve" : place.Entry == null ? "Words for the whole solve"
        : r.Step(place.Entry) is not { Orbits.Count: > 0 } step ? "Words for a step that finishes nothing now" : Orbits(step) + Dot + When(r, step, zone);
    // The first words of a text in one line, for a question.
    public static string Short(string text)
    {
        string line = string.Join(" ", text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries)); int cut = line.Length <= 40 ? line.Length : Math.Max(line.LastIndexOf(' ', 40), 20);
        return $"Words of the record: \u201c{line[..cut]}{(cut < line.Length ? "\u2026" : "")}\u201d";
    }
    // The day in a name is the one that the record shows, not the host's, which is that of UTC. A stretch has the day of its own step,
    // and none where that is not known; the whole solve then has the host's name.
    public static string Name(SolveRecord r, RecordStep? step, TimeZoneInfo zone) => SolveHistoryWords.Time(step == null ? r.Last : step.Utc, zone) is { } time ? $"600-cell-solve-{time[..10]}.json" : step == null ? r.File : "600-cell-solve.json";
}

// A file that the solver asked for, for the opening and the place that they saw then.
public sealed record RecordFile(string Opening, RecordPlace Of, bool Words, string Name)
{
    internal static string Record(RecordPlace of) => $"\"record\":{{\"solve\":{RecordText.Plain(of.Solve)},\"entry\":{(of.Entry is { } entry ? RecordText.Plain(entry) : "null")}}}";
    // destination: the folder by the host's name for it, and the file.
    public string Args(string destination) => $"{{{Record(Of)},\"destination\":{JsonSerializer.Serialize(destination)},\"words\":{(Words ? "true" : "false")}}}";
}

public interface IRecordHost : ISolveReader
{
    SentCall Send(string row, string args, string expect);
    // Whether one of its name is there, and the question whether that one may go, whose yes comes back as Write with replace.
    bool IsThere(SentCall sent);
    void Ask(RecordFile file, string destination);
    void Say(string words, bool warns);
    // Where words wait while a long act has the session.
    Unsent Unsent { get; }
}

/// <summary>The record of the open solve, the place that the solver chose in it, and their words for each place until the host has
/// them. It sends two rows, the words and the file, and each for the opening and the solve that they were made for.</summary>
public sealed class RecordModel
{
    // As many characters as the host keeps.
    public const int Most = 2000;
    // Typed words. Later: they go once the present state is read. Sent: the host took them, and they stand here until it is. Given: what
    // it took before these were typed, so that is what stands, until it is read.
    private sealed record Draft(string Text, string? Why = null, bool Sent = false, bool Later = false, string? Given = null);
    private readonly IRecordHost host; private readonly TimeZoneInfo zone;
    private readonly Dictionary<RecordPlace, Draft> drafts = new();
    private SolveMoment? present, of; private string? session, untold; private long? solve; private bool due;
    private readonly List<(ulong Job, RecordFile File, string Destination, string Name)> writes = new();

    public RecordModel(IRecordHost host, TimeZoneInfo? zone = null)
    {
        (this.host, this.zone) = (host, zone ?? TimeZoneInfo.Local);
        host.Unsent.Went += Redraw;
    }
    public event Action? Changed;
    public SolveMoment? Present => present;
    public SolveRecord? Shown { get; private set; }
    // Whether the record is that of the puzzle as it stands, which a change of the layout leaves as it is.
    public bool Now => Shown != null && of!.Digest == present?.Digest;
    public bool Known => Now || untold != null;
    // An earlier record does not say that the puzzle is solved.
    public string Head => untold ?? (present == null ? SessionRows.NoSession : Shown == null || Shown.Complete != false && !Now ? RecordText.Reading : RecordText.Head(Shown, Leaves));
    // At which step a line leaves another, as the tree of the history has it, and null where it is not read.
    public Func<long, long?> Leaves { get; set; } = _ => null;
    public RecordPlace Place { get; private set; }
    public bool WithWords { get; set; }
    // Why the row opens no window: the head says it where the puzzle is whole, or where nobody knows.
    public string Refusal => Now && Shown! is { Complete: false, FinishedOn: null } ? RecordText.NotWhole : Head;

    private RecordStep? Chosen => Place.Solve == Shown?.Solve ? Shown.Step(Place.Entry) : null;
    private string Stands => Place == new RecordPlace(Shown?.Solve ?? -1, null) ? Shown!.Words ?? "" : Chosen?.Words ?? "";
    // The step that is the solve itself was no step of the solver's.
    public bool Writes => Shown != null && Place.Entry != Place.Solve && (drafts.ContainsKey(Place) || Place.Entry == null || Chosen != null);
    public bool Files => Place == new RecordPlace(Shown?.Solve ?? -1, null) || Place.Entry != Place.Solve && Chosen is { Orbits.Count: > 0 };
    public string Text => drafts.TryGetValue(Place, out Draft? typed) ? typed.Text : Stands;
    public string? Why => drafts.TryGetValue(Place, out Draft? typed) ? typed.Why ?? (typed.Later ? untold : host.Unsent.Of(Place) != null ? host.Unsent.Why : null) : null;
    // Words without a step of this solve to press for them: the host's own, and those that are typed here.
    public IReadOnlyList<RecordPlace> Loose => Shown is not { } r ? Array.Empty<RecordPlace>() : r.Elsewhere.Select(step => new RecordPlace(r.Solve, step.Entry))
        .Concat(drafts.Keys.Where(place => place.Solve != r.Solve || place.Entry != null && r.Step(place.Entry) == null)).Distinct().ToArray();
    // By their beginning, and what exactly they are.
    public IReadOnlyList<(string Name, string Of)> Unsaved => drafts.Where(one => !one.Value.Sent).Select(one => (RecordText.Short(one.Value.Text), $"{one.Key}: {one.Value.Text}")).ToArray();

    private void Redraw() => Safe.Raise(Changed);
    public void Close() { Forget(); Redraw(); }
    private void Forget() { foreach (RecordPlace place in drafts.Keys) host.Unsent.Let(place); drafts.Clear(); writes.Clear(); (present, of, Shown, session, untold, solve, due, Place, WithWords) = (null, null, null, null, null, null, false, default, false); }

    public void Take(CommandReceipt receipt)
    {
        if (receipt.Job is { } job && writes.FindIndex(one => one.Job == job) is >= 0 and int at)
        {
            var (_, file, destination, name) = writes[at];
            writes.RemoveAt(at);
            if (receipt is { Outcome: CommandOutcome.Refused, Code: "KN5:input.confirmation_required" } || host.IsThere(new SentCall(SentState.Ended, job) { Receipt = receipt }))
                host.Ask(file, destination);
            else
            {
                // A file changes no state of the solve: the host's word for one that was written is "no effect".
                bool saved = receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;
                host.Say(saved ? SavedLine(file, destination) : $"{name} was not saved: {RowWords.Plain(receipt.Message) ?? SessionFeed.OutcomeUnknown}", !saved);
            }
        }
        if (receipt.Moment is { } same && same == present) return;
        // Another session has other solves, whose numbers may be the same. The solver was asked before their words went.
        if (receipt.Moment is { } now && now.Session != session) { Forget(); session = now.Session; }
        (present, solve) = (receipt.Moment, null); (due, untold) = (present != null, present == null ? SessionFeed.Unreadable : null);
        Redraw();
    }

    // At most one reading, after a change alone. First which solve is open, which a reset or its undo changes, then its record.
    public void Step(bool seen, bool waits)
    {
        // Words that were typed before the state changed go once it is read, whether the record is in sight or not.
        if (!seen && !drafts.Values.Any(typed => typed.Later) || waits || !due || present is not { } at) return;
        due = false; SolveRefusal? why = null; SolveRecord? record = null;
        if (solve is { } number)
        {
            SolveAnswer<SolveRecord> told = host.Read(SolveRecord.Request(number), at);
            (record, why) = ((told as SolveTold<SolveRecord>)?.Value, (told as SolveUntold<SolveRecord>)?.Reason);
        }
        else
        {
            SolveAnswer<SolveFacts> told = host.Read(SolveFacts.Request, at); why = (told as SolveUntold<SolveFacts>)?.Reason;
            if (told is SolveTold<SolveFacts> facts && !due && at == present) { (solve, due) = (facts.Value.Entry, true); return; }
        }
        // What changed under the reading leaves its answer.
        if (due || at != present) return;
        untold = why?.Why;
        if (record != null) Show(record, at);
        Redraw();
    }

    private void Show(SolveRecord record, SolveMoment at)
    {
        bool first = Shown == null; (Shown, of) = (record, at);
        // What the host has now is typed no more, and what waited for this reading goes.
        foreach ((RecordPlace place, Draft typed) in drafts.ToArray())
            if (typed.Sent || place.Solve == record.Solve && (place.Entry == null ? record.Words : record.Step(place.Entry)?.Words) == typed.Text) drafts.Remove(place);
            else
            {
                if (typed.Given != null && place.Solve == record.Solve) drafts[place] = typed with { Given = null };
                if (typed.Later) Save(place);
            }
        if (Shown == record && (first || !drafts.ContainsKey(Place) && !(Place.Solve == record.Solve && (Place.Entry == null || Chosen != null)))) (Place, WithWords) = (new(record.Solve, null), false);
    }

    public void Choose(RecordPlace place) { Save(); (Place, WithWords) = (place, false); Redraw(); }

    public void Type(string text)
    {
        if (!Writes || text == Text) return;
        // Words that waited go again when the solver leaves them.
        host.Unsent.Let(Place);
        string? given = !drafts.TryGetValue(Place, out Draft? had) ? null : had.Sent ? had.Text : had.Given;
        if (text != (given ?? Stands)) drafts[Place] = new Draft(text, Given: given);
        else if (given != null) drafts[Place] = new Draft(text, Sent: true);
        else drafts.Remove(Place);
        Redraw();
    }

    // The words of the chosen place. What is not sent, or not taken, stays in the field with the reason.
    public void Save() { Save(Place); Redraw(); }

    private void Save(RecordPlace place)
    {
        if (drafts.TryGetValue(place, out Draft? typed) && !typed.Sent && present != null) host.Unsent.Give(place, RecordText.Short(typed.Text), typed.Text, _ => Goes(place));
    }

    // Why the words wait for the session, or null: they went, or they stand here with the reason why not.
    private string? Goes(RecordPlace place)
    {
        if (!drafts.TryGetValue(place, out Draft? typed) || typed.Sent || present is not { } at) return null;
        bool busy = false; int length = typed.Text.EnumerateRunes().Count(); bool sent = false, later = false;
        string? why = length > Most ? $"{RecordText.Number(length)} characters: at most {RecordText.Number(Most)} can be kept" : (later = of != present) ? null
            : place.Solve != Shown!.Solve ? RecordText.OtherWords : place.Entry != null && Shown.Step(place.Entry) == null ? RecordText.GoneStep : null;
        if (why == null && !later)
        {
            SentCall call = host.Send(SolveRecord.Note, $"{{{RecordFile.Record(place)},\"text\":{JsonSerializer.Serialize(typed.Text)}}}", Expect.Opening(at.Opening));
            busy = call.Busy; sent = call.Receipt?.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect; why = sent ? null : RowWords.Plain(SolveHistory.NotRun(call)) ?? SessionFeed.OutcomeUnknown;
        }
        // The send may have gone over to another session, whose words these are not.
        if (drafts.TryGetValue(place, out Draft? still) && still == typed) drafts[place] = typed with { Why = why, Sent = sent, Later = later };
        return busy ? why : null;
    }

    // A press on "Save as file", which turns the switch off. Null: nothing to save, or the words for it could not be saved first.
    public RecordFile? File()
    {
        bool words = WithWords; WithWords = false; Save();
        if (!Files || present is not { } at) return null;
        if (words && drafts.TryGetValue(Place, out Draft? typed) && !typed.Sent) { host.Say(RecordText.WordsFirst, true); return null; }
        return new RecordFile(at.Opening, Place, words, RecordText.Name(Shown!, Chosen, zone));
    }

    public void Write(RecordFile file, string destination, bool replace = false)
    {
        if (present?.Opening != file.Opening) { host.Say(RecordText.OtherSolve, true); return; }
        SentCall call = host.Send(SolveRecord.Export, file.Args(destination), Expect.Opening(file.Opening, replace)); string name = destination[(destination.LastIndexOf('/') + 1)..];
        if (host.IsThere(call)) host.Ask(file, destination);
        else if (call is { State: SentState.Running, Job: { } job }) writes.Add((job, file, destination, name));
        else if (SolveHistory.NotRun(call) is { } why) host.Say($"{name} was not saved: {RowWords.Plain(why)}", true);
        else host.Say(SavedLine(file, destination), false);
    }

    private string SavedLine(RecordFile file, string destination)
    {
        string scope = file.Of.Entry is { } entry ? "stretch to step " + RecordText.Plain(entry) : "whole solve";
        string words = file.Words ? "with your words" : "without your words";
        var unknown = new List<string>();
        if (Shown is { } r && r.Solve == file.Of.Solve)
        {
            if (r.Complete == null) unknown.Add("completion");
            if (r.Start == null) unknown.Add("start");
            if (r.Finished == null) unknown.Add("finished orbits");
            if (r.Days == null) unknown.Add("days");
            if (r.Turns == null) unknown.Add("turns");
            if (r.Macros == null) unknown.Add("macros");
        }
        string missing = unknown.Count > 0 ? "; not known: " + string.Join(", ", unknown) : "";
        return $"Saved {destination} ({scope}, {words}{missing})";
    }
}

public enum RecordAct { Nothing, Light, Open, Refuse }

/// <summary>When the window of the record stands, and what comes before it: the host's moment of a finished puzzle, still for a time,
/// the place of the light, the window. It goes with the state of the puzzle that it is for. The times are motion.json's.</summary>
public sealed class RecordWindow
{
    public const string StillMotion = "solve.still", LightMotion = "solve.light";
    // The seconds after which nothing opens by itself any more, whatever kept it.
    public const double Most = 10;
    private readonly double still, light;
    private SolveMoment? state, of; private string? last; private double since; private double? lit; private bool waits, skipped, asked;

    public RecordWindow(double still, double light) => (this.still, this.light) = (still, light);
    // The line beside the views, while the puzzle is as it was when the line came.
    public string? Line { get; private set; }
    // Whether the record must be read for it, also out of sight.
    public bool Wants => waits || asked;
    public bool InView { get; private set; }
    public bool Sentence { get; private set; }

    // An event of the open solve. Only one that the present picture shows, and each once.
    public bool Show(SolveEvent one, bool stands, SolveMoment? present, bool practice, double now)
    {
        if (!stands || one.Kind is not (SolveKind.Solved or SolveKind.ColoursRestored) || one.Of is not { } at || (at.Session, at.Digest) != (present?.Session, present?.Digest) || one.Id == last) return false;
        (last, of, since, lit, skipped, waits) = (one.Id, at, now, null, false, one.Kind == SolveKind.Solved);
        Line = waits ? RecordText.Solved(practice) : RecordText.Colours(one.Left, practice);
        return true;
    }

    // A key or a press, which goes on to where it is meant.
    public void Skip() => skipped = true;
    public void Ask() => asked = true;
    public bool Close() { bool stood = InView; (InView, Sentence) = (false, false); return stood; }

    // Every receipt: another state of the puzzle takes all of it away, and so does a reset, which may lead to the same labels in
    // another solve. The line that must go, or null.
    public string? Follow(SolveMoment? present)
    {
        if (present?.Session != state?.Session) asked = false;
        state = present;
        if (of == null || (of.Session, of.Epoch, of.Digest) == (present?.Session, present?.Epoch, present?.Digest)) return null;
        string? line = Line; (of, Line, waits) = (null, null, false); Close();
        return line;
    }

    // busy: a turn moves or a key is on its way. known: the record of the present state is read, and solved is SolveRecord.Whole.
    public RecordAct Step(double now, bool busy, bool known, bool solved, bool rewards)
    {
        if (now - since > Most) waits = false;
        if (busy || !Wants) return RecordAct.Nothing;
        if (!asked)
        {
            if (!skipped && now - since < still) return RecordAct.Nothing;
            if (lit == null) { lit = now; if (rewards) return RecordAct.Light; }
            if (rewards && !skipped && now - lit < light) return RecordAct.Nothing;
        }
        if (!known) return RecordAct.Nothing;
        (bool byRow, asked, waits) = (asked, false, false);
        if (!solved) return byRow ? RecordAct.Refuse : RecordAct.Nothing;
        (of, InView, Sentence) = (state, true, rewards && !byRow); return RecordAct.Open;
    }
}
