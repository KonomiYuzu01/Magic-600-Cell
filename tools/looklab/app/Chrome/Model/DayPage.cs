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

public interface IDayHost : ISolveReader
{
    // The computer's clock and its zone. Both may change while the page stands.
    DateTimeOffset Now { get; }
    TimeZoneInfo Zone { get; }
    // The name of the place where this solve is kept, as the window shows it, or null.
    string? Place { get; }
    SentCall Send(string row, string args, string expect);
}

public sealed class DayPage(IDayHost host)
{
    public const string PlanRow = "solve.plan.set", NotKnown = "not known", Reading = "Reading the day\u2026", Nothing = "Nothing was done today yet";
    public const string NotKept = "not kept yet", Kept = "kept";
    // As many characters as the engine keeps.
    public const int Most = 500;
    // The typed line: of which opening, why it was not kept, and whether the engine took it and only the reading of it is still to come.
    private sealed record Typed(string Text, string Opening, string? Why = null, bool Sent = false);
    private SolveMoment? present; private SolveDay? day; private DateTimeOffset from; private SolveRefusal? untold; private Typed? typed; private bool due;

    public event Action? Changed;
    public bool IsOpen { get; private set; }

    /// <summary>"End the day". Only the solver's press opens the page.</summary>
    public void Open(UserEvent asked) { ArgumentNullException.ThrowIfNull(asked); (IsOpen, due) = (true, true); Safe.Raise(Changed); }
    /// <summary>The page goes, and the line that was typed goes to the solve. Nothing is asked and nothing waits, also when the program closes.</summary>
    public void Close() { Save(); IsOpen = false; Safe.Raise(Changed); }

    private DateTimeOffset Since => SolveDay.Midnight(host.Now, host.Zone);
    /// <summary>What was done today, or null while that is not read. A reading of yesterday is not today's, whatever the clock did since.</summary>
    public SolveDay? Shown => day != null && from == Since ? day : null;
    public string Title => "Today, " + TimeZoneInfo.ConvertTime(host.Now, host.Zone).ToString("dddd d MMMM", CultureInfo.InvariantCulture);
    /// <summary>What stands in place of the numbers, or null.</summary>
    public string? Note => present == null ? SessionRows.NoSession : Shown is not { } shown ? untold?.Why ?? Reading
        : shown is { Commits: 0, Turns: 0, Marks: 0, Finished.Count: 0, Macros.Count: 0 } ? Nothing : null;

    public void Take(CommandReceipt receipt)
    {
        if (receipt.Moment == present) return;
        // Another solve has its own line. What was typed for the last one went when its field was left.
        if (receipt.Moment?.Opening != present?.Opening) (typed, day) = (null, null);
        (present, due, untold) = (receipt.Moment, true, null);
        Safe.Raise(Changed);
    }

    /// <summary>One reading at most, while the page stands: after a change, and when another day has begun.</summary>
    public void Step(bool waits)
    {
        if (!IsOpen || waits || present is not { } at) return;
        DateTimeOffset since = Since;
        if (!due && from == since) return;
        SolveAnswer<SolveDay> told = host.Read(SolveDay.Request(since), at);
        if (at != present) return;
        (due, from, day, untold) = (false, since, (told as SolveTold<SolveDay>)?.Value, (told as SolveUntold<SolveDay>)?.Reason);
        // What the engine has now is typed no more. What it has not stays in the field.
        if (day != null && typed is { Sent: true }) typed = null;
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

    /// <summary>The line as it stands in the field: the solver's own words until the engine has them.</summary>
    public string Tomorrow => typed?.Text ?? Shown?.Tomorrow ?? day?.Tomorrow ?? "";
    /// <summary>How the line stands, or null where nothing was typed.</summary>
    public string? TomorrowNote => typed == null ? null : typed.Sent ? Kept : typed.Why is { } why ? $"{NotKept}: {why}" : NotKept;

    public void Type(string text)
    {
        if (present is not { } at || text == Tomorrow) return;
        typed = new Typed(text, at.Opening);
        Safe.Raise(Changed);
    }

    /// <summary>The field is left. A line that the engine does not take stays there with the reason, and goes again when it is left again.</summary>
    public void Save()
    {
        if (typed is not { Sent: false } line || present is not { } at) return;
        string text = line.Text.Trim(); int length = text.EnumerateRunes().Count();
        string? why = length > Most ? $"{RecordText.Number(length)} characters, and at most {Most} can be kept" : null;
        if (why == null)
        {
            SentCall call = host.Send(PlanRow, PlanArgs(text), Expect.Opening(line.Opening));
            why = call is { State: SentState.Ended, Receipt.Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect } ? null : RowWords.Plain(SolveHistory.NotRun(call)) ?? SessionFeed.OutcomeUnknown;
        }
        // The send itself may have brought another solve.
        if (typed == line) typed = line with { Why = why, Sent = why == null };
        if (why == null) due = true;
        Safe.Raise(Changed);
    }

    // P4-H: an edit of the plan; an empty line takes it away.
    public static string PlanArgs(string text) => JsonSerializer.Serialize(new { plan = new[] { new { @set = "tomorrow", to = text.Length == 0 ? null : text } } });
}
