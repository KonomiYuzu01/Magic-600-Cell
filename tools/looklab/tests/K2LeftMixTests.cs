using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// K2, D-088, D-089 and D-106: what a crash, an answer that nobody has, or an undo across a new solve leaves. What must never happen:
// 1. a solve is opened with a staged scramble and nothing says so, or the scramble cannot be finished or started again;
// 2. a solve is said to be mixed where it is solved, or solved where it is mixed;
// 3. a scramble is committed, cleared or staged without the solver's press;
// 4. a second scramble goes on top of the first;
// 5. a commit whose end is not known leaves nothing to do but to close the question;
// 6. a typed word goes with the solve without a word.
// The hosts are those of K2MixedTests.cs and K2JumbleMixedTests.cs. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2LeftMixTests() => new Action[]
    {
        K2LeftAStagedScrambleIsFinishedByAPress, K2LeftOnlyWhatStandsIsSaid, K2LeftAFinishThatFailsStartsAgain, K2LeftAMixedSolveIsNotMixedAgain, K2LeftAJumbledOneIsFinishedToo,
        K2LeftEachOpeningIsLookedAtOnce, K2LeftAnUnknownEndIsLookedUp, K2LeftASolveThatIsShutHasAWayOut, K2LeftATypedWordGoesAlongWithAnUndo,
    }.Select(run => (run.Method.Name, run));

    private const string K2LeftSolved = "The solve is there and still solved", K2LeftStands = "The scramble still stands in the steps.";
    private static readonly SolveOrigin K2LeftWorkspace = new("workspace", null, null, null, null, null, null, null), K2LeftScramble = new("scramble", null, null, null, null, null, null, null) { Length = 1000, Seed = 7 };

    // The newest step of a solve's history, as the host's page reads: its row, where it came from, and the state after it.
    private static SolveTold<SolveHistoryPage> K2LeftHead(string row, SolveOrigin? origin = null, long state = 0, long at = 2, bool undo = true)
    {
        var step = new SolveEntry(2, "record", row, at == 2 ? "applied" : "undone", null, 0, null, origin ?? K2LeftWorkspace, null, null, new Dictionary<string, SolveAction>(), null);
        SolveAction no = new(null, null, false, null, new SolveRefusal("KN5:unknown_outcome.read_only_recovery", "the solve can only be read now")), back = undo ? new(row is K2MixCommit or K2JCommit ? "session.undo" : "desk.undo", """{"hint":{"order":3,"target":3}}""", false, null, null) : no;
        var moment = new SolveMoment("o6", "one session", 1, "full", row == K2JScramble ? "jumble_on" : "jumble_off", "e0", state, 2, 0, "d");
        return new(moment, new SolveHistoryPage(false, null, new[] { step }, null, at, null, back, no, null, null, null, "{}"));
    }

    // A solve that is opened after the window went in the middle of its mix: the host has staged the scramble.
    private static (K2MixHost Host, SessionLifecycle Life) K2LeftOpen(SolveTold<SolveHistoryPage>? head, string name = "mixed")
    {
        (_, SessionLifecycle life) = K2P2Open(); var host = new K2MixHost(name) { Heads = () => head }; host.Staged(); life.Mixer = host;
        Equal(life.Mix, null); life.StepMix(); host.Mix = life.Mix;
        return (host, life);
    }

    // Never 1, 3 and 4: the question says what stands, and the press finishes that very scramble, whose numbers are the host's.
    private static void K2LeftAStagedScrambleIsFinishedByAPress()
    {
        (K2MixHost host, SessionLifecycle life) = K2LeftOpen(K2LeftHead(K2MixScramble)); SolveMix mix = life.Mix ?? throw new InvalidOperationException("a staged scramble is not said");
        Equal(life.Mixing!.Title, K2LeftSolved); Sequence(life.Mixing!.Lines, new[] { K2LeftStands }, "what stands"); Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.MixWord, SessionLifecycle.CloseWord }, "the answers");
        for (int n = 0; n < 50; n++) { life.StepMix(); host.Now += .1; } Check(!mix.Stop(), "nothing runs that could be stopped"); mix.Leave(); Equal((host.Calls.Count, mix.At), (0, MixAt.Stopped), "something is sent without a press");
        mix.Again(K2P2Press); life.StepMix(); Sequence(host.Calls, new[] { K2MixPreview }, "the scramble is staged once more"); Equal(life.Mixing!.Title, "Mixing"); Sequence(life.Mixing!.Lines, Array.Empty<string>(), "numbers that nobody knows yet");
        host.Run(mix); Equal(mix.At, MixAt.Mixed, mix.Why ?? ""); Sequence(host.Calls, new[] { K2MixPreview, K2MixCommit, K2MixClear }, "the rest of the act"); Equal((mix.Words, life.Mixing), ("1,000 turns, seed 7", null));
        // A stop of it leaves a solved solve and an empty draft, as any other.
        (host, life) = K2LeftOpen(K2LeftHead(K2MixScramble)); mix = life.Mix!; mix.Again(K2P2Press); life.StepMix(); host.Now = 9; Check(mix.Stop(), "it cannot be stopped"); Sequence(host.Calls, new[] { K2MixPreview, K2MixCancel, K2MixClear }, "the stop"); Equal((life.Mixing!.Title, life.Mixing!.Lines.Count), (K2LeftSolved, 0));
        // The layer's own names for the row and for where a scramble came from.
        Check(Repo("rust/c600-command/src/layer/notes.rs").Contains("\"scramble\" => Origin::Scramble(", StringComparison.Ordinal) && Repo("rust/c600-command/src/layer/scramble.rs").Contains("\"" + K2MixScramble + "\"", StringComparison.Ordinal), "the layer has other names");
    }

    // Never 2: only the newest step says it, and only while nothing was turned.
    private static void K2LeftOnlyWhatStandsIsSaid()
    {
        foreach (var (what, head, at) in new (string, SolveTold<SolveHistoryPage>, MixAt?)[]
        {
            ("staged", K2LeftHead(K2MixScramble), MixAt.Stopped), ("committed, and the draft not cleared", K2LeftHead(K2MixCommit, K2LeftScramble, 1), MixAt.Mixed), ("a jumbled solve", K2LeftHead(K2JScramble, state: 1), MixAt.Stopped),
            ("a new solve", K2LeftHead("session.new"), null), ("a mix that ended", K2LeftHead(K2MixClear, state: 1), null), ("staged over a solve that was turned", K2LeftHead(K2MixScramble, state: 1), null), ("staged over a jumbled one that was turned", K2LeftHead(K2JScramble, state: 2), null),
            ("a word of the solver's", K2LeftHead(K2MixCommit, new SolveOrigin("typed", null, null, null, null, null, null, null), 1), null), ("taken back", K2LeftHead(K2MixScramble, at: 1), null), ("a commit that was taken back", K2LeftHead(K2MixCommit, K2LeftScramble, at: 1), null),
            ("a jumbled solve that is mixed whole", K2LeftHead(K2JCommit, K2LeftScramble, 2), null), ("a host that does not know its last step", K2LeftHead(K2MixScramble, undo: false), null), ("the same after a commit", K2LeftHead(K2MixCommit, K2LeftScramble, 1, undo: false), null),
        }) { (K2MixHost host, SessionLifecycle life) = K2LeftOpen(head); Equal(life.Mix?.At, at, what); Equal(host.Calls.Count, 0, what); }
    }

    // Never 1: what stands cannot be finished. It goes, and the same button begins again, with the same scramble once its numbers were read.
    private static void K2LeftAFinishThatFailsStartsAgain()
    {
        foreach (var (row, wish) in new[] { (K2MixPreview, """{"seed":null,"length":null,"phase":"Core"}"""), (K2MixCommit, """{"seed":7,"length":1000,"phase":"Core"}""") })
        {
            (K2MixHost host, SessionLifecycle life) = K2LeftOpen(K2LeftHead(K2MixScramble)); SolveMix mix = life.Mix!; host.Refuses[row] = "KN5:stale.no_fresh_preview: no preview"; mix.Again(K2P2Press); mix.Step(); host.Run(mix);
            Equal((mix.At, host.Calls[^1]), (MixAt.Failed, K2MixClear), row); Sequence(life.Mixing!.Lines, new[] { "no preview" }, row); Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.MixWord, SessionLifecycle.CloseWord }, row);
            host.Refuses.Clear(); int calls = host.Calls.Count; mix.Again(K2P2Press); host.Run(mix); Equal((mix.At, life.Mixing), (MixAt.Mixed, null), row); Sequence(host.Calls.Skip(calls), new[] { K2MixScramble, K2MixPreview, K2MixCommit, K2MixClear }, row); Equal(host.Args[calls], wish, row);
        }
        // A preview that is of no scramble is not committed for one.
        (K2MixHost other, SessionLifecycle holds) = K2LeftOpen(K2LeftHead(K2MixScramble)); other.Origin = """{"kind":"typed"}"""; holds.Mix!.Again(K2P2Press); holds.StepMix(); other.Run(holds.Mix!); Equal(holds.Mix!.At, MixAt.Failed); Check(!other.Calls.Contains(K2MixCommit), "another word is committed as the scramble");
    }

    // Never 2 and 4: the turns are made. The one thing left is the draft.
    private static void K2LeftAMixedSolveIsNotMixedAgain()
    {
        (K2MixHost host, SessionLifecycle life) = K2LeftOpen(K2LeftHead(K2MixCommit, K2LeftScramble, 1)); Equal(life.Mixing!.Title, "The solve is mixed"); Sequence(life.Mixing!.Lines, new[] { K2LeftStands }, "what stands");
        Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.ClearWord, SessionLifecycle.CloseWord }, "the answers"); life.StepMix(); Equal(host.Calls.Count, 0, "the draft is cleared without a press");
        life.Mix!.Again(K2P2Press); Sequence(host.Calls, new[] { K2MixClear }, "the button does more than clear"); Equal((life.Mixing, life.Mix!.Words), (null, "1,000 turns, seed 7"));
    }

    // The jumbled solve's scramble stands in no draft: its record is staged, and a stop takes that step back.
    private static void K2LeftAJumbledOneIsFinishedToo()
    {
        foreach (bool stops in new[] { false, true })
        {
            (_, SessionLifecycle life) = K2P2Open(); var host = new K2JMixHost(stops ? "stopped at preview" : "mixed") { Heads = () => K2LeftHead(K2JScramble, state: 1) }; host.Staged(); life.Mixer = host; life.StepMix(); SolveMix mix = life.Mix!; host.Mix = mix;
            Equal(life.Mixing!.Title, K2LeftSolved); Sequence(life.Mixing!.Lines, new[] { "A scramble is staged." }, "what stands"); Equal(host.Calls.Count, 0); mix.Again(K2P2Press);
            if (!stops) { host.Run(mix); Equal((mix.At, mix.Words, life.Mixing), (MixAt.Mixed, "10,000 turns, then 6 jumble steps, seed 7", null), mix.Why ?? ""); Sequence(host.Calls, new[] { K2MixPreview, K2JCommit }, "the rest of the act"); continue; }
            mix.Step(); host.Now = 9; Check(mix.Stop(), "it cannot be stopped"); Sequence(host.Calls, new[] { K2MixPreview, K2MixCancel, K2JUndo }, "the stop leaves the record"); Check(JsonNode.DeepEquals(JsonNode.Parse(host.Args[^1]), JsonNode.Parse("""{"hint":{"order":3,"target":3}}""")), host.Args[^1]);
        }
    }

    // The history is read once for each opening, as soon as the host answers, and not for the window's own runs and copies.
    private static void K2LeftEachOpeningIsLookedAtOnce()
    {
        (K2P2Host solves, SessionLifecycle life) = K2P2Open(); int looks = 0; SolveTold<SolveHistoryPage>? head = null; var host = new K2MixHost("mixed") { Heads = () => { looks++; return head; } }; life.Mixer = host;
        for (int n = 0; n < 30; n++) { life.StepMix(); host.Now += .1; } Equal(looks, 2, "a host that does not answer is asked in every frame"); head = K2LeftHead(K2MixScramble); host.Now += SolveMix.Patience; life.StepMix(); Check(life.Mix != null, "the answer came late, and is not taken");
        // The solver left the question: it comes back with the next opening, not before.
        life.Unmix(); host.Now += 60; life.StepMix(); Equal((life.Mix, looks), (null, 3), "the question comes back in the same opening"); solves.Opens(@"C:\solves\before", "sb"); Check(life.Follows(solves.Receipts(), out _), "the opening is not followed"); life.StepMix(); Check(life.Mix != null, "the next opening is not looked at");
        // A mix of this window's own is asked about by itself, and what it left is not found a second time.
        (host, life, SolveMix mix, _) = K2MixBegin(); host.Heads = () => { looks++; return head; }; looks = 0; host.Refuses[K2MixPreview] = "no"; host.Refuses[K2MixClear] = "the log is full"; host.Run(mix); life.Unmix(); host.Now += 60; life.StepMix(); Equal((looks, life.Mix), (0, null), "the window finds its own mix");
        // A measured run and a practice copy show no question of it.
        var run = new SessionLifecycle(new K2P2Host { Folder = @"C:\solves\one", Session = "s0" }, @"C:\menu.json") { Mixer = host }; run.Begins(true, @"C:\solves\one"); run.Follow(); run.StepMix();
        var copy = new SessionLifecycle(new K2P2Host { Folder = @"C:\solves\one", Session = "s0" }, @"C:\menu.json") { Mixer = host, CopyWindow = true }; copy.Follow(); copy.StepMix(); Equal((looks, run.Mix, copy.Mix), (0, null, null));
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"); K2P4InOrder(adapter, "the frame", "_sheet.Framed = () =>", "lifecycle.StepMix();", "lifecycle.Mix is { Live: false } && seat.Frame.OpenOverlay is null");
        K2P4InOrder(adapter, "the window's look", "public SolveTold<SolveHistoryPage>? Head() => !_seat.Waits()", "SolveRequests.History(false, 1)", "!_seat.Follow()");
    }

    // Never 2 and 5: the solve's own history says how the commit ended, as soon as the host takes a step again.
    private static void K2LeftAnUnknownEndIsLookedUp()
    {
        foreach (bool landed in new[] { true, false })
        {
            (K2MixHost host, SessionLifecycle life, SolveMix mix, _) = K2MixBegin(); SolveTold<SolveHistoryPage>? head = K2LeftHead(K2MixScramble, undo: false); host.Heads = () => head;
            host.Refuses[K2MixCommit] = "KN5:unknown_outcome.commit_fate: the commit's end is not known"; host.Run(mix); Equal(mix.At, MixAt.Unknown); int calls = host.Calls.Count, told = host.Told;
            for (int n = 0; n < 100; n++) { life.StepMix(); host.Now += .1; } Equal((mix.At, host.Calls.Count), (MixAt.Unknown, calls), "a guess, or a call"); Equal(life.Mixing!.Title, "It is not known whether the solve is mixed");
            host.Refuses.Clear(); head = landed ? K2LeftHead(K2MixCommit, K2LeftScramble, 1) : K2LeftHead(K2MixScramble); host.Now += SolveMix.Patience; life.StepMix(); Check(host.Told > told, "the solver is not told"); Equal(host.Calls[^1], K2MixClear, "the scramble stays in the draft");
            if (landed) { Equal((mix.At, life.Mixing), (MixAt.Mixed, null)); continue; }
            Equal((mix.At, life.Mixing!.Title, life.Mixing!.Lines.Count), (MixAt.Failed, K2LeftSolved, 0)); Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.MixWord, SessionLifecycle.CloseWord }, "it is solved, and cannot be mixed"); mix.Again(K2P2Press); host.Run(mix); Equal(mix.At, MixAt.Mixed);
        }
    }

    // Never 5: the host only reads the solve until it is opened again. The question says so and has the way: this window's close.
    private static void K2LeftASolveThatIsShutHasAWayOut()
    {
        string exit = "[" + SessionLifecycle.Exit + "]", again = "[" + SessionLifecycle.Resume + @"] opens it again from C:\solves\new."; const string shut = "KN5:unknown_outcome.read_only_recovery: the solve can only be read now";
        (K2MixHost host, SessionLifecycle life, SolveMix mix, _) = K2MixBegin(); host.Heads = () => K2LeftHead(K2MixScramble, undo: false); host.Refuses[K2MixCommit] = "KN5:unknown_outcome.commit_fate: the commit's end is not known"; host.Run(mix); host.Now += SolveMix.Patience; life.StepMix();
        Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.CloseWord, exit }, "an unknown end"); Equal(life.Mixing!.Lines[^1], again);
        // The same where the scramble's or the draft's step is the unknown one.
        (host, life, mix, _) = K2MixBegin(); host.Refuses[K2MixScramble] = "KN5:unknown_outcome.commit_fate: the step's end is not known"; host.Refuses[K2MixClear] = shut; host.Run(mix);
        Equal(life.Mixing!.Title, K2LeftSolved); Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.MixWord, exit, SessionLifecycle.CloseWord }, "an unknown scramble"); Equal(life.Mixing!.Lines[^1], again);
        (host, life, mix, _) = K2MixBegin(); host.Refuses[K2MixClear] = shut; host.Run(mix); Equal(life.Mixing!.Title, "The solve is mixed"); Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.ClearWord, exit, SessionLifecycle.CloseWord }, "a draft that cannot be cleared");
        // Once the host takes a step, the way out goes from the question.
        host.Refuses.Clear(); mix.Again(K2P2Press); Equal((life.Mixing, mix.Shut), (null, false));
        K2P4InOrder(Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), "the press on it", "case SolveAsks.Mix when word == lifecycle.Label(SessionLifecycle.Exit):", "seat.Run(SessionLifecycle.Exit, null, pressed);", "case SolveAsks.Mix when word != SessionLifecycle.CloseWord");
    }

    // Never 6: an undo of session.new leaves the solve by itself, and asks nobody. The typed words go along into the same phases.
    private static void K2LeftATypedWordGoesAlongWithAnUndo()
    {
        (K2P2Host solves, SessionLifecycle life) = K2P2Open(); var by = new List<bool>(); life.Changed = () => by.Add(life.ByHost);
        solves.Opens(@"C:\solves\before", "sb"); Check(life.Follows(solves.Receipts(), out _), "the opening is not followed"); life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter")); life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press); Sequence(by, new[] { true, false }, "who left the solve");
        var host = new K2DraftHost(); host.Types("Core", "word[1, x]"); host.Types("Prepare", "word[5]"); IReadOnlyList<(string Phase, string Text)> typed = host.Line.Typed; Equal(typed.Count, 2); host.Line.Close(); Equal(host.Line.Typed.Count, 0);
        int sent = host.Sent.Count; foreach (var (phase, text) in typed) host.Line.Type(phase, text); Sequence(host.Line.Typed.OrderBy(one => one.Phase), typed.OrderBy(one => one.Phase), "the words of the solve that was left"); Equal(host.Sent.Count, sent, "a typed word is entered by itself");
        K2P4InOrder(Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), "the switch", "var typed = lifecycle.ByHost ? ShellAdapters.Draft.Typed", "Clear(seat, lifecycle);", "seat.Switched(lifecycle.Open.EngineRevision);", "ShellAdapters.Draft.Type(typed);");
    }
}
