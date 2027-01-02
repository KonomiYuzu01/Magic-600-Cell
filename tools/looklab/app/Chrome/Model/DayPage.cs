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
    // The name of the place where this solve is kept, as the window shows it, or null.
    string? Place { get; }
    // solve.plan.set is the solver's own: it goes with the press that left the field or the page (SessionGate.Changes).
    SentCall Send(string row, string args, string expect, UserEvent asked);
}

public sealed class DayPage(IDayHost host)
{
    public const string PlanRow = "solve.plan.set", NotKnown = "not known", Reading = "Reading the day\u2026", Nothing = "Nothing was done today yet";
    public const string NotKept = "not kept yet", Kept = "kept";
    // As many characters as the engine keeps.
    public const int Most = 500;
    // The typed line: when it was typed, which line stood there then, why it was not kept, and whether the engine took it and only the reading of it is still to come.
    private sealed record Typed(string Text, SolveMoment At, string? Over, string? Why = null, bool Sent = false)
    {
        // The solver is to read Why first and leave the field once more: no closing of the page is that yes.
        public bool Waits { get; init; }
        // Nobody knows whether the engine took it, until the plan is read again.
        public bool Unknown { get; init; }
    }
    private SolveMoment? present; private SolveDay? day; private DateTimeOffset from; private SolveRefusal? untold; private bool due;
    // Each typed line by the solve that it is for: the session and the name of its plan, which is empty where the plan could not be read then. None goes to
    // another solve, and one that was not kept is there again when its solve is.
    private readonly Dictionary<(string Session, string Plan), Typed> lines = new();
    // The plan of the solve that stands, as it was read last, and whether that was at the present moment.
    private DayLine? plan; private bool planNow;

    public event Action? Changed;
    public bool IsOpen { get; private set; }

    /// <summary>"End the day". Only the solver's press opens the page.</summary>
    public void Open(UserEvent asked) { ArgumentNullException.ThrowIfNull(asked); (IsOpen, due) = (true, true); Safe.Raise(Changed); }
    /// <summary>The page goes, and the line that was typed goes to the solve. Nothing is asked and nothing waits, also when the program closes. What was not kept is
    /// said by Unkept, and stands in the field again when the page is opened.</summary>
    public void Close(UserEvent asked) { Keep(asked, closes: true); IsOpen = false; Safe.Raise(Changed); }
    /// <summary>The lines for tomorrow that no solve has, in the solver's own words, for the one who closes the page or the program; or null.</summary>
    public string? Unkept
    {
        get
        {
            string Said(Typed line) => line.Text.Trim() is { Length: > 0 } text ? $"\u201c{text}\u201d" : $"that \u201c{line.Over}\u201d goes";
            string[] not = lines.Values.Where(line => line is { Sent: false, Unknown: false }).Select(Said).ToArray(), open = lines.Values.Where(line => line.Unknown).Select(Said).ToArray();
            string said = string.Join(". ", new[] { not.Length > 0 ? "Not kept for tomorrow: " + string.Join(", ", not) : "", open.Length > 0 ? "It is not known whether this was kept for tomorrow: " + string.Join(", ", open) : "" }.Where(part => part.Length > 0));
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
        if (receipt.Moment?.Opening != present?.Opening)
        {
            (day, plan) = (null, null);
            foreach (var of in lines.Where(one => one.Value.Sent).Select(one => one.Key).ToArray()) lines.Remove(of);
        }
        (present, due, untold, planNow) = (receipt.Moment, true, null, false);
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
        Ask(at);
        // What the engine has now is typed no more. What it has not stays in the field.
        if (Here is { } here && typed is { } line && (day != null && line.Sent || planNow && here.Item2.Length > 0 && (line.Sent || line.Why != null) && Stands(line))) lines.Remove(here);
        // The plan was read since, and has it not.
        else if (planNow && Here is { } place && typed is { Unknown: true } open) lines[place] = open with { Unknown = false, Why = "the solve does not have it" };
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

    private (string, string)? Here => present is not { } at ? null : lines.ContainsKey((at.Session, "")) ? (at.Session, "") : (at.Session, plan?.Plan ?? "");
    private Typed? typed => Here is { } here ? lines.GetValueOrDefault(here) : null;

    // The plan at the present moment: null where it is read, and else why not.
    private string? Ask(SolveMoment at)
    {
        if (planNow) return null;
        SolveAnswer<DayLine> told = host.Read(DayLine.Request(), at);
        if (at != present) return SolveRequests.Changed;
        if (told is not SolveTold<DayLine> { Value: var read }) return (told as SolveUntold<DayLine>)?.Reason.Why ?? SessionFeed.Unreadable;
        (plan, planNow) = (read, true);
        return null;
    }

    /// <summary>The line as it stands in the field: the solver's own words until the engine has them.</summary>
    public string Tomorrow => typed?.Text ?? (planNow ? plan?.Said : null) ?? Shown?.Tomorrow ?? day?.Tomorrow ?? "";
    // Whether the plan, as it was read, has this line already: there is nothing to keep then.
    private bool Stands(Typed line) => line.Text.Trim() == (plan?.Said ?? "");
    /// <summary>How the line stands, or null where nothing was typed.</summary>
    public string? TomorrowNote => typed == null ? null : typed.Sent ? Kept : typed.Unknown ? "it is not known whether it was kept" : typed.Why is { } why ? $"{NotKept}: {why}" : NotKept;

    public void Type(string text)
    {
        if (present is not { } at || text == Tomorrow) return;
        // Which solve it is for is known before it is typed, or asked when it is kept. A line of a solve that may not be this one any more stays as it is.
        bool known = Ask(at) == null; if (at != present) return;
        Typed? was = typed is { Sent: false } unsent ? unsent : null; bool blind = was != null && Here?.Item2.Length == 0;
        if ((known || blind) && Here is { } here) lines.Remove(here);
        // What was begun while nobody knew for which solve stays so until the field is left.
        lines[(at.Session, known && !blind ? plan!.Plan : "")] = new Typed(text, blind ? was!.At : at, was != null ? was.Over : known ? plan!.Said : null);
        Safe.Raise(Changed);
    }

    /// <summary>The field is left. A line that the engine does not take stays there with the reason, and goes again when it is left again.</summary>
    public void Save(UserEvent asked) => Keep(asked, closes: false);

    private void Keep(UserEvent asked, bool closes)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (present is not { } at || typed is not { Sent: false }) return;
        string? why = Ask(at); if (at != present) return;
        // The plan may have shown that another solve stands here: then the line stays with its own.
        if (Here is not { } here || typed is not { Sent: false } line || closes && line.Waits) { Safe.Raise(Changed); return; }
        string text = line.Text.Trim(); int length = text.EnumerateRunes().Count(); bool waits = false;
        if (why == null)
        {
            string? stands = plan!.Said;
            // Typed before the plan could be read, or in an earlier opening: it may be meant for another solve, also for one with the same names, as a backup that came back.
            bool moved = line.At.Opening != at.Opening || here.Item2.Length == 0 && line.At != at, over = stands != null && stands != line.Over && stands != text;
            lines.Remove(here); here = (at.Session, plan.Plan);
            if (Stands(line)) { Safe.Raise(Changed); return; }
            if (moved || over)
            {
                why = (moved ? "it was typed before this solve stood here" : "") + (moved && stands != null ? ", and " : "") + (stands != null && (over || moved) ? $"another line stands here by now: \u201c{stands}\u201d" : "") + ". Leave the field once more to keep yours";
                (line, waits) = (line with { At = at, Over = stands }, true);
            }
        }
        if (!waits && why == null && length > Most) why = $"{RecordText.Number(length)} characters, and at most {Most} can be kept";
        lines[here] = line; bool unknown = false;
        if (why == null)
        {
            SentCall call = host.Send(PlanRow, PlanArgs(text), Expect.Opening(at.Opening), asked);
            bool kept = call is { State: SentState.Ended, Receipt.Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect };
            why = kept ? null : RowWords.Plain(SolveHistory.NotRun(call)) ?? SessionFeed.OutcomeUnknown; unknown = why == SessionFeed.OutcomeUnknown;
            // What is not known is read again, and the line goes or stays by what the plan has.
            if (unknown) (planNow, due) = (false, true);
            else if (kept && plan?.Plan == here.Item2) plan = plan with { Said = text.Length == 0 ? null : text };
        }
        // The send itself may have brought another solve.
        if (lines.GetValueOrDefault(here) == line) lines[here] = line with { Why = why, Sent = why == null, Waits = waits, Unknown = unknown };
        if (why == null) due = true;
        Safe.Raise(Changed);
    }

    // P4-H: an edit of the plan; an empty line takes it away.
    public static string PlanArgs(string text) => JsonSerializer.Serialize(new { plan = new[] { new { @set = "tomorrow", to = text.Length == 0 ? null : text } } });
}
