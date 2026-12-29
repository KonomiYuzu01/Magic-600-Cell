using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Text.Json;
using System.Threading;
using Magic600.Chrome;

// K2: live repair list in the window (Jumble).
// Every "What must never happen" invariant is tested here first.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2RepairListTests() => new (string, Action)[]
    {
        (nameof(K2RepairNeverShowsRowForWrongCapOrState), K2RepairNeverShowsRowForWrongCapOrState),
        (nameof(K2RepairNeverActsWithoutSolversPress), K2RepairNeverActsWithoutSolversPress),
        (nameof(K2RepairNeverChangesOrder), K2RepairNeverChangesOrder),
        (nameof(K2RepairNeverPreviewsFromOldList), K2RepairNeverPreviewsFromOldList),
        (nameof(K2RepairCancelledOrFailedNeverLooksEmpty), K2RepairCancelledOrFailedNeverLooksEmpty),
        (nameof(K2RepairOnePressNeverSendsTwoRequests), K2RepairOnePressNeverSendsTwoRequests),
        (nameof(K2RepairPreviousSolveNeverStays), K2RepairPreviousSolveNeverStays),
        (nameof(K2RepairLiveFlowProgressOffThreadAndEvidence), K2RepairLiveFlowProgressOffThreadAndEvidence),
        (nameof(K2RepairProgressBuildsNothing), K2RepairProgressBuildsNothing),
    };

    private static readonly string K2RepDigestA = new('a', 64);
    private static readonly string K2RepDigestB = new('b', 64);

    private static CommandReceipt K2RepReceipt(long seq, string opening, string digest, ulong rev,
        string source = "session", string? row = null, CommandOutcome outcome = CommandOutcome.Committed,
        bool moved = false, string mode = SolveCrossing.JumbleOn, ulong? job = null, string? command = null,
        string? request = null, (string Type, string Digest)? result = null, string? code = null, string? message = null,
        bool opens = false, HistoryWay? way = null)
    {
        string afterJson = $"{{\"session\":\"s1\",\"epoch\":1,\"identity\":\"{PinnedMenu.Identity}\",\"mode\":\"{mode}\",\"head\":\"h1\",\"digest\":\"{digest}\",\"state\":{rev},\"protection\":0,\"workspace\":0}}";
        using JsonDocument doc = JsonDocument.Parse(afterJson);
        SolveMoment moment = SolveMoment.Of(opening, doc.RootElement);
        var place = new HistoryPlace(0, 0, (int)rev, (int)rev, null, null);
        return new CommandReceipt(seq, source, null, row, null, Array.Empty<Letter>(), outcome, code, message,
            "s1", moved, moved ? HistoryChange.Mechanical : HistoryChange.None, way, moved ? 1 : 0,
            place, place, null, job, PictureState.Current, rev, opens)
        {
            Epoch = "1", Opening = opening, Command = command, Request = request, Result = result, Moment = moment,
        };
    }

    private static string K2RepEnvelope(long job, int cap, string digest, string status = "completed",
        string rowsJson = "[[1,91,50,1,-434],[2,86,14,0,-904],[3,110,7,2,-120]]", bool stale = false,
        int tried = 177, int meetingCount = 3, string? message = null)
    {
        string meeting = "[" + string.Join(",", Enumerable.Range(1, meetingCount)) + "]";
        string msg = message == null ? "" : $",\"message\":{JsonSerializer.Serialize(message)}";
        string cov = status is "completed" or "cut_off"
            ? $",\"coverage\":{{\"meeting_caps\":{meeting},\"pairs_tried\":{tried}}}"
            : "";
        return $"{{\"version\":1,\"job\":{job},\"type\":\"repair_list\",\"stale\":{(stale ? "true" : "false")},\"state_digest\":\"{digest}\",\"value\":{{\"status\":\"{status}\",\"input_digest\":\"{digest}\",\"parameters\":{{\"cap\":{cap},\"menu_identity\":\"{PinnedMenu.Identity}\",\"order_digest\":\"{PinnedMenu.Pin}\",\"tie_rule\":\"{RepairRequest.PinnedTieRule}\",\"contract_revision\":\"1\"}},\"rows\":{rowsJson}{cov}{msg}}}}}";
    }

    private static (JumbleRepairs Repairs, RepairFetch Fetch) K2RepAskReady(int cap = 57, string? digest = null, ulong rev = 2,
        string opening = "o1", string rowsJson = "[[1,91,50,1,-434],[2,86,14,0,-904],[3,110,7,2,-120]]", long job = 17)
    {
        string d = digest ?? K2RepDigestA;
        var repairs = new JumbleRepairs();
        repairs.FollowReceipt(K2RepReceipt(1, opening, d, rev, opens: true));
        repairs.FollowContext(true, cap, d, rev);
        RepairAsk? ask = repairs.BeginAsk(cap, UserEvent.Click("repair section"));
        Check(ask != null, "BeginAsk returned null");
        Check(repairs.Sent(new SentCall(SentState.Running, (ulong)job), "cmd-1") == null, "Running Sent should not fetch yet");
        RepairFetch? fetch = repairs.FollowReceipt(K2RepReceipt(2, opening, d, rev, source: "job", row: JumbleRepairs.ListRow,
            outcome: CommandOutcome.NoEffect, job: (ulong)job, command: "cmd-1", request: "req-1", result: ("repair_list", "dig-1")));
        Check(fetch != null, "completed job receipt should trigger fetch");
        RepairParsed parsed = JumbleRepairs.ParseResult(K2RepEnvelope(job, cap, d, rowsJson: rowsJson), rev, fetch!.Cap, fetch.StateDigest);
        Check(repairs.ApplyParsed(fetch.Generation, parsed), "ApplyParsed did not accept fresh result");
        return (repairs, fetch);
    }

    // Never 1: A row is shown for a cap or a state it was not computed for.
    private static void K2RepairNeverShowsRowForWrongCapOrState()
    {
        // Wrong cap in host payload is refused.
        RepairParsed wrongCap = JumbleRepairs.ParseResult(K2RepEnvelope(5, 56, K2RepDigestA), 2, 57, K2RepDigestA);
        Check(wrongCap.List == null && wrongCap.Error != null, "wrong cap was not refused");
        // Wrong state digest in host payload is refused.
        RepairParsed wrongDigest = JumbleRepairs.ParseResult(K2RepEnvelope(5, 57, K2RepDigestB), 2, 57, K2RepDigestA);
        Check(wrongDigest.List == null && wrongDigest.Error != null, "wrong state digest was not refused");
        // Stale flag on envelope is never shown as a ready list.
        RepairParsed staleEnv = JumbleRepairs.ParseResult(K2RepEnvelope(5, 57, K2RepDigestA, stale: true), 2, 57, K2RepDigestA);
        Check(staleEnv.Stale && staleEnv.List == null, "stale envelope was not rejected");
        // Late parse arriving after cap changed is discarded and never shown for the new cap.
        var repairs = new JumbleRepairs();
        repairs.FollowReceipt(K2RepReceipt(1, "o1", K2RepDigestA, 2, opens: true));
        repairs.FollowContext(true, 57, K2RepDigestA, 2);
        Check(repairs.BeginAsk(57, UserEvent.Click("repair section")) != null, "ask at cap 57");
        repairs.Sent(new SentCall(SentState.Running, 9), "cmd-9");
        RepairFetch? fetch = repairs.FollowReceipt(K2RepReceipt(2, "o1", K2RepDigestA, 2, source: "job",
            row: JumbleRepairs.ListRow, outcome: CommandOutcome.NoEffect, job: 9, command: "cmd-9", request: "req-9", result: ("repair_list", "d9")));
        Check(fetch != null, "fetch for cap 57");
        RepairParsed parsed57 = JumbleRepairs.ParseResult(K2RepEnvelope(9, 57, K2RepDigestA), 2, fetch!.Cap, fetch.StateDigest);
        // Solver switches to cap 58 before parse completes.
        repairs.FollowContext(true, 58, K2RepDigestA, 2);
        Check(!repairs.ApplyParsed(fetch.Generation, parsed57), "late parse for cap 57 applied after cap changed to 58");
        Check(repairs.List == null, "rows from cap 57 shown under cap 58");
        // Late job completion arriving after state moved is ignored.
        var moved = new JumbleRepairs();
        moved.FollowReceipt(K2RepReceipt(1, "o1", K2RepDigestA, 2, opens: true));
        moved.FollowContext(true, 57, K2RepDigestA, 2);
        Check(moved.BeginAsk(57, UserEvent.Click("repair section")) != null, "ask before turn");
        moved.Sent(new SentCall(SentState.Running, 10), "cmd-10");
        moved.FollowReceipt(K2RepReceipt(2, "o1", K2RepDigestB, 3, source: "key", row: "jumble.twist.menu", moved: true, way: HistoryWay.Step));
        RepairFetch? lateFetch = moved.FollowReceipt(K2RepReceipt(3, "o1", K2RepDigestB, 3, source: "job",
            row: JumbleRepairs.ListRow, outcome: CommandOutcome.NoEffect, job: 10, command: "cmd-10", request: "req-10", result: ("repair_list", "d10")));
        Check(lateFetch == null && moved.List == null, "late result after state move was fetched or shown");
    }

    // Never 2: A row is picked, marked or previewed without the solver's press (and nothing is asked by itself).
    private static void K2RepairNeverActsWithoutSolversPress()
    {
        var repairs = new JumbleRepairs();
        repairs.FollowReceipt(K2RepReceipt(1, "o1", K2RepDigestA, 2, opens: true));
        repairs.FollowContext(true, 57, K2RepDigestA, 2);
        Equal(repairs.Phase, RepairPhase.Idle, "naming a cap must not start a list");
        // Commit / turn must not ask by itself either.
        repairs.FollowReceipt(K2RepReceipt(2, "o1", K2RepDigestB, 3, source: "key", row: "jumble.twist.menu", moved: true, way: HistoryWay.Step));
        Equal(repairs.Phase, RepairPhase.Idle, "a turn must not start a list");
        // Ask without solver press is refused.
        Check(repairs.BeginAsk(57, null) == null && repairs.Phase == RepairPhase.Idle, "BeginAsk ran without UserEvent");
        // Fresh ready list has no row focused/marked on open.
        var (ready, _) = K2RepAskReady();
        Equal(ready.List!.Focused, (int?)null, "a row was marked on open");
        // Focus without UserEvent is refused.
        Check(!ready.CanFocus(1, null), "CanFocus accepted null UserEvent");
        Equal(ready.List.Focused, (int?)null, "focus changed without press");
        // Stage/preview without UserEvent is refused.
        int staged = 0;
        Check(!ready.StageRow(ready.List.Rows[0], null, (_, _) => staged++), "StageRow ran without UserEvent");
        Equal(staged, 0, "preview staged without press");
        // With solver press, focus and stage work.
        Check(ready.CanFocus(2, UserEvent.Click("repair list")), "CanFocus with press");
        Check(ready.StageRow(ready.List.Rows[1], UserEvent.Click("repair list"), (_, _) => staged++), "StageRow with press");
        Equal(staged, 1, "preview should stage once on solver press");
    }

    // Never 3: The order is changed.
    private static void K2RepairNeverChangesOrder()
    {
        // Rows with non-monotonic DeltaN (-100, -900, -200) must keep exact (x, d) host order.
        string rows = "[[1,91,50,1,-100],[2,86,14,0,-900],[3,110,7,2,-200]]";
        var (repairs, _) = K2RepAskReady(rowsJson: rows);
        Sequence(repairs.List!.Rows.Select(r => (r.X, r.D, r.DeltaN)),
            new[] { (1, 91, -100L), (2, 86, -900L), (3, 110, -200L) }, "host order was changed");
        // Out-of-order rows (e.g. sorted by DeltaN instead of (x, d)) are refused, never reordered.
        string sortedByGain = "[[2,86,14,0,-900],[3,110,7,2,-200],[1,91,50,1,-100]]";
        RepairParsed badOrder = JumbleRepairs.ParseResult(K2RepEnvelope(17, 57, K2RepDigestA, rowsJson: sortedByGain), 2, 57, K2RepDigestA);
        Check(badOrder.List == null && badOrder.Error != null, "out-of-order list was not refused");
        // Reflection: JumbleRepairs has no sort/rank/best/filter/compare/score/top member.
        string[] forbidden = { "sort", "order", "filter", "rank", "best", "compare", "score", "top" };
        foreach (MemberInfo m in typeof(JumbleRepairs).GetMembers(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly))
        {
            string name = m.Name.ToLowerInvariant();
            Check(!forbidden.Any(f => name.Contains(f, StringComparison.Ordinal)), "JumbleRepairs has forbidden member " + m.Name);
        }
        Check(JumbleRepairs.NeutralCaption.Contains("Neutral order", StringComparison.Ordinal), "neutral order caption missing");
    }

    // Never 4: A preview is made from an old list (after commit, undo, cap change, another solve or Jumble off).
    private static void K2RepairNeverPreviewsFromOldList()
    {
        void CheckOldBlocksStage(Action<JumbleRepairs> age, string why)
        {
            var (repairs, _) = K2RepAskReady();
            RepairRow row = repairs.List!.Rows[0];
            age(repairs);
            Check(repairs.Phase == RepairPhase.Stale || repairs.Phase == RepairPhase.Idle, why + ": phase is " + repairs.Phase);
            Check(repairs.WhyStage() != null, why + ": WhyStage returned null");
            int staged = 0;
            Check(!repairs.StageRow(row, UserEvent.Click("repair list"), (_, _) => staged++), why + ": staged from old list");
            Equal(staged, 0, why + ": stage callback invoked");
        }

        CheckOldBlocksStage(r => r.FollowReceipt(K2RepReceipt(3, "o1", K2RepDigestB, 3, source: "key", row: "jumble.twist.menu", moved: true, way: HistoryWay.Step)), "after commit");
        CheckOldBlocksStage(r => r.FollowReceipt(K2RepReceipt(3, "o1", K2RepDigestB, 3, source: "key", row: "session.undo", moved: true, way: HistoryWay.Undo)), "after undo");
        CheckOldBlocksStage(r => r.FollowContext(true, 58, K2RepDigestA, 2), "after cap change");
        CheckOldBlocksStage(r => r.FollowContext(false, 57, K2RepDigestA, 2), "after Jumble off");
        CheckOldBlocksStage(r => r.FollowReceipt(K2RepReceipt(3, "o2", K2RepDigestB, 1, opens: true)), "after another solve");
    }

    // Never 5: A cancelled or failed list looks like an empty one (plus KN7:busy.lane_full program preview notice).
    private static void K2RepairCancelledOrFailedNeverLooksEmpty()
    {
        // Empty completed list: Ready with 0 rows and EmptyLine.
        var (empty, _) = K2RepAskReady(rowsJson: "[]");
        Equal(empty.Phase, RepairPhase.Ready, "empty list phase");
        Check(empty.List != null && empty.List.Rows.Count == 0 && empty.List.EmptyLine() != null, "empty list must show EmptyLine");
        Equal(empty.SectionHeader(true, 57), (0, (string?)null), "empty list header shows 0");

        // Cancelled list: Cancelled, List == null, distinct header status.
        var cancelled = new JumbleRepairs();
        cancelled.FollowReceipt(K2RepReceipt(1, "o1", K2RepDigestA, 2, opens: true));
        cancelled.FollowContext(true, 57, K2RepDigestA, 2);
        Check(cancelled.BeginAsk(57, UserEvent.Click("repair section")) != null, "ask before cancel");
        cancelled.Sent(new SentCall(SentState.Running, 21), "cmd-21");
        Check(cancelled.BeginCancel(UserEvent.Click("stop"), out ulong stopId) && stopId == 21, "BeginCancel");
        cancelled.FollowReceipt(K2RepReceipt(2, "o1", K2RepDigestA, 2, source: "job", row: JumbleRepairs.ListRow,
            outcome: CommandOutcome.Cancelled, job: 21, command: "cmd-21", message: "it was stopped"));
        Equal(cancelled.Phase, RepairPhase.Cancelled, "cancelled phase");
        Check(cancelled.List == null && cancelled.CancelReason != null, "cancelled must not look empty");
        Equal(cancelled.SectionHeader(true, 57).Status, "stopped", "cancelled header");

        // Failed list (blocked or closed cap: completed envelope with value.status == "error").
        var blocked = new JumbleRepairs();
        blocked.FollowReceipt(K2RepReceipt(1, "o1", K2RepDigestA, 2, opens: true));
        blocked.FollowContext(true, 57, K2RepDigestA, 2);
        Check(blocked.BeginAsk(57, UserEvent.Click("repair section")) != null, "ask at blocked cap");
        blocked.Sent(new SentCall(SentState.Running, 22), "cmd-22");
        RepairFetch? f = blocked.FollowReceipt(K2RepReceipt(2, "o1", K2RepDigestA, 2, source: "job", row: JumbleRepairs.ListRow,
            outcome: CommandOutcome.NoEffect, job: 22, command: "cmd-22", request: "r22", result: ("repair_list", "d22")));
        Check(f != null, "blocked cap fetch");
        RepairParsed parsedErr = JumbleRepairs.ParseResult(K2RepEnvelope(22, 57, K2RepDigestA, status: "error", rowsJson: "[]", message: "cap 57 is blocked"), 2, f!.Cap, f.StateDigest);
        Check(blocked.ApplyParsed(f.Generation, parsedErr), "apply blocked error");
        Equal(blocked.Phase, RepairPhase.Failed, "blocked cap phase");
        Check(blocked.List == null && blocked.Error != null && blocked.Error.Contains("C58", StringComparison.Ordinal), "blocked cap error names C58: " + blocked.Error);
        Equal(blocked.SectionHeader(true, 57).Status, "refused", "failed header");

        // Program preview refused with KN7:busy.lane_full while list runs says that the list runs.
        var running = new JumbleRepairs();
        running.FollowReceipt(K2RepReceipt(1, "o1", K2RepDigestA, 2, opens: true));
        running.FollowContext(true, 57, K2RepDigestA, 2);
        running.BeginAsk(57, UserEvent.Click("repair section"));
        running.Sent(new SentCall(SentState.Running, 23), "cmd-23");
        CommandReceipt refusedPreview = K2RepReceipt(2, "o1", K2RepDigestA, 2, source: "invoke", row: "operation.preview",
            outcome: CommandOutcome.Refused, code: JumbleRepairs.BusyLane, message: "exclusive lane full");
        Equal(running.BusyNotice(refusedPreview), JumbleRepairs.ListRunsNotice, "busy notice while list runs");
        Equal(empty.BusyNotice(refusedPreview), null, "busy notice must not fire when list is idle/ready");
    }

    // Never 6: One press sends two requests.
    private static void K2RepairOnePressNeverSendsTwoRequests()
    {
        var repairs = new JumbleRepairs();
        repairs.FollowReceipt(K2RepReceipt(1, "o1", K2RepDigestA, 2, opens: true));
        repairs.FollowContext(true, 57, K2RepDigestA, 2);
        Check(repairs.ShouldAskOnOpen(true, 57), "first open should ask");
        RepairAsk? first = repairs.BeginAsk(57, UserEvent.Click("repair section"));
        Check(first != null, "first press produces one request");
        // Verify exact host payload shape: snapshot, cap, max_chunk >= 1.
        using (JsonDocument args = JsonDocument.Parse(first!.Args))
        {
            Equal(args.RootElement.GetProperty("cap").GetInt32(), 57, "cap id");
            Check(args.RootElement.GetProperty("max_chunk").GetInt32() >= 1, "max_chunk >= 1");
            Equal(args.RootElement.GetProperty("snapshot").GetProperty("digest").GetString(), K2RepDigestA, "snapshot digest");
        }
        // Pressing again while Running (even before Sent assigns Job) sends NO second request.
        Check(!repairs.ShouldAskOnOpen(true, 57), "second open while running must not ask");
        Check(repairs.BeginAsk(57, UserEvent.Click("repair section")) == null, "second press sent a second request");
        repairs.Sent(new SentCall(SentState.Running, 30), "cmd-30");
        Check(repairs.BeginAsk(57, UserEvent.Click("repair section")) == null, "press while job live sent a second request");
        // Stop twice sends only one cancel.
        Check(repairs.BeginCancel(UserEvent.Click("stop"), out ulong job) && job == 30, "first stop");
        Check(!repairs.BeginCancel(UserEvent.Click("stop"), out _), "second stop sent duplicate cancel");
    }

    // Never 7: The list of the solve before stays after another opens.
    private static void K2RepairPreviousSolveNeverStays()
    {
        var (repairs, _) = K2RepAskReady(cap: 57, digest: K2RepDigestA, rev: 2, opening: "o1");
        Check(repairs.List != null && repairs.Phase == RepairPhase.Ready, "solve 1 ready");
        // Solve 2 opens (even at the same cap or revision).
        repairs.FollowReceipt(K2RepReceipt(10, "o2", K2RepDigestA, 2, opens: true));
        Equal(repairs.Phase, RepairPhase.Idle, "phase after another solve opens");
        Check(repairs.List == null && repairs.Cap == null && repairs.Job == null && repairs.Error == null && repairs.CancelReason == null,
            "state from earlier solve stayed");

        // In-flight background parse from solve 1 is discarded after ForgetSolve().
        var flying = new JumbleRepairs();
        flying.FollowReceipt(K2RepReceipt(1, "o1", K2RepDigestA, 2, opens: true));
        flying.FollowContext(true, 57, K2RepDigestA, 2);
        flying.BeginAsk(57, UserEvent.Click("repair section"));
        flying.Sent(new SentCall(SentState.Running, 41), "cmd-41");
        RepairFetch? fetch = flying.FollowReceipt(K2RepReceipt(2, "o1", K2RepDigestA, 2, source: "job",
            row: JumbleRepairs.ListRow, outcome: CommandOutcome.NoEffect, job: 41, command: "cmd-41", request: "r41", result: ("repair_list", "d41")));
        Check(fetch != null, "fetch started");
        RepairParsed parsed = JumbleRepairs.ParseResult(K2RepEnvelope(41, 57, K2RepDigestA), 2, fetch!.Cap, fetch.StateDigest);
        flying.ForgetSolve();
        Check(!flying.ApplyParsed(fetch.Generation, parsed) && flying.List == null && flying.Phase == RepairPhase.Idle,
            "parse from retired solve survived ForgetSolve");
    }

    // End-to-end model checks: progress from m6h_jobs, off-thread parse, evidence helpers, SampleRows and LocalAccordion.Live.
    private static void K2RepairLiveFlowProgressOffThreadAndEvidence()
    {
        var repairs = new JumbleRepairs();
        repairs.FollowReceipt(K2RepReceipt(1, "o1", K2RepDigestA, 2, opens: true));
        repairs.FollowContext(true, 57, K2RepDigestA, 2);
        repairs.BeginAsk(57, UserEvent.Click("repair section"));
        repairs.Sent(new SentCall(SentState.Running, 55), "cmd-55");
        string jobsJson = "{\"version\":1,\"jobs\":[{\"owner\":\"session\",\"job\":55,\"command\":\"cmd-55\",\"request\":\"r55\",\"row\":\"jumble.repair.list\",\"state\":\"running\",\"progress\":{\"done\":40,\"total\":177}}],\"results\":[]}";
        Check(repairs.TakeProgress(jobsJson), "progress update accepted");
        Equal(repairs.Progress, new RepairProgress(40, 177), "progress values");
        Equal(repairs.SectionHeader(true, 57).Status, "40/177", "progress header");

        // Off-thread parse runs on a thread-pool thread, not the caller thread.
        RepairFetch? fetch = repairs.FollowReceipt(K2RepReceipt(2, "o1", K2RepDigestA, 2, source: "job",
            row: JumbleRepairs.ListRow, outcome: CommandOutcome.NoEffect, job: 55, command: "cmd-55", request: "r55", result: ("repair_list", "d55")));
        Check(fetch != null, "fetch ready");
        int callerThread = Environment.CurrentManagedThreadId;
        int parseThread = callerThread;
        string env = K2RepEnvelope(55, 57, K2RepDigestA);
        var task = System.Threading.Tasks.Task.Run(() =>
        {
            parseThread = Environment.CurrentManagedThreadId;
            return JumbleRepairs.ParseResult(env, fetch!.Revision, fetch.Cap, fetch.StateDigest);
        });
        RepairParsed parsed = task.GetAwaiter().GetResult();
        Check(parseThread != callerThread, "parse did not run off calling thread");
        Check(repairs.ApplyParsed(fetch!.Generation, parsed) && repairs.Phase == RepairPhase.Ready, "parsed applied");
        Equal(repairs.List!.Job, 55L, "real job id preserved on RepairListModel");

        // Evidence tag and pick payload match host format (evidence.rs).
        ulong tagUnfocused = JumbleRepairs.EvidenceTag(repairs.List.Rows, null);
        ulong tagFocused = JumbleRepairs.EvidenceTag(repairs.List.Rows, 1);
        Check((tagUnfocused >> 60) == 0 && (tagFocused >> 60) == 1 && (tagFocused & ((1UL << 60) - 1)) == tagUnfocused, "evidence tag focus bit");
        var (kind, payload) = JumbleRepairs.EvidencePick(repairs.List.Rows[0]);
        Equal(kind, 11u, "pick evidence kind");
        Equal(payload, (434UL << 44) | (1UL << 28) | (1UL << 22) | (91UL << 12) | (50UL << 6) | 1UL, "pick payload");

        // SampleRows no longer blocks jumble.repair.focus / jumble.repair.stage, and LocalAccordion.Live includes repair_list.
        Check(!SampleRows.Has("jumble.repair.focus") && !SampleRows.Has("jumble.repair.stage"), "repair rows still in SampleRows");
        Check(LocalAccordion.Live.Contains("repair_list"), "LocalAccordion.Live lacks repair_list");
    }

    // Never: a step of the running list rebuilds the sections, so that a press on Stop or on a head is lost between down and up.
    private static void K2RepairProgressBuildsNothing()
    {
        var local = new LocalAccordion(LocalAccordion.Live); int told = 0; local.Changed += () => told++;
        local.SetCount("repair_list", 0, "1/90"); Equal(told, 1); local.SetCount("repair_list", 0, "2/90", quiet: true); Equal(told, 1);
        var names = new Dictionary<string, string>(); Check(local.Header("repair_list", names).EndsWith("2/90", StringComparison.Ordinal), "the head keeps the old words");
        local.SetCount("repair_list", 0, "2/90"); Equal(told, 1); local.SetCount("repair_list", 3); Equal(told, 2);
        string host = Read("app/Chrome/Ui/JumbleHost.cs"), surface = Read("app/Chrome/Ui/JumbleSurface.cs");
        K2P4InOrder(host[host.IndexOf("private void SyncLiveRepairs()", StringComparison.Ordinal)..], "a step", "Phase: RepairPhase.Running, Progress: not null", "quiet: true", "if (Surface.ShowsProgress(running)) return;", "Surface.SetRepair(");
        string step = surface[surface.IndexOf("public bool ShowsProgress(", StringComparison.Ordinal)..]; step = step[..step.IndexOf("private string Head(", StringComparison.Ordinal)];
        Check(!step.Contains("AddChild", StringComparison.Ordinal) && !step.Contains("Refresh", StringComparison.Ordinal) && step.Contains("shownRun != live.Job", StringComparison.Ordinal), "a step builds");
    }
}
