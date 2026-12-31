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
        (nameof(K2UndoTheLibrarySeesTheEmptiedDraft), K2UndoTheLibrarySeesTheEmptiedDraft),
        (nameof(K2UndoTheButtonsSayWhatTheNextPressDoes), K2UndoTheButtonsSayWhatTheNextPressDoes),
        (nameof(K2UndoAPressSaysWhatItDidAndWhatIsLeft), K2UndoAPressSaysWhatItDidAndWhatIsLeft),
        (nameof(K2UndoAnEntryIsReadOnce), K2UndoAnEntryIsReadOnce),
        (nameof(K2UndoOneRowIsComparedAtATime), K2UndoOneRowIsComparedAtATime),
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
        var next = new NextSteps(); var host = new K2HistHost { Now = new[] { "lived first" } }; int drawn = 0; next.Changed += () => drawn++;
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
        var next = new NextSteps(); var host = new K2HistHost { Now = new[] { "lived first" } }; CommandReceipt first = K2UndoReceipt(); next.Take(first, row => row); next.Step(host, first.Moment, null);
        // The entry that is undone now is the one that a redo would do; the words are the entry's own.
        Equal(next.Take(K2UndoReceipt(SessionRows.Undo, HistoryWay.Undo, 54, 55, 54), row => row), $"Undone: {K2UndoName(55)}, 54 of 58 steps left");
        Equal(next.Take(K2UndoReceipt(SessionRows.Redo, HistoryWay.Redo, 55, 56, 55), row => row), $"Redone: {K2UndoName(55)}, now 55 of 58 steps");
        // Not read yet: it says that one step was undone, and never another one's name.
        Equal(new NextSteps().Take(K2UndoReceipt(SessionRows.Undo, HistoryWay.Undo, 54, 55, 54), row => row), "Undone: 1 step, 54 of 58 steps left");
        // One that was refused undid nothing, and an undo of the layout is none of the puzzle.
        Equal(next.Take(K2UndoReceipt(SessionRows.Undo, null) with { Outcome = CommandOutcome.Refused }, row => row), null); Equal(next.Take(K2UndoReceipt("layout.undo", HistoryWay.Undo), row => row), null);
        K2P4InOrder(Repo("renderer/shell/project/ShellAdapters.History.cs"), "the status line", "_next.Take(receipt", "SolveHistory.Jumped(receipt)", "Frame.Say(words)");
    }

    // Never: work in each frame, or a page for each undo of steps that were read already.
    private static void K2UndoAnEntryIsReadOnce()
    {
        var next = new NextSteps(); var host = new K2HistHost { Now = new[] { "lived first" } }; CommandReceipt receipt = K2UndoReceipt(); next.Take(receipt, row => row);
        for (int i = 0; i < 5; i++) next.Step(host, receipt.Moment, null); Equal(host.Reads, 1, "it reads in each frame");
        for (long at = 54; at > 40; at--) { next.Take(K2UndoReceipt(SessionRows.Undo, HistoryWay.Undo, at, at + 1, (int)at), row => row); Check(!next.Due, "entry " + at + " is asked for again"); }
        // What the History dock has read is not read here once more.
        next = new NextSteps(); next.Take(receipt, row => row); next.Step(host, receipt.Moment, K2UndoPage()); Equal((host.Reads, next.Due, next.Words(true, row => row)), (1, false, "Undo: " + K2UndoName(55)));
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
}
