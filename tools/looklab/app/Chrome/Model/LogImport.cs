using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// ADR-D03 D10 (ADR-D03.40; ADR-D01.82; T4-Q4 (1); D03-E-17): the import of a checked log.
// - The row is file.log.import. Its file check gate: the document shown is a log whose check passed on the bytes it
//   has now, and whose file did not change on disk since (a log's compile is its check).
// - Its confirm gate: the row asks on a bar across the log's pane, with Confirm and Cancel in the form of the branch
//   switch's gate (ADR-D01.16). Nothing is dimmed, so the log can be read while it is asked. The question is of one
//   log at the bytes it was asked at: showing another document, or a change of the log, closes it.
// - Confirm is the solver's own action on that bar: only the bar's press confirms. It gives the host what an import
//   takes of the log: its saved state, its move count, its time and its model identity (LogFacts). An import takes
//   nothing else, so it never applies the log's layout, view or preferences (ADR-D03.41).
// K2 (gap package 17): the same question of the live solve. SessionServices runs the file's check and sends the import;
// what may be asked, what stands and what the bar says is here. The host has the check too, and compares the file's bytes
// with it again before it commits.
public sealed class LogImport
{
    public const string Row = "file.log.import", ConfirmWord = "confirm", CancelWord = "cancel";
    public const string Question = "Import this log as the session?";
    public const string ConfirmTip = "Make this log the session. The layout, the view and the preferences stay as they are";
    public const string CancelTip = "Keep the session as it is";
    public const string NeedsLog = "it needs a checked log: show one first";
    public const string NotAsked = "no import is asked on the document shown";
    public const string Words = "it takes confirm or cancel";
    public const string AskedAlready = "it is asked already: Confirm or Cancel on the log's pane";
    // ADR-D03 D16: a log that holds two versions is imported only after the solver chooses one.
    public const string OnDisk = DiskChoice.ChooseFirst;
    public const string SolversOwn = "Confirm is the solver's own action: press Confirm on the log's pane";
    // The press of the bar's Confirm is the one user event that confirms an import: a click named by BarInput. The
    // host makes it where the press arrives; nothing here makes a user event.
    public const string BarInput = "import bar";
    public static bool IsBarPress(UserEvent? asked) => asked is { Kind: "click", Input: BarInput };

    // K2: the live solve's words.
    public const string Checking = "its file is being checked: the bar opens once that is over";
    public const string SaveFirst = "it has text that is in no file: save it first";
    public const string NeverSaved = "it was never saved: save it first";
    public const string OtherFile = "its file has other bytes than the log shown: close the log and open it again";
    public const string JumbleOn = "a log comes in only with Jumble off";

    // K2: the files whose check passed in the open solve, each with the digest that the check gave. A log is imported by
    // that digest and never by one that the window computed.
    private readonly HashSet<(string File, string Digest)> passed = new();
    private string? digest;
    // P11: the engine's own sentence on what an import leaves in a file, by the same bytes: null where nothing stays. A file that is not here is one of
    // which nobody knows it yet.
    // Not is why a log whose check passed cannot come in all the same, or null.
    private readonly Dictionary<(string File, string Digest), (string? Left, string? Not)> stays = new();
    // The log the solver is asked about (its document id), or null.
    public string? Asking { get; private set; }
    // A question opened or closed. Nothing was imported by it.
    public event Action? Asked;

    public static string? Word(string? argument) => string.IsNullOrWhiteSpace(argument) ? null : argument.Trim();

    // Whether the question is of this document at the bytes it has now.
    public bool AskingOf(Document shown) => Asking == shown.Id && digest == shown.Digest;

    // Why the row cannot run on the document shown, or null. No argument asks; confirm and cancel answer.
    public string? Reason(Document shown, string? argument)
    {
        string? word = Word(argument);
        if (word is not (null or ConfirmWord or CancelWord)) return Words;
        if (word != null) return AskingOf(shown) ? null : NotAsked;
        if (shown.Kind != DocumentKind.Log) return NeedsLog;
        if (shown.Facts == null) return "the file check did not pass: " + (shown.Reason ?? "no verified state");
        if (shown.DiskText != null) return OnDisk;
        return AskingOf(shown) ? AskedAlready : null;
    }

    // Asks: the bar opens on the log's pane. What the frame says.
    public string Ask(Document shown)
    {
        Asking = shown.Id; digest = shown.Digest;
        Safe.Raise(Asked);
        return AskedLine(shown);
    }

    // Cancel, or anything that closes the question: nothing is imported.
    public bool Close()
    {
        if (Asking == null) return false;
        Asking = null; digest = null; Line = null;
        Safe.Raise(Asked);
        return true;
    }

    // The host shows a document: a question about another log, or about other bytes of this one, is closed.
    public void Shown(Document shown) { if (Asking != null && !AskingOf(shown)) Close(); }

    // Confirm, by the bar's press only: the question closes and the host gets what the import takes of the log.
    // Null when the press is not the bar's or nothing is asked of the document shown; the question then stays.
    public LogFacts? Confirm(Document shown, UserEvent? asked)
    {
        if (!IsBarPress(asked) || !AskingOf(shown) || shown.Facts is not { } facts) return null;
        Close();
        return facts;
    }

    // On sample data the import shows the log's saved state as the session's: the demo's state of that id. It takes
    // nothing else of the log.
    public static bool Sample(SolvingDemo demo, LogFacts facts) => demo.Show(facts.Saved.Id);

    // K2: why the row cannot run on the live solve's document shown, or null. Asked again while the bar stands, it brings the
    // bar into view again.
    public string? LiveReason(Document shown, string? argument)
    {
        string? word = Word(argument);
        if (word is not (null or ConfirmWord or CancelWord)) return Words;
        if (word != null) return AskingOf(shown) ? null : NotAsked;
        if (shown.Kind != DocumentKind.Log) return NeedsLog;
        if (shown.Held is not { File: not null, Dirty: false }) return Unfiled(shown.Held);
        return shown.Lamp == CompileLamp.Problems ? Failed(shown) : null;
    }

    // Why no file has the log's text.
    private static string Unfiled(HeldDocument? held) => held switch
    {
        { PlaceWords: { } place } => place + ": " + (held.PlaceAct ?? "save it first"),
        { File: null } => NeverSaved,
        _ => SaveFirst,
    };

    // The check's own reason. The pane of a log whose bytes are no text gives that as its reason instead.
    public static string Failed(Document log) =>
        "the file check did not pass: " + (log.Compile?.Gates.FirstOrDefault(gate => !gate.Passed)?.Detail ?? log.Compile?.Problems.FirstOrDefault() ?? "no verified state");

    // K2: the host's check of a file passed on the bytes with this digest, or that check is not to be used any more.
    public void Pass(string file, string sha256) => passed.Add((file, sha256));
    public void Drop(string file, string sha256) => passed.Remove((file, sha256));
    public bool Stands(Document log) => log.Held is { File: { } file, Dirty: false } held && passed.Contains((file, held.Digest));

    // K2: another solve is open, or none: no check and no question of the earlier one stands.
    public void Forget() { passed.Clear(); stays.Clear(); Close(); }

    // P11: what the check of these bytes said of what stays in the file. A bar that stands already takes the sentence in.
    public void Says(string file, string sha256, string? sentence, string? not = null)
    {
        stays[(file, sha256)] = (string.IsNullOrWhiteSpace(sentence) ? null : sentence, not);
        if (Asking != null) Safe.Raise(Asked);
    }
    public bool Told(Document log) => log.Held is { File: { } file } held && stays.ContainsKey((file, held.Digest));
    public string? Not(Document log) => log.Held is { File: { } file } held ? stays.GetValueOrDefault((file, held.Digest)).Not : null;

    // K2: the bar's Confirm on the live solve: the file and the digest that its check gave, once. The question closes before
    // the solve is asked, so a second press finds none. Null when the press is not the bar's or no question stands.
    public (string File, string Digest)? Take(Document shown, UserEvent? asked)
    {
        if (!IsBarPress(asked) || !AskingOf(shown) || !Stands(shown)) return null;
        Close();
        return (shown.Held!.File!, shown.Held.Digest);
    }

    // K2: what the import will do to the live solve, as the bar that stands says it, or null.
    public string? Line { get => line == null ? null : of is { } at && stays.GetValueOrDefault(at).Left is { } left ? line + " " + left : line; private set => line = value; }
    private string? line;
    private (string, string)? of;

    public string AskLive(Document shown, string lost = "") { (Line, of) = (LineOf(shown) + lost, shown.Held is { File: { } file } held ? (file, held.Digest) : null); return Ask(shown); }

    // The length is left out where the text does not say it.
    public static string LineOf(Document log) => FormattableString.Invariant(
        $"Import this log{(Turns(log.Held?.Text) is { } turns ? $" of {turns} turn{(turns == 1 ? "" : "s")}" : "")} as one entry? One undo leads back. The layout, the view and the settings stay as they are.");

    // K2: how many turns lead from a log's start to its saved state (rust/c600-log/src/log.rs): along the parents of its
    // current move, each commit's turns, and of an undone part the turns that it kept. Null where the text does not say it.
    public static long? Turns(string? text)
    {
        try
        {
            using JsonDocument read = JsonDocument.Parse(text ?? "");
            JsonElement log = read.RootElement.GetProperty("payload").GetProperty("log");
            Dictionary<string, JsonElement> moves = log.GetProperty("history").GetProperty("moves").EnumerateArray().ToDictionary(move => move.GetProperty("id").GetString()!);
            long turns = 0;
            int left = moves.Count;
            for (string? at = log.GetProperty("saved").GetProperty("moves").GetString(); at != null; at = moves[at].GetProperty("parent").GetString())
            {
                // A line that comes back to itself has no length.
                if (left-- == 0) return null;
                if (moves[at].GetProperty("kind").GetString() switch { "commit" => "primitive_count", "partial_undo" => "keep", _ => null } is { } count)
                    turns = checked(turns + long.Parse(moves[at].GetProperty(count).GetString()!, NumberStyles.None, CultureInfo.InvariantCulture));
            }
            return turns;
        }
        catch (Exception error) when (error is JsonException or KeyNotFoundException or InvalidOperationException or ArgumentException or FormatException or OverflowException) { return null; }
    }

    // K2: the file that keeps the solve from before the import, where the answer of the committed import names it. A window
    // that is not told says nothing of it.
    public static string? Kept(string? answer)
    {
        if (string.IsNullOrEmpty(answer)) return null;
        using JsonDocument read = JsonDocument.Parse(answer);
        return read.RootElement.TryGetProperty("checkpoint", out JsonElement kept) && kept.ValueKind == JsonValueKind.String ? kept.GetString() : null;
    }

    public static string DoneLine(Document log, string? kept) =>
        $"Imported {log.Name} as one entry" + (kept == null ? "" : ". Your solve before the import is kept as " + kept);

    public static string AskedLine(Document log) => "Import " + log.Name + "? Confirm on the log's pane";
    public static string CancelledLine(Document log) => "Import cancelled: " + log.Name;
    public static string ImportedLine(Document log, LogFacts facts) =>
        FormattableString.Invariant($"Imported {log.Name}: {facts.Moves} moves · {facts.Time}; the layout, the view and the preferences are as they were");
}
