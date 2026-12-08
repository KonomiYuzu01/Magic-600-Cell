using System;

namespace Magic600.Chrome;

// ADR-D03 D10 (ADR-D03.40; ADR-D01.82; T4-Q4 (1); D03-E-17): the import of a checked log, on sample data.
// - The row is file.log.import. Its file check gate: the document shown is a log whose check passed on the bytes it
//   has now, and whose file did not change on disk since (a log's compile is its check).
// - Its confirm gate: the row asks on a bar across the log's pane, with Confirm and Cancel in the form of the branch
//   switch's gate (ADR-D01.16). Nothing is dimmed, so the log can be read while it is asked. The question is of one
//   log at the bytes it was asked at: showing another document, or a change of the log, closes it.
// - Confirm is the solver's own action on that bar: only the bar's press confirms. It gives the host what an import
//   takes of the log: its saved state, its move count, its time and its model identity (LogFacts). An import takes
//   nothing else, so it never applies the log's layout, view or preferences (ADR-D03.41).
// Left for K2: the real import commit, its recovery checkpoint and its undo journal.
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

    private string? digest;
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
        Asking = null; digest = null;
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

    public static string AskedLine(Document log) => "Import " + log.Name + "? Confirm on the log's pane";
    public static string CancelledLine(Document log) => "Import cancelled: " + log.Name;
    public static string ImportedLine(Document log, LogFacts facts) =>
        FormattableString.Invariant($"Imported {log.Name}: {facts.Moves} moves · {facts.Time}; the layout, the view and the preferences are as they were");
}
