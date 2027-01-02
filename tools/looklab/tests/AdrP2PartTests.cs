using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// Window package P2 (docs/progress/1.0/k2-round/P2.md): what a reader found in the pair, and the two controls of it, the slider (piece D) and the
// commit part (piece E). The host and the row of steps are those of AdrP2Tests.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrP2Repairs() => new (string, Action)[]
    {
        ("AdrP2FixABeginningIsKnownByItsNumber", AdrP2FixABeginningIsKnownByItsNumber),
        ("AdrP2FixAnotherBeginningIsNotOurs", AdrP2FixAnotherBeginningIsNotOurs),
        ("AdrP2FixALooseStepOfAHeldRow", AdrP2FixALooseStepOfAHeldRow),
        ("AdrP2FixAReplacedOneLeavesNothingBehind", AdrP2FixAReplacedOneLeavesNothingBehind),
        ("AdrP2FixAPressDoesNotWaitForever", AdrP2FixAPressDoesNotWaitForever),
        ("AdrP2FixARefusedTurnBesideAPreview", AdrP2FixARefusedTurnBesideAPreview),
        ("AdrP2FixALayerThatCannotBeJudged", AdrP2FixALayerThatCannotBeJudged),
    };

    // ----- what the reader found -----

    private static void AdrP2FixABeginningIsKnownByItsNumber()
    {
        // The host names no origin of the word, so its beginning names none either: it is ours by the number in the receipt of its own build.
        foreach (bool menu in new[] { false, true })
            foreach (int slow in new[] { 0, 3 })
            {
                string where = $"Jumble {menu}, {slow} steps: "; var host = new AdrP2Host(menu) { Slow = slow, Unnamed = true }; var pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step(2);
                Equal(pair.Commit(AdrP2Key("Enter")), null, where); host.Step(12); Equal(pair.Why, null, where); Sequence(host.Made.Single(), Enumerable.Range(100, 5), where);
                // Let go once it stands it is still five of twelve, and the button says so.
                host = new AdrP2Host(menu) { Slow = slow, Unnamed = true }; pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step(2); host.Confirms = false; pair.Commit(AdrP2Key("Enter")); host.Step(6); pair.Flip(true); pair.Flip(false); host.Confirms = true; host.Step(4);
                Equal((pair.Waits, pair.Button, pair.Slider, host.Made.Count), (false, "Commit 5/12", new PairSlider(5, 5, true, 12), 0), where);
                // The beginning of a beginning is one of the whole word, as the host writes it.
                foreach (bool unnamed in new[] { false, true })
                {
                    host = new AdrP2Host(menu) { Slow = slow, Unnamed = unnamed }; pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("8", AdrP2Key("Left")); host.Step(); host.Confirms = false; pair.Commit(AdrP2Key("Enter")); host.Step(6); pair.Move("3", AdrP2Key("Left")); host.Confirms = true; host.Step(3);
                    Equal((pair.Button, pair.Slider), ("Commit 3/12", new PairSlider(3, 8, true, 12)), where); Equal(pair.Commit(AdrP2Key("Enter")), null); host.Step(12); Sequence(host.Made.Single(), new[] { 100, 101, 102 }, where + "of a beginning");
                }
            }
        // The row's own: what stays in it stays, and what was made is made once.
        foreach (int slow in new[] { 0, 3 })
        {
            var row = new AdrP2Row(); row.Host.Unnamed = true; int[] word = row.Fill(12); row.Host.Slow = slow; row.Host.Pair.Move("5", AdrP2Key("Left")); row.Frames(2); Equal(row.Host.Pair.Commit(AdrP2Key("Enter")), null); row.Frames(12);
            Equal(row.Host.Pair.Why, null); Sequence(row.Host.Made.Single(), word[..5]); Sequence(row.Kept, word[5..]);
        }
    }

    private static void AdrP2FixAnotherBeginningIsNotOurs()
    {
        // Five of twelve from elsewhere, under a number of its own: it looks like ours, and it has other turns.
        foreach (int slow in new[] { 0, 3 }) foreach (int steps in new[] { 0, 1, 4 })
        {
            var host = new AdrP2Host { Slow = slow }; var pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step(2); host.Confirms = false; pair.Commit(AdrP2Key("Enter")); host.Step(steps); host.Other(5, 12); host.Confirms = true; host.Step(12);
            Equal((host.Made.Count, pair.Waits), (0, false), $"slow {slow}, {steps}: another beginning is committed"); Check(pair.Why != null, "nobody says that the press came to nothing");
        }
    }

    private static void AdrP2FixALooseStepOfAHeldRow()
    {
        // The kept steps and the loose one are one word, and a closed layer holds it: the button does not offer it.
        var row = new AdrP2Row(); var (host, pair) = (row.Host, row.Host.Pair); row.Fill(2);
        host.Says = answer => AdrP2With(AdrP2With(answer, "effect", "touched", "[{\"layer\":{\"record\":\"lock/1\",\"version\":3},\"name\":\"Cross\",\"step\":null,\"pieces\":[7],\"more\":0}]"), "value", "verdict", "\"moves\"");
        Equal(row.Model.Put(StepTurns.Of(3, 20), AdrP2Key("t")), null); row.Frames(6); Equal(row.Model.State, ShadowState.Stands);
        Equal((pair.Refusal, AdrP2Face(host).On), ("the closed layer Cross holds what it moves", false)); Equal(pair.Commit(AdrP2Key("Enter")), "the closed layer Cross holds what it moves"); row.Frames(4); Equal((host.Made.Count, row.Kept.Length), (0, 2));
        // Free again, and the button is there.
        host.Says = null; Equal(pair.Cancel(AdrP2Key("Esc")), null); row.Frames(6); Equal(row.Model.Put(StepTurns.Of(3, 20), AdrP2Key("t")), null); row.Frames(6); Equal((pair.Refusal, AdrP2Face(host).On), (null, true));
    }

    private static void AdrP2FixAReplacedOneLeavesNothingBehind()
    {
        // Another preview takes the place while a beginning waits: it is a good one, and a press commits it.
        foreach (int slow in new[] { 0, 3 }) foreach (int steps in new[] { 0, 1, 4 })
        {
            var host = new AdrP2Host { Slow = slow }; var pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step(2); host.Confirms = false; pair.Commit(AdrP2Key("Enter")); host.Step(steps); host.Hold(7); host.Confirms = true; host.Step(12);
            Equal((pair.Refusal, pair.Slider), (null, new PairSlider(7, 7, true, 7)), $"slow {slow}, {steps}: a good preview is refused"); Equal(pair.Commit(AdrP2Key("Enter")), null); Equal(host.Made.Single().Length, 7);
        }
    }

    private static void AdrP2FixAPressDoesNotWaitForever()
    {
        // As long as the row waits for its own picture, and no longer: minutes after the press nobody means it any more.
        foreach (string how in new[] { "one view has it", "no frame is seen", "it is worked out" })
        {
            var host = new AdrP2Host { Slow = how == "it is worked out" ? int.MaxValue : 0 }; var pair = host.Pair; ulong whole = host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step(2);
            if (how == "no frame is seen") host.Confirms = false; if (how == "one view has it") host.Takes = false; if (how == "one view has it") { host.Takes = true; pair.Commit(AdrP2Key("Enter")); host.Takes = false; } else pair.Commit(AdrP2Key("Enter"));
            Check(AdrP2Face(host).Tip.Contains("lets go by itself", StringComparison.Ordinal), how + ": the button does not say that the wait ends: " + AdrP2Face(host).Tip);
            host.Step(StepsModel.Patience - 2); Equal(pair.Waits, true, how + ": it ends too early"); host.Step(4); Equal((pair.Waits, pair.Why), (false, PreviewPair.TooLate), how); Check(AdrP2Face(host).Lines.Any(line => line.Text == PreviewPair.TooLate), how + ": the part does not say it");
            (host.Confirms, host.Takes) = (true, true); host.Step(20); Equal(host.Made.Count, 0, how + ": committed long after the press");
            // The next press is for what stands then.
            if (how == "it is worked out") { Equal((host.Pending, pair.Slider), (whole, new PairSlider(5, 12, true, 12))); host.Slow = 0; } Equal(pair.Commit(AdrP2Key("Enter")), null, how); host.Step(6); Sequence(host.Made.Single(), Enumerable.Range(100, 5), how);
        }
    }

    private static void AdrP2FixARefusedTurnBesideAPreview()
    {
        PairStand at = new("o2", 2, 4); string answer = AdrP2With(K2P4Real("cut", "result"), "effect", "touched", AdrP2Touched);
        CommandReceipt turn = AdrP2No("The layer Ring is closed and holds piece 12, which this would move.");
        // A turn that is refused beside the preview has its own line, and the pieces that hold the preview back stay outlined.
        var held = new HeldPiece(); held.Take(answer, at, at, 4, true); int all = held.Reasons.Count; Check(held.Take(turn, at, 4), "the refusal is not taken"); Equal(held.Reasons.Count, all + 1); Check(held.Holds(12) && held.Holds(7) && held.Holds(9), "a held piece of the preview is dimmed"); Equal(held.Reasons[0].Layer, "Ring", "the newest is not the first");
        // The next refused turn takes the place of that one alone.
        held.Take(AdrP2No("The layer Ring is closed and holds piece 13, which this would move."), at, 4); Equal((held.Reasons.Count, held.Holds(12), held.Holds(13), held.Holds(7)), (all + 1, false, true, true));
        // An edit of the row: a preview that is not the row's keeps its reasons, the turn's line goes.
        held = new HeldPiece(); held.Take(answer, at, at, 4, false); held.Take(turn, at, 4); held.Follow(at with { Edition = 5 }, 4); Equal((held.Reasons.Count, held.Holds(12), held.Holds(7)), (all, false, true), "an edit of the row clears another preview's reasons");
        held.Follow(at with { Edition = 6 }, 4); Equal(held.Reasons.Count, all); held.Follow(at with { Edition = 6, Revision = 3 }, 4); Equal(held.Reasons.Count, 0, "a turn keeps them"); held.Take(answer, at, at with { Edition = 9 }, 4, false); Equal(held.Reasons.Count, all, "an edit meanwhile"); held.Follow(at with { Edition = 9 }, 5); Equal(held.Reasons.Count, 0, "another preview keeps them");
        // The row's own goes with the row.
        held = new HeldPiece(); held.Take(answer, at, at, 4, true); held.Follow(at with { Edition = 5 }, 4); Equal(held.Reasons.Count, 0, "the row's own stays over a change of the row");
    }

    private static void AdrP2FixALayerThatCannotBeJudged()
    {
        PairStand at = new("o2", 2, 4); PairSight shown = new(PairFlags.After, PairMark.Preview); var moved = new byte[CorePlaces.Pieces]; moved[3] = 1;
        // Nobody knows which pieces it holds, so none is dimmed as if it did not matter.
        var held = new HeldPiece(); Check(held.Take(AdrP2With(K2P4Real("cut", "result"), "effect", "touched", "[{\"layer\":{\"record\":\"lock/1\",\"version\":3},\"name\":\"Cross\",\"step\":null,\"pieces\":[],\"more\":0,\"unjudged\":\"its group is gone\"}]"), at, at, 4, true), "it is not taken");
        Equal((held.Unnamed, PairDim.Over((InactiveMode.Normal, null), shown, moved, held)), (true, (InactiveMode.Normal, (bool[]?)null)));
        // A turn that a layer refuses for more pieces than it names: the preview does not move them, and they are held all the same.
        held = new HeldPiece(); held.Take(AdrP2No("The layer Cross is closed and holds 12 pieces that this would move, the first of them piece 7."), at, 4); Equal(PairDim.Over((InactiveMode.Normal, null), shown, moved, held).Mode, InactiveMode.Normal, "pieces that are held and not named are dimmed");
    }
}
