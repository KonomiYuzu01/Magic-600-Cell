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
    private sealed record Typed(string Text, SolveMoment At, string? Over, string? Why = null, bool Sent = false);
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
    public void Close(UserEvent asked) { Save(asked); IsOpen = false; Safe.Raise(Changed); }
    /// <summary>The lines for tomorrow that no solve has, in the solver's own words, for the one who closes the page or the program; or null.</summary>
    public string? Unkept => lines.Values.Where(line => !line.Sent).Select(line => $"\u201c{line.Text.Trim()}\u201d").ToArray() is { Length: > 0 } left ? "Not kept for tomorrow: " + string.Join(", ", left) : null;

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
        if (day != null && Here is { } here && typed is { Sent: true }) lines.Remove(here);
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
    /// <summary>How the line stands, or null where nothing was typed.</summary>
    public string? TomorrowNote => typed == null ? null : typed.Sent ? Kept : typed.Why is { } why ? $"{NotKept}: {why}" : NotKept;

    public void Type(string text)
    {
        if (present is not { } at || text == Tomorrow) return;
        // Which solve it is for is known before it is typed, or asked when it is kept.
        bool known = Ask(at) == null; if (at != present) return;
        Typed? was = typed; if (Here is { } here) lines.Remove(here);
        lines[(at.Session, known ? plan!.Plan : "")] = new Typed(text, at, was is { Sent: false } ? was.Over : known ? plan!.Said : null);
        Safe.Raise(Changed);
    }

    /// <summary>The field is left. A line that the engine does not take stays there with the reason, and goes again when it is left again.</summary>
    public void Save(UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (present is not { } at || typed is not { Sent: false }) return;
        string? why = Ask(at); if (at != present) return;
        // The plan may have shown that another solve stands here: then the line stays with its own.
        if (Here is not { } here || typed is not { Sent: false } line) { Safe.Raise(Changed); return; }
        string text = line.Text.Trim(); int length = text.EnumerateRunes().Count(); string? stands = why == null ? plan!.Said : null;
        if (why == null && here.Item2.Length == 0)
        {
            lines.Remove(here); here = (at.Session, plan!.Plan);
            if (line.At != at) { why = "the solve went on since it was typed. Leave the field once more to keep it here"; line = line with { Over = stands }; }
            else line = line with { Over = stands };
        }
        else if (why == null && stands != null && stands != line.Over && stands != text) { why = $"another line stands here by now: \u201c{stands}\u201d. Leave the field once more to write over it"; line = line with { Over = stands }; }
        if (why == null && length > Most) why = $"{RecordText.Number(length)} characters, and at most {Most} can be kept";
        lines[here] = line;
        if (why == null)
        {
            SentCall call = host.Send(PlanRow, PlanArgs(text), Expect.Opening(at.Opening), asked);
            why = call is { State: SentState.Ended, Receipt.Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect } ? null : RowWords.Plain(SolveHistory.NotRun(call)) ?? SessionFeed.OutcomeUnknown;
            if (why == null && plan?.Plan == here.Item2) plan = plan with { Said = text.Length == 0 ? null : text };
        }
        // The send itself may have brought another solve.
        if (lines.GetValueOrDefault(here) == line) lines[here] = line with { Why = why, Sent = why == null };
        if (why == null) due = true;
        Safe.Raise(Changed);
    }

    // P4-H: an edit of the plan; an empty line takes it away.
    public static string PlanArgs(string text) => JsonSerializer.Serialize(new { plan = new[] { new { @set = "tomorrow", to = text.Length == 0 ? null : text } } });
}
