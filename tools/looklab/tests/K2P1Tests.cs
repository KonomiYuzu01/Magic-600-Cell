using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 wiring package P1, the shell's half: receipts as the host gives them (renderer/bridge/host/src/results.rs, version 1)
// go into the model, and History, the availability of the rows, the echo, the line, the picture and the jobs follow from
// them. The shell's own wiring is read from its source, because the lab does not build it. Program.cs registers this
// list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P1Tests() => new (string, Action)[]
    {
        ("K2P1HistoryFollowsTheReceiptsAlone", K2P1HistoryFollowsTheReceiptsAlone),
        ("K2P1AConsoleCommitIsNoRedo", K2P1AConsoleCommitIsNoRedo),
        ("K2P1AProtectionStepIsAStepThatMovesNothing", K2P1AProtectionStepIsAStepThatMovesNothing),
        ("K2P1ASessionThatWasReopenedCountsWhatItCannotShow", K2P1ASessionThatWasReopenedCountsWhatItCannotShow),
        ("K2P1DroppedReceiptsStartTheHistoryAgain", K2P1DroppedReceiptsStartTheHistoryAgain),
        ("K2P1TheReceiptSaysWhatCanRun", K2P1TheReceiptSaysWhatCanRun),
        ("K2P1TheEchoIsOfCallsThatRan", K2P1TheEchoIsOfCallsThatRan),
        ("K2P1TheLineSaysHowACommandEnded", K2P1TheLineSaysHowACommandEnded),
        ("K2P1ARefusalNamesNoDevelopmentName", K2P1ARefusalNamesNoDevelopmentName),
        ("K2P1AKeyHasOneAnswer", K2P1AKeyHasOneAnswer),
        ("K2P1APendingPictureKeepsTheCommandAndTheLastPicture", K2P1APendingPictureKeepsTheCommandAndTheLastPicture),
        ("K2P1AFailedPictureLeadsToTheRecoveryRow", K2P1AFailedPictureLeadsToTheRecoveryRow),
        ("K2P1TheRecoveryIsTriedAFewTimes", K2P1TheRecoveryIsTriedAFewTimes),
        ("K2P1JobsTheirResultsAndTheirStop", K2P1JobsTheirResultsAndTheirStop),
        ("K2P1TheShellReadsNoChord", K2P1TheShellReadsNoChord),
        ("K2P1TheShellSendsThroughOneFunction", K2P1TheShellSendsThroughOneFunction),
        ("K2P1EachPackageHasItsPlace", K2P1EachPackageHasItsPlace),
        ("K2P1SampleModeKeepsItsRows", K2P1SampleModeKeepsItsRows),
    };

    // A session as the host keeps it: the numbers of its history and its engine revision, from which each receipt is made.
    private sealed class K2P1Session
    {
        private int cursor, length, sequence;
        private ulong revision = 1;
        private string digest = "start";
        public string Name { get; init; } = "s1";
        public K2P1Session(int cursor = 0, int length = 0) { this.cursor = cursor; this.length = length; }
        public ulong Revision => revision;

        private static object? Hint(int order) => order <= 0 ? null : new { order = order + 100, target = order };
        private object Side(int beforeCursor, int beforeLength, bool opening) => new
        {
            before = opening ? null : new { cursor = beforeCursor, length = beforeLength }, after = new { cursor, length },
            undo = Hint(cursor), redo = cursor < length ? Hint(cursor + 1) : null,
        };
        private object At(string state) => new { session = Name, epoch = 1, identity = "600-cell-Full", mode = "jumble_off", head = "h", state = "s", workspace = "w", protection = "p", digest = state };

        // One command: `steps` of `way` (step, undo, redo, or null for none), whether pieces move, and how it ended.
        public string Did(string? row, string? way, int steps = 1, bool moves = true, string outcome = "committed", string source = "invoke", object? args = null,
            (int Cap, int Item)[]? letters = null, string? code = null, string? message = null, string picture = "current", ulong? job = null)
        {
            var (cursorBefore, lengthBefore, digestBefore) = (cursor, length, digest); bool opening = source == "session";
            if (way == "step") { cursor += steps; length = cursor; }
            else if (way == "undo") cursor -= steps;
            else if (way == "redo") cursor += steps;
            if (way != null && moves) { revision++; digest = "at" + revision; }
            var receipt = new
            {
                version = 1, sequence = ++sequence, source, ticket = (int?)null, command = "c" + sequence, request = "r", row, args = args ?? new { },
                letters = letters?.Select(l => new { cap = l.Cap, item = l.Item }).ToArray(), outcome, status = "x", code, message,
                before = opening ? null : At(digestBefore), after = At(digest),
                history = new
                {
                    changed = way == null ? "none" : "mechanical", how = way, steps = way == null ? 0 : steps,
                    mechanical = Side(cursorBefore, lengthBefore, opening),
                    workspace = new { before = opening ? null : new { cursor = 0, length = 0 }, after = new { cursor = 0, length = 0 }, undo = (object?)null, redo = (object?)null },
                },
                preview = (int?)null, job, result = (object?)null, rollback = (object?)null, display = new { state = picture, engine_revision = revision },
            };
            Newest = receipt;
            return Answer(receipt);
        }

        public object? Newest { get; private set; }
        public string Open() => Did(null, null, source: "session");
        public string Twist(int cap, int item, string source = "key", string picture = "current") =>
            Did("jumble.twist.menu", "step", source: source, args: new { cap, letter = new { request = "a|" + item + "\n" }, revision = new { state = "s" } }, letters: new[] { (cap, item) }, picture: picture);
        public string Undo(string source = "key") => Did("session.undo", "undo", source: source, args: new { hint = new { order = 1, target = 1 } });
        public string Redo(string source = "key") => Did("session.redo", "redo", source: source, args: new { hint = new { order = 1, target = 1 } });
        public string Answer(params object[] receipts) => JsonSerializer.Serialize(new { version = 1, oldest = 1, latest = sequence, receipts });
    }

    private static SessionFeed K2P1Feed() => new(LabRegistry(), () => "10:00");
    private static string K2P1Place(SessionFeed feed) => $"{feed.Moves.Cursor}/{feed.Moves.Entries.Count}: " + string.Join(", ", feed.Moves.Entries.Select(e => e.Name));
    private static string K2P1Label(string row) => LabRegistry().Commands[row].Label;

    // Item 1: a twist, an undo, a redo, a refusal and a command without effect, whatever sent them.
    private static void K2P1HistoryFollowsTheReceiptsAlone()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session();
        feed.Take(session.Open()); Equal(K2P1Place(feed), "0/0: ", "an opened session");
        feed.Take(session.Twist(3, 5)); Equal(K2P1Place(feed), "1/1: Twist 3·5", "a twist");
        Equal(feed.Moves.Entries[0].Statement, "Twist 3·5 at revision 2", "the entry's statement");
        feed.Take(session.Twist(4, 6)); feed.Take(session.Undo()); Equal(K2P1Place(feed), "1/2: Twist 3·5, Twist 4·6", "an undo");
        feed.Take(session.Did("jumble.twist.menu", null, outcome: "refused", source: "key", message: "a protected piece would move"));
        feed.Take(session.Did("jumble.twist.menu", null, outcome: "no_effect", source: "key"));
        Equal(K2P1Place(feed), "1/2: Twist 3·5, Twist 4·6", "a refusal and a command without effect leave the redo that is there");
        feed.Take(session.Redo("invoke")); Equal(K2P1Place(feed), "2/2: Twist 3·5, Twist 4·6", "a redo from a control");
        feed.Take(session.Did("session.rollback", "undo", 2)); Equal(K2P1Place(feed), "0/2: Twist 3·5, Twist 4·6", "two steps back at once");
        Check(feed.Moves.Actions[^1].StartsWith("roll to start", StringComparison.Ordinal), "a roll is one action: " + feed.Moves.Actions[^1]);
        // The same answer read twice changes nothing.
        int actions = feed.Moves.Actions.Count; string again = session.Answer(session.Newest!);
        feed.Take(again); Equal(feed.Moves.Actions.Count, actions, "a receipt was followed twice");
    }

    // Item 1: the console commits a whole word after an undo. The old wiring read any other key's answer as an undo or a
    // redo, so such a commit showed as a redo of the step that was just abandoned.
    private static void K2P1AConsoleCommitIsNoRedo()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(1, 1);
        feed.Take(session.Open()); feed.Take(session.Twist(3, 5)); feed.Take(session.Undo());
        Equal(K2P1Place(feed), "0/1: Twist 3·5", "the undo");
        feed.Take(session.Did("jumble.word.commit", "step", letters: new[] { (3, 5), (7, 2) }));
        Equal(K2P1Place(feed), "1/1: Repair 3·5 7·2", "the console's commit");
        Equal(feed.Moves.Entries[0].Moves.Count, 2, "the word's letters");
        Check(feed.Moves.Actions[^1].StartsWith("commit ", StringComparison.Ordinal), "the console's commit shows as " + feed.Moves.Actions[^1]);
        Equal(feed.Moves.Branches.Count, 1, "the undone step is kept as a branch");
        feed.Take(session.Did("tool.m.go", "step", source: "job", letters: new[] { (1, 1) }));
        Equal(feed.Moves.Entries[^1].Origin, "script", "a job's commit is not the hand's");
    }

    // Item 1: protection is a step of the same history and moves no piece, so it is an entry without a move.
    private static void K2P1AProtectionStepIsAStepThatMovesNothing()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); feed.Take(session.Open()); feed.Take(session.Twist(3, 5));
        ulong revision = session.Revision;
        CommandReceipt step = feed.Take(session.Did("protection.orbit.set", "step", moves: false, args: new { orbits = new[] { 0, 4 } })).Single();
        Check(!step.Moved && step.Changed == HistoryChange.Mechanical && step.EngineRevision == revision, "the step reads as a move");
        Equal(K2P1Place(feed), "2/2: Twist 3·5, " + K2P1Label("protection.orbit.set"), "the entry");
        Equal(feed.Moves.Entries[1].Moves.Count, 0, "moves of a protection step");
        feed.Take(session.Did("session.undo", "undo", moves: false)); Equal(feed.Moves.Cursor, 1, "its undo");
    }

    // Item 1: steps from before this window are counted and not drawn; an undo of one moves nothing here.
    private static void K2P1ASessionThatWasReopenedCountsWhatItCannotShow()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(5, 7);
        feed.Take(session.Open()); Equal(K2P1Place(feed), "0/0: ", "a reopened session"); Equal(feed.Why("session.undo", null), null, "its undo");
        feed.Take(session.Redo()); feed.Take(session.Undo()); feed.Take(session.Undo()); Equal(K2P1Place(feed), "0/0: ", "steps from before the window");
        feed.Take(session.Twist(3, 5)); Equal(K2P1Place(feed), "1/1: Twist 3·5", "the first step of this window");
        feed.Take(session.Undo()); feed.Take(session.Undo()); Equal(K2P1Place(feed), "0/1: Twist 3·5", "an undo past it");
        feed.Take(session.Redo()); Equal(K2P1Place(feed), "0/1: Twist 3·5", "a redo that does not reach it");
        feed.Take(session.Redo()); Equal(K2P1Place(feed), "1/1: Twist 3·5", "the redo that does");
        // Another session starts its own history, and no entry's id is used twice.
        string id = feed.Moves.Entries[0].Id; var other = new K2P1Session { Name = "s2" };
        for (int i = 0; i < 9; i++) other.Open();
        feed.Take(other.Open()); Equal(K2P1Place(feed), "0/0: ", "another session"); feed.Take(other.Twist(1, 1));
        Check(feed.Moves.Entries[0].Id != id, "two sessions share the entry " + id);
    }

    // The host keeps a limited number of receipts. After a gap the history starts at the place the next receipt gives.
    private static void K2P1DroppedReceiptsStartTheHistoryAgain()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session();
        feed.Take(session.Open()); feed.Take(session.Twist(3, 5)); session.Twist(4, 6); session.Twist(5, 7);
        feed.Take(session.Twist(6, 8)); Equal(K2P1Place(feed), "1/1: Twist 6·8", "after a gap");
        feed.Take(session.Undo()); feed.Take(session.Undo()); Equal(K2P1Place(feed), "0/1: Twist 6·8", "the undo of a step that is not shown");
    }

    // Items 1 and 2: whether an undo or a redo can run, and the step it names, come from the newest receipt.
    private static void K2P1TheReceiptSaysWhatCanRun()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session();
        foreach (string row in new[] { "session.undo", "session.redo", "job.stop", "app.reconnect" }) Equal(feed.Why(row, null), SessionRows.NoSession, row + " without a session");
        feed.Take(session.Open());
        Equal(feed.Why("session.undo", null), SessionRows.NothingToUndo); Equal(feed.Why("session.redo", null), SessionRows.NothingToRedo);
        Equal(feed.Args("session.undo", null), null, "the arguments of no undo");
        feed.Take(session.Twist(3, 5)); Equal(feed.Why("session.undo", null), null); Equal(feed.Why("session.redo", null), SessionRows.NothingToRedo);
        Equal(feed.Args("session.undo", null), "{\"hint\":{\"order\":101,\"target\":1}}", "the undo's step");
        Equal(feed.Args("session.undo", SessionRows.Confirm), "{\"hint\":{\"order\":101,\"target\":1},\"confirm\":true}", "the confirmed undo's");
        feed.Take(session.Undo()); Equal(feed.Why("session.undo", null), SessionRows.NothingToUndo); Equal(feed.Why("session.redo", null), null);
        // While a key is on its way the newest receipt is older than the state the row meets: the session judges.
        Equal(feed.Why("session.undo", null, waiting: true), null, "an undo behind a key on its way");
        Check(feed.Why("session.undo", "7") != null, "an undo of a named step is taken");
    }

    // Item 1: the console's lines, in the form that is read back.
    private static void K2P1TheEchoIsOfCallsThatRan()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); feed.Take(session.Open());
        feed.Take(session.Twist(3, 5)); feed.Take(session.Undo());
        feed.Take(session.Did("jumble.word.commit", "step", letters: new[] { (3, 5), (7, 2) }));
        feed.Take(session.Did("protection.orbit.set", "step", moves: false, args: new { orbits = new[] { 0, 4 } }));
        foreach (string outcome in new[] { "refused", "cancelled", "unknown" }) feed.Take(session.Did("jumble.twist.menu", null, outcome: outcome));
        feed.Take(session.Did("protection.policy.set", null, outcome: "no_effect", args: new { policy = "net" }));
        Sequence(feed.Console.Console, new[] { "jumble.twist.menu(\"3·5\");", "session.undo();", "jumble.word.commit(\"3·5 7·2\");", "protection.orbit.set(\"0,4\");", "protection.policy.set(\"net\");" },
            "the echo: " + string.Join(" | ", feed.Console.Console));
        CommandRegistry registry = LabRegistry();
        foreach (string line in feed.Console.Console) Check(CallLine.Read(line, registry) != null, "the echo does not read back: " + line);
        for (int i = 0; i < 200; i++) feed.Console.Log("line " + i);
        Equal(feed.Console.Console.Count, 100, "the lines kept");
    }

    // Items 1 and 3: the line a command gives. One that ran says nothing; an unknown end is said as unknown.
    private static void K2P1TheLineSaysHowACommandEnded()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); var said = new List<(string, bool)>(); feed.Said += (line, warns) => said.Add((line, warns));
        string twist = K2P1Label("jumble.twist.menu");
        feed.Take(session.Open()); feed.Take(session.Twist(3, 5)); feed.Take(session.Did("jumble.twist.menu", null, outcome: "no_effect")); Equal(said.Count, 0, "a command that ran says " + string.Join(" | ", said));
        feed.Take(session.Did("jumble.twist.menu", null, outcome: "refused", code: "KN2:protection.piece_would_move", message: "a protected piece would move (ADR-D01.82)"));
        feed.Take(session.Did("jumble.twist.menu", null, outcome: "unknown", message: "the store did not answer"));
        feed.Take(session.Did("jumble.twist.menu", null, outcome: "cancelled", message: "stopped at 3 of 8"));
        Sequence(said, new[] { (twist + ": a protected piece would move", true), (twist + ": its outcome is unknown", true), (twist + ": stopped at 3 of 8", false) }, string.Join(" | ", said));
        Equal(feed.Moves.Entries.Count, 1, "an unknown outcome is an entry");
        feed.Take(session.Did("jumble.twist.menu", null, outcome: "refused", code: "KN5:input.row_not_built", message: "`jumble.twist.menu` needs the host's pinned twist menu"));
        Equal(said[^1], (twist + ": " + RowWords.NotBuilt, true), "a row the host has not built");
    }

    // Item 2 (owner, 23 December 2026): a refusal says in plain words why, whoever wrote it.
    private static void K2P1ARefusalNamesNoDevelopmentName()
    {
        Equal(RowWords.Plain(null), null); Equal(RowWords.Plain("it needs a position p####"), "it needs a position p####", "a plain reason changed");
        Equal(RowWords.Plain("the flip needs an open preview (ADR-D03.17)"), "the flip needs an open preview", "a record's name in brackets");
        foreach (string reason in new[] { "a draft row: this build does not carry it out yet", "row not in the command table yet (CR-17)", "Research rows wait for K2", "wired at K2", "waits for LP6", "(ADR-D02.4)" })
            Equal(RowWords.Plain(reason), RowWords.NotBuilt, reason);
        // The shell's own reasons and the models' reach the solver through it: no string of theirs keeps a name.
        var name = new Regex(@"\b(ADR-|CR-\d|LP\d|K2\b|draft row)");
        foreach (string file in new[] { "Research", "FreeViews" })
            foreach (Match text in Regex.Matches(string.Join("\n", Read("app/Chrome/Model/" + file + ".cs").Split('\n').Where(l => !l.TrimStart().StartsWith("//", StringComparison.Ordinal))), "\"((?:[^\"\\\\\n]|\\\\.)*)\""))
                Check(!name.IsMatch(RowWords.Plain(text.Groups[1].Value) ?? ""), file + " says " + text.Groups[1].Value);
    }

    // Item 2: one answer for a key: the window's or the session's, never both and never none.
    private static void K2P1AKeyHasOneAnswer()
    {
        Check(!SessionRows.ChromeTakes("session.undo", null, true, false), "an undo by its key leaves the session's key queue");
        Check(SessionRows.ChromeTakes("session.undo", SessionRows.NothingToUndo, true, false), "a key with nothing to undo says nothing");
        Check(SessionRows.ChromeTakes("palette.open", null, true, false) && SessionRows.ChromeTakes("palette.open", null, false, false), "a row the window runs");
        Check(!SessionRows.ChromeTakes("operation.preview", RowWords.NotBuilt, true, false), "a row only the session has is kept from it");
        Check(SessionRows.ChromeTakes("operation.preview", RowWords.NotBuilt, false, false), "without a session the key of an unbuilt row says nothing");
        foreach (bool session in new[] { true, false })
        {
            Check(SessionRows.ChromeTakes("session.undo", null, session, true), "sample mode runs its own row");
            Check(!SessionRows.ChromeTakes("session.undo", "x", session, true), "sample mode takes a key it left alone before");
        }
    }

    // Item 3: the commit stands while its picture is on its way; nothing here asks for the command again.
    private static void K2P1APendingPictureKeepsTheCommandAndTheLastPicture()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); int received = 0; feed.Received += _ => received++;
        feed.Take(session.Open()); feed.Drawn(1); Equal(feed.Picture, PictureState.Current);
        feed.Take(session.Twist(3, 5, picture: "pending")); Equal(feed.Picture, PictureState.Pending); Equal(feed.Moves.Cursor, 1, "the commit waits for its picture");
        feed.Drawn(1); Equal(feed.Picture, PictureState.Pending, "a frame of the older state shows as the new one"); Equal(received, 2, "the picture sent the command again");
        Equal(feed.Why("app.reconnect", null), SessionRows.PictureCurrent, "a picture on its way asks for a recovery");
        feed.Drawn(2); Equal(feed.Picture, PictureState.Current);
        // The host's answer for the same receipt says where the picture is as well.
        feed.Take(session.Twist(4, 6, picture: "pending")); string text = JsonSerializer.Serialize(session.Newest).Replace("\"state\":\"pending\"", "\"state\":\"awaiting_recovery\"");
        feed.Take("{\"version\":1,\"oldest\":1,\"latest\":3,\"receipts\":[" + text + "]}"); Equal(feed.Picture, PictureState.AwaitingRecovery); Equal(received, 3, "the receipt was followed twice");
    }

    // Item 3: a picture that failed leads to the recovery row, and stands until a frame is drawn.
    private static void K2P1AFailedPictureLeadsToTheRecoveryRow()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); int changes = 0; feed.PictureChanged += () => changes++;
        feed.Take(session.Open()); feed.Take(session.Twist(3, 5, picture: "pending")); feed.Lost(); feed.Lost();
        Equal(feed.Picture, PictureState.AwaitingRecovery); Equal(changes, 2, "pending, then awaiting"); Equal(feed.Moves.Cursor, 1, "the commit went with its picture");
        Equal(feed.Why("app.reconnect", null), null, "the recovery row"); Check(feed.RecoveryWords.EndsWith(K2P1Label("app.reconnect"), StringComparison.Ordinal), feed.RecoveryWords);
        // The next command is not held back, and an older picture that is drawn again is not the new state's.
        feed.Take(session.Undo()); Equal(feed.Picture, PictureState.AwaitingRecovery, "a receipt calls a lost picture current");
        feed.Drawn(1); Equal(feed.Picture, PictureState.Pending); feed.Drawn(4); Equal(feed.Picture, PictureState.Current); Equal(feed.Why("app.reconnect", null), SessionRows.PictureCurrent);
    }

    // The host's report: the shell recovered at every frame that failed, and each try uses up an engine revision.
    private static void K2P1TheRecoveryIsTriedAFewTimes()
    {
        var limit = new RecoveryLimit(); var tried = new List<double>();
        for (int frame = 0; frame < 6000; frame++) if (limit.Try(frame / 100.0)) tried.Add(frame / 100.0);
        Sequence(tried, new[] { 0, .5, 1.5, 3.5, 7.5 }, "the tries of a minute: " + string.Join(", ", tried)); Check(limit.Spent, "the tries go on");
        limit.Drawn(); Check(!limit.Spent && limit.Try(60), "a picture that is drawn starts the count again");
        // A window without the row goes on, at the longest wait.
        var bare = new RecoveryLimit(); Equal(Enumerable.Range(0, 6000).Count(frame => bare.Try(frame / 100.0, true)), 18, "the tries of a minute without the row");
    }

    // Item 4: every owner's jobs, their results and the stop, on the model the Tasks panel and the busy sign read.
    private static void K2P1JobsTheirResultsAndTheirStop()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); feed.Take(session.Open()); SessionJobs jobs = feed.Jobs; var stopped = new List<ulong>(); jobs.Stopping += job => stopped.Add(job.Job);
        object Job(string owner, int id, string? row, string state = "running") => new { owner, job = id, command = "c" + id, request = "r", row, state };
        string Jobs(object[] live, params object[] results) => JsonSerializer.Serialize(new { version = 1, jobs = live, results });
        Equal(feed.Why("job.stop", null), SessionRows.NoJob);
        jobs.Take(Jobs(new[] { Job("session", 7, "protection.orbit.set"), Job("view", 7, null, "waiting") }));
        Sequence(jobs.Live.Select(j => (j.Owner, j.Running)), new[] { ("session", true), ("view", false) }); Equal(feed.Why("job.stop", null), null);
        Sequence(jobs.Feedback.Tasks.Select(t => t.Name), new[] { K2P1Label("protection.orbit.set"), "view job 7" });
        var states = new PanelStates { TwoAxes = true }; var panels = new Dictionary<string, string> { [SessionJobs.Origin] = "tasks" };
        PanelJobs.Show(states, jobs.Feedback, panels); Check(states.BusyOf("tasks") != null, "the Tasks tab shows no busy sign");
        Equal(jobs.Named("7")?.Owner, "session"); Equal(jobs.Named("view:7")?.Owner, "view"); Equal(jobs.Named("8"), null);
        // The stop is asked once, whether the row, the task's Cancel or the busy sign asks it.
        jobs.Stop(jobs.Named("7")!); jobs.Stop(jobs.Named("7")!); Equal(stopped.Count(id => id == 7), 2, "two asks of a job the host still lists");
        stopped.Clear(); jobs.Feedback.Cancel(jobs.Feedback.Tasks[1].Id); Equal(stopped.Count, 1, "the task's Cancel");
        // The ends: a receipt says a session job's, a result another's. No end of theirs asks the host for a stop.
        stopped.Clear(); jobs.Take(Jobs(new[] { Job("session", 8, "protection.orbit.set"), Job("session", 9, "protection.orbit.set"), Job("research", 1, null) }));
        feed.Take(session.Did("protection.orbit.set", null, outcome: "refused", source: "job", message: "x", job: 8)); feed.Take(session.Did("protection.orbit.set", null, outcome: "cancelled", source: "job", job: 9));
        jobs.Take(Jobs(Array.Empty<object>(), new { owner = "research", job = 1, command = "c1", request = "r", row = (string?)null, type = "report", digest = "d", state_digest = "s", stale = true, dropped = false }));
        Sequence(jobs.Feedback.Tasks.Skip(2).Select(t => t.State), new[] { TaskState.Failed, TaskState.Cancelled, TaskState.Ok }); Equal(stopped.Count, 0, "an end was sent as a stop");
        Check(jobs.Live.Count == 0 && jobs.Results.Single() is { Type: "report", Stale: true, Dropped: false }, "the result");
        int changed = 0; jobs.Changed += () => changed++; jobs.Take(Jobs(Array.Empty<object>(), new { owner = "research", job = 1, command = "c1", request = "r", row = (string?)null, type = "report", digest = "d", state_digest = "s", stale = true, dropped = false }));
        Equal(changed, 0, "the same list is a change");
    }

    // Item 1: the code that made history steps from the pressed chord is gone.
    private static void K2P1TheShellReadsNoChord()
    {
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"), shell = Repo("renderer/shell/project/Shell.cs");
        foreach (string gone in new[] { "void Committed(", "void Stepped(", "void Refused(", "Moves.Commit(", "Moves.Undo(", "Moves.Redo(" }) Check(!chrome.Contains(gone, StringComparison.Ordinal), "ShellChrome.cs still has " + gone);
        string answered = shell.Split("private void Answered(")[1].Split("\n    }\n")[0];
        Check(!answered.Contains("_chrome", StringComparison.Ordinal) && Regex.Matches(answered, @"TakeReceipts\(\);").Count == 3, "a key's answer tells the chrome something its receipt does not");
    }

    // Items 2 and 3: one availability function, one way to the session, and one place that recovers.
    private static void K2P1TheShellSendsThroughOneFunction()
    {
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"), shell = Repo("renderer/shell/project/Shell.cs"), results = Repo("renderer/shell/project/Shell.Results.cs");
        Equal(Regex.Matches(chrome + shell + results, @"\.Invoke\(_host").Count, 1, "ways to send a row");
        Equal(Regex.Matches(chrome + shell + results, @"library\.Recover\(").Count, 1, "places that recover");
        Check(!shell.Contains("library.Recover(", StringComparison.Ordinal), "Shell.cs recovers at every frame that failed");
        Check(chrome.Contains("string? gated(string command, string? argument) => RowWords.Plain(explored(command, argument));", StringComparison.Ordinal) && chrome.Contains("_unavailable = gated;", StringComparison.Ordinal),
            "a reason reaches the solver without RowWords");
        foreach (string asks in new[] { "new PaletteModel(registry, keymap, gated)", "new RadialOverlay(registry, gated,", "new ContextMenuOverlay(registry, gated,", "bar.Unavailable = BarUnavailable;", "history.Unavailable = DockUnavailable;" })
            Check(chrome.Contains(asks, StringComparison.Ordinal), "a control asks another function: " + asks);
    }

    // Item 5: Shell.cs and ShellChrome.cs call every package's adapter, whose defaults say that it is not in this build.
    private static void K2P1EachPackageHasItsPlace()
    {
        string calls = Repo("renderer/shell/project/ShellChrome.cs") + Repo("renderer/shell/project/Shell.cs") + Repo("renderer/shell/project/Shell.Results.cs"), shared = Repo("renderer/shell/project/ShellAdapters.cs");
        Check(shared.Contains("string? Missing => ShellAdapters.NotBuilt;", StringComparison.Ordinal), "the default does not say that a package is not in this build");
        foreach (string call in new[] { "ShellAdapters.Owner(", "ShellAdapters.Lifecycle.Start(", ".Closing(library, _host)", ".Attach(seat)", ".Step(adopted)", ".Detach()", ".Views(views.Global", "ShellAdapters.Laid?.Look(", "ShellAdapters.Laid?.Layouts(", "ShellAdapters.Laid?.Keys(" })
            Check(calls.Contains(call, StringComparison.Ordinal), "nothing calls " + call);
        string head = Repo("renderer/shell/project/Shell.cs").Split("public partial class Shell")[0];
        foreach (string package in new[] { "Lifecycle", "Services", "Research", "Overlay" })
        {
            string file = Repo($"renderer/shell/project/ShellAdapters.{package}.cs");
            Check(file.Contains($"{{ get; }} = new {package}Adapter();", StringComparison.Ordinal) && file.Contains($"internal sealed class {package}Adapter : I{package}Adapter", StringComparison.Ordinal), package + " has no adapter of its own");
            Check(head.Contains($"ShellAdapters.{package}.cs", StringComparison.Ordinal) && head.Contains($"HostLibrary.{package}.cs", StringComparison.Ordinal), "the head of Shell.cs does not say who writes " + package);
        }
        Check(head.Contains("Layout and keymap code belongs to C1 and C2", StringComparison.Ordinal), "the head of Shell.cs does not say whose layout and keymap code is");
    }

    // Item 6: sample mode's own arms answer for its rows; only the picture's recovery is new there.
    private static void K2P1SampleModeKeepsItsRows()
    {
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"), adapters = Repo("renderer/shell/project/ShellAdapters.cs");
        Check(chrome.Contains("SessionRows.Handles(command) && (SampleOn ? turns != null && command == SessionRows.Reconnect : true);", StringComparison.Ordinal), "sample mode's undo, redo or stop is the session's");
        Check(adapters.Contains("ShellChrome.SampleOn ? null : All.FirstOrDefault(", StringComparison.Ordinal), "a package answers for a sample row");
        Check(chrome.Contains("if (sample != null) sample.Echo(command, argument);", StringComparison.Ordinal), "the sample's console lost its echo");
        Check(chrome.Contains("AttachFeed(history, Execute, live && sample == null, keyMap);", StringComparison.Ordinal), "the session's jobs take the sample's Tasks panel");
        // The sample's own history refuses an empty transaction, as before.
        var moves = new MoveHistory();
        try { moves.Commit("hand", "nothing", "10:00", "nothing", Array.Empty<string>()); throw new Exception("an empty transaction was taken"); } catch (FormatException) { }
        Equal(moves.Record("hand", "a lock", "10:00", "a lock", Array.Empty<string>()).Id, "t-0001"); moves.Clear(); Equal((moves.Cursor, moves.Entries.Count), (0, 0));
    }
}
