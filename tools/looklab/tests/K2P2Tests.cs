using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 wiring package P2, the shell's half: opening, resuming, closing, new, reset and practice of a solve. The rules are
// renderer/shell/project/SessionLifecycle.cs, run here against a host that takes and refuses requests as
// renderer/bridge/host/src/lifecycle.rs does. The window's own wiring is read from its source, because the lab does not
// build it. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P2Tests() => new (string, Action)[]
    {
        ("K2P2AStartResumesTheSolveInItsFolder", K2P2AStartResumesTheSolveInItsFolder),
        ("K2P2AFolderInUseOpensNothing", K2P2AFolderInUseOpensNothing),
        ("K2P2TheNoticeOfACutStepIsSaidOnce", K2P2TheNoticeOfACutStepIsSaidOnce),
        ("K2P2OnlyTheQuestionsOwnPressConfirms", K2P2OnlyTheQuestionsOwnPressConfirms),
        ("K2P2EachRowSendsWhatTheHostTakes", K2P2EachRowSendsWhatTheHostTakes),
        ("K2P2ARowSaysTheHostsReason", K2P2ARowSaysTheHostsReason),
        ("K2P2ACloseAsksAboutUnsavedTextFirst", K2P2ACloseAsksAboutUnsavedTextFirst),
        ("K2P2ASwitchKeepsUnsavedText", K2P2ASwitchKeepsUnsavedText),
        ("K2P2ACloseThatWasNotWholeIsTold", K2P2ACloseThatWasNotWholeIsTold),
        ("K2P2ASwitchTheHostMadeIsFollowed", K2P2ASwitchTheHostMadeIsFollowed),
        ("K2P2NothingOfTheEarlierSolveStays", K2P2NothingOfTheEarlierSolveStays),
        ("K2P2TheNextSolveStartsAnew", K2P2TheNextSolveStartsAnew),
        ("K2P2TheWindowFollowsThePuzzleThatIsOpen", K2P2TheWindowFollowsThePuzzleThatIsOpen),
        ("K2P2LearnsTryOpensItsLevelsFixture", K2P2LearnsTryOpensItsLevelsFixture),
        ("K2P2TheWindowClosesOnlyAfterItsQuestions", K2P2TheWindowClosesOnlyAfterItsQuestions),
        ("K2P2NoNewSurfaceIsMade", K2P2NoNewSurfaceIsMade),
    };

    private const string K2P2Source = "renderer/shell/project/";
    private static readonly UserEvent K2P2Press = UserEvent.Click(SessionLifecycle.QuestionInput);

    // The host as lifecycle.rs has it: the arguments that each row takes are read from its source, and what a row does
    // here is only the status that follows.
    private sealed class K2P2Host : ISolveHost
    {
        private static readonly string Rust = Repo("renderer/bridge/host/src/lifecycle.rs");
        public readonly List<string> Rows = new(), Inventories = new();
        public string? Folder, Session, Practice, Refuses, Notice, RefusesInventory;
        public ulong Revision = 7;
        public string Stored = """{"active":null,"tabs":[],"preferences":{"theme":"ink"},"start_actions":["census"]}""";

        public static string[] Allowed(string row) =>
            Regex.Matches(Regex.Match(Rust, "\"" + Regex.Escape(row) + "\"(?: \\| \"[a-z.]+\")? => &\\[(.*?)\\]").Groups[1].Value, "\"(.*?)\"").Select(m => m.Groups[1].Value).ToArray();

        private string Status(string more = "") => Folder == null ? """{"session":null,"root":"C:\\solves"}""" :
            $$"""{"folder":{{JsonSerializer.Serialize(Folder)}},"session":"{{Session}}","revision":{"session":"{{Session}}","epoch":{{Revision}}},"engine_revision":{{Revision}},"practice":{{(Practice == null ? "null" : $$"""{"session":{{JsonSerializer.Serialize(Practice)}},"fixture":"f1x"}""")}},"inventory":{{Stored}},"conflicts":[]{{more}}}""";

        public (bool Taken, string Answer, string Why) Lifecycle(string request)
        {
            using JsonDocument document = JsonDocument.Parse(request); JsonElement root = document.RootElement;
            if (!root.TryGetProperty("row", out JsonElement named)) { Equal(request, "{}", "a status asks for more"); return (true, Status(), ""); }
            string row = named.GetString()!; JsonElement args = root.GetProperty("args"); Rows.Add(request);
            string[] allowed = Allowed(row);
            Check(allowed.Length > 1, "lifecycle.rs names no arguments of " + row);
            foreach (JsonProperty argument in args.EnumerateObject()) Check(allowed.Contains(argument.Name), row + " does not take " + argument.Name);
            if (row != "session.resume" && !(args.TryGetProperty("confirm", out JsonElement confirm) && confirm.ValueKind == JsonValueKind.True))
                return (false, "", "KN5:input.confirmation_required: confirm the session action");
            if (Refuses is { } why) return (false, "", why);
            if (row == "session.reset") Equal(args.GetProperty("session").GetString(), Session, "the reset names another session");
            else if (row == "session.practice" && Practice != null)
            {
                Equal((args.GetProperty("session").GetString(), args.GetProperty("fixture").GetString()), (Practice, "f1x"), "the practice copy is left for another solve");
                (Folder, Practice) = (Practice, null);
            }
            else
            {
                if (row == "session.practice") Practice = Folder;
                Folder = args.TryGetProperty("session", out JsonElement folder) ? folder.GetString() : "C:\\solves\\new";
                Session = "s" + Rows.Count;
            }
            Revision++;
            string more = Notice == null ? "" : ""","unfinished_step_dropped":true,"notice":"an unfinished step was dropped","recovery_folder":""" + JsonSerializer.Serialize(Notice);
            Notice = null;
            return (true, Status(more + ""","receipt":{}"""), "");
        }

        public (bool Taken, string Answer, string Why) Inventory(string request)
        {
            Inventories.Add(request);
            if (RefusesInventory is { } why) return (false, "", why);
            using JsonDocument document = JsonDocument.Parse(request);
            using JsonDocument now = JsonDocument.Parse(Status());
            Equal(document.RootElement.GetProperty("revision").GetRawText(), now.RootElement.GetProperty("revision").GetRawText(), "the text is written at another revision");
            Stored = document.RootElement.GetProperty("inventory").GetRawText();
            return (true, Status(), "");
        }

        public JsonElement Last => JsonDocument.Parse(Rows[^1]).RootElement;
        public string? Arg(string name) => Last.GetProperty("args").TryGetProperty(name, out JsonElement value) ? value.ToString() : null;
    }

    private static (K2P2Host Host, SessionLifecycle Life) K2P2Open(string folder = @"C:\solves\one", string? menu = @"C:\menu.json")
    {
        var host = new K2P2Host { Folder = folder, Session = "s0" };
        var life = new SessionLifecycle(host, menu) { Label = row => "[" + row + "]" };
        Equal(life.Follow(), null);
        return (host, life);
    }

    private static DocumentSet K2P2Texts()
    {
        var set = new DocumentSet(new MemoryDocumentStore(), new SampleDocumentCompiler(DocumentTestModel, Array.Empty<SolvingState>()));
        Document script = set.New(DocumentKind.Script);
        Equal(set.Edit(script.Id, "let a = 1;"), null);
        return set;
    }

    // Item 1: a start with a session folder resumes that solve; a new folder and a fixture's copy stay the measured run's.
    private static void K2P2AStartResumesTheSolveInItsFolder()
    {
        using var temp = new TestFolder();
        string solve = Directory.CreateDirectory(Path.Combine(temp.Path, "solve")).FullName;
        Check(!SessionLifecycle.Names(solve, null), "an empty folder is resumed"); Check(!SessionLifecycle.Names(null, null), "no folder is resumed");
        File.WriteAllText(Path.Combine(solve, "journal"), "");
        Check(SessionLifecycle.Names(solve, null) && SessionLifecycle.Names(solve, ""), "a solve's folder is not resumed");
        Check(!SessionLifecycle.Names(solve, "fixture.json"), "a fixture's copy is resumed as the solver's solve");
        var host = new K2P2Host(); var life = new SessionLifecycle(host, @"C:\menu.json");
        SolveCall call = life.Start(solve);
        Equal(call, new SolveCall(SolveEnd.Switched)); Equal((life.Open.Folder, life.Open.EngineRevision), (solve, 8ul));
        Equal(host.Last.GetProperty("row").GetString(), "session.resume"); Equal((host.Arg("session"), host.Arg("menu"), host.Arg("confirm")), (solve, @"C:\menu.json", null));
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), shell = Repo(K2P2Source + "Shell.cs");
        Check(adapter.Contains("SessionLifecycle.Names(folder, Named(\"M600_SESSION_FIXTURE\"))", StringComparison.Ordinal) && adapter.Contains("lifecycle.Start(folder!)", StringComparison.Ordinal), "the window's start resumes nothing");
        Check(shell.Contains("if (ShellAdapters.Lifecycle.Start(hostLibrary, _host) is { } started)", StringComparison.Ordinal), "the shell does not ask the lifecycle for its session");
    }

    // Item 1: a second start on a folder that is in use says so and opens nothing.
    private static void K2P2AFolderInUseOpensNothing()
    {
        var host = new K2P2Host { Refuses = "KN4:busy.session_locked: the session is open elsewhere: The process cannot access the file. (os error 33)" };
        var life = new SessionLifecycle(host, null);
        Equal(life.Start(@"C:\solves\one"), new SolveCall(SolveEnd.Refused, "the session is open elsewhere: The process cannot access the file."));
        Check(!life.Open.IsOpen, "a refused start opened a solve");
        Equal(life.Open.EngineRevision, 0ul, "a refused start has a revision, so the window takes it for a session");
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(adapter.Contains("_notice = lifecycle.Start(folder!).Words;", StringComparison.Ordinal) && adapter.Contains("return new OpenedSession(lifecycle.Open.EngineRevision);", StringComparison.Ordinal), "a refused start gives the window a session, or no reason");
        // A refused resume leaves the open solve as it is.
        (host, life) = K2P2Open(); host.Refuses = "KN4:busy.session_locked: the session is open elsewhere: in use";
        Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press).End, SolveEnd.Refused); Equal(life.Open.Folder, @"C:\solves\one");
    }

    // Item 1: the notice about a cut last step is said with the opening that cut it, and names the recovery copy.
    private static void K2P2TheNoticeOfACutStepIsSaidOnce()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); host.Notice = @"C:\solves\two\recovery-1";
        Equal(life.Run(SessionLifecycle.Resume, "\"C:\\solves\\two\"", UserEvent.Key("Enter")).Words, @"an unfinished step was dropped. Recovery copy: C:\solves\two\recovery-1");
        Equal(life.Recovery, @"C:\solves\two\recovery-1"); Equal(host.Arg("session"), @"C:\solves\two", "a quoted path keeps its quotes");
        Equal(life.Follow(), null); Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", UserEvent.Key("Enter")).Words, null, "the notice is said again");
        // An opening that failed after it cut the step: the host's reason says both.
        host.Refuses = @"the menu differs; an unfinished step was dropped, recovery folder C:\solves\two\recovery-2";
        Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", UserEvent.Key("Enter")).Words, host.Refuses); Equal(life.Recovery, @"C:\solves\two\recovery-2");
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(Regex.IsMatch(adapter, @"if \(_notice is \{ \} notice\)\s*\{\s*_notice = null;\s*seat\.Frame\.Say\(notice, true\);"), "the start's notice is not said once");
    }

    // Item 2: new, reset and practice ask first. No key, palette click, script or second press sends one, and nothing but the
    // question's own press puts the confirmation into a request.
    private static void K2P2OnlyTheQuestionsOwnPressConfirms()
    {
        foreach (var (row, argument) in new[] { (SessionLifecycle.New, (string?)null), (SessionLifecycle.Reset, null), (SessionLifecycle.Practice, @"C:\f\fixture.json") })
        {
            (K2P2Host host, SessionLifecycle life) = K2P2Open();
            Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed), row + " is confirmed before it asked");
            Equal(life.Run(row, argument, UserEvent.Key("Enter")), new SolveCall(SolveEnd.Asked)); Equal((life.Question!.Row, life.Question.Title), (row, "[" + row + "]"));
            Sequence(life.Question.Answers, new[] { "Confirm", "Cancel" });
            foreach (UserEvent? other in new[] { null, UserEvent.Key("Enter"), UserEvent.Click("command palette"), new UserEvent("script", SessionLifecycle.QuestionInput) })
                Equal(life.Run(row, SessionLifecycle.ConfirmArgument, other), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed), row + " is confirmed by " + other);
            Equal(life.Run(SessionLifecycle.Exit, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused, "a press confirms another row");
            Equal(host.Rows.Count, 0, row + " was sent before its confirmation");
            Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched); Equal((host.Rows.Count, host.Arg("confirm")), (1, "True"));
            Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused, row + " is confirmed twice"); Equal(host.Rows.Count, 1);
            Equal(life.Run(row, row == SessionLifecycle.Practice ? null : argument, UserEvent.Key("Enter")).End, SolveEnd.Asked); life.Decline();
            Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused, row + " runs after Cancel"); Equal(host.Rows.Count, 1);
        }
        (K2P2Host open, SessionLifecycle solve) = K2P2Open();
        foreach (string row in new[] { SessionLifecycle.Resume, SessionLifecycle.Exit }) Equal(solve.Run(row, @"C:\solves\two", null), new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly));
        Equal(open.Rows.Count, 0); Equal(solve.Run(SessionLifecycle.Exit, null, UserEvent.Key("Ctrl+Q")).End, SolveEnd.Leaves);
        // The press becomes the event in the button's own handler, and nowhere else in the shell.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Equal(Regex.Matches(adapter, @"UserEvent\.Click\(").Count, 1); Check(adapter.Contains("button.Pressed += () => Answer(word, UserEvent.Click(SessionLifecycle.QuestionInput));", StringComparison.Ordinal), "the confirmation does not come from the button's press");
        foreach (string file in Directory.GetFiles(Path.Combine(Root, "renderer", "shell", "project"), "*.cs", SearchOption.AllDirectories).Where(f => !f.Contains("Lifecycle.cs", StringComparison.Ordinal) && !f.Contains(Path.DirectorySeparatorChar + "."  , StringComparison.Ordinal)))
            Check(!File.ReadAllText(file).Contains("session question", StringComparison.Ordinal) && !File.ReadAllText(file).Contains("SessionLifecycle.QuestionInput", StringComparison.Ordinal), Path.GetFileName(file) + " can press the question's Confirm");
    }

    // Item 2: the arguments of each row, as lifecycle.rs takes them (K2P2Host refuses any other).
    private static void K2P2EachRowSendsWhatTheHostTakes()
    {
        using var temp = new TestFolder();
        string solve = Directory.CreateDirectory(Path.Combine(temp.Path, "solve")).FullName;
        (K2P2Host host, SessionLifecycle life) = K2P2Open(solve);
        void Sent(string row, string? argument) { Equal(life.Run(row, argument, UserEvent.Key("Enter")).End, SolveEnd.Asked); Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched); }
        Sent(SessionLifecycle.Reset, null); Equal((host.Arg("session"), host.Arg("menu")), ("s0", null));
        // A practice copy is a new folder beside the solve's; the same row leaves it.
        Directory.CreateDirectory(Path.Combine(temp.Path, "practice-1"));
        Equal(life.Run(SessionLifecycle.Practice, @"C:\f\fixture.json", UserEvent.Key("Enter")).End, SolveEnd.Asked); Sequence(life.Question!.Lines, new[] { @"C:\f\fixture.json" });
        Sent(SessionLifecycle.Practice, @"C:\f\fixture.json");
        Equal((host.Arg("session"), host.Arg("fixture"), host.Arg("menu")), (Path.Combine(temp.Path, "practice-2"), @"C:\f\fixture.json", @"C:\menu.json"));
        Check(life.Open.Practice && life.Open.PracticeOf == solve, "the practice copy is not known as one");
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume }) Equal(life.Reason(row, @"C:\solves\two"), SessionLifecycle.InPractice);
        Equal(life.Reason(SessionLifecycle.Reset, null), null, "the host resets a practice copy");
        Equal(life.Run(SessionLifecycle.Practice, null, UserEvent.Key("Enter")).End, SolveEnd.Asked); Sequence(life.Question!.Lines, new[] { "Leave the practice copy and return to the solve." });
        Sent(SessionLifecycle.Practice, null); Equal((life.Open.Folder, life.Open.Practice), (solve, false));
        // The puzzle of a new solve: Standard unless the solver names Jumbling, and the question says which.
        foreach (var (argument, puzzle, line) in new[] { (null, "jumble-off", "Puzzle: Standard"), ("jumble-off", "jumble-off", "Puzzle: Standard"), ("Jumble-On", "jumble-on", "Puzzle: Jumbling") })
        {
            Equal(life.Run(SessionLifecycle.New, argument, UserEvent.Key("Enter")).End, SolveEnd.Asked); Sequence(life.Question!.Lines, new[] { line });
            Sent(SessionLifecycle.New, argument); Equal((host.Arg("puzzle"), host.Arg("session"), host.Arg("menu")), (puzzle, null, @"C:\menu.json"));
        }
        // The palette's typed line gives a path whole, with its spaces, in quotes or without.
        CommandRegistry registry = LabRegistry();
        foreach (string line in new[] { @"> session.resume C:\my solves\one", "> session.resume \"C:\\my solves\\one\"" })
        {
            Equal(life.Run(SessionLifecycle.Resume, CallLine.Read(line, registry)!.Argument, UserEvent.Click("command palette")).End, SolveEnd.Switched); Equal(host.Arg("session"), @"C:\my solves\one");
        }
        Equal(CallLine.Read(@"> session.practice C:\my fixtures\fixture.json", registry)!.Argument, @"C:\my fixtures\fixture.json"); Equal(CallLine.Read("> session.new jumble-on", registry)!.Argument, "jumble-on");
        // The command table names the puzzle too (owner, 24 December 2026), in the host's own words and as optional.
        CommandArgument named = registry.Commands[SessionLifecycle.New].Arguments.Single(a => a.Name == "puzzle"); Check(named.Kind.EndsWith('?'), "a new solve needs its puzzle");
        Sequence(named.Kind.TrimEnd('?').Split('|'), Regex.Matches(Regex.Match(Repo("renderer/bridge/host/src/turns.rs"), @"pub const NAMES: \[&'static str; 2\] = \[(.*?)\];").Groups[1].Value, "\"(.*?)\"").Select(m => m.Groups[1].Value), "the table names other puzzles than the host");
        // Without a twist menu of the window's own the host takes the open solve's.
        (host, life) = K2P2Open(solve, null); Sent(SessionLifecycle.New, null); Equal(host.Arg("menu"), null);
    }

    // Item 6: a refused row shows the host's own reason, and what the window knows before it says in the host's words.
    private static void K2P2ARowSaysTheHostsReason()
    {
        string rust = Repo("renderer/bridge/host/src/lifecycle.rs");
        foreach (string words in new[] { SessionLifecycle.NeedsFolder, SessionLifecycle.NeedsFixture, SessionLifecycle.NeedsSolve, SessionLifecycle.InPractice, SessionLifecycle.MeasuredRun, SessionLifecycle.NoSolve, SessionLifecycle.Puzzles })
            Check(rust.Contains(words, StringComparison.Ordinal), "the host does not say: " + words);
        Equal(SessionLifecycle.Plain("KN5:input.confirmation_required: confirm the session action"), "confirm the session action");
        Equal(SessionLifecycle.Plain("a twist menu is required"), "a twist menu is required"); Equal(SessionLifecycle.Plain("persistence.disk_full: no space (os error 112)"), "no space");
        Equal(SessionLifecycle.Plain(@"reset has unknown_outcome, recovery folder C:\r"), @"reset has an unknown outcome, recovery folder C:\r");
        Equal(SessionLifecycle.Plain("KN4:persistence.unknown_outcome: the write did not answer"), "its outcome is unknown: the write did not answer");
        var idle = new SessionLifecycle(new K2P2Host(), null); Equal(idle.Follow(), null); Equal(idle.Open.Root, @"C:\solves");
        Equal(idle.Reason(SessionLifecycle.Reset, null), SessionRows.NoSession); Equal(idle.Reason(SessionLifecycle.Practice, "f"), SessionLifecycle.NeedsSolve); Equal(idle.Reason(SessionLifecycle.Resume, " "), SessionLifecycle.NeedsFolder);
        Equal(idle.Reason(SessionLifecycle.New, "hard"), SessionLifecycle.Puzzles); Equal(idle.Reason(SessionLifecycle.New, null), null); Equal(idle.Reason(SessionLifecycle.Exit, null), null);
        var measured = new SessionLifecycle(new K2P2Host(), null) { Measured = true };
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume }) Equal(measured.Reason(row, null), SessionLifecycle.MeasuredRun);
        Equal(measured.Reason(SessionLifecycle.Reset, null), SessionLifecycle.NoSolve);
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); Equal(life.Reason(SessionLifecycle.Practice, null), SessionLifecycle.NeedsFixture);
        life.Run(SessionLifecycle.Reset, null, UserEvent.Key("Enter")); host.Refuses = @"reset has unknown_outcome, recovery folder C:\solves\one\recovery-9";
        Equal(life.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press).Words, @"reset has an unknown outcome, recovery folder C:\solves\one\recovery-9"); Equal(life.Recovery, @"C:\solves\one\recovery-9");
        Check(Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Contains("Refuse(seat, command, call.Words!);", StringComparison.Ordinal), "a refused row says nothing");
    }

    // Item 3: unsaved text is asked about before anything ends.
    private static void K2P2ACloseAsksAboutUnsavedTextFirst()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); Equal(life.AskUnsaved(), null, "a window without documents asks");
        DocumentSet set = K2P2Texts(); life.Documents = () => set; string name = set.Documents[1].Name;
        SolveQuestion asks = life.AskUnsaved()!; Sequence(asks.Answers, new[] { "Save", "Discard", "Cancel" }); Sequence(asks.Lines, new[] { name, "Save keeps them with the solve." });
        Equal(life.AnswerUnsaved("Cancel"), (false, null)); Check(life.AskUnsaved() != null, "a cancelled close is not asked about again"); Equal(host.Inventories.Count, 0);
        // A save that fails closes nothing and says why; one that works keeps the text, and what the window does not hold.
        host.RefusesInventory = "the session revision changed"; Equal(life.AnswerUnsaved("Save"), (false, "the session revision changed")); Check(life.AskUnsaved() != null, "a failed save lets the window close");
        host.RefusesInventory = null; Equal(life.AnswerUnsaved("Save"), (true, null)); Equal(life.AskUnsaved(), null, "the answered question is asked again");
        using JsonDocument kept = JsonDocument.Parse(host.Stored); JsonElement tab = kept.RootElement.GetProperty("tabs")[0];
        Equal((tab.GetProperty("id").GetString(), tab.GetProperty("text").GetString(), tab.GetProperty("dirty").GetBoolean()), (set.Documents[1].Id, "let a = 1;", true));
        Equal((tab.GetProperty("file").ValueKind, tab.GetProperty("saved").ValueKind), (JsonValueKind.Null, JsonValueKind.Null)); Equal(kept.RootElement.GetProperty("tabs").GetArrayLength(), 1, "the session's own document is kept as a text");
        Equal((kept.RootElement.GetProperty("preferences").GetRawText(), kept.RootElement.GetProperty("start_actions").GetRawText()), ("""{"theme":"ink"}""", """["census"]"""));
        // Discard writes nothing. With no solve open there is nowhere to keep the text, and Save is not offered.
        (host, life) = K2P2Open(); life.Documents = () => set; life.AskUnsaved(); Equal(life.AnswerUnsaved("Discard"), (true, null)); Equal(host.Inventories.Count, 0);
        var idle = new SessionLifecycle(new K2P2Host(), null) { Documents = () => set }; Sequence(idle.AskUnsaved()!.Answers, new[] { "Discard", "Cancel" });
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(adapter.Contains("Documents = () => _texts?.Invoke()", StringComparison.Ordinal) && adapter.Contains("public void Texts(Func<DocumentSet?> open) => _texts = open;", StringComparison.Ordinal), "the part that holds the documents cannot give them");
    }

    // Item 4: a switch loses no text. The solve that is left keeps it, and one that cannot take it is not left.
    private static void K2P2ASwitchKeepsUnsavedText()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); DocumentSet set = K2P2Texts(); life.Documents = () => set;
        host.RefusesInventory = "session inventory exceeds size limit";
        Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press), new SolveCall(SolveEnd.Refused, host.RefusesInventory)); Equal((host.Rows.Count, life.Open.Folder), (0, @"C:\solves\one"));
        host.RefusesInventory = null; Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press).End, SolveEnd.Switched); Equal((host.Inventories.Count, host.Rows.Count), (2, 1));
    }

    // Item 3: a close that was not whole, or whose end is unknown, is told in plain words with the copy to go back to.
    private static void K2P2ACloseThatWasNotWholeIsTold()
    {
        (_, SessionLifecycle life) = K2P2Open(); Equal(life.Closed(true, false, "", """{"pass":true,"whole":true}"""), null); Check(!life.Open.IsOpen, "a closed solve is open");
        (_, life) = K2P2Open(); SolveQuestion told = life.Closed(true, false, "", """{"pass":false,"whole":false,"reason":"KN4:persistence.disk_full: the journal could not be written (os error 112)"}""")!;
        Equal(told.Title, "The solve did not close whole"); Sequence(told.Lines, new[] { "the journal could not be written", @"Solve folder: C:\solves\one" }); Sequence(told.Answers, new[] { "Close" }); Check(!life.Open.IsOpen, "a released solve is open");
        // The host kept the solve: Cancel goes back to it.
        (K2P2Host host, life) = K2P2Open(); host.Notice = @"C:\solves\two\recovery-1"; life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press);
        told = life.Closed(false, true, "the durable solve differs from the open solve", "")!; Equal(told.Title, "The solve did not close");
        Sequence(told.Lines, new[] { "the durable solve differs from the open solve", @"Recovery copy: C:\solves\two\recovery-1" }); Sequence(told.Answers, new[] { "Close", "Cancel" }); Check(life.Open.IsOpen, "a solve that stayed open is gone");
        // Nobody knows: the control threw, or the host says so.
        Equal(life.Closed(false, true, "app.exit has unknown_outcome", "")!.Title, "It is not known whether the solve closed whole");
        Equal(life.Closed(false, false, "a call panicked", "")!.Title, "It is not known whether the solve closed whole"); Check(!life.Open.IsOpen, "a lost solve is open");
    }

    // An undo of session.new goes back to the earlier solve in the host; the window reads which solve that is.
    private static void K2P2ASwitchTheHostMadeIsFollowed()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); life.Run(SessionLifecycle.Reset, null, UserEvent.Key("Enter"));
        host.Folder = @"C:\solves\before"; host.Session = "sb"; host.Revision = 40;
        Equal(life.Follow(), null); Equal((life.Open.Folder, life.Open.Session, life.Open.EngineRevision), (@"C:\solves\before", "sb", 40ul)); Equal(life.Question, null, "a question about the earlier solve stands");
        Equal(life.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused); Equal(host.Rows.Count, 0);
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(adapter.Contains("seat.Feed.Received += receipt => _opened |= receipt.Opens;", StringComparison.Ordinal) && adapter.Contains("_lifecycle is not { Measured: false } lifecycle", StringComparison.Ordinal), "a switch that the host made is not noticed, or a measured run follows one");
    }

    // Item 4: every way to another solve goes through one function, which clears what the earlier one left.
    private static void K2P2NothingOfTheEarlierSolveStays()
    {
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), results = Repo(K2P2Source + "Shell.Results.cs"), shell = Repo(K2P2Source + "Shell.cs");
        string clear = adapter.Split("private void Clear(SessionLifecycle lifecycle)")[1].Split("\n    }")[0];
        foreach (string call in new[] { "_sheet?.Close();", "ShellPick.Clear();", "ShellPick.Point(null);", "ShellCards.Clear();", "ShellGrip.Drop();", "ShellSlice.FocusLost();", "ShellExplore.State.Set(false);", "Naming.Unname();", "LocalCap.Forget();", "ShellSession.Restart();", "ShellSession.Practice(lifecycle.Open.Practice);" })
            Check(clear.Contains(call, StringComparison.Ordinal), "a switch leaves what clears with " + call);
        Equal(Regex.Matches(adapter, @"seat\.Switched\(").Count, 2, "a switch goes round the one function");
        string switched = results.Split("private void Switched(ulong revision)")[1].Split("\n    }")[0];
        foreach (string call in new[] { "ShellPreview.CancelRow", "_posted.Clear();", "_boundRevision = null;", "Feed.End();" }) Check(switched.Contains(call, StringComparison.Ordinal), "the shell's switch keeps what goes with " + call);
        Check(Regex.IsMatch(shell, @"if \(_boundRevision is null && ShellAdapters\.Lifecycle\.Durable\)\s*\{\s*WireGrip\(\);"), "the grip stays with the solve that the window started with");
        Check(Repo(K2P2Source + "D02/ShellPreview.cs").Contains("(_session || ShellAdapters.Lifecycle.Missing is null) && _hostLibrary is { } library", StringComparison.Ordinal), "a solve that opens later has no preview");
        Check(Repo(K2P2Source + "ShellChrome.cs").Contains("if (ShellAdapters.Owner(command, argument) is ILifecycleAdapter) return;", StringComparison.Ordinal), "a question is echoed as a row that ran");
    }

    // What the window's own models keep of a solve is gone with it: the time, the grip's marks, the cap that Local drew and
    // the cards.
    private static void K2P2TheNextSolveStartsAnew()
    {
        var timer = new SessionTimer(); int changed = 0; timer.Changed += () => changed++;
        timer.Start(10); timer.Restart(50); Equal((timer.Running, timer.Elapsed(53)), (true, 3d), "the time of the earlier solve runs on");
        timer.Stop(60); timer.Restart(70); Equal((timer.Running, timer.Elapsed(90)), (false, 0d), "a paused timer starts by itself, or keeps its time"); Equal(changed, 4);
        var grip = new GripFrame(); changed = 0; grip.Changed += () => changed++; grip.Clear(); Equal(changed, 0);
        Check(grip.Set(150, 0, new[] { new GripOrder(0, new[] { new GripMark(1, "1", 7, new double[4]) }, new[] { new GripKey("KeyJ", 1, "(14)(23)") }) }), "the grip is not set");
        grip.Clear(); Equal((grip.Ready, grip.Cap, grip.Marks.Count, grip.KeyMeanings.Count, grip.AdmissibleFrames.Count, grip.NextFrame), (false, 0, 0, 0, 0, (int?)null), "the grip of the earlier solve stays"); Equal(changed, 2);
        var local = new LocalCap(); local.Follow(7, true); local.Follow(null, true); Equal(local.Shown, 7); local.Forget(); Equal(local.Follow(null, true), LocalCap.Default, "Local draws the cap that the earlier solve named");
        string cards = Repo(K2P2Source + "D02/ShellCards.cs"), clear = cards.Split("public static void Clear()")[1].Split("\n    }")[0];
        foreach (string call in new[] { "cards._locations.Clear();", "cards._cards.ClearReference();", "cards._cards.UnpinAll();", "cards._panel.Refresh();" }) Check(clear.Contains(call, StringComparison.Ordinal), "the cards keep what goes with " + call);
        Check(cards.Contains("_shown = this;", StringComparison.Ordinal), "no cards are cleared");
        Check(Repo(K2P2Source + "D02/ShellSession.cs").Contains("internal static void Restart() => timer.Restart(Now());", StringComparison.Ordinal), "the timer that is shown is not started again");
    }

    // The puzzle of the head decides Local, the grip and the pick keys, and M600_PUZZLE only what the window starts with.
    private static void K2P2TheWindowFollowsThePuzzleThatIsOpen()
    {
        string shell = Repo(K2P2Source + "Shell.cs"), chrome = Repo(K2P2Source + "ShellChrome.cs"), local = Repo(K2P2Source + "D02/ShellLocal.cs");
        int bound = shell.IndexOf("D02.ShellJumble.Bind(digests!, (long)_adoptedRevision);", StringComparison.Ordinal);
        Match follows = Regex.Match(shell, @"if \(!ShellChrome\.SampleOn && D02\.ShellLocal\.Runs\(D02\.ShellJumble\.Feed\.State\.Mode\)\)\s*\{\s*D02\.ShellGrip\.Drop\(\);\s*WireGrip\(\);\s*\}");
        Check(bound > 0 && follows.Success && follows.Index > bound, "a head of the other puzzle keeps the grip that the window started with");
        Check(Regex.IsMatch(local, @"if \(Plan\.Jumble == jumble\)\s*\{\s*return false;\s*\}\s*Plan = new\(jumble\) \{ AutoFrame = Plan\.AutoFrame \};\s*PuzzleChanged\?\.Invoke\(\);\s*return true;"), "Local keeps the puzzle that the window started with");
        string follow = chrome.Split("void FollowPuzzle()")[1].Split("ShellLocal.PuzzleChanged += FollowPuzzle;")[0];
        foreach (string call in new[] { "bool picks = !ShellLocal.Plan.Jumble;", "host.ShowPicks(picks);", "keyMap.Host[PickLayer.KeyOf(layer.Id)] = ", "keyMap.Host.Remove(PickLayer.KeyOf(layer.Id));", "host.SetDrawnWithoutCap(live && picks);" })
            Check(follow.Contains(call, StringComparison.Ordinal), "the pick keys or Local's sections keep the earlier puzzle: " + call);
        Check(chrome.Contains("ShellLocal.PuzzleChanged += FollowPuzzle;", StringComparison.Ordinal), "nothing follows the puzzle");
        string host = Repo("tools/looklab/app/Chrome/Ui/JumbleHost.cs"); Check(host.Contains("pickLayers = on ? own : null;", StringComparison.Ordinal) && host.Contains("if (!on) view.DropPickLayer();", StringComparison.Ordinal), "the views keep the pick keys, or the mark of a layer");
    }

    // Learn's Try makes the practice copy from its level's own fixture, says which file is missing, and opens the level only
    // with the copy.
    private static void K2P2LearnsTryOpensItsLevelsFixture()
    {
        using var temp = new TestFolder();
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder); LearnLevel level = ladder.Levels.First(l => l.Fixture != null);
        Equal(SessionLifecycle.LevelFixture(temp.Path, level), ((string?)null, level.Id + ": not in this build yet (practice fixture " + level.Fixture + ")"));
        Equal(SessionLifecycle.LevelFixture(null, level).Missing, level.Id + ": not in this build yet (practice fixture " + level.Fixture + ")");
        string file = Path.Combine(Directory.CreateDirectory(Path.Combine(temp.Path, "practice", level.Fixture!)).FullName, "fixture.json"); File.WriteAllText(file, "{}");
        Equal(SessionLifecycle.LevelFixture(temp.Path, level), (file, (string?)null));
        Equal(SessionLifecycle.LevelFixture(temp.Path, level with { Fixture = null }), ((string?)null, level.Id + ": " + SessionLifecycle.NeedsFixture));
        // The file the open copy was made from, which the host does not say; none before it, after it, or in another solve.
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); Equal(life.Fixture, null);
        Equal(life.Run(SessionLifecycle.Practice, file, UserEvent.Click("command palette")).End, SolveEnd.Asked); Equal(life.Fixture, null, "a copy that is asked about is open");
        Equal(life.Run(SessionLifecycle.Practice, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched); Equal((life.Fixture, host.Arg("fixture")), (file, file));
        (string copy, string solve) = (host.Folder!, host.Practice!);
        (host.Folder, host.Practice) = (solve, null); Equal(life.Follow(), null); Equal(life.Fixture, null, "a copy that an undo left is open"); (host.Folder, host.Practice) = (copy, solve); Equal(life.Follow(), null);
        Equal(life.Run(SessionLifecycle.Practice, null, UserEvent.Key("Enter")).End, SolveEnd.Asked); Equal(life.Run(SessionLifecycle.Practice, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched); Equal(life.Fixture, null, "a copy that was left is open");
        host.Practice = @"C:\solves\other"; Equal(life.Follow(), null); Equal(life.Fixture, null, "a copy that the window did not make has a level's fixture");
        string rows = Repo(K2P2Source + "D03/RowsE.cs"), adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        string reason = rows.Split("public string? Unavailable(")[1].Split("public void Execute(")[0], run = rows.Split("case LearnPane.TryRow:")[1].Split("break;")[0];
        Check(reason.Contains("return ShellChrome.WhyNot?.Invoke(Practice, fixture);", StringComparison.Ordinal) && reason.Contains("return open == fixture ? null : SessionLifecycle.InPractice;", StringComparison.Ordinal), "Try does not ask whether a practice copy can open");
        Check(Regex.IsMatch(run, @"ShellAdapters\.Lifecycle\.Practise\(Fixture\(ladder, id\)\.Path!, Open\);"), "Try opens a level without its practice copy");
        Check(Regex.IsMatch(adapter, @"case SolveAsks\.Row when word == SessionLifecycle\.ConfirmWord:\s*seat\.Run\(question\.Row, SessionLifecycle\.ConfirmArgument, pressed\);\s*if \(lifecycle\.Fixture != null\)\s*\{\s*opened\?\.Invoke\(\);"), "the level opens without the copy");
    }

    // Item 3: the shell's close asks before it hides the window or ends anything, and tells a bad end before it quits.
    private static void K2P2TheWindowClosesOnlyAfterItsQuestions()
    {
        string shell = Repo(K2P2Source + "Shell.cs");
        string begin = shell.Split("private void BeginClose()")[1].Split("private void FinishClose(bool answered)")[0], finish = shell.Split("private void FinishClose(bool answered)")[1].Split("private bool TellClose(")[0];
        int holds = begin.IndexOf("if (ShellAdapters.Lifecycle.Holds(BeginClose))", StringComparison.Ordinal);
        foreach (string later in new[] { "_closeBegun = true;", "HideWindow();", "library.KeyDrain(_host)", "library.CloseSession(" }) Check(holds >= 0 && begin.IndexOf(later, StringComparison.Ordinal) > holds, later + " runs before the question");
        int tells = finish.IndexOf("if (TellClose(closed))", StringComparison.Ordinal);
        Check(tells > 0 && finish.LastIndexOf("GetTree().Quit();", StringComparison.Ordinal) > tells && finish.IndexOf("GetTree().Quit();", StringComparison.Ordinal) > tells, "the shell quits before it tells");
        Check(shell.Contains("if (ControlOnClose || ShellAdapters.Lifecycle.Missing is null)", StringComparison.Ordinal), "a window without a log closes past the question");
        Check(shell.Contains("(_log is not null || _startup is not null || ShellAdapters.Lifecycle.Durable)", StringComparison.Ordinal), "a solve's close is not checked without a log");
        string tell = shell.Split("private bool TellClose(")[1].Split("private void QuitNow()")[0];
        foreach (string back in new[] { "_closeBegun = false;", "_session = stays;", "ProcessMode = ProcessModeEnum.Inherit;", "ShowWindow(window, 5);" }) Check(tell.Contains(back, StringComparison.Ordinal), "the window does not come back: " + back);
    }

    // Item 5: the questions use the window's one form for them, with its own label styles, and no icon or colour.
    private static void K2P2NoNewSurfaceIsMade()
    {
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(adapter.Contains("class SolveQuestionSheet : ChromeOverlay", StringComparison.Ordinal) && adapter.Contains("base(tokens, .36f, .18f)", StringComparison.Ordinal), "the question is not the sheet that the window has");
        Check(Repo("tools/looklab/app/Chrome/Ui/ScriptWidgets.cs").Contains("base(tokens, .36f, .18f)", StringComparison.Ordinal), "the consent sheet has another form now");
        foreach (string look in new[] { "ChromeIcons", "AddTheme", "Color", "PaneSpec", "Dialog" }) Check(!adapter.Contains(look, StringComparison.Ordinal), "the adapter draws a look of its own: " + look);
    }
}
