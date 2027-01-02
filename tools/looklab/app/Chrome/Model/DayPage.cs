using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The page that ends the day (ADR-D01.88, Q8.6; window package P11): what was done since local midnight, what is kept and where, and one line for
// tomorrow. It opens by the solver's press alone, it holds no window back from closing, and a number that the engine does not know is said to be not known.

// What the engine says of the solve since a moment (solve.day; P4-H). Null is "not known" and never 0.
public sealed record SolveDay(string Since, long? Commits, long? Turns, long? Seconds, IReadOnlyList<int>? Finished, IReadOnlyList<string>? Goals, IReadOnlyList<(string Name, long Times)>? Macros,
    long? Marks, long? Documents, long? Unsaved, string? Tomorrow)
{
    // How many macros the engine's list leaves out.
    public long? MacrosOmitted { get; init; }
    public static SolveRequest<SolveDay> Request(DateTimeOffset since)
    {
        string from = since.UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", CultureInfo.InvariantCulture);
        return new($"{{\"read\":\"solve.day\",\"since\":\"{from}\"}}", root =>
        {
            JsonElement r = root.GetProperty("value");
            JsonElement? Given(string name) => r.GetProperty(name) is { ValueKind: not JsonValueKind.Null } given ? given : null;
            long Count(JsonElement given) => given.GetInt64() is >= 0 and var n ? n : throw new FormatException("a number of a day is below 0");
            long? Number(string name) => Given(name) is { } given ? Count(given) : null;
            T[]? All<T>(string name, Func<JsonElement, T> one) => Given(name) is { } list ? list.EnumerateArray().Select(one).ToArray() : null;
            if (r.GetProperty("since").GetString() != from) throw new FormatException("a day that was not asked for");
            return new SolveDay(from, Number("commits"), Number("turns"), Number("seconds"), All("finished", one => one.GetInt32() is >= 0 and < OrbitAtlas.Count and var orbit ? orbit : throw new FormatException("no orbit")),
                All("goals", one => one.GetString() ?? throw new FormatException("a goal without a name")), All("macros", one => (one.GetProperty("name").GetString() ?? throw new FormatException("a macro without a name"), Count(one.GetProperty("times")))),
                Number("marks"), Number("documents"), Number("unsaved"), r.GetProperty("tomorrow").GetString()) { MacrosOmitted = Number("macros_omitted") };
        });
    }

    /// <summary>The first moment of the day that the clock shows there. Where the clock leaves midnight out, the day begins with the jump; where
    /// it shows midnight twice, with the first one.</summary>
    public static DateTimeOffset Midnight(DateTimeOffset now, TimeZoneInfo zone)
    {
        DateTime day = TimeZoneInfo.ConvertTime(now, zone).Date;
        TimeSpan offset = zone.IsInvalidTime(day) ? zone.GetUtcOffset(day.AddHours(-3)) : zone.IsAmbiguousTime(day) ? zone.GetAmbiguousTimeOffsets(day).Max() : zone.GetUtcOffset(day);
        return new DateTimeOffset(DateTime.SpecifyKind(day - offset, DateTimeKind.Utc));
    }
}

// The line for tomorrow as the plan of the solve has it (the reading solve.plan, rust/c600-command/src/layer/plan.rs). A plan is of one solve: a reset, a
// scramble, an import or a step back over one of them leads to another solve, with another plan, in the same opening. Its name tells them apart.
public sealed record DayLine(string Plan, string? Said)
{
    public static SolveRequest<DayLine> Request() => new("{\"read\":\"solve.plan\"}", root =>
    {
        JsonElement r = root.GetProperty("value");
        return new DayLine(r.GetProperty("plan").GetProperty("record").GetString() is { Length: > 0 } plan ? plan : throw new FormatException("a plan without a name"), r.GetProperty("tomorrow").GetString());
    });
}

public interface IDayHost : ISolveReader
{
    // The computer's clock and its zone. Both may change while the page stands.
    DateTimeOffset Now { get; }
    TimeZoneInfo Zone { get; }
    // Carries out the keys that wait, and lets their receipts come (StepsHost). Null, or why not. An undo among them may lead to another solve, and a send says only
    // which opening it is for: so nothing waits any more when the line is read and sent.
    string? Prepare();
    // The name of the place where this solve is kept, as the window shows it, or null.
    string? Place { get; }
    // solve.plan.set is the solver's own: it goes with the press that left the field or the page (SessionGate.Changes).
    SentCall Send(string row, string args, string expect, UserEvent asked);
}

public sealed class DayPage(IDayHost host)
{
    public const string PlanRow = "solve.plan.set", NotKnown = "not known", Reading = "Reading the day\u2026", Nothing = "Nothing was done today yet";
    public const string NotKept = "not kept yet", Kept = "kept", Unread = "the line of this solve is not known", Looks = "Reading the line\u2026";
    // As many characters as the engine keeps.
    public const int Most = 500;
    // The line for tomorrow. One rule holds all of it: a typed line goes over exactly the stored line that the solver saw, and over no other.
    // - Stored is a line as the plan of a solve had it, with all that tells it from another one. Only Step and a leave of the field read it, and what they read
    //   is in the field (shown) for as long as the moment stands at which they read it (shownAt). After that, and where they cannot read it (unread), the field
    //   shows no stored line, as it may be another solve's: a reset or an undo leads to one. Typing reads nothing, so what was in the field is what the solver saw.
    // - A draft is what the solver typed. Base is what was in the field at its first letter, null where nothing was known, and no later letter, reading or
    //   closing changes it. Blind: a letter of it was typed while nobody knew which line stood, so Base answers for it no more. Told is what a leave of the field
    //   named since, with the drafts beside it.
    // - Before every send the line is read anew. Closing the page sends only where it is Base, and not blind. Leaving the field sends also where it is Told.
    //   Everything else stays a draft, and says why.
    private sealed record Stored(string Opening, string Session, string Plan, string? Said);
    private sealed record Draft(long Id, string Text, string Session, Stored? Base)
    {
        public bool Blind { get; init; }
        public (Stored Line, string Beside)? Told { get; init; }
        public string? Why { get; init; }
        // The line that Why is about: it stays while more is typed.
        public Stored? Asks { get; init; }
        // What was sent and may have been taken, until the plan is read again. Meanwhile no text is nothing, not even the one of before.
        public string? Sent { get; init; }
        public bool Unknown => Sent != null && Sent == Text.Trim();
        // The solve that it is for: none yet for what was typed while nothing was known.
        public string? Plan => Told?.Line.Plan ?? Base?.Plan;
    }
    private SolveMoment? present; private SolveDay? day; private DateTimeOffset from; private SolveRefusal? untold; private bool due;
    // In the order in which they were begun. One of a solve that is not open stays for when it is.
    private readonly List<Draft> drafts = new();
    private Stored? shown; private SolveMoment? shownAt; private string? unread; private bool kept; private long ids;
    private Stored? Sees => unread == null && shownAt == present ? shown : null;

    public event Action? Changed;
    public bool IsOpen { get; private set; }

    /// <summary>"End the day". Only the solver's press opens the page.</summary>
    public void Open(UserEvent asked) { ArgumentNullException.ThrowIfNull(asked); (IsOpen, due) = (true, true); Safe.Raise(Changed); }
    /// <summary>The page goes, and the line that was typed goes to the solve, where that has the line still that the field showed. Nothing is asked and nothing waits, also when the program closes. What was not kept is
    /// said by Unkept, and stands in the field again when the page is opened.</summary>
    public void Close(UserEvent asked) { Keep(asked, closes: true); IsOpen = false; Safe.Raise(Changed); }
    /// <summary>The lines for tomorrow that no solve has, in the solver's own words, for the one who closes the page or the program; or null.</summary>
    public string? Unkept
    {
        get
        {
            string All(string head, bool unknown) => drafts.Where(one => one.Unknown == unknown).Select(Words).ToArray() is { Length: > 0 } some ? head + string.Join(", ", some) : "";
            string said = string.Join(". ", new[] { All("Not kept for tomorrow: ", false), All("It is not known whether this was kept for tomorrow: ", true) }.Where(part => part.Length > 0));
            return said.Length > 0 ? said : null;
        }
    }

    private DateTimeOffset Since => SolveDay.Midnight(host.Now, host.Zone);
    /// <summary>What was done today, or null while that is not read. A reading of yesterday is not today's, whatever the clock did since.</summary>
    public SolveDay? Shown => day != null && from == Since ? day : null;
    public string Title => "Today, " + TimeZoneInfo.ConvertTime(host.Now, host.Zone).ToString("dddd d MMMM", CultureInfo.InvariantCulture);
    /// <summary>What stands in place of the numbers, or null.</summary>
    public string? Note => present == null ? SessionRows.NoSession : Shown is not { } shown ? untold?.Why ?? Reading
        : shown is { Commits: 0, Turns: 0, Seconds: 0, Marks: 0, Finished.Count: 0, Goals.Count: 0, Macros.Count: 0 } ? Nothing : null;

    public void Take(CommandReceipt receipt)
    {
        // After a refusal the next receipt is a reason to ask once more: a long act may have ended.
        if (receipt.Moment == present) { due |= untold != null; return; }
        if (receipt.Moment?.Opening != present?.Opening) (day, shown, unread) = (null, null, null);
        (present, due, untold, kept) = (receipt.Moment, true, null, false);
        Safe.Raise(Changed);
    }

    /// <summary>One look at most, while the page stands: after a change, and when another day has begun.</summary>
    public void Step(bool waits)
    {
        if (!IsOpen || waits || present is not { } at) return;
        DateTimeOffset since = Since;
        if (!due && from == since) return;
        SolveAnswer<SolveDay> told = host.Read(SolveDay.Request(since), at);
        if (at != present) return;
        (due, from, day, untold) = (false, since, (told as SolveTold<SolveDay>)?.Value, (told as SolveUntold<SolveDay>)?.Reason);
        SolveAnswer<DayLine> line = host.Read(DayLine.Request(), at);
        if (at != present) return;
        kept = false;
        if (See(line, at) is { } now) Settle(now); else untold ??= (line as SolveUntold<DayLine>)?.Reason;
        Safe.Raise(Changed);
    }

    private static string Count(long? n, string one) => n is not { } count ? NotKnown : RecordText.Number(count) + " " + one + (count == 1 ? "" : "s");
    private static string List(IEnumerable<string>? names) => names == null ? NotKnown : string.Join(", ", names) is { Length: > 0 } said ? said : "none";

    /// <summary>What was done today. Empty while it is not read.</summary>
    public IReadOnlyList<(string Name, string Said)> Lines => Shown is not { } d ? Array.Empty<(string, string)>() : new[]
    {
        ("Steps", Count(d.Commits, "step") + (d.Turns == null ? "" : ", " + Count(d.Turns, "turn"))), ("Time", d.Seconds is { } seconds ? SessionTimer.Text(seconds) : NotKnown),
        ("Orbits finished", List(d.Finished?.Select(OrbitAtlas.Name))), ("Goals", List(d.Goals)), ("Macros", List(d.Macros?.Select(one => $"{one.Name} ({RecordText.Number(one.Times)} time{(one.Times == 1 ? "" : "s")})")) + (d.MacrosOmitted is > 0 and var more ? $" and {RecordText.Number(more)} more" : "")), ("Marked places", Count(d.Marks, "place")),
    };

    /// <summary>What is kept and where. Steps are kept as they are made, so only texts can be in no file.</summary>
    public IReadOnlyList<(string Name, string Said)> Keeps => Shown is not { } d ? Array.Empty<(string, string)>() : new[]
    {
        ("The solve", "every step is kept as it is made" + (host.Place is { } place ? ", in " + place : "")),
        ("Documents", d.Unsaved switch { null => Count(d.Documents, "document") + "; whether all are saved is not known", 0 => Count(d.Documents, "document") + ", all saved", 1 => "1 has text that is in no file", var n => $"{RecordText.Number(n.Value)} have text that is in no file" }),
    };

    // ---- the line for tomorrow -------------------------------------------------------------------------------------------------------------------

    // What was read, which the field shows from now on; or null, and then it shows none.
    private Stored? See(SolveAnswer<DayLine> told, SolveMoment at)
    {
        Stored? now = told is SolveTold<DayLine> { Value: var line } ? new(at.Opening, at.Session, line.Plan, line.Said) : null;
        (shown, shownAt, unread) = now != null ? (now, at, null) : (shown, shownAt, (told as SolveUntold<DayLine>)?.Reason.Why ?? SessionFeed.Unreadable);
        return now;
    }
    // The draft in the field: the newest one of the solve that the field shows, or one that was typed while nothing was known.
    private Draft? Field => present is not { } at ? null : drafts.LastOrDefault(one => one.Session == at.Session && (one.Plan == null || one.Plan == shown?.Plan));
    // A look or a letter may come in between, so a draft is known by its number and not by what it says.
    private void Put(Draft was, Draft now) { int at = drafts.FindIndex(one => one.Id == was.Id && one.Text == was.Text); if (at >= 0) drafts[at] = now; }
    private void Drop(Draft was) => drafts.RemoveAll(one => one.Id == was.Id && one.Text == was.Text);

    private Draft[] Beside(Draft draft, Stored now) => drafts.Where(one => one.Id != draft.Id && one.Session == now.Session && one.Plan == now.Plan).ToArray();
    private static string Words(Draft one) => one.Text.Trim() is { Length: > 0 } text ? $"\u201c{text}\u201d" : (one.Sent is { Length: > 0 } sent ? sent : one.Asks?.Said ?? one.Told?.Line.Said ?? one.Base?.Said) is { } gone ? $"that \u201c{gone}\u201d goes" : "an empty line";

    private (Stored Line, string Beside) Names(Draft draft, Stored now) => (now, string.Join(", ", Beside(draft, now).Select(Words)));

    // Why this draft does not go over this line before the solver was told of it, or null. Once a leave of the field has named it, the next one is the answer.
    private string? Asking(Draft draft, Stored now)
    {
        var (_, beside) = Names(draft, now); bool same = draft.Base == now;
        if (same && !draft.Blind && beside.Length == 0) return null;
        bool elsewhere = draft.Blind || draft.Base is not { } seen || (seen.Opening, seen.Plan) != (now.Opening, now.Plan), goes = draft.Text.Trim().Length == 0;
        string[] why = new[] { elsewhere ? "it was typed while the line of this solve was not known" : "", now.Said != null && (!same || draft.Blind) ? $"another line stands here: \u201c{now.Said}\u201d" : elsewhere || same ? "" : "the line that stood here is gone",
            beside.Length > 0 ? "what you typed for this solve before goes too: " + beside : "" }.Where(part => part.Length > 0).ToArray();
        return string.Join("; ", why) + (draft.Told == (now, beside) ? goes ? ". Leave the field once more, and it goes" : ". Leave the field once more to keep yours" : goes ? ". When you leave the field twice, it goes" : ". It is kept when you leave the field twice");
    }

    // After a reading: what the plan has by now is a draft no more, of what was sent it is known whether the plan has it, and the note names the line that stands.
    private void Settle(Stored now)
    {
        if (Field is not { } draft) return;
        if (draft.Text == (now.Said ?? "") || (draft.Sent != null || draft.Why != null) && draft.Text.Trim() == (now.Said ?? "")) { Drop(draft); return; }
        Draft next = draft with { Sent = null, Why = draft.Unknown ? "the solve does not have it" : draft.Why };
        // The solver was told of this line and left the field once more: then Why is what came of that.
        if (draft.Told != Names(draft, now) || draft.Asks != null) next = Asking(draft, now) is { } why ? next with { Why = why, Asks = now } : next with { Why = draft.Asks != null ? null : next.Why, Asks = null };
        Put(draft, next);
    }

    /// <summary>The line as it stands in the field: the solver's own words until the engine has them.</summary>
    public string Tomorrow => Field?.Text ?? Sees?.Said ?? (kept ? shown?.Said : null) ?? "";
    /// <summary>How the line stands, or null where nothing was typed and the line is known.</summary>
    public string? TomorrowNote => Field is not { } draft ? unread != null ? $"{Unread}: {RowWords.Plain(unread)}" : kept ? Kept : present != null && Sees == null ? Looks : null : draft.Unknown ? "it is not known whether it was kept" : draft.Why is { } why ? $"{NotKept}: {why}" : NotKept;

    public void Type(string text)
    {
        if (present is not { } at || text == Tomorrow) return;
        kept = false;
        if (Field is not { } draft) drafts.Add(new Draft(++ids, text, at.Session, Sees) { Blind = Sees == null });
        // Typed back to what was in the field at first, and that stands there still, or emptied where nothing stood: nothing is typed any more. Otherwise it is an answer.
        else if (draft is { Told: null, Sent: null } && text.Trim() == (draft.Base?.Said ?? "") && (draft.Base?.Said == null || draft.Base == Sees)) Drop(draft);
        else
        {
            Draft next = draft with { Text = text, Blind = draft.Blind || Sees == null, Told = Sees == null ? null : draft.Told };
            Put(draft, next with { Why = draft.Asks is { } named ? Asking(next, named) : null });
        }
        Safe.Raise(Changed);
    }

    /// <summary>The field is left. A line that the engine does not take stays there with the reason, and goes again when it is left again. Where another line stands
    /// than the field showed, the first leave names it and the next one is the yes.</summary>
    public void Save(UserEvent asked) => Keep(asked, closes: false);

    private void Keep(UserEvent asked, bool closes)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (Field is not { } left) return;
        string? waits = host.Prepare();
        // A key that waited may have led to another solve, and the field to another draft: that one was not left.
        if (present is not { } at || Field is not { } first || first.Id != left.Id) { Safe.Raise(Changed); return; }
        if (waits != null) { Put(first, first with { Why = RowWords.Plain(waits), Asks = null }); Safe.Raise(Changed); return; }
        SolveAnswer<DayLine> read = host.Read(DayLine.Request(), at);
        if (at != present || Field is not { } draft || draft.Id != left.Id) return;
        if (See(read, at) is not { } now) { due = true; Put(draft, draft with { Why = RowWords.Plain(unread), Asks = null }); Safe.Raise(Changed); return; }
        // Another solve stands here: the draft stays with its own.
        if (draft.Plan != null && draft.Plan != now.Plan) { Safe.Raise(Changed); return; }
        string text = draft.Text.Trim(); int length = text.EnumerateRunes().Count();
        if (text == (now.Said ?? "")) { Drop(draft); Safe.Raise(Changed); return; }
        Draft[] others = Beside(draft, now); var names = Names(draft, now);
        if (closes || draft.Told != names)
        {
            Draft told = closes ? draft : draft with { Told = names };
            if (Asking(draft, now) != null) { Put(draft, told with { Why = Asking(told, now), Asks = now, Sent = null }); Safe.Raise(Changed); return; }
        }
        string? not = null; bool unknown = false; SolveMoment? written = null;
        if (length > Most) not = $"{RecordText.Number(length)} characters, and at most {Most} can be kept";
        else
        {
            SentCall call = host.Send(PlanRow, PlanArgs(text), Expect.Opening(at.Opening), asked);
            if (call is not { State: SentState.Ended, Receipt.Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect }) not = RowWords.Plain(SolveHistory.NotRun(call)) ?? SessionFeed.OutcomeUnknown;
            (unknown, written) = (not == SessionFeed.OutcomeUnknown, call.Receipt?.Moment);
        }
        if (not == null)
        {
            Drop(draft); foreach (Draft one in others) Drop(one);
            // The send itself may have brought another solve, or a look at it: what was kept is said only while nothing came but the receipt of this line.
            if (shown == now && unread == null) (shown, kept) = (now with { Said = text.Length == 0 ? null : text }, Field == null && (present == at || present == written));
        }
        else Put(draft, draft with { Why = not, Asks = null, Sent = unknown ? text : null });
        due |= not == null || unknown;
        Safe.Raise(Changed);
    }

    // P4-H: an edit of the plan; an empty line takes it away.
    public static string PlanArgs(string text) => JsonSerializer.Serialize(new { plan = new[] { new { @set = "tomorrow", to = text.Length == 0 ? null : text } } });
}
