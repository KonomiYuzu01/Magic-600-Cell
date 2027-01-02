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
// (renderer/bridge/host/src/lifecycle.rs) and reads their answers. It knows no window: the adapter in
// ShellAdapters.Lifecycle.cs draws the questions and calls the host, and tools/looklab/tests/K2P2Tests.cs runs these rules
// against a host of its own.
//
// An unsaved text has one source, over a close and an opening too: the host's documents. The host writes them into the solve's folder
// shortly after each change, and the exit does it once more and into the log beside them, in the call that compares them with what the
// window showed; the next opening has them again, also after a crash (rust/c600-session/src/documents.rs and documents/keeper.rs).
// The tabs of the folder's workspace.json could hold such a text as well, but nothing compares those. So the window writes no text
// there and reads none, and the host leaves that file as it is.

/// <summary>One opening of one solve, as the host names it: session, epoch and opening id; all null for no solve. Mode changes within one opening.</summary>
internal readonly record struct SolveOpening(string? Session, string? Epoch, string? Opening = null)
{
    /// <summary>The opening that a revision of the host's is of.</summary>
    public static SolveOpening Of(JsonElement revision, string? opening = null) => revision.ValueKind != JsonValueKind.Object ? default
        : new(OpenSolve.Text(revision, "session"), revision.TryGetProperty("epoch", out JsonElement epoch) ? epoch.GetRawText() : null, opening);

    /// <summary>Whether both are one opening of one solve. Its head may have the other puzzle meanwhile: what the host keeps for
    /// the session, a running job or a registered row, goes on then.</summary>
    public bool Continues(SolveOpening earlier) => (Session, Epoch) == (earlier.Session, earlier.Epoch);

    /// <summary>What the host has installed, by an answer of m6h_receipts: the solve identity and mode of its newest receipt. Null where it has none.</summary>
    public static (SolveOpening Opening, string? Mode)? Newest(string receipts)
    {
        using JsonDocument document = JsonDocument.Parse(receipts);
        JsonElement list = document.RootElement.GetProperty("receipts");
        if (list.GetArrayLength() is not (> 0 and int count)) return null;
        JsonElement last = list[count - 1], after = last.GetProperty("after");
        return (Of(after, OpenSolve.Text(last, "opening")), OpenSolve.Text(after, "mode"));
    }
}

/// <summary>What m6h_lifecycle says is open. <paramref name="Folder"/> is null while no solve of its own folder is open;
/// <paramref name="Root"/> is then the folder that new solves go to. <paramref name="PracticeOf"/> is the folder of the solve
/// that waits while its practice copy is open, and <paramref name="PracticeFixture"/> that copy's fixture.
/// <paramref name="Epoch"/> is the number that the host draws anew at each opening, as its JSON has it: with
/// <paramref name="Session"/> it names this one opening of this one solve.</summary>
internal sealed record OpenSolve(string? Folder, string? Session, string? Epoch, ulong EngineRevision, string? PracticeOf, string? PracticeFixture, string? Root)
{
    public static readonly OpenSolve None = new(null, null, null, 0, null, null, null);
    public bool IsOpen => Folder != null;
    public bool Practice => PracticeOf != null;
    /// <summary>Whether it is a practice copy, also one that is open by itself, beside no solve.</summary>
    public bool Copy { get; init; }
    /// <summary>The host's opening id of this solve, or null where none is named.</summary>
    public string? OpeningId { get; init; }
    /// <summary>The puzzle mode of its head, by the host's name of it; changes within one opening on a crossing or its undo.</summary>
    public string? Puzzle { get; init; }
    /// <summary>The one opening that this is (session, epoch and opening id; never includes the mode).</summary>
    public SolveOpening Opening => new(Session, Epoch, OpeningId);

    public static OpenSolve Read(string answer)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement;
        if (Text(root, "folder") is not { } folder) return None with { Root = Text(root, "root") };
        JsonElement practice = root.GetProperty("practice");
        bool copy = practice.ValueKind == JsonValueKind.Object;
        JsonElement rev = root.GetProperty("revision");
        string? openingId = Text(root, "opening");
        var (_, epoch, _) = SolveOpening.Of(rev, openingId);
        return new OpenSolve(folder, Text(root, "session"), epoch, root.GetProperty("engine_revision").GetUInt64(),
            copy ? Text(practice, "session") : null, copy ? Text(practice, "fixture") : null, null)
            { OpeningId = openingId, Puzzle = Text(rev, "mode"), Copy = copy || root.TryGetProperty("copy", out JsonElement one) && one.ValueKind == JsonValueKind.True };
    }

    internal static string? Text(JsonElement of, string field) =>
        of.ValueKind == JsonValueKind.Object && of.TryGetProperty(field, out JsonElement value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;
}

/// <summary>The host's call. Taken is false when it failed: it then gives the host's reason and no answer.</summary>
internal interface ISolveHost
{
    /// <summary>Whether this is the host that the window holds now.</summary>
    bool Is(object? library, IntPtr handle);
    (bool Taken, string Answer, string Why) Lifecycle(string request);

    /// <summary>Begins to open a solve beside the frame (m6h_lifecycle_start): its job, or 0 for none, and the answer, or why not.
    /// With neither a job nor a reason, the request belongs to <see cref="Lifecycle"/>.</summary>
    (ulong Job, string? Answer, string? Why) Begin(string request) => (0, null, null);
    /// <summary>Whether the job's solve stands and waits to be taken over, and how far it is. Null for a job that ended.</summary>
    (bool Stands, ulong Done, ulong Total)? At(ulong job) => null;
    /// <summary>The answer of the solve that the job opened, or why it opened none. Both null while it is at work.
    /// givesUp: the texts that the solver agreed to lose with it (<see cref="Yes.Gives"/>).</summary>
    (string? Answer, string? Why) Take(ulong job, string? givesUp = null) => (null, SessionRows.NoSession);
    /// <summary>Ends the job: its solve is not opened.</summary>
    void Drop(ulong job) { }
}

/// <summary>What a question is about: a row that waits for the solver's confirmation, how a close ended, or the mix of a new
/// solve.</summary>
internal enum SolveAsks { Row, Ended, Mix }

/// <summary>A damaged solve, by the name that the solver knows it by and its folder, and what stays of it. Its whole steps can go into a
/// new solve, on the solver's yes to just this number (session.rescue; renderer/bridge/host/src/lifecycle/rescue.rs). Yes and Drops:
/// what the solver agreed before to lose of the open solve with that. Nothing of it is given up before the new solve stands.</summary>
internal sealed record Rescue(string Given, string From, WholeSteps Whole)
{
    public Yes? Yes { get; init; }
    public IReadOnlyList<Loss> Drops { get; init; } = Array.Empty<Loss>();
}

/// <summary>The unsaved texts of the open solve that the solver agreed to lose with a switch, each as it was shown to them. They are
/// closed by nobody before: the switch's own request names them, and the host lets them go when nothing can refuse it any more
/// (lifecycle.rs, gives_up). So whatever fails, and whatever the solver stops, the open solve has them.</summary>
internal sealed record Yes(IReadOnlyList<HeldDocument> Texts)
{
    /// <summary>As the host compares it with what is unsaved then.</summary>
    public string Gives => Expect.Unsaved(Texts[0].Opening, Texts.Select(UnsavedMark.Of));
}

/// <summary>A question to the solver: its title, its lines and its answers. The first one has the keyboard. The last answer is the one
/// that changes nothing more, unless <see cref="Stays"/> names it: leaving the question gives it.</summary>
internal sealed record SolveQuestion(SolveAsks Asks, string Row, string Title, IReadOnlyList<string> Lines, IReadOnlyList<string> Answers)
{
    /// <summary>The unsaved documents that a yes gives up, each at the text that the solver was shown. With any of them it is the
    /// question that a close of the window asks (<see cref="IServicesAdapter.Asks"/>), about a row.</summary>
    public IReadOnlyList<HeldDocument> Texts { get; init; } = Array.Empty<HeldDocument>();

    /// <summary>What else a yes gives up, as it was when the question named it (<see cref="SessionLifecycle.Drops"/>).</summary>
    public IReadOnlyList<Loss> Drops { get; init; } = Array.Empty<Loss>();

    /// <summary>Whether a yes loses something and settles nothing else: it is asked in the sheet of a close, with the same ways out.
    /// The choice of a puzzle names what goes with it in its own lines.</summary>
    public bool Loses => Puzzle == null && Texts.Count + Drops.Count > 0;
    /// <summary>The answer that has the keyboard at first: the one that keeps everything, where another loses something.</summary>
    public string Begins => Texts.Count + Drops.Count > 0 ? Stays : Answers[0];

    /// <summary>Whether the first answer may be the one bright key: a new solve that gives nothing up. An answer that loses or
    /// replaces something never is.</summary>
    public bool Leads => Puzzle != null && Texts.Count + Drops.Count == 0;

    /// <summary>The answer that leaving the question gives.</summary>
    public string Stays { get => _stays ?? Answers[^1]; init => _stays = value; }
    private readonly string? _stays;

    /// <summary>The puzzle that a yes makes, by the host's name of it, where the question of a new solve asks for it
    /// (<see cref="SessionLifecycle.Choose"/>), or null.</summary>
    public string? Puzzle { get; init; }

    /// <summary>How that solve is mixed once it is made, or null: it starts solved.</summary>
    public MixWish? Mix { get; init; }

    /// <summary>The damaged solve that the row is about, or null. Where the question also gives something up it is asked first, and the
    /// one about the rescue follows (<see cref="SessionLifecycle.Run"/>).</summary>
    public Rescue? Rescue { get; init; }

    /// <summary>Whether it is the standing question with other lines: its buttons stay, so that a press on one is not lost.</summary>
    public bool OnlyLinesOf(SolveQuestion? standing) => standing != null && (Asks, Row, Title) == (standing.Asks, standing.Row, standing.Title)
        && Puzzle == null && standing.Puzzle == null && Texts.Count == 0 && standing.Texts.Count == 0 && Answers.SequenceEqual(standing.Answers);
}

internal enum SolveEnd { Asked, Switched, Leaves, Refused, Beside, Listed, Opens }

/// <summary>How a row went: it asked, the host switched, the window is to close, it did not run, the practice copy goes on in a
/// window of its own, the list of the user's solves is to open, or a solve is being opened beside the frame, and
/// <see cref="SessionLifecycle.Step"/> takes it over. Words: why not, why it asks again, or the host's notice.</summary>
internal sealed record SolveCall(SolveEnd End, string? Words = null);

/// <summary>Whose picture is on the screen. An opening shows its own once a frame draws its revision; until then the picture is
/// the earlier solve's, so nothing on it is this one's. Revisions only grow, over openings too.</summary>
internal sealed class SolvePicture
{
    private ulong shows;
    // The opening that each button was pressed in, on that opening's own picture.
    private readonly Dictionary<long, ulong> presses = new();

    /// <summary>A frame was submitted, with the revision of its labels and the one of the picture under them.</summary>
    public void Submitted(ulong engineRevision, ulong publicationRevision) => shows = Math.Min(engineRevision, publicationRevision);

    /// <summary>Whether the picture is of the solve that was opened at this revision.</summary>
    public bool Of(ulong opened) => opened != 0 && shows >= opened;

    /// <summary>Whether a press or a release of a button is the open solve's. A release is only where its press was.</summary>
    public bool Takes(long button, bool pressed, ulong opened)
    {
        bool began = presses.Remove(button, out ulong of) && of == opened;
        if (pressed && Of(opened)) presses[button] = opened;
        return Of(opened) && (pressed || began);
    }
}

/// <summary>The rows that the window registered in the host's session. They last as long as that session does: a reset stays in
/// it, and another opening has none.</summary>
internal sealed class SolveRows
{
    private readonly HashSet<string> rows = new();
    private SolveOpening of;
    public int Count => rows.Count;

    /// <summary>This opening is the one that is asked about from now on. Whether it is another one.</summary>
    public bool In(SolveOpening open)
    {
        if (open.Continues(of)) return false;
        rows.Clear(); of = open;
        return true;
    }

    public bool Add(string row) => rows.Add(row);
    public bool Has(string row) => rows.Contains(row);
    public void Remove(string row) => rows.Remove(row);
}

internal sealed class SessionLifecycle
{
    public const string New = "session.new", Resume = "session.resume", Reset = "session.reset", Practice = "session.practice", Exit = "app.exit";
    /// <summary>The argument that confirms a row, and the source of the one user event that may give it: the press of the
    /// question's own button. The adapter makes that event where the press arrives; nothing here makes one.</summary>
    public const string ConfirmArgument = "confirm", QuestionInput = "session question";
    public const string ConfirmWord = "Confirm", CancelWord = "Cancel", CloseWord = "Close";
    /// <summary>The rescue of a damaged solve: the host's row, which the window has no row of its own for, since session.resume leads to
    /// it; the title of its question and its yes.</summary>
    public const string RescueRow = "session.rescue", DamagedTitle = "The solve is damaged", RescueWord = "Make a new solve";
    public const string StaysDamaged = "the damaged solve stays as it is", LastDamaged = "The last solve did not open: it is damaged";
    /// <summary>The words of a mix: its stop, and the one button of a mix that ended before it was whole.</summary>
    /// <summary>The two rows that can go back over the start of a new solve, and so leave it for the earlier one (W12.4). The host refuses
    /// them until the solver says yes to just that (lifecycle.rs, leaving).</summary>
    public const string Undo = SessionRows.Undo, Roll = "session.rollback", LeaveTitle = "Leave this solve?", LeaveWord = "Leave this solve";
    public const string StopWord = "Stop", MixWord = "Mix it", ClearWord = "Empty the steps";
    /// <summary>The argument of session.practice that opens the last copy once more. Without one it makes a new copy.</summary>
    public const string AgainArgument = "again";
    /// <summary>The host's names of the two puzzles of a new solve.</summary>
    public const string Standard = "jumble-off", Jumbling = "jumble-on";
    // The way that mixes a new solve of each puzzle. A puzzle that has none here starts solved.
    private static readonly IReadOnlyDictionary<string, MixWay> Mixers = new Dictionary<string, MixWay>
    {
        [Standard] = MixWay.Standard,
        [Jumbling] = MixWay.Jumbling,
    };
    // The host's own refusals (lifecycle.rs) of what the window knows already, so that a row says why before it is run.
    public const string NeedsFolder = "a session folder is required", NeedsFixture = "a practice fixture is required",
        NeedsSolve = "practice requires an open solve", InPractice = "leave practice with a confirmed practice action first",
        MeasuredRun = "a measured run cannot switch solves", NoSolve = "no durable solve is open", Puzzles = "puzzle must be `jumble-off` or `jumble-on`",
        InACopy = "this is a practice copy already: make the copy from the solve itself", NeedsJumbleOff = "a practice copy of the present state needs Jumble off";
    /// <summary>And the window's own: what a copy's window does not do, and what no copy starts from.</summary>
    public const string CopysWindow = "this window is a practice copy: close it to return to your solve", NoWindow = "a practice copy opens from the solver's own window",
        NoCopy = "the folder holds no practice copy, so this window does not open it";
    /// <summary>A plain start's: why no other solve is made or opened meanwhile, and what stands over the list where it opened none.</summary>
    public const string OpensLast = "the last solve is being opened: stop it first", OpensOne = "another solve is being opened: stop it first", NotOpened = "The last solve did not open: ";
    // The steps from one look at the opening to the next.
    private const int Every = 10;
    /// <summary>The exit code of a measured run that ended over unsaved text. The others are 0, 1 for a script that stopped
    /// (ShellJumble.cs) and 3 for a close that did not answer (Shell.cs); 2 is a wrong launch (launch.py).</summary>
    public const int UnsavedExit = 4;
    /// <summary>The exit code of a unit's practice copy that did not open (<see cref="PracticeWindow.MustOpen"/>).</summary>
    public const int UnopenedExit = 5;
    /// <summary>The exit code of a unit that lost something with its close, or whose solve did not close whole (<see cref="UnitEnd"/>).</summary>
    public const int LostExit = 6;
    private const string UnknownOutcome = "unknown_outcome", CopyWords = ", recovery folder ";
    // How the host refuses to open a solve whose journal is damaged, and also one that it cannot write in now.
    private const string Damage = "KN5:unknown_outcome.read_only_recovery";
    private static readonly Regex Code = new(@"\A(?:KN\d+:)?[a-z_]+(?:\.[a-z_]+)+:\s*", RegexOptions.CultureInvariant);
    private static readonly Regex SystemNumber = new(@"\s*\(os error \d+\)", RegexOptions.CultureInvariant);

    // Null once the host is let go: no call reaches it from then on.
    private ISolveHost? host;
    private readonly string? menu;
    private string? questioned, practised, copy;
    // When the history of this opening is asked next for a mix that another window left in the middle (StepMix), or null.
    private double? looks;
    // The frame of the last try to read what the host went over to.
    private ulong tried;
    // Whether the start names no session and has not asked for the last solve yet, and the steps of its opening.
    private bool plain;
    private int steps;
    // The solve that the solver opens, as they named it, what else they agreed to lose with the switch, whether they were asked about
    // the switch once more, and their yes to lose texts that are still there. The open solve can be used until then, so it is asked about when the other one stands.
    private (string Given, IReadOnlyList<Loss> Agreed, bool Asked, Rescue? Of, Yes? Yes)? resumes;
    // The whole name of the solve that a plain start opens.
    private string? last;
    private (bool Stands, ulong Done, ulong Total)? course;

    /// <param name="host">The host's calls.</param>
    /// <param name="menu">The twist menu's record file, or null: the host then takes the open solve's, or says it needs one.</param>
    public SessionLifecycle(ISolveHost host, string? menu) { this.host = host; this.menu = menu; }

    public OpenSolve Open { get; private set; } = OpenSolve.None;
    /// <summary>The folder of the session that the window runs by itself, or null. Its environment names it, as every measured
    /// run's does, and the window cannot switch.</summary>
    public string? Runs { get; set; }
    public bool Measured => Runs != null;
    private int _exitCode;
    /// <summary>What the window exits with: 0, <see cref="UnsavedExit"/> or <see cref="LostExit"/>.</summary>
    public int ExitCode => UnitEnd.Code ?? _exitCode;
    /// <summary>Why the window has no solve although the host went over to one: that one could not be read. Null at any other
    /// time. <see cref="Follows"/> asks for it again.</summary>
    public string? Unread { get; private set; }
    /// <summary>The number of the window's frame.</summary>
    public Func<ulong> Frame { get; set; } = () => 0;
    /// <summary>The folder of the solve that is open, or null while none is: what the window keeps with a solve is there.
    /// </summary>
    public string? Folder => host == null ? null : Runs ?? Open.Folder;
    public SolveQuestion? Question { get; private set; }
    /// <summary>The mix of the solve that was made last, while it runs or the solver has not answered how it ended, or null. It goes
    /// with the opening that it is for (<see cref="Adopt"/>).</summary>
    public SolveMix? Mix { get; private set; }
    // The mix that nobody is asked about any more. The receipt of its commit may still come.
    private SolveMix? unmixed;
    /// <summary>Whether the host left the last solve by itself (<see cref="Follows"/>): nobody was asked then about what the window
    /// held of it.</summary>
    public bool ByHost { get; private set; }
    /// <summary>Whether no question named the words that were typed before the last change of <see cref="Open"/>, so that they stay: the host left the solve
    /// by itself, or it was a reset, which stays in its opening.</summary>
    public bool Unasked { get; private set; }
    /// <summary>The practice copy's window beside this one, or null where none may start.</summary>
    public PracticeWindow? Beside { get; set; }
    /// <summary>Whether this window was started for a practice copy. It opens that copy and nothing else.</summary>
    public bool CopyWindow { get; init; }
    /// <summary>Whether the window must say that it shows a practice copy.</summary>
    public bool InCopy => CopyWindow || Open.Copy;
    /// <summary>What a mix asks of the window, once the frame stands.</summary>
    public IMixHost? Mixer { get; set; }
    /// <summary>The newest recovery copy that the host made and named, or null when that is another solve's: the host makes a
    /// copy in the folder of the solve that it is of (lifecycle.rs).</summary>
    public string? Recovery => copy != null && Path.GetDirectoryName(copy) == Open.Folder ? copy : null;
    /// <summary>The folder of the solve that the window's start names, until that solve is opened (<see cref="Start"/>).</summary>
    public string? Named { get; set; }
    /// <summary>The host's job that opens a solve now, the last one or the one that the solver chose, and its short name, or null.
    /// </summary>
    public (ulong Job, string Name)? Opening { get; private set; }
    /// <summary>What the window says of it.</summary>
    public string? OpeningWords => Opening is not { } opening ? null
        : $"Opening {opening.Name}\u2026 " + (course is { Total: > 0 } at ? FormattableString.Invariant($"{at.Done * 100 / at.Total}%. ") : "") + "Press to stop.";
    /// <summary>Whether a solve is being opened, or a plain start has still to ask for the last one (<see cref="Step"/>). A window that may have no practice copy beside it
    /// is a watched one, a measured run's or a copy's, and starts without it.</summary>
    public bool Starts => plain && Beside != null || Opening != null;
    /// <summary>The fixture file that the open practice copy was made from, or null while no copy is open. The host keeps
    /// the fixture's digest only (<see cref="OpenSolve.PracticeFixture"/>).</summary>
    public string? Fixture => Open.Practice ? practised : null;
    /// <summary>A row's name on the screen.</summary>
    public Func<string, string> Label { get; set; } = row => row;
    /// <summary>The window's texts, or null while no part of it holds documents.</summary>
    public Func<ISolveTexts?> Texts { get; set; } = () => null;
    /// <summary>What else a switch would lose, as a close names it (<see cref="AtStake"/>). A yes is for these very things
    /// (<see cref="Loss.Of"/>).</summary>
    public Func<IReadOnlyList<Loss>> Drops { get; set; } = () => Array.Empty<Loss>();
    /// <summary>The folder of a solve in the list of the user's solves, by its name there, or null where the list has none. Null: the
    /// window has no list, and session.resume needs a folder.</summary>
    public Func<string, string?>? Listed { get; set; }
    /// <summary>What stays of a damaged solve in that list, by its name there, or null where the list knows of no damage.</summary>
    public Func<string, WholeSteps?>? Damaged { get; set; }
    /// <summary>The whole change of the window to <see cref="Open"/>, made before anything else is done for that solve: another
    /// opening, no solve, or a reset in the open one.</summary>
    public Action Changed { get; set; } = () => { };
    /// <summary>The mode changed within the open solve: (old mode, new mode), told once per adoption, for a crossing as for an undo or redo of one.</summary>
    public event Action<string?, string?>? ModeChanged;

    /// <summary>Whether these rules still hold the host that they started with, and it is the one that the window holds.
    /// </summary>
    public bool StartedWith(object? library, IntPtr handle) => host?.Is(library, handle) == true;

    /// <summary>The host is about to end. No call reaches it from now on, and nothing of its solve is kept: every row but the
    /// window's own exit says that no session is open.</summary>
    public void LetGo()
    {
        host = null;
        Open = OpenSolve.None;
        ModeChanged = null;
        (practised, copy, Named, Unread, Mix, unmixed, plain, looks, last) = (null, null, null, null, null, null, false, null, null);
        Opens(null);
        Decline();
    }

    // The one place where the open solve changes. Anew: the host went on from the state that the window shows, in this
    // opening or another. A standing question is about the solve that was open, or was asked without one.
    private void Adopt(OpenSolve now, bool anew = false, string? unread = null)
    {
        (SolveOpening before, string? wasMode) = (Open.Opening, Open.Puzzle);
        (Open, Unread) = (now, unread);
        if (now.Opening == before && !anew)
        {
            if (now.Puzzle != wasMode) ModeChanged?.Invoke(wasMode, now.Puzzle);
            return;
        }
        (Mix, unmixed, ByHost, Unasked, looks) = (null, null, !anew, !anew || now.Opening == before, Open.IsOpen && !Measured && !InCopy ? 0 : null);
        Decline();
        Changed();
    }

    private (bool Taken, string Answer, string Why) Ask(string request) => host?.Lifecycle(request) ?? (false, "", SessionRows.NoSession);

    public static bool Crosses(string row) => row is Undo or Roll;

    /// <summary>The one question of an undo that would leave the solve, for the key, the button, the finder and the time line alike: the host's
    /// own sentence, what would be lost, and the two answers. <paramref name="why"/>: the host's refusal. <paramref name="row"/> and <paramref
    /// name="args"/>: the row that it refused, or null of a key, which names none. Null where the refusal is no such question, or the
    /// open solve is another one since: the refusal is then all that there is to say.</summary>
    public SolveCall? Leaves(string why, string? row = null, string? args = null)
    {
        if (!why.StartsWith(ServiceAnswers.Confirm, StringComparison.Ordinal) || row != null && !Crosses(row)) return null;
        (bool taken, string answer, _) = Ask("{}");
        if (!taken) return null;
        using JsonDocument document = JsonDocument.Parse(answer);
        string? folder = OpenSolve.Text(document.RootElement, "undo_leaves_to"), hint = null;
        if (row is null or Undo)
        {
            // The step that the key was for is the newest one still, or there is nothing to ask any more.
            if (folder == null || !document.RootElement.TryGetProperty("mechanical", out JsonElement moves) || !moves.TryGetProperty("undo", out JsonElement undo) || undo.ValueKind != JsonValueKind.Object) return null;
            hint = undo.GetRawText();
        }
        else if (args != null)
        {
            using JsonDocument given = JsonDocument.Parse(args);
            if (given.RootElement.TryGetProperty("hint", out JsonElement named)) hint = named.GetRawText();
        }
        if (hint == null) return null;
        crosses = (row ?? Undo, hint, Plain(why), folder);
        return Leaving(crosses.Row, folder, Array.Empty<Loss>()) ?? Asking(crosses.Row, folder, Array.Empty<HeldDocument>());
    }
    private (string Row, string Hint, string Words, string? Folder) crosses;

    public static bool Handles(string command) => command is New or Resume or Reset or Practice or Exit;

    /// <summary>What the window's start does with the folder that its environment names, if it names one. A measured run and a
    /// window on sample data (<paramref name="measured"/>, by a switch of their own) run the session in that folder by
    /// themselves and cannot switch. Any other window resumes the solve in it (<see cref="Start"/>), or opens none: the solver
    /// makes one or resumes one there.</summary>
    public void Begins(bool measured, string? folder)
    {
        if (measured) Runs = menu != null ? folder : null;
        else Named = folder;
        plain = !measured && folder == null && menu != null && !CopyWindow;
    }

    /// <summary>What a level says whose own start this build has not.</summary>
    public const string NoStart = ": its start is not in this build yet; practise on a copy of your solve with \"Open full-model practice copy\"";

    /// <summary>The fixture file that a practice copy of a level of Learn is made from, or why there is none, which names it.
    /// It stands in the ladder's folder as practice/ID/fixture.json with its session/ beside it, the form that the host reads
    /// (renderer/bridge/host/src/fixture.rs).</summary>
    public static (string? Path, string? Missing) LevelFixture(string? learn, LearnLevel level)
    {
        if (level.Fixture is not { } name) return (null, level.Id + ": " + NeedsFixture);
        string file = Path.Combine(learn ?? "", "practice", name, "fixture.json");
        return learn != null && File.Exists(file) ? (file, null) : (null, level.Id + NoStart);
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
        if (Mix is { Live: true } && command != Exit) return SessionServices.BusyWords;
        // A text of this solve that a long act keeps back goes to the session before anything leaves the solve.
        if (command != Exit && Texts()?.Waits is { } waits) return waits;
        string? given = Given(argument);
        if (given == ConfirmArgument) return Question is { Asks: SolveAsks.Row } asked && asked.Row == command ? null : SessionGate.NotConfirmed;
        return command switch
        {
            Exit => null,
            _ when host == null => SessionRows.NoSession,
            New or Resume or Practice when CopyWindow => CopysWindow,
            New or Resume when Starts => resumes == null ? OpensLast : OpensOne,
            Practice when OwnCopy(given) && !Open.Practice && Beside is { Stands: true } => null,
            Reset or Practice when resumes != null => OpensOne,
            Practice when Measured || !Open.IsOpen => Unread ?? NeedsSolve,
            Reset when !Open.IsOpen => Measured ? NoSolve : Unread ?? SessionRows.NoSession,
            New or Resume when Measured => MeasuredRun,
            New or Resume when Open.Practice => InPractice,
            New when given != null && PuzzleOf(given) == null => Puzzles,
            Resume when given == null => Listed == null ? NeedsFolder : null,
            Practice when Open.Copy && !Open.Practice => InACopy,
            Practice when OwnCopy(given) && !Open.Practice => Beside == null ? NoWindow : Open.Puzzle is Jumbling or SolveCrossing.JumbleOn ? NeedsJumbleOff : null,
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
        // A copy's window never opens a solve: it reads what is in the folder before it opens it.
        if (CopyWindow && NoCopyIn(folder) is { } why) return new SolveCall(SolveEnd.Refused, why);
        return Send(Resume, folder, start: true);
    }

    /// <summary>One step of the window, once a frame was drawn. A plain start asks the host once for the solve that stood open last. That
    /// solve, or the one that the solver opens (<see cref="Run"/>), is taken over when it stands. What there is to show then: the
    /// solve, the question about what the open one would lose, or why it did not open, at the start with the list. Null at every
    /// other step, and for a user without a solve. Nothing waits here, and nothing is tried again.</summary>
    public SolveCall? Step()
    {
        if (!Starts || host == null) return null;
        string? answer, why;
        if (Opening is not { } opening)
        {
            plain = false;
            (ulong job, answer, why) = host.Begin(Request(Resume, null));
            if (answer == null) return new SolveCall(SolveEnd.Listed, NotOpened + Plain(why ?? SessionRows.NoSession));
            using JsonDocument document = JsonDocument.Parse(answer);
            last = OpenSolve.Text(document.RootElement, "last");
            Opens(last is { } name ? (job, SolveFolders.Short(name)) : null);
            return null;
        }
        if (++steps % Every != 0) return null;
        course = host.At(opening.Job);
        if (resumes is { } solver)
        {
            if (!solver.Asked) return course is { Stands: false } ? null : Takes(solver.Given, solver.Agreed, solver.Of, solver.Yes);
            // They left the question: the open solve stays.
            if (Question == null) Stops();
            return null;
        }
        (answer, why) = host.Take(opening.Job);
        if (answer == null && why == null) return null;
        Opens(null);
        if (answer != null) return Switches(answer);
        // The list says why, where it is no damage or nothing of the solve is whole.
        return Hurt(last!, LastFolder, why!, Array.Empty<Loss>(), null, null) is { End: SolveEnd.Asked } asks ? asks with { Words = LastDamaged } : new SolveCall(SolveEnd.Listed, NotOpened + Plain(why!));
    }

    // The folder of the solve that a plain start opens: it stands among the solver's own.
    private string? LastFolder() => Ask("{}") is (true, var answer, _) && OpenSolve.Read(answer).Root is { } root
        ? root.TrimEnd('/', '\\') + (root.Contains('\\') ? '\\' : '/') + last : null;

    private void Opens((ulong Job, string Name)? opening, string? given = null, IReadOnlyList<Loss>? agreed = null, Rescue? of = null, Yes? yes = null) =>
        (Opening, resumes, course, steps) = (opening, given == null ? null : (given, agreed!, false, of, yes), null, Every - 1);

    /// <summary>The solver stops what is being opened now, whichever that is by then, or nothing. <see cref="Step"/> says what came of
    /// it.</summary>
    public void StopOpening()
    {
        if (Opening is not { } now) return;
        host?.Drop(now.Job);
        Follow();
    }

    private void Stops()
    {
        if (Opening is { } opening) host?.Drop(opening.Job);
        Opens(null);
        Follow();
    }

    // Takes over the solve that the solver opened. The open one has a say as it is now: while they are asked about it, the other waits.
    // The texts that they agreed to lose go along with the switch, in the host's own hand.
    private SolveCall? Takes(string given, IReadOnlyList<Loss> agreed, Rescue? of, Yes? yes)
    {
        SolveCall? call = course == null ? null : Leaving(Resume, given, agreed, yes);
        // A text that a long act keeps back is asked about, or in the session, once that has ended. The other solve waits so long.
        if (call is { End: SolveEnd.Refused } && Texts()?.Waits != null) return null;
        if (call == null)
        {
            (string? answer, string? why) = host!.Take(Opening!.Value.Job, yes?.Gives);
            if (answer == null && why == null) return null;
            if (answer != null) { Opens(null); return Switches(answer, of); }
            call = Fails(Resume, given, Open.Opening, why!, agreed, of, yes);
        }
        // A question about a rescue is asked where the job ended with its refusal: no solve waits behind it, or it is dropped.
        if (call.End == SolveEnd.Asked && Question?.Rescue != null)
        {
            if (course != null) host!.Drop(Opening!.Value.Job);
            Opens(null);
        }
        else if (call.End == SolveEnd.Asked) resumes = resumes!.Value with { Asked = true };
        else Stops();
        return call;
    }

    // Takes the way of a damaged solve: what would be lost of the open one is asked first, as for every way out, and then the rescue
    // itself. The texts stay until the new solve stands, so leaving either loses nothing.
    private SolveCall Rescuing(Rescue of)
    {
        SolveCall? leaving = Leaving(Resume, of.Given, of.Drops, of.Yes);
        if (leaving is { End: SolveEnd.Asked }) Question = Question! with { Rescue = of };
        return leaving ?? Offers(of);
    }

    // The question of the rescue, with the host's own sentence.
    private SolveCall Offers(Rescue of)
    {
        questioned = of.Given;
        Question = new SolveQuestion(SolveAsks.Row, Resume, DamagedTitle, new[] { SolveFolders.Short(SolveFolders.NameOf(of.Given)), of.Whole.Says }, new[] { RescueWord, CancelWord }) { Rescue = of };
        return new SolveCall(SolveEnd.Asked);
    }

    // The solver's yes to just this number of whole steps. The host makes the new solve beside the frame, and refuses where the number
    // is another one by now.
    private SolveCall Rescued(Rescue of)
    {
        SolveOpening open = Open.Opening;
        Decline();
        if (Leaving(Resume, of.Given, of.Drops, of.Yes) is { } stops)
        {
            if (stops.End == SolveEnd.Asked) Question = Question! with { Rescue = of };
            return stops;
        }
        if (Follow() == null && Open.Opening != open) return new SolveCall(SolveEnd.Refused, SessionRows.OtherSession);
        if (host == null) return new SolveCall(SolveEnd.Refused, SessionRows.NoSession);
        (ulong job, string? answer, string? why) = host.Begin(Request(of));
        if (job != 0) { Opens((job, SolveFolders.Short(SolveFolders.NameOf(of.Given))), of.Given, of.Drops, of, of.Yes); return new SolveCall(SolveEnd.Opens); }
        if (why == null)
        {
            (bool taken, answer, why) = Ask(Request(of, of.Yes));
            if (taken) return Switches(answer, of);
        }
        return Fails(Resume, of.Given, open, why, of.Drops, of, of.Yes);
    }

    // The question of a damaged solve, where that is why it did not open or why the rescue was refused, or null. The list may not have
    // known: it reads no journal beyond a size, and a damage may be newer than it. The opening or the rescue has
    // read the journal by now, and the host tells from that reading what stays.
    private SolveCall? Hurt(string given, Func<string?> folder, string why, IReadOnlyList<Loss> agreed, Rescue? of, Yes? yes)
    {
        // A copy's window opens its copy and nothing else.
        if (CopyWindow || !(of == null ? why.Contains(Damage, StringComparison.Ordinal) : why.StartsWith(ServiceAnswers.Confirm, StringComparison.Ordinal))) return null;
        return folder() is not { } from || Look(from) is not { } whole || whole == of?.Whole ? null : Rescuing(new Rescue(given, from, whole) { Drops = agreed, Yes = yes });
    }

    // What stays of the damaged solve in this folder now, or null: for one that is whole, that a newer version wrote or that does not read.
    private WholeSteps? Look(string folder)
    {
        (bool taken, string answer, _) = Ask(Json(json => { json.WriteString("inspect", folder); json.WriteBoolean("whole", true); }));
        if (!taken) return null;
        using JsonDocument document = JsonDocument.Parse(answer);
        return document.RootElement.TryGetProperty("whole", out JsonElement whole) ? WholeSteps.Read(whole) : null;
    }

    private string Request(Rescue of, Yes? yes = null) => Json(json =>
    {
        json.WriteString("row", RescueRow);
        json.WriteStartObject("args");
        json.WriteString("from", of.From); json.WriteNumber("steps", of.Whole.Steps);
        if (menu != null) json.WriteString("menu", menu);
        json.WriteBoolean("confirm", true);
        json.WriteEndObject();
        GivesUp(json, yes);
    });

    private SolveCall Switches(string answer, Rescue? of = null)
    {
        string? notice = of == null ? Notice(answer) : Saved(answer, of);
        Adopt(OpenSolve.Read(answer), true);
        return new SolveCall(SolveEnd.Switched, notice);
    }

    /// <summary>What m6h_jobs says of the opening <paramref name="job"/>, for <see cref="ISolveHost.At"/>.</summary>
    public static (bool Stands, ulong Done, ulong Total)? ReadCourse(string answer, ulong job)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        foreach (JsonElement one in document.RootElement.GetProperty("jobs").EnumerateArray())
        {
            if (OpenSolve.Text(one, "owner") != "opening" || one.GetProperty("job").GetUInt64() != job) continue;
            JsonElement at = one.GetProperty("progress");
            bool told = at.ValueKind == JsonValueKind.Object;
            return (OpenSolve.Text(one, "state") != "running", told ? at.GetProperty("done").GetUInt64() : 0, told ? at.GetProperty("total").GetUInt64() : 0);
        }
        return null;
    }

    // Why there is no practice copy in this folder, or null. The first row of a copy's journal made it.
    private string? NoCopyIn(string folder)
    {
        (bool taken, string answer, string why) = Ask(Json(json => json.WriteString("inspect", folder)));
        if (!taken) return Plain(why);
        using JsonDocument document = JsonDocument.Parse(answer);
        return document.RootElement.TryGetProperty("records", out JsonElement records) && records.GetArrayLength() > 0 && OpenSolve.Text(records[0], "row") == Practice ? null : NoCopy;
    }

    /// <summary>
    /// Runs a row. session.resume begins to open its solve (<see cref="Step"/>), or shows the list of solves where it names none, and
    /// app.exit asks the window for its close, at the solver's own key or click. A new solve and a reset ask first, and only the press of the question's own button
    /// sends one, with the confirmation the host asks for: no other call can confirm. Where the open solve has unsaved texts, that
    /// one question names them too, also for session.resume and a practice fixture, which ask nothing else; and so it does where something else would be lost (<see cref="Drops"/>). Only a new solve whose puzzle was not named with the row asks for that
    /// first (<see cref="Choose"/>), and where there are texts about all that is lost after it. A practice copy without a fixture leaves nothing, so nothing is
    /// asked: the copy opens in <see cref="Beside"/>, and while it is there the row brings it forward.
    /// </summary>
    public SolveCall Run(string command, string? argument, UserEvent? asked)
    {
        if (Reason(command, argument) is { } why) return new SolveCall(SolveEnd.Refused, why);
        string? given = Given(argument);
        if (given == ConfirmArgument) return asked is { Kind: "click", Input: QuestionInput } ? Confirmed(command, asked) : new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed);
        if (command == Practice && OwnCopy(given) && !Open.Practice)
            return asked == null ? new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly)
                : Beside!.Stands ? new SolveCall(SolveEnd.Beside, Beside.Forward())
                : Copied(given);
        // The list says that it is damaged. How much of it is whole is read now, and a solve that has no such number any more opens as
        // any other, which says what it is.
        if (command == Resume && asked != null && given != null && Damaged?.Invoke(given) != null && (Listed?.Invoke(given) ?? given) is var from && Look(from) is { } whole)
            return Rescuing(new Rescue(given, from, whole));
        if (command is Resume or Exit)
            return asked == null ? new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly) : command == Exit ? new SolveCall(SolveEnd.Leaves) : given == null ? new SolveCall(SolveEnd.Listed) : Send(command, given);
        SolveCall? leaving = Leaving(command, given, Array.Empty<Loss>());
        if (command == Practice)
            return leaving ?? (asked == null ? new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly) : Send(command, given));
        if (leaving != null && (command != New || given != null || leaving.End != SolveEnd.Asked)) return leaving;
        return Asking(command, given, Array.Empty<HeldDocument>(), later: leaving != null && Question!.Texts.Count > 0);
    }

    // Whether session.practice is about a copy of the open solve, and not of a fixture: a new one with everything or without some kinds
    // (TakeAlong), or the last one again.
    private static bool OwnCopy(string? given) => given is null or AgainArgument || TakeAlong.Left(given) != null;

    // The last copy opens again, or the host makes a new one while the solve goes on.
    private SolveCall Copied(string? given)
    {
        bool again = given == AgainArgument;
        SolveOpening of = Open.Opening;
        if (Follow() == null && Open.Opening != of) return new SolveCall(SolveEnd.Refused, SessionRows.OtherSession);
        string? folder = again ? Beside!.Newest(Open.Folder!) : PracticeWindow.Next(Open.Folder!);
        string? why = folder == null ? PracticeWindow.Gone : Beside!.Begin(folder, again ? null : Request(Practice, given, folder));
        return why == null ? new SolveCall(SolveEnd.Beside) : new SolveCall(SolveEnd.Refused, Plain(why));
    }

    // later: another question follows, which names what would be lost.
    private SolveCall Asking(string command, string? given, IReadOnlyList<HeldDocument> texts, bool later = false)
    {
        questioned = command == New ? PuzzleOf(given) ?? Standard : given;
        IReadOnlyList<Loss> drops = later || command == Reset ? Array.Empty<Loss>() : Drops().ToArray();
        Question = new SolveQuestion(SolveAsks.Row, command, Crosses(command) ? LeaveTitle : Label(command), Tells(command, given, drops), new[] { Crosses(command) ? LeaveWord : ConfirmWord, CancelWord }) { Texts = texts, Drops = drops, Puzzle = command == New && texts.Count == 0 ? questioned : null };
        return new SolveCall(SolveEnd.Asked);
    }

    // The solver's yes to the standing question. It gives up exactly the texts that the question named, each as they saw it, and it is
    // for the solve that was open then. The host leaves no session that has an unsaved text, but for these: the request says them
    // (Yes).
    private SolveCall Confirmed(string command, UserEvent asked)
    {
        (MixWish? mix, string? puzzle) = (Question!.Mix, questioned);
        SolveCall call = Carried(command);
        if (mix == null) return call;
        // Asked about texts or once more, the solver still wants the solve mixed. Only the solve that this very press made is.
        if (call.End == SolveEnd.Asked) Question = Question! with { Mix = mix, Lines = Tells(command, questioned, Question.Drops, mix) };
        else if (call.End == SolveEnd.Switched && Mixer is { } window) (Mix, looks) = (new SolveMix(window, Mixers[puzzle!], mix, asked), null);
        return call;
    }

    private SolveCall Carried(string command)
    {
        (string? given, IReadOnlyList<Loss> drops, Yes? yes) = (questioned, Question!.Drops, Question.Texts.Count == 0 ? null : new Yes(Question.Texts));
        // The yes to what would be lost leads to the question of the rescue, and only the yes to that gives anything up. What stays of
        // the solve is read again before that question says it.
        if (Question.Rescue is { } rescue)
        {
            if (!Question.Loses) return Rescued(rescue);
            if (Look(rescue.From) is { } whole) return Offers(rescue with { Yes = yes, Drops = drops, Whole = whole });
        }
        Decline();
        return Send(command, given, drops, yes: yes);
    }

    // What the question of a row says that the row does.
    private IReadOnlyList<string> Tells(string command, string? given, IReadOnlyList<Loss> drops, MixWish? mix = null) => (command switch
    {
        New => new[] { PuzzleOf(given) == Jumbling ? "Puzzle: Jumbling" : "Puzzle: Standard", mix == null ? "" : "Mixed: " + (WayOf(PuzzleOf(given) ?? Standard) ?? MixWay.Standard).Words(mix.Turns ?? MixWish.Usual, mix.Seed),
            Open.IsOpen ? "The open solve stays as it is. " + Reopens : "" }.Where(line => line.Length > 0).ToArray(),
        Practice => new[] { Open.Practice ? "Leave the practice copy and return to the solve." : given! },
        Resume => new[] { given! },
        Undo or Roll => new[] { crosses.Words },
        _ => Array.Empty<string>(),
    }).Concat(Loss.Lines(drops)).ToArray();

    // What stops a switch before the host is asked for it, or null. It waits while the session does not have what was typed last, and
    // then the solver is asked about the unsaved texts of the solve that is left, and about what else would be lost, unless they agreed
    // to lose just that. A reset leaves no session.
    private SolveCall? Leaving(string command, string? given, IReadOnlyList<Loss> agreed, Yes? yes = null)
    {
        if (command == Reset) return null;
        SolveOpening of = Open.Opening;
        var read = Texts()?.Read();
        if (read != null && Open.Opening != of) return new SolveCall(SolveEnd.Refused, SessionRows.OtherSession);
        if ((read?.Refused ?? Texts()?.Waits) is { } held) return new SolveCall(SolveEnd.Refused, held);
        IReadOnlyList<HeldDocument> unsaved = read?.Unsaved ?? Array.Empty<HeldDocument>();
        bool other = unsaved.Any(text => yes?.Texts.Contains(text) != true);
        if (!other && AtStake.Covers(agreed, Drops())) return null;
        // A text that is another one than they agreed to lose is asked about as it is now, and they are told why.
        bool changed = yes != null && unsaved.Any(text => !yes.Texts.Contains(text) && yes.Texts.Any(was => was.Id == text.Id));
        SolveCall asks = Asking(command, given, unsaved);
        return changed ? asks with { Words = Plain(SolveTexts.Stale) } : asks;
    }

    // The session has other texts than the solver was asked about. They are asked about what it has now, and are told why.
    private SolveCall Anew(string command, string? given, string why, IReadOnlyList<Loss> agreed, Yes? yes) =>
        Leaving(command, given, agreed, yes) switch { null => new SolveCall(SolveEnd.Refused, Plain(why)), { End: SolveEnd.Asked } again => again with { Words = Plain(why) }, var stops => stops };

    /// <summary>The solver chose the puzzle of the new solve that <paramref name="of"/> asks about, and with <paramref name="mix"/>
    /// that it starts mixed. Nothing is sent: it goes into that question, which stands in its place from then on. Null where
    /// <paramref name="of"/> does not stand any more. A puzzle that cannot be mixed starts solved (<see cref="NoMix"/>).</summary>
    public SolveQuestion? Choose(SolveQuestion of, string puzzle, MixWish? mix = null)
    {
        if (!ReferenceEquals(Question, of) || of.Puzzle == null || PuzzleOf(puzzle) is not { } chosen) return null;
        questioned = chosen;
        MixWish? starts = NoMix(chosen) == null ? mix : null;
        return Question = of with { Puzzle = chosen, Mix = starts, Lines = Tells(New, chosen, of.Drops, starts) };
    }

    /// <summary>How a new solve of this puzzle starts mixed, or null.</summary>
    public static MixWay? WayOf(string? puzzle) => puzzle != null && Mixers.TryGetValue(puzzle, out MixWay? way) ? way : null;

    /// <summary>Why a new solve of this puzzle cannot start mixed, or null.</summary>
    public static string? NoMix(string? puzzle) => WayOf(puzzle) != null ? null : RowWords.NotBuilt;

    /// <summary>What the window asks about <see cref="Mix"/> now: its stop while it runs, and the one thing that is left to do where it
    /// ended before it was whole. Null for a solve that is mixed whole, and without a mix. It says of the solve only what is so.
    /// </summary>
    public SolveQuestion? Mixing
    {
        get
        {
            if (Mix is not { } mix || mix is { At: MixAt.Mixed, Left: null }) return null;
            string? why = mix.Why is { } said ? Plain(said) : null, still = mix.UsesDraft ? "The scramble still stands in the steps" : "The staged scramble could not be cleared",
                left = mix.Left is not { } kept ? mix.Staged ? "A scramble is staged." : null : kept.Length == 0 ? still + "." : still + ": " + Plain(kept);
            var (title, lines, answers) = mix.At switch
            {
                MixAt.Mixed => ("The solve is mixed", new[] { left }, new[] { ClearWord, CloseWord }),
                MixAt.Unknown => ("It is not known whether the solve is mixed", new[] { why }, new[] { CloseWord }),
                MixAt.Failed or MixAt.Stopped => ("The solve is there and still solved", new[] { why, left }, new[] { MixWord, CloseWord }),
                _ => ("Mixing", new[] { mix.Words, mix.Status, mix.Held }, new[] { StopWord }),
            };
            // The host only reads this solve until it is opened again, which its own window cannot do. The next start opens it.
            // Enter on the question as it opens closes no window: the first answer is never Exit.
            if (!mix.Live && mix.Shut) (lines, answers) = (lines.Append(Reopens).ToArray(), answers.Length == 1 ? new[] { CloseWord, Label(Exit) } : new[] { answers[0], Label(Exit), CloseWord });
            return new SolveQuestion(SolveAsks.Mix, New, title, lines.OfType<string>().ToArray(), answers) { Stays = mix.Live ? StopWord : CloseWord };
        }
    }

    // How the open solve is opened again.
    private string Reopens => $"{Label(Resume)} opens it again from {Open.Folder}.";

    /// <summary>One frame of the window. A solve whose mix another window left in the middle is asked about once after each opening
    /// (<see cref="SolveMix.Found"/>), but not in a measured run or a practice copy.</summary>
    public void StepMix()
    {
        if (Mix == null && looks is { } due && Mixer is { } window && window.Now >= due)
        {
            looks = window.Now + SolveMix.Patience;
            // While the host takes no step for now, it is looked at again.
            if (window.Head() is { } head && !SolveMix.Paused(head))
            {
                // A staged scramble stands on the desk; a mixed solve, and what an earlier build staged, with the moves.
                SolveTold<SolveHistoryPage>? desk = window.Desk();
                if (desk == null || !SolveMix.Paused(desk)) (looks, Mix) = (null, SolveMix.Found(window, head) ?? (desk == null ? null : SolveMix.Found(window, desk)));
            }
        }
        Mix?.Step();
    }

    /// <summary>The solver has the answer about the mix, and nothing of it is asked any more.</summary>
    public void Unmix() => (unmixed, Mix) = (Mix ?? unmixed, null);

    /// <summary>Whether a receipt is of a command that the mix sent (<see cref="SolveMix.Sent"/>), and of no act of the solver's.</summary>
    public bool Mixed(CommandReceipt receipt) => Mix?.Sent(receipt) == true || unmixed?.Sent(receipt) == true;

    /// <summary>The solver left the question: nothing is sent.</summary>
    public void Decline() => (Question, questioned) = (null, null);

    /// <summary>Reads which solve the host has open. Why it could not be read, or null: the window then stays with the one that
    /// it knows.</summary>
    public string? Follow()
    {
        Decline();
        return Read();
    }

    // The same, for a try that finds nothing new and leaves a standing question alone.
    private string? Read()
    {
        (bool taken, string answer, string why) = Ask("{}");
        if (!taken) return why;
        Adopt(OpenSolve.Read(answer));
        return null;
    }

    /// <summary>The one switch point. The host may leave the open solve by itself: an undo of session.new, which a key asks for,
    /// goes back to the solve before it. This compares <see cref="Open"/> with what the host has installed, by an answer of
    /// m6h_receipts, and makes the whole change where they differ (<see cref="Changed"/>). Whether it made one. A solve that
    /// cannot be read then leaves the window without one, and <paramref name="why"/> says it (<see cref="Unread"/>). It is asked
    /// for again from then on, whatever <paramref name="receipts"/> are, once in each frame until it is read. A measured run
    /// cannot switch.</summary>
    public bool Follows(string? receipts, out string? why)
    {
        why = null;
        if (Unread != null)
        {
            if (tried == Frame()) return false;
        }
        else if (Measured || !Open.IsOpen || receipts == null || SolveOpening.Newest(receipts) is not var (installed, mode)) return false;
        else if (installed == Open.Opening)
        {
            if (mode != null && mode != Open.Puzzle)
            {
                string? was = Open.Puzzle;
                Open = Open with { Puzzle = mode };
                ModeChanged?.Invoke(was, mode);
            }
            return false;
        }
        (SolveOpening before, tried) = (Open.Opening, Frame());
        if (Read() is { } unread) Adopt(OpenSolve.None, unread: why = SessionRows.NoSession + ": " + Plain(unread));
        return Open.Opening != before;
    }

    /// <summary>A measured run has nobody who answers, so it goes past the question that a close asks a solver. What the run's log
    /// says of it then, or null in a solver's window, where the question stands. Unsaved text among
    /// <paramref name="parting"/> is in the exit code too.</summary>
    public string? Passes(Parting parting)
    {
        if (!Measured) return null;
        if (parting.Losses.Any(loss => loss is { Text: true, Saved: false })) _exitCode = UnsavedExit;
        return string.Join("; ", parting.Words.Concat(parting.Losses.Select(loss => loss.Words)));
    }

    /// <summary>The host did not close the session, for <paramref name="error"/>, and kept it where <paramref name="stays"/> says so.
    /// Whether a measured run leaves unsaved text with that, which its exit code then says.</summary>
    public bool Abandons(bool stays, string error)
    {
        if (!Measured || !stays || !error.StartsWith(ServiceAnswers.Confirm, StringComparison.Ordinal)) return false;
        _exitCode = UnsavedExit;
        return true;
    }

    /// <summary>How the close ended, as what the solver must be told, or null when the solve closed whole.
    /// <paramref name="answered"/>: the host gave the record <paramref name="check"/>; else <paramref name="error"/> is its
    /// reason, and <paramref name="stays"/> says that the host kept the session open, over unsaved text for one. It takes the
    /// place of a row's question that still stands. A measured run is told nothing: it ends
    /// (<see cref="Abandons"/>).</summary>
    public SolveQuestion? Closed(bool answered, bool stays, string error, string check)
    {
        Decline();
        if (Measured) Abandons(stays, error);
        if (Measured || !stays && !Open.IsOpen) return null;
        string reason = error;
        if (answered)
        {
            using JsonDocument record = JsonDocument.Parse(check);
            // The window goes, so there is nothing to change it for.
            if (record.RootElement.TryGetProperty("whole", out JsonElement whole) && whole.ValueKind == JsonValueKind.True) { Open = OpenSolve.None; return null; }
            reason = OpenSolve.Text(record.RootElement, "reason") ?? "";
        }
        bool unknown = !answered && (!stays || error.Contains(UnknownOutcome, StringComparison.Ordinal));
        string what = InCopy ? "practice copy" : "solve";
        string title = unknown ? $"It is not known whether the {what} closed whole" : answered ? $"The {what} did not close whole" : $"The {what} did not close";
        string where = Recovery is { } made ? "Recovery copy: " + made : Open.IsOpen ? (InCopy ? "Copy folder: " : "Solve folder: ") + Open.Folder : "";
        if (!stays) Adopt(OpenSolve.None);
        return new SolveQuestion(SolveAsks.Ended, Exit, title, new[] { reason.Length == 0 ? "" : Plain(reason), where }.Where(line => line.Length > 0).ToArray(),
            stays ? new[] { CloseWord, CancelWord } : new[] { CloseWord });
    }

    // Sends one row, unless something that it would leave stops it. Named: what the solver said yes to losing with it.
    private SolveCall Send(string command, string? given, IReadOnlyList<Loss>? named = null, bool start = false, Yes? yes = null)
    {
        (SolveOpening of, IReadOnlyList<Loss> agreed) = (Open.Opening, named ?? Array.Empty<Loss>());
        if (Leaving(command, given, agreed, yes) is { } stops) return stops;
        // The host ends the keys on their way before it takes a row, and one of them may leave the solve that the row was asked
        // for in. A solve that cannot be read now is the row's to judge.
        if (Follow() == null && Open.Opening != of) return new SolveCall(SolveEnd.Refused, SessionRows.OtherSession);
        // A journal can take long to read, so the host does it beside the frame. The solve that the window starts with is read at once.
        if (command == Resume && !start && host is { } window)
        {
            if (resumes is { } now)
            {
                resumes = (given!, agreed, false, now.Of, yes);
                return Takes(given!, agreed, now.Of, yes) ?? new SolveCall(SolveEnd.Opens);
            }
            (ulong job, _, string? cannot) = window.Begin(Request(command, given));
            if (job != 0) { Opens((job, SolveFolders.Short(SolveFolders.NameOf(given!))), given, agreed, yes: yes); return new SolveCall(SolveEnd.Opens); }
            if (cannot != null) return Fails(command, given, of, cannot, agreed, yes: yes);
        }
        // So is the earlier solve, which an undo over the start of this one goes back to.
        if (Crosses(command) && host is { } beside)
        {
            (ulong job, _, string? cannot) = beside.Begin(Request(command, given, yes: yes));
            if (job != 0) { Opens((job, given == null ? "the earlier solve" : SolveFolders.Short(SolveFolders.NameOf(given))), given ?? "", agreed, yes: yes); return new SolveCall(SolveEnd.Opens); }
            if (cannot != null) return Fails(command, given, of, cannot, agreed, yes: yes);
        }
        (bool taken, string answer, string why) = Ask(Request(command, given, yes: yes));
        if (!taken) return Fails(command, given, of, why, agreed, yes: yes);
        if (command == Practice) practised = given;
        return Switches(answer);
    }

    private SolveCall Fails(string command, string? given, SolveOpening of, string why, IReadOnlyList<Loss> agreed, Rescue? rescue = null, Yes? yes = null)
    {
        // A refusal names the recovery copy that was made before it failed.
        if (why.LastIndexOf(CopyWords, StringComparison.Ordinal) is >= 0 and int named) copy = why.Substring(named + CopyWords.Length);
        Follow();
        if (command == Resume && given != null && Open.Opening == of && Hurt(given, () => rescue?.From ?? Listed?.Invoke(given) ?? given, why, agreed, rescue, yes) is { } hurt) return hurt;
        // The host counts the unsaved texts for itself (lifecycle.rs, nothing_unsaved), and may have one that nobody was asked about.
        // A second refusal of the way back is shown and not asked again.
        return Open.Opening == of && !Crosses(command) && why.StartsWith(ServiceAnswers.Confirm, StringComparison.Ordinal) ? Anew(command, given, why, agreed, yes) : new SolveCall(SolveEnd.Refused, Plain(why));
    }

    // What is said once the whole steps of a damaged solve stand in a new one: its name, and what the host's sentence has more than the
    // question had.
    private static string Saved(string answer, Rescue of)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        string made = SolveFolders.Short(SolveFolders.NameOf(OpenSolve.Text(document.RootElement, "folder") ?? "")), words = $"Saved as {made}; {StaysDamaged}.";
        string says = document.RootElement.TryGetProperty("rescued", out JsonElement rescued) ? OpenSolve.Text(rescued, "says") ?? "" : "";
        string more = says.StartsWith(of.Whole.Says, StringComparison.Ordinal) ? says[of.Whole.Says.Length..].Trim() : says;
        return more.Length == 0 ? words : words + " " + more;
    }

    // The host gives the notice of a cut last step once, with the opening that cut it.
    private string? Notice(string answer)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        string? folder = OpenSolve.Text(document.RootElement, "recovery_folder");
        copy = folder ?? copy;
        return OpenSolve.Text(document.RootElement, "notice") is not { } notice ? null : folder == null ? notice : notice + ". Recovery copy: " + folder;
    }

    private string Request(string command, string? given, string? beside = null, Yes? yes = null) => Json(json =>
    {
        json.WriteString("row", command);
        json.WriteStartObject("args");
        switch (command)
        {
            case Undo or Roll: json.WritePropertyName("hint"); json.WriteRawValue(crosses.Hint); break;
            case New: json.WriteString("puzzle", PuzzleOf(given) ?? Standard); break;
            // Only a plain start names no folder. The question and the Console know a solve of the list by its name alone.
            case Resume when given == null: json.WriteBoolean("last", true); break;
            case Resume: json.WriteString("session", Listed?.Invoke(given!) ?? given); break;
            case Reset: json.WriteString("session", Open.Session); break;
            case Practice when beside != null: json.WriteString("session", beside); json.WriteBoolean("open", false); TakeAlong.Write(json, TakeAlong.Left(given)); break;
            case Practice when Open.Practice: json.WriteString("session", Open.PracticeOf); json.WriteString("fixture", Open.PracticeFixture); break;
            case Practice: json.WriteString("session", PracticeFolder(Open.Folder!)); json.WriteString("fixture", given); break;
        }
        if (menu != null && command != Reset && !Crosses(command)) json.WriteString("menu", menu);
        if (command != Resume) json.WriteBoolean("confirm", true);
        json.WriteEndObject();
        GivesUp(json, yes);
    });

    /// <summary>The taking over of the opening <paramref name="job"/> with the texts that the solver agreed to lose with it, which
    /// m6h_lifecycle_take has no place for.</summary>
    public static string Taking(ulong job, string givesUp) => Json(json => { json.WriteNumber("take", job); json.WritePropertyName("gives_up"); json.WriteRawValue(givesUp); });

    private static void GivesUp(Utf8JsonWriter json, Yes? yes)
    {
        if (yes == null) return;
        json.WritePropertyName("gives_up");
        json.WriteRawValue(yes.Gives);
    }

    // A practice copy is a session of its own, in a new folder beside its solve's.
    private static string PracticeFolder(string solve)
    {
        string beside = Path.GetDirectoryName(Path.TrimEndingDirectorySeparator(solve)) ?? solve;
        for (int n = 1; ; n++)
            if (Path.Combine(beside, FormattableString.Invariant($"practice-{n}")) is var folder && !Directory.Exists(folder) && !File.Exists(folder)) return folder;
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
