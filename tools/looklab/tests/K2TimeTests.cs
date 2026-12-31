using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2: the window shows the kept time of a solve (SolveTime.cs, SolveReadings.cs, TimerCell, ShellSession, ShellAdapters.Lifecycle).
// First the six "must never happen" tests, then counting/reconciliation, interruption, hints, refusals, sample clock and wiring.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2TimeTests() => new (string, Action)[]
    {
        (nameof(K2TimeNeverStartsByItself), K2TimeNeverStartsByItself),
        (nameof(K2TimeNeverShowsAnotherSolvesTime), K2TimeNeverShowsAnotherSolvesTime),
        (nameof(K2TimeNeverShowsUnknownAsZero), K2TimeNeverShowsUnknownAsZero),
        (nameof(K2TimeNeverLosesOrDoublesAPressWhileWaiting), K2TimeNeverLosesOrDoublesAPressWhileWaiting),
        (nameof(K2TimeNeverReadsEveryFrame), K2TimeNeverReadsEveryFrame),
        (nameof(K2TimeNeverPromisesCertifies), K2TimeNeverPromisesCertifies),
        (nameof(K2TimeCountsMonotonicallyWithinOneSecond), K2TimeCountsMonotonicallyWithinOneSecond),
        (nameof(K2TimeShowsInterruptionOnceAndRefusalInHostWords), K2TimeShowsInterruptionOnceAndRefusalInHostWords),
        (nameof(K2TimeHintsUnknownAndOlderSolve), K2TimeHintsUnknownAndOlderSolve),
        (nameof(K2TimeWiredInWindowAndNowhereElse), K2TimeWiredInWindowAndNowhereElse),
    };

    private sealed class K2TimeHost : ISolveTimeHost
    {
        public readonly K2EvHost Solve = new();
        public readonly SolveTime Model;
        public readonly List<(string Row, string Args, UserEvent? Asked, string Expect)> Sent = new();
        public readonly List<string> Said = new();
        public int Reads, Unsaid;
        public long? Seconds;
        public bool Running, Interrupted, Fails;
        public string? Since, Notice, Refuses, AnswerMessage;
        public ulong? NextJob;
        public long Seen;
        public SolveMoment? At;
        public CommandReceipt? Last;

        public K2TimeHost(string? session = "s1", long order = 1, long? seconds = 0, bool running = false)
        {
            Model = new SolveTime(this, TimeZoneInfo.Utc);
            Seconds = seconds; Running = running;
            if (session != null) { Solve.Open(session, order); Take(); }
        }

        public void Take()
        {
            foreach (CommandReceipt receipt in CommandReceipt.Read(Solve.Since((ulong)Seen)))
            {
                Seen = receipt.Sequence; At = receipt.Moment; Last = receipt;
                Model.Take(receipt);
            }
        }

        public string TimeAnswer(SolveMoment at, long? seconds, bool running, string? since, bool interrupted, string? notice)
        {
            var value = new JsonObject
            {
                ["seconds"] = seconds,
                ["running"] = running,
                ["since"] = since,
                ["interrupted"] = interrupted,
            };
            if (notice != null) value["notice"] = notice;
            return JsonSerializer.Serialize(new
            {
                version = 1,
                read = "solve.time",
                request = new { read = "solve.time" },
                opening = at.Opening,
                reading = new { order = Solve.Order },
                refused = (object?)null,
                value,
                revision = new { session = at.Session, epoch = at.Epoch, identity = at.Identity, mode = at.Mode, head = at.Head, state = at.State, workspace = at.Workspace, protection = at.Protection, digest = at.Digest },
            });
        }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Reads++;
            if (Fails) return request.Failed("the host is busy");
            string? notice = Notice;
            Notice = null;
            return request.Read(TimeAnswer(At!, Seconds, Running, Since, Interrupted, notice), present);
        }

        public SentCall Send(string row, string args, UserEvent? asked, string expect)
        {
            Sent.Add((row, args, asked, expect));
            if (Refuses != null) return new SentCall(SentState.NotSent, Why: Refuses);
            if (NextJob is { } job)
            {
                NextJob = null;
                return new SentCall(SentState.Running, job);
            }
            bool starting = row == SolveTime.StartRow;
            bool changed = starting != Running;
            string? msg = AnswerMessage ?? (starting && !changed ? "The timer is already running." : null);
            var answerObj = new JsonObject { ["changed"] = changed };
            if (msg != null) answerObj["message"] = msg;
            string answer = answerObj.ToJsonString();
            if (changed)
            {
                Running = starting;
                Seconds ??= 0;
                Since = starting ? "2026-12-26T10:00:00Z" : null;
                Solve.Did(row);
                Take();
            }
            else
            {
                Solve.Did(row, "no_effect");
                Take();
            }
            return new SentCall(SentState.Ended) { Receipt = Last, Answer = answer };
        }

        public void Say(string words, bool warns) => Said.Add((warns ? "! " : "") + words);
        public void Unsay(Func<string, bool> match) { Unsaid++; Said.RemoveAll(s => match(s.StartsWith("! ", StringComparison.Ordinal) ? s[2..] : s)); }
    }

    // Never 1 (updated for Q13.4): The time never starts at open, on view/layout receipts, on a script press, or after sleep;
    // the first mechanical act starts it once unless stopped by hand.
    private static void K2TimeNeverStartsByItself()
    {
        var host = new K2TimeHost("s1", 0, seconds: 0, running: false);
        host.Model.Step(0, false);
        Equal((host.Sent.Count, host.Model.Running, host.Model.Waiting), (0, false, true), "timer started at open");
        // Looking / layout / non-act receipts and script presses must never start the timer.
        host.Solve.Did("orbit.switch"); host.Take(); host.Model.Step(1, false);
        host.Solve.Did("layout.apply"); host.Take(); host.Model.Step(2, false);
        Equal((host.Sent.Count, host.Model.Running), (0, false), "timer started at non-act receipt");
        host.Model.Press(SolveTime.ToggleRow, null, 3);
        Equal((host.Sent.Count, host.Model.Running), (0, false), "timer started without solver action");
        // First turn starts it once (Q13.4).
        host.Solve.Turn(); host.Take(); host.Model.Step(4, false);
        Equal((host.Sent.Count, host.Model.Running), (1, true), "first turn auto-start");
        // Simulate computer sleep (wake +120s): host reports interrupted and paused; window must stay paused and never restart on idle frames.
        host.Seconds = 12; host.Running = false; host.Since = null; host.Interrupted = true; host.Notice = SolveTime.InterruptedNotice;
        host.Model.Step(130, false);
        Equal((host.Sent.Count, host.Model.Running, host.Model.Text(130)), (1, false, "0:12"), "timer restarted after wake-up");
        host.Model.Step(200, false);
        Equal((host.Sent.Count, host.Model.Running), (1, false), "timer restarted later after wake-up");
    }

    // Never 2: The time of one solve is shown at another, or a practice copy's at the solve.
    private static void K2TimeNeverShowsAnotherSolvesTime()
    {
        var host = new K2TimeHost("solve-a", 5, seconds: 125, running: true);
        host.Since = "2026-12-26T10:00:00Z";
        host.Model.Step(0, false);
        Equal(host.Model.Text(0), "2:05", "solve A time");
        // Switching to solve B: Clear removes solve A's time immediately before solve B is read.
        host.Model.Clear();
        Equal((host.Model.Running, host.Model.Text(1)), (false, SolveTime.Dash), "solve A time lingered after Clear");
        host.Seconds = 42; host.Running = false; host.Since = null;
        host.Solve.Open("solve-b", 3); host.Take();
        Equal(host.Model.Text(1), SolveTime.Dash, "old time shown before solve B read");
        host.Model.Step(1, false);
        Equal(host.Model.Text(1), "0:42", "solve B time");
        // Practice copy opened from solve B: starts at 0:00, runs to 0:15, then returns to solve B (0:42).
        host.Model.Clear();
        host.Seconds = 0; host.Running = false;
        host.Solve.Open("practice-1", 0); host.Take(); host.Model.Step(2, false);
        Equal(host.Model.Text(2), "0:00", "practice copy time");
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Click("session timer"), 2);
        host.Model.Step(2, false);
        Equal(host.Model.Text(17), "0:15", "practice copy running time");
        // Return to solve B: practice copy's 0:15 must never appear on solve B.
        host.Model.Clear();
        Equal(host.Model.Text(18), SolveTime.Dash, "practice copy time lingered");
        host.Seconds = 42; host.Running = false; host.Since = null;
        host.Solve.Open("solve-b", 3); host.Take();
        Equal(host.Model.Text(18), SolveTime.Dash, "practice time before read");
        host.Model.Step(18, false);
        Equal(host.Model.Text(18), "0:42", "solve B time restored");
        // Mixing (operation.execute) and undo over mixing: old solve's time never lingers in between.
        host.Seconds = 0; host.Running = false;
        host.Solve.Turn(row: "operation.execute", source: "invoke"); host.Take();
        Equal(host.Model.Text(19), SolveTime.Dash, "pre-mix time shown before post-mix read");
        host.Model.Step(19, false);
        Equal(host.Model.Text(19), "0:00", "mixed solve time");
        // The commit of a jumbled scramble has a row of its own.
        host.Solve.Turn(row: "jumble.word.commit", source: "invoke"); host.Take();
        Equal(host.Model.Text(19), SolveTime.Dash, "the time before a jumbled scramble shown after it");
        host.Model.Step(19, false);
        Equal(host.Model.Text(19), "0:00", "mixed jumbled solve time");
        host.Seconds = 42; host.Running = false;
        host.Solve.Turn(how: "undo", row: "session.undo", source: "key"); host.Take();
        Equal(host.Model.Text(20), SolveTime.Dash, "mixed solve time lingered on undo over mixing");
        host.Model.Step(20, false);
        Equal(host.Model.Text(20), "0:42", "time after undo over mixing");
        // Stale solve.time answer from another opening is rejected by SolveRequests.Time.Read.
        SolveMoment other = host.At! with { Opening = "other-opening" };
        Check(SolveRequests.Time.Read(host.TimeAnswer(other, 999, false, null, false, null), host.At!) is SolveUntold<SolveTimeReading> { Reason.Code: SolveRequests.Stale }, "foreign solve.time accepted");
    }

    // Never 3: An unknown time is shown as 0:00.
    private static void K2TimeNeverShowsUnknownAsZero()
    {
        var host = new K2TimeHost(session: null);
        Equal(host.Model.Text(0), SolveTime.Dash, "no session shown as 0:00");
        Check(host.Model.Text(0) != "0:00", "no session must not be 0:00");
        host.Seconds = null; host.Running = false;
        host.Solve.Open("old-solve", 10); host.Take();
        Equal(host.Model.Text(0), SolveTime.Dash, "unread solve shown as 0:00");
        host.Model.Step(0, false);
        Equal(host.Model.Text(0), SolveTime.Dash, "unknown time shown as 0:00");
        Equal(host.Model.Text(50), SolveTime.Dash, "unknown time later shown as 0:00");
        Equal(host.Model.Hint, SolveTime.UnknownHint, "unknown time hint");
        // Failed reading also never shows 0:00.
        host.Fails = true;
        host.Solve.Open("unread-solve", 0); host.Take(); host.Model.Step(60, false);
        Equal(host.Model.Text(60), SolveTime.Dash, "failed read shown as 0:00");
    }

    // Never 4: A press is lost or counted twice while an answer is on the way.
    private static void K2TimeNeverLosesOrDoublesAPressWhileWaiting()
    {
        var host = new K2TimeHost("s1", 1, seconds: 0, running: false);
        host.Model.Step(0, false);
        // Case A: First press returns an in-flight job; second toggle arrives while job is in flight.
        host.NextJob = 7;
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 1);
        Equal(host.Sent.Count, 1, "first press sends start");
        Equal(host.Sent[0].Row, SolveTime.StartRow);
        // Second press while job 7 is in flight: must wait, neither lost nor sent immediately.
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 2);
        host.Model.Step(2, false);
        Equal(host.Sent.Count, 1, "waiting press sent while first answer still in flight");
        // Job 7 finishes and host now runs: waiting toggle must fire ONCE and send stop.
        host.Running = true; host.Seconds = 1; host.Since = "2026-12-26T10:00:00Z";
        host.Solve.Did(SolveTime.StartRow, job: 7); host.Take();
        host.Model.Step(3, false);
        Equal(host.Sent.Count, 2, "waiting press was lost or sent twice");
        Equal(host.Sent[1].Row, SolveTime.StopRow, "waiting toggle did not follow host state");
        Equal(host.Model.Running, false, "timer paused after queued toggle");
        // Further steps must never re-send the drained press.
        host.Model.Step(4, false); host.Model.Step(5, false);
        Equal(host.Sent.Count, 2, "drained press sent again");
        // Case B: Press while keys are waiting (waits == true): waits, not lost, not sent twice.
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 6, waits: true);
        host.Model.Step(6, waits: true);
        Equal(host.Sent.Count, 2, "sent while keys still waiting");
        host.Model.Step(7, waits: false);
        Equal(host.Sent.Count, 3, "press while waits==true was lost");
        Equal(host.Sent[2].Row, SolveTime.StartRow);
        host.Model.Step(8, waits: false);
        Equal(host.Sent.Count, 3, "press while waits==true sent twice");
        // Case C: Pending press from solve A is dropped on switch to solve B (never fires on solve B).
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 9, waits: true);
        host.Model.Clear();
        host.Running = false; host.Seconds = 0; host.Since = null;
        host.Solve.Open("s2", 0); host.Take(); host.Model.Step(10, waits: false);
        Equal(host.Sent.Count, 3, "queued press crossed into another solve");
    }

    // Never 5: A reading in each frame: one after an opening, after each receipt that can change it, and one every 30 seconds while it runs.
    private static void K2TimeNeverReadsEveryFrame()
    {
        var host = new K2TimeHost(session: null);
        for (int i = 0; i < 10; i++) host.Model.Step(i, false);
        Equal(host.Reads, 0, "reads with no session open");
        // Opening: exactly 1 read across 100 frames while paused.
        host.Seconds = 10; host.Running = false;
        host.Solve.Open("s1", 1); host.Take();
        for (int i = 0; i < 100; i++) host.Model.Step(i, false);
        Equal(host.Reads, 1, "reads after opening while paused");
        // Non-act receipts and refused commands: 0 reads.
        host.Solve.Did("orbit.switch"); host.Take(); host.Model.Step(115, false);
        host.Solve.Did("layout.apply"); host.Take(); host.Model.Step(120, false);
        host.Solve.Did("session.timer.start", "refused"); host.Take(); host.Model.Step(125, false);
        Equal(host.Reads, 1, "non-act receipts caused solve.time reads");
        // First turn auto-starts (+1 read); 9 subsequent turns while running: 0 reads.
        for (int i = 0; i < 10; i++) { host.Solve.Turn(); host.Take(); host.Model.Step(130 + i * 0.1, false); }
        Equal(host.Reads, 2, "read after first-act start and subsequent turns");
        for (double t = 131.5; t < 160.0; t += 0.5) host.Model.Step(t, false);
        Equal(host.Reads, 2, "reads before 30s elapsed");
        host.Seconds = 40;
        host.Model.Step(160.0, false);
        Equal(host.Reads, 3, "read at 30s while running");
        for (double t = 160.5; t < 190.0; t += 0.5) host.Model.Step(t, false);
        Equal(host.Reads, 3, "reads between 30s and 60s");
        host.Seconds = 70;
        host.Model.Step(190.0, false);
        Equal(host.Reads, 4, "read at 60s while running");
        // Stop timer by hand: +1 read; 100 more seconds paused and turns while stopped by hand: 0 reads.
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 195);
        host.Model.Step(195, false);
        Equal(host.Reads, 5, "read after stop");
        for (int i = 0; i < 5; i++) { host.Solve.Turn(); host.Take(); host.Model.Step(196 + i, false); }
        for (double t = 201; t <= 300; t += 1) host.Model.Step(t, false);
        Equal(host.Reads, 5, "reads while paused after stop");
        // Mixing (operation.execute) and undo over mixing: +1 read each.
        host.Solve.Turn(row: "operation.execute", source: "invoke"); host.Take();
        host.Model.Step(301, false); host.Model.Step(302, false);
        Equal(host.Reads, 6, "read after mixing");
        host.Solve.Turn(how: "undo", row: "session.undo", source: "key"); host.Take();
        host.Model.Step(303, false); host.Model.Step(304, false);
        Equal(host.Reads, 7, "read after undo");
        // Failed reading does not hammer every frame.
        host.Fails = true;
        host.Solve.Turn(row: "session.reset", source: "invoke"); host.Take();
        for (int i = 0; i < 10; i++) host.Model.Step(310 + i, false);
        Equal(host.Reads, 8, "failed reading retried every frame");
    }

    // Never 6: The words "timer" and "certifies" promise something: keep SessionTimer.Certifies.
    private static void K2TimeNeverPromisesCertifies()
    {
        Equal(SessionTimer.Certifies, "The timer certifies nothing and is not a record of the solve.");
        var host = new K2TimeHost("s1", 5, seconds: null, running: false);
        host.Model.Step(0, false);
        Check(host.Model.Tooltip.Contains(SessionTimer.Certifies, StringComparison.Ordinal), "unknown tooltip dropped Certifies: " + host.Model.Tooltip);
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 1);
        host.Model.Step(1, false);
        Check(host.Model.Tooltip.Contains(SessionTimer.Certifies, StringComparison.Ordinal), "running older tooltip dropped Certifies: " + host.Model.Tooltip);
        // Normal solve tooltip keeps Certifies too (with first-act hint while waiting, and plain Certifies while running).
        var fresh = new K2TimeHost("s2", 1, seconds: 0, running: false);
        fresh.Model.Step(0, false);
        Equal(fresh.Model.Tooltip, SolveTime.WaitingHint + ". " + SessionTimer.Certifies, "waiting solve tooltip");
        fresh.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 1);
        fresh.Model.Step(1, false);
        Equal(fresh.Model.Tooltip, SessionTimer.Certifies, "running normal solve tooltip");
        // Time stands nowhere in the record window, sentence of a finished solve, or saved record file (ADR-D01.71).
        foreach (string file in new[] { "tools/looklab/app/Chrome/Model/SolveRecord.cs", "tools/looklab/app/Chrome/Ui/RecordView.cs", "renderer/shell/project/ShellAdapters.Record.cs" })
        {
            string code = Repo(file);
            foreach (string word in new[] { "SolveTime", "solve.time", "session.timer" })
                Check(!code.Contains(word, StringComparison.Ordinal), file + " mentions " + word);
        }
    }

    // Requirement 1: monotonic local clock between answers, and shown number never goes back > 1s or jumps forward > 1s.
    private static void K2TimeCountsMonotonicallyWithinOneSecond()
    {
        var host = new K2TimeHost("s1", 1, seconds: 10, running: true);
        host.Since = "2026-12-26T10:00:00Z";
        host.Model.Step(0, false);
        Equal(host.Model.Text(0), "0:10");
        Equal(host.Model.Text(5.9), "0:15");
        // Clock going backwards is ignored (monotonic floor).
        Equal(host.Model.Text(3.0), "0:15", "local clock went backwards");
        // Normal 30s tick with +1s difference.
        for (int t = 6; t <= 29; t++) host.Model.Text(t);
        Equal(host.Model.Text(29.9), "0:39");
        host.Seconds = 41;
        host.Model.Step(30.0, false);
        Equal(host.Model.Text(30.0), "0:40", "jumped forward more than 1s from 39");
        Equal(host.Model.Text(30.5), "0:41", "caught up smoothly");
        // Skewed answer 4s behind while running: goes back at most 1s, then waits for host.
        for (int t = 31; t <= 59; t++) host.Model.Text(t);
        Equal(host.Model.Text(59.9), "1:10");
        host.Seconds = 66;
        host.Model.Step(60.0, false);
        Equal(host.Model.Text(60.0), "1:09", "went back more than 1s from 70");
        Equal(host.Model.Text(62.0), "1:09", "waits while host catches up");
        Equal(host.Model.Text(64.0), "1:10", "resumes counting once host catches up");
    }

    // Requirements 2 & 4: interruption notice once on frame line (not dialog), and host refusal shown verbatim and cleared on change.
    private static void K2TimeShowsInterruptionOnceAndRefusalInHostWords()
    {
        var host = new K2TimeHost("s1", 1, seconds: 25, running: false);
        host.Interrupted = true; host.Notice = SolveTime.InterruptedNotice;
        host.Model.Step(0, false);
        Sequence(host.Said, new[] { "! " + SolveTime.InterruptedNotice }, "interruption notice on first read");
        // Second read with interrupted still true: notice is NOT repeated.
        host.Interrupted = true; host.Notice = null;
        host.Solve.Did(SolveTime.StopRow); host.Take(); host.Model.Step(1, false);
        Equal(host.Said.Count, 1, "interruption notice repeated");
        // Start then explicit second start: refused in host's words, cleared when timer later stops.
        host.Interrupted = false;
        host.Model.Press(SolveTime.StartRow, UserEvent.Click("session timer"), 2);
        host.Model.Step(2, false);
        host.Model.Press(SolveTime.StartRow, UserEvent.Click("session timer"), 3);
        Check(host.Said.Contains("! The timer is already running."), "host refusal not shown: " + string.Join("; ", host.Said));
        host.Model.Press(SolveTime.StopRow, UserEvent.Click("session timer"), 4);
        host.Model.Step(4, false);
        Check(!host.Said.Contains("! The timer is already running."), "stale refusal not cleared after timer changed");
        // Host refusal from Send (NotSent) and AnswerMessage on stop are shown in host's words.
        host.Refuses = "No UTC time is available.";
        host.Model.Press(SolveTime.StartRow, UserEvent.Click("session timer"), 5);
        Check(host.Said.Contains("! No UTC time is available."), "NotSent host refusal not shown");
        host.Refuses = null;
        host.AnswerMessage = "The timer is already paused.";
        host.Model.Press(SolveTime.StopRow, UserEvent.Click("session timer"), 6);
        Check(host.Said.Contains("! The timer is already paused."), "host stop refusal not shown");
        host.AnswerMessage = null;
    }

    // Requirement 5: unknown time dash + "Time is counted from now on"; once counted on an older solve, "Counted since <day>".
    private static void K2TimeHintsUnknownAndOlderSolve()
    {
        var host = new K2TimeHost("old", 12, seconds: null, running: false);
        host.Model.Step(0, false);
        Equal((host.Model.Text(0), host.Model.Hint), (SolveTime.Dash, "Time is counted from now on"));
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 5);
        host.Model.Step(5, false);
        Equal((host.Model.Text(5), host.Model.Hint), ("0:00", "Counted since 2026-12-26"));
        // Stays "Counted since <day>" and says stopped by hand after manual pause on the same solve.
        host.Seconds = 7;
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 12);
        host.Model.Step(12, false);
        Equal((host.Model.Text(12), host.Model.Hint), ("0:07", "Counted since 2026-12-26; " + SolveTime.StoppedHint));
        // A fresh solve whose time was kept from the start has no "Counted since" hint.
        var fresh = new K2TimeHost("new", 1, seconds: 0, running: false);
        fresh.Model.Step(0, false);
        fresh.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 1);
        fresh.Model.Step(1, false);
        Equal(fresh.Model.Hint, null, "fresh solve got older-solve hint");
    }

    // Requirement 6 & wiring: sample clock works unchanged, shell wires LifecycleAdapter and TimerCell cleanly.
    private static void K2TimeWiredInWindowAndNowhereElse()
    {
        var sample = new SessionTimer();
        Equal(SessionTimer.Text(sample.Elapsed(0)), "0:00");
        sample.Start(10); Equal(SessionTimer.Text(sample.Elapsed(15)), "0:05");
        sample.Stop(15); Equal(SessionTimer.Text(sample.Elapsed(30)), "0:05");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Lifecycle.cs");
        string ui = Repo("tools/looklab/app/Chrome/Ui/SessionCells.cs");
        string session = Repo("renderer/shell/project/D02/ShellSession.cs");
        Check(adapter.Contains("SolveTime.Handles(command)", StringComparison.Ordinal), "LifecycleAdapter does not handle timer rows");
        Check(adapter.Contains("_time?.Clear();", StringComparison.Ordinal), "LifecycleAdapter.Clear does not clear SolveTime");
        Check(adapter.Contains("_time?.Step(", StringComparison.Ordinal), "LifecycleAdapter.Step does not step SolveTime");
        Check(ui.Contains("public void Bind(SolveTime?", StringComparison.Ordinal), "TimerCell has no Bind(SolveTime)");
        Check(session.Contains("internal static void Bind(SolveTime?", StringComparison.Ordinal), "ShellSession has no Bind(SolveTime)");
    }
}
