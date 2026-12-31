using System;
using System.Collections.Generic;
using System.IO;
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
        ("K2P1AnInvokedCommitAfterAnUndoIsAStep", K2P1AnInvokedCommitAfterAnUndoIsAStep),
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
        ("K2P1NoChangeOfTheSessionGoesWithoutTheSolver", K2P1NoChangeOfTheSessionGoesWithoutTheSolver),
        ("K2P1EveryControlHandsItsActionOn", K2P1EveryControlHandsItsActionOn),
        ("K2P1AStopWaitsForTheHostsAnswer", K2P1AStopWaitsForTheHostsAnswer),
        ("K2P1AKeyStaysWithWhoGotItsPress", K2P1AKeyStaysWithWhoGotItsPress),
        ("K2P1APresetsUndoKeyRunsTheRow", K2P1APresetsUndoKeyRunsTheRow),
        ("K2P1ARetiredSessionLeavesNothing", K2P1ARetiredSessionLeavesNothing),
        ("K2P1AJobThatIsGoneEndedAsItsRecordSays", K2P1AJobThatIsGoneEndedAsItsRecordSays),
        ("K2P1ARunningJobIsEchoedOnceAtItsEnd", K2P1ARunningJobIsEchoedOnceAtItsEnd),
        ("K2P1TheRecoveryNeedsNoSession", K2P1TheRecoveryNeedsNoSession),
        ("K2P1AGapEmptiesTheHistoryFirst", K2P1AGapEmptiesTheHistoryFirst),
    }.Concat(K2MixedTests()).Concat(K2JumbleMixedTests());

    // A session as the host keeps it: the numbers of its history and its engine revision, from which each receipt is made.
    private sealed class K2P1Session
    {
        private int cursor, length, sequence, epoch = 1;
        private ulong revision = 1;
        private string digest = "start";
        private K2P1Session? retired;
        public string Name { get; init; } = "s1";
        public K2P1Session(int cursor = 0, int length = 0) { this.cursor = cursor; this.length = length; }
        public ulong Revision => revision;
        // The handle opens another session: the numbers of its receipts and its engine revisions go on, and the opening gives
        // the place where this one ended as the place before it.
        public K2P1Session Next(string name, int cursor = 0, int length = 0) => new(cursor, length) { Name = name, sequence = sequence, revision = revision + 1, epoch = epoch + 1, retired = this };

        private static object? Hint(int order) => order <= 0 ? null : new { order = order + 100, target = order };
        private object Side(int beforeCursor, int beforeLength, bool opening) => new
        {
            before = opening ? retired == null ? null : new { retired.cursor, retired.length } : new { cursor = beforeCursor, length = beforeLength }, after = new { cursor, length },
            undo = Hint(cursor), redo = cursor < length ? Hint(cursor + 1) : null,
        };
        private object At(string state) => new { session = Name, epoch, identity = "600-cell-Full", mode = "jumble_off", head = "h", state = "s", workspace = "w", protection = "p", digest = state };

        // One command: `steps` of `way` (step, undo, redo, or null for none), whether pieces move, and how it ended.
        public string Did(string? row, string? way, int steps = 1, bool moves = true, string outcome = "committed", string source = "invoke", object? args = null,
            (int Cap, int Item)[]? letters = null, string? code = null, string? message = null, string picture = "current", ulong? job = null)
        {
            var (cursorBefore, lengthBefore, digestBefore) = (cursor, length, digest); bool opening = source == "session";
            // The host reads a later session's opening against the retired one's place, so it may look like a step.
            if (opening && retired != null) (way, steps) = ("opening", 3);
            if (way == "step") { cursor += steps; length = cursor; }
            else if (way == "undo") cursor -= steps;
            else if (way == "redo") cursor += steps;
            if (way == "opening") way = "step";
            else if (way != null && moves) { revision++; digest = "at" + revision; }
            var receipt = new
            {
                version = 1, sequence = ++sequence, source, ticket = (int?)null, command = "c" + sequence, request = "r", row, args = args ?? new { },
                letters = letters?.Select(l => new { cap = l.Cap, item = l.Item }).ToArray(), outcome, status = "x", code, message,
                before = opening ? retired?.At(retired.digest) : At(digestBefore), after = At(digest),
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

    // A host that records what it is asked. Reads: what its receipts and jobs then say.
    private sealed class K2P1Host : ISessionHost
    {
        public readonly List<string> Asked = new();
        public Action? Settles, Reads;
        public Func<string, (bool, ulong, string?)> Invokes = _ => (true, 0, null);
        public Func<SessionJob, (bool, bool, string?)> Cancels = _ => (true, false, null);
        public bool Open { get; set; } = true;
        public void SettleKeys() { Asked.Add("settle"); Settles?.Invoke(); }
        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args) { Asked.Add(row); return Invokes(row); }
        public (bool Taken, bool Ended, string? Why) Cancel(SessionJob job) { Asked.Add($"cancel {job.Owner}:{job.Job}"); return Cancels(job); }
        public void Read() => Reads?.Invoke();
        public string? Recover() { Asked.Add("recover"); return null; }
        public string[] Sent => Asked.Where(asked => asked != "settle").ToArray();
    }

    private static object K2P1Job(string owner, int id, string? row, string state = "running") => new { owner, job = id, command = "c" + id, request = "r", row, state };
    private static object K2P1Result(string owner, int id) => new { owner, job = id, command = "c" + id, request = "r", row = (string?)null, type = "report", digest = "d", state_digest = "s", stale = false, dropped = false };
    private static string K2P1Jobs(object[] live, params object[] results) => JsonSerializer.Serialize(new { version = 1, jobs = live, results });
    // One frame of the core: submitted with its labels' revision and its publication's, then seen to be presented.
    private static void K2P1Frame(SessionFeed feed, ulong sequence, ulong shows) { feed.Submitted(sequence, shows, shows, false); feed.Presented(sequence); }

    private static SessionFeed K2P1Feed() => new(LabRegistry(), () => "10:00");
    private static string K2P1Place(SessionFeed feed) => $"{feed.Moves!.Cursor}/{feed.Moves!.Entries.Count}: " + string.Join(", ", feed.Moves!.Entries.Select(e => e.Name));
    private static string K2P1Label(string row) => LabRegistry().Commands[row].Label;

    // Item 1: a twist, an undo, a redo, a refusal and a command without effect, whatever sent them.
    private static void K2P1HistoryFollowsTheReceiptsAlone()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session();
        feed.Take(session.Open()); Equal(K2P1Place(feed), "0/0: ", "an opened session");
        feed.Take(session.Twist(3, 5)); Equal(K2P1Place(feed), "1/1: Twist C4(abc)", "a twist");
        Equal(feed.Moves!.Entries[0].Statement, "Twist C4(abc) at revision 2", "the entry's statement");
        feed.Take(session.Twist(4, 6)); feed.Take(session.Undo()); Equal(K2P1Place(feed), "1/2: Twist C4(abc), Twist C5(bdc)", "an undo");
        feed.Take(session.Did("jumble.twist.menu", null, outcome: "refused", source: "key", message: "a protected piece would move"));
        feed.Take(session.Did("jumble.twist.menu", null, outcome: "no_effect", source: "key"));
        Equal(K2P1Place(feed), "1/2: Twist C4(abc), Twist C5(bdc)", "a refusal and a command without effect leave the redo that is there");
        feed.Take(session.Redo("invoke")); Equal(K2P1Place(feed), "2/2: Twist C4(abc), Twist C5(bdc)", "a redo from a control");
        feed.Take(session.Did("session.rollback", "undo", 2)); Equal(K2P1Place(feed), "0/2: Twist C4(abc), Twist C5(bdc)", "two steps back at once");
        Check(feed.Moves!.Actions[^1].StartsWith("roll to start", StringComparison.Ordinal), "a roll is one action: " + feed.Moves!.Actions[^1]);
        // The same answer read twice changes nothing.
        int actions = feed.Moves!.Actions.Count; string again = session.Answer(session.Newest!);
        feed.Take(again); Equal(feed.Moves!.Actions.Count, actions, "a receipt was followed twice");
    }

    // Item 1: a whole word is committed by a call after an undo. The old wiring read any other key's answer as an undo or a
    // redo, so such a commit showed as a redo of the step that was just abandoned. The receipt is all this proves: no
    // window's console reads a typed call yet.
    private static void K2P1AnInvokedCommitAfterAnUndoIsAStep()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(1, 1);
        feed.Take(session.Open()); feed.Take(session.Twist(3, 5)); feed.Take(session.Undo());
        Equal(K2P1Place(feed), "0/1: Twist C4(abc)", "the undo");
        feed.Take(session.Did("jumble.word.commit", "step", letters: new[] { (3, 5), (7, 2) }));
        Equal(K2P1Place(feed), "1/1: Repair C4(abc) C8(acb)", "the invoked commit");
        Equal(feed.Moves!.Entries[0].Moves.Count, 2, "the word's letters");
        Check(feed.Moves!.Actions[^1].StartsWith("commit ", StringComparison.Ordinal), "the invoked commit shows as " + feed.Moves!.Actions[^1]);
        Equal(feed.Moves!.Branches.Count, 1, "the undone step is kept as a branch");
        feed.Take(session.Did("tool.m.go", "step", source: "job", letters: new[] { (1, 1) }));
        Equal(feed.Moves!.Entries[^1].Origin, "script", "a job's commit is not the hand's");
    }

    // Item 1: protection is a step of the same history and moves no piece, so it is an entry without a move.
    private static void K2P1AProtectionStepIsAStepThatMovesNothing()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); feed.Take(session.Open()); feed.Take(session.Twist(3, 5));
        ulong revision = session.Revision;
        CommandReceipt step = feed.Take(session.Did("protection.orbit.set", "step", moves: false, args: new { orbits = new[] { 0, 4 } })).Single();
        Check(!step.Moved && step.Changed == HistoryChange.Mechanical && step.EngineRevision == revision, "the step reads as a move");
        Equal(K2P1Place(feed), "2/2: Twist C4(abc), " + K2P1Label("protection.orbit.set"), "the entry");
        Equal(feed.Moves!.Entries[1].Moves.Count, 0, "moves of a protection step");
        feed.Take(session.Did("session.undo", "undo", moves: false)); Equal(feed.Moves!.Cursor, 1, "its undo");
    }

    // Item 1: steps from before this window are counted and not drawn; an undo of one moves nothing here.
    private static void K2P1ASessionThatWasReopenedCountsWhatItCannotShow()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(5, 7);
        feed.Take(session.Open()); Equal(K2P1Place(feed), "0/0: ", "a reopened session"); Equal(feed.Why("session.undo", null), null, "its undo");
        feed.Take(session.Redo()); feed.Take(session.Undo()); feed.Take(session.Undo()); Equal(K2P1Place(feed), "0/0: ", "steps from before the window");
        feed.Take(session.Twist(3, 5)); Equal(K2P1Place(feed), "1/1: Twist C4(abc)", "the first step of this window");
        feed.Take(session.Undo()); feed.Take(session.Undo()); Equal(K2P1Place(feed), "0/1: Twist C4(abc)", "an undo past it");
        feed.Take(session.Redo()); Equal(K2P1Place(feed), "0/1: Twist C4(abc)", "a redo that does not reach it");
        feed.Take(session.Redo()); Equal(K2P1Place(feed), "1/1: Twist C4(abc)", "the redo that does");
        // Another session starts its own history, and no entry's id is used twice.
        string id = feed.Moves!.Entries[0].Id; var other = new K2P1Session { Name = "s2" };
        for (int i = 0; i < 9; i++) other.Open();
        feed.Take(other.Open()); Equal(K2P1Place(feed), "0/0: ", "another session"); feed.Take(other.Twist(1, 1));
        Check(feed.Moves!.Entries[0].Id != id, "two sessions share the entry " + id);
    }

    // The host keeps a limited number of receipts. After a gap the history starts at the place the next receipt gives.
    private static void K2P1DroppedReceiptsStartTheHistoryAgain()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session();
        feed.Take(session.Open()); feed.Take(session.Twist(3, 5)); session.Twist(4, 6); session.Twist(5, 7);
        feed.Take(session.Twist(6, 8)); Equal(K2P1Place(feed), "1/1: Twist C7(adb)", "after a gap");
        feed.Take(session.Undo()); feed.Take(session.Undo()); Equal(K2P1Place(feed), "0/1: Twist C7(adb)", "the undo of a step that is not shown");
    }

    // Items 1 and 2: whether an undo or a redo can run, and the step it names, come from the newest receipt.
    private static void K2P1TheReceiptSaysWhatCanRun()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session();
        foreach (string row in new[] { "session.undo", "session.redo" }) Equal(feed.Why(row, null), SessionRows.NoSession, row + " without a session");
        feed.Take(session.Open());
        Equal(feed.Why("session.undo", null), SessionRows.NothingToUndo); Equal(feed.Why("session.redo", null), SessionRows.NothingToRedo);
        Equal(feed.Args("session.undo"), null, "the arguments of no undo");
        feed.Take(session.Twist(3, 5)); Equal(feed.Why("session.undo", null), null); Equal(feed.Why("session.redo", null), SessionRows.NothingToRedo);
        Equal(feed.Args("session.undo"), "{\"hint\":{\"order\":101,\"target\":1}}", "the undo's step");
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
        // An arrangement that the window packed itself is no argument that anyone gives: the line names the row alone.
        feed.Take(session.Did("work.layout.set", "step", moves: false, args: new { layout = new { hand1 = "Ij0AgEAB2+xf" } }));
        Sequence(feed.Console.Console, new[] { "jumble.twist.menu(\"C4:5\");", "session.undo();", "jumble.word.commit(\"C4:5 C8:2\");", "protection.orbit.set(\"0,4\");", "protection.policy.set(\"net\");", "work.layout.set();" },
            "the echo: " + string.Join(" | ", feed.Console.Console));
        CommandRegistry registry = LabRegistry();
        foreach (string line in feed.Console.Console) Check(CallLine.Read(line, registry) != null, "the echo does not read back: " + line);
        for (int i = 0; i < 600; i++) feed.Console.Log("line " + i);
        Equal(feed.Console.Console.Count, FeedbackModel.ConsoleKept, "the lines kept");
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
        Equal(feed.Moves!.Entries.Count, 1, "an unknown outcome is an entry");
        feed.Take(session.Did("jumble.twist.append", null, outcome: "refused", code: "KN5:input.row_not_built", message: "`jumble.twist.append` needs the host's pinned twist menu"));
        Equal(said[^1], (K2P1Label("jumble.twist.append") + ": use \"Name a cap\", then turn with the keys", true), "a row the host has not built");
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
        Check(!SessionRows.ChromeTakes("session.undo", null, true, false, "Ctrl+KeyZ"), "an undo by the host's chord leaves the session's key queue");
        Check(SessionRows.ChromeTakes("session.undo", SessionRows.NothingToUndo, true, false, "Ctrl+KeyZ"), "a key with nothing to undo says nothing");
        Check(SessionRows.ChromeTakes("palette.open", null, true, false, "Ctrl+KeyK") && SessionRows.ChromeTakes("palette.open", null, false, false, "Ctrl+KeyK"), "a row the window runs");
        Check(!SessionRows.ChromeTakes("operation.preview", RowWords.NotBuilt, true, false, "KeyP"), "a row only the session has is kept from it");
        Check(SessionRows.ChromeTakes("operation.preview", RowWords.NotBuilt, false, false, "KeyP"), "without a session the key of an unbuilt row says nothing");
        foreach (bool session in new[] { true, false })
        {
            Check(SessionRows.ChromeTakes("session.undo", null, session, true, "Ctrl+KeyZ"), "sample mode runs its own row");
            Check(!SessionRows.ChromeTakes("session.undo", "x", session, true, "Ctrl+KeyZ"), "sample mode takes a key it left alone before");
        }
    }

    // Item 3: the commit stands while its picture is on its way; nothing here asks for the command again.
    private static void K2P1APendingPictureKeepsTheCommandAndTheLastPicture()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); int received = 0; feed.Received += _ => received++;
        // What is installed or only submitted is not on the screen: the frame must be presented (P1-02).
        feed.Take(session.Open()); Equal(feed.Picture, PictureState.Pending, "a picture nobody has seen is current");
        feed.Submitted(1, 1, 1, false); Equal(feed.Picture, PictureState.Pending, "a frame that was only submitted confirms its picture");
        feed.Presented(1); Equal(feed.Picture, PictureState.Current);
        feed.Take(session.Twist(3, 5)); Equal(feed.Picture, PictureState.Pending, "the receipt's word that the picture is installed confirms it"); Equal(feed.Moves!.Cursor, 1, "the commit waits for its picture");
        K2P1Frame(feed, 2, 1); Equal(feed.Picture, PictureState.Pending, "a frame of the older state shows as the new one"); Equal(received, 2, "the picture sent the command again");
        Equal(feed.Why("app.reconnect", null), SessionRows.NoRecovery, "a picture on its way asks for a recovery");
        // The labels of the new state over the older publication are not its picture; a held frame names the last one again.
        feed.Submitted(3, 2, 1, false); feed.Presented(3); Equal(feed.Picture, PictureState.Pending, "the older publication confirms the new state");
        feed.Submitted(3, 2, 2, true); feed.Presented(3); Equal(feed.Picture, PictureState.Pending, "a held frame confirms the new state");
        K2P1Frame(feed, 4, 2); Equal(feed.Picture, PictureState.Current);
        feed.Take(session.Did("protection.policy.set", null, outcome: "no_effect")); Equal(feed.Picture, PictureState.Current, "a command that changes no picture waits for one");
        // The host's answer for the same receipt says where the picture is as well.
        feed.Take(session.Twist(4, 6, picture: "pending")); string text = JsonSerializer.Serialize(session.Newest).Replace("\"state\":\"pending\"", "\"state\":\"awaiting_recovery\"");
        feed.Take("{\"version\":1,\"oldest\":1,\"latest\":4,\"receipts\":[" + text + "]}"); Equal(feed.Picture, PictureState.AwaitingRecovery); Equal(received, 4, "the receipt was followed twice");
        // The window draws the committed mark for a current picture alone, and feeds the frames where the core answers.
        string describe = Repo("renderer/shell/project/ShellChrome.cs").Split("private void Describe()")[1].Split("\n    }\n")[0], shell = Repo("renderer/shell/project/Shell.cs");
        int pending = describe.IndexOf("else if (Feed.Marked == PictureState.Pending)", StringComparison.Ordinal), current = describe.IndexOf("else if (Feed.Marked == PictureState.Current)", StringComparison.Ordinal);
        Check(pending > 0 && pending < current && current < describe.IndexOf("\"mark.committed\"", StringComparison.Ordinal), "a pending picture has the committed mark");
        Check(shell.Contains("Feed.Submitted(frame.Sequence, frame.EngineRevision, frame.PublicationRevision, frame.Held != 0);", StringComparison.Ordinal) && shell.Contains("Confirmed(_presented[i].Sequence);", StringComparison.Ordinal), "the feed does not see the frames");
    }

    // Item 3: a picture that failed leads to the recovery row, and stands until a frame is drawn.
    private static void K2P1AFailedPictureLeadsToTheRecoveryRow()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); int changes = 0; feed.PictureChanged += () => changes++;
        feed.Take(session.Open()); K2P1Frame(feed, 1, 1); feed.Take(session.Twist(3, 5, picture: "pending")); feed.Submitted(2, 1, 1, false); feed.Lost(); feed.Lost();
        Equal(feed.Picture, PictureState.AwaitingRecovery); Equal(changes, 3, "current, pending, then awaiting"); Equal(feed.Moves!.Cursor, 1, "the commit went with its picture");
        Equal(feed.Why("app.reconnect", null), null, "the recovery row"); Check(feed.RecoveryWords.EndsWith(K2P1Label("app.reconnect"), StringComparison.Ordinal), feed.RecoveryWords);
        // The next command is not held back, and an older picture that is drawn again is not the new state's.
        feed.Take(session.Undo()); Equal(feed.Picture, PictureState.AwaitingRecovery, "a receipt calls a lost picture current");
        feed.Presented(2); feed.Submitted(2, 9, 9, true); Equal(feed.Picture, PictureState.AwaitingRecovery, "a frame from before the loss, or a held one, ends the recovery");
        K2P1Frame(feed, 3, 1); Equal(feed.Picture, PictureState.Pending); K2P1Frame(feed, 4, 4); Equal(feed.Picture, PictureState.Current); Equal(feed.Why("app.reconnect", null), SessionRows.NoRecovery);
        // A device that is gone and comes back shows the same state again only once a new frame is seen.
        feed.Lost(); feed.Submitted(5, 4, 4, false); Equal(feed.Picture, PictureState.Pending, "the picture from before the loss confirms the one after it"); feed.Presented(5); Equal(feed.Picture, PictureState.Current);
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
        Equal(feed.Why("job.stop", null), SessionRows.NoJob);
        jobs.Take(K2P1Jobs(new[] { K2P1Job("session", 7, "protection.orbit.set"), K2P1Job("view", 7, null, "waiting") }));
        Sequence(jobs.Live.Select(j => (j.Owner, j.Running)), new[] { ("session", true), ("view", false) }); Equal(feed.Why("job.stop", null), null);
        Sequence(jobs.Feedback.Tasks.Select(t => t.Name), new[] { K2P1Label("protection.orbit.set"), "view job 7" });
        var states = new PanelStates { TwoAxes = true }; var panels = new Dictionary<string, string> { [SessionJobs.Origin] = "tasks" };
        PanelJobs.Show(states, jobs.Feedback, panels); Check(states.BusyOf("tasks") != null, "the Tasks tab shows no busy sign");
        Equal(jobs.Named("7")?.Owner, "session"); Equal(jobs.Named("view:7")?.Owner, "view"); Equal(jobs.Named("8"), null);
        // The stop is asked once, whether the row, the task's Cancel or the busy sign asks it.
        jobs.Stop(jobs.Named("7")!); jobs.Stop(jobs.Named("7")!); Equal(stopped.Count(id => id == 7), 1, "asks of one job's stop");
        stopped.Clear(); jobs.Feedback.Cancel(jobs.Feedback.Tasks[1].Id); Equal(stopped.Count, 1, "the task's Cancel");
        // The ends: a receipt says a session job's, a result another's. No end of theirs asks the host for a stop.
        stopped.Clear(); jobs.Take(K2P1Jobs(new[] { K2P1Job("session", 8, "protection.orbit.set"), K2P1Job("session", 9, "protection.orbit.set"), K2P1Job("research", 1, null) }));
        feed.Take(session.Did("protection.orbit.set", null, outcome: "refused", source: "job", message: "x", job: 8)); feed.Take(session.Did("protection.orbit.set", null, outcome: "cancelled", source: "job", job: 9));
        jobs.Take(K2P1Jobs(Array.Empty<object>(), K2P1Result("research", 1)));
        Sequence(jobs.Feedback.Tasks.Skip(2).Select(t => t.State), new[] { TaskState.Failed, TaskState.Cancelled, TaskState.Ok }); Equal(stopped.Count, 0, "an end was sent as a stop");
        Check(jobs.Live.Count == 0 && jobs.Results.Single() is { Type: "report", Stale: false, Dropped: false }, "the result");
        int changed = 0; jobs.Changed += () => changed++; jobs.Take(K2P1Jobs(Array.Empty<object>(), K2P1Result("research", 1)));
        Equal(changed, 0, "the same list is a change");
    }

    // P1-01: a row that changes the session goes with the solver's action or not at all, and a confirmation not yet.
    private static void K2P1NoChangeOfTheSessionGoesWithoutTheSolver()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); var host = new K2P1Host(); var gate = new SessionGate(LabRegistry(), feed, host);
        feed.Take(session.Open()); feed.Take(session.Twist(3, 5)); feed.Take(session.Twist(4, 6)); feed.Take(session.Undo());
        UserEvent press = UserEvent.Click("history");
        foreach (string row in new[] { "session.undo", "session.redo" })
        {
            Equal(gate.Run(row, null, null, (command, argument) => feed.Why(command, argument)), SessionGate.SolverOnly, row + " by a script");
            Equal(gate.Send(row, feed.Args(row)!, null), new SentCall(SentState.NotSent, Why: SessionGate.SolverOnly), row + " by a package");
        }
        foreach (string row in new[] { "jumble.word.commit", "operation.execute", "twist.apply", "session.new", "session.rollback", "protection.position.release", "protection.orbit.unlock", "protection.orbit.set", "tool.m.go" })
            Equal(gate.Send(row, "{}", null).State, SentState.NotSent, row + " without the solver");
        Equal(host.Sent.Length, 0, "sent without the solver: " + string.Join(", ", host.Sent));
        // The confirmation, asked by the row's argument or put into the arguments.
        Check(feed.Why("session.undo", "confirm") != null, "a palette or console argument confirms");
        Equal(gate.Send("session.undo", "{\"hint\":{\"order\":101,\"target\":1},\"confirm\":true}", press).Why, SessionGate.NotConfirmed, "a first press confirms");
        Check(!feed.Args("session.undo")!.Contains("confirm", StringComparison.Ordinal), "the undo carries a confirmation"); Equal(host.Sent.Length, 0, "a confirmation was sent");
        // The solver's press sends it once, after the keys on their way, and a reading needs no press.
        Equal(gate.Run("session.undo", null, press, (command, argument) => feed.Why(command, argument)), null); Sequence(host.Asked.TakeLast(2), new[] { "settle", "session.undo" }, string.Join(", ", host.Asked));
        Equal(gate.Send("view.residuals", "{}", null).State, SentState.Ended, "a reading by a package"); Equal(host.Sent.Length, 2, string.Join(", ", host.Sent));
        // A twist key on its way takes the redo with it, so the row is asked again once the key is answered.
        Equal(feed.Why("session.redo", null), null); host.Settles = () => feed.Take(session.Twist(5, 7));
        Equal(gate.Run("session.redo", null, press, (command, argument) => feed.Why(command, argument)), SessionRows.NothingToRedo); Equal(host.Sent.Length, 2, "a redo that the key on its way took");
        host.Open = false; Equal(gate.Send("view.residuals", "{}", press).Why, SessionRows.NoSession); Equal(host.Sent.Length, 2, "sent without a session");
    }

    // P1-01: the controls that raise an undo or a redo hand the solver's action on; a script's step has none to hand on.
    private static void K2P1EveryControlHandsItsActionOn()
    {
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"), results = Repo("renderer/shell/project/Shell.Results.cs"), seat = Repo("renderer/shell/project/ShellAdapters.cs");
        foreach (string hands in new[]
        {
            "SendRow(command, argument, asked); break;", "gate.Run(command, argument, asked, gated)", "package.Execute(command, argument, asked); break;",
            "history.Command += (command, argument) => ExecuteAt(command, argument, null, RowsA.DockPress);", "radial.Chosen += entry => RunEntry(entry.Command, entry.Argument, \"radial menu\");",
            "contextMenu.Chosen += entry => RunEntry(entry.Command, entry.Argument, \"context menu\");", ": UserEvent.Click(from) with { Saw = menuSaw });", ": UserEvent.Click(\"command palette\") with { Saw = menuSaw });",
            "RunKey(binding.Key, row.Command, row.Argument, row.Label, UserEvent.Key(binding.Key));", "void Execute(string command, string? argument) => ExecuteAt(command, argument, null);",
        }) Check(chrome.Contains(hands, StringComparison.Ordinal), "the shell lost " + hands);
        Check(results.Contains("chrome.RunAsked, Gate.Send, Switched);", StringComparison.Ordinal) && seat.Contains("Action<string, string?, UserEvent?> Run, Func<string, string, UserEvent?, SentCall> Send", StringComparison.Ordinal), "a package sends without saying who asked");
    }

    // P1-03: only the host ends a job. The task says that it is stopping, and one ask is sent.
    private static void K2P1AStopWaitsForTheHostsAnswer()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); var host = new K2P1Host(); _ = new SessionGate(LabRegistry(), feed, host); feed.Take(session.Open());
        var said = new List<string>(); feed.Said += (line, _) => said.Add(line); FeedbackModel tasks = feed.Jobs.Feedback; tasks.ArmsFirst = true;
        string list = K2P1Jobs(new[] { K2P1Job("session", 7, "protection.orbit.set") }); host.Reads = () => feed.Jobs.Take(list); host.Reads();
        TaskItem Task() => tasks.Tasks[^1];
        var states = new PanelStates { TwoAxes = true }; var panels = new Dictionary<string, string> { [SessionJobs.Origin] = "tasks" };
        // Esc twice asks once; a third Esc and the tab's Cancel ask no more, and the job still works.
        Equal(EscArm.Press(tasks), EscStep.Armed); Equal(EscArm.Press(tasks), EscStep.Stopped); Equal(Task().State, TaskState.Stopping, "the task before the host's answer");
        Equal(EscArm.AskedWords(tasks, Task()), "stopping " + Task().Name); Equal(EscArm.Press(tasks), EscStep.Nothing);
        PanelJobs.Show(states, tasks, panels); Check(states.BusyOf("tasks") != null, "a job that is stopping leaves its tab idle"); Equal(PanelJobs.Cancel(states, tasks, "tasks"), null);
        Sequence(host.Sent, new[] { "cancel session:7" }, "the asks: " + string.Join(", ", host.Sent)); Equal(said.Count, 0, string.Join(" | ", said));
        // The host's end is the job's, whichever it is.
        feed.Take(session.Did("protection.orbit.set", null, outcome: "cancelled", source: "job", job: 7)); list = K2P1Jobs(Array.Empty<object>()); host.Reads(); Equal(Task().State, TaskState.Cancelled);
        Equal(EscArm.AskedWords(tasks, Task()), EscArm.StoppedWords(Task()));
        // A refusal and a failed call: the job goes on, the solver reads why, and may ask again.
        list = K2P1Jobs(new[] { K2P1Job("session", 8, "protection.orbit.set") }); host.Reads(); string stop = K2P1Label("job.stop") + ": ";
        host.Cancels = _ => (true, false, "the job cannot stop here"); feed.Jobs.Stop(feed.Jobs.Named("8")!); Equal(Task().State, TaskState.Running, "after a refusal"); Equal(said[^1], stop + "the job cannot stop here");
        Equal(EscArm.AskedWords(tasks, Task()), null, "a stop that was refused reads as one");
        host.Cancels = _ => (false, false, "the host did not answer"); feed.Jobs.Stop(feed.Jobs.Named("8")!); Equal(Task().State, TaskState.Running, "after a failed call"); Equal(said[^1], stop + "the host did not answer");
        // A job that ended before the ask reached it ended as its receipt says, and no refusal is said.
        host.Cancels = _ => { feed.Take(session.Did("protection.orbit.set", null, outcome: "no_effect", source: "job", job: 8)); list = K2P1Jobs(Array.Empty<object>()); return (true, false, "the session job 8 is not live"); };
        feed.Jobs.Stop(feed.Jobs.Named("8")!); Equal(Task().State, TaskState.Ok, "a job that was done"); Equal(said.Count, 2, string.Join(" | ", said));
        // The sample's jobs have no host, and their cancel ends them as before.
        var sample = new FeedbackModel(); TaskItem own = sample.Start("own", "tasks", false); Check(sample.Cancel(own.Id) && sample.Tasks[0].State == TaskState.Cancelled && !sample.Cancel(own.Id), "the sample's cancel");
    }

    // P1-04: the undo that can run no more while its key is down, and an overlay that opens, move neither repeat nor release.
    private static void K2P1AKeyStaysWithWhoGotItsPress()
    {
        var owners = new KeyOwners(); bool chrome = false; int asked = 0; bool Takes() { asked++; return chrome; }
        Check(!owners.Window(90, true, false, Takes), "the session's press"); chrome = true;
        Check(!owners.Window(90, true, true, Takes) && !owners.Window(90, true, true, Takes), "a repeat went to the window"); Check(!owners.Window(90, false, false, Takes), "the release went to the window, and the session's router holds the key");
        Equal(asked, 1, "the owner was asked again");
        Check(owners.Window(90, true, false, Takes), "the next press is decided anew"); chrome = false; Check(owners.Window(90, true, true, Takes) && owners.Window(90, false, false, Takes), "the window's key went to the session");
        Check(!owners.Window(90, false, false, Takes), "a release without a press is the window's");
        Check(Repo("renderer/shell/project/ShellChrome.cs").Contains("_owners.Window((long)key.PhysicalKeycode, key.Pressed, key.Echo, () => TakesPress(key));", StringComparison.Ordinal), "the shell decides at each event");
    }

    // P1-05: the two key sets that ship. The host's map has Ctrl+Z and Ctrl+Y alone, so the left hand's Z and X did nothing.
    private static void K2P1APresetsUndoKeyRunsTheRow()
    {
        CommandRegistry registry = LabRegistry(); Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        KeySets sets = KeySets.Load(Path.Combine(Root, "tools/looklab/data/design/keymaps"), registry, defaults); Check(sets.Names.Contains("left-hand"), "the left hand's set is gone");
        string host = Repo("rust/c600-command/src/keys/keymap.rs");
        Check(Regex.IsMatch(host, @"'z'[^\n]*session\.undo") && Regex.IsMatch(host, @"'y'[^\n]*session\.redo"), "the host's map binds other keys");
        foreach (string name in new[] { KeySets.Default, "left-hand" })
        {
            Keymap keys = sets.Choose(name);
            foreach (string row in new[] { "session.undo", "session.redo" })
            {
                Binding[] bound = keys.Bindings.Where(b => b.Command == row).ToArray(); Check(bound.Length > 0, name + " binds no " + row);
                foreach (Binding binding in bound)
                {
                    int cut = binding.Key.LastIndexOf('+') + 1; string chord = binding.Key[..cut] + "Key" + binding.Key[cut..];
                    SessionFeed feed = K2P1Feed(); var session = new K2P1Session(1, 2); var calls = new K2P1Host(); var gate = new SessionGate(registry, feed, calls); feed.Take(session.Open());
                    bool window = SessionRows.ChromeTakes(row, feed.Why(row, null), true, false, chord);
                    Equal(window, chord is not ("Ctrl+KeyZ" or "Ctrl+KeyY"), $"{name}: {binding.Key} of {row}");
                    if (!window) continue;
                    Equal(gate.Run(row, binding.Argument, UserEvent.Key(binding.Key), (command, argument) => feed.Why(command, argument)), null); Sequence(calls.Asked, new[] { "settle", row }, string.Join(", ", calls.Asked));
                }
            }
        }
        // The other history's chord is not this row's.
        Check(SessionRows.ChromeTakes("session.undo", null, true, false, "Ctrl+KeyY") && SessionRows.ChromeTakes("session.redo", null, true, false, null), "a chord that the host binds to another row, or to none");
    }

    // P1-06: a session that is retired leaves its lines and the picture; the next one starts where its opening says.
    private static void K2P1ARetiredSessionLeavesNothing()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); int closed = 0; feed.Closed += () => closed++;
        feed.Take(session.Open()); feed.Take(session.Twist(3, 5)); feed.Take(session.Twist(4, 6)); feed.Jobs.Take(K2P1Jobs(new[] { K2P1Job("session", 1, "protection.orbit.set"), K2P1Job("research", 4, null) }));
        // Its last receipts, a job's end among them, then none is open.
        feed.Take(session.Did("protection.orbit.set", null, outcome: "cancelled", source: "job", job: 1)); ulong latest = feed.Latest; feed.End();
        Equal((feed.Last, feed.Moves!.Entries.Count, feed.Moves!.Cursor, feed.Latest, closed), (null, 0, 0, latest, 1), "what is left"); Equal(feed.Why("session.undo", null), SessionRows.NoSession, "an undo of the retired session"); Equal(feed.Args("session.undo"), null);
        Sequence(feed.Jobs.Feedback.Tasks.Select(t => t.State), new[] { TaskState.Cancelled, TaskState.Running }, "its job, and the research's"); Sequence(feed.Jobs.Live.Select(j => j.Owner), new[] { "research" });
        // The next one: no entry, whatever its opening's numbers look like beside the retired one's.
        K2P1Session next = session.Next("s2", 5, 5); feed.Take(next.Open()); Equal(K2P1Place(feed), "0/0: ", "the opening after a close"); Equal(feed.Why("session.undo", null), null, "the undo of its own steps");
        feed.Take(next.Twist(1, 1)); Equal(K2P1Place(feed), "1/1: Twist C2(ad)(bc)"); feed.Jobs.Take(K2P1Jobs(new[] { K2P1Job("session", 1, "protection.orbit.set") }));
        // Straight from one to another, and the same one opened again (another epoch): the old job is not the new one's.
        K2P1Session again = next.Next("s2", 6, 6); feed.Take(again.Open()); Equal(K2P1Place(feed), "0/0: ", "the same session opened again"); int before = feed.Jobs.Feedback.Tasks.Count;
        Equal(feed.Jobs.Feedback.Tasks[^1].State, TaskState.Unknown, "the job whose end nothing said");
        feed.Jobs.Take(K2P1Jobs(new[] { K2P1Job("session", 1, "protection.orbit.set") })); Equal((feed.Jobs.Feedback.Tasks.Count, feed.Jobs.Feedback.Tasks[^1].State), (before + 1, TaskState.Running), "a number given again names the old job");
        // The retired session's steps are not undone in the new one's history.
        feed.Take(again.Undo()); Equal(K2P1Place(feed), "0/0: ", "an undo of a step from before the window");
        string results = Repo("renderer/shell/project/Shell.Results.cs").Split("private void Switched(ulong revision)")[1].Split("\n    }\n")[0];
        Check(results.IndexOf("TakeReceipts();", StringComparison.Ordinal) is var last && last > 0 && last < results.IndexOf("_session = revision != 0;", StringComparison.Ordinal) && results.Contains("_chrome?.Feed.End();", StringComparison.Ordinal), "the shell keeps the retired session's state");
    }

    // P1-07: a view job that failed or that a newer run replaced was shown as one the solver cancelled.
    private static void K2P1AJobThatIsGoneEndedAsItsRecordSays()
    {
        string Refusal(string code) => JsonSerializer.Serialize(new { code, reason = "why" });
        SessionFeed feed = K2P1Feed(); SessionJobs jobs = feed.Jobs; var records = new Dictionary<ulong, (uint Status, string? Refusal)>
        {
            [1] = (1, null), [2] = (2, Refusal("m6h:run.failed")), [3] = (2, Refusal("KN7:cancelled.revision_replaced")), [4] = (2, Refusal("m6h:cancelled.superseded")), [5] = (2, Refusal("m6h:unknown_outcome")), [6] = (0, null),
        };
        jobs.ViewEnd = ticket => records.TryGetValue(ticket, out var record) ? SessionJobs.OfView(record.Status, record.Refusal) : null;
        jobs.Take(K2P1Jobs(Enumerable.Range(1, 7).Select(id => K2P1Job("view", id, null)).Append(K2P1Job("session", 1, "protection.orbit.set")).Append(K2P1Job("research", 1, null)).ToArray())); jobs.Take(K2P1Jobs(Array.Empty<object>()));
        Sequence(jobs.Feedback.Tasks.Select(t => t.State), new[] { TaskState.Ok, TaskState.Failed, TaskState.Cancelled, TaskState.Cancelled, TaskState.Unknown, TaskState.Unknown, TaskState.Unknown, TaskState.Unknown, TaskState.Unknown },
            string.Join(", ", jobs.Feedback.Tasks.Select(t => t.State)));
        // A stop that the host confirmed is a record too.
        var host = new K2P1Host { Cancels = _ => (true, true, null) }; _ = new SessionGate(LabRegistry(), feed, host); jobs.Take(K2P1Jobs(new[] { K2P1Job("research", 2, null) })); host.Reads = () => jobs.Take(K2P1Jobs(Array.Empty<object>()));
        jobs.Stop(jobs.Named("research:2")!); Equal(jobs.Feedback.Tasks[^1].State, TaskState.Cancelled, "a research job whose stop was confirmed");
        string read = Repo("renderer/shell/project/Shell.Results.cs").Split("private void ReadJobs(")[1].Split("\n    }\n")[0];
        Check(read.IndexOf("library.Jobs(_host)", StringComparison.Ordinal) < read.IndexOf("TakeReceipts();", StringComparison.Ordinal) && read.IndexOf("TakeReceipts();", StringComparison.Ordinal) < read.IndexOf("jobs.Take(answer);", StringComparison.Ordinal), "a job's end is judged before its receipt is read");
    }

    // P1-08: a call that runs on is not echoed as one that ran; its receipt echoes it, once. Another command's receipt on
    // the way hides no echo.
    private static void K2P1ARunningJobIsEchoedOnceAtItsEnd()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); var host = new K2P1Host(); var gate = new SessionGate(LabRegistry(), feed, host); feed.Take(session.Open());
        UserEvent press = UserEvent.Click("rail"); object orbits = new { orbits = new[] { 0, 4 } }; long Sent() => gate.Sent;
        long before = Sent(); host.Invokes = _ => (true, 7, null); Equal(gate.Send("protection.orbit.set", "{}", press), new SentCall(SentState.Running, 7)); Check(Sent() != before, "the window echoes a call that still runs"); Equal(feed.Console.Console.Count, 0, "the echo of a running job");
        feed.Take(session.Did("protection.orbit.set", "step", moves: false, source: "job", args: orbits, job: 7)); Sequence(feed.Console.Console, new[] { "protection.orbit.set(\"0,4\");" }, "its end");
        // One that ends at once, a refusal and a call that did not reach the host.
        host.Invokes = _ => (true, 8, null); host.Reads = () => { feed.Take(session.Did("protection.orbit.set", null, outcome: "cancelled", args: orbits, job: 8)); host.Reads = null; }; Equal(gate.Send("protection.orbit.set", "{}", press).State, SentState.Ended, "a job that ended at once");
        host.Invokes = _ => (true, 0, null); host.Reads = () => { feed.Take(session.Did("protection.orbit.set", null, outcome: "refused", args: orbits)); host.Reads = null; }; Equal(gate.Send("protection.orbit.set", "{}", press).State, SentState.Ended, "a refused command");
        host.Invokes = _ => (false, 0, "the host did not answer"); before = Sent(); Equal(gate.Send("protection.orbit.set", "{}", press), new SentCall(SentState.NotSent, Why: "the host did not answer")); Check(Sent() != before, "a call that was not sent is echoed");
        Equal(feed.Console.Console.Count, 1, string.Join(" | ", feed.Console.Console));
        before = Sent(); feed.Take(session.Twist(3, 5)); Equal(Sent(), before, "a key's receipt hides another row's echo"); feed.Take(session.Did("jumble.word.commit", "step", letters: new[] { (3, 5) })); Check(Sent() != before, "the preview's own commit is echoed twice");
        string chrome = Repo("renderer/shell/project/ShellChrome.cs");
        Check(chrome.Contains("if (sample == null && Sent() != sentBefore) return;", StringComparison.Ordinal) && chrome.Contains("long Sent() => turns?.Gate?.Sent ?? Feed.Invoked;", StringComparison.Ordinal), "the window's echo asks something else");
    }

    // P1-09: the solved picture before any session can be lost, and its recovery is the window's.
    private static void K2P1TheRecoveryNeedsNoSession()
    {
        SessionFeed feed = K2P1Feed(); var host = new K2P1Host { Open = false }; var gate = new SessionGate(LabRegistry(), feed, host); string? Why(string row, string? argument) => feed.Why(row, argument);
        Equal(feed.Why("app.reconnect", null), SessionRows.NoRecovery); feed.Lost(); Equal(feed.Why("app.reconnect", null), null, "a lost picture without a session");
        Equal(gate.Run("app.reconnect", null, null, Why), null); Sequence(host.Sent, new[] { "recover" });
        K2P1Frame(feed, 1, 0); Equal(feed.Picture, PictureState.Current); Equal(gate.Run("app.reconnect", null, null, Why), SessionRows.NoRecovery); Equal(host.Sent.Length, 1);
        // The research's job is stopped without a session as well.
        feed.Jobs.Take(K2P1Jobs(new[] { K2P1Job("research", 1, null) })); Equal(gate.Run("job.stop", "research:1", null, Why), null); Equal(host.Sent[^1], "cancel research:1");
    }

    // P1-10: an undo and a new twist among the dropped receipts leave the same numbers with another step behind them.
    private static void K2P1AGapEmptiesTheHistoryFirst()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session();
        feed.Take(session.Open()); feed.Take(session.Twist(3, 5)); feed.Take(session.Twist(4, 6)); session.Undo(); session.Twist(5, 7);
        feed.Take(session.Did("protection.policy.set", null, outcome: "no_effect")); Equal(K2P1Place(feed), "0/0: ", "a step that was abandoned is still shown"); Equal(feed.Why("session.undo", null), null, "the undo of a step that is not shown");
        feed.Take(session.Twist(6, 8)); Equal(K2P1Place(feed), "1/1: Twist C7(adb)", "the first step after the gap"); feed.Take(session.Undo()); feed.Take(session.Undo()); Equal(K2P1Place(feed), "0/1: Twist C7(adb)", "an undo past it");
    }

    // Item 1: the code that made history steps from the pressed chord is gone.
    private static void K2P1TheShellReadsNoChord()
    {
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"), shell = Repo("renderer/shell/project/Shell.cs");
        foreach (string gone in new[] { "void Committed(", "void Stepped(", "void Refused(", "Moves.Commit(", "Moves.Undo(", "Moves.Redo(" }) Check(!chrome.Contains(gone, StringComparison.Ordinal), "ShellChrome.cs still has " + gone);
        // The answer's body stands in two functions since the private record names the press of each answer.
        string answered = shell.Split("private void Answered(")[1].Split("\n    }\n")[0] + shell.Split("private void ApplyAnswer(")[1].Split("\n    }\n")[0];
        Check(!answered.Contains("_chrome", StringComparison.Ordinal) && Regex.Matches(answered, @"TakeReceipts\(\);").Count == 3, "a key's answer tells the chrome something its receipt does not");
    }

    // Items 2 and 3: one availability function, one way to the session, and one place that recovers.
    private static void K2P1TheShellSendsThroughOneFunction()
    {
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"), shell = Repo("renderer/shell/project/Shell.cs"), results = Repo("renderer/shell/project/Shell.Results.cs");
        Equal(Regex.Matches(chrome + shell + results, @"\.Invoke\(_host").Count, 1, "ways to send a row");
        Equal(Regex.Matches(chrome + shell + results, @"library\.Recover\(").Count, 1, "places that recover");
        Check(!shell.Contains("library.Recover(", StringComparison.Ordinal), "Shell.cs recovers at every frame that failed");
        Check(chrome.Contains("string? gated(string command, string? argument) =>\n            ShellJumble.Solving ? Instead.Told(command, RowWords.Plain(explored(command, argument))) : RowWords.Plain(explored(command, argument));", StringComparison.Ordinal) && chrome.Contains("_unavailable = gated;", StringComparison.Ordinal),
            "a reason reaches the solver without RowWords");
        foreach (string asks in new[] { "new PaletteModel(registry, keymap, gated)", "new RadialOverlay(registry, gated,", "new ContextMenuOverlay(registry, gated,", "bar.Unavailable = BarUnavailable;", "history.Unavailable = DockUnavailable;" })
            Check(chrome.Contains(asks, StringComparison.Ordinal), "a control asks another function: " + asks);
    }

    // Item 5: Shell.cs and ShellChrome.cs call every package's adapter, whose defaults say that it is not in this build.
    private static void K2P1EachPackageHasItsPlace()
    {
        string calls = Repo("renderer/shell/project/ShellChrome.cs") + Repo("renderer/shell/project/Shell.cs") + Repo("renderer/shell/project/Shell.Results.cs"), shared = Repo("renderer/shell/project/ShellAdapters.cs");
        Check(shared.Contains("string? Missing => ShellAdapters.NotBuilt;", StringComparison.Ordinal), "the default does not say that a package is not in this build");
        foreach (string call in new[] { "ShellAdapters.Owner(", "ShellAdapters.Lifecycle.Start(", ".Closing(library, _host)", ".Attach(seat)", ".Step(adopted)", ".Detach()", ".Views(views.Global", "overlay.Lay(workspaces, keymap, registry, look)", "keymap = laid.Keys;", "frame.TakeWorkspaces(laid.Layouts, laid.Show);" })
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
        Check(chrome.Contains("AttachFeed(history, Execute, live && sample == null, keyMap, ", StringComparison.Ordinal), "the session's jobs take the sample's Tasks panel");
        // The sample's own history refuses an empty transaction, as before.
        var moves = new MoveHistory();
        try { moves.Commit("hand", "nothing", "10:00", "nothing", Array.Empty<string>()); throw new Exception("an empty transaction was taken"); } catch (FormatException) { }
        Equal(moves.Record("hand", "a lock", "10:00", "a lock", Array.Empty<string>()).Id, "t-0001"); moves.Clear(); Equal((moves.Cursor, moves.Entries.Count), (0, 0));
    }
}
