using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// k2-b-days: Q13.4 (B-03) clock on first act, B-41 single overwrite prompt, B-42 practice copy without question,
// B-40 script contrast/motion/piece-buttons end with the run, B-22 app.exit closes window and refuses script once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2DaysTests() => new (string, Action)[]
    {
        (nameof(K2DaysClockGoesOnWithFirstAct), K2DaysClockGoesOnWithFirstAct),
        (nameof(K2DaysClockStoppedByHandAndRefusalRetry), K2DaysClockStoppedByHandAndRefusalRetry),
        (nameof(K2DaysSaveAndExportAskOnce), K2DaysSaveAndExportAskOnce),
        (nameof(K2DaysPracticeCopyOpensWithoutQuestionUnlessLoss), K2DaysPracticeCopyOpensWithoutQuestionUnlessLoss),
        (nameof(K2DaysScriptSettingsEndWithRun), K2DaysScriptSettingsEndWithRun),
        (nameof(K2DaysExitClosesWindowAndRefusesScriptOnce), K2DaysExitClosesWindowAndRefusesScriptOnce),
        (nameof(K2DaysTheMixStartsNoClock), K2DaysTheMixStartsNoClock),
        (nameof(K2DaysAStopWhileItWaitsIsKept), K2DaysAStopWhileItWaitsIsKept),
        (nameof(K2DaysTheStopIsKeptInTheFolder), K2DaysTheStopIsKeptInTheFolder),
        (nameof(K2DaysTheLastCopyHasAWayBack), K2DaysTheLastCopyHasAWayBack),
        (nameof(K2DaysOnlyTypingIsAnEdit), K2DaysOnlyTypingIsAnEdit),
        (nameof(K2DaysADialogAllowsOnlyWhatStoodThere), K2DaysADialogAllowsOnlyWhatStoodThere),
    };

    private sealed class K2DaysPersistingTimeHost : ISolveTimeHost
    {
        public readonly K2TimeHost Inner;
        public readonly HashSet<string> Stopped = new(StringComparer.Ordinal);
        public SolveTime Model { get; private set; }
        public K2DaysPersistingTimeHost(string session, long seconds)
        {
            Inner = new K2TimeHost(null, 0, seconds: seconds, running: false);
            Model = new SolveTime(this, TimeZoneInfo.Utc);
            Open(session, 5, seconds);
        }
        public void Open(string session, long order, long seconds)
        {
            Inner.Seconds = seconds; Inner.Running = false; Inner.Since = null;
            Inner.Solve.Open(session, order);
            Take();
        }
        public void Take()
        {
            foreach (CommandReceipt receipt in CommandReceipt.Read(Inner.Solve.Since((ulong)Inner.Seen)))
            {
                Inner.Seen = receipt.Sequence; Inner.At = receipt.Moment; Inner.Last = receipt;
                Model.Take(receipt);
            }
        }
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => Inner.Read(request, present);
        // The receipt comes within the call, as the window's feed gives it.
        public SentCall Send(string row, string args, UserEvent? asked, string expect) { long seen = Inner.Seen; SentCall sent = Inner.Send(row, args, asked, expect); Inner.Seen = seen; Take(); return sent; }
        public void Say(string words, bool warns) => Inner.Say(words, warns);
        public void Unsay(Func<string, bool> match) => Inner.Unsay(match);
        public bool StoppedByHand(string session) => Stopped.Contains(session);
        public string? KeepStoppedByHand(string session, bool stopped) { if (stopped) Stopped.Add(session); else Stopped.Remove(session); return Unkept; }
        public string? Unkept;
    }

    private sealed class K2DaysResearchHost : IResearchHost
    {
        public int Grants;
        public bool? Session(string folder) => false;
        public ResearchReply Open(string folder, bool again) => new("""{"job":1}""", null);
        public ResearchReply Close() => new("{}", null);
        public ResearchReply Grant(string name, string path, bool write) { Grants++; return new("""{"job":2}""", null); }
        public ResearchReply Palette() => new("""{"entries":[]}""", null);
        public ResearchReply Invoke(string row, string args) => new("""{"command":"c","request":"r","job":3}""", null);
        public ResearchReply Read(string command, string request) => new("""{"state":"loading"}""", null);
        public ResearchReply Status() => new("""{"state":"open","live_jobs":0,"grants":{},"revision":1,"research":"r1"}""", null);
        public ResearchReply Cancel(ulong job) => new("{}", null);
    }

    // Q13.4 (B-03): after opening, clock stands grey with hint "goes on with your first act"; first turn/commit/undo/script edit starts it; looking/panels do not.
    private static void K2DaysClockGoesOnWithFirstAct()
    {
        var host = new K2TimeHost("s1", 5, seconds: 60, running: false);
        host.Model.Step(0, false);
        Equal((host.Model.Running, host.Model.Waiting, host.Model.Text(0), host.Sent.Count), (false, true, "1:00", 0), "clock should stand paused and waiting on open");
        Check(host.Model.Hint?.Contains("goes on with your first act", StringComparison.OrdinalIgnoreCase) == true,
            "missing first-act hint: " + (host.Model.Hint ?? "null"));
        // Looking and moving panels do not start the clock.
        host.Solve.Did("orbit.switch"); host.Take(); host.Model.Step(1, false);
        host.Solve.Did("work.layout.set"); host.Take(); host.Model.Step(2, false);
        host.Solve.Did("layout.undo"); host.Take(); host.Model.Step(3, false);
        Equal((host.Sent.Count, host.Model.Running, host.Model.Waiting), (0, false, true), "looking or moving panels started the clock");
        // First turn starts it once.
        host.Solve.Turn(); host.Take(); host.Model.Step(4, false);
        Equal((host.Sent.Count, host.Sent.Count > 0 ? host.Sent[0].Row : "", host.Model.Running, host.Model.Waiting), (1, SolveTime.StartRow, true, false), "first turn did not start clock");
        // Second turn sends nothing more.
        host.Solve.Turn(); host.Take(); host.Model.Step(5, false);
        Equal(host.Sent.Count, 1, "second turn sent start again");
        // Commit starts a reopened clock.
        var commitHost = new K2TimeHost("s2", 3, seconds: 15, running: false);
        commitHost.Model.Step(0, false);
        commitHost.Solve.Turn(row: "operation.execute", source: "invoke"); commitHost.Take(); commitHost.Model.Step(1, false);
        Equal((commitHost.Sent.Count, commitHost.Model.Running), (1, true), "first commit did not start clock");
        // Undo starts a reopened clock.
        var undoHost = new K2TimeHost("s3", 3, seconds: 15, running: false);
        undoHost.Model.Step(0, false);
        undoHost.Solve.Turn(how: "undo", row: "session.undo"); undoHost.Take(); undoHost.Model.Step(1, false);
        Equal((undoHost.Sent.Count, undoHost.Model.Running), (1, true), "first undo did not start clock");
        // Script edit starts a reopened clock.
        var editHost = new K2TimeHost("s4", 3, seconds: 20, running: false);
        editHost.Model.Step(0, false);
        editHost.Model.ScriptEdited(); editHost.Model.Step(1, false);
        Equal((editHost.Sent.Count, editHost.Model.Running), (1, true), "first script edit did not start clock");
    }

    // Q13.4 (B-03): manual stop stays stopped across reopen and says so; refused auto-start says refusal once and retries on next act.
    private static void K2DaysClockStoppedByHandAndRefusalRetry()
    {
        var host = new K2TimeHost("s1", 5, seconds: 30, running: false);
        host.Model.Step(0, false);
        host.Refuses = "No UTC time is available.";
        host.Solve.Turn(); host.Take(); host.Model.Step(1, false);
        Equal((host.Sent.Count, host.Model.Running), (1, false), "refused auto-start count");
        Equal(host.Said.Count(s => s.Contains("No UTC time is available.", StringComparison.Ordinal)), 1, "refusal not said once");
        // Idle frames must not retry or repeat the refusal.
        for (int t = 2; t <= 5; t++) host.Model.Step(t, false);
        Equal((host.Sent.Count, host.Said.Count), (1, 1), "idle frames retried refused auto-start");
        // Next act tries again and starts.
        host.Refuses = null;
        host.Solve.Turn(); host.Take(); host.Model.Step(6, false);
        Equal((host.Sent.Count, host.Model.Running), (2, true), "next act did not retry after refusal");
        // Manual stop persists across reopen of the same solve and stays stopped on further acts.
        var persisted = new K2DaysPersistingTimeHost("s9", 45);
        persisted.Model.Step(0, false);
        persisted.Model.Press(SolveTime.StartRow, UserEvent.Click("session timer"), 1); persisted.Take(); persisted.Model.Step(1, false);
        persisted.Model.Press(SolveTime.StopRow, UserEvent.Click("session timer"), 2); persisted.Take(); persisted.Model.Step(2, false);
        Equal((persisted.Model.Running, persisted.Model.StoppedByHand, persisted.Stopped.Contains("s9")), (false, true, true), "manual stop not kept");
        Check(persisted.Model.Hint?.Contains("Stopped by hand", StringComparison.Ordinal) == true, "manual stop hint missing: " + (persisted.Model.Hint ?? "null"));
        // Reopen the same solve: still stopped by hand, says so, and turns/script edits do not start it.
        persisted.Model.Clear();
        persisted.Open("s9", 6, 45);
        persisted.Model.Step(10, false);
        Equal((persisted.Model.Running, persisted.Model.Waiting, persisted.Model.StoppedByHand, persisted.Model.Hint), (false, false, true, SolveTime.StoppedHint), "reopened manual stop");
        int sentBefore = persisted.Inner.Sent.Count;
        persisted.Inner.Solve.Turn(); persisted.Take(); persisted.Model.Step(11, false);
        persisted.Model.ScriptEdited(); persisted.Model.Step(12, false);
        Equal((persisted.Inner.Sent.Count, persisted.Model.Running), (sentBefore, false), "acts restarted manually stopped clock after reopen");
    }

    // B-41: native save dialog overwrite asks once (program does not ask again); typed path asks once in program.
    private static void K2DaysSaveAndExportAskOnce()
    {
        using var world = new TestFolder();
        string files = Directory.CreateDirectory(Path.Combine(world.Path, "files")).FullName;
        var host = new K2P3Host();
        string there = host.File("kept.6cs", "mine", files);
        File.WriteAllText(there, "mine");
        host.Run("file.document.new", "script");
        // Drive FileChoice + SessionServices.Choose with a native Save dialog confirming an existing file.
        Action<IReadOnlyList<string>, int>? answer = null;
        var choice = new FileChoice((_, _, reply) => { answer = reply; return null; });
        var chosen = host.Services.Choose(K2SaveAs, null, "Save As", () => choice.DialogConfirmed);
        Check(chosen != null, "Choose returned null for unnamed SaveAs");
        bool sawConfirmed = false;
        Equal(choice.Ask(chosen!.Value.Question, paths => { sawConfirmed = choice.DialogConfirmed; chosen.Value.Chosen(paths[0]); }), null);
        answer!(new[] { there }, 0);
        Equal((sawConfirmed, choice.DialogConfirmed, host.Services.Asks, host.Disk[there]), (true, false, false, ""), "native Save dialog overwrite asked a second time");
        // If FileQuestion.Named appends a missing extension, the native dialog did not confirm that other path.
        bool appendedConfirmed = true;
        Equal(choice.Ask(new FileQuestion(FileAsk.Save, "Save", "a.6cs", new FileKind("Scripts", ".6cs")), _ => appendedConfirmed = choice.DialogConfirmed), null);
        answer!(new[] { Path.Combine(files, "other") }, 0);
        Equal(appendedConfirmed, false, "appended-extension path wrongly marked dialog-confirmed");
        // Typed path over existing file (no dialog) still asks once.
        string typedTarget = host.File("typed.6cs", "keep me", files);
        host.Run(K2SaveAs, typedTarget);
        Equal((host.Services.Asks, host.Disk[typedTarget]), (true, "keep me"), "typed SaveAs over existing file must ask once");
        // ResearchDesk.Export: dialog-confirmed overwrite skips second prompt; non-dialog overwrite asks once.
        string existing = Path.Combine(world.Path, "bundle.json");
        File.WriteAllText(existing, "{}");
        var rHost = new K2DaysResearchHost();
        int rAsks = 0;
        var desk = new ResearchDesk(rHost, (_, _) => { }) { Replaces = (_, yes) => { rAsks++; yes(); } };
        desk.Open(world.Path, false); desk.Step(1);
        desk.Export(ResearchRows.Save, "rec-1", existing, replace: true);
        Equal((rAsks, rHost.Grants), (0, 1), "ResearchDesk.Export asked again after dialog confirmed");
        var rHost2 = new K2DaysResearchHost();
        int rAsks2 = 0;
        var desk2 = new ResearchDesk(rHost2, (_, _) => { }) { Replaces = (_, yes) => { rAsks2++; yes(); } };
        desk2.Open(world.Path, false); desk2.Step(1);
        desk2.Export(ResearchRows.Save, "rec-1", existing, replace: false);
        Equal((rAsks2, rHost2.Grants), (1, 1), "ResearchDesk.Export did not ask for unconfirmed overwrite");
        // Shell adapters pass FileDialogs.Files.DialogConfirmed.
        Check(Repo("renderer/shell/project/ShellAdapters.Services.cs").Contains("DialogConfirmed", StringComparison.Ordinal), "ServicesAdapter does not pass dialog overwrite confirmation");
        Check(Repo("renderer/shell/project/ResearchLive.cs").Contains("DialogConfirmed", StringComparison.Ordinal), "ResearchLive does not pass dialog overwrite confirmation");
        Check(Repo("renderer/shell/project/ShellAdapters.Record.cs").Contains("DialogConfirmed", StringComparison.Ordinal), "RecordAdapter does not pass dialog overwrite confirmation");
    }

    // B-42: practice copy opens without a question unless something would be lost by it, in which case the question names what.
    private static void K2DaysPracticeCopyOpensWithoutQuestionUnlessLoss()
    {
        using var desk = new K2PracticeDesk();
        // Script without solver event is still refused.
        Equal(desk.Life.Run(SessionLifecycle.Practice, null, null), new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly), "script opened practice copy");
        // Plain practice copy opens in its own window: nothing is lost, so no question.
        Equal(desk.Press(), new SolveCall(SolveEnd.Beside), "plain practice copy asked a question");
        Equal(desk.Life.Question, null, "plain practice copy left a question");
        desk.Steps();
        Equal((desk.Started.Count, desk.Beside.At), (1, CopyAt.Open), "plain practice copy did not start");
        // Fixture practice copy with nothing unsaved: opens directly without a question.
        using var clean = new K2PracticeDesk();
        Equal(clean.Life.Run(SessionLifecycle.Practice, @"C:\f\fixture.json", null), new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly), "script opened fixture practice copy");
        Equal(clean.Life.Run(SessionLifecycle.Practice, @"C:\f\fixture.json", UserEvent.Click("learn")).End, SolveEnd.Switched, "clean fixture copy asked a question");
        Equal(clean.Life.Question, null, "clean fixture copy left a question");
        // Fixture practice copy WITH unsaved text: asks and names the unsaved document.
        var dirty = new K2P2Window();
        string id = dirty.Text("let x = 1;");
        Equal(dirty.Life.Run(SessionLifecycle.Practice, @"C:\f\fixture.json", UserEvent.Click("learn")).End, SolveEnd.Asked, "dirty fixture copy did not ask");
        Equal(dirty.Life.Question!.Texts.Select(t => t.Id).Single(), id, "question did not name unsaved document");
        // Fixture practice copy WITH typed draft drop: asks and names what would be lost.
        using var typed = new K2PracticeDesk();
        typed.Life.Drops = () => new[] { new Loss("a typed word") };
        Equal(typed.Life.Run(SessionLifecycle.Practice, @"C:\f\fixture.json", UserEvent.Click("learn")).End, SolveEnd.Asked, "typed-draft fixture copy did not ask");
        Check(typed.Life.Question!.Lines.Any(line => line.Contains("a typed word", StringComparison.Ordinal)), "question did not say what would be lost");
    }

    // B-40: script changes to contrast, motion, or piece buttons end with the run; hand changes persist across restarts.
    private static void K2DaysScriptSettingsEndWithRun()
    {
        using var folder = new TestFolder();
        var (window, own, _) = SettingsOpen(folder);
        // Person sets contrast=true, motion=false, piece_buttons=false by hand.
        window.Tune(a => { a.HighContrast = true; a.ReducedMotion = false; a.PieceButtons = false; });
        Equal(own.Keep(window.Look), null, "hand settings not saved");
        // Script changes all three: active in this run, marked ThisRun in Settings and OwnChanges, NOT written to disk.
        own.Script("high_contrast", window.Look, () => { window.Tune(a => a.HighContrast = false); own.Keep(window.Look); });
        own.Script("reduced_motion", window.Look, () => { window.Tune(a => a.ReducedMotion = true); own.Keep(window.Look); });
        own.Script("piece_buttons", window.Look, () => { window.Tune(a => a.PieceButtons = true); own.Keep(window.Look); });
        Equal((window.Look.HighContrast, window.Look.ReducedMotion, window.Look.PieceButtons), (false, true, true), "script changes not active in this run");
        Check(own.IsRunOnly("high_contrast") && own.IsRunOnly("theme.contrast") && own.IsRunOnly("appearance.contrast"), "contrast not marked run-only");
        Check(own.IsRunOnly("reduced_motion") && own.IsRunOnly("theme.motion") && own.IsRunOnly("motion.reduced"), "motion not marked run-only");
        Check(own.IsRunOnly("piece_buttons") && own.IsRunOnly("theme.buttons") && own.IsRunOnly("appearance.buttons"), "buttons not marked run-only");
        // SettingsList marks script-changed settings as for this run only.
        IReadOnlyList<Setting> listed = SettingsList.Of(window.Look, thisRun: own.IsRunOnly);
        Setting motionSetting = SettingsList.Named(listed, "motion.reduced")!;
        Check(motionSetting.ThisRun && motionSetting.DefaultLine.Contains("For this run only", StringComparison.Ordinal), "SettingsList did not mark run-only: " + motionSetting.DefaultLine);
        // OverlaySession.Own marks them "This run only" (not Kept, not CanKeep, not Lost on close).
        OwnChange motionOwn = window.Overlay.Own().Single(c => c.Place == "theme.motion");
        Equal((motionOwn.Kept, motionOwn.CanKeep, motionOwn.Note), (false, false, OwnChanges.ThisRun), "OverlaySession.Own did not mark This run only");
        // Saving another setting by hand must still keep the person's saved contrast/motion/buttons on disk.
        window.Tune(a => a.Sound.Muted = true);
        Equal(own.Keep(window.Look), null, "later hand change failed");
        // Restart: person's own settings stand again; script's changes ended with the run.
        var (restarted, own2, _) = SettingsOpen(folder);
        Equal((restarted.Look.HighContrast, restarted.Look.ReducedMotion, restarted.Look.PieceButtons, restarted.Look.Sound.Muted),
            (true, false, false, true), "restart did not restore person's settings");
        // Setting motion by hand after a script change persists it across restart.
        own2.Script("reduced_motion", restarted.Look, () => { restarted.Tune(a => a.ReducedMotion = true); own2.Keep(restarted.Look); });
        own2.ByHand("reduced_motion");
        Equal(own2.Keep(restarted.Look), null);
        var (restarted2, _, _) = SettingsOpen(folder);
        Equal(restarted2.Look.ReducedMotion, true, "hand setting after script change did not persist");
        // Shell wiring routes contrast, motion, and piece buttons through RowsSettings.Edit.
        Check(Repo("renderer/shell/project/D03/RowsA.cs").Contains("RowsSettings.Edit(", StringComparison.Ordinal), "RowsA contrast row does not distinguish script from hand");
        Check(Repo("renderer/shell/project/ShellChrome.cs").Contains("RowsSettings.Edit(", StringComparison.Ordinal), "ShellChrome motion row does not distinguish script from hand");
        Check(Repo("renderer/shell/project/ShellAdapters.Piece.cs").Contains("RowsSettings.Edit(", StringComparison.Ordinal), "PieceAdapter buttons row does not distinguish script from hand");
    }

    // B-22: app.exit closes via the window's close request (with unsaved-text questions); script request refused once with one sentence.
    private static void K2DaysExitClosesWindowAndRefusesScriptOnce()
    {
        // Palette click asks window to leave (same path as close button).
        var (_, solve) = K2P2Open();
        Equal(solve.Run(SessionLifecycle.Exit, null, UserEvent.Click("command palette")), new SolveCall(SolveEnd.Leaves), "palette app.exit did not leave");
        // Script request (asked == null) is refused once with one sentence.
        Equal(solve.Run(SessionLifecycle.Exit, null, null), new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly), "script app.exit not refused");
        // SessionGate must also refuse app.exit without a solver event, and allow it with one.
        var (_, _, registry, _) = K2C1Product();
        var host = new K2P1Host();
        var feed = new SessionFeed(registry);
        var gate = new SessionGate(registry, feed, host);
        SentCall sent = gate.Send(SessionLifecycle.Exit, "{}", null);
        Equal((sent.State, sent.Why, host.Sent.Length), (SentState.NotSent, SessionGate.SolverOnly, 0), "SessionGate let script send app.exit");
        SentCall solverSent = gate.Send(SessionLifecycle.Exit, "{}", UserEvent.Click("window close"));
        Equal((solverSent.State, host.Sent.Length), (SentState.Ended, 1), "SessionGate blocked solver app.exit");
        // LifecycleAdapter without _lifecycle and ShellChrome sample mode must refuse script app.exit and allow solver app.exit.
        string adapter = Repo("renderer/shell/project/ShellAdapters.Lifecycle.cs");
        string exec = adapter.Split("public void Execute(")[1].Split("var call = lifecycle.Run")[0];
        Check(exec.Contains("if (asked == null) Refuse(seat, command, SessionGate.SolverOnly);", StringComparison.Ordinal), "LifecycleAdapter without lifecycle does not refuse script app.exit");
        string chrome = Repo("renderer/shell/project/ShellChrome.cs");
        Check(chrome.Contains("case SessionLifecycle.Exit:", StringComparison.Ordinal), "ShellChrome does not handle app.exit outside live adapters");
    }

    // The clock over a mix's own feed, in the window's order: the mix has each receipt before the clock (LifecycleAdapter.TakeTime).
    // The host refuses every start, so that each act asks for one.
    private sealed class K2DaysMixClock
    {
        private readonly K2TimeHost time = new(session: null, order: 0) { Refuses = "No UTC time is available." };
        private readonly SessionLifecycle life;
        private CommandReceipt last;
        private double now;
        public int Starts { get { time.Model.Step(++now, false); return time.Sent.Count(one => one.Row == SolveTime.StartRow); } }
        public K2DaysMixClock(SessionFeed feed, SessionLifecycle life)
        {
            this.life = life; Take(last = feed.Last!); feed.Received += Take;
            Equal((time.Model.Open, Starts), (true, 0), "the clock has no solve, or starts at its opening");
        }
        public void Take(CommandReceipt receipt) { time.At = (last = receipt).Moment; time.Model.Take(receipt, life.Mixed(receipt)); }
        // A receipt of the present solve as the host gives one for this row.
        public void Did(string row, string source, ulong? preview = null) =>
            Take(last with { Sequence = last.Sequence + 1, Row = row, Source = source, Preview = preview, Job = null, Outcome = CommandOutcome.Committed, Changed = HistoryChange.Mechanical, Way = HistoryWay.Step });
    }

    // Never: the program's own mix starts the clock. The next act of the person does, once.
    private static void K2DaysTheMixStartsNoClock()
    {
        void Then(K2DaysMixClock clock, SolveMix mix, string what)
        {
            Equal((mix.At, clock.Starts), (MixAt.Mixed, 0), what + ": the mix started the clock " + mix.Why);
            clock.Did("twist.apply", "key"); Equal(clock.Starts, 1, what + ": the first turn after it");
        }
        // Standard, and a preview of the person's own that they commit after it.
        (K2MixHost host, SessionLifecycle life, SolveMix mix, _) = K2MixBegin(); var clock = new K2DaysMixClock(host.Feed, life);
        host.Run(mix); Then(clock, mix, "standard");
        (host, life, mix, _) = K2MixBegin(); clock = new K2DaysMixClock(host.Feed, life); host.Run(mix); life.Unmix(); Equal(clock.Starts, 0);
        clock.Did(K2MixCommit, "invoke", 4711); Equal(clock.Starts, 1, "a commit of the person's own");
        // A turn that the host ended while the mix sent something is the person's.
        (host, life, mix, _) = K2MixBegin(); clock = new K2DaysMixClock(host.Feed, life); K2DaysMixClock standing = clock;
        host.Bends = (row, step) => { if (row == K2MixScramble) standing.Did("twist.apply", "key"); return step; };
        host.Run(mix); Equal(clock.Starts, 1, "a turn between two steps of the mix");
        // Jumbling: at once, and as a job whose receipt comes later.
        foreach (bool slow in new[] { false, true })
        {
            (K2JMixHost jumbled, life, mix, _) = K2JMixBegin(); jumbled.Long = slow; clock = new K2DaysMixClock(jumbled.Feed, life);
            for (int n = 0; n < 60 && mix.Live && !jumbled.Runs; n++) { mix.Step(); jumbled.Now += .1; jumbled.Frame(); }
            if (slow) { Check(jumbled.Runs, "the commit does not run on"); jumbled.Ends(); mix.Step(); }
            Then(clock, mix, slow ? "a long jumbled commit" : "jumbled");
        }
        // Nobody told how the commit ended. The solve's history said it, and the receipt comes after the question went.
        (host, life, mix, _) = K2MixBegin(); clock = new K2DaysMixClock(host.Feed, life); ulong committed = 0; SolveTold<SolveHistoryPage>? head = null; host.Heads = () => head;
        host.Refuses[K2MixCommit] = "KN5:unknown_outcome.commit_fate: the commit's end is not known"; host.Run(mix); Equal(mix.At, MixAt.Unknown);
        committed = JsonNode.Parse(host.Args[host.Calls.LastIndexOf(K2MixCommit)])!["preview"]!.GetValue<ulong>();
        host.Refuses.Clear(); head = K2LeftHead(K2MixCommit, K2LeftScramble, 1); host.Now += SolveMix.Patience; life.StepMix(); Equal((mix.At, clock.Starts), (MixAt.Mixed, 0), "looked up");
        life.Unmix(); clock.Did(K2MixCommit, "job", committed); Then(clock, mix, "a receipt that came late");
        // Another window staged it, and the person finishes it here.
        (host, life) = K2LeftOpen(K2LeftHead(K2MixScramble)); mix = life.Mix!; clock = new K2DaysMixClock(host.Feed, life);
        mix.Again(K2P2Press); host.Run(mix); Then(clock, mix, "a mix that was found");
        // The window asks in that order.
        string adapter = Repo("renderer/shell/project/ShellAdapters.Lifecycle.cs");
        Check(adapter.Contains("_time?.Take(receipt, _lifecycle?.Mixed(receipt) == true)", StringComparison.Ordinal), "the clock is not told of the mix");
    }

    // A stop by hand while the clock stands and waits for the first act: it goes on standing, also after a restart, and nothing is refused.
    private static void K2DaysAStopWhileItWaitsIsKept()
    {
        UserEvent press = UserEvent.Click("session timer");
        foreach (bool waits in new[] { false, true })
        {
            var host = new K2DaysPersistingTimeHost("s1", 60); host.Model.Step(0, false); Equal(host.Model.Waiting, true); int changed = 0; host.Model.Changed += () => changed++;
            host.Model.Press(SolveTime.StopRow, press, 1, waits); host.Model.Step(2, false);
            Equal((host.Model.StoppedByHand, host.Model.Waiting, host.Stopped.Contains("s1"), host.Inner.Sent.Count, host.Inner.Said.Count), (true, false, true, 0, 0), "the stop is not kept, or answered with a message");
            Check(changed > 0, "the cell is not told"); Equal(host.Model.Hint, SolveTime.StoppedHint);
            host.Inner.Solve.Turn(); host.Take(); host.Model.Step(3, false); Equal(host.Inner.Sent.Count, 0, "the next act starts a clock that was stopped");
            host.Model.Clear(); host.Open("s1", 6, 60); host.Model.Step(4, false); host.Inner.Solve.Turn(); host.Take(); host.Model.Step(5, false); Equal((host.Model.StoppedByHand, host.Inner.Sent.Count), (true, 0), "after a restart");
            host.Model.Press(SolveTime.StartRow, press, 6); host.Take(); host.Model.Step(6, false); Equal((host.Model.Running, host.Stopped.Count), (true, 0), "the start by hand");
        }
        // The act came first and its start is on its way: the stop is the last word.
        var late = new K2DaysPersistingTimeHost("s2", 60); late.Model.Step(0, false); late.Inner.Solve.Turn(); late.Take(); late.Model.Press(SolveTime.StopRow, press, 1); late.Model.Step(2, false);
        Equal((late.Model.StoppedByHand, late.Inner.Sent.Count), (true, 0), "the start of an act before the stop");
        // A script cannot say it, and a second stop has the host's own words.
        late = new K2DaysPersistingTimeHost("s3", 60); late.Model.Step(0, false); late.Model.Press(SolveTime.StopRow, null, 1); Equal((late.Model.StoppedByHand, late.Inner.Said.Single()), (false, "! " + SessionGate.SolverOnly));
        // What could not be kept is said once.
        late.Unkept = "not kept"; late.Model.Press(SolveTime.StopRow, press, 2); late.Model.Step(3, false); late.Model.Step(4, false); Equal(late.Inner.Said.Count(line => line == "! not kept"), 1, "a stop that is not kept");
        // The cell has the way, behind the key, so that the key stays where it is under the pointer; so does the word for a stopped clock.
        string cell = Repo("tools/looklab/app/Chrome/Ui/SessionCells.cs");
        K2P4InOrder(cell, "the cell", "line.AddChild(key);", "stay.Pressed += () => Safe.Raise(Command, SolveTime.StopRow);", "line.AddChild(stay);", "line.AddChild(status);", "stay.Visible = waiting;");
    }

    // The stop is in the solve's own folder: whole or not at all, and the word of the person stands where the file does not read.
    private static void K2DaysTheStopIsKeptInTheFolder()
    {
        using var temp = new TestFolder(); string solve = Directory.CreateDirectory(Path.Combine(temp.Path, "solve")).FullName, file = Path.Combine(solve, StoppedClock.FileName);
        string[] There() => Directory.GetFileSystemEntries(solve).Select(one => Path.GetFileName(one)!).ToArray();
        Equal((StoppedClock.Read(solve, "s1"), StoppedClock.Read(null, "s1"), StoppedClock.Keep(null, "s1", true), StoppedClock.Keep(solve, "s1", false)), (false, false, null, null)); Equal(There().Length, 0);
        Equal(StoppedClock.Keep(solve, "s1", true), null); Sequence(There(), new[] { StoppedClock.FileName }, "beside the mark"); Equal((StoppedClock.Read(solve, "s1"), StoppedClock.Read(solve, "s2")), (true, false), "written and read again");
        // Damaged in any way it still says that somebody stopped it. The start by hand ends that.
        string whole = File.ReadAllText(file);
        foreach (string damaged in new[] { "", whole[..(whole.Length / 2)], "\0\0\0\0", "[]", "{}", "{\"stopped\":4}" }) { File.WriteAllText(file, damaged); Equal(StoppedClock.Read(solve, "s1"), true, "damaged: " + damaged); }
        Equal(StoppedClock.Keep(solve, "s1", false), null); Equal((StoppedClock.Read(solve, "s1"), There().Length), (false, 0));
        // A folder that takes no file: here a file stands in its place, and then the mark's name is taken by a folder, so that only the last step fails.
        string none = Path.Combine(temp.Path, "none"); File.WriteAllText(none, "x"); Equal(StoppedClock.Keep(none, "s1", true), StoppedClock.Unwritten); Equal(File.ReadAllText(none), "x");
        Directory.CreateDirectory(Path.Combine(file, "in")); Equal(StoppedClock.Keep(solve, "s1", true), StoppedClock.Unwritten); Sequence(There(), new[] { StoppedClock.FileName }, "a half file stays"); Directory.Delete(file, true);
        if (OperatingSystem.IsWindows())
        {
            // A folder that is read-only for this user, by the system's own rule for it.
            string user = Environment.UserDomainName + "\\" + Environment.UserName; void Rule(params string[] words) { using var set = System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("icacls", words) { RedirectStandardOutput = true, RedirectStandardError = true })!; set.StandardOutput.ReadToEnd(); set.WaitForExit(); Equal(set.ExitCode, 0, "icacls"); }
            Rule(solve, "/deny", user + ":(WD,AD)");
            try { Equal(StoppedClock.Keep(solve, "s1", true), StoppedClock.Unwritten, "a read-only folder"); Equal((StoppedClock.Read(solve, "s1"), There().Length), (false, 0)); }
            finally { Rule(solve, "/remove:d", user); }
            Equal(StoppedClock.Keep(solve, "s1", true), null);
            // A mark that cannot go is told too.
            using (new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.None)) { Equal(StoppedClock.Keep(solve, "s1", false), StoppedClock.Unwritten, "a file that is held"); Equal(StoppedClock.Read(solve, "s1"), true); }
        }
        Check(StoppedClock.Unwritten.Length is > 0 and < 120 && !StoppedClock.Unwritten.Contains('\n'), "one sentence");
        Check(Repo("renderer/shell/project/ShellAdapters.Lifecycle.cs").Contains("StoppedClock.Keep(folder(), session, stopped)", StringComparison.Ordinal), "the window keeps no stop");
    }

    // B-42: the last copy has a way back beside the way to a new one, without a question, and only where one is there.
    private static void K2DaysTheLastCopyHasAWayBack()
    {
        using var desk = new K2PracticeDesk(); string? Back() => desk.Beside.Back(desk.Life.Open, false);
        SolveCall Again() => desk.Life.Run(SessionLifecycle.Practice, SessionLifecycle.AgainArgument, UserEvent.Click("practice line"));
        Equal(Back(), null, "no copy was made yet"); K2PracticeProcess copy = desk.Opens(); Equal(Back(), null, "the copy stands, and the line shows its window");
        copy.Ended = 0; desk.Steps(); Equal((Back(), desk.Beside.Line(desk.Life.Open, false)), (PracticeWindow.AgainWords, (PracticeWindow.TryWords, true)), "the copy that was closed");
        Equal((desk.Beside.Back(desk.Life.Open, true), desk.Beside.Back(OpenSolve.None, false)), (null, null), "in the copy's own window, and with no solve"); Equal(Back(), PracticeWindow.AgainWords);
        Equal(Again(), new SolveCall(SolveEnd.Beside)); Equal((desk.Life.Question, desk.Copies.Requests.Count, desk.Started.Count, desk.Started[^1].Of("M600_SESSION_DIR")), (null, 1, 2, desk.Copy(1)), "the last copy itself, and no new one");
        // Of two copies it is the newest, and another solve has none.
        desk.Started[^1].Ended = 0; desk.Steps(); desk.Opens().Ended = 0; desk.Steps(); Equal(Again(), new SolveCall(SolveEnd.Beside)); Equal(desk.Started[^1].Of("M600_SESSION_DIR"), desk.Copy(2)); desk.Started[^1].Ended = 0; desk.Steps();
        string two = Directory.CreateDirectory(Path.Combine(desk.Temp.Path, "two")).FullName; desk.Host.Opens(two, "s9"); Equal(desk.Life.Follow(), null); Equal(Back(), null, "the copy of another solve"); desk.Host.Opens(desk.Solve, "s1"); Equal(desk.Life.Follow(), null); Equal(Back(), PracticeWindow.AgainWords);
        // Copies that somebody took away meanwhile: the press says so, and the way goes.
        foreach (int n in new[] { 1, 2 }) Directory.Delete(desk.Copy(n), true); Equal(Again(), new SolveCall(SolveEnd.Refused, PracticeWindow.Gone)); Equal(Back(), null, "a way to nothing");
        // The window has it as a second button by the same row, and the question that asked before is gone.
        string adapter = Repo("renderer/shell/project/ShellAdapters.Practice.cs"), life = Repo("renderer/shell/project/SessionLifecycle.cs") + Repo("renderer/shell/project/ShellAdapters.Lifecycle.cs");
        Check(adapter.Contains("_seat?.Run(SessionLifecycle.Practice, argument, UserEvent.Click(\"practice line\"))", StringComparison.Ordinal) && adapter.Contains("AgainName, SessionLifecycle.AgainArgument", StringComparison.Ordinal), "no second button");
        foreach (string gone in new[] { "SolveAsks.Copy", "AgainWord", "AnotherWord" }) Check(!life.Contains(gone, StringComparison.Ordinal), gone + " is still there");
    }

    // An edit is what the person changes in the field, when they change it. What goes to the session later, or by the program, is none.
    private static void K2DaysOnlyTypingIsAnEdit()
    {
        var host = new K2P3Host(); int edits = 0; host.Services.Field.Edited += () => edits++;
        host.Run("file.document.new", "script"); var box = new K2P3Box(host); Equal(edits, 0, "a new script");
        box.Type("let x = 1;"); Equal((edits, host.Texts), (1, "let x = 1;"), "a letter");
        box.Back(); Equal(edits, 2, "a step back in the field");
        host.Services.Give(); host.Services.Settle(); host.Services.Field.Bind(true); host.Services.Field.Typed(); Equal(edits, 2, "a leaving with nothing typed");
        // The session is busy: the change counts at once, and not again when it goes.
        host.Act = "a mix"; box.Type("let y = 2;"); Equal(edits, 3, "a letter while the session waits"); Check(host.Services.Unsent.Why != null, "it does not wait");
        host.Act = null; host.Services.Give(); host.Services.Settle(); Equal((edits, host.Texts), (3, "let y = 2;"), "the text that goes on leaving");
        // The engine tells of a change at the end of the step, and something may have read the field before that.
        box.Type("let z = 3;", told: false); host.Services.Field.Held(); Equal(edits, 3); host.Services.Field.Typed(); Equal(edits, 4, "a change that is told late");
        box.Type("let z = 4;", told: false); host.Services.Give(); host.Services.Field.Code = null; host.Services.Field.Typed(); Equal((edits, host.Texts), (4, "let z = 4;"), "the field is gone when it tells");
        // A text that the program puts into a new script, and a script that comes into view.
        _ = new K2P3Box(host); Equal(host.Services.Field.Fresh("let word = 5;", K2P3Press), null); host.Services.Field.Typed(); Equal(edits, 4, "a text of the program's");
        // The window's one signal is the field's own.
        Check(Repo("renderer/shell/project/ShellAdapters.Services.cs").Contains("public void Typed() => _services?.Field.Typed();", StringComparison.Ordinal), "the signal goes elsewhere");
        Check(Repo("renderer/shell/project/ShellAdapters.Services.cs").Contains("services.Field.Edited += ShellAdapters.Lifecycle.ScriptEdited;", StringComparison.Ordinal), "the clock is not told");
    }

    // B-41: the dialog's yes is for the file that stood there. One that comes later is asked about as ever.
    private static void K2DaysADialogAllowsOnlyWhatStoodThere()
    {
        using var temp = new TestFolder(); Action<IReadOnlyList<string>, int>? answer = null; var choice = new FileChoice((_, _, reply) => { answer = reply; return null; });
        string path = Path.Combine(temp.Path, "log.c600log");
        foreach (bool there in new[] { false, true })
        {
            var host = new K2P3Host(); if (there) { File.WriteAllText(path, "mine"); host.Disk[path] = "mine"; }
            var (question, chosen) = host.Services.Choose(K2Export, null, "Export", () => choice.DialogConfirmed)!.Value;
            // While the job runs, somebody else writes a file of that name.
            host.Admitted = () => host.Disk[path] = "theirs";
            Equal(choice.Ask(question, paths => chosen(paths[0])), null); answer!(new[] { path }, 0); host.Finish(host.Feed.Jobs.Live.Single().Job);
            Equal((host.Asks(), host.Disk[path] == "theirs"), there ? (null, false) : (Path.GetFileName(temp.Path) + "/log.c600log", true), there ? "a file that the dialog asked about" : "a file that came after the dialog is written over unasked");
            Equal(choice.DialogConfirmed, false);
        }
        File.Delete(path); bool? confirmed = null; Equal(choice.Ask(new FileQuestion(FileAsk.Save, "Save", "log.c600log", new FileKind("Logs", ".c600log")), _ => confirmed = choice.DialogConfirmed), null); answer!(new[] { path }, 0); Equal(confirmed, false, "absent stays absent");
    }
}
