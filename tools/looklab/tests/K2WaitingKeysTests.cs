using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// The keys that wait (MotionQueue) and what they are for: each press does its one thing once and in its order, or the window says why
// not, and none reaches a solve, a piece or a preview that it was not meant for.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2WaitingKeysTests() => new (string, Action)[]
    {
        ("K2WaitingALostFocusNamesTheKeyItDrops", K2WaitingALostFocusNamesTheKeyItDrops),
        ("K2WaitingAnotherSolveGetsNoKeyOfTheEarlierOne", K2WaitingAnotherSolveGetsNoKeyOfTheEarlierOne),
        ("K2WaitingAPressThatTheHostCannotPlaceSaysSo", K2WaitingAPressThatTheHostCannotPlaceSaysSo),
        ("K2WaitingOneEscTakesOneWord", K2WaitingOneEscTakesOneWord),
        ("K2WaitingStagedLettersOutliveAnotherWordsCommit", K2WaitingStagedLettersOutliveAnotherWordsCommit),
        ("K2WaitingLettersAtAnotherStateAreNoRepair", K2WaitingLettersAtAnotherStateAreNoRepair),
        ("K2WaitingTwoSeatKeysSayWhy", K2WaitingTwoSeatKeysSayWhy),
        ("K2WaitingASeatKeyKeepsTheSolversOwnTurn", K2WaitingASeatKeyKeepsTheSolversOwnTurn),
        ("K2WaitingASeatsTurnCutsNoTurn", K2WaitingASeatsTurnCutsNoTurn),
        ("K2WaitingANameWaitsForTheClicksPiece", K2WaitingANameWaitsForTheClicksPiece),
        ("K2WaitingARowOfAPanelGoesAfterTheKeys", K2WaitingARowOfAPanelGoesAfterTheKeys),
        ("K2WaitingEnterPressesTheFocusedButton", K2WaitingEnterPressesTheFocusedButton),
        ("K2WaitingAClearTurnIsNotCalledUnchecked", K2WaitingAClearTurnIsNotCalledUnchecked),
        ("K2WaitingTheSecondKeyOfAGroupIsTheSessions", K2WaitingTheSecondKeyOfAGroupIsTheSessions),
        ("K2WaitingKeysThatOverlapTurnOnceEach", K2WaitingKeysThatOverlapTurnOnceEach),
    };

    private static OwnPress WaitingSeat(string name, int item) =>
        new(name, new Binding(name, Keymap.Global, JumbleTurnRow.Row, null, null), new Sight(10, 20, 0)) { Turn = new MenuTurn(SilentCap, item, null, UserEvent.Key(name)) };
    private static OwnPress WaitingName(bool clicking = true) =>
        new("E", new Binding("E", Keymap.Global, "target.current.set", null, null), new Sight(10, 20, 0) { Clicking = clicking }) { Picks = true };
    private static MotionQueue WaitingBehindATurn() { var queue = new MotionQueue(); queue.StartSweep(.22, .11); return queue; }

    private static void K2WaitingALostFocusNamesTheKeyItDrops()
    {
        MotionQueue queue = WaitingBehindATurn(); MotionKey[] done = K2P4Tap("KeyJ", 1);
        foreach (MotionKey key in done) queue.TryQueue(key, .11);
        queue.TryQueue(new MotionKey("KeyK", "Shift+KeyK", true, false, 3, AtPuzzle), .11); queue.TryQueue(new MotionKey("KeyK", "Shift+KeyK", true, true, 4, AtPuzzle), .11);
        IReadOnlyList<MotionKey> dropped = queue.DropUnfinished(); Sequence(dropped.Select(key => key.Qpc), new long[] { 3 }, "the held press is given back once, without its repeats");
        Equal(MotionQueue.Unsent(dropped, MotionQueue.Unfinished), "Shift+K: " + MotionQueue.Unfinished);
        var sent = new List<MotionKey>(); queue.Flush(sent.Add); Sequence(sent, done, "the finished press is sent, and nothing else");
        Equal(MotionQueue.Unsent(queue.DropUnfinished(), MotionQueue.Unfinished), null, "words without a dropped press");
        K2P4InOrder(K2P4Body(Repo(K2P4Shell + "Shell.cs"), "public override void _Notification(int what)\n    {"), "the lost focus",
            "var dropped = D02.ShellMotion.Keys.DropUnfinished();", "FlushMotion();", "GivenBack(dropped, Magic600.Chrome.MotionQueue.Unfinished);", "LetGo();");
    }

    private static void K2WaitingAnotherSolveGetsNoKeyOfTheEarlierOne()
    {
        MotionQueue queue = WaitingBehindATurn(); queue.EndSweep(); queue.Waiting = true;
        foreach (MotionKey key in K2P4Tap("KeyJ", 1)) queue.TryQueue(key, .11);
        queue.TryQueue(new MotionKey("KeyL", "KeyL", true, false, 3, AtPuzzle), .11);
        Equal(MotionQueue.Unsent(queue.Forget(), SessionRows.OtherSession), "J, L: " + SessionRows.OtherSession);
        Equal((queue.Count, queue.Waiting), (0, false)); queue.Drain(_ => Check(false, "a key of the earlier solve is sent to this one"));
        // The key is still down: its repeats and its release are nobody's in the solve that is open now.
        Equal(queue.TryQueue(new MotionKey("KeyL", "KeyL", false, false, 4), .11), false); Equal(queue.Count, 0, "the release waits for a press that is gone");
        K2P4InOrder(K2P4Body(Repo(K2P4Shell + "Shell.Results.cs"), "private void Switched(ulong revision)\n    {"), "the change of the solve", "_posted.Clear();", "var unsent = D02.ShellMotion.Forget();", "GivenBack(unsent, SessionRows.OtherSession);");
        // A turn of the menu that has its turn after a key which opened another solve.
        var host = new K2P4Host(); Equal(host.Presses.Old(new RowPress(JumbleTurnRow.Row, null, host.Screen with { Opening = 9 })), SessionRows.OtherSession, "a seat's turn in another solve");
        K2P4InOrder(Repo(K2P4Shell + "ShellChrome.cs"), "a turn by hand", "RunTurn = own =>", "?.SettleKeys();", "presses.Old(presses.Take(JumbleTurnRow.Row, null, own.Seen))", "CommitMenuTurn(turn.Cap, turn.Item, turn.Revision, turn.Asked, own.Still)");
    }

    private static void K2WaitingAPressThatTheHostCannotPlaceSaysSo()
    {
        string shell = Repo(K2P4Shell + "Shell.cs"), presses = Repo(K2P4Shell + "Shell.Presses.cs");
        K2P4InOrder(K2P4Body(presses, "private void NoFacts(HostLibrary library, bool echo)\n    {"), "a press that is not sent", "library.LastError(_host)", "if (!echo)", "Frame.Say(ServiceAnswers.Plain(why), true);");
        foreach (var (where, body) in new[] { ("a turning key", K2P4Body(shell, "private void Turn(InputEventKey key, long qpc, Magic600.Chrome.PressFacts? saw = null, bool second = false)\n    {")),
            ("a click that turns", K2P4Body(shell, "private bool GripClick(InputEventMouseButton up, (uint X, uint Y) at)\n    {")), ("a key of the preview", K2P4Body(presses, "internal void OwnKey(InputEventKey key, string name, Binding binding)\n    {")) })
            K2P4InOrder(body, where, "library.KeyFacts(_host, out", "!= HostLibrary.Ok)", "NoFacts(library, ");
        Equal((shell + presses).Split("KeyFacts(").Length, 5, "a press that asks the host for its facts and is not looked at here (the fourth is Seen, which refuses nothing)");
    }

    private static void K2WaitingOneEscTakesOneWord()
    {
        var run = new K2P4Preview(70); int letters = run.Stage.Word.Letters.Count;
        run.Follow(K2P4Real("program", "state")); run.Preview.Take(HostWord.Read(K2P4Real("program", "result"), K2P4Number("program"))!);
        Equal(run.Preview.Cancel(), null, "the first Esc"); Equal((run.Preview.Foreign, run.Stage.Word.Letters.Count), ((HostWord?)null, letters));
        // The letters' own preview is there, and no frame has shown it: this Esc was for the program's word.
        foreach (string unseen in new[] { K2P4State(70), K2P4State(70, true, 40) })
        {
            run.Host = unseen; Equal(run.Preview.Cancel(), PreviewModel.JustChanged, "the second Esc of a double press"); Equal(run.Stage.Word.Letters.Count, letters, "letters that nobody saw again are dropped");
        }
        run.Host = K2P4State(70, true); Equal(run.Preview.Cancel(), null, "an Esc at the letters on the screen"); Equal((run.Model.Pending, run.Stage.Word.Letters.Count), ((Preview?)null, 0));
        // An Esc at letters that were never behind another word needs no frame.
        run = new K2P4Preview(70) { Host = K2P4State(70) }; Equal(run.Preview.Cancel(), null); Equal(run.Stage.Word.Letters.Count, 0, "an ordinary Esc");
        Check(Repo(K2P4PreviewSource).Contains("case CancelRow: if (preview.Cancel() is { } unseen) Refuse(CancelRow, unseen); break;", StringComparison.Ordinal), "the window does not say why");
    }

    private static void K2WaitingStagedLettersOutliveAnotherWordsCommit()
    {
        K2P4Preview run = WaitingBehindAProgram(); int letters = run.Stage.Word.Letters.Count; run.Model.MarkDone(); run.Layer = "2"; run.Preview.Close();
        Equal((run.Preview.Foreign, run.Model.Pending?.Source, run.Stage.Word.Letters.Count, run.Model.Done), ((HostWord?)null, RepairPreview.Staged, letters, false), "the program's commit took the staged letters along");
        // An Esc that was meant for the program's word comes before a frame has shown them.
        run.Host = K2P4State(70); Equal(run.Preview.Cancel(), PreviewModel.JustChanged, "an Esc in the first instant"); Equal(run.Stage.Word.Letters.Count, letters, "letters that nobody saw again are dropped"); run.Host = K2P4State(70, true);
        // The letters' own commit ends them.
        run.Model.MarkDone(); run.Preview.Close(); Equal((run.Model.Pending, run.Stage.Word.Letters.Count), ((Preview?)null, 0), "a committed repair is staged again");
        Check(K2P4Method("internal void Follow()").Contains("preview.Close();", StringComparison.Ordinal), "the end of a commit");
    }

    // A program's preview stands over the staged letters.
    private static K2P4Preview WaitingBehindAProgram(K2P4Preview? staged = null)
    {
        K2P4Preview run = staged ?? new K2P4Preview(70) { Layer = "1" }; if (staged == null) run.StageAgain();
        run.Follow(K2P4Real("program", "state")); run.Preview.Take(HostWord.Read(K2P4Real("program", "result"), K2P4Number("program"))!); return run;
    }

    // The list found the repair for one state. Letters that come back at another one are a word, whole as before.
    private static void K2WaitingLettersAtAnotherStateAreNoRepair()
    {
        static (string?, string?, bool?) Named(K2P4Preview run) => (run.Model.Pending?.Source, run.Preview.PartRefusal(1), run.Model.Pending?.WholeOnly);
        var repair = ((string?)"Repair list", (string?)RepairPreview.WholeRepair, (bool?)true); var word = ((string?)"Staged word", (string?)"a staged word commits only as a whole", (bool?)true);
        K2P4Preview run = WaitingBehindAProgram(); Equal(run.Preview.Cancel(), null); Equal(Named(run), repair, "a cancel at the state of the list");
        WaitingBehindAProgram(run); run.Layer = "2"; Equal(run.Preview.Cancel(), null); Equal(Named(run), word, "a cancel after a turn");
        WaitingBehindAProgram(run); run.Layer = "1"; Equal(run.Preview.Cancel(), null); Equal(Named(run), repair, "back at the state of the list");
        WaitingBehindAProgram(run); run.Model.MarkDone(); run.Layer = "3"; run.Preview.Close(); Equal(Named(run), word, "after another word's commit");
        run.StageAgain(); Equal(Named(run), repair, "a row that the solver picks at this state");
        // The strip offers no first letters of either, and its commit names the word for what it is.
        string strip = Read("app/Chrome/Ui/SessionPanels.cs"); K2P4InOrder(strip, "the strip", "p.Source == RepairPreview.Repairs ? \"repair\" : \"word\"", "else if (p.WholeOnly && p.Source != RepairPreview.Staged)", "part = ChromeWidgets.Tool(");
    }

    private static void K2WaitingTwoSeatKeysSayWhy()
    {
        SeatKeys seats = JTurnSeats(); var hold = new LiveSeatHold();
        SeatResult Down(string key) => hold.Key(seats, key, true, false, false, true); SeatResult Up(string key) => hold.Key(seats, key, false, false, false, true);
        Down("C"); SeatResult both = Down("X"); Equal((both.Act, both.Words), (SeatAct.Refuse, "C and X are both seat keys: hold only one.")); Equal((Up("C").Act, Up("X").Act), (SeatAct.Consume, SeatAct.Consume), "a plain row after the words");
        Down("C"); SeatResult none = Down("J"); Check(none.Act == SeatAct.Refuse && none.Words!.StartsWith("C+J is no turn", StringComparison.Ordinal), "C and J: " + none.Words); Equal(Up("C").Act, SeatAct.Consume);
    }

    private static void K2WaitingASeatKeyKeepsTheSolversOwnTurn()
    {
        SeatKeys seats = JTurnSeats(); string seat = seats.Held[0].Key, second = seats.Held[0].Twists.First(t => t.With != null).With!;
        var hold = new LiveSeatHold(); SeatResult Key(string key, bool pressed, bool turns, bool echo = false) => hold.Key(seats, key, pressed, echo, false, true, turns: turns);
        // Let go alone it is the solver's turn, once.
        Equal(Key(seat, true, true).Act, SeatAct.Consume); Equal(Key(seat, true, true, true).Act, SeatAct.Consume); Equal(Key(seat, false, true).Act, SeatAct.PlainTurn, "the bound turn is swallowed"); Equal(Key(seat, false, true).Act, SeatAct.Pass);
        // With a second key it is the seat, and that key makes the seat's turn although it has one of its own.
        Key(seat, true, true); Equal(Key(second, true, true).Act, SeatAct.Commit); Equal(Key(second, false, true).Act, SeatAct.Consume); Equal(Key(seat, false, true).Act, SeatAct.Consume, "the seat's key turns twice");
        // Without a seat the second key is the solver's turn and nothing else.
        Equal(Key(second, true, true).Act, SeatAct.Pass, "a bound turn on a second key"); Equal(Key(second, false, true).Act, SeatAct.Pass);
        Key(seat, true, false); Equal(Key(seat, false, false).Act, SeatAct.PlainRelease, "a seat key without a turn");
        string take = Repo(K2P4Shell + "ShellChrome.cs").Split("private bool TakeSeatKey(InputEventKey key)")[1].Split("\n    }\n")[0];
        K2P4InOrder(take, "a seat's key", "ShellTurn.ItemOf(place) != null);", "case SeatAct.PlainTurn:", "?.Tap(key);");
        // The private record finds a posted key by the time of its press, so the turn has that time and not the one of the release.
        K2P4InOrder(K2P4Body(Repo(K2P4Shell + "Shell.Evidence.cs"), "private void Received(InputEvent input)\n    {"), "the time of a release", "_downs![code] = _received = EventLog.Now();", "_downs.Remove(code, out _received);");
        K2P4InOrder(K2P4Body(Repo(K2P4Shell + "Shell.Presses.cs"), "internal void Tap(InputEventKey key)\n    {"), "the seat key's own turn", "_evidence == null ? EventLog.Now() : _received;", "}, qpc);");
    }

    private static void K2WaitingASeatsTurnCutsNoTurn()
    {
        MotionQueue queue = WaitingBehindATurn(); MotionKey[] before = K2P4Tap("KeyJ", 1), seat = K2P4OwnTap("KeyV", WaitingSeat("C+V", 7), 3), after = K2P4Tap("KeyK", 5);
        foreach (MotionKey key in before.Concat(seat).Concat(after)) Check(queue.TryQueue(key, .11), "a press goes past the turn that runs: " + key.Chord);
        Equal(queue.Active?.RowId, MotionUses.QueuedSweep, "the running turn is cut and not only sped up");
        queue.Drain(_ => Check(false, "sent under the running turn"));
        // Each has its turn once the one before it is drawn.
        var sent = new List<MotionKey>(); queue.EndSweep(); queue.Drain(key => { sent.Add(key); Check(queue.Sending, "a press that has its turn"); if (key.Pressed) queue.StartSweep(.22, .11); });
        Sequence(sent, before.Take(1)); queue.EndSweep(); queue.Drain(key => { sent.Add(key); if (key.Pressed) queue.StartSweep(.22, .11); }); Sequence(sent, before.Concat(seat.Take(1)), "the seat's turn overtakes, or comes twice");
        queue.EndSweep(); queue.Drain(sent.Add); Sequence(sent, before.Concat(seat).Concat(after)); Check(!queue.Sending, "the end of the sending");
        // With nothing in front of it, it is made at once.
        Equal(new MotionQueue().TryQueue(seat[0], .11), false);
        string chrome = Repo(K2P4Shell + "ShellChrome.cs"); int way = chrome.IndexOf("ShellSlice.Commit = (code, turn) =>", StringComparison.Ordinal); Check(way > 0, "the way of a turn by hand");
        string body = chrome[way..chrome.IndexOf("};", way, StringComparison.Ordinal)]; Check(!body.Contains("FlushMotion", StringComparison.Ordinal) && body.Contains("window?.TurnOfMenu(code, turn);", StringComparison.Ordinal), "a turn by hand ends the turn that runs");
        K2P4InOrder(K2P4Body(Repo(K2P4Shell + "Shell.Presses.cs"), "internal void TurnOfMenu(string? code, MenuTurn turn)\n    {"), "a turn by hand", "Turn = turn", "D02.ShellMotion.TryQueue(press, SendTurn)", "SendTurn(press, false);");
    }

    private static void K2WaitingANameWaitsForTheClicksPiece()
    {
        // E stands behind the click, and a turn after it behind E.
        var queue = new MotionQueue { Clicking = true }; var name = new MotionKey("E", "E", true, false, 1) { Own = WaitingName() }; MotionKey[] turn = K2P4Tap("KeyJ", 2);
        Check(queue.TryQueue(name, .11), "E goes before the click's answer"); foreach (MotionKey key in turn) Check(queue.TryQueue(key, .11), "a turn overtakes E");
        var sent = new List<MotionKey>(); queue.Drain(sent.Add); Equal(sent.Count, 0, "sent before the click's answer"); queue.Clicking = false; queue.Drain(sent.Add); Sequence(sent, turn.Prepend(name), "E and what came after it");
        // It is for the piece of that click or for none.
        var host = new K2P4Host(); RowPress press = new("target.current.set", null, host.Screen with { Clicking = true, Clicks = 2 });
        foreach (var (now, why, what) in new (Sight, string?, string)[] { (host.Session with { Clicking = true, Clicks = 2 }, Presses.ClickMoved, "the click has no answer yet"), (host.Session with { Clicks = 3 }, Presses.ClickMoved, "the click picked nothing, or another one was made"), (host.Session with { Clicks = 2 }, null, "the click picked") })
        { host.Session = now; Equal(host.Presses.Old(press), why, what); }
        host.Session = host.Session with { Clicks = 9 }; Equal(host.Presses.Old(press with { Seen = host.Screen }), null, "a name with no click before it");
        Equal((Presses.Picks("target.current.set", null), Presses.Picks("target.current.set", "piece:3"), Presses.Picks("grip.select", null)), (true, false, true));
        K2P4InOrder(Repo(K2P4Shell + "ShellChrome.cs"), "a key's row", "void RunKey(", "Presses.Picks(command, argument)", "window.BehindClick(", "ExecuteAt(command, argument, null, asked);");
        Check(Repo(K2P4Shell + "D02/ShellMotion.cs").Contains("Keys.Clicking = ShellPick.Picking;", StringComparison.Ordinal), "the queue does not know of the click");
        K2P4InOrder(Repo(K2P4Shell + "D02/ShellPick.cs"), "a click", "public static bool Picking =>", "=> Ask((x, y, null, view));", "Count++;", "_click = click;", "public static void DropClicks()", "if (Picking) Count++;", "_stale++;", "Count++;", "_dropped++;", "Count++;");
    }

    private static void K2WaitingARowOfAPanelGoesAfterTheKeys()
    {
        string results = Repo(K2P4Shell + "Shell.Results.cs"), presses = Repo(K2P4Shell + "Shell.Presses.cs");
        K2P4InOrder(K2P4Body(results, "string? ISessionHost.Prepare()\n    {"), "a row of the solver's", "WaitingFirst();", "return SettlePosted();");
        Check(presses.Contains("internal void WaitingFirst() => D02.ShellMotion.Keys.First(() => FlushMotion());", StringComparison.Ordinal), "the keys that wait before a row");
        // A row that a waiting press runs meets the state of its turn: what stands behind it is not sent from inside.
        MotionQueue queue = WaitingBehindATurn(); var order = new List<long>(); foreach (MotionKey key in K2P4Tap("KeyJ", 1).Concat(K2P4Tap("KeyK", 3))) queue.TryQueue(key, .11);
        const long row = 99; void Prepare() => queue.First(() => queue.Flush(Sent)); void Sent(MotionKey key) { if (key.Qpc == 3) Prepare(); order.Add(key.Qpc); }
        Prepare(); order.Add(row); Sequence(order, new long[] { 1, 2, 3, 4, row }, "the order of the presses"); Equal((queue.Count, queue.Sending), (0, false));
    }

    private static void K2WaitingEnterPressesTheFocusedButton()
    {
        // Local has no clear turn and a button has the focus: the slice leaves Enter alone, and the window must not take it either.
        var window = new SilentWindow(); window.Now = window.Now with { Button = true }; Equal(SliceKeys.Of(window.Slice, window.Now, "Enter", true, false, false, false).Act, SliceAct.Pass);
        K2P4InOrder(K2P4Body(Repo(K2P4Shell + "Shell.cs"), "public override void _Input(InputEvent @event)\n    {"), "Enter at a button", "GetViewport().GuiGetFocusOwner() is BaseButton;", "if (Sliced(turn)) GetViewport().SetInputAsHandled(); else if (!button || !turn.Pressed) Turn(turn, qpc);",
            "if (!button && _session && KeyChord.Code(turn.PhysicalKeycode) is not null && _editor?.TextFocused != true)", "GetViewport().SetInputAsHandled();");
    }

    private static void K2WaitingAClearTurnIsNotCalledUnchecked()
    {
        var slice = new CutSlice(); var kept = new KeptChecks(new ReleaseRecord(), SilentCap, (int)SilentAt); slice.StepItem(17 - slice.Item); slice.Press(SilentCap, SilentAngle); slice.Release();
        slice.Check(SilentAt, kept.Release(17), 100, ""); LetGo? asked = slice.Checking; Check(slice.Judge(SilentCap, SilentAt, kept, _ => ClearAnswer(SilentCap, 17)), "no verdict");
        Equal(slice.Ready, null, "Enter has no state to hold the turn against"); Equal(slice.Told(SilentCap, SilentAt), CutSlice.NoState(SilentCap, 17)); Equal(SliceKeys.Ended(slice, asked, SilentCap, SilentAt), null, "a turn that was checked is called unchecked");
        Check(Repo(K2P4Shell + "D02/ShellSlice.cs").Contains("LayerRevision is { } read ? read() ?? \"\" : null;", StringComparison.Ordinal), "the slice is not told that the session named no state");
    }

    private static void K2WaitingTheSecondKeyOfAGroupIsTheSessions()
    {
        // The words and the first key are those of the session's own router.
        string router = Repo("rust/c600-command/src/keys/keymap.rs"); foreach (string key in new[] { "KeyF", "KeyI" }) Check(router.Contains($"&[\"{KeyGroup.First}\", \"{key}\"]", StringComparison.Ordinal), "the session's group has another key than " + key);
        var group = new KeyGroup(); Equal(group.Takes("KeyI", true, false), false, "I alone is the window's");
        group.Went(KeyGroup.First); Check(group.Open, "Ctrl+G waits"); Equal(group.Takes(null, true, false), false, "a modifier is no second key"); Check(group.Takes("KeyI", true, false), "I after Ctrl+G is the window's");
        Equal((group.Open, group.Takes("KeyI", true, true), group.Takes("KeyJ", true, true), group.Takes("KeyI", false, false), group.Takes("KeyI", false, false)), (false, true, false, true, false), "its repeats and its release go with it, once");
        // Any other key ends the group in the session, which the window says; F, I and Esc need no words.
        Equal(KeyGroup.Ended("KeyJ"), "Ctrl+G was waiting for F or I, so J only ended that: press J again"); Equal((KeyGroup.Ended("KeyF"), KeyGroup.Ended("KeyI"), KeyGroup.Ended("Escape")), ((string?)null, (string?)null, (string?)null));
        // The session never had a refused key, so the group stands as it did.
        var second = new MotionKey("KeyI", "KeyI", true, false, 1) { Second = true }; group.Kept(true); Check(group.Open, "a refused second key ends the group"); group.Kept(false); Check(!group.Open, "a refused Ctrl+G opens it");
        group.Went(KeyGroup.First); group.Went("KeyJ"); Check(!group.Open, "another key of the session ends it"); group.Went(KeyGroup.First); group.Forget(); Check(!group.Open, "the lost focus");
        // Behind a running turn the two keys keep their places among the turns.
        MotionQueue queue = WaitingBehindATurn(); MotionKey[] keys = K2P4Tap("KeyJ", 1).Append(new MotionKey("KeyG", KeyGroup.First, true, false, 3)).Append(new MotionKey("KeyG", "KeyG", false, false, 4)).Append(second with { Qpc = 5 }).ToArray();
        foreach (MotionKey key in keys) Check(queue.TryQueue(key, .11), "the group overtakes a turn: " + key.Chord);
        K2P4InOrder(K2P4Body(Repo(K2P4Shell + "Shell.cs"), "public override void _Input(InputEvent @event)\n    {"), "the second key", "SecondKey(previewKey) || _chrome?.NobodyTakes(previewKey)", "_chrome?.TakePreviewKey(previewKey)", "chrome.Takes(turn)");
    }

    private static void K2WaitingKeysThatOverlapTurnOnceEach()
    {
        // J down, K down, J up, K up: rolled over, with and without a turn that runs.
        MotionKey[] roll = { new("KeyJ", "KeyJ", true, false, 1, AtPuzzle), new("KeyK", "KeyK", true, false, 2, AtPuzzle), new("KeyJ", "KeyJ", false, false, 3), new("KeyK", "KeyK", false, false, 4) };
        foreach (bool runs in new[] { false, true })
        {
            var queue = runs ? WaitingBehindATurn() : new MotionQueue(); var sent = new List<MotionKey>(); void Send(MotionKey key) { sent.Add(key); if (key.Pressed) queue.Waiting = true; }
            foreach (MotionKey key in roll) if (!queue.TryQueue(key, .11)) Send(key);
            for (int i = 0; i < 4; i++) { queue.EndSweep(); queue.Waiting = false; queue.Drain(Send); }
            Sequence(sent, roll, "two keys that overlap");
        }
        // A seat's second keys that overlap: each makes its turn once.
        SeatKeys seats = JTurnSeats(); string[] two = seats.Held[0].Twists.Where(t => t.With != null).Select(t => t.With!).Take(2).ToArray(); var hold = new LiveSeatHold(); SeatAct Key(string key, bool pressed) => hold.Key(seats, key, pressed, false, false, true).Act;
        Key(seats.Held[0].Key, true); Sequence(new[] { Key(two[0], true), Key(two[1], true), Key(two[0], false), Key(two[1], false), Key(seats.Held[0].Key, false) }, new[] { SeatAct.Commit, SeatAct.Commit, SeatAct.Consume, SeatAct.Consume, SeatAct.Consume });
        // Ctrl still down from an undo makes another chord of it, which says so. Shift is a part of a turn.
        Equal(KeyGroup.Rolled("Ctrl+KeyJ"), ("KeyJ", "Press J without Ctrl")); Equal(KeyGroup.Rolled("Ctrl+Shift+KeyJ"), ("Shift+KeyJ", "Press Shift+J without Ctrl")); Equal(KeyGroup.Rolled("Shift+KeyJ"), null); Equal(KeyGroup.Rolled("KeyJ"), null);
        K2P4InOrder(K2P4Body(Repo(K2P4Shell + "Shell.Presses.cs"), "private void SayOfNothing(uint press, MotionKey key)\n    {"), "a key that did nothing", "KeyGroup.Ended(key.Chord)", "KeyGroup.Rolled(key.Chord)", "D02.ShellTurn.ItemOf(bare) != null");
    }
}
