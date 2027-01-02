using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// Window package P2 (docs/progress/1.0/k2-round/P2.md), piece E: the commit part. What it says and what a press in it does is CommitHand's; the
// control draws that and decides nothing. The host and the row of steps are those of AdrP2Tests.cs, the check's host is AdrP2Policy.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrP2Commit() => new (string, Action)[]
    {
        ("AdrP2EThePressCommitsWhatItNames", AdrP2EThePressCommitsWhatItNames),
        ("AdrP2EEscLeavesTheRow", AdrP2EEscLeavesTheRow),
        ("AdrP2EAnUnknownCheckIsNeverSafe", AdrP2EAnUnknownCheckIsNeverSafe),
        ("AdrP2EThePolicyIsAskedInThePart", AdrP2EThePolicyIsAskedInThePart),
        ("AdrP2ETheGoalHoldsNothingBack", AdrP2ETheGoalHoldsNothingBack),
        ("AdrP2ETheLookOpensForLongOnes", AdrP2ETheLookOpensForLongOnes),
        ("AdrP2EAClosedLookStaysClosedOverTheRow", AdrP2EAClosedLookStaysClosedOverTheRow),
        ("AdrP2ETheLookIsOfWhatStands", AdrP2ETheLookIsOfWhatStands),
        ("AdrP2ETheListShowsACycleInTheViews", AdrP2ETheListShowsACycleInTheViews),
        ("AdrP2ETheListGoesOneStepOut", AdrP2ETheListGoesOneStepOut),
        ("AdrP2EOnlyTheSolverCommits", AdrP2EOnlyTheSolverCommits),
    };

    // The commit part of a window, over the pair's host. What it reads is counted.
    private sealed class AdrP2Part : ICommitHost
    {
        public readonly AdrP2Host Host; public readonly CommitHand Hand; public readonly AdrP2Policy Says = new() { Opening = "o2" };
        public readonly List<string> Policies = new();
        public readonly List<ulong> Looks = new();
        public int Chosen = 512, Followed, Reads; public bool Told = true; public string Verdict = "clear"; public int Events;
        // The orbits that the last look names; 1, 2 and 3 go round, and 4 and 5 change places.
        public readonly Dictionary<int, (int?, int?)> Ways = new() { [1] = (10, 20), [2] = (20, 30), [3] = (30, 10), [4] = (40, 50), [5] = (50, 40) };
        public AdrP2Part(AdrP2Host? host = null) { Host = host ?? new(); Hand = new CommitHand(Host.Pair, this); Hand.Changed += () => Events++; Step(); }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class { Reads++; return Says.Read(request, present); }
        public string? Result(ulong preview) => Says.Answer(preview, Says.Name, Verdict);
        public CommitLook? Look(ulong preview) { Looks.Add(preview); return Told ? CommitLook.Read(K2SolvingLook.Replace("\"preview\":7", "\"preview\":" + preview), preview) : null; }
        public object? LookOf => (Chosen, Says.Moment);
        public IReadOnlyList<int> Moved(ulong preview, int orbit) { Equal(preview, Host.Pending, "the pieces of another preview"); return Ways.Keys.ToArray(); }
        public (int? From, int? To)? Goes(ulong preview, int piece) { Followed++; Equal(preview, Host.Pending, "a piece of another preview"); return Ways.TryGetValue(piece, out var way) ? way : null; }
        public string? Policy(string args, UserEvent asked) { Policies.Add(args); return null; }

        public void Step(int times = 1) { for (int i = 0; i < times; i++) { Host.Step(); Hand.Step(Says.Moment); } }
        public PartLine Row(string key) => Hand.Rows.Single(row => row.Key == key);
        public string? Press(string key, string? act = null) { PartLine row = Row(key); string? why = Hand.Do(row, act ?? row.Act!); Step(6); return why; }
        public string Words => string.Join("\n", Hand.Rows.Select(row => row.Words));
        public string All => string.Join("\n", new[] { Words, Hand.Face.Button, Hand.Face.Tip, Hand.Face.Said.Text, AdrP2Chip(Hand.Check), Hand.Check.Chip is { } chip ? CheckChipWords.Tip(chip) : "", string.Join("\n", Hand.Face.Lines.Select(line => line.Text)), string.Join("\n", Hand.GoalWords.Select(word => word.Text)) });
    }

    private static void AdrP2EThePressCommitsWhatItNames()
    {
        Check(new[] { "operation.execute", "jumble.word.commit", "operation.preview.cancel", "protection.policy.set", "view.effect.scope", "view.cycle.select" }.All(CommitHand.Handles), "a row of the part is not its own");
        foreach (bool menu in new[] { false, true }) foreach (int slow in new[] { 0, 3 }) for (int stop = 1; stop <= 12; stop++) foreach (string between in new[] { "nothing", "a second press", "a new preview", "a turn" })
        {
            string where = $"Jumble {menu}, slow {slow}, {stop} of 12, {between}: "; var part = new AdrP2Part(new AdrP2Host(menu) { Slow = slow }); var (host, hand) = (part.Host, part.Hand);
            host.Hold(12); part.Step(3); host.Pair.Move(stop.ToString(), AdrP2Key("Left")); part.Step(2);
            Equal((hand.Face.Button, hand.Face.On), (stop == 12 ? "Commit" : $"Commit {stop}/12", true), where); host.Confirms = stop == 12;
            Equal(hand.Run(stop % 2 == 0 ? CommitHand.CommitRow : CommitHand.MenuRow, null, AdrP2Key("Enter")), null, where);
            // The whole goes at once. A beginning waits for its frame, and the button says so.
            if (stop == 12) { part.Step(6); Equal(host.Made.Count, 1, where); continue; }
            part.Step(); Equal((hand.Face.Button, hand.Face.On, hand.Face.Lamp), (CommitFace.Waiting, false, true), where + "the wait does not show");
            switch (between) { case "a second press": hand.Run(CommitHand.CommitRow, null, AdrP2Key("Enter")); break; case "a new preview": host.Hold(7); break; case "a turn": host.Turned(); host.Adopt(); break; }
            host.Confirms = true; part.Step(12); bool goes = between is "nothing" or "a second press"; Equal(host.Made.Count, goes ? 1 : 0, where + "committed");
            if (goes) Sequence(host.Made.Single(), Enumerable.Range(100, stop), where + "another word than the one that the button named"); else Check(hand.Face.Lines.Count > 0, where + "nobody says that the press came to nothing");
        }
    }

    private static void AdrP2EEscLeavesTheRow()
    {
        var row = new AdrP2Row(); var part = new AdrP2Part(row.Host); var hand = part.Hand; void Frames(int count) { for (int i = 0; i < count; i++) { row.Frames(); hand.Step(part.Says.Moment); } }
        int[] word = row.Fill(3); Frames(2); Equal(hand.Face.Cancel, CommitFace.Drops);
        // From a stop between, with the list open and a cycle in the views: all of it goes, in both views, and the three steps stay.
        row.Host.Pair.Move("2", AdrP2Key("Left")); Frames(2); hand.Run(CommitHand.ScopeRow, null, AdrP2Key("E")); Frames(1); Equal(hand.Opens, true);
        Equal(hand.Run(CommitHand.CancelRow, null, AdrP2Key("Esc")), null); Frames(3); row.Host.Dress();
        Check(row.Host.Flags.Values.All(flags => flags == PairFlags.State), "a view stays in the preview"); Sequence(row.Kept, word); Equal((hand.Opens, hand.Marked, hand.Face.Cancel), (false, null, null));
        // Again there is nothing to put away: it says so, and the row stays.
        Check(hand.Reason(CommitHand.CancelRow, null) != null && hand.Run(CommitHand.CancelRow, null, AdrP2Key("Esc")) != null, "Esc says nothing"); Sequence(row.Kept, word); Equal(row.Host.Made.Count, 0);
    }

    private static void AdrP2EAnUnknownCheckIsNeverSafe()
    {
        var part = new AdrP2Part(); var hand = part.Hand;
        void Never(string when) => Check(!part.All.Contains("safe", StringComparison.OrdinalIgnoreCase) && !part.All.Contains("allowed", StringComparison.OrdinalIgnoreCase), when + ": the part says more than it knows: " + part.All);
        Equal(AdrP2Chip(hand.Check), "Net \u00b7 unchecked"); Never("nothing stands"); part.Host.Hold(12); part.Step(3); Equal(AdrP2Chip(hand.Check), "Net \u00b7 passed"); Never("passed under Net");
        // What was said of the word before, of another state or under the other policy is "unchecked" from the first step on, and holds no commit back.
        part.Says.Protection++; part.Says.Name = "strict"; part.Verdict = "unreadable"; part.Host.Hold(12); part.Step(3); Equal(AdrP2Chip(hand.Check), "Strict \u00b7 failed"); Never("failed");
        part.Says.Fails = "the store is busy"; part.Says.Protection++; part.Step(3); Equal((AdrP2Chip(hand.Check), hand.Face.On), ("nothing", true)); Never("not read");
        // The lamp is of the settle interval alone: it is lit before the frame, and goes out whatever the check says.
        part.Host.Confirms = false; part.Host.Hold(12); part.Step(); Equal((hand.Face.Lamp, hand.Face.On), (true, false)); part.Host.Confirms = true; part.Step(3); Equal((hand.Face.Lamp, hand.Face.On), (false, true));
    }

    private static void AdrP2EThePolicyIsAskedInThePart()
    {
        foreach (string mode in new[] { "jumble_off", "jumble_on" })
        {
            var part = new AdrP2Part(new AdrP2Host(mode == "jumble_on")); var (hand, sent) = (part.Hand, part.Policies); SolveMoment At() => part.Says.Moment with { Mode = mode }; void Step() { part.Host.Step(); hand.Step(At()); }
            Step(); Equal(hand.Run(CommitHand.PolicyRow, null, UserEvent.Click("commit")), null, mode); Equal((hand.Check.Question, sent.Count), ("Check every turn on the way, not only the end?", 0), mode + ": the first press changes it");
            // The same press again is no answer, and "stay" leaves it.
            hand.Run(CommitHand.PolicyRow, null, UserEvent.Click("commit")); Equal(sent.Count, 0); hand.Run(CommitHand.PolicyRow, SolveDraft.Stays, UserEvent.Click("commit")); Equal((hand.Check.Question, sent.Count), (null, 0));
            // A yes to nothing says so in the part, and the next press takes that away.
            Equal(hand.Run(CommitHand.PolicyRow, SolveDraft.Agrees + "strict", UserEvent.Click("commit")), CommitCheck.Moved); Step(); Check(hand.Face.Lines.Any(line => line.Text == CommitCheck.Moved), "the part does not say it"); hand.Run(CommitHand.PolicyRow, "strict", UserEvent.Click("commit")); Step(); Equal(hand.Face.Lines.Count, 0);
            // A question goes with its locks; a yes sends one row.
            part.Says.Protection++; Step(); Equal(hand.Check.Question, null, "a question of other locks"); hand.Run(CommitHand.PolicyRow, null, UserEvent.Click("commit")); Equal(hand.Run(CommitHand.PolicyRow, SolveDraft.Agrees + "strict", UserEvent.Click("commit")), null); Sequence(sent, new[] { "{\"policy\":\"strict\",\"confirm\":true}" }, mode);
            Equal((hand.Reason(CommitHand.PolicyRow, null), hand.Reason(CommitHand.PolicyRow, "loud")), (null, CommitCheck.NoSuch)); 
            // A reading ends the keys that are on their way, so none is made while there is one.
            int reads = part.Reads; part.Host.Keys = true; part.Says.Protection++; Step(); Step(); Equal(part.Reads, reads, mode + ": a reading ends a key"); part.Host.Keys = false; Step(); Equal(part.Reads, reads + 1);
            hand.Step(null); Check(hand.Reason(CommitHand.PolicyRow, null) != null, "without a solve there is no policy");
        }
    }

    private static void AdrP2ETheGoalHoldsNothingBack()
    {
        var part = new AdrP2Part(); var hand = part.Hand; part.Host.Hold(12); part.Step(3); int lines = hand.Face.Lines.Count;
        foreach (var (goal, words) in new (OpenGoal?, string)[]
        {
            (null, "No goal is open"), (new("Corners"), "Goal: Corners | no test: unset"), (new("Corners", "O06 is home"), "Goal: Corners | done when O06 is home: unknown"),
            (new("Corners", "O06 is home", GoalResult.Met), "Goal: Corners | done when O06 is home: met"), (new("Corners", "O06 is home", GoalResult.Unmet), "Goal: Corners | done when O06 is home: unmet"),
            // Without a test nothing can be met, whoever says it.
            (new("Corners", null, GoalResult.Met), "Goal: Corners | no test: unset"),
        })
        {
            hand.Goal = () => goal; int events = part.Events; part.Step(2); Equal(string.Join(" | ", hand.GoalWords.Select(word => word.Text)), words); Equal((hand.Face.Button, hand.Face.On, hand.Face.Lines.Count), ("Commit", true, lines), words + ": the goal holds the commit back");
            if (goal != null) Check(part.Events == events + 1, words + ": the part is not told, or told again and again");
        }
        // Met and unmet differ in more than their words' colour, and neither has the ink of the other.
        PartCell Result(GoalResult told) { hand.Goal = () => new("x", "y", told); part.Step(); return hand.GoalWords[^1]; } Check(Result(GoalResult.Met).Ink != Result(GoalResult.Unmet).Ink && Result(GoalResult.Unmet).Ink != Result(GoalResult.Unknown).Ink, "one ink for two results");
    }

    private static void AdrP2ETheLookOpensForLongOnes()
    {
        foreach (var (setting, turns, opens) in new (CheckListOpens?, int, bool)[] { (null, CheckList.Long, false), (null, CheckList.Long + 1, true), (CheckListOpens.Long, 12, false), (CheckListOpens.Never, 1000, false), (CheckListOpens.Always, 1, true) })
        {
            string where = $"{setting}, {turns} turns: "; var part = new AdrP2Part(); var hand = part.Hand; if (setting is { } when) hand.List.Setting = () => when; part.Host.Hold(turns); part.Step(3); Equal(hand.Opens, opens, where);
            // The solver opens and closes it, and it stays so over this preview.
            hand.Toggle(); part.Step(3); Equal(hand.Opens, !opens, where + "the solver's own"); hand.Toggle(); part.Step(3); Equal(hand.Opens, opens, where); part.Host.Gone(); part.Step(2); Equal(hand.Opens, false, where + "it is open over nothing");
            // Another one is asked anew, also one of another solve under the same number.
            part.Host.Hold(turns); part.Step(3); hand.Toggle(); part.Host.Reopened(); part.Host.Hold(turns); part.Step(3); Equal(hand.Opens, opens, where + "another solve");
        }
        // While a beginning waits for its picture the list neither comes nor goes.
        var wait = new AdrP2Part(); wait.Host.Hold(100); wait.Step(3); Equal(wait.Hand.Opens, true); wait.Hand.Toggle(); wait.Host.Pair.Move("60", AdrP2Key("Left")); wait.Step(2); wait.Host.Confirms = false; wait.Hand.Run(CommitHand.CommitRow, null, AdrP2Key("Enter")); wait.Step(4); Equal((wait.Host.Pair.Waits, wait.Hand.Opens), (true, false), "it jumps open under the hand");
    }

    private static void AdrP2EAClosedLookStaysClosedOverTheRow()
    {
        // Each step makes another preview of the row: what the solver closed once does not come back with every one of them.
        var row = new AdrP2Row(); var part = new AdrP2Part(row.Host); var hand = part.Hand; hand.List.Setting = () => CheckListOpens.Always; void Frames(int count) { for (int i = 0; i < count; i++) { row.Frames(); hand.Step(part.Says.Moment); } }
        void Add(int item) { Equal(row.Model.Put(StepTurns.Of(3, item), AdrP2Key("t")), null); Frames(6); Equal(row.Model.Keep(AdrP2Key("+")), null); Frames(6); }
        Add(12); Equal(hand.Opens, true); hand.Toggle(); Add(13); Equal(hand.Opens, false, "the next step opens it again"); hand.Toggle(); hand.List.Setting = () => CheckListOpens.Never; Add(14); Equal(hand.Opens, true, "the next step closes it");
        // Made: the next row is another one.
        Equal(hand.Run(CommitHand.CommitRow, null, AdrP2Key("Enter")), null); Frames(6); Equal((row.Host.Made.Count, hand.Opens), (1, false)); Add(15); Equal(hand.Opens, false, "what was chosen for the row before");
    }

    private static void AdrP2ETheLookIsOfWhatStands()
    {
        var part = new AdrP2Part(); var hand = part.Hand; part.Host.Hold(12); part.Step(4); Equal(part.Looks.Count, 0, "a closed list is read"); ulong id = part.Host.Pending; hand.Toggle(); part.Step(10); Sequence(part.Looks, new[] { id }, "it is read again and again");
        Equal(hand.Look!.Pieces.Count, 3); Check(part.Words.Contains("Target 364 364 \u2192 16128", StringComparison.Ordinal) && part.Words.Contains("Buffer A 115 stays at 115", StringComparison.Ordinal) && part.Words.Contains("Chosen 512 512 \u2192 off the lattice", StringComparison.Ordinal), part.Words);
        Equal(part.Row("locks").Cells[^1], new PartCell("Locked orbits that it moves: O06", PartCell.Warning)); Check(part.Words.Contains("1,200 \u2192 1,192 of 1,200 home", StringComparison.Ordinal), "the counts are missing: " + part.Words);
        // Another piece is chosen, or a turn is made: read once more. The list of another preview never stands for this one.
        part.Chosen = 9; part.Step(4); Equal(part.Looks.Count, 2); part.Host.Hold(5); part.Step(3); Equal((hand.Opens, hand.Look), (false, null)); part.Told = false; hand.Toggle(); part.Step(PreviewPair.Tries + 3); Equal((part.Looks[^1], hand.Look), (part.Host.Pending, null)); Check(part.Words.Contains(CommitLook.NotTold, StringComparison.Ordinal) && !part.Words.Contains("home", StringComparison.Ordinal), "counts of nobody: " + part.Words);
        part.Host.Gone(); part.Step(2); Equal(hand.Rows.Count, 0, "rows of a preview that is gone");
    }

    private static void AdrP2ETheListShowsACycleInTheViews()
    {
        var part = new AdrP2Part(); var hand = part.Hand; part.Host.Hold(12); part.Step(3); PartLine[] Orbits() => hand.Rows.Where(row => row.Stop && row.Step == 0).ToArray();
        Equal(hand.Run(CommitHand.ScopeRow, null, AdrP2Key("E")), null); part.Step(2); Equal(hand.Opens, true); hand.Run(CommitHand.ScopeRow, "complete", AdrP2Key("E")); Equal(hand.Opens, true, "its second name closes it"); Check(hand.Reason(CommitHand.ScopeRow, "loud") != null, "any word opens it");
        // One row for each orbit that the word moves, the locked ones first, and each says so in words.
        var moved = part.Host.Pair.Word!.Facts.Effects.Where(one => one.Moved > 0).Select(one => one.Orbit).ToArray(); Equal(Orbits().Length, moved.Length); int[] orbits = hand.Effects.Rows.OrderBy(row => !row.Locked).ThenBy(row => row.Orbit).Select(row => row.Orbit).ToArray(); Sequence(hand.Effects.Rows.Select(row => row.Orbit), orbits, "a locked orbit stands below one that is free");
        foreach (EffectRow row in hand.Effects.Rows) Equal(part.Row("orbit/" + row.Orbit).Words.Contains("locked", StringComparison.Ordinal), row.Locked);
        // Enter on an orbit opens its cycles, whole or not at all, and the views mark nothing yet.
        string first = "orbit/" + orbits[0]; Equal(part.Press(first), null); Equal((part.Followed, hand.Marked), (5, null)); Sequence(hand.Rows.Where(row => row.Key.StartsWith(first + "/cycle/", StringComparison.Ordinal)).Select(row => row.Cells[0].Text), new[] { hand.Effects.Line(0), hand.Effects.Line(1) });
        // Enter on a cycle shows it in both views, the same again takes it away, and another one takes its place.
        part.Press(first + "/cycle/0"); Sequence(hand.Marked!, new[] { 1, 2, 3 }); Check(part.Row(first + "/cycle/0").Words != hand.Effects.Line(0) && part.Row(first + "/cycle/1").Words == hand.Effects.Line(1), "only a colour says which one is shown"); part.Press(first + "/cycle/1"); Sequence(hand.Marked!, new[] { 4, 5 }); part.Press(first + "/cycle/1"); Equal(hand.Marked, null);
        hand.Run(CommitHand.SelectRow, "1", AdrP2Key("c")); part.Press(first + "/mode", "show:after"); Equal((hand.Effects.Shows, hand.Marked!.Count), (CycleShows.After, 3));
        // Nothing of it turns, stages or sends, and another preview has no mark of this one.
        Equal((part.Host.Sent.Count, part.Host.Made.Count, part.Host.Pair.At), (0, 0, 12)); part.Host.Hold(12); part.Step(3); Equal((hand.Marked, hand.Effects.Chosen), (null, null));
        // More than can be followed: it says how many, and shows none.
        foreach (int piece in Enumerable.Range(1000, 300)) part.Ways[piece] = (piece, piece); hand.Run(CommitHand.ScopeRow, null, AdrP2Key("E")); part.Step(2); part.Press("orbit/" + hand.Effects.Rows[0].Orbit); Check(part.Words.Contains(EffectRows.TooMany(305), StringComparison.Ordinal), part.Words);
    }

    private static void AdrP2ETheListGoesOneStepOut()
    {
        var part = new AdrP2Part(); var hand = part.Hand; part.Host.Hold(12); part.Step(3); Equal(hand.Out(), false); hand.Toggle(); part.Step(2); string first = "orbit/" + hand.Effects.Rows[0].Orbit; part.Press(first); part.Press(first + "/cycle/0");
        // From the cycle to its orbit, from the orbit to the list, from the list out of it; the preview stays through all of them, and the next Esc is its own.
        foreach (var (marks, orbit, opens) in new[] { (false, true, true), (false, false, true), (false, false, false) }) { Equal(hand.Out(), true); part.Step(); Equal((hand.Marked != null, hand.Effects.Chosen != null, hand.Opens, part.Host.Pair.Holds), (marks, orbit, opens, true)); } Equal(hand.Out(), false);
        // Closed by its button, no view keeps a mark that nothing in the window explains.
        hand.Toggle(); part.Step(2); part.Press(first); part.Press(first + "/cycle/0"); hand.Toggle(); part.Step(); Equal((hand.Opens, hand.Marked), (false, null));
        // A row that chooses a cycle opens the list that shows which one.
        hand.Toggle(); part.Step(2); part.Press(first); hand.Toggle(); hand.Toggle(); part.Step(2); Equal(hand.Effects.Chosen, null); Check(hand.Run(CommitHand.SelectRow, "1", AdrP2Key("c")) != null, "a cycle of no orbit");
    }

    private static void AdrP2EOnlyTheSolverCommits()
    {
        var part = new AdrP2Part(); var hand = part.Hand; part.Host.Hold(12); part.Step(3); Check(hand.Run(CommitHand.CommitRow, null, null) != null && hand.Run(CommitHand.CancelRow, null, null) != null, "a row that nobody pressed runs");
        hand.Run(CommitHand.PolicyRow, null, AdrP2Key("p")); Check(hand.Run(CommitHand.PolicyRow, SolveDraft.Agrees + "strict", null) != null, "nobody said yes"); part.Step(4); Equal((part.Host.Made.Count, part.Host.Sent.Count, part.Policies.Count, part.Host.Pair.Holds), (0, 0, 0, true));
        // At rest nothing is told, so nothing is drawn again.
        part.Step(4); int events = part.Events; part.Step(20); Equal(part.Events, events, "the part is told of nothing new");
    }
}
