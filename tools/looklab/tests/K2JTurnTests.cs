using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Magic600.Chrome;

// k2-jturn: jumbling turns by hand in the live window (typed row, Local's slice, held seat keys).
// Covers all nine "What must never happen" invariants.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2JTurnTests() => new (string, Action)[]
    {
        ("K2JTurnNeverCommitsWithoutAPress", K2JTurnNeverCommitsWithoutAPress),
        ("K2JTurnNeverDoubleCommitsOrRepeats", K2JTurnNeverDoubleCommitsOrRepeats),
        ("K2JTurnNeverWrongCapOrState", K2JTurnNeverWrongCapOrState),
        ("K2JTurnNeverWhileFieldEditorOrQuestionHasKeyboard", K2JTurnNeverWhileFieldEditorOrQuestionHasKeyboard),
        ("K2JTurnNeverOnBasePuzzleOrWithJumbleOff", K2JTurnNeverOnBasePuzzleOrWithJumbleOff),
        ("K2JTurnNeverStaysHeldAfterFocusWorkspaceOrSolveChange", K2JTurnNeverStaysHeldAfterFocusWorkspaceOrSolveChange),
        ("K2JTurnNeverRunsViewRowOnSeatKey", K2JTurnNeverRunsViewRowOnSeatKey),
        ("K2JTurnNeverProposesOrChoosesItem", K2JTurnNeverProposesOrChoosesItem),
        ("K2JTurnNeverDropsRowAnswer", K2JTurnNeverDropsRowAnswer),
        ("K2JTurnAHeldSeatShowsItsKeys", K2JTurnAHeldSeatShowsItsKeys),
    };

    private static string JTurnModelPath => Path.Combine(Root, "tools/looklab/app/Chrome/Model/SeatKeysLive.cs");
    private static SeatKeys JTurnSeats() => SeatKeys.Read(Read("data/design/keymap.json"))!;
    private static SolveMoment JTurnMoment(string mode = SolveCrossing.JumbleOn, string digest = "aaa") =>
        new("open-1", "solve", 1, "full", mode, "e1", 1, 0, 0, digest);

    private sealed class FakeJTurnHost : ISessionHost
    {
        public bool Open => true;
        public int Calls { get; private set; }
        public void SettleKeys() { }
        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args) { Calls++; return (true, 0, null); }
        public (bool Taken, bool Ended, string? Why) Cancel(SessionJob job) => (true, true, null);
        public void Read() { }
        public string? Recover() => null;
    }

    private static SliceAnswer ClearAnswer(int cap, int item) => SliceAnswer.Read(K2P7Yes(cap), item);

    private static SliceAnswer BarredAnswer(int cap, int item) => SliceAnswer.Read(K2P7No(cap, "42"), item);

    private static KeptChecks JTurnKept() => new(new ReleaseRecord(), 57, 5);

    // F18: a held seat showed nothing (ADR-D02.42). The line has the keys that turn, and the orders of their turns.
    private static void K2JTurnAHeldSeatShowsItsKeys()
    {
        var (hold, seats) = (new LiveSeatHold(), JTurnSeats());
        Equal(hold.Words, null);
        hold.Key(seats, "Z", true, false, false, true);
        Equal(hold.Words, "Seat 1 (Z held) · second key and the order of its turn: I 5 · ; 2 · ' 5 · , 5 · . 5 · / 5 · [ 3 · ] 3 · - 2 · = 3 · ` 2");
        Equal(hold.Key(seats, "Semicolon", true, false, false, true).Item, 25); Check(hold.Words != null, "the line goes with the first turn");
        hold.Key(seats, "Semicolon", false, false, false, true); hold.Key(seats, "Z", false, false, false, true); Equal(hold.Words, null, "the seat is let go");
        hold.Key(seats, "X", true, false, false, true); Check(hold.Words!.StartsWith("Seat 2 (X held)", StringComparison.Ordinal), hold.Words); hold.Cancel(); Equal(hold.Words, null);
        string chrome = Repo(K2P4Shell + "ShellChrome.cs");
        K2P4InOrder(chrome, "Local's line", "internal void SliceLine(string? words)", "string? seat = _liveSeats.Words;", "words = seat ?? words;", "ViewLine.SetAction(Frame.Local, \"CutSliceLine\", words,");
    }

    // 1. Never a turn committed without a press for it.
    private static void K2JTurnNeverCommitsWithoutAPress()
    {
        Check(!Instead.Rows.Contains("jumble.twist.menu"), "jumble.twist.menu is still in Instead.Rows");
        var reg = CommandRegistry.FromTable(Repo("docs/progress/1.0/command-table.json"));
        var feed = new SessionFeed(reg);
        var host = new FakeJTurnHost();
        var gate = new SessionGate(reg, feed, host);
        var noPress = gate.Send(JumbleTurnRow.Row, JumbleTurnRow.Args(57, 17, JTurnMoment().Revision()), null);
        Equal(noPress.State, SentState.NotSent);
        Equal(noPress.Why, SessionGate.SolverOnly);
        Equal(host.Calls, 0);

        // Releasing Down and receiving a clear verdict only offers Ready; it never commits by itself.
        var slice = new CutSlice();
        var kept = JTurnKept();
        slice.StepItem(16); // item 17
        Check(slice.Press(57, 1.256637), "press admissible");
        var named = slice.Release();
        Equal(named?.Item, 17);
        long rel = kept.Release(17);
        slice.Check(5, rel, 100, JTurnMoment().Revision());
        Check(slice.Judge(57, 5, kept, _ => ClearAnswer(57, 17)), "verdict judged");
        Check(slice.Ready is { Cap: 57, Item: 17, Revision: 5 }, "clear turn offered, not committed");
        Check(slice.Line(57, false).Contains("Enter", StringComparison.Ordinal), "line names Enter");

        // Pressing and releasing a seat key alone never commits.
        var hold = new LiveSeatHold();
        Equal(hold.Key(JTurnSeats(), "C", true, false, false, true).Act, SeatAct.Consume);
        Equal(hold.Key(JTurnSeats(), "C", false, false, false, true).Act, SeatAct.PlainRelease);
        string shellSlice = Repo(K2P4Shell + "D02/ShellSlice.cs");
        Check(shellSlice.Contains("CommitReady(", StringComparison.Ordinal), "ShellSlice lacks explicit CommitReady");
    }

    // 2. Never one press that commits two turns, or a key repeat that commits again.
    private static void K2JTurnNeverDoubleCommitsOrRepeats()
    {
        var slice = new CutSlice();
        var kept = JTurnKept();
        slice.StepItem(16);
        slice.Press(57, 1.256637);
        slice.Release();
        slice.Check(5, kept.Release(17), 100, JTurnMoment().Revision());
        slice.Judge(57, 5, kept, _ => ClearAnswer(57, 17));
        Check(slice.TakeReady(57, 5) is { Cap: 57, Item: 17 }, "first TakeReady consumes offer");
        Check(slice.TakeReady(57, 5) == null, "second TakeReady must return null");

        var hold = new LiveSeatHold();
        var seats = JTurnSeats();
        Equal(hold.Key(seats, "C", true, false, false, true).Act, SeatAct.Consume);
        Equal(hold.Key(seats, "C", true, true, false, true).Act, SeatAct.Consume);
        var committed = hold.Key(seats, "Minus", true, false, false, true);
        Equal((committed.Act, committed.Item, committed.Chord), (SeatAct.Commit, 17, "C+Minus"));
        Equal(hold.Key(seats, "Minus", true, true, false, true).Act, SeatAct.Consume);
        Equal(hold.Key(seats, "Minus", false, false, false, true).Act, SeatAct.Consume);
        Equal(hold.Key(seats, "C", false, false, false, true).Act, SeatAct.Consume);

        string shellSlice = Repo(K2P4Shell + "D02/ShellSlice.cs");
        Check(shellSlice.Contains("Key.Enter", StringComparison.Ordinal) && shellSlice.Contains("if (key.Echo)", StringComparison.Ordinal),
            "ShellSlice lacks repeat-guarded Enter commit");
    }

    // 3. Never a turn at another cap or state than the one on the screen.
    private static void K2JTurnNeverWrongCapOrState()
    {
        // Typed row: C58 = cap 57; without cell uses named cap; bad cell/item refused before sending.
        Equal(JumbleTurnRow.Parse("C58:17", null), (57, 17, (string?)null));
        Equal(JumbleTurnRow.Parse("C58 17", null), (57, 17, (string?)null));
        Equal(JumbleTurnRow.Parse("17", 57), (57, 17, (string?)null));
        Check(JumbleTurnRow.Parse("17", null).Why != null, "missing cap refused");
        Check(JumbleTurnRow.Parse("C0 17", 57).Why != null, "C0 refused");
        Check(JumbleTurnRow.Parse("C601 17", 57).Why != null, "C601 refused");
        Check(JumbleTurnRow.Parse("C58 0", 57).Why != null, "item 0 refused");
        Check(JumbleTurnRow.Parse("C58 60", 57).Why != null, "item 60 refused");

        // Slice offer vanishes on cap change, revision change, lock change (Retire), solve change (Forget), or barred verdict.
        var slice = new CutSlice();
        var kept = JTurnKept();
        slice.StepItem(16);
        slice.Press(57, 1.256637);
        slice.Release();
        slice.Check(5, kept.Release(17), 100, JTurnMoment().Revision());
        slice.Judge(57, 5, kept, _ => ClearAnswer(57, 17));
        Check(slice.TakeReady(58, 5) == null, "wrong cap rejected");

        slice.Press(57, 1.256637);
        slice.Release();
        slice.Check(5, kept.Release(17), 100, JTurnMoment().Revision());
        slice.Judge(57, 5, kept, _ => ClearAnswer(57, 17));
        Check(slice.TakeReady(57, 6) == null, "changed revision rejected");

        slice.Press(57, 1.256637);
        slice.Release();
        slice.Check(5, kept.Release(17), 100, JTurnMoment().Revision());
        slice.Judge(57, 5, kept, _ => ClearAnswer(57, 17));
        slice.Retire();
        Check(slice.Ready == null, "lock change retires offer");

        slice.Press(57, 1.256637);
        slice.Release();
        slice.Check(5, kept.Release(17), 100, JTurnMoment().Revision());
        slice.Judge(57, 5, kept, _ => BarredAnswer(57, 17));
        Check(slice.Ready == null, "barred turn is never offered");

        string crossing = Repo(K2P4Shell + "ShellAdapters.Crossing.cs");
        Check(crossing.Contains("CommitMenuTurn", StringComparison.Ordinal) && crossing.Contains("pinnedRevision != rev", StringComparison.Ordinal),
            "CrossingAdapter must pin revision on commit");
        string turns = Repo("renderer/bridge/host/src/turns.rs");
        Check(turns.Contains("expand_menu_turn", StringComparison.Ordinal), "host turns.rs lacks menu item expansion");
    }

    // 4. Never a turn while a field, the editor, or a question has the keyboard.
    private static void K2JTurnNeverWhileFieldEditorOrQuestionHasKeyboard()
    {
        var hold = new LiveSeatHold();
        var seats = JTurnSeats();
        Equal(hold.Key(seats, "C", true, false, false, false).Act, SeatAct.Pass);
        Check(!hold.Active, "seat must not arm when keyboard is in field/editor/question");
        Equal(hold.Key(seats, "C", true, false, false, true).Act, SeatAct.Consume);
        Equal(hold.Key(seats, "Minus", true, false, false, false).Act, SeatAct.Pass);
        Check(!hold.Active, "seat must cancel when keyboard leaves view");

        string chrome = Repo(K2P4Shell + "ShellChrome.cs");
        Check(chrome.Contains("TakeSeatKey(", StringComparison.Ordinal)
            && chrome.Contains("Routes.Place() == InputPlace.View && Frame.KeyCapture == null && Frame.OpenOverlay == null", StringComparison.Ordinal),
            "ShellChrome lacks keyboard-guarded TakeSeatKey");
        string shellSlice = Repo(K2P4Shell + "D02/ShellSlice.cs");
        Check(shellSlice.Contains("SliceKeys.Of(Model, Now(revision)", StringComparison.Ordinal)
            && chrome.Contains("Routes.Place() is InputPlace.View or InputPlace.Nowhere", StringComparison.Ordinal),
            "ShellSlice lacks focus/overlay CanEnter guard");
    }

    // 5. Never a turn on the base puzzle or with Jumble off.
    private static void K2JTurnNeverOnBasePuzzleOrWithJumbleOff()
    {
        var off = JTurnMoment(SolveCrossing.JumbleOff);
        Equal(JumbleTurnRow.Why("C58 17", off, 57, false), JumbleTurnRow.NeedsJumble);
        Equal(JumbleTurnRow.CanCommit(off, 57, 17, false), JumbleTurnRow.NeedsJumble);
        string turns = Repo("renderer/bridge/host/src/turns.rs");
        Check(turns.Contains("expand_menu_turn", StringComparison.Ordinal) && turns.Contains("menu_word_needs_jumble_on", StringComparison.Ordinal),
            "host turns.rs lacks Jumble-off guard for menu shorthand");
        string chrome = Repo(K2P4Shell + "ShellChrome.cs");
        Check(chrome.Contains("CanUseSeat", StringComparison.Ordinal) && chrome.Contains("ShellLocal.Plan.Jumble", StringComparison.Ordinal),
            "ShellChrome lacks Jumble-on seat gate");
    }

    // 6. Never a seat that stays held after the window lost focus, a workspace changed, or a solve changed.
    private static void K2JTurnNeverStaysHeldAfterFocusWorkspaceOrSolveChange()
    {
        var hold = new LiveSeatHold();
        var seats = JTurnSeats();
        hold.Key(seats, "C", true, false, false, true);
        Check(hold.Active, "seat held");
        hold.Reset();
        Check(!hold.Active, "Reset clears held seat on focus loss");
        Equal(hold.Key(seats, "Minus", true, false, false, true).Act, SeatAct.Pass);

        hold.Key(seats, "C", true, false, false, true);
        hold.Cancel();
        Check(!hold.Active, "Cancel clears held seat on workspace/solve change");
        Equal(hold.Key(seats, "C", false, false, false, true).Act, SeatAct.Consume);

        string chrome = Repo(K2P4Shell + "ShellChrome.cs");
        Check(chrome.Contains("_liveSeats.Reset()", StringComparison.Ordinal), "ShellChrome LetGo does not reset held seat");
        Check(chrome.Contains("_seatWorkspace != Frame.Workspace", StringComparison.Ordinal)
            && chrome.Contains("Feed.Closed += () => _liveSeats.Cancel()", StringComparison.Ordinal)
            && chrome.Contains("if (receipt.Opens) _liveSeats.Cancel()", StringComparison.Ordinal),
            "ShellChrome does not cancel held seat on workspace/solve change");
        Check(chrome.Contains("_liveSeats.Active && Routes.Place() != InputPlace.View", StringComparison.Ordinal), "a release that the editor took leaves the seat held");
        // Keys that wait behind a running turn go first, on both ways that do not pass ExecuteAt.
        int way = chrome.IndexOf("_commitTurn = (cap", StringComparison.Ordinal), flush = chrome.IndexOf("FlushMotion()", way, StringComparison.Ordinal), turn = chrome.IndexOf("CommitMenuTurn(", way, StringComparison.Ordinal);
        Check(way > 0 && flush > way && turn > flush, "a turn by hand overtakes the keys that were pressed before it");
        Equal(chrome.Split("CommitMenuTurn(").Length, 2, "a second way to commit the turn");
        // A rebuilt frame has new views: the line comes back, and Enter takes nothing that no line names.
        Check(chrome.Contains("(_sliceShown, _localWords) = (null, null)", StringComparison.Ordinal) && chrome.Contains("_sliceShown is { Action: not null }", StringComparison.Ordinal), "Enter commits a turn that no line names");
    }

    // 7. Never a seat key that also runs its view row.
    private static void K2JTurnNeverRunsViewRowOnSeatKey()
    {
        var hold = new LiveSeatHold();
        var seats = JTurnSeats();
        Equal(hold.Key(seats, "C", true, false, false, true).Act, SeatAct.Consume);
        Equal(hold.Key(seats, "Minus", true, false, false, true).Item, 17);
        Equal(hold.Key(seats, "Minus", false, false, false, true).Act, SeatAct.Consume);
        // After committing C+Minus, releasing C is Consumed — never PlainRelease (so block.add_current never runs).
        Equal(hold.Key(seats, "C", false, false, false, true).Act, SeatAct.Consume);
        // Without a second key, releasing C returns PlainRelease("C") so plain C keeps its behavior.
        Equal(hold.Key(seats, "C", true, false, false, true).Act, SeatAct.Consume);
        Equal(hold.Key(seats, "C", false, false, false, true), new SeatResult(SeatAct.PlainRelease, PlainKey: "C"));
        Equal(LiveSeatHold.NormalizeKey("KeyC", "C"), "C");
        Equal(LiveSeatHold.NormalizeKey("Minus", "Minus"), "Minus");
        Equal(LiveSeatHold.NormalizeKey("Quote", "Apostrophe"), "Apostrophe");
        Equal(LiveSeatHold.NormalizeKey("Backquote", "QuoteLeft"), "QuoteLeft");

        string chrome = Repo(K2P4Shell + "ShellChrome.cs");
        Check(chrome.Contains("TakeSeatKey(", StringComparison.Ordinal), "ShellChrome does not intercept seat keys before view rows");
    }

    // 8. Never the program choosing or proposing an item (solver names it: no ranking, no "next clear turn").
    private static void K2JTurnNeverProposesOrChoosesItem()
    {
        Check(JumbleTurnRow.Parse(null, 57).Why != null, "empty argument must refuse, never pick an item");
        Check(JumbleTurnRow.Parse("C58", 57).Why != null, "cell without item must refuse, never pick an item");
        var slice = new CutSlice();
        var kept = JTurnKept();
        slice.StepItem(16);
        int before = slice.Item;
        slice.Press(57, 1.256637);
        slice.Release();
        slice.Check(5, kept.Release(17), 100, JTurnMoment().Revision());
        slice.Judge(57, 5, kept, _ => BarredAnswer(57, 17));
        Equal(slice.Item, before, "barred check must never choose another item");

        string model = File.ReadAllText(JTurnModelPath);
        foreach (string forbidden in new[] { "NextClear", "Recommend", "Suggest", "Propose", "Rank" })
            Check(!model.Contains(forbidden, StringComparison.OrdinalIgnoreCase), "SeatKeysLive must not contain " + forbidden);
    }

    // 9. Never a row's answer dropped without a word.
    private static void K2JTurnNeverDropsRowAnswer()
    {
        Check(!string.IsNullOrWhiteSpace(JumbleTurnRow.AnswerNotice(new SentCall(SentState.NotSent, Why: "blocked"), false)), "NotSent with Why");
        Check(!string.IsNullOrWhiteSpace(JumbleTurnRow.AnswerNotice(new SentCall(SentState.NotSent), false)), "NotSent without Why");
        Check(!string.IsNullOrWhiteSpace(JumbleTurnRow.AnswerNotice(new SentCall(SentState.Running, Job: 1), false)), "Running");
        Check(!string.IsNullOrWhiteSpace(JumbleTurnRow.AnswerNotice(new SentCall(SentState.Ended), false)), "Ended without receipt");
        var refused = new CommandReceipt(1, "c1", null, "r1", JumbleTurnRow.Row, Array.Empty<Letter>(), CommandOutcome.Refused,
            "KN5:stale.revision_changed", "revision changed", "open-1", false, HistoryChange.None, null, 0,
            new HistoryPlace(0, 0, 0, 0, null, null), new HistoryPlace(0, 0, 0, 0, null, null), null, null, PictureState.Current, 1, false);
        Check(!string.IsNullOrWhiteSpace(JumbleTurnRow.AnswerNotice(new SentCall(SentState.Ended) { Receipt = refused }, false)), "Refused when feed quiet");
        var committed = refused with { Outcome = CommandOutcome.Committed, Code = null, Message = null };
        Equal(JumbleTurnRow.AnswerNotice(new SentCall(SentState.Ended) { Receipt = committed }, true), null);

        string crossing = Repo(K2P4Shell + "ShellAdapters.Crossing.cs");
        Check(crossing.Contains("AnswerNotice", StringComparison.Ordinal), "CrossingAdapter does not check AnswerNotice");
    }
}
