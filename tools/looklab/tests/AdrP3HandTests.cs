using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// P3, the window's half: where the time line puts each step (M/TreeShape.cs) and what can be done with the chosen row (M/TreeHand.cs), by the same host.
internal static partial class Program
{
    private static TreeHand P3Hand(P3Host host) { var hand = new TreeHand(host.Tree!, host); host.Hand = hand; host.Tell(); host.Settle(); return hand; }
    private static void P3Settle(P3Host host, bool details = true, bool recorder = true) { for (int i = 0; i < 50; i++) { int reads = host.Reads; host.Tree!.Step(true, false); host.Hand!.Step(true, false, details, recorder); if (host.Reads == reads) return; } }

    private static void P3TheLineHasOneXForEachStep()
    {
        P3Host host = P3Open(P3Brief); var shape = new TreeShape(host.Tree!); SolveTree tree = host.Tree!; shape.Size(1000, 120, 12); shape.Follow();
        Equal((shape.From, shape.Span), (0d, (double)tree.Total), "the whole line is not in sight at first");
        void Holds(string what) { for (long place = 0; place <= tree.Total; place++) { float x = shape.X(place); Near(shape.PlaceAt(x), place, 1e-3); if (shape.Within(place)) Equal(shape.StepNear(x, shape.LineAt), tree.StepAt(place), $"{what}: place {place}"); } }
        Holds("whole"); double under = shape.PlaceAt(400); shape.Zoom(400, .25); Near(shape.PlaceAt(400), under, 1e-3); Check(shape.Span < tree.Total, "nothing came nearer"); Holds("nearer");
        for (int i = 0; i < 60; i++) shape.Zoom(700, .5); Check(shape.Span >= 4 && shape.From >= 0 && shape.From + shape.Span <= tree.Total + 1e-9, $"{shape.From} {shape.Span}"); Holds("nearest"); for (int i = 0; i < 60; i++) shape.Zoom(300, 2); Equal((shape.From, shape.Span), (0d, (double)tree.Total), "it does not come back to the whole");
        // A new step comes into sight where the end is, and an earlier part that the solver looks at stays.
        shape.Zoom(1000, .25); host.Does(() => host.Commit()); host.Settle(); shape.Follow(); Check(shape.Within(tree.Total), "the new step is out of sight"); shape.Pan(-1000); Equal(shape.From, 0d); host.Does(() => host.Commit()); host.Settle(); shape.Follow(); Equal(shape.From, 0d, "the part that the solver looks at went away");
        shape.Show(tree.Total); Check(shape.Within(tree.Total), "a step does not come into sight"); shape.Show(0); Equal(shape.From, 0d);
        foreach (float high in new[] { 44f, 60, 80, 160 }) { shape.Size(700, high, 12); Check(shape.LineAt > shape.GoalTop + shape.GoalHigh && shape.SidesTop + shape.RowHigh <= high + 1, $"{high}: the line at {shape.LineAt}, the sides from {shape.SidesTop} for {shape.RowHigh}"); }
    }

    private static void P3EachSideLineHasARowOrASign()
    {
        // Forty lines that leave at steps close to each other, and one that leaves such a line.
        P3Host host = P3Open(made => { for (int i = 0; i < 60; i++) made.Commit(); for (int i = 0; i < 40; i++) { made.Opens(2 + i); for (int k = 0; k < 12; k++) made.Commit(); } });
        SolveTree tree = host.Tree!; tree.Look(0); host.Settle(); var shape = new TreeShape(tree); shape.Size(600, 90, 12); shape.Follow(); IReadOnlyList<TreeSide> sides = tree.Sides; IReadOnlyList<TreeLane> lanes = shape.Lanes;
        Check(sides.Count >= 40 && lanes.Count == sides.Count, $"{sides.Count} lines, {lanes.Count} lanes"); Check(ReferenceEquals(sides, tree.Sides) && ReferenceEquals(lanes, shape.Lanes), "they are made anew although nothing changed");
        foreach (var row in lanes.Where(lane => !lane.Cut).GroupBy(lane => lane.Row)) { var along = row.OrderBy(lane => lane.From).ToArray(); for (int i = 1; i < along.Length; i++) Check(along[i].From > along[i - 1].To, $"row {row.Key}: two lines lie on each other"); Check(row.Key < shape.Rows, "a row is under the part"); }
        Equal(TreeShape.Cuts(lanes).Sum(one => one.Count), lanes.Count(lane => lane.Cut), "a line without a row has no sign"); Check(lanes.Any(lane => lane.Cut) && lanes.Any(lane => !lane.Cut), $"the fixture: {lanes.Count(lane => lane.Cut)} of {lanes.Count}");
        for (int i = 0; i < sides.Count; i++) for (int n = 1; n <= sides[i].Read; n++) { long? step = tree.StepOn(new(i, sides[i].From + n)); Check(step != null && tree.SpotOf(step.Value) == new TreeSpot(i, sides[i].From + n), $"line {sides[i].Line.Line}: step {n} has another place"); }
        foreach (TreeLane lane in lanes.Where(lane => !lane.Cut)) Equal(shape.At(lane.From + 4, shape.RowAt(lane.Row), new Dictionary<long, int[]>()).Key, sides[lane.Side].Line.Key, "the sign of a fork is not its line");
    }

    private static void P3TheKeysDoWhatTheDeedsSay()
    {
        P3Host host = P3Open(P3Brief); TreeHand hand = P3Hand(host); SolveTree tree = host.Tree!; var named = new List<string>(); hand.Shelve = (word, letters) => named.Add(word); hand.Clip = named.Add;
        // Nothing chosen: no key sends or asks anything but a new goal.
        foreach (string key in TreeHand.Keys.Except(["G", "Shift+G", "Shift+Left", "Shift+Right"])) { Check(hand.Key(key), key); P3Nothing(host, key + " with nothing chosen"); } Equal(hand.Deeds().Count, 0);
        Check(!hand.Key("Q") && !hand.Key("Ctrl+Z"), "a key of the window is taken");
        foreach (string kind in new[] { SolveTree.StepKey(95), "line/0", "goal/3", "stretch/2" })
        {
            tree.Choose(kind); IReadOnlyList<TreeDeed> deeds = hand.Deeds(); Check(deeds.Count > 0 && deeds.Select(one => one.Id).Distinct().Count() == deeds.Count && deeds.Where(one => one.Key != null).Select(one => one.Key).Distinct().Count() == deeds.Count(one => one.Key != null), kind + ": two things have one key");
            foreach (TreeDeed deed in deeds) { if (deed.Id != TreeHand.Branch) P3Plain(deed.Word); P3Plain(deed.Tip); Check(deed.Tip.Length > 0 && (deed.Key == null || TreeHand.Keys.Contains(deed.Key)), $"{kind}: {deed.Id} has no words, or a key that no part keeps"); }
            Check(deeds.Count(one => one.Main) <= 1, kind + ": two things for Enter");
        }
        // Enter on a step asks, and a second one is the yes once its words were seen.
        tree.Choose(95); hand.Key("Enter"); Equal(tree.Question?.Words[..3], "Go "); Equal(host.Sent.Count, 0); host.Frames(1); tree.Answer(0); host.Settle(); Equal(tree.Here, 95L); host.Settle(); P3Sent(host);
        tree.Choose(90); hand.Key("B"); Check(tree.Question?.Words.StartsWith("Open a line at step 90?", StringComparison.Ordinal) == true, tree.Question?.Words ?? "B asks nothing"); tree.Leave();
        tree.Choose("line/0"); hand.Key("T"); Equal(P3Said(host), TreeWords.CountsAlready); tree.Choose("line/118"); hand.Key("T"); Check(P3Sent(host).StartsWith("session.branch.take {\"line\":118}", StringComparison.Ordinal), "T"); host.Settle(); tree.Choose("line/118"); hand.Key("H"); Equal(P3Said(host), TreeWords.YouAreHere);
        tree.Choose("stretch/2"); hand.Key("Ctrl+C"); hand.Key("P"); hand.Key("M"); Check(named is [var word] && word.Contains("\"first\":104", StringComparison.Ordinal), string.Join(" | ", named)); Equal(P3Sent(host), "recording.convert {\"recording\":\"cycle a\",\"target\":\"source\"} | recording.play {\"recording\":\"cycle a\"}");
        named.Clear(); tree.Choose(95); hand.Key("Ctrl+C"); Check(named is [var text] && text.StartsWith("word[", StringComparison.Ordinal), "a step is not copied"); hand.Key("P"); Check(P3Sent(host).StartsWith("operation.preview", StringComparison.Ordinal), "a step is not played"); host.Said.Clear();
        hand.Key("G"); Check(tree.Field is { Key: null }, "G opens no field"); tree.Write("second ring"); tree.WriteDone("when it is home"); tree.EnterField(); Equal(P3Sent(host), "solve.goal.begin {\"name\":\"second ring\",\"done\":\"when it is home\"}"); host.Settle(); hand.Key("Shift+G"); Check(P3Sent(host).StartsWith("solve.goal.end", StringComparison.Ordinal), "Shift+G");
    }

    private static void P3AStretchByKeys()
    {
        P3Host host = P3Open(made => { for (int i = 0; i < 12; i++) made.Commit(2); }); TreeHand hand = P3Hand(host); SolveTree tree = host.Tree!; tree.Choose(5); hand.Key("Shift+Right"); hand.Key("Shift+Right"); Equal((hand.Range, tree.Chosen), ((5L, 7L), "step/7")); P3Nothing(host, "choosing steps sends something");
        Equal(hand.Deeds().Single().Id, TreeHand.Mark); Check(hand.LeaveRange() && hand.Range == null && !hand.LeaveRange(), "Escape"); tree.Choose(7); hand.Key("Shift+Left"); hand.Key("Shift+Left"); hand.Key("Enter"); host.Settle(); Equal(tree.Stretches.Select(one => (one.First, one.Last)).Single(), (5L, 7L)); P3Sent(host);
        tree.Choose(tree.Stretches[0].Key); hand.Key("Alt+Right"); host.Settle(); Equal((tree.Stretches[0].First, tree.Stretches[0].Last), (5L, 8L)); hand.Key("Alt+Shift+Right"); host.Settle(); Equal((tree.Stretches[0].First, tree.Stretches[0].Last), (6L, 8L), "the first end");
        hand.Key("Alt+Shift+Right"); host.Settle(); hand.Key("Alt+Shift+Right"); host.Settle(); P3Sent(host); hand.Key("Alt+Shift+Right"); Equal(P3Said(host), TreeWords.OverTheOther); Equal(host.Sent.Count, 0, "an end goes over the other one"); Equal((tree.Stretches[0].First, tree.Stretches[0].Last), (8L, 8L));
        hand.Key("Delete"); P3Yes(host, $"Take the mark \u201c{tree.Stretches[0].Called}\u201d away? Its steps stay."); Equal((tree.Stretches.Count, tree.Total), (0, 12L), "a step went with its mark");
        // From the start on: the start is no step and is in no stretch.
        tree.Choose(tree.Start); hand.Key("Shift+Right"); hand.Key("Shift+Right"); Equal(hand.Range, (1L, 2L));
    }

    private static void P3TheTurnsOfAStep()
    {
        P3Host host = P3Open(made => { for (int i = 0; i < 4; i++) made.Commit(6); }); host.Letters = order => [1, -2, 3, -4, 5, (int)order]; TreeHand hand = P3Hand(host); SolveTree tree = host.Tree!; tree.Choose(4); hand.Open(4); Equal(hand.OpenTurns, null); P3Settle(host); Sequence(hand.OpenTurns!, [1, -2, 3, -4, 5, 4]);
        int reads = host.Reads; P3Settle(host); Equal(host.Reads, reads, "it asks at rest"); Check(hand.Recipe == "word[+1, -2, +3, -4, +5, +4]", hand.Recipe ?? "no text"); P3Sent(host);
        hand.Inside(4, 6); Equal(P3Said(host), TreeWords.There); hand.Inside(4, 2); P3Yes(host, "Go back 4 turns inside step 4?"); Equal(P3Sent(host), "session.undo.partial {\"entry\":4,\"keep\":2}"); Equal(tree.Here, 5L, "the step back inside is no step of its own"); Equal(hand.Opened, null, "the turns of the earlier state stand");
        tree.Choose(2); hand.Open(2); P3Settle(host); hand.Inside(2, 3); Check(tree.Question == null && P3Said(host).Length > 0 && host.Sent.Count == 0, "a step that is not the last one is gone back into");
    }

    private static void P3TheRecorder()
    {
        P3Host host = P3Open(made => made.Commit(3)); TreeHand hand = P3Hand(host); P3Settle(host); Equal(hand.Capturing, null); hand.Record(); Equal(P3Sent(host), "recording.start {\"name\":\"r1\"}"); P3Settle(host); Equal(hand.Capturing, "r1");
        host.Does(() => host.Commit(2)); host.Does(() => host.Commit(2)); P3Settle(host); hand.Record(); Equal(P3Sent(host), "recording.stop {\"recording\":\"r1\"}"); P3Settle(host); Equal((hand.Capturing, host.Tree!.Stretches.Single().Name, host.Tree.Stretches[0].First, host.Tree.Stretches[0].Last), ((string?)null, "r1", 2L, 3L));
        hand.Record(); Equal(P3Sent(host), "recording.start {\"name\":\"r2\"}", "a name is given twice"); P3Settle(host); hand.Record(); host.Recordings.Add(("old one", 7)); host.Tell(); P3Settle(host); Equal(hand.Older.Single().Name, "old one");
        host.Tree.Choose(TreeHand.KeyOf(hand.Older[0])); P3Sent(host); hand.Key("P"); Equal(P3Sent(host), "recording.play {\"recording\":\"old one\"}"); int reads = host.Reads; P3Settle(host); P3Settle(host); int at = host.Reads; P3Settle(host); Equal(host.Reads, at, "it asks at rest");
    }

    private static void P3WhatAStepMovedIsAskedOnce()
    {
        P3Host host = P3Open(made => { for (int i = 0; i < 6; i++) made.Commit(3); }); TreeHand hand = P3Hand(host); SolveTree tree = host.Tree!; int Moved() => host.Asked.Count(one => one.Contains("history.moved", StringComparison.Ordinal)); var known = host.Moves; host.Moves = _ => null; P3Settle(host); Equal(Moved(), 0, "it asks with nothing chosen");
        tree.Choose(3); for (int i = 0; i < 3; i++) hand.Step(true, false, false, false); Check(Moved() == 3 && hand.Moved is { Pending: true, Stands: null }, "a pending answer is not asked again"); host.Moves = known; hand.Step(true, false, false, false); Check(hand.Moved is { Pending: false, Count: 30, Stands.Length: TreeMoved.Pieces } moved && moved.Stands[0] && moved.Stands[1] && !moved.Stands[2] && moved.Words == "moved 30 pieces: O05 12, O07 18", hand.Moved?.Words ?? "nothing");
        int asked = Moved(); for (int i = 0; i < 5; i++) hand.Step(true, false, true, true); Equal(Moved(), asked, "it asks at rest"); for (int i = 0; i < 3; i++) hand.Step(false, false, true, true); tree.Choose(4); hand.Step(true, true, true, true); Equal(Moved(), asked, "it asks while a turn moves"); Equal(hand.Moved, null, "the outline is of the step before");
        // Where these pieces are now is of this state: after another step it is asked once more. Without a choice there is none.
        hand.Step(true, false, false, false); Check(hand.Moved is { Entry: 4 }, "the step is not asked for"); host.Does(() => host.Commit()); host.Settle(); Equal(hand.Moved, null); hand.Step(true, false, false, true); hand.Step(true, false, false, false); Check(hand.Moved is { Entry: 4 }, "not asked again"); tree.Choose(null); Equal(hand.Moved, null, "an outline without a choice");
    }

    private static void P3AFinishedOrbitGoesWithItsStep()
    {
        P3Host host = P3Open(made => { for (int i = 0; i < 6; i++) made.Commit(); }); TreeHand hand = P3Hand(host); hand.Finish(4, 12); hand.Finish(4, 3); hand.Finish(4, 12); Sequence(hand.Finished[4], [3, 12]); host.Does(() => host.Back(3)); host.Settle(); Equal(hand.Finished.Count, 0, "the sign stands after an undo of its step"); host.Does(() => host.Forward(1)); host.Settle(); Equal(hand.Finished.Count, 1, "a redo does not bring it back");
        hand.Tree.Choose(4); Check(hand.Details().Any(one => one.Text == "finished orbits O03, O12") && hand.Deeds().Any(one => one.Id == TreeHand.Words), string.Join(" | ", hand.Details().Select(one => one.Text))); host.Opening = "o2"; host.Tell(); Equal(hand.Finished.Count, 0, "the sign of another solve");
    }

    private static void P3AnotherLineIsPreparedAndNotCommitted()
    {
        P3Host host = P3Open(P3Brief); TreeHand hand = P3Hand(host); SolveTree tree = host.Tree!; tree.Choose("line/0"); long here = tree.Here!.Value, order = host.Order; hand.Key("P"); Equal(P3Sent(host), "operation.preview {\"draft\":{\"history\":{\"first\":104,\"last\":117}}}"); Equal((tree.Here, host.Order, tree.CountsLine), (here, order, 0L), "a preview changes the solve");
        P3Host other = P3Open(made => { made.Commit(); made.Commit(); made.Opens(1); }); TreeHand second = P3Hand(other); foreach (TreeLine line in other.Tree!.Lines.Where(line => line.Steps == 0)) { other.Tree.Choose(line.Key); second.Key("P"); Equal(other.Sent.Count, 0, "a line without a step is prepared"); }
    }

    private static void P3FindingPlacesToo()
    {
        P3Host host = P3Open(P3Brief); TreeHand hand = P3Hand(host); hand.Places = () => [new SolveMark(5, "first ring is home", "{}", true, 96, 3, null, 12, "", "", null)]; hand.Seek("first ring"); Check(hand.Found is { All: true, Keys: ["mark/5", "goal/3"] }, string.Join(" ", hand.Found?.Keys ?? [])); foreach (string key in hand.Found!.Keys) Check(hand.RowFor(key) is { Words.Length: > 0 } row && row.Key == key, "a find has no row: " + key);
        hand.Seek("other corner"); Sequence(hand.Found!.Keys, ["line/118"]); hand.Seek(""); Equal(hand.Found, null); hand.Seek("nothing of that name"); Equal(hand.Found!.Keys.Count, 0); hand.Seek(null); Equal(hand.Filter, null); string? ran = null; hand.Runs = (row, argument) => ran = row + " " + argument; host.Tree!.Choose("mark/5"); hand.Key("Enter"); Equal(ran, "session.checkpoint.restore history:5");
    }
}
