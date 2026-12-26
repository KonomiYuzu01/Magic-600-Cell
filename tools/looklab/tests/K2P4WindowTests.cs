using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

// K2 wiring package P4, one route for a press and the preview (P4-02, P4-03, P4-05): what a press does is said in one place,
// for what the solver saw; a pick turns nothing; the commit of a preview takes its place among the keys; and the preview on
// the screen is the host's. The rules are run here; that the shell uses them is read from its source, as in K2P4ViewTests.
// Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P4WindowTests() => new (string, Action)[]
    {
        ("K2P4APressIsForWhatTheSolverSaw", K2P4APressIsForWhatTheSolverSaw),
        ("K2P4EveryRouteAsksOnePlace", K2P4EveryRouteAsksOnePlace),
        ("K2P4AnOpenMenuKeepsWhatItShowed", K2P4AnOpenMenuKeepsWhatItShowed),
        ("K2P4TheCommitKeyWaitsForItsTurn", K2P4TheCommitKeyWaitsForItsTurn),
        ("K2P4TheCommitGoesThroughTheGate", K2P4TheCommitGoesThroughTheGate),
        ("K2P4AnOldClickSaysSo", K2P4AnOldClickSaysSo),
        ("K2P4APickTurnsNothing", K2P4APickTurnsNothing),
        ("K2P4ARepairIsAskedForFirst", K2P4ARepairIsAskedForFirst),
    };

    private const string K2P4Shell = "renderer/shell/project/";

    // The three places that a press is judged by, as a host stands in for them.
    private sealed class K2P4Host
    {
        public Sight Screen = new(10, 20, 7), Session = new(10, 20, 7);
        public string? Reason;
        public int Asked;
        public Presses Presses => new((_, _) => Reason, () => Screen, () => { Asked++; return Session; }, () => Session.Opening);
    }

    private static void K2P4APressIsForWhatTheSolverSaw()
    {
        var host = new K2P4Host(); Presses presses = host.Presses;
        string[] commits = { "operation.execute", "operation.preview.commit", "jumble.word.commit" };
        foreach (string row in commits)
        {
            host.Session = host.Screen; RowPress press = presses.Take(row, null);
            Equal(presses.Refusal(press), null, row + " at what the solver saw");
            host.Session = host.Screen with { Revision = 21 }; Equal(presses.Refusal(press), Presses.Moved, row + " after another turn");
            Equal(presses.Refusal(press), Presses.Moved, row + ": asked twice, the old press runs");
            host.Session = host.Screen with { Preview = 8 }; Equal(presses.Refusal(press), Presses.Replaced, row + " of another preview");
            host.Session = host.Screen with { Preview = 0 }; Equal(presses.Refusal(press), Presses.Gone, row + " of a preview that is gone");
            host.Session = host.Screen with { Opening = 11 }; Equal(presses.Refusal(press), SessionRows.OtherSession, row + " in another solve");
        }
        // The rows that take the picked cap are about the picture; with an argument they name the cap themselves.
        foreach (string row in new[] { "target.current.set", "grip.select" })
        {
            host.Session = host.Screen with { Revision = 21 };
            Equal(presses.Refusal(presses.Take(row, null)), Presses.Moved, row); Equal(presses.Refusal(presses.Take(row, "5")), null, row + " with its cap");
        }
        // A turn, an undo and every other row are about the state that they meet, in the order of the presses.
        host.Asked = 0;
        foreach (string row in new[] { "session.undo", "session.redo", "operation.phase.append_twist", "view.reset", "command.find", "operation.preview" })
            Equal(presses.Refusal(presses.Take(row, null)), null, row + " after another turn");
        Equal(host.Asked, 0, "a row that is about no picture ends the keys on their way");
        host.Session = host.Screen with { Opening = 11 }; Equal(presses.Refusal(presses.Take("session.undo", null)), SessionRows.OtherSession, "an undo in another solve");
        // A cancel takes away the preview that the solver saw and no other; one that is gone already is no fault.
        RowPress cancel = presses.Take("operation.preview.cancel", null);
        host.Session = host.Screen with { Preview = 8, Revision = 21 }; Equal(presses.Refusal(cancel), Presses.Replaced, "a cancel of another preview");
        host.Session = host.Screen with { Preview = 0 }; Equal(presses.Refusal(cancel), null, "a cancel of nothing");
        // With no preview on the screen the row's own reason says so.
        host.Screen = host.Screen with { Preview = 0 }; host.Session = host.Screen; host.Reason = "there is no preview";
        Equal(presses.Refusal(presses.Take("operation.execute", null)), "there is no preview"); Equal(presses.Why("operation.execute", null), "there is no preview", "the control shows another reason");
        // What the solver saw goes with the press: a menu that was open, or a key that waited.
        host.Reason = null; host.Screen = host.Session = new Sight(10, 22, 0);
        Equal(presses.Refusal(presses.Take("target.current.set", null, new Sight(10, 21, 0))), Presses.Moved, "an entry of a menu that was opened before the turn");
        foreach (string words in new[] { Presses.Moved, Presses.Replaced, Presses.Gone, Presses.ClickMoved, Presses.TurnMoved, Presses.GripMoved }) Equal(RowWords.Plain(words), words, "the window's words");
    }

    private static void K2P4EveryRouteAsksOnePlace()
    {
        string chrome = Repo(K2P4Shell + "ShellChrome.cs"), shell = Repo(K2P4Shell + "Shell.cs"), seen = Repo(K2P4Shell + "Shell.Presses.cs");
        Check(chrome.Contains("var presses = new Presses(gated, ", StringComparison.Ordinal), "the presses do not ask the one reason");
        string run = chrome.Split("void ExecuteAt(string command, string? argument, Vector2? pointer, UserEvent? asked = null)")[1].Split("// The console's echo of a call")[0];
        K2P4InOrder(run, "a row", "RowPress press = presses.Take(command, argument, asked?.Saw);", "FlushMotion();", "turns?.FollowSolve() == true", "if (presses.Old(press) is { } old)", "if (gated(command, argument) is { } why)", "switch (command)", "SendRow(command, argument, asked)", "preview.Execute(command, argument, asked);");
        Check(run.Contains("asked is not { Queued: true } && (registry.Commands[command].Kind == \"commit\"", StringComparison.Ordinal), "a key that had its turn sends the keys behind it first");
        Check(chrome.Contains("gate.Run(command, argument, asked, gated)", StringComparison.Ordinal), "a row of the session is not judged at the state that it meets");
        // What is seen is the drawn revision and the preview of a presented frame; what stands is read after the keys ended.
        K2P4InOrder(seen, "what the solver sees", "internal Sight Seen()", "_openRevision, _adoptedRevision", "library.KeyFacts(_host, out var facts)", "facts.OnScreen");
        K2P4InOrder(seen, "what the session holds", "internal Sight Stands()", "SettleKeys();", "_openRevision", "library.PreviewReport(_host)", "\"head_revision\"", "library.PreviewState(_host)", "HostPreview.Read(");
        Check(shell.Contains("_chrome?.TakePreviewKey(previewKey) == true", StringComparison.Ordinal), "the preview's keys go another way");
    }

    // The palette, the context menu and the radial menu stay open while a key on its way ends: an entry is asked for again,
    // and for what the solver saw when it opened.
    private static void K2P4AnOpenMenuKeepsWhatItShowed()
    {
        CommandRegistry registry = LabRegistry(); string? reason = "a key is on its way";
        var model = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (command, _) => command == "session.undo" ? reason : null);
        PaletteRow row = model.Find("undo").First(r => r.Command == "session.undo"); Equal(row.Unavailable, reason);
        reason = null; Equal(model.Why(row), null, "the palette keeps an old reason"); reason = SessionRows.NothingToUndo; Equal(model.Why(row), reason);
        string palette = Read("app/Chrome/Ui/CommandPalette.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs");
        Check(palette.Contains("if (Model.Why(row) is { } why)", StringComparison.Ordinal) && !palette.Contains("if (row.Unavailable != null) { Describe();", StringComparison.Ordinal), "Enter goes by the reason that the list was made with");
        K2P4InOrder(palette, "an overlay", "public event Action? Opening;", "public virtual void Open()", "if (opening) Safe.Raise(Opening);");
        Check(chrome.Contains("Sight menuSaw = default;", StringComparison.Ordinal) && chrome.Contains("menu.Opening += () => menuSaw = presses.Look();", StringComparison.Ordinal), "a menu forgets what the solver saw");
        Check(chrome.Contains("UserEvent.Click(from) with { Saw = menuSaw }", StringComparison.Ordinal) && chrome.Contains("UserEvent.Click(\"command palette\") with { Saw = menuSaw }", StringComparison.Ordinal), "an entry says nothing of what the solver saw");
    }

    private static OwnPress K2P4Own(string key, string row, string? argument = null) => new(key, new Binding(key, "preview", row, argument, null), new Sight(10, 20, 7));
    private static MotionKey[] K2P4OwnTap(string code, OwnPress own, long qpc) =>
        new MotionKey[] { new(code, own.Key, true, false, qpc, AtPuzzle) { Own = own }, new(code, own.Key, false, false, qpc) { Own = own } };

    private static void K2P4TheCommitKeyWaitsForItsTurn()
    {
        // With nothing in front of it a key of the preview is sent at once.
        var free = new MotionQueue();
        foreach (MotionKey key in K2P4OwnTap("Enter", K2P4Own("Ctrl+Enter", "operation.execute"), 1)) Check(!free.TryQueue(key, .11), "a commit waits for nothing");
        // Behind a turn that still runs, or whose answer is awaited, it keeps its place, whichever chord the solver gave it.
        foreach (bool sweeps in new[] { true, false })
        {
            var queue = new MotionQueue(); var sent = new List<MotionKey>();
            if (sweeps) queue.StartSweep(.22, .11); else queue.Waiting = true;
            MotionKey[] presses = K2P4Tap("KeyJ", 1).Concat(K2P4OwnTap("F5", K2P4Own("F5", "operation.execute"), 2)).Concat(K2P4OwnTap("Left", K2P4Own("Left", "view.preview.scrub", "back"), 3))
                .Concat(K2P4OwnTap("Escape", K2P4Own("Escape", "operation.preview.cancel"), 4)).Concat(K2P4Tap("KeyK", 5)).ToArray();
            foreach (MotionKey key in presses) Check(queue.TryQueue(key, .11), $"{key.Code} at {key.Qpc} goes before what waits");
            queue.Waiting = false; queue.EndSweep(); queue.Drain(sent.Add);
            Sequence(sent, presses, "the order of the presses");
        }
        // Alone behind a turn it waits as well, whichever key the solver gave it: the turn changes what it commits.
        foreach (string code in new[] { "F5", "Enter" })
        {
            var alone = new MotionQueue(); alone.StartSweep(.22, .11);
            foreach (MotionKey key in K2P4OwnTap(code, K2P4Own(code, "operation.execute"), 1)) Check(alone.TryQueue(key, .11), code + " goes before the turn that runs");
        }
        // Alone behind a turn, a step of the scrub changes nothing that waits.
        var scrub = new MotionQueue(); scrub.StartSweep(.22, .11);
        Check(!scrub.TryQueue(K2P4OwnTap("Left", K2P4Own("Left", "view.preview.scrub", "back"), 1)[0], .11), "a step of the scrub waits for a turn");
        // What the lost focus does with it is as with the session's keys: finished it is sent, only held it is not.
        var lost = new MotionQueue(); lost.StartSweep(.22, .11); MotionKey[] done = K2P4OwnTap("Enter", K2P4Own("Ctrl+Enter", "operation.execute"), 1);
        foreach (MotionKey key in done) lost.TryQueue(key, .11);
        lost.TryQueue(new MotionKey("F5", "F5", true, false, 2, AtPuzzle) { Own = K2P4Own("F5", "operation.execute") }, .11);
        var flushed = new List<MotionKey>(); lost.DropUnfinished(); lost.Flush(flushed.Add); Sequence(flushed, done, "the lost focus");
        // It carries its row and what the solver saw.
        OwnPress first = flushed[0].Own!; Equal((first.Key, first.Binding.Command, first.Seen), ("Ctrl+Enter", "operation.execute", new Sight(10, 20, 7)));
        Equal((new PressFacts(1, PressFacts.Nothing, 5).OnScreen, new PressFacts(1, PressFacts.Shown, 5).OnScreen, new PressFacts(1, PressFacts.Settling, 5).OnScreen), (0UL, 5UL, 5UL), "what a frame showed");
    }

    private static void K2P4TheCommitGoesThroughTheGate()
    {
        string chrome = Repo(K2P4Shell + "ShellChrome.cs"), shell = Repo(K2P4Shell + "Shell.cs"), preview = Repo(K2P4Shell + "D02/ShellPreview.cs"), seen = Repo(K2P4Shell + "Shell.Presses.cs");
        string take = chrome.Split("internal bool TakePreviewKey(InputEventKey key)")[1].Split("\n    }\n")[0];
        Check(!take.Contains("Frame.Press(", StringComparison.Ordinal) && take.Contains("_ownKey?.Invoke(key, name, binding);", StringComparison.Ordinal), "a key of the preview runs past the keys that wait");
        K2P4InOrder(K2P4Body(seen, "internal void OwnKey(InputEventKey key, string name, Binding binding)\n    {"), "a key of the preview", "new OwnPress(name, binding, Seen())", "D02.ShellMotion.TryQueue(input, SendTurn)", "SendTurn(input, false);");
        string send = K2P4Body(shell, "private void SendTurn(Magic600.Chrome.MotionKey key, bool staticMotion)\n    {");
        K2P4InOrder(send, "a key that has its turn", "if (key.Own is { } own)", "_chrome?.RunOwn?.Invoke(own);", "return;", "library.KeyUp(_host, key.Code);", "library.KeyPost(");
        Check(chrome.Contains("RunKey(own.Key, own.Binding.Command, own.Binding.Argument, own.Binding.Label, UserEvent.Key(own.Key) with { Saw = own.Seen, Queued = true });", StringComparison.Ordinal), "the key's row is looked up anew at its turn");
        // The one call of a word's commit is the gate's, with the solver's action behind it.
        string commit = preview.Split("private void Commit(UserEvent? asked)")[1].Split("\n        }\n")[0];
        K2P4InOrder(commit, "a commit", "if (asked == null)", "preview.CommitRefusal(asked)", "CommitWord(preview.CommitArgs(), asked)");
        Check(preview.Contains("return WordCommit.Refused(send(preview.CommitRow, args, asked));", StringComparison.Ordinal), "a commit is not sent once by the gate");
        Check(!preview.Contains("library.Invoke(host, WordCommit.Row", StringComparison.Ordinal), "the preview commits past the gate");
        Check(chrome.Contains("try { return owner.Gate?.Send(row, args, asked); }", StringComparison.Ordinal), "the preview has another way to the session");
        // The gate refuses it without the solver, and answers with the receipt of this very call.
        SessionFeed feed = K2P1Feed(); feed.Take(new K2P1Session().Open()); var host = new K2P1Host(); SentCall alone = new SessionGate(LabRegistry(), feed, host).Send(WordCommit.Row, "{}", null);
        Equal((alone.State, alone.Why, host.Sent.Length), (SentState.NotSent, SessionGate.SolverOnly, 0), "the program commits by itself");
        // Only the receipt of a committed word is a commit. Every other end says in words what is known.
        var session = new K2P1Session(); feed.Take(session.Open());
        SentCall Ended(string outcome) { feed.Take(session.Did(WordCommit.Row, "step", outcome: outcome)); return new SentCall(SentState.Ended) { Receipt = feed.Last }; }
        Equal(WordCommit.Refused(Ended("committed")), null, "a committed word"); Check(WordCommit.Refused(Ended("refused")) is { Length: > 0 }, "a refused word reads as committed");
        Check(WordCommit.Refused(Ended("unknown")) is { Length: > 0 }, "an unknown end reads as committed");
        Equal(WordCommit.Refused(null), WordCommit.NotOpen); Equal(WordCommit.Refused(new SentCall(SentState.NotSent, Why: SessionRows.NoSession)), SessionRows.NoSession);
        Equal(WordCommit.Refused(new SentCall(SentState.Running, 4)), WordCommit.Runs); Equal(WordCommit.Refused(new SentCall(SentState.Ended)), WordCommit.Lost);
        foreach (string words in new[] { WordCommit.NotOpen, WordCommit.Lost, WordCommit.Runs, WordCommit.Refusal }) Equal(RowWords.Plain(words), words, "the window's words");
    }

    private static void K2P4AnOldClickSaysSo()
    {
        string pick = Repo(K2P4Shell + "D02/ShellPick.cs"), shell = Repo(K2P4Shell + "Shell.cs"), jumble = Repo(K2P4Shell + "D02/ShellJumble.cs");
        Check(pick.Contains("public static event Action<ulong?>? ClickLost;", StringComparison.Ordinal), "nobody hears of a click that was too late");
        string step = pick.Split("public static bool Step(HostLibrary library, IntPtr host)")[1].Split("\n    }\n")[0];
        K2P4InOrder(step, "a click on an old picture", "_stale++;", "ClickLost?.Invoke(clicked);", "_dropped++;", "ClickLost?.Invoke(view);");
        Check(jumble.Contains("ShellPick.ClickLost += lost;", StringComparison.Ordinal) && jumble.Contains("ShellPick.ClickLost -= lost;", StringComparison.Ordinal) && jumble.Contains("frame.SayIn(view == HostLibrary.Local ? frame.Local : frame.Global, Presses.ClickMoved, true);", StringComparison.Ordinal), "the click's view does not say that it was too late");
        // Ctrl+click on the held cap turns it, for what the solver saw at the click; its release follows in the same row.
        string click = K2P4Body(shell, "private bool GripClick(InputEventMouseButton up, (uint X, uint Y) at)\n    {");
        K2P4InOrder(click, "a turn by a click", "library.KeyFacts(_host, out var facts)", "D02.ShellPick.GripClick(", "Magic600.Chrome.Presses.GripMoved", "revision != _adoptedRevision", "Magic600.Chrome.Presses.TurnMoved", "ClickHits(pick, revision)", "Pressed = true }, qpc, facts);", "Pressed = false }, qpc);");
        Check(!click.Contains(".KeyUp(", StringComparison.Ordinal), "the click's release goes before its press");
    }

    private static void K2P4APickTurnsNothing()
    {
        // The line says what the host says of each turn, and which cap the keys act on.
        CapTurn[] turns = { new("J", 10380, 180), new("K", 10380, 119.99999), new("L", null, 0) };
        Equal(new CapTurns(17, 17, turns).Line, "the held cap: J turns 10,380 pieces by 180° · K turns 10,380 pieces by 120° · L does not turn now");
        Equal(new CapTurns(17, 3, new CapTurn[] { new("turn 1", 1, 72) }).Line, "turn 1 turns 1 pieces by 72° · the turn keys act on the held cap 3");
        Equal(new PieceInspection(5, 6, 17, true, null) { Turns = new CapTurns(17, 17, turns.Take(1).ToArray()) }.Line, "piece 5 · sticker 6 · cell 17 · draft · domain pending · height pending · the held cap: J turns 10,380 pieces by 180°");
        Equal(new PieceInspection(5, 6, 17, false, null).Line, "piece 5 · sticker 6 · cell 17");
        // A plain click asks for a pick and sends no key; what it shows is read, and nothing is set by it.
        string shell = Repo(K2P4Shell + "Shell.cs"), jumble = Repo(K2P4Shell + "D02/ShellJumble.cs"), grip = Repo(K2P4Shell + "D02/ShellGrip.cs");
        Check(shell.Contains("else D02.ShellPick.Click(at.X, at.Y, ViewAt(up.Position));", StringComparison.Ordinal), "a click takes another way");
        string show = jumble.Split("private static void InspectPicked()")[1].Split("\n    }\n")[0];
        Check(show.Contains("Turns = picked.Cell is int cell ? ShellGrip.TurnsOf(cell) : null", StringComparison.Ordinal), "a pick does not say what its cap's turns would do");
        string read = K2P4Body(grip, "internal static CapTurns? TurnsOf(int cap)\n    {");
        K2P4InOrder(read, "a cap's turns", "library.TwistTransform(_host, (uint)cap, ", "if (_follow()) return null;", "row?.Moving");
        foreach (string act in new[] { "GripSet(", "KeyPost(", "Invoke(", "Host?.Name(" }) Check(!read.Contains(act, StringComparison.Ordinal) && !show.Contains(act, StringComparison.Ordinal), "a pick does more than show: " + act);
    }

    private static void K2P4ARepairIsAskedForFirst()
    {
        const string revision = "{\"epoch\":\"e\",\"session\":\"s\",\"state\":4}";
        Equal(RepairAsk.Revision("{\"revision\":" + revision + ",\"generation\":1,\"entries\":[]}"), revision); Equal(RepairAsk.Revision("{\"entries\":[]}"), null); Equal(RepairAsk.Revision("{\"revision\":null}"), null);
        using JsonDocument args = JsonDocument.Parse(RepairAsk.Args(revision, 599));
        Sequence(args.RootElement.EnumerateObject().Select(field => field.Name), new[] { "snapshot", "cap", "max_chunk" }); Equal(args.RootElement.GetProperty("snapshot").GetRawText(), revision);
        Equal((args.RootElement.GetProperty("cap").GetInt32(), args.RootElement.GetProperty("max_chunk").GetInt32() >= 1), (599, true));
        ChromeCommand row = LabRegistry().Commands[RepairAsk.Row]; Equal(row.Kind, "query", "the list needs the solver's action");
        Sequence(row.Arguments.Select(argument => argument.Name), new[] { "snapshot", "cap", "max_chunk" }, "the row's arguments");
        string build = Repo(K2P4Shell + "D02/ShellPreview.cs").Split("private RepairPreviewFacts Build(IReadOnlyList<Letter> letters)")[1].Split("\n        }\n")[0];
        K2P4InOrder(build, "a repair", "library.Palette(host)", "Listed(", "library.BuildPreview(host, letters)");
        string listed = Repo(K2P4Shell + "D02/ShellPreview.cs").Split("private void Listed(string palette, int cap)")[1].Split("\n        }\n")[0];
        K2P4InOrder(listed, "the list", "RepairAsk.Revision(palette)", "if (listedAt == (opening(), revision, cap)) return;", "send(RepairAsk.Row, RepairAsk.Args(revision, cap), null)", "listedAt = (opening(), revision, cap);");
    }
}
