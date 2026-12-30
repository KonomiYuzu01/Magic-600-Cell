using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Threading;
using Magic600.Chrome;
using Magic600.Shell;

// K2 gap package 14: practice in a window of its own. Each "never" of its brief has its test here, against the lifecycle's own rules
// (SessionLifecycle.cs), a host that makes copies (K2PracticeHost) and a process that the test holds (K2PracticeProcess). What only
// a real window shows is not here. Program.cs registers this list once.
// What the end of a copy adds to them. It never happens that:
//   A. the copy of one solve is taken for the copy of another one, which the window has open now;
//   B. a copy that was still starting when the program closed stays open, and nobody asked it to go;
//   C. a second window starts on a copy that is open already, also in a program that was started again since;
//   D. a copy that lost a text, or did not close whole, stands in the record as one that closed;
//   E. a copy speaks of itself as the solve, when its own close failed.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2PracticeTests() => new (string, Action)[]
    {
        (nameof(K2PracticeTheCopyNeverReachesTheSolve), K2PracticeTheCopyNeverReachesTheSolve),
        (nameof(K2PracticeAnUnsavedTextStaysWithTheSolve), K2PracticeAnUnsavedTextStaysWithTheSolve),
        (nameof(K2PracticeTheCopysWindowOpensOnlyACopy), K2PracticeTheCopysWindowOpensOnlyACopy),
        (nameof(K2PracticeTheSolveNeverWaitsForTheCopy), K2PracticeTheSolveNeverWaitsForTheCopy),
        (nameof(K2PracticeARealProcessIsWatchedAndNotWaitedFor), K2PracticeARealProcessIsWatchedAndNotWaitedFor),
        (nameof(K2PracticeTheCopyIsAskedToCloseWithTheProgram), K2PracticeTheCopyIsAskedToCloseWithTheProgram),
        (nameof(K2PracticeThereIsOneCopyWindowAtATime), K2PracticeThereIsOneCopyWindowAtATime),
        (nameof(K2PracticeTheLastCopyOpensAgain), K2PracticeTheLastCopyOpensAgain),
        (nameof(K2PracticeAKeyStaysInItsWindow), K2PracticeAKeyStaysInItsWindow),
        (nameof(K2PracticeTheCopySaysThatItIsOne), K2PracticeTheCopySaysThatItIsOne),
        (nameof(K2PracticeAMeasuredRunAndTheSampleStartNone), K2PracticeAMeasuredRunAndTheSampleStartNone),
        (nameof(K2PracticeTheCopyGetsOnlyWhatIsShared), K2PracticeTheCopyGetsOnlyWhatIsShared),
        (nameof(K2PracticeTheWindowsStandSideBySide), K2PracticeTheWindowsStandSideBySide),
        (nameof(K2PracticeACopyIsOfItsOwnSolve), K2PracticeACopyIsOfItsOwnSolve),
        (nameof(K2PracticeACopyThatStartsIsAskedToClose), K2PracticeACopyThatStartsIsAskedToClose),
        (nameof(K2PracticeACopyThatIsOpenStartsNoSecondWindow), K2PracticeACopyThatIsOpenStartsNoSecondWindow),
        (nameof(K2PracticeACopySpeaksOfItselfAsOne), K2PracticeACopySpeaksOfItselfAsOne),
        (nameof(K2PracticeALevelsFixtureKeepsItsWay), K2PracticeALevelsFixtureKeepsItsWay),
        (nameof(K2PracticeEvidencePipeForCopyOnly), K2PracticeEvidencePipeForCopyOnly),
        (nameof(K2PracticeNoCopyStartsWithoutTheRecordItShouldKeep), K2PracticeNoCopyStartsWithoutTheRecordItShouldKeep),
        (nameof(K2PracticeTheRecordHasTheEndOfEachCopy), K2PracticeTheRecordHasTheEndOfEachCopy),
        (nameof(K2PracticeTheProgramWaitsALittleForACopyOfARecord), K2PracticeTheProgramWaitsALittleForACopyOfARecord),
    };

    // The host's worker: it makes the folder that a request names, once Busy looks are over.
    private sealed class K2PracticeHost : ICopyHost
    {
        public readonly List<string> Requests = new();
        public int Busy; public string? Refuses, Breaks, Makes;
        public (ulong Job, string? Why) Begin(string request)
        {
            Requests.Add(request); JsonElement args = Last;
            foreach (JsonProperty argument in args.EnumerateObject()) Check(K2P2Host.Allowed("session.practice").Contains(argument.Name), "session.practice does not take " + argument.Name);
            return Refuses is { } why ? (0, why) : ((ulong)Requests.Count, null);
        }
        public JsonElement Last => JsonDocument.Parse(Requests[^1]).RootElement.GetProperty("args");
        public (string? Folder, string? Why) Take(ulong job)
        {
            Equal(job, (ulong)Requests.Count, "another copy is asked for");
            if (Busy-- > 0) return (null, null);
            if (Breaks is { } why) return (null, why);
            string folder = Makes ?? Last.GetProperty("session").GetString()!; Directory.CreateDirectory(folder); File.WriteAllText(Path.Combine(folder, "journal"), "copy");
            return (folder, null);
        }
    }

    // A process that never answers by itself: the test says what the system says of it.
    private sealed class K2PracticeProcess(CopyStart start) : ICopyProcess
    {
        public readonly CopyStart Start = start;
        public string? Refused { get; set; }
        public int? Ended { get; set; }
        public bool Shows = true; public int Forwards, Asked;
        public bool Forward() { Forwards++; return Shows; }
        public bool AskToClose() { Asked++; return Shows; }
        public string? Of(string name) => Start.Variables.TryGetValue(name, out string? value) ? value : "(not said)";
    }

    // The solve's window: a solve in a folder of its own, the copy's window beside it, and the processes that were started.
    private sealed class K2PracticeDesk : IDisposable
    {
        public readonly TestFolder Temp = new(); public readonly string Solve; public readonly K2P2Host Host; public readonly SessionLifecycle Life;
        // The launch that the next copy of a unit gets, or 0 outside one, and what the record was told.
        public ulong Launch; public readonly List<(ulong Launch, CopyFate Fate, uint Code)> Told = new();
        public readonly K2PracticeHost Copies = new(); public readonly PracticeWindow Beside; public readonly List<K2PracticeProcess> Started = new(); public readonly List<string> Said = new();
        public K2PracticeDesk()
        {
            Solve = Directory.CreateDirectory(Path.Combine(Temp.Path, "one")).FullName; File.WriteAllText(Path.Combine(Solve, "journal"), "solve");
            (Host, Life) = K2P2Open(Solve);
            Beside = new PracticeWindow(folder => new CopyStart("program", Array.Empty<string>(), PracticeWindow.Variables(new[] { "M600_SESSION_DIR", "M600_EVENTS_DIR" }, folder, null, false), Launch == 0 ? null : new CopyEvidence(Launch++, 1)),
                start => { Started.Add(new K2PracticeProcess(start)); return Started[^1]; }) { Host = Copies, Says = Said.Add, Tells = (launch, fate, code) => Told.Add((launch, fate, code)) };
            Life.Beside = Beside;
        }
        public string Copy(int n) => Solve + "-practice-" + n;
        public SolveCall Press() => Life.Run(SessionLifecycle.Practice, null, UserEvent.Click("practice line"));
        public SolveCall Yes(string argument = SessionLifecycle.ConfirmArgument) => Life.Run(SessionLifecycle.Practice, argument, K2P2Press);
        public void Steps(int n = 40) { for (int i = 0; i < n; i++) Beside.Step(); }
        // From the press to a copy whose process runs.
        public K2PracticeProcess Opens() { Equal(Press(), new SolveCall(SolveEnd.Asked)); Equal(Yes(), new SolveCall(SolveEnd.Beside)); Steps(); Equal(Beside.At, CopyAt.Open); return Started[^1]; }
        // The copy that was made first, opened again.
        public K2PracticeProcess Again() { Equal(Beside.Begin(Copy(1), null), null); return Started[^1]; }
        public void Dispose() => Temp.Dispose();
    }

    // Never 1: the copy is another folder and another process, and the solve's own host is asked for nothing that leaves the solve.
    private static void K2PracticeTheCopyNeverReachesTheSolve()
    {
        using var desk = new K2PracticeDesk(); OpenSolve open = desk.Life.Open; int changed = 0; desk.Life.Changed = () => changed++;
        Equal(desk.Life.Reason(SessionLifecycle.Practice, null), null, "the row wants an argument"); Equal(desk.Press(), new SolveCall(SolveEnd.Asked));
        SolveQuestion question = desk.Life.Question!; Equal((question.Asks, question.Row, question.Title), (SolveAsks.Copy, SessionLifecycle.Practice, "[session.practice]"));
        Sequence(question.Lines, new[] { "A copy of this solve opens in a window of its own. Your solve stays as it is." }); Sequence(question.Answers, new[] { "Confirm", "Cancel" });
        Equal((desk.Copies.Requests.Count, desk.Started.Count), (0, 0), "a copy is made before the solver's yes");
        // Nothing but the press of the question's own button makes it.
        foreach (UserEvent? other in new[] { null, UserEvent.Key("Enter"), UserEvent.Click("command palette") }) Equal(desk.Life.Run(SessionLifecycle.Practice, SessionLifecycle.ConfirmArgument, other), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed));
        Equal(desk.Yes(), new SolveCall(SolveEnd.Beside)); JsonElement args = desk.Copies.Last;
        Equal((args.GetProperty("session").GetString(), args.GetProperty("open").GetBoolean(), args.GetProperty("confirm").GetBoolean(), args.GetProperty("menu").GetString(), args.TryGetProperty("fixture", out _)), (desk.Copy(1), false, true, @"C:\menu.json", false));
        desk.Steps(); K2PracticeProcess copy = desk.Started.Single();
        Equal((copy.Of("M600_SESSION_DIR"), copy.Of("M600_EVENTS_DIR"), copy.Of(PracticeWindow.Variable)), (desk.Copy(1), null, "1"));
        Equal((desk.Life.Open, desk.Host.Rows.Count, changed, desk.Life.Folder), (open, 0, 0, desk.Solve), "the solve's window left its solve"); Equal(File.ReadAllText(Path.Combine(desk.Solve, "journal")), "solve");
        // Whatever folder the host's answer names, the solve's own is never opened a second time.
        foreach (string wrong in new[] { desk.Solve, Path.Combine(desk.Temp.Path, "another") })
        {
            using var other = new K2PracticeDesk(); other.Copies.Makes = wrong == desk.Solve ? other.Solve : wrong; other.Press(); other.Yes(); other.Steps();
            Equal((other.Started.Count, other.Beside.At), (0, CopyAt.Refused), "a window is opened on a folder that nobody asked for"); Check(other.Said.Single().StartsWith(PracticeWindow.NotOpened, StringComparison.Ordinal), other.Said.Single());
        }
    }

    // Never 1: the solve keeps its unsaved texts. The solver is not asked about them, since nothing is lost.
    private static void K2PracticeAnUnsavedTextStaysWithTheSolve()
    {
        using var desk = new K2PracticeDesk(); var window = new K2P2Window(desk.Solve); window.Text("let u = 1;"); window.Life.Beside = desk.Beside; window.Life.Drops = () => new[] { new Loss("a typed word") };
        Equal(window.Asks(SessionLifecycle.Practice, null).End, SolveEnd.Asked); Equal((window.Life.Question!.Asks, window.Life.Question.Texts.Count, window.Life.Question.Lines.Count), (SolveAsks.Copy, 0, 1), "the solver is asked about a text that stays");
        int closes = window.Closes; Equal(window.Yes(SessionLifecycle.Practice).End, SolveEnd.Beside); desk.Steps(); Equal((desk.Beside.At, window.Closes, window.Docs.Docs.Values.Count(doc => doc.Dirty)), (CopyAt.Open, closes, 1), "the copy took a text of the solve");
    }

    // Never 1 and 5: a window that was started for a copy opens a copy or nothing.
    private sealed class K2PracticeInspects(K2P2Host host, string? first) : ISolveHost
    {
        public bool Is(object? library, IntPtr handle) => host.Is(library, handle);
        public (bool Taken, string Answer, string Why) Lifecycle(string request) => !request.Contains("\"inspect\"", StringComparison.Ordinal) ? host.Lifecycle(request)
            : first == null ? (false, "", "KN4:not_found.session: no session is there") : (true, """{"session":"s","records":[{"row":""" + JsonSerializer.Serialize(first) + ""","post":"p"},{"row":"session.practice","post":"q"}]}""", "");
    }
    private static void K2PracticeTheCopysWindowOpensOnlyACopy()
    {
        const string folder = @"C:\solves\one-practice-1";
        foreach (var (first, why) in new[] { ("session.practice", (string?)null), ("session.new", SessionLifecycle.NoCopy), ("layer.turn", SessionLifecycle.NoCopy), (null, "no session is there") })
        {
            var host = new K2P2Host(); var life = new SessionLifecycle(new K2PracticeInspects(host, first), null) { CopyWindow = true }; life.Begins(false, folder);
            Equal(life.Start(), why == null ? new SolveCall(SolveEnd.Switched) : new SolveCall(SolveEnd.Refused, why)); Equal((life.Open.IsOpen, host.Rows.Count), (why == null, why == null ? 1 : 0), "a solve is opened as a practice copy");
            Check(life.InCopy, "the copy's window looks like the solve's");
        }
        // The solve's own window asks nothing of the kind.
        var plain = new K2P2Host(); var own = new SessionLifecycle(plain, null); own.Begins(false, folder); Equal(own.Start(), new SolveCall(SolveEnd.Switched));
        Check(Repo("renderer/bridge/host/src/lifecycle.rs").Contains("history.transactions.first().filter(|t| t.row == \"session.practice\")", StringComparison.Ordinal), "the host tells a copy by something else than its first row");
    }

    // Never 2: whatever the copy's process does, the solve's window goes on: it hangs, it ends by itself, it is closed, it never starts.
    private static void K2PracticeTheSolveNeverWaitsForTheCopy()
    {
        foreach (string row in new[] { "hangs", "crashes", "closed", "kept", "refused" })
        {
            using var desk = new K2PracticeDesk(); K2PracticeProcess copy = desk.Opens(); int said = desk.Said.Count;
            copy.Shows = row != "hangs"; copy.Ended = row == "crashes" ? unchecked((int)0xC0000005) : row == "closed" ? 0 : row == "kept" ? SessionLifecycle.UnsavedExit : null; copy.Refused = row == "refused" ? "the file is not there" : null;
            desk.Steps(); CopyAt at = row switch { "hangs" => CopyAt.Open, "crashes" => CopyAt.Lost, "closed" or "kept" => CopyAt.Closed, _ => CopyAt.Refused };
            Equal((desk.Beside.At, desk.Beside.Stands), (at, row == "hangs"), row);
            Sequence(desk.Said.Skip(said), row switch { "crashes" => new[] { PracticeWindow.LostWords }, "kept" => new[] { PracticeWindow.UnsavedWords }, "refused" => new[] { "The practice copy did not open: the file is not there" }, _ => Array.Empty<string>() });
            // Every row of the solve is as it was.
            Equal((desk.Life.Open.Folder, desk.Life.Question), (desk.Solve, null)); foreach (string other in new[] { SessionLifecycle.New, SessionLifecycle.Reset, SessionLifecycle.Practice, SessionLifecycle.Exit }) Equal(desk.Life.Reason(other, null), null, row + ": " + other);
            Equal(desk.Life.Reason(SessionLifecycle.Resume, @"C:\solves\two"), null);
            if (row == "hangs") { Equal(desk.Press(), new SolveCall(SolveEnd.Beside, PracticeWindow.NoWindowYet)); Equal(desk.Started.Count, 1); }
        }
        // The host refuses, at once or after its work: nothing starts, and the solver is told in plain words.
        using var refused = new K2PracticeDesk(); refused.Copies.Refuses = "KN7:busy.lane_full: another solve is being opened: take it over or stop it first"; refused.Press();
        Equal(refused.Yes(), new SolveCall(SolveEnd.Refused, "another solve is being opened: take it over or stop it first")); Equal((refused.Beside.At, refused.Started.Count), (CopyAt.None, 0));
        (refused.Copies.Refuses, refused.Copies.Breaks, refused.Copies.Busy) = (null, "KN7:cancelled.by_user: the opening was stopped", 2); refused.Press(); refused.Yes(); Equal(refused.Beside.At, CopyAt.Making); refused.Steps();
        Equal((refused.Beside.At, refused.Started.Count, refused.Said.Single()), (CopyAt.Refused, 0, "The practice copy did not open: the opening was stopped"));
        // No call that waits for the other process or its window, ends it, or holds its streams.
        foreach (string file in new[] { "PracticeWindow.cs", "ShellAdapters.Practice.cs" })
            Check(Regex.Match(Repo(K2P2Source + file), @"WaitFor|\.Kill\(|\.Wait\(|GetAwaiter|Thread\.Sleep|RedirectStandard\w+ = true|\bSendMessage|\bShowWindow\(") is { Success: false } or { Value: "" }, file + " waits for the copy, or ends it");
        Equal(Regex.Matches(Repo(K2P2Source + "PracticeWindow.cs"), @"made\.Result").Count, 1); Check(Repo(K2P2Source + "PracticeWindow.cs").Contains("made.IsCompletedSuccessfully ? made.Result : null", StringComparison.Ordinal), "a start that is under way is waited for");
    }

    // Never 2, with the system's own processes: one that ends, one that runs on, one that is not there.
    private static void K2PracticeARealProcessIsWatchedAndNotWaitedFor()
    {
        bool windows = OperatingSystem.IsWindows(); string shell = windows ? System.Environment.GetEnvironmentVariable("ComSpec")! : "/bin/sh", flag = windows ? "/c" : "-c";
        static int? Until(CopyProcess process, int seconds) { var clock = Stopwatch.StartNew(); while (process.Ended == null && process.Refused == null && clock.Elapsed.TotalSeconds < seconds) Thread.Sleep(20); return process.Ended; }
        CopyStart Of(string line, IReadOnlyDictionary<string, string?> variables) => new(shell, new[] { flag, line }, variables);
        System.Environment.SetEnvironmentVariable("M600_K2_PRACTICE_TEST", "1");
        try
        {
            IReadOnlyDictionary<string, string?> given = PracticeWindow.Variables(new[] { "M600_K2_PRACTICE_TEST" }, "C:\\solves\\one-practice-1", null, false);
            string line = windows ? "if not defined M600_K2_PRACTICE_TEST if \"%M600_PRACTICE%\"==\"1\" exit 7" : "[ -z \"$M600_K2_PRACTICE_TEST\" ] && [ \"$M600_PRACTICE\" = 1 ] && exit 7";
            Equal(Until(new CopyProcess(Of(line, given)), 60), 7, "the copy's process has another environment than it was given");
        }
        finally { System.Environment.SetEnvironmentVariable("M600_K2_PRACTICE_TEST", null); }
        // One that runs for some seconds: no call on it takes long, and it is not ended by them. It has no window.
        var none = new Dictionary<string, string?>(); var clock = Stopwatch.StartNew(); var runs = new CopyProcess(Of(windows ? "ping -n 6 127.0.0.1 >nul" : "sleep 5", none));
        Equal((runs.Forward(), runs.Ended, runs.Refused), (false, null, null)); runs.AskToClose(); Check(clock.Elapsed.TotalSeconds < 4, "a call waits for the copy's process"); Equal(runs.Ended, null, "the copy's process was ended"); Equal(Until(runs, 60), 0);
        var missing = new CopyProcess(new CopyStart(Path.Combine(Path.GetTempPath(), "no-such-program-m600.exe"), Array.Empty<string>(), none)); Equal(Until(missing, 60), null); Check(missing.Refused is { Length: > 0 } && !missing.Forward(), "a program that is not there is started"); missing.AskToClose();
    }

    // Never 2: the program's end asks the copy's window to close, once, and waits for nothing. An unsaved text is asked about there.
    private static void K2PracticeTheCopyIsAskedToCloseWithTheProgram()
    {
        using var desk = new K2PracticeDesk(); desk.Beside.Leaves(); K2PracticeProcess copy = desk.Opens(); desk.Beside.Leaves(); desk.Beside.Leaves(); Equal((copy.Asked, desk.Beside.At), (1, CopyAt.Open), "the copy is not asked to close, or twice");
        // The solve's window came back, since its own close was refused: its next close asks again.
        desk.Steps(1); desk.Beside.Leaves(); Equal(copy.Asked, 2); copy.Ended = 0; desk.Steps(); desk.Beside.Leaves(); Equal((copy.Asked, desk.Beside.At), (2, CopyAt.Closed));
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), own = Repo(K2P2Source + "ShellAdapters.Practice.cs");
        Check(adapter.Split("public void Closing(HostLibrary library, IntPtr host)")[1].Split("\n    }")[0].Contains("ShellAdapters.Practice.Leaves();", StringComparison.Ordinal), "the copy stays when the solve's window closes");
        Check(own.Split("public void Detach()")[1].Split("\n    }")[0].Contains("Leaves();", StringComparison.Ordinal), "the copy stays when a window without a solve closes");
        // The copy's own close goes the way of every solve's: nothing here takes it another way.
        Check(!Repo(K2P2Source + "Shell.cs").Split("private void BeginClose()")[1].Split("\n    }")[0].Contains("Practice", StringComparison.Ordinal), "a copy closes by another way than a solve");
    }

    // Never 3: a double press, a press while the copy is made and one while it runs start nothing more.
    private static void K2PracticeThereIsOneCopyWindowAtATime()
    {
        using var desk = new K2PracticeDesk(); desk.Copies.Busy = 3; desk.Press(); Equal(desk.Yes().End, SolveEnd.Beside); Equal(desk.Yes(), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed), "one question makes two copies");
        Equal(desk.Press(), new SolveCall(SolveEnd.Beside, PracticeWindow.MakingWords)); Equal((desk.Life.Question, desk.Copies.Requests.Count), (null, 1)); Equal(desk.Beside.Begin(desk.Copy(2), "{}"), PracticeWindow.MakingWords); Equal(desk.Copies.Requests.Count, 1);
        desk.Steps(100); Equal((desk.Started.Count, desk.Beside.At), (1, CopyAt.Open)); K2PracticeProcess copy = desk.Started[0];
        // The second press brings the window forward, and only at a press of the solver's.
        Equal(desk.Press(), new SolveCall(SolveEnd.Beside)); Equal((copy.Forwards, desk.Life.Question, desk.Started.Count), (1, null, 1)); Equal(desk.Life.Run(SessionLifecycle.Practice, null, null), new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly)); Equal(copy.Forwards, 1);
        foreach (string? request in new[] { null, "{}" }) Equal(desk.Beside.Begin(desk.Copy(1), request), PracticeWindow.OpenWords); Equal((desk.Started.Count, desk.Copies.Requests.Count), (1, 1), "two processes open one folder");
        // Another solve in this window changes nothing of that: its copy's window stays the one there is.
        desk.Host.Opens(Path.Combine(desk.Temp.Path, "two"), "s9"); Equal(desk.Life.Follow(), null); Equal(desk.Press(), new SolveCall(SolveEnd.Beside)); Equal((copy.Forwards, desk.Started.Count), (2, 1));
        // A question that stood while the solve was left makes no copy of the next one.
        using var left = new K2PracticeDesk(); left.Press(); left.Host.Before = () => { left.Host.Before = null; left.Host.Opens(Path.Combine(left.Temp.Path, "two"), "s9"); }; Equal(left.Yes(), new SolveCall(SolveEnd.Refused, SessionRows.OtherSession)); Equal(left.Copies.Requests.Count, 0);
        // The folder's own lock is the host's, and holds against a third process too.
        Check(Repo("rust/c600-session/src/command_store.rs").Contains("the session is open elsewhere", StringComparison.Ordinal), "a folder opens twice");
    }

    // The copy stays in its folder: the same row offers it again, or a new one, also after the program was closed.
    private static void K2PracticeTheLastCopyOpensAgain()
    {
        using var desk = new K2PracticeDesk(); K2PracticeProcess first = desk.Opens(); first.Ended = 0; desk.Steps(); File.WriteAllText(Path.Combine(desk.Copy(1), "journal"), "practised");
        // Other folders beside it are no copies of this solve: another solve's, one without a journal, another name.
        foreach (string other in new[] { "one-practice-x", "one-practice-7x", "one-practice-0", "onetwo-practice-9", "practice-12" }) { string made = Directory.CreateDirectory(Path.Combine(desk.Temp.Path, other)).FullName; File.WriteAllText(Path.Combine(made, "journal"), ""); }
        Directory.CreateDirectory(desk.Copy(3)); Equal((PracticeWindow.Last(desk.Solve), PracticeWindow.Next(desk.Solve)), (desk.Copy(1), desk.Copy(4)));
        desk.Press(); Sequence(desk.Life.Question!.Answers, new[] { "Open the copy again", "A new copy", "Cancel" }); desk.Life.Decline(); Equal(desk.Yes(SessionLifecycle.AgainArgument), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed));
        desk.Press(); Equal(desk.Life.Run(SessionLifecycle.Practice, SessionLifecycle.AgainArgument, UserEvent.Key("Enter")).End, SolveEnd.Refused, "a key opens the copy without the question's button"); Equal(desk.Yes(SessionLifecycle.AgainArgument), new SolveCall(SolveEnd.Beside));
        Equal((desk.Started.Count, desk.Copies.Requests.Count, desk.Started[^1].Of("M600_SESSION_DIR")), (2, 1, desk.Copy(1)), "the copy is made again"); Equal(File.ReadAllText(Path.Combine(desk.Copy(1), "journal")), "practised");
        desk.Started[^1].Ended = 0; desk.Steps(); desk.Press(); Equal(desk.Yes().End, SolveEnd.Beside); desk.Steps(); Equal(desk.Started[^1].Of("M600_SESSION_DIR"), desk.Copy(4)); Equal(PracticeWindow.Last(desk.Solve), desk.Copy(4));
        // It went from the disk between the question and the answer.
        desk.Started[^1].Ended = 0; desk.Steps(); desk.Press(); foreach (int n in new[] { 1, 4 }) File.Delete(Path.Combine(desk.Copy(n), "journal")); Equal(desk.Yes(SessionLifecycle.AgainArgument), new SolveCall(SolveEnd.Refused, PracticeWindow.Gone)); Equal(desk.Started.Count, 3);
        string answered = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Split("private void Answered(SolveQuestion question")[1].Split("\n    }")[0];
        Check(Regex.IsMatch(answered, @"case SolveAsks\.Copy when word != SessionLifecycle\.CancelWord:\s*seat\.Run\(question\.Row, word == SessionLifecycle\.AgainWord \? SessionLifecycle\.AgainArgument : SessionLifecycle\.ConfirmArgument, pressed\);"), "the sheet's buttons do not reach the row");
    }

    // Never 4: a window hears the keys that the system gives it, and no others. What the windows of one program share is nothing here.
    private static void K2PracticeAKeyStaysInItsWindow()
    {
        string project = Path.Combine(Root, "renderer", "shell", "project"); var wide = new Regex(@"\b(RegisterHotKey|SetWindowsHookEx\w*|RegisterRawInputDevices|GetKeyboardState|GetKeyState|GetAsyncKeyState|AttachThreadInput|SendInput|keybd_event)\b");
        string[] files = Directory.GetFiles(project, "*.cs", SearchOption.AllDirectories).Where(file => !file.Contains(".godot") && wide.IsMatch(File.ReadAllText(file))).Select(file => Path.GetFileName(file)).OrderBy(name => name, StringComparer.Ordinal).ToArray();
        // Shift at a start, and the mouse buttons of a window that is only watched.
        Sequence(files, new[] { "D02Window.cs", "PlatformKeys.cs" }); Check(Regex.IsMatch(Repo(K2P2Source + "D02/D02Window.cs"), @"private const int VkLButton = 0x01, VkRButton = 0x02, VkMButton = 0x04;"), "a watched window reads keys");
        string notified = Repo(K2P2Source + "Shell.cs").Split("public override void _Notification(int what)")[1].Split("\n    }")[0];
        Check(notified.Contains("D02.ShellMotion.Keys.ReleaseHeldKeys();", StringComparison.Ordinal) && notified.Contains("if (what == NotificationWMWindowFocusOut) LetGo();", StringComparison.Ordinal), "a key that is held goes on when the other window has the keyboard");
        // The process of the copy gets no key and no window of this one.
        using var desk = new K2PracticeDesk(); K2PracticeProcess copy = desk.Opens(); Check(!copy.Start.Variables.Any(given => given.Value != null && !new[] { "M600_SESSION_DIR", PracticeWindow.Variable }.Contains(given.Key)), "the copy is told of this window");
    }

    // Never 5: the title, every view and the rows say that it is a copy.
    private static void K2PracticeTheCopySaysThatItIsOne()
    {
        Equal(PracticeWindow.Titled("Magic 600 Cell", true), "Practice copy - Magic 600 Cell"); Equal(PracticeWindow.Titled("Practice copy - Magic 600 Cell", true), "Practice copy - Magic 600 Cell"); foreach (string title in new[] { "Magic 600 Cell", "Practice copy - Magic 600 Cell" }) Equal(PracticeWindow.Titled(title, false), "Magic 600 Cell");
        static OpenSolve Reads(string copy, string practice = "null") => OpenSolve.Read("""{"folder":"C:\\solves\\one-practice-1","session":"s","revision":{"session":"s","epoch":1,"mode":"jumble-off"},"engine_revision":7,"practice":""" + practice + ""","copy":""" + copy + "}");
        Equal((Reads("true").Copy, Reads("true").Practice, Reads("false").Copy, OpenSolve.None.Copy), (true, false, false, false), "a copy that was opened by itself is taken for a solve"); Check(Reads("true", """{"session":"C:\\solves\\one","fixture":"f"}""") is { Copy: true, Practice: true }, "a level's copy is no copy");
        // The copy's own window: it is the copy's as long as it lives. Reset and exit are as in every solve.
        var life = new SessionLifecycle(new K2PracticeInspects(new K2P2Host(), "session.practice"), null) { CopyWindow = true }; life.Begins(false, @"C:\solves\one-practice-1"); life.Start();
        foreach (var (row, argument) in new[] { (SessionLifecycle.New, (string?)null), (SessionLifecycle.New, "jumble-on"), (SessionLifecycle.Resume, @"C:\solves\one"), (SessionLifecycle.Practice, null), (SessionLifecycle.Practice, "fixture.json") }) { Equal(life.Reason(row, argument), SessionLifecycle.CopysWindow); Equal(life.Run(row, argument, K2P2Press), new SolveCall(SolveEnd.Refused, SessionLifecycle.CopysWindow)); }
        Equal((life.Reason(SessionLifecycle.Reset, null), life.Reason(SessionLifecycle.Exit, null)), ((string?)null, (string?)null));
        // A window that opened a copy's folder as it opens every solve is not the copy's: another solve can follow, a copy of the copy cannot.
        Equal(new[] { SessionLifecycle.InACopy }.Count(words => Repo("renderer/bridge/host/src/lifecycle.rs").Contains("\"" + words + "\"", StringComparison.Ordinal)), 1); Check(Repo("rust/c600-command/src/layer/lifecycle.rs").Contains("\"" + SessionLifecycle.NeedsJumbleOff + "\"", StringComparison.Ordinal), "the host says it in other words");
        var opened = new K2PracticeReads(Reads("true")); var plain = new SessionLifecycle(opened, null) { Beside = new PracticeWindow(_ => throw new IOException(), _ => throw new IOException()) }; Equal(plain.Follow(), null);
        Equal((plain.InCopy, plain.Reason(SessionLifecycle.Practice, null), plain.Reason(SessionLifecycle.New, null)), (true, SessionLifecycle.InACopy, (string?)null)); Equal(plain.Reason(SessionLifecycle.Practice, "fixture.json"), SessionLifecycle.InACopy);
        // What stands under Local.
        var beside = new PracticeWindow(_ => throw new IOException(), _ => throw new IOException()); Equal(beside.Line(OpenSolve.None, false), null); Equal(beside.Line(Reads("false"), false), ("Try it on a practice copy", true)); Equal(beside.Line(Reads("true"), false), ("This is a practice copy.", false));
        Equal(beside.Line(Reads("true"), true), ("This is a practice copy. Close this window to return to your solve.", false)); Equal(beside.Line(OpenSolve.None, true), ("This is a practice copy. Close this window to return to your solve.", false)); Equal(beside.Line(Reads("true", """{"session":"C:\\solves\\one","fixture":"f"}"""), false), ("Leave the practice copy", true));
        using var desk = new K2PracticeDesk(); desk.Copies.Busy = 1; desk.Press(); desk.Yes(); Equal(desk.Beside.Line(desk.Life.Open, false), ("The practice copy is being made", true)); desk.Steps(); Equal(desk.Beside.Line(desk.Life.Open, false), ("The practice copy is open: show its window", true)); Equal(desk.Beside.Line(OpenSolve.None, false)?.Words, "The practice copy is open: show its window");
        // The window: its views and its title follow the open solve, and the title stands before the solve is opened.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), shell = Repo(K2P2Source + "Shell.cs"); Equal(Regex.Matches(adapter, @"Marked\(seat, lifecycle\);").Count, 2, "the marks do not follow the solve");
        string marked = adapter.Split("private static void Marked(AdapterSeat seat, SessionLifecycle lifecycle)")[1].Split("\n    }")[0]; Check(marked.Contains("D02.ShellSession.Practice(lifecycle.InCopy);", StringComparison.Ordinal) && marked.Contains("PracticeWindow.Titled(window.Title, lifecycle.InCopy)", StringComparison.Ordinal), "a view or the title does not say that this is a copy");
        string ready = shell.Split("public override void _Ready()")[1]; Check(ready.IndexOf("PracticeWindow.Titled(GetWindow().Title, true)", StringComparison.Ordinal) is > 0 and int titled && titled < ready.IndexOf("Open(core, host, assets);", StringComparison.Ordinal), "the copy starts with the solve's title");
    }

    // An open solve as the host's report gives it.
    private sealed class K2PracticeReads(OpenSolve open) : ISolveHost
    {
        public bool Is(object? library, IntPtr handle) => true;
        public (bool Taken, string Answer, string Why) Lifecycle(string request) => (true, $$"""{"folder":{{JsonSerializer.Serialize(open.Folder)}},"session":"s","revision":{"session":"s","epoch":1,"mode":"{{open.Puzzle}}"},"engine_revision":7,"practice":null,"copy":{{(open.Copy ? "true" : "false")}}}""", "");
    }

    // Never 6: a measured run, sample data and a jumbled solve start none, and each says why.
    private static void K2PracticeAMeasuredRunAndTheSampleStartNone()
    {
        using var desk = new K2PracticeDesk(); desk.Life.Runs = desk.Solve; Equal(desk.Life.Reason(SessionLifecycle.Practice, null), SessionLifecycle.NeedsSolve); Equal(desk.Press().End, SolveEnd.Refused); desk.Life.Runs = null;
        desk.Life.Beside = null; Equal(desk.Life.Reason(SessionLifecycle.Practice, null), SessionLifecycle.NoWindow); Equal(desk.Press(), new SolveCall(SolveEnd.Refused, SessionLifecycle.NoWindow)); desk.Life.Beside = desk.Beside;
        desk.Host.Mode = SessionLifecycle.Jumbling; Equal(desk.Life.Follow(), null); Equal(desk.Press(), new SolveCall(SolveEnd.Refused, SessionLifecycle.NeedsJumbleOff)); Equal((desk.Copies.Requests.Count, desk.Started.Count), (0, 0));
        string own = Repo(K2P2Source + "ShellAdapters.Practice.cs"), start = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Split("public OpenedSession? Start(HostLibrary library, IntPtr host)")[1].Split("\n    }")[0];
        Check(start.Contains("lifecycle.Beside = ShellAdapters.Practice.For(measured);", StringComparison.Ordinal) && own.Contains("measured || D02.ShellJumble.Watched || PracticeWindow.Own ? null : _window", StringComparison.Ordinal), "a measured run, a sample or a copy has a window for copies");
        Check(Regex.IsMatch(own.Split("public void Attach(AdapterSeat seat)")[1].Split("\n    }")[0], @"^\s*\{\s*(//[^\n]*\s*)*if \(ShellChrome\.SampleOn\) return;"), "the sample shows the line of the live solve");
    }

    // Never 1, 3 and 6: the copy's process has what makes it the same program, its own folder, and nothing else of this window's.
    private static void K2PracticeTheCopyGetsOnlyWhatIsShared()
    {
        string launch = Repo("renderer/shell/launch.py"); string[] known = Regex.Matches(launch.Split("SHELL_VARIABLES = (")[1].Split(")")[0], "\"(M600_\\w+)\"").Select(m => m.Groups[1].Value).Append(OverlaySession.FolderVariable).ToArray(); Check(known.Length > 25, "launch.py names its variables another way");
        IReadOnlyDictionary<string, string?> given = PracticeWindow.Variables(known.Append("PATH").Append("m600_sample"), @"C:\solves\one-practice-1", @"C:\run\practice-1", true);
        // Not named in the answer: as it is in this process.
        Sequence(known.Where(name => !given.ContainsKey(name)).OrderBy(name => name, StringComparer.Ordinal), new[] { "M600_ASSETS", "M600_BUILD_IDENTITY", "M600_CHROME", "M600_CORE_DLL", "M600_EDITOR_DLL", "M600_HOST_DLL", "M600_OVERLAY_DIR", "M600_RUNTIME", "M600_RUN_ID", "M600_TWIST_MENU", "M600_UNIT" });
        Sequence(given.Where(one => one.Value != null).Select(one => one.Key + "=" + one.Value).OrderBy(one => one, StringComparer.Ordinal), new[] { @"M600_EVENTS_DIR=C:\run\practice-1", "M600_PRACTICE=1", "M600_SAFE_MODE=1", @"M600_SESSION_DIR=C:\solves\one-practice-1" });
        Check(!given.ContainsKey("PATH") && given.ContainsKey("m600_sample"), "a variable goes by its letters' case"); foreach (string name in new[] { "M600_MEASURED", "M600_SAMPLE", "M600_D02", "M600_D02_SCRIPT", "M600_EXIT_AT_FIRST_FRAME", "M600_SESSION_FIXTURE" }) Check(given.TryGetValue(name, out string? value) && value == null, name + " goes along");
        // No log, no safe mode: what this process has of them does not stay.
        given = PracticeWindow.Variables(new[] { "M600_EVENTS_DIR" }, "f", null, false); Check(given["M600_EVENTS_DIR"] == null && given["M600_SAFE_MODE"] == null, "the copy writes into this window's log");
        // An events folder of its own in the run's, a new one each time.
        using var temp = new TestFolder(); Equal(PracticeWindow.Events(null), null); foreach (int n in new[] { 1, 2 }) { string made = PracticeWindow.Events(temp.Path)!; Equal(made, Path.Combine(temp.Path, "practice-" + n)); Check(Directory.Exists(made), "the copy's events folder is not there"); }
        // The start is the launcher's.
        string command = launch.Split("def command(")[1].Split("return arguments")[0]; string[] launched = Regex.Matches(command, "\"(--[a-z-]+|d3d12|safe)\"").Select(m => m.Groups[1].Value).ToArray();
        IReadOnlyList<string> arguments = PracticeWindow.Arguments(@"C:\build\project", @"C:\run\practice-1", new CopyPlace(1300, 40, 1000, 700)); Sequence(arguments.Where(launched.Contains), launched);
        Sequence(arguments, new[] { "--path", @"C:\build\project", "--rendering-driver", "d3d12", "--render-thread", "safe", "--windowed", "--log-file", Path.Combine(@"C:\run\practice-1", "godot.log"), "--resolution", "1000x700", "--position", "1300,40" });
        Check(!PracticeWindow.Arguments(null, null, default).Any(argument => argument is "--path" or "--log-file"), "a program that holds its project gets a folder");
        // A start that cannot be prepared is said, and the solve goes on.
        using var desk = new K2PracticeDesk(); var full = new PracticeWindow(_ => throw new IOException("the disk is full"), _ => throw new InvalidOperationException()) { Host = desk.Copies, Says = desk.Said.Add }; desk.Life.Beside = full; desk.Press(); desk.Yes(); for (int i = 0; i < 20; i++) full.Step(); Equal((full.At, desk.Said.Single()), (CopyAt.Refused, "The practice copy did not open: the disk is full"));
        Equal((PracticeWindow.Made("""{"folder":"C:\\solves\\one","made":{"folder":"C:\\solves\\one-practice-1","session":"s","fixture":"f"}}"""), PracticeWindow.Made("""{"folder":"C:\\solves\\one"}""")), (@"C:\solves\one-practice-1", null));
    }

    // Never A: one copy's window stands at a time, also beside another solve. Its line says there whose it is.
    private static void K2PracticeACopyIsOfItsOwnSolve()
    {
        using var desk = new K2PracticeDesk(); string Line() => desk.Beside.Line(desk.Life.Open, false)!.Value.Words;
        desk.Copies.Busy = 1; desk.Press(); desk.Yes(); string two = Path.Combine(desk.Temp.Path, "two");
        desk.Host.Opens(two, "s9"); Equal(desk.Life.Follow(), null); Equal(Line(), "The practice copy of one is being made");
        desk.Steps(); Equal(Line(), "The practice copy of one is open: show its window");
        desk.Host.Opens(desk.Solve, "s1"); Equal(desk.Life.Follow(), null); Equal(Line(), PracticeWindow.OpenWords, "at its own solve");
        desk.Started[^1].Ended = 0; desk.Steps(); desk.Host.Opens(two, "s9"); Equal(desk.Life.Follow(), null); Equal(Line(), PracticeWindow.TryWords, "a copy that closed");
        // The same of one that was opened again.
        Equal(desk.Beside.Begin(desk.Copy(1), null), null); Equal(Line(), "The practice copy of one is open: show its window");
    }

    // Never B: the program's end waits for the window of a copy that is starting, to ask it, and for nothing more.
    private static void K2PracticeACopyThatStartsIsAskedToClose()
    {
        using var desk = new K2PracticeDesk(); K2PracticeProcess copy = desk.Opens(); copy.Shows = false; desk.Beside.Leaves();
        Check(desk.Beside.Holds() && desk.Beside.Holds(), "the program goes, and the copy comes up alone"); copy.Shows = true; Check(!desk.Beside.Holds(), "the program waits for a copy that was asked"); int asked = copy.Asked;
        Check(!desk.Beside.Holds(), "it waits after all"); Equal(copy.Asked, asked, "the copy is asked twice"); Equal(desk.Told.Count, 0);
        // One that never gets a window, and one that ended meanwhile, hold nothing.
        using var none = new K2PracticeDesk(); copy = none.Opens(); copy.Shows = false; Check(none.Beside.Holds(), "the program goes"); copy.Ended = 0; Check(!none.Beside.Holds(), "the program waits for a copy that is gone");
    }

    // Never C: a program that was started again knows nothing of the copy that still runs, but its folder is locked.
    private static void K2PracticeACopyThatIsOpenStartsNoSecondWindow()
    {
        if (!OperatingSystem.IsWindows()) return;
        using var desk = new K2PracticeDesk(); Directory.CreateDirectory(desk.Copy(1)); File.WriteAllText(Path.Combine(desk.Copy(1), "journal"), "copy"); string at = Path.Combine(desk.Copy(1), "lock");
        using (var held = new FileStream(at, FileMode.Create, FileAccess.ReadWrite, FileShare.ReadWrite | FileShare.Delete))
        {
            held.Lock(0, long.MaxValue); desk.Press(); Equal(desk.Yes(SessionLifecycle.AgainArgument), new SolveCall(SolveEnd.Refused, PracticeWindow.Held)); Equal((desk.Started.Count, desk.Beside.At), (0, CopyAt.None));
            // Another copy can be made beside it.
            desk.Press(); Equal(desk.Yes().End, SolveEnd.Beside); desk.Steps(); Equal(desk.Started.Single().Of("M600_SESSION_DIR"), desk.Copy(2)); desk.Started[0].Ended = 0; desk.Steps(); held.Unlock(0, long.MaxValue);
        }
        // The file stays when its program ended, and says nothing then.
        Directory.Delete(desk.Copy(2), true); desk.Press(); Equal(desk.Yes(SessionLifecycle.AgainArgument), new SolveCall(SolveEnd.Beside)); Equal(desk.Started[^1].Of("M600_SESSION_DIR"), desk.Copy(1));
        Check(Repo("renderer/bridge/host/src/solves.rs").Contains("const LOCK_VIOLATION: i32 = 33;", StringComparison.Ordinal) && Repo("rust/c600-session/src/disk.rs").Contains("pub const LOCK: &str = \"lock\";", StringComparison.Ordinal), "the host tells an open solve another way");
    }

    // Never E: what the copy's own window says of a close that failed.
    private static void K2PracticeACopySpeaksOfItselfAsOne()
    {
        const string folder = @"C:\solves\one-practice-1";
        foreach (var (answered, stays, error, check, title) in new[] { (false, true, "the durable solve differs from the open solve", "", "The practice copy did not close"), (false, false, "a call panicked", "", "It is not known whether the practice copy closed whole"), (true, false, "", """{"whole":false,"reason":"r"}""", "The practice copy did not close whole") })
        {
            var life = new SessionLifecycle(new K2PracticeInspects(new K2P2Host(), "session.practice"), null) { CopyWindow = true }; life.Begins(false, folder); life.Start();
            SolveQuestion told = life.Closed(answered, stays, error, check)!; Equal((told.Title, told.Lines[^1]), (title, "Copy folder: " + folder));
        }
    }

    private static void K2PracticeTheWindowsStandSideBySide()
    {
        var screen = new CopyPlace(0, 0, 2560, 1400); Equal(PracticeWindow.Beside(new(100, 80, 1280, 720), screen, 32), new CopyPlace(1380, 80, 1000, 700)); Equal(PracticeWindow.Beside(new(1200, 80, 1280, 720), screen, 32), new CopyPlace(200, 80, 1000, 700), "a copy that has no place on the right covers the solve");
        // No room on either side: the lower right corner, so that the solve's title stays free. A place never leaves its screen.
        Equal(PracticeWindow.Beside(new(0, 32, 1920, 1008), new(0, 0, 1920, 1040), 32), new CopyPlace(920, 340, 1000, 700)); Equal(PracticeWindow.Beside(new(-1900, 900, 600, 400), new(-1920, 0, 1920, 1040), 32), new CopyPlace(-1300, 340, 1000, 700)); Equal(PracticeWindow.Beside(new(0, 0, 800, 600), new(0, 0, 800, 600), 32), new CopyPlace(0, 32, 800, 568));
        Equal(PracticeWindow.Beside(new(-900, 80, 800, 700), new(-1920, 0, 1920, 1040), 32), new CopyPlace(-1900, 80, 1000, 700), "a screen left of the first has no left side");
    }

    // A level of Learn has a fixture file: the copy takes the solve's place as before, and the same row leaves it.
    private static void K2PracticeALevelsFixtureKeepsItsWay()
    {
        using var desk = new K2PracticeDesk(); Equal(desk.Life.Run(SessionLifecycle.Practice, @"C:\f\fixture.json", K2P2Press).End, SolveEnd.Asked); Equal(desk.Life.Question!.Asks, SolveAsks.Row); Equal(desk.Yes().End, SolveEnd.Switched);
        Equal((desk.Life.Open.Folder, desk.Life.Open.PracticeOf, desk.Host.Arg("open"), desk.Copies.Requests.Count), (Path.Combine(desk.Temp.Path, "practice-1"), desk.Solve, null, 0)); Check(desk.Life.InCopy, "the level's copy is not marked");
        Equal(desk.Press().End, SolveEnd.Asked); Sequence(desk.Life.Question!.Lines, new[] { "Leave the practice copy and return to the solve." }); Equal(desk.Yes().End, SolveEnd.Switched); Equal((desk.Life.Open.Folder, desk.Life.InCopy), (desk.Solve, false));
        // A level's copy is none of the solve's own, which the row would offer again.
        Directory.CreateDirectory(Path.Combine(desk.Temp.Path, "practice-1")); File.WriteAllText(Path.Combine(desk.Temp.Path, "practice-1", "journal"), ""); Equal(PracticeWindow.Last(desk.Solve), null);
    }

    // Never: a copy opens and nobody knows that it has no record. The window says why none opens, and nothing starts.
    private static void K2PracticeNoCopyStartsWithoutTheRecordItShouldKeep()
    {
        try
        {
            foreach (string broken in new[] { "", "7", "7 x", "x 7", "7 0", "0 7", "7 -1" })
            {
                PracticeWindow.TakeEvidence(broken); bool refused = false;
                try { PracticeWindow.NextEvidence(); } catch (IOException error) { refused = error.Message == PracticeWindow.NoRecord; }
                Check(refused, "a copy opens without its record: '" + broken + "'");
            }
            using var folder = new TestFolder(); File.WriteAllText(Path.Combine(folder.Path, "journal"), "copy"); int started = 0;
            var beside = new PracticeWindow(_ => new CopyStart("program", Array.Empty<string>(), new Dictionary<string, string?>(), PracticeWindow.NextEvidence()), start => { started++; return new K2PracticeProcess(start); });
            Equal((beside.Begin(folder.Path, null), started, beside.At), (PracticeWindow.NoRecord, 0, CopyAt.None));
        }
        finally { PracticeWindow.TakeEvidence(null); }
        Equal(PracticeWindow.NextEvidence(), null, "a program without a record wants one");
        // The adapter tells of a copy last, when nothing can stop its start any more.
        string prepared = Repo(K2P2Source + "ShellAdapters.Practice.cs").Split("private CopyStart Prepared(string folder)")[1].Split("\n    }")[0];
        Check(prepared.IndexOf("PracticeWindow.NextEvidence()", StringComparison.Ordinal) > prepared.IndexOf("PracticeWindow.Variables(", StringComparison.Ordinal), "a copy is told that never started");
    }

    // Never: a copy that died, that the system did not start or that the program closed stands in the record as one that the solver closed,
    // or has no end there, or two.
    private static void K2PracticeTheRecordHasTheEndOfEachCopy()
    {
        using var desk = new K2PracticeDesk { Launch = 71 };
        K2PracticeProcess Next() { K2PracticeProcess copy = desk.Started.Count == 0 ? desk.Opens() : desk.Again(); Equal(desk.Told.Count, 0, "a copy that runs has an end"); return copy; }
        void Ends(CopyFate fate, uint code, string why) { desk.Steps(); desk.Beside.Goes(); Sequence(desk.Told, new[] { (desk.Launch - 1, fate, code) }, why); desk.Told.Clear(); }
        Next().Ended = 0; Ends(CopyFate.Completed, 0, "the solver closed it");
        Next().Ended = unchecked((int)0xC0000005); Ends(CopyFate.Failed, 0xC0000005, "it died");
        Next().Refused = "no such file"; Ends(CopyFate.Refused, 0, "the system started none");
        K2PracticeProcess asked = Next(); desk.Beside.Leaves(); asked.Ended = 0; Ends(CopyFate.Cancelled, 0, "the program closed it");
        K2PracticeProcess dies = Next(); desk.Beside.Leaves(); dies.Ended = 3; Ends(CopyFate.Failed, 3, "it died while it closed");
        // A close that kept unsaved text aside is a close, whoever asked for it.
        Next().Ended = SessionLifecycle.UnsavedExit; Ends(CopyFate.Completed, 4, "it was closed over unsaved text");
        K2PracticeProcess kept = Next(); desk.Beside.Leaves(); kept.Ended = SessionLifecycle.UnsavedExit; Ends(CopyFate.Cancelled, 4, "the program closed it over unsaved text");
        Next().Ended = SessionLifecycle.UnopenedExit; Ends(CopyFate.Failed, 5, "it did not open");
        // Never D: and one that could not keep a text is a fault, whoever closed it. The solver reads that it closed, and over what.
        desk.Said.Clear(); K2PracticeProcess lost = Next(); desk.Beside.Leaves(); lost.Ended = SessionLifecycle.LostExit; Ends(CopyFate.Failed, 6, "it lost a text");
        Equal((desk.Beside.At, desk.Said.Single()), (CopyAt.Closed, PracticeWindow.UnsavedWords));
        // The program goes and the copy is still there; one that ended since the last look is told as what it was.
        Next(); desk.Beside.Goes(); desk.Beside.Goes(); Sequence(desk.Told, new[] { (desk.Launch - 1, CopyFate.Unknown, 0u) }); desk.Told.Clear();
        using var late = new K2PracticeDesk { Launch = 5 }; late.Opens().Ended = 0; late.Beside.Goes(); Sequence(late.Told, new[] { (5ul, CopyFate.Completed, 0u) });
        // Outside a unit there is no record.
        using var none = new K2PracticeDesk(); none.Opens().Ended = 4; none.Steps(); none.Beside.Goes(); Equal(none.Told.Count, 0);
        // The numbers are the host's own, and the row goes before the pipe.
        string[] fates = Regex.Match(Repo("renderer/bridge/host/src/evidence.rs"), @"enum Fate \{([^}]*)\}").Groups[1].Value.Split(',', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
        foreach (CopyFate fate in Enum.GetValues<CopyFate>()) Equal(fates[(int)fate], fate.ToString());
        string own = Repo(K2P2Source + "ShellAdapters.Practice.cs"); Check(own.Contains("Evidence(16, (long)launch, (ulong)fate | (ulong)code << 8)", StringComparison.Ordinal), "the host is not told");
        K2P4InOrder(own.Split("public void Detach()")[1].Split("\n    }")[0], "the program's end", "Leaves();", "_window.Goes();", "_window.Tells"); Check(!Repo(K2P2Source + "PracticeWindow.cs").Contains("CloseHandle", StringComparison.Ordinal), "the number that a copy is given comes to mean another thing");
    }

    // Never: the program of a unit goes while its copy still closes, so that the copy is killed or its end unknown; nor does it wait without
    // an end, or on the window's thread, or outside a unit.
    private static void K2PracticeTheProgramWaitsALittleForACopyOfARecord()
    {
        using var desk = new K2PracticeDesk { Launch = 1 }; Check(!desk.Beside.Holds(), "without a copy the program waits"); K2PracticeProcess copy = desk.Opens();
        // Its window is only coming up: it is asked again once there is one, and then no more.
        copy.Shows = false; desk.Beside.Leaves(); Check(desk.Beside.Holds() && desk.Beside.Holds(), "the program goes before its copy"); int before = copy.Asked; Check(before >= 3, "a copy without a window is asked only once");
        copy.Shows = true; Check(desk.Beside.Holds() && desk.Beside.Holds(), "the program goes before its copy"); Equal(copy.Asked, before + 1); copy.Ended = 0; Check(!desk.Beside.Holds(), "the program waits for a copy that ended");
        Sequence(desk.Told, new[] { (1ul, CopyFate.Cancelled, 0u) });
        using var plain = new K2PracticeDesk(); plain.Opens(); plain.Beside.Leaves(); Check(!plain.Beside.Holds(), "outside a unit the program waits for its copy");
        string watch = Repo(K2P2Source + "Shell.cs").Split("private sealed partial class CloseWatch : Node")[1].Split("\n    }\n")[0];
        K2P4InOrder(watch, "the window's end", "var waited = System.Diagnostics.Stopwatch.GetElapsedTime(Began);", "waited < PracticeWindow.CloseLimit && ShellAdapters.Practice.Holds()", "waited > CloseControlLimit", "shell.FinishClose(");
        // The driver gives the whole program 60 seconds.
        Check(PracticeWindow.CloseLimit <= TimeSpan.FromSeconds(30), "the driver ends the program before the program does");
    }

    // Part 1 never 4, 5, 6: the copy alone gets the evidence pipe when M600_EVIDENCE is set, which it fetches from this process by itself:
    // no child inherits it, without M600_EVIDENCE nothing is computed/allocated/sent, and outside a unit nothing changes.
    private static void K2PracticeEvidencePipeForCopyOnly()
    {
        string window = Repo(K2P2Source + "PracticeWindow.cs"), adapter = Repo(K2P2Source + "ShellAdapters.Practice.cs");
        // No handle that a child inherits: another one that starts at the same moment would hold the pipe open.
        Equal(Regex.Matches(window, @"\bDuplicateHandle\(self,").Count, 1); Check(window.Contains("out IntPtr dup, 0, false, DuplicateSameAccess)", StringComparison.Ordinal) && !window.Contains("CreateProcessW", StringComparison.Ordinal),
            "a child of the program can inherit the pipe");
        Check(adapter.Contains("Evidence(12,", StringComparison.Ordinal),
            "ShellAdapters.Practice.cs does not record the opened copy launch");
        Equal(PracticeWindow.NextEvidence(), null, "without M600_EVIDENCE NextEvidence must be null");
        Equal(PracticeWindow.CopyLaunch(3UL, 1u), (3UL << 32) | 1UL, "copy launch encoding");
        // Without M600_EVIDENCE, outside a unit: CopyStart has no evidence and ordinary variables stay unchanged.
        using var desk = new K2PracticeDesk();
        K2PracticeProcess copy = desk.Opens();
        Check(copy.Start.Evidence == null && !copy.Start.Variables.ContainsKey("M600_EVIDENCE"), "outside a unit M600_EVIDENCE was set");
        // Inside a unit, the practice copy counts previews in practice-1 and resolves sibling `files`.
        using var world = new TestFolder();
        string solve = Directory.CreateDirectory(Path.Combine(world.Path, "session")).FullName;
        string files = Directory.CreateDirectory(Path.Combine(world.Path, "files")).FullName;
        string events = Directory.CreateDirectory(Path.Combine(world.Path, "events")).FullName;
        string copyEvents = PracticeWindow.Events(events)!;
        string copySolve = PracticeWindow.Next(solve);
        var unitVars = PracticeWindow.Variables(new[] { UnitSignals.Variable, "M600_EVENTS_DIR", "M600_SESSION_DIR" }, copySolve, copyEvents, false);
        var envMap = new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase) { [UnitSignals.Variable] = "1" };
        foreach (var (k, v) in unitVars) envMap[k] = v;
        using (UnitSignals? sig = UnitSignals.TryOpen(name => envMap.GetValueOrDefault(name)))
        {
            Check(sig != null, "unit practice copy did not open UnitSignals");
            Equal(sig!.SiblingFiles, files, "practice copy lost sibling files folder");
            Check(sig.RecordPreview(new UnitFrame(true, false, 3, true, 1, 5)), "practice copy did not count preview");
        }
        Equal(File.ReadAllText(Path.Combine(copyEvents, UnitSignals.PreviewsFile)), "5\n");
        if (!OperatingSystem.IsWindows()) return;
        // Real OS anonymous pipe: copy child inherits ONLY the pipe handle; a non-copy child does NOT inherit it.
        using var server = new System.IO.Pipes.AnonymousPipeServerStream(System.IO.Pipes.PipeDirection.In, HandleInheritability.None);
        ulong rawWrite = (ulong)server.ClientSafePipeHandle.DangerousGetHandle().ToInt64();
        var (parentLaunch, nonInheritableDup) = PracticeWindow.CaptureEvidence($"2 {rawWrite}");
        Equal(parentLaunch, 2UL, "parsed parent launch");
        Check(nonInheritableDup != IntPtr.Zero, "CaptureEvidence failed to duplicate pipe");
        server.DisposeLocalCopyOfClientHandle(); // close original; only nonInheritableDup remains
        ulong copyLaunch = PracticeWindow.CopyLaunch(parentLaunch, 1);
        string python = Environment.GetEnvironmentVariable("LOOKLAB_PYTHON") ?? "python";
        // As the host of the copy does (renderer/bridge/host/src/evidence.rs, os::fetched).
        string script = "import ctypes as c, msvcrt, os; k = c.WinDLL('kernel32'); v = c.c_void_p; k.OpenProcess.restype = k.GetCurrentProcess.restype = v; l, h, p = map(int, os.environ['M600_EVIDENCE'].split()); o = v(); "
            + "assert k.DuplicateHandle(v(k.OpenProcess(0x40, 0, p)), v(h), v(k.GetCurrentProcess()), c.byref(o), 0, 0, 2); fd = msvcrt.open_osfhandle(o.value, os.O_WRONLY); os.write(fd, f'{l}\\n'.encode()); os.close(fd)";
        var copyProc = new CopyProcess(new CopyStart(python, new[] { "-B", "-c", script }, new Dictionary<string, string?>(), new CopyEvidence(copyLaunch, nonInheritableDup)));
        var clock = Stopwatch.StartNew();
        while (copyProc.Ended == null && copyProc.Refused == null && clock.Elapsed.TotalSeconds < 30) Thread.Sleep(20);
        Equal(copyProc.Refused, null, "copy process refused");
        Equal(copyProc.Ended, 0, "copy process failed");
        // Spawn a non-copy child (no CopyEvidence) that stays alive for 2s; close parent's pipe handle and verify EOF arrives immediately.
        var nonCopy = new CopyProcess(new CopyStart(python, new[] { "-B", "-c", "import time; time.sleep(2)" }, new Dictionary<string, string?>()));
        Thread.Sleep(150);
        K2PracticeCloseHandle(nonInheritableDup);
        using var reader = new StreamReader(server);
        var eofClock = Stopwatch.StartNew();
        string? line = reader.ReadLine();
        string? after = reader.ReadLine();
        Check(eofClock.Elapsed.TotalSeconds < 1.5, "non-copy child held the pipe open after parent closed it");
        Equal(line, copyLaunch.ToString(System.Globalization.CultureInfo.InvariantCulture), "copy child wrote wrong launch");
        Equal(after, null, "pipe did not hit EOF");
        while (nonCopy.Ended == null && nonCopy.Refused == null && clock.Elapsed.TotalSeconds < 30) Thread.Sleep(20);
    }

    [System.Runtime.InteropServices.DllImport("kernel32.dll")]
    [return: System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.Bool)]
    private static extern bool CloseHandle(IntPtr handle);
    private static void K2PracticeCloseHandle(IntPtr handle) => CloseHandle(handle);
}
