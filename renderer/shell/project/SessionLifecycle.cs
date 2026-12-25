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
/// while its practice copy is open, and <paramref name="PracticeFixture"/> that copy's fixture. <paramref name="Epoch"/> is
/// the number that the host draws anew at each opening, as its JSON has it: with <paramref name="Session"/> it names this
/// one opening of this one solve.</summary>
internal sealed record OpenSolve(string? Folder, string? Session, string? Epoch, ulong EngineRevision, string Revision, string Inventory,
    string? PracticeOf, string? PracticeFixture, string? Root)
{
    public static readonly OpenSolve None = new(null, null, null, 0, "null", "null", null, null, null);
    public bool IsOpen => Folder != null;
    public bool Practice => PracticeOf != null;

    public static OpenSolve Read(string answer)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement;
        if (Text(root, "folder") is not { } folder) return None with { Root = Text(root, "root") };
        JsonElement practice = root.GetProperty("practice");
        bool copy = practice.ValueKind == JsonValueKind.Object;
        JsonElement revision = root.GetProperty("revision");
        return new OpenSolve(folder, Text(root, "session"), revision.TryGetProperty("epoch", out JsonElement epoch) ? epoch.GetRawText() : null,
            root.GetProperty("engine_revision").GetUInt64(), revision.GetRawText(), root.GetProperty("inventory").GetRawText(), copy ? Text(practice, "session") : null, copy ? Text(practice, "fixture") : null, null);
    }

    internal static string? Text(JsonElement of, string field) =>
        of.ValueKind == JsonValueKind.Object && of.TryGetProperty(field, out JsonElement value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;
}

/// <summary>The host's two calls. Taken is false when the call failed: it then gives the host's reason and no answer.</summary>
internal interface ISolveHost
{
    /// <summary>Whether this is the host that the window holds now.</summary>
    bool Is(object? library, IntPtr handle);
    (bool Taken, string Answer, string Why) Lifecycle(string request);
    (bool Taken, string Answer, string Why) Inventory(string request);
}

/// <summary>A text of the window that no file has, with the opening of the solve that it was read from: its
/// <see cref="OpenSolve.Session"/> and its <see cref="OpenSolve.Epoch"/>. Both are null for a text that no open document of a
/// solve has: one of no script, or of an earlier session.</summary>
internal sealed record SolveText(Document Document, string? Session, string? Epoch)
{
    public bool Of(OpenSolve open) => open.IsOpen && (Session, Epoch) == (open.Session, open.Epoch);
}

/// <summary>The window's texts, from the part that holds the documents. <see cref="NoTexts"/> stands in until it gives
/// them.</summary>
/// <remarks>K2 P3 fills this in and gives it at the end of its adapter's Attach (<see cref="ILifecycleAdapter.Texts"/>). A
/// document of its set has the session and the epoch that <see cref="ILifecycleAdapter.Open"/> had when the set was filled;
/// its other texts have neither. Save is file.document.save, and Drop is file.document.close with discard, or for a text of
/// no document the end of that text. Each call has ended when it returns, so that <see cref="Unsaved"/> shows what came of it,
/// and gives null or the reason why not.</remarks>
internal interface ISolveTexts
{
    /// <summary>Takes over what was typed last. A reason stops a switch. A close goes on to ask about
    /// <see cref="Unsaved"/>, which has that text then.</summary>
    string? HandOver();
    IReadOnlyList<SolveText> Unsaved { get; }
    /// <summary>Saves a text of the open solve in its file. For a text without a file, null leaves it to the solve's folder:
    /// it is written there, and dropped here once every text has answered. That is right only where an opening shows the texts
    /// of <see cref="OpenSolve.Inventory"/> again (ADR-D01.79). Until then the reason is that it needs a file.</summary>
    string? Save(SolveText text, UserEvent? asked);
    /// <summary>Why <see cref="Drop"/> would refuse this text now. It changes nothing: every text is asked before the first one
    /// goes, since a drop cannot be taken back.</summary>
    string? DropRefusal(SolveText text);
    string? Drop(SolveText text, UserEvent? asked);
}

/// <summary>A window without documents.</summary>
internal sealed class NoTexts : ISolveTexts
{
    public static readonly ISolveTexts Only = new NoTexts();
    public string? HandOver() => null;
    public IReadOnlyList<SolveText> Unsaved => Array.Empty<SolveText>();
    public string? Save(SolveText text, UserEvent? asked) => null;
    public string? DropRefusal(SolveText text) => null;
    public string? Drop(SolveText text, UserEvent? asked) => null;
}

/// <summary>What a question is about: a row that waits for the solver's confirmation, the unsaved texts that a close or a
/// switch would leave, or how a close ended.</summary>
internal enum SolveAsks { Row, Unsaved, Ended }

/// <summary>A question to the solver: its title, its lines and its answers. The last answer is the one that changes nothing
/// more: leaving the question gives it.</summary>
internal sealed record SolveQuestion(SolveAsks Asks, string Row, string Title, IReadOnlyList<string> Lines, IReadOnlyList<string> Answers);

internal enum SolveEnd { Asked, Switched, Leaves, Refused, Stays }

/// <summary>How a row, or the answer to its question, went: it asked, the host switched, the window is to close, it did not run,
/// or the solver left all as it is. Words: why not, or the host's notice.</summary>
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

    // The window's own words about texts: those that Save cannot keep with the solve that is open, and why no row runs while
    // an answer about them is carried out.
    public const string OtherTexts = "The open solve does not have these texts.", StillAnswering = "the answer about the unsaved texts is still being carried out";

    // Null once the host is let go: no call reaches it from then on.
    private ISolveHost? host;
    private readonly string? menu;
    private string? questioned, practised, copy;
    private bool settled;
    // The texts that the standing question names.
    private IReadOnlyList<SolveText> listed = Array.Empty<SolveText>();
    /// <summary>The solver's answer about unsaved texts is being carried out: no other row, answer or close begins.</summary>
    public bool Answering { get; private set; }

    /// <param name="host">The host's calls.</param>
    /// <param name="menu">The twist menu's record file, or null: the host then takes the open solve's, or says it needs one.</param>
    public SessionLifecycle(ISolveHost host, string? menu) { this.host = host; this.menu = menu; }

    public OpenSolve Open { get; private set; } = OpenSolve.None;
    /// <summary>The window runs the session that its environment names, as every measured run does: it cannot switch.</summary>
    public bool Measured { get; set; }
    public SolveQuestion? Question { get; private set; }
    /// <summary>The newest recovery copy that the host made and named, or null when that is another solve's: the host makes a
    /// copy in the folder of the solve that it is of (lifecycle.rs).</summary>
    public string? Recovery => copy != null && Path.GetDirectoryName(copy) == Open.Folder ? copy : null;
    /// <summary>The folder of the solve that the window's start names, until that solve is opened (<see cref="Start"/>).</summary>
    public string? Named { get; set; }
    /// <summary>The fixture file that the open practice copy was made from, or null while no copy is open. The host keeps
    /// the fixture's digest only (<see cref="OpenSolve.PracticeFixture"/>).</summary>
    public string? Fixture => Open.Practice ? practised : null;
    /// <summary>A row's name on the screen.</summary>
    public Func<string, string> Label { get; set; } = row => row;
    /// <summary>The window's texts.</summary>
    public Func<ISolveTexts> Texts { get; set; } = () => NoTexts.Only;

    /// <summary>Whether these rules still hold the host that they started with, and it is the one that the window holds.
    /// </summary>
    public bool StartedWith(object? library, IntPtr handle) => host?.Is(library, handle) == true;

    /// <summary>The host is about to end. No call reaches it from now on, and nothing of its solve is kept: every row but the
    /// window's own exit says that no session is open.</summary>
    public void LetGo()
    {
        host = null;
        Open = OpenSolve.None;
        (practised, copy, Named, settled) = (null, null, null, false);
        Decline();
    }

    private (bool Taken, string Answer, string Why) Ask(string request) => host?.Lifecycle(request) ?? (false, "", SessionRows.NoSession);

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
        if (Answering) return StillAnswering;
        string? given = Given(argument);
        if (given == ConfirmArgument) return Question is { Asks: SolveAsks.Row } asked && asked.Row == command ? null : SessionGate.NotConfirmed;
        return command switch
        {
            Exit => null,
            _ when host == null => SessionRows.NoSession,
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

    /// <summary>Opens the solve that the window's start names, once, or null where the start names none. The host gives its
    /// notice about a cut last step to the first reader only, so the window calls this when it can show what comes back.
    /// </summary>
    public SolveCall? Start()
    {
        if (Named is not { } folder) return null;
        Named = null;
        return Send(Resume, folder);
    }

    /// <summary>
    /// Runs a row. session.resume goes to the host, and app.exit closes the window, at the solver's own key or click. The
    /// other three ask first, and only the press of the question's own button sends one, with the confirmation the host asks
    /// for: no other call can confirm. Where the open solve has unsaved texts, a switch asks about them in that one question,
    /// and Save or Discard is the press that sends it (<see cref="AnswerUnsaved"/>).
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
        if (Leaving(command, given) is { } stops) return stops;
        questioned = given;
        Question = new SolveQuestion(SolveAsks.Row, command, Label(command), Tells(command, given), new[] { ConfirmWord, CancelWord });
        return new SolveCall(SolveEnd.Asked);
    }

    // What the question of a row says that the row does.
    private IReadOnlyList<string> Tells(string command, string? given) => command switch
    {
        New => new[] { PuzzleOf(given) == Jumbling ? "Puzzle: Jumbling" : "Puzzle: Standard" },
        Practice => new[] { Open.Practice ? "Leave the practice copy and return to the solve." : given! },
        Resume => new[] { given! },
        _ => Array.Empty<string>(),
    };

    // What stops a switch before the host is asked for it, or null. What was typed last is taken over first, and the row does
    // not run where the session does not have that. Then the solver is asked about the unsaved texts of the solve that is left.
    // The other texts are not lost with a switch and are not asked about, so that the solver can go back to their session.
    private SolveCall? Leaving(string command, string? given)
    {
        if (command == Reset) return null;
        ISolveTexts texts = Texts();
        if (texts.HandOver() is { } held) return new SolveCall(SolveEnd.Refused, Plain(held));
        return AskAbout(command, given, texts.Unsaved.Where(text => text.Of(Open))) ? new SolveCall(SolveEnd.Asked) : null;
    }

    /// <summary>The solver left the question: nothing is sent.</summary>
    public void Decline() => (Question, questioned, listed) = (null, null, Array.Empty<SolveText>());

    /// <summary>The host switched by itself: an undo of session.new goes back to the solve before it. Why it could not be
    /// read, or null.</summary>
    public string? Follow()
    {
        Decline();
        (bool taken, string answer, string why) = Ask("{}");
        if (!taken) return why;
        Open = OpenSolve.Read(answer);
        return null;
    }

    /// <summary>The question that a close asks before anything ends, or null: no text is unsaved, or this is the close that
    /// the solver's answer asked for. What could not be handed over is among the unsaved texts, so its reason is not asked for
    /// here.</summary>
    public SolveQuestion? AskUnsaved()
    {
        if (settled) { settled = false; return null; }
        ISolveTexts texts = Texts();
        texts.HandOver();
        return AskAbout(Exit, null, texts.Unsaved) ? Question : null;
    }

    // Asks about these texts for a close, or for the switch that a row with this argument makes. Whether there is any.
    private bool AskAbout(string row, string? given, IEnumerable<SolveText> about)
    {
        const string unsaved = "Unsaved changes";
        SolveText[] texts = about.ToArray(), own = texts.Where(text => text.Of(Open)).ToArray(), others = texts.Except(own).ToArray();
        if (texts.Length == 0) return false;
        (listed, questioned) = (texts, given);
        var lines = new List<string>(row == Exit ? Array.Empty<string>() : Tells(row, given).Append(unsaved));
        if (own.Length > 0) lines.AddRange(new[] { Names(own), "Save keeps them with the solve." });
        if (others.Length > 0) lines.AddRange(new[] { Names(others), Open.IsOpen ? OtherTexts : "No solve is open to keep them." });
        Question = new SolveQuestion(SolveAsks.Unsaved, row, row == Exit ? unsaved : Label(row), lines,
            own.Length > 0 ? new[] { SaveWord, DiscardWord, CancelWord } : new[] { DiscardWord, CancelWord });
        return true;
    }

    /// <summary>The solver's answer to that question, and how the close or the switch that waits for it went. Only the press of
    /// the question's own button saves or drops a text. The first text that is refused ends the answer: nothing is switched or
    /// closed, no text is dropped, and the reason names that text. Asked: a question stands again, about texts that this one
    /// did not name or that the open solve does not have.</summary>
    public SolveCall AnswerUnsaved(string word, UserEvent? asked)
    {
        if (Question is not { Asks: SolveAsks.Unsaved, Row: var row, Answers: var offered }) return new SolveCall(SolveEnd.Stays);
        if (word is not (SaveWord or DiscardWord) || !offered.Contains(word))
        {
            Decline();
            return new SolveCall(SolveEnd.Stays);
        }
        if (asked is not { Kind: "click", Input: QuestionInput }) return new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed);
        bool saves = word == SaveWord;
        (string? given, SolveText[] own) = (questioned, listed.Where(text => text.Of(Open)).ToArray());
        IReadOnlyList<SolveText> of = saves ? own : listed;
        Decline();
        string? why;
        Answering = true;
        try { why = Moved(own) ?? (saves ? Save(own, asked) : Drop(of, asked)); }
        finally { Answering = false; }
        // The switch looks again, so it goes on only when the open solve has no unsaved text left.
        if (row != Exit) return why == null ? Send(row, given) : new SolveCall(SolveEnd.Refused, why);
        if (why == OtherTexts && AskUnsaved() != null) return new SolveCall(SolveEnd.Asked, why);
        if (why != null) return new SolveCall(SolveEnd.Refused, why);
        if (AskAbout(Exit, null, Texts().Unsaved.Except(of).Where(text => saves || text.Of(Open)))) return new SolveCall(SolveEnd.Asked);
        settled = true;
        return new SolveCall(SolveEnd.Leaves);
    }

    // Each text goes into its file, and then all of them into the solve's folder. Only then are those dropped that have no
    // file: the host still counts them as unsaved, and leaves no session that has one.
    private string? Save(IReadOnlyList<SolveText> own, UserEvent asked)
    {
        ISolveTexts texts = Texts();
        if (Each(own, text => texts.Save(text, asked)) is { } refused) return refused;
        SolveText[] left = own.Where(texts.Unsaved.Contains).ToArray();
        return Each(left, text => text.Document.Path == null ? null : SessionFeed.OutcomeUnknown) ?? Keep(own) ?? Drop(left, asked);
    }

    private string? Drop(IReadOnlyList<SolveText> of, UserEvent asked)
    {
        ISolveTexts texts = Texts();
        return Each(of, texts.DropRefusal) ?? Each(of, text => texts.Drop(text, asked));
    }

    // One text after the other, up to the first that is refused: its name and why, or null.
    private static string? Each(IEnumerable<SolveText> of, Func<SolveText, string?> done) =>
        of.Select(text => done(text) is { } no ? text.Document.Name + ": " + Plain(no) : null).FirstOrDefault(no => no != null);

    private static string Names(IEnumerable<SolveText> of) => string.Join(", ", of.Select(text => text.Document.Name));

    // Why nothing may be done with these texts, or null. The host ends the keys on their way before it answers, and one of them
    // may undo the opening: the solve that is open then is not the one that a text was read from.
    private string? Moved(IReadOnlyList<SolveText> own) =>
        own.Count == 0 ? null : Follow() is { } unread ? Plain(unread) : own.All(text => text.Of(Open)) ? null : OtherTexts;

    /// <summary>How the close ended, as what the solver must be told, or null when the solve closed whole.
    /// <paramref name="answered"/>: the host gave the record <paramref name="check"/>; else <paramref name="error"/> is its
    /// reason, and <paramref name="stays"/> says that the host kept the session open, over unsaved text for one. That is told
    /// of a session without a folder of its own too, since the quit would end it.</summary>
    public SolveQuestion? Closed(bool answered, bool stays, string error, string check)
    {
        if (!stays && !Open.IsOpen) return null;
        string reason = error;
        if (answered)
        {
            using JsonDocument record = JsonDocument.Parse(check);
            if (record.RootElement.TryGetProperty("whole", out JsonElement whole) && whole.ValueKind == JsonValueKind.True) { Open = OpenSolve.None; return null; }
            reason = OpenSolve.Text(record.RootElement, "reason") ?? "";
        }
        bool unknown = !answered && (!stays || error.Contains(UnknownOutcome, StringComparison.Ordinal));
        string title = unknown ? "It is not known whether the solve closed whole" : answered ? "The solve did not close whole" : "The solve did not close";
        string where = Recovery is { } made ? "Recovery copy: " + made : Open.IsOpen ? "Solve folder: " + Open.Folder : "";
        if (!stays) Open = OpenSolve.None;
        return new SolveQuestion(SolveAsks.Ended, Exit, title, new[] { reason.Length == 0 ? "" : Plain(reason), where }.Where(line => line.Length > 0).ToArray(),
            stays ? new[] { CloseWord, CancelWord } : new[] { CloseWord });
    }

    // Sends one row, unless something that it would leave stops it.
    private SolveCall Send(string command, string? given)
    {
        if (Leaving(command, given) is { } stops) return stops;
        (bool taken, string answer, string why) = Ask(Request(command, given));
        if (taken)
        {
            Decline();
            Open = OpenSolve.Read(answer);
            if (command == Practice) practised = given;
            return new SolveCall(SolveEnd.Switched, Notice(answer));
        }
        // A refusal names the recovery copy that was made before it failed.
        if (why.LastIndexOf(CopyWords, StringComparison.Ordinal) is >= 0 and int named) copy = why.Substring(named + CopyWords.Length);
        if (Open.IsOpen) Follow();
        return new SolveCall(SolveEnd.Refused, Plain(why));
    }

    // The host gives the notice of a cut last step once, with the opening that cut it.
    private string? Notice(string answer)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        string? folder = OpenSolve.Text(document.RootElement, "recovery_folder");
        copy = folder ?? copy;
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

    // Writes these texts of the open solve into its folder: why it could not, or null.
    // The host takes them only at the solve's present revision, which Moved reads just before.
    // What the window does not hold, the preferences and the start actions, stays as the host has it.
    private string? Keep(IReadOnlyList<SolveText> texts)
    {
        if (Moved(texts) is { } other) return other;
        using JsonDocument stored = JsonDocument.Parse(Open.Inventory);
        (bool taken, string answer, string why) = host!.Inventory(Json(json =>
        {
            json.WritePropertyName("revision"); json.WriteRawValue(Open.Revision);
            json.WriteStartObject("inventory");
            json.WriteNull("active");
            json.WriteStartArray("tabs");
            foreach (Document document in texts.Select(text => text.Document))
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
        if (!taken) return Names(texts) + ": " + Plain(why);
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
