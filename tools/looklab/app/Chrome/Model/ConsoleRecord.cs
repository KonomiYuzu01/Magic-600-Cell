using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// One row of the record (owner, 31 December 2026, Q3.4): what happened in plain words, whether it worked where that is known, the
// .6cs form behind it, and the call that does it again.
public sealed record RecordRow(string What, bool? Worked = null, string? Form = null, TypedCall? Again = null);

public static class ConsoleRecord
{
    // The rows that the panel draws; the lines behind them are FeedbackModel's, which keeps ConsoleKept.
    public const int Shown = 200;
    public const string AgainWord = "Again", UndoWord = "Undo";
    private static readonly Regex Letters = new(@"\b(C[0-9]{1,3}:[0-9]{1,2})\b", RegexOptions.CultureInvariant);

    // The row of a line as it stands now. It offers its call only in the opening that it is of: in another solve the same words would do
    // another thing. A turn of the full puzzle goes by the rotation in its receipt.
    public static RecordRow Of(FeedbackModel record, int at, CommandRegistry registry)
    {
        RecordRow row = Of(record.Console[at], record.Beside(at).Said, registry); long number = record.Gone + at + 1;
        return row.Again is { } call && (!record.Stands(number) || call.Command == FullTurn.Row && record.Did(number) is not { Args: not null, Letters.Count: 1 }) ? row with { Again = null } : row;
    }

    public static RecordRow Of(string line, string? said, CommandRegistry registry)
    {
        (ConsoleKind kind, string text) = ConsoleRows.Read(line);
        // A typed line that runs has the row of what it did, so this is one that ran nothing, and said is why.
        if (kind == ConsoleKind.Typed) return new(said == null ? text : $"{text} did not run: {Plain(said)}", false, text);
        // What a script returned stays as the script wrote it.
        if (kind == ConsoleKind.Result) return new(text);
        if (said != null) said = Plain(said);
        if (kind == ConsoleKind.Echo && CallLine.Read(text, registry) is { } call)
        {
            string label = registry.Commands[call.Command].Label, given = call.Argument == null ? "" : Given(registry.Commands[call.Command], call.Argument);
            string more = said is not { Length: > 0 } ? "" : Parted(said, registry) is { } parted && parted.Label == label ? parted.Why : said;
            if (given.Length > 0 && more.StartsWith(given, StringComparison.Ordinal)) more = more[given.Length..].TrimStart(' ', '·');
            return new(label + (given.Length > 0 ? ": " + given : "") + (more.Length > 0 ? ". " + more : ""), true, text, call.Argument != null && Marked(registry.Commands[call.Command], call.Argument).Contains(Gone) ? null : Again(call));
        }
        if ((text = Plain(text)).Length == 0) text = Wordless;
        // What the window refused is said as "its name: why", and after a key as "key · its name · why".
        if (kind == ConsoleKind.Warning && Parted(text, registry) is { Why.Length: > 0 } refused) return new($"{refused.Label} did not work: {refused.Why}", false);
        return new(text, kind is ConsoleKind.Error or ConsoleKind.Lock or ConsoleKind.Warning ? false : null);
    }

    // A typed line: the call that it runs, or why it runs none. It never commits (ADR-D01.57), so no row of that kind goes by it.
    public static (TypedCall? Call, string? Why) Typed(string line, CommandRegistry registry)
    {
        string text = line.Trim().TrimStart('>').Trim();
        if (CommitPaths.TypedRefusal(text) is { } never) return (null, never);
        if (CallLine.Read(text, registry) is not { } call) return (null, "There is no command " + Regex.Match(text, @"^[^\s(;]*").Value);
        return registry.Commands[call.Command].Kind == "commit" ? (null, CommitPaths.TypedNeverCommits) : (call, null);
    }

    // ----- what nobody reads -----

    // An object of data, a digest and the number of a job or of a preview are the program's own: no row shows them, whatever line it is of, and a
    // call that has one is not offered again. The .6cs form keeps them. A name that the solver gave stays, also where it has a number.
    public const string Wordless = "No words were given for this";
    private const char Gone = '\0';
    private static readonly Regex Own = new(@"(?:\bsha256:)?\b(?:(?=[0-9]*[a-f])[0-9a-f]{16,}|[0-9]{64})\b(?:…|\.\.\.)?|\bpreview:[0-9]+\b|(?<=\b[Pp]review )#?[0-9]+\b|(?<=\b[Pp]review #?[0-9]+ was replaced )by #?[0-9]+\b|(?<=· )job [0-9]+\b|\bjob #?[0-9]{10,}\b", RegexOptions.CultureInvariant),
        Gap = new(@"[\s:·,]*\(\0\)|(?:^|(?<=[(""]))(?:\0[\s:·,]*)+|[\s:·,]*\0", RegexOptions.CultureInvariant);
    // The kinds of an argument whose number the program gives.
    private static readonly string[] Numbered = { "PreviewId", "JobId", "FilterPreviewRef", "StateRef", "ResolvedDraftRef", "ResolvedDraftRef|WordRef", "ResultRef", "CheckedFileRef", "CheckedBindingsRef", "FilterRef" };

    private static string Plain(string text) => Gap.Replace(Marked(text), "");

    // The text with a sign in the place of each of them.
    private static string Marked(string text)
    {
        var words = new StringBuilder(text.Length);
        for (int at = 0; at < text.Length;)
            if (text[at] is '{' or '[' && Data(text[at..]) is var (length, names)) { words.Append(names); at += Math.Min(length, text.Length - at); }
            else words.Append(text[at++]);
        return Own.Replace(words.ToString(), Gone.ToString());
    }

    // The argument of a row, whose parts are its kinds' in their order.
    private static string Marked(ChromeCommand row, string argument)
    {
        string[] kinds = row.Arguments.Where(CallLine.Written).Select(one => one.Kind.TrimEnd('?')).ToArray(), parts = Marked(CallLine.Words(row.Id, argument)).Split(CallLine.Join);
        for (int at = 0; at < parts.Length && parts.Length == kinds.Length; at++)
            if (Numbered.Contains(kinds[at]) && parts[at].Length > 0 && parts[at].All(char.IsAsciiDigit)) parts[at] = Gone.ToString();
        return string.Join(CallLine.Join, parts);
    }

    // The data that a text begins with: how long it is, and its names where it is a list of them. Null: it is no data, as the turns of a word and a
    // list of numbers. An object that was cut off with its line is one too, and so is one in a call that a line quotes, with a backslash at each quote.
    private static (int Length, string Names)? Data(string text)
    {
        bool quoted = Regex.IsMatch(text, @"^[\[{]+\\""");
        if (quoted) text = text.Replace("\\\"", "\"");
        byte[] bytes = Encoding.UTF8.GetBytes(text); var reader = new Utf8JsonReader(bytes, false, default);
        try
        {
            if (!JsonDocument.TryParseValue(ref reader, out JsonDocument? read)) return Regex.IsMatch(text, @"^\[*\{""") ? (int.MaxValue, Gone.ToString()) : null;
            using (read)
            {
                int length = Encoding.UTF8.GetCharCount(bytes, 0, (int)reader.BytesConsumed); if (quoted) length += text.Take(length).Count(sign => sign == '"'); JsonElement value = read.RootElement;
                if (value.ValueKind == JsonValueKind.Array && value.GetArrayLength() > 0 && value.EnumerateArray().All(one => one.ValueKind == JsonValueKind.String))
                    return (length, string.Join(", ", value.EnumerateArray().Select(one => one.GetString())));
                return value.ValueKind == JsonValueKind.Object || value.GetRawText().Contains('{') ? (length, Gone.ToString()) : null;
            }
        }
        catch (JsonException) { return null; }
    }

    // What acts on a preview has none by then, a hidden path cannot be asked for again, and a row that this window does not answer would only
    // say so.
    private static TypedCall? Again(TypedCall call) => Presses.OfPreview(call.Command) || ResearchDesk.IsPathRow(call.Command)
        || call.Command != FullTurn.Row && Instead.Rows.Contains(call.Command) || Lacks(call) ? null : call;

    // A row that asks which layout or look it sets says nothing without it, as after a drag; and a layout's preview is gone once it is applied.
    private static bool Lacks(TypedCall call) => call.Argument == null
        ? call.Command is LayoutPreviews.ApplyRow or "workspace.set" or "theme.select" or "density.preset.set"
        : call.Command == LayoutPreviews.ApplyRow && call.Argument.StartsWith(LayoutPreviews.Argument, StringComparison.Ordinal);

    // A turn in the words of the window; any other argument as the row's label shows it. The number of a preview is the window's own.
    private static string Given(ChromeCommand row, string argument)
    {
        if (Presses.OfPreview(row.Id) && row.Id != WordCommit.Row) return "";
        string given = Gap.Replace(Marked(row, argument), "");
        return row.Id is not (JumbleTurnRow.Row or FullTurn.Row or "jumble.word.commit") ? given
            : Letters.Replace(given, turn => JumbleTurnRow.Parse(turn.Value, null) is { Why: null } read ? PinnedMenu.Turn(read.Cap, read.Item) : turn.Value);
    }

    // The label that a notice begins with, and what follows it: "its name: why", "key · its name · why", or a call and what came of it.
    private static (string Label, string Why)? Parted(string said, CommandRegistry registry)
    {
        bool Named(string label) => registry.Commands.Values.Any(command => command.Label == label);
        string[] parts = said.Split(KeyNotice.Separator, 3);
        if (CallLine.Read(parts[0], registry) is { } call) return (registry.Commands[call.Command].Label, string.Join(KeyNotice.Separator, parts.Skip(1)));
        if (parts.Length > 1 && Named(parts[1])) return (parts[1], parts.Length > 2 ? parts[2] : "");
        int end = said.IndexOf(": ", StringComparison.Ordinal);
        return end > 0 && Named(said[..end]) ? (said[..end], said[(end + 2)..]) : Named(said) ? (said, "") : null;
    }
}

// A turn of the full puzzle from the record: the session's keys make it, and a row makes the same one once more.
public static class FullTurn
{
    public const string Row = "twist.apply", JumbleIsOn = "Jumble is on, and this is a turn of the full puzzle.";
    public static string? Why(SolveMoment? moment, bool waiting) => moment == null ? SessionRows.NoSession : moment.Mode != SolveCrossing.JumbleOff ? JumbleIsOn : waiting ? SolveCrossing.Busy : null;
}

// What a press in the Console does. The keys that were on their way go first (settle: why that failed), and then the row is asked once more:
// another solve may be open by then, or another step may be the newest. One press does one thing, or one sentence says why not. asked is the
// solver's press, which its control makes.
public sealed class RecordActs
{
    public const string NotNewest = "another step is the newest one now";
    private readonly FeedbackModel record;
    private readonly CommandRegistry registry;
    private readonly Func<string?> settle;
    private readonly Action<string, string?, UserEvent> press;
    private readonly Action<CommandReceipt, UserEvent> turn;
    private readonly Action<string> say;

    public RecordActs(FeedbackModel record, CommandRegistry registry, Func<string?> settle, Action<string, string?, UserEvent> press, Action<CommandReceipt, UserEvent> turn, Action<string> say)
    {
        this.record = record; this.registry = registry; this.settle = settle; this.press = press; this.turn = turn; this.say = say;
    }

    public void Again(long number, UserEvent asked)
    {
        if (Why(number) is { } why) { say($"{ConsoleRecord.AgainWord}: {why}"); return; }
        if (ConsoleRecord.Of(record, record.At(number)!.Value, registry).Again is not { } call) return;
        if (call.Command == FullTurn.Row) turn(record.Did(number)!, asked); else press(call.Command, call.Argument, asked);
    }

    public void Undo(long number, UserEvent asked)
    {
        if ((Why(number) ?? (record.Undoable != number ? NotNewest : null)) is { } why) say($"{ConsoleRecord.UndoWord}: {why}");
        else press(SessionRows.Undo, null, asked);
    }

    // What the window alone did needs nothing of the session.
    private string? Why(long number) => settle() is { } unread && record.Did(number) != null ? unread : record.Stands(number) ? null : SessionRows.OtherSession;

    // The typed line.
    public void Enter(string line, UserEvent asked)
    {
        (TypedCall? call, string? why) = ConsoleRecord.Typed(line, registry);
        if (call != null) { press(call.Command, call.Argument, asked); return; }
        long since = record.Logged;
        record.Log(ConsoleRows.Write(ConsoleKind.Typed, line)); record.Notice(why!, false, since);
    }
}

// Follows the frame's notices into the record. One waits for the line of its command, which comes after it, until the next one or the end
// of the step; with nothing said and nothing logged a step compares two numbers.
public sealed class NoticeRecord
{
    private readonly FeedbackModel record;
    private (string Text, bool Warns)? waits;
    private long logged;
    public NoticeRecord(FeedbackModel record) { this.record = record; }

    public void Said(string text, bool warns)
    {
        // The notice of a key says its row's own words again, cut to a line.
        if (waits is { } last && KeyNotice.Repeats(text, last.Text)) return;
        if (waits != null) Step();
        waits = (text, warns);
    }

    public void Step()
    {
        if (waits == null && record.Logged == logged) return;
        if (waits is { } said) record.Notice(said.Text, said.Warns, logged);
        (waits, logged) = (null, record.Logged);
    }
}
