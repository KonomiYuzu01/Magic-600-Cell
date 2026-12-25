using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

namespace Magic600.Shell;

// K2 wiring package P2, the shell's half: the solve that is open and the five rows that open, change and leave one
// (session.new, session.resume, session.reset, session.practice, app.exit). This file builds the requests of m6h_lifecycle
// and m6h_session_inventory (renderer/bridge/host/src/lifecycle.rs) and reads their answers. It knows no window: the
// adapter in ShellAdapters.Lifecycle.cs draws the questions and calls the host, and tools/looklab/tests/K2P2Tests.cs runs
// these rules against a host of its own.

/// <summary>What m6h_lifecycle says is open. <paramref name="Folder"/> is null while no solve of its own folder is open;
/// <paramref name="Root"/> is then the folder that new solves go to. <paramref name="Revision"/> and
/// <paramref name="Inventory"/> are the host's own JSON. <paramref name="PracticeOf"/> is the folder of the solve that waits
/// while its practice copy is open, and <paramref name="PracticeFixture"/> that copy's fixture.</summary>
internal sealed record OpenSolve(string? Folder, string? Session, ulong EngineRevision, string Revision, string Inventory,
    string? PracticeOf, string? PracticeFixture, string? Root)
{
    public static readonly OpenSolve None = new(null, null, 0, "null", "null", null, null, null);
    public bool IsOpen => Folder != null;
    public bool Practice => PracticeOf != null;

    public static OpenSolve Read(string answer)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement;
        if (Text(root, "folder") is not { } folder) return None with { Root = Text(root, "root") };
        JsonElement practice = root.GetProperty("practice");
        bool copy = practice.ValueKind == JsonValueKind.Object;
        return new OpenSolve(folder, Text(root, "session"), root.GetProperty("engine_revision").GetUInt64(), root.GetProperty("revision").GetRawText(),
            root.GetProperty("inventory").GetRawText(), copy ? Text(practice, "session") : null, copy ? Text(practice, "fixture") : null, null);
    }

    internal static string? Text(JsonElement of, string field) =>
        of.ValueKind == JsonValueKind.Object && of.TryGetProperty(field, out JsonElement value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;
}

/// <summary>The host's two calls. Taken is false when the call failed: it then gives the host's reason and no answer.</summary>
internal interface ISolveHost
{
    (bool Taken, string Answer, string Why) Lifecycle(string request);
    (bool Taken, string Answer, string Why) Inventory(string request);
}

/// <summary>What a question is about: a row that waits for the solver's confirmation, the unsaved text of a window that
/// closes, or how a close ended.</summary>
internal enum SolveAsks { Row, Unsaved, Ended }

/// <summary>A question to the solver: its title, its lines and its answers. The last answer is the one that changes nothing
/// more: leaving the question gives it.</summary>
internal sealed record SolveQuestion(SolveAsks Asks, string Row, string Title, IReadOnlyList<string> Lines, IReadOnlyList<string> Answers);

internal enum SolveEnd { Asked, Switched, Leaves, Refused }

/// <summary>How a row went: it asked, the host switched, the window is to close, or it did not run. Words: why not, or the
/// host's notice.</summary>
internal sealed record SolveCall(SolveEnd End, string? Words = null);

internal sealed class SessionLifecycle
{
    public const string New = "session.new", Resume = "session.resume", Reset = "session.reset", Practice = "session.practice", Exit = "app.exit";
    /// <summary>The argument that confirms a row, and the source of the one user event that may give it: the press of the
    /// question's own button. The adapter makes that event where the press arrives; nothing here makes one.</summary>
    public const string ConfirmArgument = "confirm", QuestionInput = "session question";
    public const string ConfirmWord = "Confirm", CancelWord = "Cancel", SaveWord = "Save", DiscardWord = "Discard", CloseWord = "Close";
    /// <summary>The host's names of the two puzzles of a new solve.</summary>
    public const string Standard = "jumble-off", Jumbling = "jumble-on";
    // The host's own refusals (lifecycle.rs) of what the window knows already, so that a row says why before it is run.
    public const string NeedsFolder = "a session folder is required", NeedsFixture = "a practice fixture is required",
        NeedsSolve = "practice requires an open solve", InPractice = "leave practice with a confirmed practice action first",
        MeasuredRun = "a measured run cannot switch solves", NoSolve = "no durable solve is open", Puzzles = "puzzle must be `jumble-off` or `jumble-on`";
    private const string UnknownOutcome = "unknown_outcome", CopyWords = ", recovery folder ";
    private static readonly Regex Code = new(@"\A(?:KN\d+:)?[a-z_]+(?:\.[a-z_]+)+:\s*", RegexOptions.CultureInvariant);
    private static readonly Regex SystemNumber = new(@"\s*\(os error \d+\)", RegexOptions.CultureInvariant);

    private readonly ISolveHost host;
    private readonly string? menu;
    private string? questioned, practised;
    private bool settled;

    /// <param name="host">The host's calls.</param>
    /// <param name="menu">The twist menu's record file, or null: the host then takes the open solve's, or says it needs one.</param>
    public SessionLifecycle(ISolveHost host, string? menu) { this.host = host; this.menu = menu; }

    public OpenSolve Open { get; private set; } = OpenSolve.None;
    /// <summary>The window runs the session that its environment names, as every measured run does: it cannot switch.</summary>
    public bool Measured { get; set; }
    public SolveQuestion? Question { get; private set; }
    /// <summary>The newest recovery copy the host made and named, or null.</summary>
    public string? Recovery { get; private set; }
    /// <summary>The fixture file that the open practice copy was made from, or null while no copy is open. The host keeps
    /// the fixture's digest only (<see cref="OpenSolve.PracticeFixture"/>).</summary>
    public string? Fixture => Open.Practice ? practised : null;
    /// <summary>A row's name on the screen.</summary>
    public Func<string, string> Label { get; set; } = row => row;
    /// <summary>The window's open documents, or null while there are none.</summary>
    public Func<DocumentSet?> Documents { get; set; } = () => null;

    public static bool Handles(string command) => command is New or Resume or Reset or Practice or Exit;

    /// <summary>Whether a start with these names resumes a solve: the folder holds a journal already, and no fixture is laid
    /// over it. A measured run names a new folder, or a fixture's copy with its fixture.</summary>
    public static bool Names(string? folder, string? fixture) =>
        !string.IsNullOrEmpty(folder) && string.IsNullOrEmpty(fixture) && File.Exists(Path.Combine(folder, "journal"));

    /// <summary>The fixture file that a practice copy of a level of Learn is made from, or why there is none, which names it.
    /// It stands in the ladder's folder as practice/ID/fixture.json with its session/ beside it, the form that the host reads
    /// (renderer/bridge/host/src/fixture.rs).</summary>
    public static (string? Path, string? Missing) LevelFixture(string? learn, LearnLevel level)
    {
        if (level.Fixture is not { } name) return (null, level.Id + ": " + NeedsFixture);
        string file = Path.Combine(learn ?? "", "practice", name, "fixture.json");
        return learn != null && File.Exists(file) ? (file, null) : (null, level.Id + ": " + RowWords.NotBuilt + " (practice fixture " + name + ")");
    }

    /// <summary>The host's reason in plain words: without its code and the system's error number. A code that says the outcome
    /// is unknown is said in words.</summary>
    public static string Plain(string reason)
    {
        string words = reason;
        while (Code.Match(words) is { Success: true } code && code.Length < words.Length) words = words.Substring(code.Length);
        words = SystemNumber.Replace(words, "").Trim();
        if (reason.Contains(UnknownOutcome, StringComparison.Ordinal) && !words.Contains(UnknownOutcome, StringComparison.Ordinal)) words = SessionFeed.OutcomeUnknown + ": " + words;
        return words.Length == 0 ? reason : words.Replace(UnknownOutcome, "an unknown outcome", StringComparison.Ordinal);
    }

    /// <summary>Why a row cannot run now, or null.</summary>
    public string? Reason(string command, string? argument)
    {
        string? given = Given(argument);
        if (given == ConfirmArgument) return Question is { Asks: SolveAsks.Row } asked && asked.Row == command ? null : SessionGate.NotConfirmed;
        return command switch
        {
            Exit => null,
            Practice when Measured || !Open.IsOpen => NeedsSolve,
            Reset when !Open.IsOpen => Measured ? NoSolve : SessionRows.NoSession,
            New or Resume when Measured => MeasuredRun,
            New or Resume when Open.Practice => InPractice,
            New when given != null && PuzzleOf(given) == null => Puzzles,
            Resume when given == null => NeedsFolder,
            Practice when !Open.Practice && given == null => NeedsFixture,
            _ => null,
        };
    }

    /// <summary>Opens the solve that the window's start names.</summary>
    public SolveCall Start(string folder) => Send(Resume, folder);

    /// <summary>
    /// Runs a row. session.resume goes to the host, and app.exit closes the window, at the solver's own key or click. The
    /// other three ask first, and only the press of the question's Confirm sends one, with the confirmation the host asks
    /// for: no other call can confirm.
    /// </summary>
    public SolveCall Run(string command, string? argument, UserEvent? asked)
    {
        if (Reason(command, argument) is { } why) return new SolveCall(SolveEnd.Refused, why);
        string? given = Given(argument);
        if (given == ConfirmArgument)
        {
            if (asked is not { Kind: "click", Input: QuestionInput }) return new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed);
            string? of = questioned;
            Decline();
            return Send(command, of);
        }
        if (command is Resume or Exit)
            return asked == null ? new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly) : command == Exit ? new SolveCall(SolveEnd.Leaves) : Send(command, given);
        questioned = given;
        Question = new SolveQuestion(SolveAsks.Row, command, Label(command), command switch
        {
            New => new[] { PuzzleOf(given) == Jumbling ? "Puzzle: Jumbling" : "Puzzle: Standard" },
            Practice => new[] { Open.Practice ? "Leave the practice copy and return to the solve." : given! },
            _ => Array.Empty<string>(),
        }, new[] { ConfirmWord, CancelWord });
        return new SolveCall(SolveEnd.Asked);
    }

    /// <summary>The solver left the question: nothing is sent.</summary>
    public void Decline() { Question = null; questioned = null; }

    /// <summary>The host switched by itself: an undo of session.new goes back to the solve before it. Why it could not be
    /// read, or null.</summary>
    public string? Follow()
    {
        Decline();
        (bool taken, string answer, string why) = host.Lifecycle("{}");
        if (!taken) return why;
        Open = OpenSolve.Read(answer);
        return null;
    }

    private IReadOnlyList<Document> Unsaved => Documents()?.Documents.Where(document => document.Dirty).ToArray() ?? Array.Empty<Document>();

    /// <summary>The question that a close asks before anything ends, or null: no text is unsaved, or the solver has
    /// answered.</summary>
    public SolveQuestion? AskUnsaved()
    {
        IReadOnlyList<Document> texts = Unsaved;
        if (settled || texts.Count == 0) return null;
        string names = string.Join(", ", texts.Select(document => document.Name));
        questioned = null;
        return Question = Open.IsOpen
            ? new SolveQuestion(SolveAsks.Unsaved, Exit, "Unsaved changes", new[] { names, "Save keeps them with the solve." }, new[] { SaveWord, DiscardWord, CancelWord })
            : new SolveQuestion(SolveAsks.Unsaved, Exit, "Unsaved changes", new[] { names, "No solve is open to keep them." }, new[] { DiscardWord, CancelWord });
    }

    /// <summary>The solver's answer to it: whether the close goes on, or why the text could not be saved.</summary>
    public (bool Closes, string? Why) AnswerUnsaved(string word)
    {
        Decline();
        string? why = word == SaveWord ? Keep() : null;
        settled = why == null && word is SaveWord or DiscardWord;
        return (settled, why);
    }

    /// <summary>How the close ended, as what the solver must be told, or null when the solve closed whole.
    /// <paramref name="answered"/>: the host gave the record <paramref name="check"/>; else <paramref name="error"/> is its
    /// reason, and <paramref name="stays"/> says that the host kept the solve open.</summary>
    public SolveQuestion? Closed(bool answered, bool stays, string error, string check)
    {
        settled = false;
        string reason = error;
        if (answered)
        {
            using JsonDocument record = JsonDocument.Parse(check);
            if (record.RootElement.TryGetProperty("whole", out JsonElement whole) && whole.ValueKind == JsonValueKind.True) { Open = OpenSolve.None; return null; }
            reason = OpenSolve.Text(record.RootElement, "reason") ?? "";
        }
        bool unknown = !answered && (!stays || error.Contains(UnknownOutcome, StringComparison.Ordinal));
        string title = unknown ? "It is not known whether the solve closed whole" : answered ? "The solve did not close whole" : "The solve did not close";
        string where = Recovery is { } copy ? "Recovery copy: " + copy : "Solve folder: " + Open.Folder;
        if (!stays) Open = OpenSolve.None;
        return new SolveQuestion(SolveAsks.Ended, Exit, title, (reason.Length == 0 ? Array.Empty<string>() : new[] { Plain(reason) }).Append(where).ToArray(),
            stays ? new[] { CloseWord, CancelWord } : new[] { CloseWord });
    }

    // Sends one row. The unsaved text of the solve that is left goes into that solve's own folder first, so a switch loses
    // none; a solve that cannot take it is not left.
    private SolveCall Send(string command, string? given)
    {
        if (command != Reset && Keep() is { } lost) return new SolveCall(SolveEnd.Refused, lost);
        (bool taken, string answer, string why) = host.Lifecycle(Request(command, given));
        if (taken)
        {
            Open = OpenSolve.Read(answer);
            if (command == Practice) practised = given;
            return new SolveCall(SolveEnd.Switched, Notice(answer));
        }
        // A refusal names the recovery copy that was made before it failed.
        if (why.LastIndexOf(CopyWords, StringComparison.Ordinal) is >= 0 and int named) Recovery = why.Substring(named + CopyWords.Length);
        if (Open.IsOpen) Follow();
        return new SolveCall(SolveEnd.Refused, Plain(why));
    }

    // The host gives the notice of a cut last step once, with the opening that cut it.
    private string? Notice(string answer)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        string? folder = OpenSolve.Text(document.RootElement, "recovery_folder");
        Recovery = folder ?? Recovery;
        return OpenSolve.Text(document.RootElement, "notice") is not { } notice ? null : folder == null ? notice : notice + ". Recovery copy: " + folder;
    }

    private string Request(string command, string? given) => Json(json =>
    {
        json.WriteString("row", command);
        json.WriteStartObject("args");
        switch (command)
        {
            case New: json.WriteString("puzzle", PuzzleOf(given) ?? Standard); break;
            case Resume: json.WriteString("session", given); break;
            case Reset: json.WriteString("session", Open.Session); break;
            case Practice when Open.Practice: json.WriteString("session", Open.PracticeOf); json.WriteString("fixture", Open.PracticeFixture); break;
            case Practice: json.WriteString("session", PracticeFolder(Open.Folder!)); json.WriteString("fixture", given); break;
        }
        if (menu != null && command != Reset) json.WriteString("menu", menu);
        if (command != Resume) json.WriteBoolean("confirm", true);
        json.WriteEndObject();
    });

    // A practice copy is a session of its own, in a new folder beside its solve's.
    private static string PracticeFolder(string solve)
    {
        string beside = Path.GetDirectoryName(Path.TrimEndingDirectorySeparator(solve)) ?? solve;
        for (int n = 1; ; n++)
            if (Path.Combine(beside, FormattableString.Invariant($"practice-{n}")) is var folder && !Directory.Exists(folder) && !File.Exists(folder)) return folder;
    }

    // Writes the window's open documents into the open solve's folder when one of them is unsaved: why it could not, or null.
    // The host takes them only at the solve's present revision, so that is read just before. What the window does not hold,
    // the preferences and the start actions, stays as the host has it.
    private string? Keep()
    {
        if (!Open.IsOpen || Unsaved.Count == 0 || Documents() is not { } set) return null;
        if (Follow() is { } unread) return Plain(unread);
        using JsonDocument stored = JsonDocument.Parse(Open.Inventory);
        (bool taken, string answer, string why) = host.Inventory(Json(json =>
        {
            json.WritePropertyName("revision"); json.WriteRawValue(Open.Revision);
            json.WriteStartObject("inventory");
            json.WriteString("active", set.Active.Kind == DocumentKind.Session ? null : set.Active.Id);
            json.WriteStartArray("tabs");
            foreach (Document document in set.Documents.Where(document => document.Kind != DocumentKind.Session))
            {
                bool file = document.Path != null && document.SavedDigest != null;
                json.WriteStartObject();
                json.WriteString("id", document.Id); json.WriteString("text", document.Text); json.WriteBoolean("dirty", document.Dirty);
                json.WriteString("file", file ? document.Path : null); json.WriteString("saved", file ? document.SavedDigest : null);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            foreach (string field in new[] { "preferences", "start_actions" })
                if (stored.RootElement.ValueKind == JsonValueKind.Object && stored.RootElement.TryGetProperty(field, out JsonElement value)) { json.WritePropertyName(field); value.WriteTo(json); }
            json.WriteEndObject();
        }));
        if (!taken) return Plain(why);
        Open = OpenSolve.Read(answer);
        return null;
    }

    private static string? PuzzleOf(string? given) => given?.ToLowerInvariant() is Standard or Jumbling ? given.ToLowerInvariant() : null;

    // An argument as it was typed: a path may stand in quotes.
    private static string? Given(string? argument) => argument?.Trim().Trim('"').Trim() is { Length: > 0 } given ? given : null;

    private static string Json(Action<Utf8JsonWriter> fields)
    {
        using var bytes = new MemoryStream();
        using (var json = new Utf8JsonWriter(bytes))
        {
            json.WriteStartObject(); fields(json); json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(bytes.ToArray());
    }
}
