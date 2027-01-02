using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// Review (ADR-D01.88, Q13.3; window package P11): a summary first, then check, export and import, and the way to a backup and back. Two things are never
// mixed here: what the open solve is, which the engine judged (RecordModel), and what a log's file says of itself, of which only the check is judged. The
// check, the question before an import and its yes are LogImport's and run by the window's services, so there is one state of a check and one way in.

// What a log's file says (file.log.summary; P7-H1). Nothing of it is replayed, and null is "not known". Checked is the engine's own word on these bytes.
public sealed record LogSummary(string Sha256, long? Steps, long? Turns, long? Seconds, IReadOnlyList<string>? Scripts, long? Macros, string? Puzzle, long? LeftOut, (bool Passed, long Problems)? Checked,
    IReadOnlyList<string>? Unread)
{
    // How many notebooks it has for an import, and how many pictures with them.
    public long? Notebooks { get; init; }
    public long? Pictures { get; init; }
    public const string Row = "file.log.summary";
    public static LogSummary? Read(string? answer) => answer == null ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument told = J.Parse(answer);
        JsonElement r = told.RootElement;
        JsonElement? Given(string name) => r.GetProperty(name) is { ValueKind: not JsonValueKind.Null } given ? given : null;
        long? Number(string name) => Given(name)?.GetInt64() is { } n ? n >= 0 ? n : throw new FormatException(name) : null;
        string[]? Names(string name) => Given(name)?.EnumerateArray().Select(one => one.GetString() ?? throw new FormatException(name)).ToArray();
        return new LogSummary(r.GetProperty("sha256").GetString() ?? throw new FormatException("no digest"), Number("steps"), Number("turns"), Number("seconds"), Names("scripts"), Number("macros"), Given("puzzle")?.GetString(),
            Number("left_out"), Given("checked") is { } given ? (given.GetProperty("passed").GetBoolean(), given.GetProperty("problems").GetInt64()) : null, Names("unread")) { Notebooks = Number("notebooks"), Pictures = Number("pictures") };
    });
}

// What the engine found in a file (file.log.check). Stays is its own sentence on what an import leaves in the file, and null where nothing stays.
public sealed record LogCheck(string File, string Sha256, bool Passed, IReadOnlyList<string> Problems, string? Stays)
{
    public const string Row = "file.log.check";
    // Why a sound log cannot come in all the same, as one whose way leads through Jumble.
    public string? NoImport { get; init; }
    public static LogCheck? Read(string? answer) => answer == null ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument told = J.Parse(answer);
        JsonElement r = told.RootElement;
        string[] problems = r.GetProperty("problems").EnumerateArray().Select(one => RowWords.Plain(one.GetProperty("message").GetString()) ?? "a problem without words").ToArray();
        return new LogCheck(r.GetProperty("file").GetString()!, r.GetProperty("sha256").GetString()!, r.GetProperty("passed").GetBoolean() && problems.Length == 0, problems,
            r.TryGetProperty("message", out JsonElement says) ? says.GetString() : null)
            { NoImport = r.TryGetProperty("no_import", out JsonElement not) ? RowWords.Plain(not.GetProperty("message").GetString()) : null };
    });
}

public interface IFinishHost : ISolveReader
{
    // A row of the window's services with its argument, as a document's own buttons run it (SessionServices.Run). Null: it ran, asks, or is on its way, and the end of a
    // check comes to FinishPage.Ended. What the services say by themselves when a send is refused (SessionServices.Said) is a reason here, or the page waits for ever.
    string? Run(string row, string? argument, UserEvent asked);
    // The id of the document in front (DocumentSet.Active): the services ask about an import of that one, and of no other.
    string? Front { get; }
    // The end of its job comes to FinishPage.Ended, also where it is over before this returns.
    SentCall Send(string row, string args, string expect);
}

// A button of the page: Why it cannot be pressed now, or null.
public sealed record FinishButton(string Id, string Word, string? Why);

public sealed class FinishPage(IFinishHost host, RecordModel record, LogImport question)
{
    public const string NotKnown = "not known", FileSays = "What the file says", SolveSays = "This solve", NotChecked = "Not checked", Checking = "Checking\u2026", Passed = "Checked: no problem found";
    public const string NeedsLog = "choose a log first", ExportRow = "file.log.export", Format = "c600log";
    public const string OldSolve = "A solve of version 0.4 comes in by the session menu", StaysUnread = "what stays in the file is not read yet", InFront = "bring this log to the front first";
    // Before an export: what the services send (SessionServices.Write: notebooks = false) and what a log has of a solve (rust/c600-session/src/documents/parts.rs).
    // How many of the solver's own words stay here is the engine's count, which comes with the file.
    public const string GoesAlong = "Every step goes along, with the goals, the plan and the locks, but without the words that you wrote on them. Notebooks stay here. A backup has every step and the texts of the open documents.";
    private readonly Dictionary<ulong, (string File, string Digest)> reads = new();
    private readonly EarlyEnds<(string Row, ulong Job, string? File, string? Value, string? Why)> early = new();
    private Document? log; private (string File, string Digest)? key; private LogSummary? says; private LogCheck? found; private string? unread; private bool due = true, checking;
    private SolveMoment? present; private SolveTimeReading? time; private bool timeDue, first = true;

    public event Action? Changed;
    public string? Line { get; private set; }
    /// <summary>The setting "Summary first". Off, no file is read for it.</summary>
    public bool SummaryFirst { get => first; set { if (first == value) return; first = value; Draw(); } }

    private void Draw() => Safe.Raise(Changed);
    private void Say(string? line) { Line = line; Draw(); }

    // The file and the bytes that everything said of a file is of. A text that is in no file, or a file that has another text by now, has none.
    private static (string, string)? KeyOf(Document? of) => of is { Kind: DocumentKind.Log, DiskChanged: false, Held: { File: { } file, Dirty: false } held } ? (file, held.Digest) : null;

    /// <summary>The log that Review shows, or null for the open solve; also after every change of the documents. Other bytes or another file: no word of the
    /// last one stands, and a question about it is closed.</summary>
    public void Show(Document? shown)
    {
        (string, string)? now = KeyOf(shown);
        if (ReferenceEquals(shown, log) && now == key) return;
        if (now != key) { (says, found, unread, due, checking, Line) = (null, null, null, true, false, null); if (shown == null) question.Close(); else question.Shown(shown); }
        (log, key) = (shown, now);
        Draw();
    }

    public void Take(CommandReceipt receipt)
    {
        if (receipt.Moment == present) return;
        // Another solve has no check of this one's.
        if (receipt.Moment?.Opening != present?.Opening) { reads.Clear(); (says, found, unread, due, checking, time) = (null, null, null, true, false, null); }
        (present, timeDue) = (receipt.Moment, true);
        Draw();
    }

    public void Step(bool seen, bool waits)
    {
        if (!seen || waits || present is not { } at) return;
        if (log == null && timeDue) { timeDue = false; time = (host.Read(SolveRequests.Time, at) as SolveTold<SolveTimeReading>)?.Value; Draw(); return; }
        if (key is not { } of || !first || !due) return;
        due = false;
        SentCall call = early.Around(() => host.Send(LogSummary.Row, JsonSerializer.Serialize(new { file = of.File }), Expect.Opening(at.Opening)), out var ends);
        // A long act has the session: it is asked again.
        if (call.Busy) due = true;
        else if (EarlyEnds<int>.Job(call) is { } job) reads[job] = of;
        else unread = RowWords.Plain(SolveHistory.NotRun(call)) ?? SessionFeed.Unreadable;
        Draw();
        foreach (var end in ends) Ended(end.Row, end.Job, end.File, end.Value, end.Why);
    }

    /// <summary>The end of a job that read this file, whoever asked for it: its result as JSON text, or why there is none. What is of other bytes than the log
    /// shown has now is thrown away.</summary>
    public void Ended(string row, ulong job, string? file, string? value, string? why = null)
    {
        if (row == LogSummary.Row && early.Keep((row, job, file, value, why))) return;
        if (row == LogCheck.Row)
        {
            LogCheck? check = LogCheck.Read(value);
            // The services hold the check; the sentence on what stays in the file goes with it.
            if (check is { Passed: true }) question.Says(check.File, check.Sha256, check.Stays, check.NoImport);
            if (key is not { } at || (check?.File ?? file) != at.File) return;
            // Without an answer, or of other bytes, it ends the check that this page waits for and says nothing of the log.
            bool other = check != null && check.Sha256 != at.Digest;
            if ((check == null || other) && !checking) return;
            (checking, found) = (false, other ? null : check);
            Say(other ? LogImport.OtherFile : check == null ? RowWords.Plain(why) ?? SessionFeed.Unreadable : null);
            return;
        }
        // A number of a job may come again in another opening: the end is of the file that was asked for, or of nothing here.
        if (row != LogSummary.Row || !reads.TryGetValue(job, out var of) || file != null && file != of.File) return;
        reads.Remove(job); if (of != key) return;
        LogSummary? read = LogSummary.Read(value);
        says = read?.Sha256 == of.Digest ? read : null;
        unread = says != null ? null : read != null ? LogImport.OtherFile : RowWords.Plain(why) ?? SessionFeed.Unreadable;
        Draw();
    }

    // ---- what the page shows ---------------------------------------------------------------------------------------------------------------------

    public string Head => log == null ? record.Head : log.Name;
    public string Title => log == null ? SolveSays : FileSays;

    private static string Count(long? n, string one) => n is not { } count ? NotKnown : RecordText.Number(count) + " " + one + (count == 1 ? "" : "s");
    private static string List(IReadOnlyList<string>? names) => names == null ? NotKnown : names.Count == 0 ? "none" : string.Join(", ", names);

    /// <summary>The summary, or nothing where the solver turned it off or nothing is read.</summary>
    public IReadOnlyList<(string Name, string Said)> Summary
    {
        get
        {
            if (!first) return Array.Empty<(string, string)>();
            if (log == null)
                return record.Shown is not { } r ? Array.Empty<(string, string)>() : new[]
                {
                    ("Steps", Count(r.Commits, "step")), ("Turns", Count(r.Turns, "turn")), ("Time", time?.Seconds is { } seconds ? SessionTimer.Text(seconds) : NotKnown),
                    ("Macros", r.Macros == null ? NotKnown : Count(r.Macros.Count, "macro")),
                };
            return says is not { } s ? Array.Empty<(string, string)>() : new (string, string)?[]
            {
                ("Steps", Count(s.Steps, "step")), ("Turns", Count(s.Turns, "turn")), ("Time", s.Seconds is { } spent ? SessionTimer.Text(spent) : NotKnown), ("Scripts", List(s.Scripts)), ("Macros", Count(s.Macros, "macro")),
                ("Puzzle", s.Puzzle switch { "jumble-on" => "Jumble on", "jumble-off" => "Jumble off", _ => NotKnown }), ("Notebooks", Count(s.Notebooks, "notebook") + (s.Pictures is > 0 ? ", " + Count(s.Pictures, "picture") : "")), ("Left out of the file", Count(s.LeftOut, "text")),
                s.Unread is { Count: > 0 } other ? ("Not read by this program", List(other)) : null,
            }.OfType<(string, string)>().ToArray();
        }
    }

    /// <summary>What stands in place of the summary, or null.</summary>
    public string? Note => log == null || !first ? null : key == null ? question.LiveReason(log, null) ?? LogImport.OtherFile : says == null ? unread ?? "Reading the file\u2026" : null;

    /// <summary>The one word of a check: of exactly the bytes that the log has now, or that there is none.</summary>
    public string? Checked => log == null ? null : checking ? Checking : (found is { } f ? (f.Passed, (long)f.Problems.Count) : says?.Checked) is not { } end ? NotChecked
        : end.Passed ? Passed : end.Problems == 0 ? "Checked: it did not pass" : $"Checked: {Count(end.Problems, "problem")} found";
    public IReadOnlyList<string> Problems => found?.Problems ?? Array.Empty<string>();

    public IReadOnlyList<FinishButton> Buttons
    {
        get
        {
            string? file = log == null ? NeedsLog : question.LiveReason(log, null) ?? (key == null ? LogImport.OtherFile : null);
            return new[] { new FinishButton(LogCheck.Row, "Check", log == null ? NeedsLog : key == null ? file : checking ? LogImport.Checking : null), new(ExportRow, "Export", present == null ? SessionRows.NoSession : null),
                new(LogImport.Row, "Import", present == null ? SessionRows.NoSession : present.Mode == "jumble_on" ? LogImport.JumbleOn : file ?? question.Not(log!) ?? (log!.Id != host.Front ? InFront : null)) };
        }
    }

    /// <summary>The question before an import, with what stays in the file, or null while nothing is asked of this log.</summary>
    public string? Question => log != null && question.AskingOf(log) ? question.Line : null;
    /// <summary>Why the import's yes cannot be pressed, or null: nobody says yes before they could read what stays in the file.</summary>
    public string? Waits => Question == null ? LogImport.NotAsked : question.Told(log!) ? question.Not(log!) : StaysUnread;

    // ---- what the solver presses -------------------------------------------------------------------------------------------------------------------

    private bool Ready(string row) { string? why = Buttons.First(one => one.Id == row).Why; if (why != null) Say(why); return why == null; }

    public void Check(UserEvent asked)
    {
        if (!Ready(LogCheck.Row)) return;
        Begin(() => host.Run(LogCheck.Row, key!.Value.File, asked));
    }

    // The check may be over before the services return: what it said stands then.
    private void Begin(Func<string?> run)
    {
        var was = (checking, found);
        (checking, found, Line) = (true, null, null);
        // A press that the services refuse leaves a check that runs as it is.
        if (run() is not { } why) { Draw(); return; }
        if (checking && found == null) (checking, found) = was;
        Say(why);
    }

    /// <summary>"Import": the services check the file, and then its bar asks. A check whose sentence is not known here is made again first.</summary>
    public void Import(UserEvent asked)
    {
        if (!Ready(LogImport.Row)) return;
        if (question.Stands(log!) && !question.Told(log!)) question.Drop(key!.Value.File, key.Value.Digest);
        if (question.Stands(log!)) Say(host.Run(LogImport.Row, null, asked)); else Begin(() => host.Run(LogImport.Row, null, asked));
    }

    /// <summary>The bar's answer. Only the press on the bar is a yes (LogImport.IsBarPress).</summary>
    public void Confirm(UserEvent asked) => Say(Waits is { } why ? why : !LogImport.IsBarPress(asked) ? LogImport.SolversOwn : host.Run(LogImport.Row, LogImport.ConfirmWord, asked));
    public void Cancel(UserEvent asked) { if (Question != null) Say(host.Run(LogImport.Row, LogImport.CancelWord, asked)); }

    /// <summary>The open solve as a log in this file. A file that is there is asked about by the services, and stays until the yes.</summary>
    public void Export(string file, UserEvent asked) { if (Ready(ExportRow)) Say(host.Run(ExportRow, Format + ":" + file, asked)); }
}

// ---- a backup and the way back -----------------------------------------------------------------------------------------------------------------------

// The backup in a folder, as m6h_backup_look says it. Why is the engine's word why its solve cannot come back, or null, and Message the same as a sentence.
public sealed record BackupSolve(string Session, string Puzzle, bool Practice, long Step, long Turns, long Bytes, string? Last);
public sealed record BackupLook(bool Whole, string? Why, string? Message, BackupSolve? Of, IReadOnlyList<(string Folder, string Relation)> Solves)
{
    /// <summary>The answer to this look. Pending: the engine still looks. Null where it does not read or is of another look.</summary>
    public static (bool Pending, BackupLook? Look) Read(string? answer, int look)
    {
        bool pending = false;
        BackupLook? read = answer == null ? null : CommandReceipt.Tried(() =>
        {
            using JsonDocument told = J.Parse(answer);
            JsonElement r = told.RootElement;
            if (r.GetProperty("look").GetInt64() != look) return null;
            if (r.GetProperty("status").GetString() == "pending") { pending = true; return null; }
            BackupSolve? of = r.GetProperty("backup") is { ValueKind: JsonValueKind.Object } b ? new(b.GetProperty("session").GetString()!, b.GetProperty("puzzle").GetString()!, b.GetProperty("practice").GetBoolean(),
                b.GetProperty("step").GetInt64(), b.GetProperty("turns").GetInt64(), b.GetProperty("bytes").GetInt64(), b.GetProperty("last").GetString()) : null;
            return new BackupLook(r.GetProperty("whole").GetBoolean(), r.GetProperty("why").GetString(), r.GetProperty("message").GetString(), of,
                r.GetProperty("solves").ValueKind == JsonValueKind.Array ? r.GetProperty("solves").EnumerateArray().Select(one => (one.GetProperty("folder").GetString()!, one.GetProperty("relation").GetString()!)).ToArray() : Array.Empty<(string, string)>());
        });
        return (pending, read);
    }
}

public interface IBackupHost
{
    // Why this window cannot bring a solve back, or null where it can.
    string? NoWayBack { get; }
    TimeZoneInfo Zone { get; }
    // The opening of the solve that is open now, or null. A backup, and the question about its texts, are of that one.
    string? Opening { get; }
    // m6h_backup_start, m6h_backup_look and m6h_backup_restore with their request.
    SentCall Start(string request, UserEvent asked);
    string? Look(string request);
    SentCall Restore(string request, UserEvent asked);
}

/// <summary>"Back up" and "Restore" beside the import. A backup comes back as a solve of its own in a new folder, which the engine makes: no request here names
/// the open solve, and none can go over it.</summary>
public sealed class SolveBackups(IBackupHost host)
{
    public const string BackUp = "Back up", RestoreWord = "Restore", BackupRow = "file.session.backup", RestoreRow = "file.session.restore", HoldsTexts = "m6h:backup.holds_texts";
    public const string NotYet = "not possible yet", LookFirst = "choose the folder of a backup first", Looking = "Looking at the backup\u2026", Apart = "The open solve stays as it is.";
    public const string Writing = "Writing the backup\u2026", Bringing = "Bringing the solve back\u2026", NotKnownWritten = "It is not known whether the backup was written. Look at the folder before you rely on it",
        NoneWritten = "No backup was written. The earlier one is there still", NotKnownBack = "It is not known whether the solve came back. The list of solves has it if it did";
    // Each has its own folder: the backup on its way, the look, what a look found, and the question about the texts of an earlier backup. None stands for another.
    private (ulong Job, string Folder, string? Opening)? saving; private ulong? coming; private (int Number, string Folder)? looks; private (string Folder, BackupLook Look)? found; private (string Folder, string? Opening)? texts;
    private int look;
    private readonly EarlyEnds<(CommandReceipt Receipt, string? Result)> early = new();

    public event Action? Changed;
    public string? Line { get; private set; }
    // An earlier backup there has texts that the solve has not any more: the solver says whether they go.
    public bool AsksTexts => texts != null;
    public BackupLook? Found => found?.Look;
    public string? RestoreWhy => host.NoWayBack is { } none ? $"{NotYet}: {none}" : null;
    public bool Busy => saving != null || coming != null;

    private void Say(string? line) { Line = line; Safe.Raise(Changed); }
    private static string Request(string folder, bool replace) => replace ? JsonSerializer.Serialize(new { folder, replace }) : JsonSerializer.Serialize(new { folder });
    // A press that finds one on its way changes nothing, and the page says why.
    private bool Waits() { if (Busy) Say(saving != null ? Writing : Bringing); return Busy; }
    private void Clear() => (looks, found, texts) = (null, null, null);

    public void Save(string to, UserEvent asked) { Switched(); if (Waits()) return; Clear(); Send(to, false, asked); }
    /// <summary>The answer about the texts, for the folder that the question is about and for no other.</summary>
    public void AnswerTexts(bool go, UserEvent asked) { Switched(); if (texts is not { } of || Waits()) return; Clear(); if (go) Send(of.Folder, true, asked); else Say(NoneWritten); }
    private void Send(string folder, bool replace, UserEvent asked)
    {
        string? opening = host.Opening;
        SentCall call = early.Around(() => host.Start(Request(folder, replace), asked), out var ends);
        if (EarlyEnds<int>.Job(call) is { } job) { saving = (job, folder, opening); Say(Writing); Early(call, ends); return; }
        string? why = SolveHistory.NotRun(call);
        Say(why is null or SessionFeed.OutcomeUnknown ? NotKnownWritten : "No backup was written: " + RowWords.Plain(why));
        foreach (var end in ends) Take(end.Receipt, end.Result);
    }
    // What came of the job before its call returned. A refusal needs no result, so the call's own receipt says it too.
    private void Early(SentCall call, IReadOnlyList<(CommandReceipt Receipt, string? Result)> ends)
    {
        foreach (var end in ends) Take(end.Receipt, end.Result);
        if (call is { State: SentState.Ended, Receipt: { } over } && !Done(over)) Take(over);
    }
    private static bool Done(CommandReceipt receipt) => receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;

    /// <summary>Looks at the folder's backup. Nothing changes by it.</summary>
    public void Look(string at)
    {
        if (Waits()) return;
        if (RestoreWhy is { } why) { Say(why); return; }
        Clear(); looks = (++look, at);
        Say(Looking);
    }

    public void Step()
    {
        if (looks is not { } at) return;
        (bool pending, BackupLook? read) = BackupLook.Read(host.Look(JsonSerializer.Serialize(new { look = at.Number, folder = at.Folder })), at.Number);
        if (pending || looks != at) return;
        (looks, found) = (null, read == null ? null : (at.Folder, read));
        Say(read == null ? SessionFeed.Unreadable : read.Why == null && read.Of != null ? null : read.Message ?? "this backup cannot be brought back");
    }

    /// <summary>The question before a backup comes back, or null where none can.</summary>
    public string? Question
    {
        get
        {
            if (Found is not { Why: null, Whole: true, Of: { } of } read || RestoreWhy != null) return null;
            string when = SolveHistoryWords.Time(of.Last, host.Zone) is { } last ? $", last step on {last}" : ""; bool Any(string relation) => read.Solves.Any(one => one.Relation == relation);
            string known = read.Solves.Count == 0 ? "" : Any("same") ? " This program has a solve with the same steps already." : Any("unread") ? " This program has this solve already, and how far it is there cannot be read."
                : read.Solves.All(one => one.Relation == "older") ? " This program has a newer state of this solve." : " This program has another state of this solve.";
            return $"Bring this {(of.Practice ? "practice copy" : "solve")} of {RecordText.Number(of.Turns)} turn{(of.Turns == 1 ? "" : "s")}{when} back as one of its own? {Apart}{known}";
        }
    }

    /// <summary>The yes to that question, by the solver's second press: of the folder that was looked at.</summary>
    public void Restore(UserEvent asked)
    {
        if (Waits()) return;
        if (Question == null || found is not { } from) { Say(RestoreWhy ?? LookFirst); return; }
        Clear();
        SentCall call = early.Around(() => host.Restore(Request(from.Folder, false), asked with { Confirms = true }), out var ends);
        if (EarlyEnds<int>.Job(call) is { } job) { coming = job; Say(Bringing); Early(call, ends); return; }
        string? why = SolveHistory.NotRun(call);
        Say(why is null or SessionFeed.OutcomeUnknown ? NotKnownBack : "Nothing was brought back: " + RowWords.Plain(why));
        foreach (var end in ends) Take(end.Receipt, end.Result);
    }

    // Another solve is open now: of the one before no end comes any more, and no question of it stands.
    private void Switched()
    {
        string? now = host.Opening;
        if (saving is { } save && save.Opening != now) { saving = null; Say(NotKnownWritten); }
        if (texts is { } of && of.Opening != now) { texts = null; Say(NoneWritten); }
    }

    /// <summary>Every receipt of the session, and the end of the job with its result where it has one. The way back ends once the solve has its place in the
    /// list. A backup is of the solve that is open: once another one is, its end comes no more, and a question about its texts is over.</summary>
    public void Take(CommandReceipt receipt, string? result = null)
    {
        if (receipt.Job != null && early.Keep((receipt, result))) return;
        // The end of the backup itself counts, also where another solve is open by the time that it is read.
        bool own = saving is { } mine && receipt.Row == BackupRow && receipt.Job == mine.Job && (mine.Opening == null || receipt.Opening == mine.Opening);
        if (!own) Switched();
        if (receipt.Job is not { } job) return;
        string why = RowWords.Plain(receipt.Message) ?? SolveAction.NotNow; bool unknown = receipt.Outcome == CommandOutcome.Unknown;
        if (receipt.Row == RestoreRow && job == coming)
        {
            coming = null;
            Say(Done(receipt) ? $"The solve is back as one of its own: open it from the list of solves. {Apart}" : unknown ? NotKnownBack : "Nothing was brought back: " + why);
        }
        else if (own && saving is { } save)
        {
            saving = null;
            // Where another solve is open by now there is nothing to ask, and it is said that the earlier backup stays.
            if (receipt.Code == HoldsTexts) { texts = (save.Folder, save.Opening); Say(RowWords.Plain(receipt.Message) ?? "The backup there has texts that this solve has not any more. Write over it?"); Switched(); return; }
            // A backup that has its name but that the folder did not confirm is not one that is simply there.
            Say(!Done(receipt) ? unknown ? NotKnownWritten : "No backup was written: " + why : Unsure(result) is { } unsure ? "The backup is written, but " + unsure : "The backup is written" + Lacks(result));
        }
    }

    // The engine's sentence on the pictures that a backup has not, or nothing.
    private static string Lacks(string? result) => result == null ? "" : CommandReceipt.Tried(() =>
    {
        using JsonDocument told = J.Parse(result);
        return told.RootElement.TryGetProperty("manifest", out JsonElement of) && of.TryGetProperty("message", out JsonElement says) ? ". " + RowWords.Plain(says.GetString()) : "";
    }) ?? "";

    private static string? Unsure(string? result)
    {
        bool sure = false;
        string? why = result == null ? null : CommandReceipt.Tried(() =>
        {
            using JsonDocument told = J.Parse(result);
            if (sure = told.RootElement.GetProperty("publication").GetString() == "published") return null;
            return RowWords.Plain(told.RootElement.GetProperty("problem").GetProperty("message").GetString());
        });
        return sure ? null : why ?? "how it ended is not known: look at it once more";
    }
}
