using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;
using Magic600.Shell.D02;

// K2 wiring package P2, the shell's half: opening, resuming, closing, new, reset and practice of a solve. The rules are
// renderer/shell/project/SessionLifecycle.cs, run here against a host that takes and refuses requests as
// renderer/bridge/host/src/lifecycle.rs does. The window's own wiring is read from its source, because the lab does not
// build it. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P2Tests() => new (string, Action)[]
    {
        ("K2P2AStartResumesTheSolveInItsFolder", K2P2AStartResumesTheSolveInItsFolder),
        ("K2P2TheFirstSolveIsMadeInTheWindow", K2P2TheFirstSolveIsMadeInTheWindow),
        ("K2P2AFolderInUseOpensNothing", K2P2AFolderInUseOpensNothing),
        ("K2P2TheNoticeOfACutStepIsSaidOnce", K2P2TheNoticeOfACutStepIsSaidOnce),
        ("K2P2TheStartsNoticeWaitsForTheFrame", K2P2TheStartsNoticeWaitsForTheFrame),
        ("K2P2AnEndedHostIsLetGo", K2P2AnEndedHostIsLetGo),
        ("K2P2OnlyTheQuestionsOwnPressConfirms", K2P2OnlyTheQuestionsOwnPressConfirms),
        ("K2P2EachRowSendsWhatTheHostTakes", K2P2EachRowSendsWhatTheHostTakes),
        ("K2P2ARowSaysTheHostsReason", K2P2ARowSaysTheHostsReason),
        ("K2P2ACloseAsksAboutUnsavedTextFirst", K2P2ACloseAsksAboutUnsavedTextFirst),
        ("K2P2ASwitchAsksAboutUnsavedText", K2P2ASwitchAsksAboutUnsavedText),
        ("K2P2AnAnswerIsCarriedOutTextByText", K2P2AnAnswerIsCarriedOutTextByText),
        ("K2P2AnAnswerKeepsToItsOwnOpening", K2P2AnAnswerKeepsToItsOwnOpening),
        ("K2P2ARecoveryCopyBelongsToItsSolve", K2P2ARecoveryCopyBelongsToItsSolve),
        ("K2P2ACloseThatWasNotWholeIsTold", K2P2ACloseThatWasNotWholeIsTold),
        ("K2P2ASwitchTheHostMadeIsFollowed", K2P2ASwitchTheHostMadeIsFollowed),
        ("K2P2OneFunctionFollowsTheHost", K2P2OneFunctionFollowsTheHost),
        ("K2P2TheShellFollowsTheHostFirst", K2P2TheShellFollowsTheHostFirst),
        ("K2P2AnUnreadSolveIsFollowedLater", K2P2AnUnreadSolveIsFollowedLater),
        ("K2P2ACloseTellsOfTheSolveThatWasOpen", K2P2ACloseTellsOfTheSolveThatWasOpen),
        ("K2P2ThePictureOfTheEarlierSolveTakesNothing", K2P2ThePictureOfTheEarlierSolveTakesNothing),
        ("K2P2CommittedNeedsAnOpenSolve", K2P2CommittedNeedsAnOpenSolve),
        ("K2P2ARowDoesNotRunInAnotherSolve", K2P2ARowDoesNotRunInAnotherSolve),
        ("K2P2ARunEndsForItsOwnSolveOnly", K2P2ARunEndsForItsOwnSolveOnly),
        ("K2P2AResetKeepsWhatTheHostKeeps", K2P2AResetKeepsWhatTheHostKeeps),
        ("K2P2AResultStaysWithItsOpening", K2P2AResultStaysWithItsOpening),
        ("K2P2AnUnsavedTextComesBackOnce", K2P2AnUnsavedTextComesBackOnce),
        ("K2P2TheLastCheckCoversEveryText", K2P2TheLastCheckCoversEveryText),
        ("K2P2NothingOfTheEarlierSolveStays", K2P2NothingOfTheEarlierSolveStays),
        ("K2P2TheNextSolveStartsAnew", K2P2TheNextSolveStartsAnew),
        ("K2P2MarksBelongToTheirSolve", K2P2MarksBelongToTheirSolve),
        ("K2P2TheClassMemoryIsTheOpenSolves", K2P2TheClassMemoryIsTheOpenSolves),
        ("K2P2NoPickOrGripGoesAlong", K2P2NoPickOrGripGoesAlong),
        ("K2P2WhatTheStateListFoundIsCleared", K2P2WhatTheStateListFoundIsCleared),
        ("K2P2TheWindowFollowsThePuzzleThatIsOpen", K2P2TheWindowFollowsThePuzzleThatIsOpen),
        ("K2P2LearnsTryOpensItsLevelsFixture", K2P2LearnsTryOpensItsLevelsFixture),
        ("K2P2TheWindowClosesOnlyAfterItsQuestions", K2P2TheWindowClosesOnlyAfterItsQuestions),
        ("K2P2AnExitWithUnsavedTextKeepsTheWindow", K2P2AnExitWithUnsavedTextKeepsTheWindow),
        ("K2P2AnExitTheHostRefusedKeepsTheWindow", K2P2AnExitTheHostRefusedKeepsTheWindow),
        ("K2P2AMeasuredRunWaitsForNobody", K2P2AMeasuredRunWaitsForNobody),
        ("K2P2OneQuestionStandsAtATime", K2P2OneQuestionStandsAtATime),
        ("K2P2NoNewSurfaceIsMade", K2P2NoNewSurfaceIsMade),
    };

    private const string K2P2Source = "renderer/shell/project/";
    private static readonly UserEvent K2P2Press = UserEvent.Click(SessionLifecycle.QuestionInput);

    // The host as lifecycle.rs has it: the arguments that each row takes are read from its source, and what a row does
    // here is only the status that follows.
    private sealed class K2P2Host : ISolveHost
    {
        private static readonly string Rust = Repo("renderer/bridge/host/src/lifecycle.rs");
        public readonly List<string> Rows = new();
        public string? Folder, Session, Practice, Refuses, Notice, RefusesStatus;
        // The epoch is drawn anew at each opening and stays over a reset, which runs in the open session. Solved: the head is
        // solved already, so a reset moves nothing.
        public ulong Revision = 7, Epoch = 1; public string Mode = SessionLifecycle.Standard; public bool Solved; public Func<int>? Unsaved;
        private readonly List<string> receipts = new();
        // The library and the handle that the window holds; Ended: they are gone, and no call may come. Before runs ahead of
        // a status, as the keys do that the host ends first.
        public readonly object Library = new(); public readonly IntPtr Handle = 5; public bool Ended; public Action? Before;
        public bool Is(object? library, IntPtr handle) => ReferenceEquals(library, Library) && handle == Handle;
        // The puzzle of each solve that was made here, which a later opening of its folder has again.
        public readonly Dictionary<string, string> Made = new();
        public string Stored = """{"active":null,"tabs":[],"preferences":{"theme":"ink"},"start_actions":["census"]}""";

        public static string[] Allowed(string row) =>
            Regex.Matches(Regex.Match(Rust, "\"" + Regex.Escape(row) + "\"(?: \\| \"[a-z.]+\")? => &\\[(.*?)\\]").Groups[1].Value, "\"(.*?)\"").Select(m => m.Groups[1].Value).ToArray();

        private string Now => $$"""{"session":"{{Session}}","epoch":{{Epoch}},"mode":"{{Mode}}","state":{{Revision}}}""";
        private string Status(string more = "") => Folder == null ? """{"session":null,"root":"C:\\solves"}""" :
            $$"""{"folder":{{JsonSerializer.Serialize(Folder)}},"session":"{{Session}}","revision":{{Now}},"engine_revision":{{Revision}},"practice":{{(Practice == null ? "null" : $$"""{"session":{{JsonSerializer.Serialize(Practice)}},"fixture":"f1x"}""")}},"inventory":{{Stored}},"conflicts":[]{{more}}}""";

        // The answer of m6h_receipts, as far as the window's switch point reads it: what a receipt gives as the place after it
        // is what the host has installed then.
        public string Receipts() => $$"""{"version":1,"receipts":[{{string.Join(",", receipts)}}]}""";
        public void Says(string source = "invoke") => receipts.Add($$"""{"version":1,"sequence":{{receipts.Count + 1}},"source":"{{source}}","after":{{Now}}}""");
        // The host opens another solve without the window, as an undo of session.new does that a key asked for.
        public void Opens(string folder, string session) { (Folder, Session, Practice) = (folder, session, null); Epoch++; Revision++; Says("session"); }

        public (bool Taken, string Answer, string Why) Lifecycle(string request)
        {
            Check(!Ended, "a call reaches the host after its end: " + request);
            using JsonDocument document = JsonDocument.Parse(request); JsonElement root = document.RootElement;
            if (!root.TryGetProperty("row", out JsonElement named))
            {
                Equal(request, "{}", "a status asks for more"); Before?.Invoke();
                return RefusesStatus is { } unread ? (false, "", unread) : (true, Status(), "");
            }
            string row = named.GetString()!; JsonElement args = root.GetProperty("args"); Rows.Add(request);
            string[] allowed = Allowed(row);
            Check(allowed.Length > 1, "lifecycle.rs names no arguments of " + row);
            foreach (JsonProperty argument in args.EnumerateObject()) Check(allowed.Contains(argument.Name), row + " does not take " + argument.Name);
            if (row != "session.resume" && !(args.TryGetProperty("confirm", out JsonElement confirm) && confirm.ValueKind == JsonValueKind.True))
                return (false, "", "KN5:input.confirmation_required: confirm the session action");
            // K2 P3, lifecycle.rs nothing_unsaved: no row leaves a session that has unsaved documents.
            if (row != "session.reset" && Unsaved?.Invoke() is > 0 and int unsaved) return (false, "", $"KN5:input.confirmation_required: this session has unsaved documents ({unsaved}): save or close them first");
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
                if (args.TryGetProperty("puzzle", out JsonElement puzzle)) Made[Folder!] = Mode = puzzle.GetString()!;
                else if (row == "session.resume" && Made.TryGetValue(Folder!, out string? made)) Mode = made;
            }
            bool reset = row == "session.reset";
            if (!reset) Epoch++;
            if (!reset || !Solved) Revision++;
            Says(reset ? "invoke" : "session");
            string more = Notice == null ? "" : ""","unfinished_step_dropped":true,"notice":"an unfinished step was dropped","recovery_folder":""" + JsonSerializer.Serialize(Notice);
            Notice = null;
            return (true, Status(more + ""","receipt":{}"""), "");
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

    // The window's two halves as its adapters join them (ShellAdapters.Lifecycle.Texts): the lifecycle over its host, and P3's
    // services over theirs, with the same session open in both. The lifecycle's host counts the unsaved documents of the other, and
    // a switch of the solve ends them there.
    private sealed class K2P2Window
    {
        public readonly K2P2Host Host; public readonly SessionLifecycle Life; public readonly K2P3Host Docs = new();
        public K2P2Window(string folder = @"C:\solves\one")
        {
            (Host, Life) = K2P2Open(folder); Host.Unsaved = () => Docs.Docs.Values.Count(doc => doc.Dirty);
            Life.Texts = () => Docs.Solve; Life.Changed = () => { if (Life.Open.Session is { } now && now != Docs.Name && now != "s0") Docs.Switch(now); };
        }
        public int Closes => Docs.Rows("file.document.close");
        // A script without a file, whose text the session has.
        public string Text(string text) { Equal(Docs.Run("file.document.new", "script"), null); string id = Docs.Set.Active.Id; Docs.Put(id, text); return id; }
        // The same, then a, b and c with their files, each with one change that is not saved.
        public string[] Four()
        {
            string untitled = Text("let u = 1;"); foreach (string name in new[] { "a", "b", "c" }) { Docs.Opened(name + ".6cs", "old " + name); Docs.Put("solves/" + name + ".6cs", "new " + name); }
            return new[] { untitled, "solves/a.6cs", "solves/b.6cs", "solves/c.6cs" };
        }
        // A key on its way that leaves the solve, as an undo of session.new does. The host answers it in its next call, and the
        // window follows with its next receipts.
        public void Undo() { Docs.Posted.Enqueue(("undo", () => { Host.Opens(@"C:\solves\before", "sb"); Docs.Opens("sb"); })); Docs.After("prepare", () => Life.Follows(Host.Receipts(), out _)); }
        public SolveCall Asks(string row, string? argument) => Life.Run(row, argument, UserEvent.Key("Enter"));
        public SolveCall Yes(string row) => Life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press);
        public IEnumerable<(string, string?)> Named => Life.Question!.Texts.Select(text => (text.Id, text.Text));
    }

    // Item 1: a start with a session folder resumes that solve, unless the run's own switch says that it is a measured one.
    private static void K2P2AStartResumesTheSolveInItsFolder()
    {
        using var temp = new TestFolder();
        string solve = Directory.CreateDirectory(Path.Combine(temp.Path, "solve")).FullName;
        File.WriteAllText(Path.Combine(solve, "journal"), "");
        // A measured run has a session in its folder as well, a fixture's copy. The window runs it and resumes nothing.
        var measured = new SessionLifecycle(new K2P2Host(), @"C:\menu.json"); measured.Begins(true, solve);
        Equal((measured.Runs, measured.Named, measured.Start()), (solve, null, null), "a fixture's copy is resumed as the solver's solve"); Equal(measured.Reason(SessionLifecycle.New, null), SessionLifecycle.MeasuredRun);
        var host = new K2P2Host(); var life = new SessionLifecycle(host, @"C:\menu.json");
        Equal(life.Start(), null, "a start that names no solve opens one");
        life.Begins(false, solve); Equal((life.Measured, host.Rows.Count), (false, 0), "the solve is opened before the window can show it"); Equal(life.Start(), new SolveCall(SolveEnd.Switched)); Equal((life.Open.Folder, life.Open.EngineRevision), (solve, 8ul));
        Equal(host.Last.GetProperty("row").GetString(), "session.resume"); Equal((host.Arg("session"), host.Arg("menu"), host.Arg("confirm")), (solve, @"C:\menu.json", null));
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), shell = Repo(K2P2Source + "Shell.cs");
        Check(adapter.Contains("var measured = ShellChrome.SampleOn || Named(\"M600_MEASURED\") == \"1\";", StringComparison.Ordinal) && adapter.Contains("lifecycle.Begins(measured, folder);", StringComparison.Ordinal) && !adapter.Contains("M600_SESSION_FIXTURE", StringComparison.Ordinal), "the window's start does not go by the run's switch");
        Check(shell.Contains("if (ShellAdapters.Lifecycle.Start(hostLibrary, _host) is { } started)", StringComparison.Ordinal), "the shell does not ask the lifecycle for its session");
    }

    // P2-16: a window that was started with no session, from an empty root. The solver makes a solve of each puzzle in it, closes
    // the window, and the next one resumes that solve from its folder.
    private static void K2P2TheFirstSolveIsMadeInTheWindow()
    {
        using var temp = new TestFolder(); var host = new K2P2Host(); const string menu = @"C:\menu.json";
        SessionLifecycle Window(string? folder) { var life = new SessionLifecycle(host, menu) { Label = row => "[" + row + "]" }; life.Begins(false, folder); return life; }
        // What tells a measured run apart is its switch. A folder without a solve in it is the host's to refuse, and the solver can go on.
        string empty = Directory.CreateDirectory(Path.Combine(temp.Path, "empty")).FullName; SessionLifecycle beside = Window(empty); host.Refuses = "KN4:not_found.session: no solve is there";
        Equal((beside.Reason(SessionLifecycle.New, null), beside.Start()), ((string?)null, new SolveCall(SolveEnd.Refused, "no solve is there")), "a folder without a journal makes the window a measured one"); host.Refuses = null; host.Rows.Clear();
        foreach (var (puzzle, words) in new[] { (SessionLifecycle.Standard, "Puzzle: Standard"), (SessionLifecycle.Jumbling, "Puzzle: Jumbling") })
        {
            SessionLifecycle first = Window(null); Equal((first.Start(), first.Open.IsOpen, first.Folder, first.Measured), (null, false, null, false), "the window has a solve before one was made");
            Equal((first.Reason(SessionLifecycle.New, puzzle), first.Reason(SessionLifecycle.Resume, @"C:\solves\one")), ((string?)null, (string?)null), "the window without a solve can open none"); Equal(first.Reason(SessionLifecycle.Practice, "f"), SessionLifecycle.NeedsSolve);
            // The puzzle is the solver's own word, and the question says it before anything is made.
            int rows = host.Rows.Count; Equal(first.Run(SessionLifecycle.New, puzzle, UserEvent.Key("Enter")), new SolveCall(SolveEnd.Asked)); Sequence(first.Question!.Lines, new[] { words }); Equal(host.Rows.Count, rows, "a solve is made before the solver's yes");
            Equal(first.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Switched)); Equal((host.Arg("puzzle"), host.Arg("menu"), host.Arg("session")), (puzzle, menu, null)); Equal((first.Open.IsOpen, first.Open.Puzzle), (true, puzzle));
            // The close is whole, so nothing is told. The host ends with its window.
            string made = first.Folder!; Equal(first.Closed(true, false, "", """{"whole":true}"""), null); (host.Folder, host.Session, host.Mode) = (null, null, "");
            SessionLifecycle again = Window(made); Equal(again.Start(), new SolveCall(SolveEnd.Switched)); Equal((again.Folder, again.Open.Puzzle, host.Arg("menu")), (made, puzzle, menu), "the solve that was made is not resumed"); (host.Folder, host.Session) = (null, null);
        }
        // The launcher's switch reaches the shell under the same name, and the shell opens a session by itself for that alone.
        Check(Regex.IsMatch(Repo(K2P2Source + "Shell.cs"), @"if \(ShellAdapters\.Lifecycle\.Start\(hostLibrary, _host\) is \{ \} started\)[\s\S]{0,400}?else if \(withSession\)"), "the shell opens a session of its own beside the lifecycle's");
        string start = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Split("public OpenedSession? Start(HostLibrary library, IntPtr host)")[1].Split("\n    }")[0]; Check(Regex.IsMatch(start, @"if \(measured\)\s*\{\s*return null;\s*\}"), "another start than a measured one is the shell's");
    }

    // Item 1: a second start on a folder that is in use says so and opens nothing.
    private static void K2P2AFolderInUseOpensNothing()
    {
        var host = new K2P2Host { Refuses = "KN4:busy.session_locked: the session is open elsewhere: The process cannot access the file. (os error 33)" };
        var life = new SessionLifecycle(host, null);
        life.Named = @"C:\solves\one"; Equal(life.Start(), new SolveCall(SolveEnd.Refused, "the session is open elsewhere: The process cannot access the file."));
        Check(!life.Open.IsOpen, "a refused start opened a solve");
        Equal(life.Open.EngineRevision, 0ul, "a refused start has a revision, so the window takes it for a session");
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
    }

    // Read 1, P2-03: the host gives its notice, or its reason, to the first reader only. So the window's start asks for the
    // solve where the frame can show what comes back, asks once, and says it.
    private static void K2P2TheStartsNoticeWaitsForTheFrame()
    {
        var host = new K2P2Host { Notice = @"C:\solves\one\recovery-1" }; var life = new SessionLifecycle(host, null) { Named = @"C:\solves\one" };
        Equal((host.Rows.Count, life.Open.IsOpen), (0, false), "the notice is taken before it can be shown");
        Equal(life.Start(), new SolveCall(SolveEnd.Switched, @"an unfinished step was dropped. Recovery copy: C:\solves\one\recovery-1")); Equal(life.Start(), null, "the solve is opened twice"); Equal(host.Rows.Count, 1);
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        string start = adapter.Split("public OpenedSession? Start(HostLibrary library, IntPtr host)")[1].Split("\n    }")[0], attach = adapter.Split("public void Attach(AdapterSeat seat)")[1].Split("\n    }")[0], ended = adapter.Split("private static void Ended(")[1].Split("\n    }")[0];
        Check(!start.Contains(".Start(", StringComparison.Ordinal) && !start.Contains(".Run(", StringComparison.Ordinal) && start.Contains("return new OpenedSession(0);", StringComparison.Ordinal), "the solve is opened before the frame stands");
        int sheet = attach.IndexOf("seat.Frame.Overlays.AddChild(_sheet);", StringComparison.Ordinal), opens = attach.IndexOf("if (lifecycle.Start() is { } started)", StringComparison.Ordinal);
        Check(sheet > 0 && opens > sheet && attach.IndexOf("Ended(seat, started);", StringComparison.Ordinal) > opens, "the solve is opened before the window can ask or show, or its end is dropped");
        Check(Regex.IsMatch(ended, @"if \(call\.Words is \{ \} words\)\s*\{\s*seat\.Frame\.Say\(words, true\);"), "what the host says about the opening is not shown");
    }

    // Read 1, P2-01: a start that fails after the lifecycle began ends its host, and the frame that opens next finds no way to
    // it. A host that the lifecycle did not start with is no other way.
    private static void K2P2AnEndedHostIsLetGo()
    {
        var window = new K2P2Window(); (K2P2Host host, SessionLifecycle life) = (window.Host, window.Life); window.Text("let a = 1;"); life.Named = @"C:\solves\two";
        Equal(life.Run(SessionLifecycle.Practice, @"C:\f\fixture.json", K2P2Press).End, SolveEnd.Asked);
        Check(life.StartedWith(host.Library, host.Handle), "the lifecycle does not know its own host");
        Check(!life.StartedWith(new object(), host.Handle) && !life.StartedWith(host.Library, 6) && !life.StartedWith(null, IntPtr.Zero), "another host passes for the one that it started with");
        life.LetGo(); host.Ended = true; (int rows, int calls) = (host.Rows.Count, window.Docs.Calls.Count);
        Check(!life.StartedWith(host.Library, host.Handle), "an ended host passes for a live one");
        Equal((life.Open, life.Question, life.Recovery, life.Fixture, life.Named), (OpenSolve.None, null, null, null, null), "something of the ended host's solve is kept");
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume, SessionLifecycle.Reset, SessionLifecycle.Practice })
        {
            Equal(life.Reason(row, @"C:\solves\two"), SessionRows.NoSession, row + " is offered without a host");
            Equal(life.Run(row, @"C:\solves\two", K2P2Press), new SolveCall(SolveEnd.Refused, SessionRows.NoSession));
        }
        Equal(life.Reason(SessionLifecycle.Exit, null), null, "the window cannot close"); Equal(life.Start(), null); Equal(life.Follow(), SessionRows.NoSession);
        Equal((host.Rows.Count, window.Docs.Calls.Count, window.Closes, life.Question), (rows, calls, 0, null), "a row of an ended host reaches the session's texts");
        // The window: every teardown detaches before the host is destroyed, and an attachment asks for its own host first.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), close = Repo(K2P2Source + "Shell.cs").Split("private void CloseCore()")[1].Split("\n    }")[0];
        int detach = close.IndexOf("\n        ShellAdapters.Each(adapter => adapter.Detach());", StringComparison.Ordinal);
        Check(detach > 0 && close.IndexOf("library.Destroy(_host);", StringComparison.Ordinal) > detach, "a teardown before the attachment leaves the adapter with a destroyed host");
        Check(Regex.IsMatch(adapter, @"public void Detach\(\)\s*\{\s*LetGo\(\);") && Regex.IsMatch(adapter, @"private void LetGo\(\)\s*\{\s*_lifecycle\?\.LetGo\(\);\s*_lifecycle = null;"), "the adapter keeps the lifecycle of an ended host");
        Check(Regex.IsMatch(adapter, @"public void Attach\(AdapterSeat seat\)\s*\{\s*_seat = seat;\s*if \(_lifecycle\?\.StartedWith\(seat\.Library, seat\.Host\) != true\)\s*\{\s*LetGo\(\);"), "the adapter attaches to a host that it did not start with");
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
        // The press becomes the event in the button's own handler, and nowhere else in the shell: of this sheet, and of the one that
        // names the texts which a yes gives up.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Equal(Regex.Matches(adapter, @"UserEvent\.Click\(").Count, 2); Check(Regex.IsMatch(adapter, @"ShellAdapters\.Services\.Asks\(question, \(\) => Answered\(question, \(SessionLifecycle\.ConfirmWord, UserEvent\.Click\(SessionLifecycle\.QuestionInput\)\)\),\s*\(\) => Answered\(question, \(SessionLifecycle\.CancelWord, null\)\)\);"), "the yes of a question about texts is no press of its own"); Check(adapter.Contains("button.Pressed += () => Answer(word, UserEvent.Click(SessionLifecycle.QuestionInput));", StringComparison.Ordinal), "the confirmation does not come from the button's press");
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
        var measured = new SessionLifecycle(new K2P2Host(), null) { Runs = "run" };
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume }) Equal(measured.Reason(row, null), SessionLifecycle.MeasuredRun);
        Equal(measured.Reason(SessionLifecycle.Reset, null), SessionLifecycle.NoSolve);
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); Equal(life.Reason(SessionLifecycle.Practice, null), SessionLifecycle.NeedsFixture);
        life.Run(SessionLifecycle.Reset, null, UserEvent.Key("Enter")); host.Refuses = @"reset has unknown_outcome, recovery folder C:\solves\one\recovery-9";
        Equal(life.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press).Words, @"reset has an unknown outcome, recovery folder C:\solves\one\recovery-9"); Equal(life.Recovery, @"C:\solves\one\recovery-9");
        Check(Regex.IsMatch(Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), @"var call = lifecycle\.Run\(command, argument, asked\);\s*if \(call is \{ End: SolveEnd\.Asked or SolveEnd\.Refused, Words: \{ \} why \}\)\s*\{\s*Refuse\(seat, command, why\);"), "a refused row says nothing");
    }

    // Item 3 at the join: the exit row only asks the window for its close, and the one question about unsaved text at a close is P3's
    // (IServicesAdapter.Leaves). The session keeps the texts; where it cannot, the solver decides before anything ends.
    private static void K2P2ACloseAsksAboutUnsavedTextFirst()
    {
        var window = new K2P2Window(); (K2P2Host host, SessionLifecycle life, K2P3Host docs) = (window.Host, window.Life, window.Docs); string id = window.Text("let a = 1;"), name = docs.Unsaved; int calls = docs.Calls.Count;
        Equal(window.Asks(SessionLifecycle.Exit, null), new SolveCall(SolveEnd.Leaves)); Equal((life.Question, docs.Calls.Count, host.Rows.Count), (null, calls, 0), "the exit row asks a question of its own, or ends something");
        // The session takes the text into its log: nothing is asked, and the text is the session's still.
        Equal(docs.Leaves(), ""); Sequence(docs.Logged, new[] { "let a = 1;" }); Check(docs.Docs[id].Dirty, "the exit gives the text up");
        // A session that cannot take it: the question names it, and one that was left decides nothing.
        docs.Jumble = true; string asks = docs.Leaves(); Check(asks.StartsWith("The session was not saved: ", StringComparison.Ordinal) && asks.EndsWith(name + " [save as " + id + "]", StringComparison.Ordinal), asks);
        Equal(docs.Leaves(), asks, "a cancelled close is not asked about again"); Equal(docs.Texts, "let a = 1;"); Equal(docs.Decides(), "", "the solver's yes does not close the window");
        // The answer is good for the texts that it was given for, and for no later one.
        docs.Leaves(); docs.Writes(id, "let a = 2;"); Check(docs.Decides() != "", "one answer lets a later text go"); Equal(docs.Texts, "let a = 2;");
        // The two adapters: the lifecycle gets the texts once the services stand, and loses them with these. It has no word of its own
        // about texts any more, and no other way out of the window.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), services = Repo(K2P2Source + "ShellAdapters.Services.cs"), rules = Repo(K2P2Source + "SessionLifecycle.cs");
        Check(adapter.Contains("Texts = () => _texts }", StringComparison.Ordinal) && adapter.Contains("public void Texts(ISolveTexts? texts) => _texts = texts;", StringComparison.Ordinal), "the part that holds the documents cannot give them");
        Check(services.Split("public void Attach(AdapterSeat seat)")[1].Split("\n    }")[0].EndsWith("ShellAdapters.Lifecycle.Texts(Solve);", StringComparison.Ordinal) && services.Split("public void Detach()")[1].Split("\n    }")[0].EndsWith("ShellAdapters.Lifecycle.Texts(null);", StringComparison.Ordinal), "a switch does not know the documents, or knows those of an ended host");
        Check(Regex.IsMatch(adapter, @"case SolveEnd\.Leaves:\s*Leave\(seat\);\s*break;"), "the exit row does not ask for the close");
        foreach (string word in new[] { "\"Save\"", "\"Discard\"", "Unsaved changes", "keeps them with the solve" }) Check(!adapter.Contains(word, StringComparison.Ordinal) && !rules.Contains(word, StringComparison.Ordinal), "a second question about unsaved text: " + word);
    }

    // Item 4: a switch loses no text that the solver was not asked about. The row's question names what the row does and the unsaved
    // texts of the solve that it leaves, and only its own yes gives them up, exactly these, and sends the row.
    private static void K2P2ASwitchAsksAboutUnsavedText()
    {
        K2P2Window window = null!; K2P2Host host = null!; SessionLifecycle life = null!; K2P3Host docs = null!; void Begin() { window = new K2P2Window(); (host, life, docs) = (window.Host, window.Life, window.Docs); }
        foreach (var (row, argument, does) in new[] { (SessionLifecycle.New, "jumble-on", "Puzzle: Jumbling"), (SessionLifecycle.Resume, @"C:\solves\two", @"C:\solves\two"), (SessionLifecycle.Practice, @"C:\f\fixture.json", @"C:\f\fixture.json") })
        {
            Begin(); string id = window.Text("let a = 1;"), name = docs.Unsaved; Equal(window.Asks(row, argument), new SolveCall(SolveEnd.Asked), row);
            SolveQuestion asks = life.Question!; Equal((asks.Asks, asks.Row, asks.Title), (SolveAsks.Row, row, "[" + row + "]")); Sequence(asks.Lines, new[] { does }); Sequence(asks.Answers, new[] { "Confirm", "Cancel" }); Sequence(window.Named, new[] { (id, (string?)"let a = 1;") }, row + " does not name the text"); Equal(docs.Services.Name(asks.Texts[0]), name);
            foreach (UserEvent? other in new[] { null, UserEvent.Key("Enter"), UserEvent.Click("command palette"), new UserEvent("script", SessionLifecycle.QuestionInput) })
                Equal(life.Run(row, SessionLifecycle.ConfirmArgument, other), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed), row + " is answered by " + other);
            life.Decline(); Equal(window.Yes(row), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed)); Equal((life.Question, host.Rows.Count, window.Closes, docs.Texts), (null, 0, 0, "let a = 1;"), "a question that was left does something");
            // The solver's yes sends the row with its argument and, where the host wants it, with the confirmation.
            window.Asks(row, argument); Equal(window.Yes(row), new SolveCall(SolveEnd.Switched)); Equal((host.Rows.Count, window.Closes, docs.Rows("file.document.save"), host.Last.GetProperty("row").GetString()), (1, 1, 0, row));
            Equal((host.Arg("confirm"), row == SessionLifecycle.New ? host.Arg("puzzle") : host.Arg(row == SessionLifecycle.Resume ? "session" : "fixture")), (row == SessionLifecycle.Resume ? null : "True", argument)); Equal(life.Fixture, row == SessionLifecycle.Practice ? argument : null);
            Equal(window.Yes(row), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed), "one press sends the row twice"); Equal(host.Rows.Count, 1);
        }
        // A text that came after the question of a row is asked about before the row is sent; so is one that the window has not heard
        // of. A reset leaves no session.
        Begin(); Equal(window.Asks(SessionLifecycle.New, null).End, SolveEnd.Asked); Equal(life.Question!.Texts.Count, 0); window.Text("late"); Equal(window.Yes(SessionLifecycle.New), new SolveCall(SolveEnd.Asked)); Equal((life.Question!.Texts.Count, host.Rows.Count, window.Closes), (1, 0, 0)); Equal(window.Yes(SessionLifecycle.New), new SolveCall(SolveEnd.Switched)); Equal((host.Rows.Count, window.Closes), (1, 1));
        Begin(); docs.Opened("a.6cs", "old a"); docs.Writes("solves/a.6cs", "typed elsewhere"); Equal(window.Asks(SessionLifecycle.Resume, @"C:\solves\two"), new SolveCall(SolveEnd.Asked), "a text that the window has not heard of goes"); Sequence(window.Named, new[] { ("solves/a.6cs", (string?)"typed elsewhere") });
        Equal(window.Asks(SessionLifecycle.Reset, null).End, SolveEnd.Asked); Equal(life.Question!.Texts.Count, 0, "a reset asks about texts that stay"); Equal(window.Yes(SessionLifecycle.Reset).End, SolveEnd.Switched); Equal((window.Closes, docs.Texts), (0, "typed elsewhere"));
        // A text that is another one by the time of the yes, or that is saved by then: nothing goes, and the solver sees what there is now.
        Begin(); docs.Opened("clean.6cs", "clean"); string changed = window.Text("let a = 1;"); window.Asks(SessionLifecycle.New, null); docs.Put(changed, "let a = 2;"); Equal(window.Yes(SessionLifecycle.New), new SolveCall(SolveEnd.Asked, SolveTexts.Stale)); Equal((host.Rows.Count, window.Closes), (0, 0), "a yes gives up a text that nobody was asked about"); Sequence(window.Named, new[] { (changed, (string?)"let a = 2;") });
        docs.Elsewhere(("file.document.save_as", JsonSerializer.Serialize(new { document = changed, destination = "solves/kept.6cs" }))); Equal(window.Yes(SessionLifecycle.New), new SolveCall(SolveEnd.Refused, SolveTexts.Stale)); Equal((host.Rows.Count, window.Closes, docs.Texts), (0, 0, "clean|let a = 2;"));
        // What the window cannot read the host counts for itself, and its reason is said.
        Begin(); window.Text("let a = 1;"); life.Texts = () => null; Equal(window.Asks(SessionLifecycle.Resume, @"C:\solves\two"), new SolveCall(SolveEnd.Refused, "this session has unsaved documents (1): save or close them first")); Equal(life.Open.Folder, @"C:\solves\one");
        // The window: a question that names texts is asked in the sheet of a close, and any other in the lifecycle's own.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), services = Repo(K2P2Source + "ShellAdapters.Services.cs"); string Body(string text, string head) => text.Split(head)[1].Split("\n    }")[0];
        Check(Regex.IsMatch(Body(adapter, "public void Execute(string command, string? argument, UserEvent? asked)"), @"case SolveEnd\.Asked when call\.Words != null:\s*//[^\n]*\n\s*Callable\.From\(\(\) => Ask\(seat, lifecycle\)\)\.CallDeferred\(\);\s*break;\s*case SolveEnd\.Asked:\s*Ask\(seat, lifecycle\);\s*break;\s*case SolveEnd\.Leaves:\s*Leave\(seat\);\s*break;\s*case SolveEnd\.Switched:\s*Ended\(seat, call\);"), "a row goes on another way than its answer says");
        Check(Regex.IsMatch(Body(adapter, "private void Ask(AdapterSeat seat, SessionLifecycle lifecycle)"), @"if \(lifecycle\.Question is not \{ \} question\)\s*\{\s*return;\s*\}\s*if \(question\.Texts\.Count == 0\)\s*\{\s*_sheet\?\.Ask\(question\);\s*return;\s*\}\s*ShellAdapters\.Services\.Asks\(question,"), "the texts that a yes gives up are not named");
        Check(Body(services, "public void Asks(SolveQuestion question, Action yes, Action left)").Contains("Ask(seat, question.Title, question.Lines, question.Texts.Select(text => new Loss(services.Name(text), text.Id)).ToArray(), new(question.Answers[0], yes), left);", StringComparison.Ordinal) && Body(services, "public bool Leaves(Action again)").Contains("Ask(seat, QuestionSheet.Leave, parting.Words, parting.Losses,", StringComparison.Ordinal), "a switch and a close ask in two forms");
        // The keyboard stands on the answer that keeps everything.
        Check(services.Split("sealed partial class QuestionSheet : ChromeOverlay")[1].Contains("stay.GrabFocus();", StringComparison.Ordinal), "Enter drops the texts of a question that was just shown");
        // Leaving that sheet declines, whichever way it is left, and only its yes does not count as leaving.
        string sheet = services.Split("sealed partial class QuestionSheet : ChromeOverlay")[1]; Check(sheet.Contains("Closed += Left;", StringComparison.Ordinal) && Regex.IsMatch(sheet, @"_left = yes \? null : _left;\s*Close\(\);\s*way\.Does\(\);") && sheet.Contains("_answers.AddChild(Answer(yes, true));", StringComparison.Ordinal) && Regex.IsMatch(Body(sheet, "public void Ask(string title,"), @"Left\(\);[\s\S]*_left = left;\s*Open\(\);"), "a question that was left still stands");
        Check(Regex.IsMatch(adapter, @"if \(ReferenceEquals\(lifecycle\.Question, question\)\)\s*\{\s*lifecycle\.Decline\(\);"), "leaving an earlier question ends the one that stands");
    }

    // K2 P3 at the join: the yes goes to the owner of the texts one by one. The row goes on only when every text has gone. Else nothing
    // is switched, the reason is said, and the next question is about the texts that are left.
    private static void K2P2AnAnswerIsCarriedOutTextByText()
    {
        const string two = @"C:\solves\two";
        foreach (string row in new[] { SessionLifecycle.Resume, SessionLifecycle.New, SessionLifecycle.Practice })
        {
            string? argument = row == SessionLifecycle.New ? null : two; K2P2Window window = null!; K2P2Host host = null!; SessionLifecycle life = null!; K2P3Host docs = null!; string[] ids = null!; string file = Path.Combine(K2P3Folder, "a.6cs");
            void Begin() { window = new K2P2Window(); (host, life, docs) = (window.Host, window.Life, window.Docs); ids = window.Four(); }
            string[] Asked() { Equal(window.Asks(row, argument), new SolveCall(SolveEnd.Asked), row); return life.Question!.Texts.Select(text => text.Id).ToArray(); }
            string[] Closed() => docs.Sent.Where(sent => sent.StartsWith("file.document.close ", StringComparison.Ordinal)).Select(sent => JsonDocument.Parse(sent.Split(' ', 2)[1]).RootElement).Select(args => args.GetProperty("document").GetString() + (args.GetProperty("discard").GetBoolean() ? "" : " kept")).ToArray();
            void Stays(string when, params string[] closed) { Equal((host.Rows.Count, life.Open.Folder), (0, @"C:\solves\one"), row + ": something is switched after " + when); Sequence(Closed(), closed, row + " after " + when); Equal(docs.Docs.Count, 4 - closed.Length); }

            // All go, in their order; no file is written; and then the row.
            Begin(); Sequence(Asked().Order(StringComparer.Ordinal), ids.Order(StringComparer.Ordinal)); string[] order = life.Question!.Texts.Select(text => text.Id).ToArray(); Equal(window.Yes(row), new SolveCall(SolveEnd.Switched), row); Sequence(Closed(), order); Equal((docs.Disk[file], docs.Rows("file.document.save"), host.Rows.Count), ("old a", 0, 1));
            // Every one is checked before the first goes.
            Begin(); order = Asked(); docs.Put(order[^1], "newer"); Equal(window.Yes(row), new SolveCall(SolveEnd.Asked, SolveTexts.Stale), row); Stays("a text that changed"); Sequence(life.Question!.Texts.Select(text => text.Id), order); Equal(life.Question.Texts[^1].Text, "newer");
            // One that does not go stops there: what went is gone, and the next yes is about the rest.
            Begin(); order = Asked(); docs.After("invoke file.document.close", () => docs.Fail("invoke file.document.close", "KN5:busy.document: a job of it runs")); Equal(window.Yes(row), new SolveCall(SolveEnd.Asked, "a job of it runs"), row); Stays("a text that did not go", order[0]); Sequence(life.Question!.Texts.Select(text => text.Id), order.Skip(1));
            Equal(window.Yes(row), new SolveCall(SolveEnd.Switched), row); Sequence(Closed(), order); Equal(host.Rows.Count, 1);

            // No unsaved text: nothing is asked about texts, and no document is closed.
            Begin(); foreach (string id in order.Where(id => id.StartsWith("solves/", StringComparison.Ordinal))) Equal(docs.Run("file.document.save", id), null); Equal(docs.Run("file.document.close", order.Single(id => !id.StartsWith("solves/", StringComparison.Ordinal)) + ":discard"), null); docs.Sent.Clear();
            Equal(window.Asks(row, argument).End, row == SessionLifecycle.Resume ? SolveEnd.Switched : SolveEnd.Asked); if (row != SessionLifecycle.Resume) { Equal(life.Question!.Texts.Count, 0, row + " asks about no text"); Equal(window.Yes(row), new SolveCall(SolveEnd.Switched)); } Equal((host.Rows.Count, window.Closes), (1, 0));
            // What still stands in the editor's field is counted, and a text that the session did not take stops the row until the
            // solver chose.
            window = new K2P2Window(); (host, life, docs) = (window.Host, window.Life, window.Docs); docs.Opened("a.6cs", "old a"); var box = new K2P3Box(docs); box.Type("typed", false); Equal(window.Asks(row, argument), new SolveCall(SolveEnd.Asked), row); Sequence(window.Named, new[] { ("solves/a.6cs", (string?)"typed") }); life.Decline();
            docs.NoEdit = "the text is too long"; box.Type("typed again", false); SolveCall waits = window.Asks(row, argument); Equal((waits.End, waits.Words, life.Question, host.Rows.Count), (SolveEnd.Refused, docs.Services.Field.Held(), null, 0), row + " leaves a text that the session did not take"); docs.NoEdit = null; docs.Services.Take(); Equal(window.Asks(row, argument), new SolveCall(SolveEnd.Asked), row); Equal(window.Yes(row), new SolveCall(SolveEnd.Switched));

            // A second press while the first is carried out: no other row begins.
            Begin(); order = Asked(); int during = 0;
            docs.After("invoke file.document.close", () =>
            {
                during++; foreach (string other in new[] { SessionLifecycle.New, SessionLifecycle.Resume, SessionLifecycle.Reset, SessionLifecycle.Practice, SessionLifecycle.Exit }) { Equal(life.Reason(other, two), SessionServices.BusyWords); Equal(life.Run(other, two, K2P2Press), new SolveCall(SolveEnd.Refused, SessionServices.BusyWords), other + " runs while the texts go"); }
                Equal(window.Yes(row), new SolveCall(SolveEnd.Refused, SessionServices.BusyWords)); Equal(host.Rows.Count, 0, "the row is sent before every text has gone");
            });
            Equal(window.Yes(row), new SolveCall(SolveEnd.Switched), row); Equal((during, host.Rows.Count), (1, 1)); Sequence(Closed(), order, "a text is closed twice");
            // An owner that fails stops the answer, and the window can ask again.
            Begin(); order = Asked(); docs.After("invoke file.document.close", () => throw new InvalidOperationException("lost")); bool thrown = false;
            try { window.Yes(row); } catch (InvalidOperationException) { thrown = true; }
            Check(thrown && life.Reason(SessionLifecycle.Exit, null) == null, "a failed answer leaves the window waiting"); Equal(host.Rows.Count, 0); docs.Read(); Sequence(Asked(), order.Skip(1)); Equal(window.Yes(row), new SolveCall(SolveEnd.Switched), row);
        }
    }

    // Read 1, P2-05: the host ends the keys on their way before it answers, and one of them may undo the opening. The yes was for the
    // solve that was open then: no text of the one that is open now goes, also not one of the same name, and the row is not sent there.
    private static void K2P2AnAnswerKeepsToItsOwnOpening()
    {
        const string two = @"C:\solves\two"; K2P2Window window; K2P3Host docs;
        (K2P2Window, K2P3Host) Begin() { var made = new K2P2Window(); made.Docs.Opens("sb"); made.Docs.Read(); string there = made.Text("text of the other solve"); made.Docs.Switch("s0"); Equal(made.Text("let a = 1;"), there, "the two solves have no text of one name"); return (made, made.Docs); }
        // The key comes with the question: it is about no solve any more.
        (window, docs) = Begin(); window.Undo(); Equal(window.Asks(SessionLifecycle.Resume, two), new SolveCall(SolveEnd.Refused, SessionRows.OtherSession)); Equal((window.Life.Question, window.Life.Open.Folder, window.Host.Rows.Count), (null, @"C:\solves\before", 0));
        // With the yes, before the first text goes and after it.
        (window, docs) = Begin(); Equal(window.Asks(SessionLifecycle.Resume, two).End, SolveEnd.Asked); window.Undo(); Equal(window.Yes(SessionLifecycle.Resume), new SolveCall(SolveEnd.Refused, SessionRows.OtherSession)); Equal((window.Host.Rows.Count, docs.Name, docs.Texts), (0, "sb", "text of the other solve"), "a yes for one solve gives up the text of another");
        (window, docs) = Begin(); Equal(window.Asks(SessionLifecycle.Resume, two).End, SolveEnd.Asked); docs.After("invoke file.document.close", () => { window.Host.Opens(@"C:\solves\before", "sb"); docs.Opens("sb"); window.Life.Follows(window.Host.Receipts(), out _); }); Equal(window.Yes(SessionLifecycle.Resume), new SolveCall(SolveEnd.Refused, SessionRows.OtherSession)); Equal((window.Host.Rows.Count, docs.Texts), (0, "text of the other solve"), "the row runs in a solve that it was not asked for");
        // The same solve opened anew is another opening. What is unsaved there is asked about anew.
        (window, docs) = Begin(); window.Asks(SessionLifecycle.Resume, two); window.Host.Opens(@"C:\solves\one", "s0"); docs.Opens("s0"); docs.Read(); Check(window.Life.Follows(window.Host.Receipts(), out _), "a later opening passes for this one"); Equal(window.Yes(SessionLifecycle.Resume), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed), "a yes for an earlier opening counts");
        Equal(docs.Texts, "let a = 1;"); Equal(window.Asks(SessionLifecycle.Resume, two).End, SolveEnd.Asked); Equal(window.Yes(SessionLifecycle.Resume), new SolveCall(SolveEnd.Switched));
    }

    // Read 1, P2-02: the copy that a bad close names is one of the solve that is open, or the solve's own folder is named.
    private static void K2P2ARecoveryCopyBelongsToItsSolve()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open();
        string Where() => life.Closed(false, true, "the durable solve differs from the open solve", "")!.Lines[^1];
        void Resume(string folder, SolveEnd end = SolveEnd.Switched) => Equal(life.Run(SessionLifecycle.Resume, folder, K2P2Press).End, end);
        host.Notice = @"C:\solves\two\recovery-1"; Resume(@"C:\solves\two"); Equal(Where(), @"Recovery copy: C:\solves\two\recovery-1");
        Resume(@"C:\solves\three"); Equal(Where(), @"Solve folder: C:\solves\three", "a failed close names the copy of the solve before");
        // The host goes back by itself.
        host.Notice = @"C:\solves\four\recovery-2"; Resume(@"C:\solves\four"); host.Folder = @"C:\solves\three"; Equal(life.Follow(), null);
        Equal(Where(), @"Solve folder: C:\solves\three", "a failed close names the copy of the solve that an undo left");
        // A resume that failed after it made a copy: the solve that is open stays, and that copy is not its own.
        host.Refuses = @"the menu differs; an unfinished step was dropped, recovery folder C:\solves\five\recovery-3"; Resume(@"C:\solves\five", SolveEnd.Refused);
        Equal(Where(), @"Solve folder: C:\solves\three", "a failed close names the copy of a solve that did not open");
        host.Refuses = @"reset has unknown_outcome, recovery folder C:\solves\three\recovery-4"; life.Run(SessionLifecycle.Reset, null, K2P2Press); life.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press);
        Equal(Where(), @"Recovery copy: C:\solves\three\recovery-4");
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
        host.Opens(@"C:\solves\before", "sb"); host.Revision = 40;
        Equal(life.Follow(), null); Equal((life.Open.Folder, life.Open.Session, life.Open.EngineRevision), (@"C:\solves\before", "sb", 40ul)); Equal(life.Question, null, "a question about the earlier solve stands");
        Equal(life.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused); Equal(host.Rows.Count, 0);
    }

    // Read 2, P2-02, -04, -07, -10 and -18: one function compares the opening that the window is bound to with the one that
    // the host's newest receipt names, and makes the whole change where they differ.
    private static void K2P2OneFunctionFollowsTheHost()
    {
        const string before = @"C:\solves\before";
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); var changes = new List<string?>(); life.Changed = () => changes.Add(life.Open.Folder);
        bool Follows(out string? words) => life.Follows(host.Receipts(), out words);
        Check(!Follows(out string? why) && why == null, "no receipt is a switch"); host.Says(); Check(!Follows(out why), "a command of the open solve is a switch"); Equal(changes.Count, 0);
        // Another session, the same one opened anew, and the same opening with the other puzzle.
        host.Opens(before, "sb"); Check(Follows(out why) && why == null, "the window stays with the solve that the host left"); Sequence(changes, new[] { before }); Equal((life.Open.Session, life.Open.EngineRevision), ("sb", host.Revision));
        Check(!Follows(out why), "a switch is made twice"); Equal(changes.Count, 1);
        host.Opens(before, "sb"); Check(Follows(out why), "the same solve opened anew passes for the same opening"); host.Mode = SessionLifecycle.Jumbling; host.Says(); Check(Follows(out why), "a head of the other puzzle passes for the same one"); Equal(changes.Count, 3);
        // An answer that cannot be read keeps nothing of the solve that the host has left, and says why.
        host.Opens(@"C:\solves\three", "s3"); host.RefusesStatus = "KN4:persistence.io: the folder is gone (os error 3)";
        Check(Follows(out why) && why == SessionRows.NoSession + ": the folder is gone" && !life.Open.IsOpen, "the window shows a solve that the host has left"); Equal((changes.Count, changes[^1]), (4, null)); Check(!Follows(out why), "a window without a solve follows one");
        // The next row finds the solve that is open. It was asked for without one, so it does not run in that one.
        host.RefusesStatus = null; Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press), new SolveCall(SolveEnd.Refused, SessionRows.OtherSession)); Equal((life.Open.Folder, host.Rows.Count, changes.Count), (@"C:\solves\three", 0, 5));
        // A key on its way undoes the opening while the question of a row stands: the row is not sent to the other solve.
        foreach (string row in new[] { SessionLifecycle.Reset, SessionLifecycle.New, SessionLifecycle.Practice })
        {
            (host, life) = K2P2Open(); Equal(life.Run(row, row == SessionLifecycle.Practice ? @"C:\f\fixture.json" : null, UserEvent.Key("Enter")).End, SolveEnd.Asked);
            K2P2Host moved = host; bool gone = false; host.Before = () => { if (!gone) { gone = true; moved.Opens(before, "sb"); } };
            Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Refused, SessionRows.OtherSession), row + " runs in a solve that it was not asked for"); Equal((host.Rows.Count, life.Open.Folder), (0, before));
        }
        // Each row that the host took changes the window once, when all is known of the solve that is open then.
        (host, life) = K2P2Open(); int count = 0; (string? Folder, string? Fixture, string? Recovery) seen = default; life.Changed = () => { count++; seen = (life.Open.Folder, life.Fixture, life.Recovery); };
        void Sent(string row, string? argument) { life.Run(row, argument, UserEvent.Key("Enter")); if (row != SessionLifecycle.Resume) Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched, row); }
        host.Notice = @"C:\solves\two\recovery-1"; Sent(SessionLifecycle.Resume, @"C:\solves\two"); Equal((count, seen.Folder, seen.Recovery), (1, @"C:\solves\two", @"C:\solves\two\recovery-1")); Sent(SessionLifecycle.New, null); Equal(count, 2);
        Sent(SessionLifecycle.Practice, @"C:\f\fixture.json"); Equal((count, seen.Fixture), (3, @"C:\f\fixture.json")); Sent(SessionLifecycle.Practice, null); Equal((count, seen.Fixture), (4, null));
        // A reset stays in its opening, and its marks, picks and staged words end all the same.
        SolveOpening opening = life.Open.Opening; Sent(SessionLifecycle.Reset, null); Equal((count, life.Open.Opening), (5, opening)); host.Solved = true; Sent(SessionLifecycle.Reset, null); Equal(count, 6);
        Check(!life.Follows(host.Receipts(), out why), "the window's own switch is made again from its receipt"); Equal(count, 6);
        // A measured run never switches.
        var measured = new SessionLifecycle(host, null) { Runs = "run", Changed = () => count++ }; host.Opens(before, "sb"); Check(!measured.Follows(host.Receipts(), out why), "a measured run follows a switch"); Equal(count, 6);
        // The window makes the change where the comparison finds it, and keeps no flag to make it later.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(Regex.IsMatch(adapter, @"lifecycle\.Changed = \(\) => Switched\(seat, lifecycle\);") && adapter.IndexOf("lifecycle.Changed = ", StringComparison.Ordinal) < adapter.IndexOf("lifecycle.Start()", StringComparison.Ordinal), "a change of the solve does not change the window at once");
        Check(!adapter.Contains("_opened", StringComparison.Ordinal) && !adapter.Contains("public void Step(", StringComparison.Ordinal), "the adapter keeps a switch to be served later");
        Check(Regex.IsMatch(adapter, @"private void Switched\(AdapterSeat seat, SessionLifecycle lifecycle\)\s*\{\s*Clear\(seat, lifecycle\);\s*seat\.Switched\(lifecycle\.Open\.EngineRevision\);\s*\}"), "the earlier solve's marks and picks stand while the shell takes the next one over");
    }

    // Read 2, P2-02, -04 and -07: where the shell asks that function. First in every frame and for every input, and again
    // directly after each call that ends the keys on their way.
    private static void K2P2TheShellFollowsTheHostFirst()
    {
        string shell = Repo(K2P2Source + "Shell.cs"), results = Repo(K2P2Source + "Shell.Results.cs"), chrome = Repo(K2P2Source + "ShellChrome.cs"), grip = Repo(K2P2Source + "D02/ShellGrip.cs");
        string Body(string text, string head) => text.Split(head)[1].Split("\n    }\n")[0];
        void Order(string body, string where, params string[] calls)
        {
            int at = -1;
            foreach (string call in calls) { int next = body.IndexOf(call, at + 1, StringComparison.Ordinal); Check(next > at, where + ": not in its place: " + call); at = next; }
        }
        Order(Body(shell, "public override void _Process(double delta)"), "a frame", "FollowSolve();", "FollowFocus();", "PollKeys(library);", "FollowLocalCap(library);", "TakeReceipts();", "FollowSolve();", "D02.ShellStyle.Apply(", "D02.ShellStatus.Apply(library, _host, Drawn ? _adoptedRevision : 0);", "library.Frame(_host, out var frame);", "_picture.Submitted(frame.EngineRevision, frame.PublicationRevision);", "D02.ShellPick.Step(library, _host)");
        Order(Body(shell, "public override void _Input(InputEvent @event)"), "an input", "FollowSolve();", "_chrome?.SawInput(@event);", "bool menuPointer = _menuPointer = contextMenuOpen || _contextMenuPress;", "menuPointer |= !OfOpenSolve(@event);", "FollowGripInput(@event, menuPointer);", "FollowViewDrag(@event)", "D02.ShellPick.Click(");
        Order(Body(shell, "private void PollKeys(HostLibrary library)"), "a key's answer", "if (library.KeyPoll(_host, out var answer) != HostLibrary.Ok)", "FollowSolve();", "FollowSolve();", "if (answer.Ticket == 0) break;", "Answered(library, answer);");
        Order(Body(shell, "private void SendTurn(Magic600.Chrome.MotionKey key, bool staticMotion)"), "a key", "library.KeyPost(", "_posted[ticket] = ", "FollowSolve();");
        Check(results.Contains("void ISessionHost.SettleKeys() => ((ISessionHost)this).Prepare();", StringComparison.Ordinal), "the keys end in two ways");
        Order(Body(results, "string? ISessionHost.Prepare()"), "the keys' end", "library.KeyDrain(_host)", "PollKeys(library);", "FollowSolve();", "PollKeys(library);", "TakeReceipts();");
        Order(Body(results, "ISessionHost.Invoke(string row, string args)"), "a row", "SettleKeys();", "SessionRows.OtherSession", "library.Invoke(_host", "FollowSolve();");
        Order(Body(results, "internal string? TakeReceipts()"), "the receipts", "library.Receipts(_host, feed.Latest, out var latest)", "if (ShellAdapters.Lifecycle.Follows(answer) || ShellAdapters.Lifecycle.Unread is not null)", "feed.Take(answer)");
        Order(Body(results, "ISessionHost.Cancel(SessionJob job)"), "a job's stop", "library.CancelJob(", "library.Answer(_host)", "FollowSolve();");
        Order(Body(chrome, "        void ExecuteAt(string command, string? argument, Vector2? pointer, UserEvent? asked = null)").Split("// The console's echo of a call")[0], "a row of the frame", "FlushMotion();", "turns?.FollowSolve() == true", "SessionRows.OtherSession", "if (gated(command, argument) is { } why)", "switch (command)", "turns?.FollowSolve();");
        Order(Body(grip, "internal static void Connect("), "the grip", "library.GripReport(host)", "library.Answer(host)", "if (follow())", "Model.Set(");
        // A row and the radial take the grip the same way: the report first, and the grip only in the solve that was asked in.
        Order(Body(grip, "private static string? Request("), "a grip's row", "Report(library)", "if (refused != null) return refused;", "return Take(library, cap, frame);");
        Check(grip.Contains("Report(library).Refused ?? Take(library, cap, frame)", StringComparison.Ordinal), "the radial takes the grip without asking whose solve it is");
        Order(Body(grip, "private static (string Told, string? Refused) Report("), "a grip's report", "library.GripReport(_host)", "library.Answer(_host)", "_follow() ? SessionRows.OtherSession");
        Order(Body(grip, "private static string? Take("), "taking a grip", "library.GripSet(_host", "library.Answer(_host)", "if (_follow()) return SessionRows.OtherSession;", "Model.Set(");
        // No other call that ends the keys goes unfollowed: the ones that read its answer are the only ones before that. The
        // repair preview makes its own inside a row or a step of the shell, and each of those follows it. The end of the session
        // leaves none to follow.
        int ends = 0;
        foreach (string file in Directory.GetFiles(Path.Combine(Root, "renderer/shell/project"), "*.cs", SearchOption.AllDirectories).Where(f => !Regex.IsMatch(f, @"[\\/](obj|bin|\.godot)[\\/]") && Path.GetFileName(f) is var name && !name.StartsWith("HostLibrary", StringComparison.Ordinal) && name != "ShellPreview.cs"))
        {
            string code = File.ReadAllText(file).Replace("\r\n", "\n");
            foreach (Match call in Regex.Matches(code, @"\.(KeyPost|KeyPoll|KeyDrain|KeyDown|Invoke|InvokeOn|RegisterRow|Palette|TakeJob|FinishJob|SetDraftWord|GripReport|GripSet|SetFocus|CancelJob|BuildPreview|OverlayOpen|OverlayState|OverlayShown|OverlayLay|OverlayPreview|OverlayUndo|OverlayCommit)\((_?host|Context\.HostHandle)\b"))
            {
                ends++; string then = code.Substring(call.Index, Math.Min(640, code.Length - call.Index)).Split("\n    }\n")[0];
                Check(Regex.IsMatch(then, @"\b_?[Ff]ollow(Solve)?\(\)"), Path.GetFileName(file) + " does not follow the host after " + call.Value);
            }
        }
        Check(ends >= 15, "the calls that end the keys are not found: " + ends);
        Order(Body(shell, "public override void _Process(double delta)"), "the preview's step", "repairPreview?.Tick();", "FollowSolve();", "library.Frame(_host, out var frame);", "repairPreview?.Follow();", "FollowSolve();");
        // What the picture still shows of the earlier solve belongs to no one: nothing is bound, drawn or picked for the next
        // one before its own first frame.
        Check(Regex.IsMatch(shell, @"if \(Drawn\)\s*if \(D02\.ShellJumble\.On && _session && _adoptedRevision != _boundRevision\)") && shell.Contains("_boundRevision = Drawn ? _adoptedRevision : null;", StringComparison.Ordinal), "a head of the earlier solve is bound to this one");
        Check(results.Contains("private bool Drawn => _session && (!ShellAdapters.Lifecycle.Durable || _picture.Of(_openRevision));", StringComparison.Ordinal), "a measured run waits for a picture, or a solve does not");
        // A press, a drag and a menu of the earlier solve end with it.
        string switched = Body(results, "private void Switched(ulong revision)");
        foreach (string call in new[] { "_gripPress = null;", "_viewDrag.Release();", "GetViewport().GuiCancelDrag();", "menu.Close();" }) Check(switched.Contains(call, StringComparison.Ordinal), "a switch goes on with " + call);
        // The close: every key's end is known before the solver is asked about the solve and its texts, and again before the
        // worker takes the host. A test's own quit goes the same way.
        string begin = shell.Split("private void BeginClose()")[1].Split("private void FinishClose(bool answered)")[0];
        Order(begin, "the close", "if (ShellAdapters.Lifecycle.Durable)", "EndKeys(durable);", "ShellAdapters.Services.Leaves(BeginClose)", "HideWindow();", "EndKeys(library);", "Closing(library, _host)", "_session = false;", "System.Threading.Tasks.Task.Run(");
        Order(Body(shell, "private void CloseSession()"), "a quit", "EndKeys(library);", "Closing(library, _host)", "_session = false;", "library.CloseSession(");
        Order(Body(shell, "private void EndKeys(HostLibrary library)"), "the keys' end at a close", "library.KeyDrain(_host)", "FollowSolve();", "PollKeys(library);");
    }

    // Read 2, P2-02: a close whose keys undid an opening. The solve that is closed is the one that the host has then: its own
    // folder and its own copy are told, and the question stands until it is answered.
    private static void K2P2ACloseTellsOfTheSolveThatWasOpen()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(@"C:\solves\a"); host.Notice = @"C:\solves\b\recovery-1"; life.Run(SessionLifecycle.Resume, @"C:\solves\b", K2P2Press); Equal(life.Recovery, @"C:\solves\b\recovery-1");
        host.Opens(@"C:\solves\a", "s0"); Check(life.Follows(host.Receipts(), out _), "the close asks about the solve that the host has left");
        int changed = 0; life.Changed = () => changed++;
        SolveQuestion told = life.Closed(false, true, "the durable solve differs from the open solve", "")!; Equal(told.Lines[^1], @"Solve folder: C:\solves\a", "a failed close names the solve that was left"); Equal((changed, life.Open.Folder), (0, @"C:\solves\a"));
        // Not whole and not open any more: the window has no solve, and it is told of the one that went.
        life.Follow(); host.Notice = @"C:\solves\a\recovery-2"; life.Run(SessionLifecycle.Resume, @"C:\solves\a", K2P2Press); changed = 0;
        told = life.Closed(true, false, "", """{"whole":false,"reason":"the journal could not be written"}""")!; Equal(told.Lines[^1], @"Recovery copy: C:\solves\a\recovery-2"); Equal((changed, life.Open.IsOpen), (1, false), "the window keeps a solve that closed badly");
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), tells = adapter.Split("public bool Tells(")[1].Split("\n    }")[0];
        Check(tells.Contains("sheet.Ask(question);", StringComparison.Ordinal) && !tells.Contains("Switched(", StringComparison.Ordinal) && !tells.Contains("Clear(", StringComparison.Ordinal), "the change of a bad close has a way of its own, or its question goes with the change");
    }

    // The host went over to another solve, and the window could not read it. The window has none then. It says why and asks again,
    // at most once in each frame, until it has the solve that the host has.
    private static void K2P2AnUnreadSolveIsFollowedLater()
    {
        const string three = @"C:\solves\three", gone = "KN4:persistence.io: the folder is gone (os error 3)", said = SessionRows.NoSession + ": the folder is gone";
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); ulong frame = 1; int reads = 0, changes = 0; life.Frame = () => frame; life.Changed = () => changes++; host.Before = () => reads++;
        host.Opens(three, "s3"); host.RefusesStatus = gone;
        Check(life.Follows(host.Receipts(), out string? why), "the window stays with the solve that the host left"); Equal((life.Open.IsOpen, changes, reads), (false, 1, 1)); Check(!life.Follows(null, out _) && reads == 1, "a frame asks twice");
        // The second read is one of the next frame, and it needs no new receipt.
        frame++; host.RefusesStatus = null; Check(life.Follows(null, out string? then), "the window never follows the host again"); Equal((life.Open.Folder, life.Open.Session, changes, reads), (three, "s3", 2, 2)); Equal((why, then, life.Unread), (said, (string?)null, (string?)null), "the window does not say that it follows no solve");
        frame++; Check(!life.Follows(null, out _) && !life.Follows(host.Receipts(), out _) && reads == 2, "the change is made twice, or a solve that is read is asked for");
        // It fails for good: one read in each frame, and one change. The rows of a solve say why, and the solver can leave.
        host.Opens(@"C:\solves\four", "s4"); host.RefusesStatus = gone; (changes, reads) = (0, 0); Check(life.Follows(host.Receipts(), out _), "the next switch");
        for (int n = 1; n <= 20; n++) { frame++; Check(!life.Follows(null, out why) && why == said && !life.Follows(null, out _), "a solve that does not read is followed"); Equal((changes, reads, life.Unread), (1, 1 + n, said)); }
        Equal((life.Reason(SessionLifecycle.Reset, null), life.Reason(SessionLifecycle.Practice, "f.json"), life.Reason(SessionLifecycle.New, null), life.Reason(SessionLifecycle.Resume, three)), (said, said, null, null)); Equal((life.Reason(SessionLifecycle.Exit, null), life.Run(SessionLifecycle.Exit, null, K2P2Press)), ((string?)null, new SolveCall(SolveEnd.Leaves)), "the solver cannot leave");
        // Another try does not take a standing question away. The solve that comes does, since the question was asked without it.
        Equal(life.Run(SessionLifecycle.New, null, K2P2Press).End, SolveEnd.Asked); frame++; life.Follows(null, out _); Check(life.Question != null, "a try takes the solver's question away"); frame++; host.RefusesStatus = null; Check(life.Follows(null, out _) && life.Question == null, "a question that was asked without a solve stands in one"); Equal(host.Rows.Count, 0);
        // A row that opens a solve ends it, and so does the end of the host.
        foreach (bool row in new[] { true, false })
        {
            host.Opens(three, "s3"); host.RefusesStatus = gone; frame++; Check(life.Follows(host.Receipts(), out _) && life.Unread != null, "a switch"); if (row) Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press).End, SolveEnd.Switched); else life.LetGo(); Equal((life.Unread, life.Open.IsOpen), ((string?)null, row));
        }
        // The window asks first in every frame and needs no session for it. No receipt of the solve that did not read is taken: its
        // opening is there when the window has it.
        string results = Repo(K2P2Source + "Shell.Results.cs"), adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), follows = adapter.Split("public bool Follows(string? receipts)")[1].Split("\n    }")[0];
        Check(Regex.IsMatch(results, @"internal bool FollowSolve\(\)\s*\{\s*(//[^\n]*\n\s*)*if \(ShellAdapters\.Lifecycle\.Unread is not null\)\s*\{\s*return ShellAdapters\.Lifecycle\.Follows\(null\);\s*\}\s*if \(!_session \|\|"), "a window without a session does not ask again");
        Check(Regex.IsMatch(results, @"if \(ShellAdapters\.Lifecycle\.Follows\(answer\) \|\| ShellAdapters\.Lifecycle\.Unread is not null\)\s*\{\s*return null;"), "the feed takes the receipts of a solve that the window does not have");
        Check(adapter.Contains("Frame = Engine.GetProcessFrames", StringComparison.Ordinal) && Regex.IsMatch(follows, @"if \(why is not null && \(switched \|\| seat\.Frame\.Message is null\)\)\s*\{\s*seat\.Frame\.Say\(why, true\);"), "the line goes while the window follows no solve");
        SessionFeed feed = K2P1Feed(); var left = new K2P1Session(); feed.Take(left.Open()); string step = left.Twist(3, 5); K2P1Session next = left.Next("s2"); feed.End(); feed.Take(step); feed.Take(next.Open()); Equal((feed.Last!.Opens, feed.Moves.Entries.Count, feed.Shows(next.Revision)), (true, 0, (ulong?)next.Revision), "the solve that was read later begins with another history");
    }

    // Read 2, P2-04 and P2-07: until the open solve's first frame the picture is the earlier one's. No marks are sent for it
    // and no press, motion or release on it reaches the open solve; nor does the release of a press that the earlier one had.
    private static void K2P2ThePictureOfTheEarlierSolveTakesNothing()
    {
        const long left = 1, right = 2; var picture = new SolvePicture(); Check(!picture.Of(7) && !picture.Takes(left, true, 7) && !picture.Takes(left, false, 7), "a press before any frame picks");
        picture.Submitted(7, 7); Check(picture.Of(7) && picture.Takes(left, true, 7) && picture.Takes(left, false, 7), "a click on the open solve picks nothing"); Check(!picture.Of(0), "a window without a solve takes its picture's presses");
        // The opening undo: the solve that is open again draws from revision 9. The host's labels come before its picture.
        Check(picture.Takes(left, true, 7), "the press"); Check(!picture.Of(9), "the marks of one solve go to the picture of another");
        Check(!picture.Takes(left, false, 9), "a press in one solve is a click in the next"); Check(!picture.Takes(left, true, 9), "a press on the earlier picture starts a drag"); picture.Submitted(9, 8); Check(!picture.Of(9), "labels without their picture count as drawn");
        Check(picture.Takes(right, true, 7), "the press of another button"); picture.Submitted(9, 9); Check(picture.Of(9), "the open solve is drawn and has no marks");
        Check(!picture.Takes(left, false, 9), "a press on the earlier picture is a click on this one"); Check(!picture.Takes(right, false, 9), "a press in one solve opens a menu in the next"); Check(picture.Takes(left, true, 9) && picture.Takes(left, false, 9), "the open solve takes no click"); Check(!picture.Takes(left, false, 9), "a release without its press is a click");
        string results = Repo(K2P2Source + "Shell.Results.cs");
        Check(Regex.IsMatch(results, @"private bool OfOpenSolve\(InputEvent input\) => !ShellAdapters\.Lifecycle\.Durable \|\| input switch\s*\{\s*InputEventMouseButton button => _picture\.Takes\(\(long\)button\.ButtonIndex, button\.Pressed, _openRevision\),\s*InputEventMouse => _picture\.Of\(_openRevision\),\s*_ => true,"), "the pointer's events are not asked whose picture they are on");
    }

    // P2-15: "committed" and "pending" are said of an open solve, and so is a revision. A window without one has a picture too, and
    // its frames are confirmed as ever.
    private static void K2P2CommittedNeedsAnOpenSolve()
    {
        // A start whose solve did not open.
        SessionFeed feed = K2P1Feed(); Equal((feed.Marked, feed.Shows(0)), ((PictureState?)null, (ulong?)null), "a window without a solve");
        K2P1Frame(feed, 1, 0); Equal((feed.Picture, feed.Marked, feed.Shows(0)), (PictureState.Current, (PictureState?)null, (ulong?)null), "a frame of no solve");
        // An open solve: its picture is pending until a frame of its revision was presented.
        var session = new K2P1Session(); feed.Take(session.Open()); Equal(feed.Marked, PictureState.Pending); K2P1Frame(feed, 2, 1); Equal((feed.Marked, feed.Shows(1)), (PictureState.Current, (ulong?)1), "the open solve");
        feed.Take(session.Twist(3, 5)); Equal((feed.Marked, feed.Shows(1)), (PictureState.Pending, (ulong?)1), "a commit whose picture is on its way");
        // It is left, or its close did not end whole. Its last frames come after it.
        feed.Submitted(3, 2, 2, false); feed.End(); Equal((feed.Marked, feed.Shows(1)), ((PictureState?)null, (ulong?)null), "the time between two solves");
        feed.Presented(3); K2P1Frame(feed, 4, 2); Equal((feed.Marked, feed.Shows(2)), ((PictureState?)null, (ulong?)null), "a frame that is confirmed after the close");
        // That a picture is lost is the window's own, and its row needs no solve.
        feed.Lost(); Equal((feed.Marked, feed.Why("app.reconnect", null)), (PictureState.AwaitingRecovery, null), "a lost picture"); K2P1Frame(feed, 5, 2);
        // The next solve: the revision on the screen is still the earlier one's.
        K2P1Session next = session.Next("s2"); feed.Take(next.Open()); Equal((feed.Marked, feed.Shows(2), feed.Shows(0)), (PictureState.Pending, (ulong?)null, (ulong?)0), "the revision of the solve that was left");
        K2P1Frame(feed, 6, next.Revision); Equal((feed.Marked, feed.Shows(next.Revision)), (PictureState.Current, (ulong?)next.Revision), "the next solve's picture");
        // A solve that opens over the open one: the receipts say it without an end between them.
        K2P1Session third = next.Next("s3"); feed.Take(third.Open()); Equal((feed.Marked, feed.Shows(next.Revision)), (PictureState.Pending, (ulong?)null), "a switch");
        // The window asks these two alone, and describes itself again when a solve ends or opens.
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"), describe = chrome.Split("private void Describe()")[1].Split("\n    }\n")[0], lines = chrome.Split("private void DescribeViewLines()")[1].Split("\n    }\n")[0];
        Check(!Regex.IsMatch(describe + lines, @"_shown\b|Feed\.Picture"), "a fact of the picture is said without the open solve");
        Equal(Regex.Matches(describe + lines, @"\bRevision\b").Count, 3, "the places that say the revision"); Check(chrome.Contains("private ulong? Revision => Feed.Shows(_shown);", StringComparison.Ordinal), "the revision is not the open solve's");
        Check(chrome.Contains("Feed.Closed += () => _pictureStale = true;", StringComparison.Ordinal) && chrome.Contains("Feed.Received += receipt => _pictureStale |= receipt.Opens;", StringComparison.Ordinal), "a solve that ends leaves its marks");
    }

    // The gate of the session's rows: a key that it ends first may open another solve, and the row was asked for in the one
    // before it.
    private static void K2P2ARowDoesNotRunInAnotherSolve()
    {
        SessionFeed feed = K2P1Feed(); feed.Take(new K2P1Session(3, 5).Open()); var host = new K2P2Gate(); var gate = new SessionGate(LabRegistry(), feed, host);
        Equal(gate.Run(SessionRows.Undo, null, K2P2Press, (_, _) => null), null); Sequence(host.Calls, new[] { "settle", SessionRows.Undo }); host.Calls.Clear(); host.Settles = () => host.Opening++;
        foreach (string row in new[] { SessionRows.Undo, SessionRows.Redo, SessionRows.Stop }) Equal(gate.Run(row, null, K2P2Press, (_, _) => null), SessionRows.OtherSession, row + " runs in a solve that it was not asked for");
        Sequence(host.Calls, new[] { "settle", "settle", "settle" }); Check(Repo("renderer/bridge/host/src/lifecycle.rs").Contains(SessionRows.OtherSession, StringComparison.Ordinal), "the host does not say: " + SessionRows.OtherSession);
    }

    private sealed class K2P2Gate : ISessionHost
    {
        public readonly List<string> Calls = new(); public Action? Settles;
        public ulong Opening { get; set; } = 7;
        public bool Open => true;
        public void SettleKeys() { Calls.Add("settle"); Settles?.Invoke(); }
        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args) { Calls.Add(row); return (true, 0, null); }
        public (bool Taken, bool Ended, string? Why) Cancel(SessionJob job) => (true, true, null);
        public void Read() { }
        public string? Recover() => null;
    }

    // The window's own runtime and the host's command layer, as EditorPanel gives them to SolveRuns. The layer answers for the
    // jobs that it still has (lib.rs m6h_finish_job: the job's receipt, or null). A key on its way takes effect before the
    // next call that ends the keys.
    private sealed class K2P2Lane : IRunLane
    {
        public SolveOpening Open = new("s0", "1", SessionLifecycle.Standard); public readonly Queue<ulong> Queued = new(); public readonly HashSet<ulong> Live = new();
        public readonly Dictionary<ulong, RunEnd> Ends = new(); public readonly List<string> Calls = new(), Shown = new(); public Action? Key; public Func<ulong, (bool, string)>? Answers;
        private ulong tickets;
        public void Job(ulong job) { Queued.Enqueue(job); Live.Add(job); }
        // The host leaves the solve: its jobs end there, each with its receipt.
        public void Switch(string session, string epoch) { Open = new(session, epoch, SessionLifecycle.Standard); Queued.Clear(); Live.Clear(); }
        private void Keys() { Action? key = Key; Key = null; key?.Invoke(); }
        public SolveOpening Settled() { Keys(); return Open; }
        public (ulong Job, string Text) Take() { Keys(); return Queued.TryDequeue(out ulong job) ? (job, "job " + job) : (0, "null"); }
        public (bool Taken, ulong Ticket, string Why) Begin(string job) { Calls.Add("run " + job); return job == "job 13" ? (false, 0, "no runtime") : (true, ++tickets, ""); }
        public RunEnd? End(ulong ticket) => Ends.Remove(ticket, out RunEnd? end) ? end : null;
        public (bool Taken, string Receipt) Finish(ulong job, RunEnd end)
        {
            Keys(); Calls.Add("finish " + job); if (Answers is { } answers) return answers(job);
            return (true, Live.Remove(job) ? Receipt(job, end.Code.Length == 0 ? "completed" : "failed", end.Code, end.Detail) : "null");
        }
        public void Show(ulong job, RunEnd end) => Shown.Add(end.Code.Length == 0 ? job + " " + end.Output : job + " " + end.Code + " " + end.Detail);
        public static string Receipt(ulong job, string status, string code = "", string detail = "") =>
            JsonSerializer.Serialize(new { command = "c", request = "r", job, status = code.Length == 0 ? (object)new { name = status } : new { name = status, error = new { code, detail } } });
        public static readonly RunEnd Word = new("word[1]", "", "", "{}"), Failed = new("", "EV1:run.failed", "no", "{}");
    }

    // Read 2, P2-10: a run belongs to the opening that gave its job. The end of an earlier one's says nothing and installs no
    // word, however late the switch is seen, and only the host's receipt of that job lets a word through.
    private static void K2P2ARunEndsForItsOwnSolveOnly()
    {
        (SolveRuns Runs, K2P2Lane Lane) Begun() { var made = (Runs: new SolveRuns(), Lane: new K2P2Lane()); made.Lane.Job(5); made.Runs.Step(made.Lane); Equal(made.Runs.Count, 1); made.Lane.Calls.Clear(); return made; }
        (SolveRuns runs, K2P2Lane lane) = Begun(); runs.Step(lane); Equal((lane.Calls.Count, runs.Count), (0, 1)); lane.Ends[1] = K2P2Lane.Word; runs.Step(lane); Sequence(lane.Calls, new[] { "finish 5" }); Sequence(lane.Shown, new[] { "5 word[1]" }); Equal(runs.Count, 0);
        (runs, lane) = Begun(); lane.Ends[1] = K2P2Lane.Failed; runs.Step(lane); Sequence(lane.Shown, new[] { "5 EV1:run.failed no" });
        // The solve was left before the run ended; or a key that leaves it is ended by the take of the next job, or by the end
        // of this one.
        void Leaves(K2P2Lane of) => of.Switch("sb", "9");
        (runs, lane) = Begun(); Leaves(lane); lane.Ends[1] = K2P2Lane.Word; runs.Step(lane); Equal((lane.Calls.Count, lane.Shown.Count, runs.Count), (0, 0, 0), "the word of an earlier solve's run is given to this one");
        (runs, lane) = Begun(); K2P2Lane taken = lane; lane.Key = () => Leaves(taken); lane.Ends[1] = K2P2Lane.Word; runs.Step(lane); Equal((lane.Calls.Count, lane.Shown.Count, runs.Count), (0, 0, 0), "a switch on the way of the take lets the word through");
        (runs, lane) = Begun(); K2P2Lane late = lane; lane.Job(6); lane.Key = () => { Leaves(late); late.Job(21); }; lane.Ends[1] = K2P2Lane.Word; runs.Step(lane); Sequence(lane.Calls, new[] { "run job 21" }); lane.Ends[2] = K2P2Lane.Word; runs.Step(lane); Sequence(lane.Shown, new[] { "21 word[1]" });
        // The number of the job may come again in the next opening: its receipt is that one's, not this run's.
        (runs, lane) = Begun(); Leaves(lane); lane.Live.Add(5); lane.Ends[1] = K2P2Lane.Word; runs.Step(lane); Equal((lane.Calls.Count, lane.Shown.Count), (0, 0), "a run ends a job of another solve");
        // The head may change its puzzle in one opening. The host still has the job then, or says that it has not.
        (runs, lane) = Begun(); lane.Open = lane.Open with { Puzzle = SessionLifecycle.Jumbling }; lane.Ends[1] = K2P2Lane.Word; runs.Step(lane); Sequence(lane.Calls, new[] { "finish 5" }, "a job of the open session is left without its end"); Sequence(lane.Shown, new[] { "5 word[1]" });
        // A receipt that is missing, refused, of another job or of a run that the host did not take for completed.
        foreach (var (what, answer, shown) in new[] { ("missing", (true, "null"), null), ("refused", (false, ""), null), ("of another job", (true, K2P2Lane.Receipt(6, "completed")), null), ("cancelled", (true, K2P2Lane.Receipt(5, "cancelled")), null), ("of an output that was not taken", (true, K2P2Lane.Receipt(5, "failed", "KN5:input.output", "too long")), "5 KN5:input.output too long") })
        {
            (runs, lane) = Begun(); lane.Answers = _ => answer; lane.Ends[1] = K2P2Lane.Word; runs.Step(lane); Equal(string.Join("|", lane.Shown), shown ?? "", "a receipt that is " + what + " installs the word"); Equal(runs.Count, 0);
        }
        // A job that no runtime takes is ended at once.
        (runs, lane) = (new SolveRuns(), new K2P2Lane()); lane.Job(13); lane.Job(14); runs.Step(lane); Sequence(lane.Calls, new[] { "run job 13", "finish 13", "run job 14" }); Equal(runs.Count, 1);
        // The panel: the library's and the host's calls are that lane's, each followed at once, and the draft comes only from Show.
        string panel = Repo(K2P2Source + "Editor/EditorPanel.cs"), pump = panel.Split("private void Pump()")[1].Split("private void Shown(")[0];
        Check(Regex.IsMatch(pump, @"_runs\.Step\(this\);") && Regex.IsMatch(pump, @"host\.TakeJob\([^;]*;\s*var text = [^;]*;\s*Follow\(\);"), "the panel takes a job without following the host"); Equal(Regex.Matches(panel, @"\.SetDraftWord\(").Count, 1);
        foreach (string call in new[] { "SetFocus(", "Palette(Context", "RegisterRow(", "SetDraftWord(" }) Check(Regex.IsMatch(panel, Regex.Escape(call) + @"[^\n]*(?:\n[^\n]*){0,8}?Follow\(\)"), "the panel does not follow the host after " + call);
        // A row of the panel's list goes through the gate, whose own call follows the host, and for the solve that the list is of.
        Check(!panel.Contains(".Invoke(Context", StringComparison.Ordinal) && Regex.IsMatch(panel, @"var asked = Open;\s*if \(Settle\(\) != asked\)\s*\{\s*Say\(\$""\{row\}: \{SessionRows\.OtherSession\}""\);\s*return;\s*\}[^;]*var call = ShellAdapters\.Services\.Invoke\(row\);"), "a row of the panel goes round the gate, or into another solve");
    }

    // Read 2, P2-11: a reset runs in the open session. What the host keeps then, the shell keeps: the runs of its jobs, whose
    // end the host judges, and the rows that are registered there.
    private static void K2P2AResetKeepsWhatTheHostKeeps()
    {
        foreach (bool solved in new[] { true, false })
        {
            (K2P2Host host, SessionLifecycle life) = K2P2Open(); host.Solved = solved; var runs = new SolveRuns(); var rows = new SolveRows(); var lane = new K2P2Lane { Open = life.Open.Opening }; string when = solved ? "a head that is solved" : "a head that moved";
            rows.In(life.Open.Opening); Check(rows.Add("tool.mine.shown") && !rows.Add("tool.mine.shown"), "the row is not registered once"); lane.Job(5); runs.Step(lane);
            life.Changed = () => { rows.In(life.Open.Opening); lane.Open = life.Open.Opening; };
            life.Run(SessionLifecycle.Reset, null, UserEvent.Key("Enter")); Equal(life.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched);
            // The host ends the running job only where the head moves (layer.rs end_revision); then it has no job to finish.
            if (!solved) lane.Live.Clear();
            Equal((runs.Count, rows.Count), (1, 1), "a reset of " + when + " drops what the host still has"); lane.Calls.Clear(); lane.Ends[1] = K2P2Lane.Word; runs.Step(lane);
            Sequence(lane.Calls, new[] { "finish 5" }, "a job is left without its end after a reset of " + when); Equal(string.Join("|", lane.Shown), solved ? "5 word[1]" : ""); Equal(lane.Live.Count, 0, "the program lane stays busy");
            lane.Job(6); runs.Step(lane); lane.Ends[2] = K2P2Lane.Word; runs.Step(lane); Equal(lane.Shown[^1], "6 word[1]", "the program lane takes no job after a reset of " + when);
            // Another opening has neither.
            host.Opens(@"C:\solves\before", "sb"); Check(life.Follows(host.Receipts(), out _), "the opening is not followed"); Equal(rows.Count, 0, "the rows of another session count as registered"); Check(rows.Add("tool.mine.shown"), "the row is not registered again");
        }
        string panel = Repo(K2P2Source + "Editor/EditorPanel.cs"), forget = panel.Split("public void Forget()")[1].Split("\n    }")[0];
        Check(!forget.Contains("_runs", StringComparison.Ordinal) && forget.Contains("_registered.In(Open)", StringComparison.Ordinal), "a switch forgets runs whose jobs the host may still have");
    }

    // Read 2, P2-18: the host lists the results of every session that it had, and calls them current by their state alone. The
    // list of the open solve has its own only; the view's and the research's are no solve's.
    private static void K2P2AResultStaysWithItsOpening()
    {
        SessionFeed feed = K2P1Feed(); var a = new K2P1Session(); int sequence = 0; var listed = new List<object> { K2P1Result("view", 3), K2P1Result("research", 1) };
        void Opens(K2P1Session of) { sequence++; feed.Take(of.Open()); }
        // A job's end as the host gives it, and the row that it keeps of it: the same digest and state in every solve.
        void Ends(K2P1Session of, int job)
        {
            sequence++; feed.Take(of.Did("protection.orbit.set", null, moves: false, source: "job", job: (ulong)job).Replace("\"result\":null", "\"result\":{\"type\":\"report\",\"digest\":\"d\"}", StringComparison.Ordinal));
            listed.Add(new { owner = "session", job, command = "c" + sequence, request = "r", row = "protection.orbit.set", type = "report", digest = "d", state_digest = "s", stale = false, dropped = false });
        }
        string Results() { feed.Jobs.Take(K2P1Jobs(Array.Empty<object>(), listed.ToArray())); return string.Join(" ", feed.Jobs.Results.Select(r => r.Owner + ":" + r.Job)); }
        Opens(a); Ends(a, 5); Equal(Results(), "view:3 research:1 session:5"); K2P1Session b = a.Next("s2"); Opens(b); Equal(Results(), "view:3 research:1", "the results of the solve that was left are listed as this one's");
        Ends(b, 6); Equal(Results(), "view:3 research:1 session:6"); K2P1Session again = b.Next("s1"); Opens(again); Equal(Results(), "view:3 research:1", "a later opening of the same solve has the results of an earlier one");
        Ends(again, 5); Equal(Results(), "view:3 research:1 session:5"); Equal(feed.Jobs.Results[^1].Command, "c" + sequence, "a result of an earlier opening with the same job number is listed");
    }

    // Read 2, P2-12, at the join: an unsaved text has one source over a close and an opening, the log that the exit writes in the call that
    // compares the texts with what the window showed. The tabs of workspace.json bring none back: the window writes and reads none there.
    // So each text comes back exactly once and byte for byte, however often the solve is closed.
    private static void K2P2AnUnsavedTextComesBackOnce()
    {
        const string typed = "let s = \"\u00e9 \ud835\udd4f \u4e2d\";\r\nlet t = 2;\r\n\tlast line without an end ", changed = "\ufefflet a = 2;\n\n"; byte[] Bytes(string text) => System.Text.Encoding.UTF8.GetBytes(text);
        var window = new K2P2Window(); K2P3Host docs = window.Docs; string untitled = window.Text(typed); docs.Opened("a.6cs", "old a"); docs.Put("solves/a.6cs", changed); docs.Opened("clean.6cs", "clean"); Equal(window.Asks(SessionLifecycle.Exit, null).End, SolveEnd.Leaves);
        for (int round = 1; round <= 3; round++)
        {
            Equal(docs.Leaves(), "", "the session does not keep the texts"); IReadOnlyList<(string Id, string Kind, byte[] Bytes)> log = docs.Exited;
            // The program starts again, with a host and a window that know nothing but the solve's folder.
            docs = new K2P3Host(log: log); string when = " in start " + round;
            Sequence(docs.Set.Documents.Skip(1).Select(document => document.Id).Order(StringComparer.Ordinal), new[] { "solves/a.6cs", untitled }.Order(StringComparer.Ordinal), "a text comes back twice or not at all" + when); Sequence(docs.Services.Back.Order(StringComparer.Ordinal), new[] { "solves/a.6cs", untitled }.Order(StringComparer.Ordinal));
            foreach (var (id, text) in new[] { (untitled, typed), ("solves/a.6cs", changed) }) { Check(docs.Docs[id].Bytes.SequenceEqual(Bytes(text)), id + " has other bytes" + when); Equal(docs.Doc(id).Held!.Text, text, id + when); Check(docs.Doc(id).Dirty, id + " passes for saved" + when); }
        }
        Equal(docs.Disk.Raw.Count, 0, "the way back writes a file of the solver's");
        // The other place where such a text could stand: the lifecycle opens a solve whose workspace.json has the same one, and shows it
        // to nobody. No part of the window writes that file's inventory.
        var host = new K2P2Host { Stored = JsonSerializer.Serialize(new { active = untitled, tabs = new[] { new { id = untitled, text = typed, dirty = true, file = (string?)null, saved = (string?)null } }, preferences = new { }, start_actions = Array.Empty<string>() }) }; var life = new SessionLifecycle(host, null) { Named = @"C:\solves\one", Texts = () => docs.Solve };
        docs = new K2P3Host(log: docs.Exited); docs.Leaves(); docs = new K2P3Host(log: docs.Exited); int count = docs.Set.Documents.Count; Equal(life.Follow(), null); Equal(docs.Solve.Read().Unsaved.Count, count - 1); Check(!host.Stored.Contains("clean", StringComparison.Ordinal), "the tabs are written");
        foreach (string file in Directory.GetFiles(Path.Combine(Root, K2P2Source), "*.cs", SearchOption.AllDirectories).Where(file => !Regex.IsMatch(file, @"[\\/](obj|bin|\.godot)[\\/]")))
        {
            string code = File.ReadAllText(file); Equal(Regex.Matches(code, @"\bSessionInventory\(").Count, Path.GetFileName(file) == "HostLibrary.Lifecycle.cs" ? 1 : 0, Path.GetFileName(file) + " writes the tabs of the solve's folder");
            if (Path.GetFileName(file) is "SessionLifecycle.cs" or "ShellAdapters.Lifecycle.cs" or "SessionServices.cs" or "ShellAdapters.Services.cs") Check(!code.Contains("\"tabs\"", StringComparison.Ordinal) && !code.Contains("\"inventory\"", StringComparison.Ordinal), Path.GetFileName(file) + " reads the tabs of the solve's folder");
        }
        // The host's half: the exit takes the drafts of every unsaved document, and an opening restores them from the log.
        string rust = Repo("rust/c600-session/src/documents.rs"); Check(rust.Contains("opening of the session brings these drafts back as unsaved documents", StringComparison.Ordinal) && rust.Contains("fn exit(held: &mut impl Held)", StringComparison.Ordinal) && Repo("renderer/bridge/host/src/services.rs").Contains("documents.restore();", StringComparison.Ordinal), "the host restores no text from the log");
    }

    // Read 2, P2-13: the last look before a row leaves the solve is at every unsaved text, also at one that came while the others went.
    private static void K2P2TheLastCheckCoversEveryText()
    {
        var window = new K2P2Window(); K2P3Host docs = window.Docs; docs.Opened("a.6cs", "old a"); string id = window.Text("let a = 1;"); docs.After("invoke file.document.close", () => docs.Writes("solves/a.6cs", "newer a"));
        window.Asks(SessionLifecycle.Resume, @"C:\solves\two"); Equal(window.Yes(SessionLifecycle.Resume), new SolveCall(SolveEnd.Asked), "the solve is left with a text that nobody was asked about"); Equal((window.Closes, window.Host.Rows.Count), (1, 0)); Sequence(window.Named, new[] { ("solves/a.6cs", (string?)"newer a") });
        Equal(window.Yes(SessionLifecycle.Resume), new SolveCall(SolveEnd.Switched)); Equal((window.Closes, window.Host.Rows.Count), (2, 1)); Check(!docs.Docs.ContainsKey(id), "the first text is still there");
        // One that comes between the last look and the row: the host counts it, and the solver is asked with its reason.
        window = new K2P2Window(); docs = window.Docs; docs.Opened("a.6cs", "old a"); window.Asks(SessionLifecycle.New, null); K2P3Host late = docs; bool came = false; window.Host.Before = () => { if (!came) { came = true; late.Writes("solves/a.6cs", "newer a"); } };
        Equal(window.Yes(SessionLifecycle.New), new SolveCall(SolveEnd.Asked, "this session has unsaved documents (1): save or close them first")); Sequence(window.Named, new[] { ("solves/a.6cs", (string?)"newer a") }); Equal(window.Life.Open.Folder, @"C:\solves\one"); Equal(window.Yes(SessionLifecycle.New), new SolveCall(SolveEnd.Switched));
        // At a close the same: a yes is for what its question named.
        window = new K2P2Window(); docs = window.Docs; docs.Opened("a.6cs", "old a"); window.Text("let a = 1;"); docs.Jumble = true; string asks = docs.Leaves(); docs.Writes("solves/a.6cs", "newer a"); string again = docs.Decides(); Check(again != "" && again != asks && again.Contains("a.6cs", StringComparison.Ordinal), "the window closes over a text that nobody was asked about: " + again); Equal(docs.Decides(), "");
    }

    // Item 4: every way to another solve goes through one function, which clears what the earlier one left.
    private static void K2P2NothingOfTheEarlierSolveStays()
    {
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), results = Repo(K2P2Source + "Shell.Results.cs"), shell = Repo(K2P2Source + "Shell.cs");
        string clear = adapter.Split("private void Clear(AdapterSeat seat, SessionLifecycle lifecycle)")[1].Split("\n    }")[0];
        foreach (string call in new[] { "_sheet?.Close();", "ShellAdapters.Services.Switched();", "seat.Frame.Unsay();", "ShellPick.Retire();", "ShellStatus.Switched(lifecycle.Open.Folder, lifecycle.Open.PracticeOf);", "ShellCards.Clear();", "ShellGrip.Drop();", "ShellSlice.Forget();", "ShellExplore.State.Set(false);", "ShellJumble.Host?.ForgetSolve();", "ShellSession.Restart();", "ShellSession.Practice(lifecycle.Open.Practice);", "RowsE.Leave();" })
            Check(clear.Contains(call, StringComparison.Ordinal), "a switch leaves what clears with " + call);
        Equal((Regex.Matches(adapter, @"seat\.Switched\(").Count, Regex.Matches(adapter, @"(?<!\.)\bSwitched\(").Count, Regex.Matches(adapter, @"\bClear\(seat").Count), (1, 2, 1), "a switch goes round the one function");
        // P3's sheet and the decision on its question are about the solve that was left. Its documents, marks and awaited answers go with
        // the receipt of the next opening (SessionServices.Enter), and a run of the editor ends by its own opening.
        string services = Repo(K2P2Source + "ShellAdapters.Services.cs"); Check(Regex.IsMatch(services, @"public void Switched\(\)\s*\{\s*_decided = null;\s*_sheet\?\.Close\(\);\s*\}"), "a question about the earlier solve, or its answer, stands in this one");
        Check(Regex.IsMatch(services, @"public void Detach\(\)\s*\{\s*\(_seat, _gate, _losses, _services, Solve\) = \(null, null, null, null, null\);\s*\(_sheet, _decided\) = \(null, null\);"), "the services keep something of an ended host");
        string switched = results.Split("private void Switched(ulong revision)")[1].Split("\n    }")[0];
        foreach (string call in new[] { "repairPreview?.Forget();", "_posted.Clear();", "ShellMotion.Forget();", "_editor?.Forget();", "_boundRevision = null;", "Feed.End();" }) Check(switched.Contains(call, StringComparison.Ordinal), "the shell's switch keeps what goes with " + call);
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
        var local = new LocalCap(); local.Follow(7, true); local.Follow(null, true); Equal(local.Shown, 7);
        // Read 1, P2-08: at once, since a solve in the same state changes neither the naming nor the binding.
        local.Forget(); Equal(local.Shown, LocalCap.Default, "Local draws the cap that the earlier solve named"); local.Follow(null, false); local.Forget(); Equal(local.Shown, null, "Local draws with no state bound");
        string cards = Repo(K2P2Source + "D02/ShellCards.cs"), clear = cards.Split("public static void Clear()")[1].Split("\n    }")[0];
        foreach (string call in new[] { "cards._locations.Clear();", "cards._cards.ClearReference();", "cards._cards.UnpinAll();", "cards._panel.Refresh();" }) Check(clear.Contains(call, StringComparison.Ordinal), "the cards keep what goes with " + call);
        Check(cards.Contains("_shown = this;", StringComparison.Ordinal), "no cards are cleared");
        Check(Repo(K2P2Source + "D02/ShellSession.cs").Contains("internal static void Restart() => timer.Restart(Now());", StringComparison.Ordinal), "the timer that is shown is not started again");
    }

    // Read 1, P2-04: two solves with marks of their own. What is drawn and what holds a repair back read the open solve's only;
    // a practice copy starts with none, and the solve it was made from has its own again on the way back.
    private static void K2P2MarksBelongToTheirSolve()
    {
        var table = StatusPatterns.Parse(Read("data/design/status-patterns.json"), new TokenSet(Design, Themes().First(), Design.Densities[0], 1));
        int identity = StatusPatterns.MarkCode(ProtectionKinds.Identity) - 1, position = StatusPatterns.MarkCode(ProtectionKinds.Position) - 1;
        var marks = new SolveMarks(4); byte[] mask = { 0, 1, 1, 1, 0, 0 };
        byte[] Bytes() => table.Encode(mask.Length, new int[5][].Select(_ => Array.Empty<int>()).ToArray(), marks.Marks.Select(set => set.ToArray()).ToArray());
        double clock = 0; var ledger = new BoundaryLedger(); var (list, steps) = RepairAt150(ledger); var stage = new RepairStage(ledger, () => true); var model = new PreviewModel { Head = () => 300 };
        var repair = new RepairPreview(stage, ledger, model, () => clock, word => PreviewFacts(1, word.Count) with { MovedMask = mask }, protectedPieces: () => marks.Marks.SelectMany(set => set), wordCommit: () => null);
        stage.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver); clock = PreviewModel.Settle + 0.1;
        void Marked(string when, params int[] pieces)
        {
            Sequence(repair.Conflicts(), pieces, when + ": the repair's conflicts"); Equal(repair.CommitRefusal(UserEvent.Key("Ctrl+Enter")), pieces.Length == 0 ? null : RepairPreview.ConflictReason(pieces.Length), when + ": the commit");
            byte[] drawn = Bytes(); Sequence(Enumerable.Range(0, mask.Length).Where(p => drawn[p] != 0), pieces, when + ": the marks that are drawn");
        }
        const string one = @"C:\solves\one", two = @"C:\solves\two", copy = @"C:\solves\practice-1";
        marks.Open(one, null); marks.Marks[identity].Add(1); marks.Marks[position].Add(2); marks.Positions.Add(70); marks.PositionsAt = 300; Marked("the first solve", 1, 2);
        marks.Open(two, null); Marked("a resume"); Equal((marks.Positions.Count, marks.PositionsAt), (0, (ulong?)null), "the watched positions go along to another solve");
        marks.Marks[identity].Add(3); marks.Marks[position].Add(1); marks.Positions.Add(71); marks.PositionsAt = 310; byte[] own = Bytes(); Marked("the second solve", 1, 3);
        marks.Open(copy, two); Marked("the practice copy"); marks.Marks[identity].Add(2); marks.Positions.Add(72); Marked("a mark in practice", 2);
        marks.Open(copy, two); Marked("a reset in practice"); marks.Marks[identity].Add(2); marks.Clear(); Marked("the marks cleared in practice");
        marks.Open(two, null); Marked("the way back", 1, 3); Check(Bytes().SequenceEqual(own), "the solve's marks come back as other kinds"); Sequence(marks.Positions, new uint[] { 71 }); Equal(marks.PositionsAt, null, "the pieces in the positions are not read again");
        marks.Open(copy, two); marks.Open(one, null); Marked("a practice copy left for another solve"); marks.Open(two, null); Marked("a solve opened anew");
        marks.Marks[identity].Add(1); marks.Open(null, null); Marked("no solve");
        string status = Repo(K2P2Source + "D02/ShellStatus.cs");
        Check(status.Contains("private static HashSet<int>[] Marks => Solve.Marks;", StringComparison.Ordinal) && status.Contains("private static HashSet<uint> Positions => Solve.Positions;", StringComparison.Ordinal), "the window's marks are not the open solve's");
        string switched = status.Split("internal static void Switched(string? folder, string? practiceOf)")[1].Split("\n    }")[0];
        foreach (string call in new[] { "Solve.Open(folder, practiceOf);", "(preparedHeld, sentHeld, heldKey, heldPositions) = (null, null, null, null);", "dirty = true;", "conflicts = new();" }) Check(switched.Contains(call, StringComparison.Ordinal), "the window draws the earlier marks: " + call);
    }

    // P2-14: the memory of Jumble's contact classes is the open solve's. Bind is what the host does at each binding: it gives
    // the domains of the bound state their classes from the memory and puts that into the setting (JumbleLegend.Reclass).
    private static void K2P2TheClassMemoryIsTheOpenSolves()
    {
        using var temp = new TestFolder();
        string Made(string name, string? kept = null) { string folder = Directory.CreateDirectory(Path.Combine(temp.Path, name)).FullName; if (kept != null) File.WriteAllText(Path.Combine(folder, SolveClasses.Name), kept); return folder; }
        string? Kept(string folder) => Path.Combine(folder, SolveClasses.Name) is var file && File.Exists(file) ? File.ReadAllText(file) : null;
        const string OfA = """{"x":4}""", OfB = """{"x":5}""";
        string a = Made("a", OfA), b = Made("b", OfB), copy = Path.Combine(temp.Path, "practice-1");
        var one = new ContactGraph(1, null, Array.Empty<(int, int, bool, bool)>()); var settings = new ChromeSettings(); var classes = new SolveClasses(settings);
        var host = new K2P2Host(); var life = new SessionLifecycle(host, @"C:\menu.json"); ContactClasses memory = classes.Open(life.Folder); life.Changed = () => memory = classes.Open(life.Folder);
        int Bind(string domain) { int found = memory.Assign(one, new[] { domain })[0]; settings.Set(JumbleTint.MemoryKey, memory.Save()); return found; }
        // A start whose solve does not open writes nowhere.
        host.Refuses = "KN4:busy.session_locked: the session is open elsewhere: in use"; life.Named = a; Equal(life.Start()!.End, SolveEnd.Refused); Bind("y"); Equal(Kept(a), OfA, "a refused start");
        // Each solve has its own memory, also of the same domain, and the one that is not open keeps every byte.
        host.Refuses = null; life.Run(SessionLifecycle.Resume, a, K2P2Press); Equal(Bind("x"), 4, "the first solve's memory"); Bind("y"); string after = Kept(a)!; Equal(after, """{"x":4,"y":1}""");
        life.Run(SessionLifecycle.Resume, b, K2P2Press); Equal((Bind("x"), Kept(a), Kept(b)), (5, after, OfB), "the next solve");
        // A practice copy is a solve of its own, and leaving it gives its solve's memory back.
        life.Run(SessionLifecycle.Practice, "level.json", K2P2Press); life.Run(SessionLifecycle.Practice, SessionLifecycle.ConfirmArgument, K2P2Press); Equal(life.Folder, copy); Made("practice-1");
        Equal((Bind("x"), Kept(copy), Kept(b)), (1, """{"x":1}""", OfB), "the practice copy");
        life.Run(SessionLifecycle.Practice, null, K2P2Press); life.Run(SessionLifecycle.Practice, SessionLifecycle.ConfirmArgument, K2P2Press); Equal((life.Folder, Bind("x"), Kept(copy)), (b, 5, """{"x":1}"""), "back in the solve");
        // A solve whose memory comes out as the earlier one's has it on disk too.
        string c = Made("c"), d = Made("d"); life.Run(SessionLifecycle.Resume, c, K2P2Press); Bind("z"); life.Run(SessionLifecycle.Resume, d, K2P2Press); Bind("z"); Equal((Kept(c), Kept(d)), ("""{"z":1}""", """{"z":1}"""), "two solves with one text");
        // The host left the solve and cannot say for which: none is open.
        host.Opens(a, "sa"); host.RefusesStatus = "KN1:io.failed: gone"; Check(life.Follows(host.Receipts(), out _), "the window stays with the solve that was left"); Bind("w"); Equal((life.Folder, Kept(a), Kept(d)), ((string?)null, after, """{"z":1}"""), "the time without a solve");
        // A measured run's session is the one that it runs, and a window whose host ended has none.
        var run = new SessionLifecycle(new K2P2Host(), null) { Runs = c }; Equal(run.Folder, c); run.LetGo(); Equal(run.Folder, null);
        // The window: a switch unbinds the earlier solve's state first, so that no domain of it gets a class in the next one's memory.
        string tint = Repo(K2P2Source + "D02/ShellTint.cs"), switched = tint.Split("internal static void Switched(string? folder)")[^1].Split("\n    }")[0], clear = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Split("private void Clear(AdapterSeat seat, SessionLifecycle lifecycle)")[1].Split("\n    }")[0];
        Check(Regex.IsMatch(switched, @"ShellJumble\.Unbind\(\);\s*host\.TakeClasses\(classes\.Open\(folder\)\);"), "the memory is taken over the earlier solve's binding"); Check(clear.Contains("D02.ShellTint.Switched(lifecycle.Folder);", StringComparison.Ordinal), "a switch leaves the memory");
        Check(tint.Contains("host.TakeClasses(_classes.Open(ShellAdapters.Lifecycle.Folder));", StringComparison.Ordinal), "the window starts with another memory than the open solve's");
        Check(Repo("tools/looklab/app/Chrome/Ui/JumbleLegend.cs").Contains("ClassMemory = memory;\n        Reclass();", StringComparison.Ordinal), "the host keeps another memory");
        // No part of the window keeps the folder that its start names: the shell and the lifecycle read it once, to open it.
        string[] readers = Directory.EnumerateFiles(Path.Combine(Root, K2P2Source), "*.cs", SearchOption.AllDirectories).Where(file => !file.Contains(".godot", StringComparison.Ordinal) && File.ReadAllText(file).Contains("\"M600_SESSION_DIR\"", StringComparison.Ordinal)).Select(file => Path.GetFileName(file)).OrderBy(name => name, StringComparer.Ordinal).ToArray();
        Sequence(readers, new[] { "Shell.cs", "ShellAdapters.Lifecycle.cs" });
    }

    // Read 1, P2-07 and P2-09: a click or a pick on its way gives nothing in the next solve, no view is picked under the
    // question, and the grip's last marks are taken away.
    private static void K2P2NoPickOrGripGoesAlong()
    {
        string pick = Repo(K2P2Source + "D02/ShellPick.cs"), retire = pick.Split("public static void Retire()")[1].Split("\n    }")[0], drop = pick.Split("public static void DropClicks()")[1].Split("\n    }")[0], step = pick.Split("Pending.RemoveAt(i);")[^1], shell = Repo(K2P2Source + "Shell.cs");
        foreach (string call in new[] { "DropClicks();", "Pending[i] = Pending[i] with { Take = null, Retired = true };", "Point(null);", "Clear();" }) Check(retire.Contains(call, StringComparison.Ordinal), "a pick of the earlier solve stays: " + call);
        // The clicks alone, for a reset of the view too: the one that waits and those on their way end, and neither the selection
        // nor the hover goes with them.
        Check(drop.Contains("_click = null;", StringComparison.Ordinal) && Regex.IsMatch(drop, @"if \(Pending\[i\]\.HoverAt is null\)\s*\{\s*Pending\[i\] = Pending\[i\] with \{ Take = null, Retired = true \};\s*\}"), "a click of the earlier solve or camera stays");
        Check(!drop.Contains("Point(", StringComparison.Ordinal) && !drop.Contains("Clear(", StringComparison.Ordinal) && !drop.Contains("_hover", StringComparison.Ordinal), "the end of the clicks takes the selection or the hover along");
        Check(!retire.Contains("Pending.Clear()", StringComparison.Ordinal) && !drop.Contains("Pending.Clear()", StringComparison.Ordinal), "the host keeps the picks that nobody reads");
        Check(Regex.IsMatch(step, @"\A\s*if \(retired\)\s*\{\s*continue;\s*\}"), "a pick of the earlier solve is given to this one");
        Check(pick.Contains("!Pending.Exists(p => p.HoverAt != null && !p.Retired)", StringComparison.Ordinal), "a pick of the earlier solve holds this one's hover back");
        Check(shell.Contains("bool contextMenuOpen = _chrome?.Frame.OpenOverlay is Magic600.Chrome.ContextMenuOverlay or SolveQuestionSheet or QuestionSheet;", StringComparison.Ordinal), "a press of the question picks the view under it");
        Check(Regex.IsMatch(Repo(K2P2Source + "D02/ShellGrip.cs"), @"public static void Drop\(\)\s*\{\s*Disconnect\(\);\s*Model\.Clear\(\);[^}]*_layer\?\.QueueRedraw\(\);\s*\}"), "the last grip stays drawn");
    }

    // What the list of the window's state found beside the read (renderer/shell/solve-state.json, checked by
    // tests/test_renderer_shell.py): each of these went along to the next solve.
    private static void K2P2WhatTheStateListFoundIsCleared()
    {
        // A key that waited for the earlier solve's sweep or answer.
        var keys = new MotionQueue { Waiting = true }; var sent = new List<MotionKey>(); Check(keys.TryQueue(new MotionKey("KeyK", "KeyK", true, false, 1), .11), "the key does not wait");
        keys.Forget(); keys.Drain(sent.Add); Equal((keys.Count, keys.Waiting, sent.Count), (0, false, 0), "a key of the earlier solve turns this one");
        // The staged repair, the picks that made it and the last refusal.
        var ledger = new BoundaryLedger(); var (list, steps) = RepairAt150(ledger); bool solving = true; var stage = new RepairStage(ledger, () => solving);
        stage.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver); Equal((stage.Records.Count, stage.Word.Spans.Count), (1, 1)); stage.Type(new Letter(1, 1), Origin.Research); Check(stage.Refusal != null, "a research word is staged");
        stage.Forget(); Equal((stage.Records.Count, stage.Word.Letters.Count, stage.Word.Spans.Count, stage.Refusal, stage.Bar), (0, 0, 0, null, ""), "the earlier solve's repair stays staged");
        // The corrections' marked set, with its preview and its check.
        NuCorrections set = Catalogue(); set.Mark(3, 2); set.Preview(); set.Check(null); set.Forget(); Equal((set.Set.Count, set.Previewed, set.Checked), (0, (NuCorrection?)null, (NuCorrectionCheck?)null), "the corrections marked for the earlier solve stay");
        // The slice's named turn and its refusal, but not its shell.
        var slice = new CutSlice(); slice.SetShell(.9); slice.Press(4, .5); slice.Release(); slice.Refuse("no"); slice.Forget(); Equal((slice.Named, slice.Previewing, slice.Refusal, slice.Shell.Max), ((NamedTwist?)null, (NamedTwist?)null, (string?)null, .9), "the slice names the earlier solve's turn");
        // The task of the level whose practice copy was left; what was passed stays.
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder); LearnLevel level = ladder.Levels.First(l => l.Fixture != null && ladder.Blocked(l.Id) == null); int changed = 0;
        ladder.Try(level.Id); ladder.Changed += () => changed++; ladder.Leave(); ladder.Leave(); Equal((ladder.OpenFixture, ladder.Selected?.Id, changed), ((LearnFixture?)null, level.Id, 1), "a level's task stands after its practice copy");
        string forget = Repo("tools/looklab/app/Chrome/Ui/JumbleHost.cs").Split("public void ForgetSolve()")[1].Split("\n    }")[0];
        foreach (string call in new[] { "Naming.Unname();", "LocalCap.Forget();", "picks.Clear();", "Stage.Forget();", "Corrections.Model?.Forget();", "FollowLocal();", "Place();" }) Check(forget.Contains(call, StringComparison.Ordinal), "the Jumble host keeps what goes with " + call);
        // The rows of the editor's panel are registered in the session that was open. Its runs name their own opening
        // (K2P2ARunEndsForItsOwnSolveOnly).
        string panel = Repo(K2P2Source + "Editor/EditorPanel.cs").Split("public void Forget()")[1].Split("\n    }")[0];
        foreach (string call in new[] { "_registered.In(Open)", "Say(_unavailable ?? string.Empty);", "RefreshPalette();", "Focus(_focused);" }) Check(panel.Contains(call, StringComparison.Ordinal), "the editor keeps what goes with " + call);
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
        Check(Regex.IsMatch(adapter, @"case SolveAsks\.Row when word == SessionLifecycle\.ConfirmWord:\s*seat\.Run\(question\.Row, SessionLifecycle\.ConfirmArgument, pressed\);\s*Practised\(lifecycle, opened\);") && Regex.IsMatch(adapter, @"if \(lifecycle\.Fixture != null\)\s*\{\s*opened\(\);\s*\}"), "the level opens without the copy");
        // Where the copy's question asks again, about unsaved texts for one, the level waits for that answer.
        Check(Regex.IsMatch(adapter, @"_practises = lifecycle\.Question is \{ Row: SessionLifecycle\.Practice \} asked && !ReferenceEquals\(asked, before\)") && Regex.IsMatch(adapter, @"else if \(lifecycle\.Question is \{ Row: SessionLifecycle\.Practice \} asked\)\s*\{\s*_practises = \(asked, opened\);"), "a level is forgotten where unsaved texts are asked about first");
    }

    // Item 3: the shell's close asks before it hides the window or ends anything, and tells a bad end before it quits.
    private static void K2P2TheWindowClosesOnlyAfterItsQuestions()
    {
        string shell = Repo(K2P2Source + "Shell.cs");
        string begin = shell.Split("private void BeginClose()")[1].Split("private void FinishClose(bool answered)")[0], finish = shell.Split("private void FinishClose(bool answered)")[1].Split("private bool TellClose(")[0];
        int holds = begin.IndexOf("if (!ShellAdapters.Services.Leaves(BeginClose))", StringComparison.Ordinal);
        // The keys of a solve end before the question, which is then about the solve that is closed. A measured run asks
        // nothing and is hidden first, as before.
        foreach (string later in new[] { "_closeBegun = true;", "HideWindow();", "EndKeys(library);", "library.CloseSession(" }) Check(holds >= 0 && begin.IndexOf(later, StringComparison.Ordinal) > holds, later + " runs before the question");
        int tells = finish.IndexOf("if (TellClose(closed))", StringComparison.Ordinal);
        Check(tells > 0 && finish.LastIndexOf("GetTree().Quit(", StringComparison.Ordinal) > tells && finish.IndexOf("GetTree().Quit(", StringComparison.Ordinal) > tells, "the shell quits before it tells");
        Check(shell.Contains("if (ControlOnClose || ShellAdapters.Lifecycle.Missing is null || ShellAdapters.Services.Missing is null)", StringComparison.Ordinal), "a window without a log closes past the question");
        Check(shell.Contains("(_log is not null || _startup is not null || ShellAdapters.Lifecycle.Durable)", StringComparison.Ordinal), "a solve's close is not checked without a log");
        string tell = shell.Split("private bool TellClose(")[1].Split("private void QuitNow()")[0];
        foreach (string back in new[] { "_closeBegun = false;", "_session = stays;", "ProcessMode = ProcessModeEnum.Inherit;", "ShowWindow(window, 5);" }) Check(tell.Contains(back, StringComparison.Ordinal), "the window does not come back: " + back);
    }

    // The host refuses to close or to leave a session with unsaved documents (K2 P3, lifecycle.rs nothing_unsaved). Every way
    // out of the window asks first; only the solver's answer drops a text, or the flag of a test that ends its own run.
    private static void K2P2AnExitWithUnsavedTextKeepsTheWindow()
    {
        // What was typed last is handed over first. That it could not be stops the exit: it is among what would be lost, by its name, and
        // the session's own texts are kept all the same.
        var window = new K2P2Window(); K2P3Host docs = window.Docs; docs.Opened("a.6cs", "old a"); string id = window.Text("let a = 1;"); docs.Show("solves/a.6cs"); var box = new K2P3Box(docs); docs.NoEdit = "the text is too long"; box.Type("typed last", false);
        string asks = docs.Leaves(); Equal(asks, "a.6cs: the text that the session did not take [copy]", "an exit with an unsaved text goes on"); Equal((docs.Leaves(), box.Text), (asks, "typed last"), "a question that was left gives the text up"); Sequence(docs.Logged, new[] { "let a = 1;" });
        Equal(docs.Decides(), ""); docs.NoEdit = null; docs.Services.Take(); Equal(docs.Leaves(), "");
        // A switch waits while the session does not have what was typed last. Then it is asked about the unsaved ones, and the host's
        // document goes only at the solver's yes.
        docs.NoEdit = "the text is too long"; box.Type("typed again", false); Equal(window.Asks(SessionLifecycle.Resume, @"C:\solves\two"), new SolveCall(SolveEnd.Refused, docs.Services.Field.Held())); Equal((window.Host.Rows.Count, box.Text), (0, "typed again")); docs.NoEdit = null; docs.Services.Take();
        Equal(window.Asks(SessionLifecycle.Resume, @"C:\solves\two").End, SolveEnd.Asked); Sequence(window.Named, new[] { (id, (string?)"let a = 1;") }); Equal((window.Host.Rows.Count, window.Closes), (0, 0)); Equal(window.Yes(SessionLifecycle.Resume).End, SolveEnd.Switched); Equal((window.Host.Rows.Count, window.Closes), (1, 1));
        // A field whose text no session took any more does not leave with a solve that the host left by itself.
        window = new K2P2Window(); docs = window.Docs; docs.Opened("a.6cs", "old a"); box = new K2P3Box(docs); docs.NoEdit = "the text is too long"; box.Type("typed last"); docs.Switch("sb"); Equal(box.Text, "typed last", "a switch that the host made drops a text that is only here"); Check(docs.Leaves().Contains("[copy]", StringComparison.Ordinal), "and nobody is asked about it");
        // The ways out: each quit of the project comes after the question, or a test's flag asked for it.
        string shell = Repo(K2P2Source + "Shell.cs"), driver = Repo(K2P2Source + "D02/ShellJumble.cs"), adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        string Body(string text, string head) => text.Split(head)[1].Split("\n    }")[0];
        var quits = Directory.EnumerateFiles(Path.Combine(Root, K2P2Source), "*.cs", SearchOption.AllDirectories).Where(file => !file.Contains(".godot", StringComparison.Ordinal))
            .Select(file => (Name: Path.GetFileName(file), Count: Regex.Matches(File.ReadAllText(file), @"\bQuit\([\w.]*\)|Environment\.Exit\(").Count)).Where(file => file.Count > 0).OrderBy(file => file.Name, StringComparer.Ordinal).ToArray();
        Sequence(quits, new[] { ("Shell.cs", 6), ("ShellAdapters.Lifecycle.cs", 1), ("ShellJumble.cs", 3) }, "a new way out of the window: ask about unsaved text first (IServicesAdapter.Leaves), then name it here");
        Check(shell.Contains("if (_exitAtFirstFrame)\n                    {\n                        GetTree().Quit();", StringComparison.Ordinal) && shell.Contains("_exitAtFirstFrame = System.Environment.GetEnvironmentVariable(\"M600_EXIT_AT_FIRST_FRAME\") == \"1\";", StringComparison.Ordinal), "a quit at the first frame needs no flag of a test");
        Check(driver.Contains("if (RunFile(\"d02-quit\") is { } quit && File.Exists(quit))\n        {\n            GetTree().Quit();", StringComparison.Ordinal), "a run's quit needs no file of its test");
        Check(Regex.IsMatch(Body(adapter, "private static void Leave(AdapterSeat seat)"), @"PropagateNotification\(\(int\)Node\.NotificationWMCloseRequest\);\s*if \(tree\.AutoAcceptQuit\)"), "the exit row goes round the window's own close");
        string failed = Body(shell, "public override void _Ready()").Split("the core did not open")[1];
        Check(Regex.IsMatch(failed, @"if \(!ShellAdapters\.Services\.Leaves\(BeginClose\)\)\s*\{\s*GetTree\(\)\.AutoAcceptQuit = false;\s*\}\s*else\s*\{\s*CloseCore\(\);"), "a failed start ends its session without the question");
        // Before the frame stands there is nothing that a question could be about, and no sheet.
        string leaves = Body(Repo(K2P2Source + "ShellAdapters.Services.cs"), "public bool Leaves(Action again)");
        Check(Regex.IsMatch(leaves, @"\A\s*\{\s*if \(_services is not \{ \} services \|\| _seat is not \{ \} seat\)\s*\{\s*return true;\s*\}") && Regex.Matches(leaves, "return true;").Count == 2 && Regex.IsMatch(leaves, @"_decided = parting;\s*again\(\);\s*\}\)\);\s*return false;\s*\z"), "a window that asks goes on all the same");
    }

    // The host refused to close the session, whichever it is: the window comes back with the reason and the session.
    private static void K2P2AnExitTheHostRefusedKeepsTheWindow()
    {
        const string why = "KN5:input.confirmation_required: this session has unsaved documents (2): save or close them first", plain = "this session has unsaved documents (2): save or close them first";
        (_, SessionLifecycle life) = K2P2Open(); SolveQuestion told = life.Closed(false, true, why, "")!;
        Equal(told.Title, "The solve did not close"); Sequence(told.Lines, new[] { plain, @"Solve folder: C:\solves\one" }); Sequence(told.Answers, new[] { "Close", "Cancel" }); Check(life.Open.IsOpen, "the solve that the host kept is gone");
        // The next exit asks again, whatever was answered before.
        var window = new K2P2Window(); window.Text("let a = 1;"); window.Docs.Jumble = true; string asks = window.Docs.Leaves(); Check(asks != "", "the exit does not ask"); Equal(window.Docs.Decides(), ""); window.Life.Closed(false, true, why, ""); Equal(window.Docs.Leaves(), asks, "a refused close forgets to ask at the next one");
        string shell = Repo(K2P2Source + "Shell.cs"), tell = shell.Split("private bool TellClose(")[1].Split("\n    }")[0], tells = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Split("public bool Tells(")[1].Split("\n    }")[0];
        Check(tells.Contains("if (_lifecycle is not { } lifecycle || lifecycle.Closed(answered, stays, error, check) is not { } question)", StringComparison.Ordinal), "only a solve in its own folder is told");
        Check(Regex.IsMatch(tell, @"catch \(Exception error\)[^}]*\}""\);\s*if \(!stays\)\s*\{\s*return false;"), "a sheet that fails drops the session that the host kept");
        Check(tell.IndexOf("ShowWindow(window, 5);", StringComparison.Ordinal) > tell.IndexOf("_session = stays;", StringComparison.Ordinal), "the window does not come back with its session");
    }

    // A measured run has nobody who answers: it ends past each question. What a solver would be asked about is in its log, and
    // unsaved text in its exit code too.
    private static void K2P2AMeasuredRunWaitsForNobody()
    {
        const string why = "KN5:input.confirmation_required: this session has unsaved documents (2): save or close them first"; const int code = SessionLifecycle.UnsavedExit;
        static SessionLifecycle Run() => new(new K2P2Host(), null) { Runs = "run" };
        // The host's answer to the close. With nothing unsaved the run quits as before.
        foreach (var (answered, stays, error, check, exit) in new[] { (false, true, why, "", code), (false, true, "no session is open", "", 0), (false, false, "a call panicked", "", 0), (true, false, "", """{"pass":false}""", 0) })
        {
            SessionLifecycle run = Run(); Equal((run.Closed(answered, stays, error, check), run.ExitCode), ((SolveQuestion?)null, exit), "a measured run waits for an answer to: " + error + check);
        }
        // The question before the close names a text in three ways. A running job and a preview are none.
        var window = new K2P2Window(); window.Text("let a = 1;"); window.Docs.Jumble = true; Check(window.Docs.Leaves() != "", "the exit does not ask"); Parting parting = window.Docs.Question!;
        Equal((window.Life.Passes(parting), window.Life.ExitCode), ((string?)null, 0), "a solver's window goes past its question");
        foreach (var (loss, exit) in new[] { (parting.Losses[0], code), (new Loss("a.6cs", Saved: true), code), (new Loss("a.6cs: the text that the session did not take", Copies: true), code), (new Loss("A running job: Compile"), 0) })
        {
            SessionLifecycle run = Run(); Equal((run.Passes(new Parting(parting.Words, new[] { loss }, "")), run.ExitCode), (parting.Words[0] + "; " + loss.Words, exit), "the end over " + loss.Words);
        }
        // The window: the question is passed before its sheet opens, and each end of the run gives the code. A script that stopped (1),
        // a wrong launch (2, launch.py) and a close without an answer (3) have others.
        string shell = Repo(K2P2Source + "Shell.cs"), leaves = Repo(K2P2Source + "ShellAdapters.Services.cs").Split("public bool Leaves(Action again)")[1].Split("\n    }")[0];
        Check(Regex.IsMatch(leaves, @"if \(parting\.Goes \|\| ShellAdapters\.Lifecycle\.Passes\(parting\)\)\s*\{\s*return true;\s*\}\s*Ask\("), "a measured run opens the question's sheet");
        foreach (var (head, end) in new[] { ("private void BeginClose()", "private void FinishClose("), ("private void FinishClose(bool answered)", "private bool TellClose(") })
        {
            string body = shell.Split(head)[1].Split(end)[0]; Equal(Regex.Matches(body, @"GetTree\(\)\.Quit\(").Count, Regex.Matches(body, @"GetTree\(\)\.Quit\(ShellAdapters\.Lifecycle\.ExitCode\);").Count, head + " ends without the run's exit code");
        }
        Check(Regex.IsMatch(shell.Split("private void CloseSession()")[1].Split("\n    }")[0], @"if \(ShellAdapters\.Lifecycle\.Abandons\(code == HostLibrary\.SessionRefused, error\)\)\s*\{\s*GetTree\(\)\.Quit\(ShellAdapters\.Lifecycle\.ExitCode\);"), "a run that its script ends over unsaved text passes for a whole one"); Equal(code, 4);
    }

    // The window is closed while the question of a row stands. No two sheets stand on each other: opening one closes the others, and the
    // one that is open gets the keys. The later question takes the place of the earlier one, which ends as if the solver had left it.
    private static void K2P2OneQuestionStandsAtATime()
    {
        foreach (var (answered, stays, error, check) in new[] { (false, true, "the durable solve differs from the open solve", ""), (true, false, "", """{"whole":false,"reason":"the journal could not be written"}""") })
        {
            (K2P2Host host, SessionLifecycle life) = K2P2Open(); Equal(life.Run(SessionLifecycle.Reset, null, UserEvent.Key("Enter")).End, SolveEnd.Asked);
            Equal((life.Closed(answered, stays, error, check)!.Asks, life.Question), (SolveAsks.Ended, (SolveQuestion?)null), "the question of a row stands behind the one of the close");
            Equal(life.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed)); Equal(host.Rows.Count, 0, "a question that nobody sees is confirmed");
        }
        string overlay = Repo("tools/looklab/app/Chrome/Ui/CommandPalette.cs"), frame = Repo("tools/looklab/app/Chrome/Ui/ChromeFrame.cs"), adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), services = Repo(K2P2Source + "ShellAdapters.Services.cs");
        Check(Regex.IsMatch(overlay, @"public virtual void Open\(\)\s*\{\s*bool opening = !Visible;\s*if \(GetParent\(\) is \{ \} parent\) foreach \(ChromeOverlay other in parent\.GetChildren\(\)\.OfType<ChromeOverlay>\(\)\) if \(other != this\) other\.Close\(\);\s*Visible = true; MoveToFront\(\);"), "two overlays stand on each other");
        Check(overlay.Contains("public void Close() { if (!Visible) return; FinishOpening(); Visible = false; Safe.Raise(Closed); }", StringComparison.Ordinal), "an overlay that another one closes does not say so");
        Check(frame.Contains("public ChromeOverlay? OpenOverlay => Overlays.GetChildren().OfType<ChromeOverlay>().LastOrDefault(o => o.IsOpen);", StringComparison.Ordinal), "the keys go to another overlay than the open one");
        // Both sheets are overlays of the frame, open as every overlay does, and take their closing for the answer that changes nothing.
        Check(adapter.Contains("class SolveQuestionSheet : ChromeOverlay", StringComparison.Ordinal) && adapter.Contains("seat.Frame.Overlays.AddChild(_sheet);", StringComparison.Ordinal) && adapter.Contains("Closed += () => Answer(null, null);", StringComparison.Ordinal), "the sheet of a row is another kind");
        Check(services.Contains("class QuestionSheet : ChromeOverlay", StringComparison.Ordinal) && services.Contains("seat.Frame.Overlays.AddChild(_sheet = new QuestionSheet(", StringComparison.Ordinal) && services.Contains("Closed += Left;", StringComparison.Ordinal) && Regex.IsMatch(services, @"Way yes, Action\? left = null\)\s*\{\s*//[^\n]*\n\s*Left\(\);"), "the sheet of a close is another kind");
        Check(!(adapter + services).Contains("override void Open()", StringComparison.Ordinal), "a sheet opens in a way of its own");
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
