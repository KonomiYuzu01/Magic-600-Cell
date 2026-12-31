using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// The owner's picks of 31 December 2026 on taking back: Q5.3 (the draft after a commit), Q6.2 (what the next undo does, and what one
// did) and Q6.3 (a step beside the present state). Q2.3 (the layout has no history) is in LayoutSessionTests.cs, D02PortLayoutTests.cs
// and D03CTests.cs, where the layout's rules are. The controls themselves run in the lane (Live/K2HistoryUi.cs).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2UndoTests() => new (string, Action)[]
    {
        (nameof(K2UndoACommitEmptiesTheDraftAndOneLineStands), K2UndoACommitEmptiesTheDraftAndOneLineStands),
        (nameof(K2UndoTakeBackPutsTheStepsInAndUndoesNothing), K2UndoTakeBackPutsTheStepsInAndUndoesNothing),
        (nameof(K2UndoTheLineGoesWithTheNextStepOrTheSolve), K2UndoTheLineGoesWithTheNextStepOrTheSolve),
        (nameof(K2UndoACommittedPartSaysWhatStays), K2UndoACommittedPartSaysWhatStays),
        (nameof(K2UndoTheLibrarySeesTheEmptiedDraft), K2UndoTheLibrarySeesTheEmptiedDraft),
        (nameof(K2UndoTheButtonsSayWhatTheNextPressDoes), K2UndoTheButtonsSayWhatTheNextPressDoes),
        (nameof(K2UndoAPressSaysWhatItDidAndWhatIsLeft), K2UndoAPressSaysWhatItDidAndWhatIsLeft),
        (nameof(K2UndoAPressIsForTheStepThatItsWordsNamed), K2UndoAPressIsForTheStepThatItsWordsNamed),
        (nameof(K2UndoTwoPressesBeforeAPictureAreOneStep), K2UndoTwoPressesBeforeAPictureAreOneStep),
        (nameof(K2UndoAnEntryIsReadOnce), K2UndoAnEntryIsReadOnce),
        (nameof(K2UndoOneRowIsComparedAtATime), K2UndoOneRowIsComparedAtATime),
        (nameof(K2UndoAComparedStepIsCountedWithoutTheWholeList), K2UndoAComparedStepIsCountedWithoutTheWholeList),
    };

    private static K2DraftHost K2UndoDrafted()
    {
        var host = new K2DraftHost();
        host.Writes("Prepare", K2DraftHost.Turns(5)); host.Writes("Core", K2DraftHost.Turns(3, -7, 8)); host.Writes("Cleanup", K2DraftHost.Turns(-5)); host.Settle();
        Sequence(host.View.Phases.Select(phase => phase.Counts), new[] { "1 turn", "3 turns", "1 turn" });
        return host;
    }
    private static string K2UndoCounts(K2DraftHost host) => string.Join(" | ", host.View.Phases.Select(phase => phase.Counts));

    // Never: a word that is on the puzzle already stands in the draft as if it still had to be done.
    private static void K2UndoACommitEmptiesTheDraftAndOneLineStands()
    {
        K2DraftHost host = K2UndoDrafted(); Equal(host.View.Offer, null, "a line before any commit");
        host.Commits(); host.Settle();
        Equal(K2UndoCounts(host), "empty | empty | empty", "the phases after the commit");
        Equal(host.View.Offer, new DraftOffer("Just committed: 5 steps.", "Take back", SolveDraft.EditRow, SolveDraft.TakesBack));
        // A turn on the puzzle and a selection draft nothing, so the line stays; one turn is one step.
        host.Turn(); host.Settle(); Check(host.View.Offer != null, "a turn took the line away");
        host = new K2DraftHost(); host.Writes("Core", K2DraftHost.Turns(4)); host.Settle(); host.Commits(); host.Settle(); Equal(host.View.Offer!.Words, "Just committed: 1 step.");
    }

    // Never: taking back undoes the commit, is sent twice, or gives other steps than the ones that were committed.
    private static void K2UndoTakeBackPutsTheStepsInAndUndoesNothing()
    {
        K2DraftHost host = K2UndoDrafted(); host.Commits(); host.Settle(); int state = host.State; host.Sent.Clear();
        host.Line.Press(host.View.Offer!.Row, host.View.Offer.Argument); host.Settle();
        Sequence(host.Sent, new[] { SolveDraft.EditRow + " {\"phase\":\"Prepare\",\"word\":{\"record\":\"solving/draft\"}}" }, "what the press sent");
        Equal((K2UndoCounts(host), host.State), ("1 turn | 3 turns | 1 turn", state), "the steps, or the puzzle"); Equal(host.View.Offer, null, "the line stands on");
        // A second press of the same control says why it does nothing.
        host.Line.Press(SolveDraft.EditRow, SolveDraft.TakesBack); host.Settle(); Equal(host.Sent.Count, 1, "it is sent twice"); Sequence(host.Said, new[] { SolveDraft.EditRow + ": " + SolveDraft.NoneCommitted }, "a press ends in nothing");
        // Twice before the phases are read again.
        host = K2UndoDrafted(); host.Commits(); host.Settle(); host.Sent.Clear(); for (int i = 0; i < 2; i++) host.Line.Press(SolveDraft.EditRow, SolveDraft.TakesBack); Equal((host.Sent.Count, host.Said.Count), (1, 1), "two quick presses"); host.Settle(); Equal(K2UndoCounts(host), "1 turn | 3 turns | 1 turn");
    }

    private static void K2UndoTheLineGoesWithTheNextStepOrTheSolve()
    {
        K2DraftHost host = K2UndoDrafted(); host.Commits(); host.Settle(); host.Writes("Core", K2DraftHost.Turns(2)); host.Settle();
        Equal((host.View.Offer, K2UndoCounts(host)), ((DraftOffer?)null, "empty | 1 turn | empty"), "the next step");
        host = K2UndoDrafted(); host.Commits(); host.Settle(); host.Opening = "o2"; host.Committed = null; host.Line.Take(host.Receipt()); Equal(host.View.Offer, null, "the line of another solve"); host.Settle(); Equal(host.View.Offer, null);
        // What the solver is asked, and a turn that was refused, stand before it.
        host = K2UndoDrafted(); host.Commits(); host.Settle(); host.Line.Press(SolveDraft.PolicyRow, null); Check(host.View.Offer!.Row == SolveDraft.PolicyRow, "the question is hidden by the line");
    }

    // Never: the first turns of the draft are on the puzzle, all its steps stand there still, and nothing says so.
    private static void K2UndoACommittedPartSaysWhatStays()
    {
        K2DraftHost host = K2UndoDrafted();
        void Built(ulong preview, string args) => host.Line.Take(host.Receipt(PreviewWords.BuildRow, CommandOutcome.NoEffect) with { Args = args, Preview = preview });
        void Commits(ulong preview) { host.State++; host.Line.Take(host.Receipt(PreviewWords.CommitRow) with { Args = $"{{\"confirm\":true,\"preview\":{preview}}}" }); host.Settle(); }
        string First(int turns, int of) => $"{{\"draft\":{{\"part\":{{\"first\":{turns},\"preview\":{of}}}}}}}";
        // The host works the part out beside the frames, and holds no preview meanwhile.
        Built(7, SolveDraft.DraftRecord); host.Settle(); Built(8, First(2, 7)); Commits(8);
        Sequence(host.Told, new[] { "Committed the first 2 turns. The draft still holds all 5 steps." }, "after a part: " + string.Join(" | ", host.Told)); Equal((K2UndoCounts(host), host.View.Offer), ("1 turn | 3 turns | 1 turn", null));
        // A part of a part is one of the draft too, and one turn is one.
        host.Told.Clear(); Built(9, SolveDraft.DraftRecord); Built(10, First(4, 9)); Built(11, First(1, 10)); Commits(11); Sequence(host.Told, new[] { "Committed the first turn. The draft still holds all 5 steps." }, "after a part of a part: " + string.Join(" | ", host.Told));
        // The part of another word, and the whole draft, leave nothing to say here.
        host.Told.Clear(); Built(12, "{\"draft\":\"word[1, 2, 3]\"}"); Built(13, First(2, 12)); Commits(13); Built(14, SolveDraft.DraftRecord); host.Commits(); host.Settle(); Equal(host.Told.Count, 0, "said of another word: " + string.Join(" | ", host.Told));
    }

    // The library shows the draft beside it: a question to save a phase ends when a commit empties it, and a turn ends none.
    private static void K2UndoTheLibrarySeesTheEmptiedDraft()
    {
        K2MacHost host = K2MacHolds(("cycle", 1, 4)); host.Draft["Core"].Add(("cycle", 1, null)); SolveMacros macros = K2MacNaming(host); string argument = macros.Asked!.Argument("new");
        macros.Take(host.Turn() with { Row = SolveDraft.TurnRow }); K2MacFrames(macros, host); Check(macros.Press(LibraryModel.SaveRow, argument).Row != null, "a turn ends the question");
        host.Draft["Core"].Clear(); macros.Take(host.Turn() with { Row = PreviewWords.CommitRow }); K2MacFrames(macros, host);
        Equal(macros.Asked, null, "a phase that was committed is asked about"); K2MacNotSent(macros.Press(LibraryModel.SaveRow, "phase:Core"), SolveMacros.Empty, "a phase that a commit emptied");
    }

    // The solve of the host's own record: 55 of 58 steps are done, the head is entry 55 and a redo does entry 56.
    private static CommandReceipt K2UndoReceipt(string? row = null, HistoryWay? way = null, long? undo = 55, long? redo = 56, int cursor = 55, string of = "lived first") => K2HistReceipt(of, row, way) with
    {
        Moves = new HistoryPlace(null, null, cursor, 58, undo is { } back ? $"{{\"order\":64,\"target\":{back}}}" : null, redo is { } forth ? $"{{\"order\":64,\"target\":{forth}}}" : null),
    };
    private static string K2UndoName(long entry) => SolveHistoryWords.Name(K2UndoPage().Entries.Single(one => one.Entry == entry), row => row);
    private static SolveHistoryPage K2UndoPage() => ((SolveTold<SolveHistoryPage>)new K2HistHost { Now = new[] { "lived first" } }.Read(SolveRequests.History(false, 50), K2HistReceipt("lived first").Moment!)).Value;

    private static void K2UndoTheButtonsSayWhatTheNextPressDoes()
    {
        var next = new NextSteps(() => 0); var host = new K2HistHost { Now = new[] { "lived first" } }; int drawn = 0; next.Changed += () => drawn++;
        Equal((next.Words(true, row => row), next.Words(false, row => row)), ("Undo", "Redo"), "no solve is open");
        CommandReceipt receipt = K2UndoReceipt(); Equal(next.Take(receipt, row => row), null, "a receipt that undid nothing is told");
        Equal((next.Words(true, row => row), next.Due), ("Undo: 1 step", true), "before it is read");
        next.Step(host, receipt.Moment, null);
        Equal((next.Words(true, row => row), next.Words(false, row => row), next.Due), ("Undo: " + K2UndoName(55), "Redo: " + K2UndoName(56), false)); Check(drawn == 2, "the buttons do not hear of it");
        // A commit is told from what else made turns.
        SolveEntry entry = K2UndoPage().Entries[0] with { Class = "word", Letters = 5, Row = PreviewWords.CommitRow };
        Equal(SolveHistoryWords.Step(entry, row => row), "commit, 5 turns"); Equal(SolveHistoryWords.Step(entry with { Row = "macro.add" }, row => row), "5 turns");
        // Nothing to do on one side: the row alone, and the press has the row's own reason.
        next.Take(K2UndoReceipt(undo: null, cursor: 0), row => row); Equal(next.Words(true, row => row), "Undo");
        // The words need room: 1680 px at the usual size of a control, and more with a larger text.
        Check(!NextSteps.HasRoom(960, 28) && !NextSteps.HasRoom(1600, 28) && NextSteps.HasRoom(1920, 28) && !NextSteps.HasRoom(1920, 42), "the width at which the words stand");
    }

    private static void K2UndoAPressSaysWhatItDidAndWhatIsLeft()
    {
        var next = new NextSteps(() => 0); var host = new K2HistHost { Now = new[] { "lived first" } }; CommandReceipt first = K2UndoReceipt(); next.Take(first, row => row); next.Step(host, first.Moment, null);
        // The entry that is undone now is the one that a redo would do; the words are the entry's own.
        Equal(next.Take(K2UndoReceipt(SessionRows.Undo, HistoryWay.Undo, 54, 55, 54), row => row), $"Undone: {K2UndoName(55)}, 54 of 58 steps left");
        Equal(next.Take(K2UndoReceipt(SessionRows.Redo, HistoryWay.Redo, 55, 56, 55), row => row), $"Redone: {K2UndoName(55)}, now 55 of 58 steps");
        // Not read yet: it says that one step was undone, and never another one's name.
        Equal(new NextSteps(() => 0).Take(K2UndoReceipt(SessionRows.Undo, HistoryWay.Undo, 54, 55, 54), row => row), "Undone: 1 step, 54 of 58 steps left");
        // One that was refused undid nothing, and an undo of the layout is none of the puzzle.
        Equal(next.Take(K2UndoReceipt(SessionRows.Undo, null) with { Outcome = CommandOutcome.Refused }, row => row), null); Equal(next.Take(K2UndoReceipt("layout.undo", HistoryWay.Undo), row => row), null);
        K2P4InOrder(Repo("renderer/shell/project/ShellAdapters.History.cs"), "the status line", "_next.Take(receipt", "SolveHistory.Jumped(receipt)", "Frame.Say(words)");
    }

    // The buttons over a session's gate, as the window has them: a press gives the step that the button named in the last picture.
    private sealed class K2UndoPressed
    {
        public readonly K2P1Session Session = new();
        public readonly K2P1Host Host = new();
        public readonly SessionFeed Feed = K2P1Feed();
        private readonly NextSteps next; private readonly SessionGate gate; private int picture;
        public K2UndoPressed(int twists)
        {
            next = new NextSteps(() => picture); gate = new SessionGate(LabRegistry(), Feed, Host); SolveMoment solve = K2HistReceipt("lived first").Moment!;
            Feed.Received += receipt => next.Take(receipt with { Moment = solve }, row => row);
            Host.Invokes = row => { Feed.Take(row == SessionRows.Undo ? Session.Undo() : Session.Redo()); return (true, 0, null); };
            Feed.Take(Session.Open()); for (int i = 0; i < twists; i++) Feed.Take(Session.Twist(3 + i, 5)); Draws();
        }
        public void Draws() => picture++;
        public string? Button(string row) => gate.Run(row, null, UserEvent.Click("history") with { Step = next.Named(row == SessionRows.Undo) }, (command, argument) => Feed.Why(command, argument));
        public string? Key(string row) => gate.Run(row, null, UserEvent.Key("Ctrl+Z"), (command, argument) => Feed.Why(command, argument));
        public int Stands => Feed.Moves!.Cursor;
    }

    // Never: the button says "Undo: A" and the press undoes C, since two quick twists were still on their way.
    private static void K2UndoAPressIsForTheStepThatItsWordsNamed()
    {
        var on = new K2UndoPressed(1);
        on.Host.Settles = () => { on.Host.Settles = null; on.Feed.Take(on.Session.Twist(4, 6)); on.Feed.Take(on.Session.Twist(5, 7)); };
        Equal((on.Button(SessionRows.Undo), on.Host.Sent.Length, on.Stands), (Presses.Moved, 0, 3), "a press whose step is not the newest any more");
        Equal((on.Button(SessionRows.Undo), on.Host.Sent.Length), (Presses.Moved, 0), "pressed again before the new words are drawn");
        on.Draws(); Equal((on.Button(SessionRows.Undo), on.Stands), ((string?)null, 2), "the press on the words that are drawn");
        // The key names no step: it undoes the newest one, whatever was drawn.
        on.Host.Settles = () => { on.Host.Settles = null; on.Feed.Take(on.Session.Twist(6, 8)); };
        Equal((on.Key(SessionRows.Undo), on.Stands), ((string?)null, 2), "Ctrl+Z after a twist on its way");
        // Both pairs of buttons, in the top bar and in the dock, press by this one way, which asks before a waiting twist is sent.
        string shell = Repo("renderer/shell/project/ShellAdapters.History.cs");
        K2P4InOrder(shell, "both pairs of buttons", "panel.Command += Press;", "row => Press(row, null)", "private void Press(string row, string? argument)", "Step = _next.Named(row == SessionRows.Undo)");
    }

    // Never: two quick clicks undo a second step that no words have named yet, while the first one still holds the picture.
    private static void K2UndoTwoPressesBeforeAPictureAreOneStep()
    {
        foreach (string row in new[] { SessionRows.Undo, SessionRows.Redo })
        {
            var on = new K2UndoPressed(3); if (row == SessionRows.Redo) { for (int i = 0; i < 3; i++) on.Key(SessionRows.Undo); on.Draws(); }
            int sent = on.Host.Sent.Length;
            Equal((on.Button(row), on.Button(row), on.Host.Sent.Length - sent), ((string?)null, Presses.Moved, 1), row + " twice before a picture");
            on.Draws(); Equal((on.Button(row), on.Host.Sent.Length - sent), ((string?)null, 2), row + " after the picture");
        }
    }

    // Never: work in each frame, or a page for each undo of steps that were read already.
    private static void K2UndoAnEntryIsReadOnce()
    {
        var next = new NextSteps(() => 0); var host = new K2HistHost { Now = new[] { "lived first" } }; CommandReceipt receipt = K2UndoReceipt(); next.Take(receipt, row => row);
        for (int i = 0; i < 5; i++) next.Step(host, receipt.Moment, null); Equal(host.Reads, 1, "it reads in each frame");
        for (long at = 54; at > 40; at--) { next.Take(K2UndoReceipt(SessionRows.Undo, HistoryWay.Undo, at, at + 1, (int)at), row => row); Check(!next.Due, "entry " + at + " is asked for again"); }
        // What the History dock has read is not read here once more.
        next = new NextSteps(() => 0); next.Take(receipt, row => row); next.Step(host, receipt.Moment, K2UndoPage()); Equal((host.Reads, next.Due, next.Words(true, row => row)), (1, false, "Undo: " + K2UndoName(55)));
        // Another solve has other entries under the same numbers.
        next.Take(K2UndoReceipt(of: "opened first"), row => row); Equal((next.Words(true, row => row), next.Due), ("Undo: 1 step", true), "the words of the solve before");
        // A solve that cannot be read asks once, and the buttons say what is sure.
        host.Fails = "not now"; next.Step(host, K2HistReceipt("opened first").Moment, null); next.Step(host, receipt.Moment, null); Equal((host.Reads, next.Words(true, row => row)), (2, "Undo: 1 step"));
        next.Close(); Equal((next.Words(true, row => row), next.Due), ("Undo", false));
    }

    // Q6.3: a press at a row opens its state, at another row changes it, and at the same row closes it. The panel's button sends exactly
    // these rows (Live/K2HistoryUi.cs presses it); the view and the list say the same step.
    private static void K2UndoOneRowIsComparedAtATime()
    {
        var host = new FakePastHost(); var view = new PastView(); var history = new SolveHistory(); int drawn = 0; history.Changed += () => drawn++;
        view.Changed += () => history.Compare(view.IsOpen ? view.Wanted : null);
        void Press(long entry) { if (history.Compared == entry) view.Close(host); else view.Open(PastView.ParseEntry(PastView.Argument(entry)), host, null); for (int i = 0; i < 8; i++) { view.Step(host, false); if (view.SeekedPos != null) { host.ConfirmCurrent(); } } }
        view.Take(K2HistReceipt("lived first") with { Opens = true }, host);
        Press(3); Equal((history.Compared, view.Drawn?.Entry), ((long?)3, (long?)3)); Equal(view.HeadLine(entry => ((int)entry, 10)), "After step 3 of 10");
        Press(7); Equal((history.Compared, view.Drawn?.Entry), ((long?)7, (long?)7)); Equal(host.PeakOpenFilms, 1, "two views at once"); int before = drawn;
        for (int i = 0; i < 10; i++) view.Step(host, false); Equal(drawn, before, "the list is drawn anew while nothing happens");
        Press(0); Equal(view.HeadLine(entry => ((int)entry, 10)), "At start (0 of 10)"); Press(0); Equal((history.Compared, view.IsOpen), ((long?)null, false), "a second press does not close it");
        K2P4InOrder(Repo("renderer/shell/project/ShellChrome.cs"), "the word over the present view", "ShellAdapters.Past.Shown = () => _pictureStale = true;", "ShellAdapters.Past.Compared == null ? \"committed\" : \"now\"");
    }

    // Never: the view says "After entry 57" until the solver has scrolled through the whole list, reads the list for its words, or
    // counts an entry that is no step.
    private static void K2UndoAComparedStepIsCountedWithoutTheWholeList()
    {
        var history = new SolveHistory(); var host = new K2HistHost { Now = new[] { "lived first" } }; CommandReceipt receipt = K2UndoReceipt(); history.Take(receipt);
        // Out of sight nothing is read, and what the receipt says is enough for the start and for the step that stands.
        Equal((history.StepOf(0), history.StepOf(55), history.StepOf(20), host.Reads), ((0, 58), (55, 58), ((int?)null, 58), 0), "before the list is read");
        history.Step(host, false); Check(history.Moves.Stands && history.Moves.Shown!.Next != null, "the whole list is read");
        Equal((history.StepOf(57), history.StepOf(9), history.StepOf(8), host.Reads), ((57, 58), (9, 58), ((int?)null, 58), 1), "in the first page");
        // A turn is made: the list is read again, and the step that was named keeps its number.
        history.StepOf(20); history.Take(receipt); Check(!history.Moves.Stands, "the list stands"); Equal(history.StepOf(20), (20, 58), "while the list is read again");
        history.Take(K2UndoReceipt(of: "opened first", undo: null, redo: null)); Equal(history.StepOf(20).Step, null, "the step of another solve");
        // An entry that no undo takes back is no step, and one that was replaced is none any more.
        host.Says = (_, answer) => { JsonNode page = JsonNode.Parse(answer)!; foreach (JsonNode? row in page["value"]!["entries"]!.AsArray()) if ((long)row!["entry"]! is 40 or 30) row["state"] = (long)row["entry"]! == 40 ? "not_undoable" : "replaced"; return page.ToJsonString(); };
        history = new SolveHistory(); history.Take(receipt with { Moves = receipt.Moves with { Length = 56 } }); history.Step(host, false);
        Equal((history.StepOf(41), history.StepOf(40), history.StepOf(39), history.StepOf(30), history.StepOf(29)), ((39, 56), ((int?)null, 56), (38, 56), ((int?)null, 56), (29, 56)), "the entries between the steps");
        K2P4InOrder(Repo("renderer/shell/project/ShellAdapters.History.cs"), "the words over the past state", "ShellAdapters.Past.Attach(seat, _history.StepOf,", "_history.Changed += ShellAdapters.Past.Redraw;");
    }
}
