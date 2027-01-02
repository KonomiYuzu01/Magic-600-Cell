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

    private static IEnumerable<(string Name, Action Run)> AdrP2Slider() => new (string, Action)[]
    {
        ("AdrP2DTurnsMoveWithTheHandAlone", AdrP2DTurnsMoveWithTheHandAlone),
        ("AdrP2DNothingIsCommittedBetweenTwoTurns", AdrP2DNothingIsCommittedBetweenTwoTurns),
        ("AdrP2DAPickBetweenTwoTurnsIsAPiece", AdrP2DAPickBetweenTwoTurnsIsAPiece),
        ("AdrP2DTheFlipEndsWithTheHand", AdrP2DTheFlipEndsWithTheHand),
        ("AdrP2DAWordWithTwoEndsHasNothingBetween", AdrP2DAWordWithTwoEndsHasNothingBetween),
        ("AdrP2DARepairSaysThatItIsWhole", AdrP2DARepairSaysThatItIsWhole),
        ("AdrP2DTheRowsMoveTheOneSlider", AdrP2DTheRowsMoveTheOneSlider),
        ("AdrP2DTheKeysOfTheSlider", AdrP2DTheKeysOfTheSlider),
        ("AdrP2DAPreviewNeverStandsWithoutASlider", AdrP2DAPreviewNeverStandsWithoutASlider),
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

    // ----- the slider -----

    // A hand at the slider of a word, in the round shape and in the line.
    private static readonly PartSize[] AdrP2Shapes = { new(230, 230), new(260, 40) };
    private static UserEvent AdrP2Hand => UserEvent.Click("stops");
    private static (AdrP2Host Host, StopsHand Hand, IPartForm Form) AdrP2AtTheSlider(int turns = 12, string kind = "typed", bool menu = false)
    {
        var host = new AdrP2Host(menu); host.Hold(turns, kind); host.Step(3); return (host, new StopsHand(host.Pair), new StopsShape(Stops.Ways(host.Pair.Slider!.Value)));
    }
    // The pointer at a place between two stops, in turns.
    private static void AdrP2Drags(StopsHand hand, IPartForm form, PartSize size, double place)
    {
        PartPoint from = form.Point(StopsShape.Stop((int)Math.Floor(place)), size), to = form.Point(StopsShape.Stop((int)Math.Ceiling(place)), size); float part = (float)(place - Math.Floor(place));
        hand.Drag(form, size, from.X + (to.X - from.X) * part, from.Y + (to.Y - from.Y) * part, AdrP2Hand);
    }

    private static void AdrP2DTurnsMoveWithTheHandAlone()
    {
        foreach (PartSize size in AdrP2Shapes)
        {
            var (host, hand, form) = AdrP2AtTheSlider(); var pair = host.Pair; ulong id = host.Pending; string where = size + ": ";
            // A press on a stop goes there at once, and holds the grip.
            PartPoint five = form.Point("stop.5", size); Check(hand.Press(form, size, five.X, five.Y, AdrP2Hand), where + "a stop takes no press"); Equal((pair.At, pair.Picture, pair.Phase, hand.Drags), (5, (id, 5), 0f, true), where + "a press");
            // With the hand the next turn goes as far as the hand is, and the slider stands at the stop that is next to it.
            foreach (double place in new[] { 5.3, 5.8, 6.4, 3.25, 0.25, 11.6 })
            {
                AdrP2Drags(hand, form, size, place); host.Dress(); Equal((pair.At, pair.Picture), ((int)Math.Round(place), (id, (int)place)), where + place); Check(Math.Abs(pair.Phase - (place - (int)place)) < .02, $"{where}{place} is drawn as {pair.Phase}");
                Check(Math.Abs(hand.Share - place / 12) < .01, where + "the grip is not where the hand is"); Equal(host.Sight, new PairSight(PairFlags.After, PairMark.Preview), where + "a turn on its way is a preview");
            }
            // Let go, it stands at a stop, and no turn goes on by itself.
            hand.Release(); Equal((pair.At, pair.Picture, pair.Phase, hand.Drags), (12, (id, 12), 0f, false), where + "let go"); host.Step(3); Equal(pair.Refusal, null, where + "the whole that stands again cannot be committed");
            AdrP2Drags(hand, form, size, 4.5); Equal((pair.At, pair.Phase), (12, 0f), where + "the pointer moves the slider and holds nothing");
            // A key and the wheel go from stop to stop.
            hand.Wheel(false, UserEvent.Click("wheel")); Equal((pair.At, pair.Phase), (11, 0f)); pair.Move("back", AdrP2Key("Left")); Equal((pair.At, pair.Phase), (10, 0f)); hand.Wheel(true, UserEvent.Click("wheel")); Equal((pair.At, pair.Phase), (11, 0f));
            // In the middle nothing is pressed, and a press where the slider stands says nothing.
            PartPoint hub = form.Point(StopsShape.Hub, size), here = form.Point("stop.11", size); Check(!hand.Press(form, size, hub.X, hub.Y, AdrP2Hand) && !hand.Drags, where + "the middle is a stop"); hand.Press(form, size, here.X, here.Y, AdrP2Hand); Equal((pair.At, pair.Why), (11, null), where + "a press on the grip"); hand.Release();
            // The preview that the hand held is gone: what comes in its place is not dragged on.
            hand.Press(form, size, five.X, five.Y, AdrP2Hand); host.Hold(7); host.Step(3); AdrP2Drags(hand, form, size, 3.5); Equal((pair.At, pair.Phase, hand.Drags), (7, 0f, false), where + "another preview is dragged");
            Equal(host.Ledger.Unasked.Count, 0);
        }
    }

    private static void AdrP2DNothingIsCommittedBetweenTwoTurns()
    {
        foreach (double place in new[] { 0.3, 4.7, 5.4, 11.7 })
        {
            var (host, hand, form) = AdrP2AtTheSlider(); var pair = host.Pair; PartSize size = AdrP2Shapes[0]; PartPoint end = form.Point("stop.12", size); hand.Press(form, size, end.X, end.Y, AdrP2Hand); AdrP2Drags(hand, form, size, place);
            // At once, and after frames that show the turn on its way: the views show no word that the button could name.
            for (int i = 0; i < 3; i++) { Equal((pair.Refusal, AdrP2Face(host).On), (PreviewPair.HandOn, false), $"{place}, {i}"); Equal(pair.Commit(AdrP2Key("Enter")), PreviewPair.HandOn); host.Step(2); }
            Equal((host.Sent.Count, host.Made.Count), (0, 0), place + ": something is asked for"); hand.Release(); host.Step(3); int turns = (int)Math.Round(place); if (turns == 0) { Equal(pair.Refusal, RepairPreview.AtTheStart); continue; }
            Equal(pair.Commit(AdrP2Key("Enter")), null, place.ToString()); host.Step(6); Sequence(host.Made.Single(), Enumerable.Range(100, turns), place + ": another word than the one at the stop");
        }
        // A beginning that waits is let go by the hand, also where the hand stays next to the same stop.
        var (late, holds, at) = AdrP2AtTheSlider(); late.Pair.Move("5", AdrP2Key("Left")); late.Step(2); late.Slow = 3; Equal(late.Pair.Commit(AdrP2Key("Enter")), null); PartPoint stop = at.Point("stop.5", AdrP2Shapes[0]); holds.Press(at, AdrP2Shapes[0], stop.X, stop.Y, AdrP2Hand);
        AdrP2Drags(holds, at, AdrP2Shapes[0], 5.2); Equal((late.Pair.Waits, late.Pair.Why), (false, PreviewPair.LetGo)); holds.Release(); late.Step(12); Equal(late.Made.Count, 0, "the commit goes on behind the hand");
    }

    private static void AdrP2DAPickBetweenTwoTurnsIsAPiece()
    {
        // Between "before" and the first turn the views show the preview and no more the first picture of it: no place is taken there.
        var (host, hand, form) = AdrP2AtTheSlider(); var pair = host.Pair; PartSize size = AdrP2Shapes[0]; PartPoint start = form.Point("stop.0", size); hand.Press(form, size, start.X, start.Y, AdrP2Hand); host.Dress(); Equal((pair.At, pair.Picks), (0, PairPicks.Place));
        AdrP2Drags(hand, form, size, .3); host.Dress(); Equal((pair.At, pair.Picks, pair.Picked(7, 9)), (0, PairPicks.Piece, (7, null)), "a place is taken while a turn is on its way"); Equal(hand.Word, "Turn 1"); hand.Release(); host.Dress(); Equal((pair.Picks, hand.Word), (PairPicks.Place, "Before"));
    }

    private static void AdrP2DTheFlipEndsWithTheHand()
    {
        foreach (string ends in new[] { "the key", "the focus", "the preview", "another preview", "the turn" })
        {
            var (host, hand, _) = AdrP2AtTheSlider(); var pair = host.Pair; Equal(hand.Run(PreviewFlips.Row, null, AdrP2Key("K")), null, ends); Equal((pair.Flipped, host.Sight.Flags, hand.Word), (true, PairFlags.Before, "Before"), ends);
            // The key repeats while it is down.
            hand.Run(PreviewFlips.Row, null, AdrP2Key("K")); Equal(pair.Flipped, true, ends + ": a repeat of the key");
            switch (ends) { case "the key": hand.LetGo(StopsHand.ByKey); break; case "the focus": hand.Lost(); break; case "the preview": host.Gone(); break; case "another preview": host.Hold(7); break; default: host.Turned(); host.Adopt(); break; }
            host.Step(2); host.Dress(); Equal((pair.Flipped && ends != "the turn", host.Flags["Global"] == PairFlags.Before, host.Flags["Local"] == PairFlags.Before), (false, false, false), ends + ": the views stay at the other end");
            // The key is still down: the one that came by then is not turned over by it.
            if (ends == "another preview") { hand.Run(PreviewFlips.Row, null, AdrP2Key("K")); Equal(pair.Flipped, false, "a key that was held for another preview turns this one over"); hand.LetGo(StopsHand.ByKey); hand.Run(PreviewFlips.Row, null, AdrP2Key("K")); Equal(pair.Flipped, true); }
        }
        // Two hold it: it ends with the last one. One that never held it ends nothing.
        var (both, two, _) = AdrP2AtTheSlider(); two.Hold(StopsHand.ByPart, AdrP2Hand); two.LetGo(StopsHand.ByKey); Equal(both.Pair.Flipped, true); two.Hold(StopsHand.ByKey, AdrP2Key("K")); two.LetGo(StopsHand.ByPart); Equal(both.Pair.Flipped, true, "the key is still down"); two.LetGo(StopsHand.ByKey); Equal(both.Pair.Flipped, false);
        // Without a key the row holds it until it runs again. Nothing stands: it says so and holds nothing.
        two.Run(PreviewFlips.Row, null, UserEvent.Click("palette")); Equal(both.Pair.Flipped, true); two.Run(PreviewFlips.Row, null, UserEvent.Click("palette")); Equal(both.Pair.Flipped, false); two.Run(PreviewFlips.Row, "on", UserEvent.Click("palette")); two.Run(PreviewFlips.Row, "off", UserEvent.Click("palette")); Equal(both.Pair.Flipped, false);
        var none = new AdrP2Host(); var idle = new StopsHand(none.Pair); Equal((idle.Reason(PreviewFlips.Row, null), idle.Run(PreviewFlips.Row, null, AdrP2Key("K"))), (PreviewFlips.NoPreview, PreviewFlips.NoPreview)); none.Hold(3); none.Step(2); Equal(none.Pair.Flipped, false);
    }

    private static void AdrP2DAWordWithTwoEndsHasNothingBetween()
    {
        foreach (PartSize size in AdrP2Shapes)
        {
            var (host, hand, form) = AdrP2AtTheSlider(1000, "scramble"); var pair = host.Pair; PartPoint end = form.Point("stop.1", size); hand.Press(form, size, end.X, end.Y, AdrP2Hand); Equal((pair.At, hand.Drags), (1000, true));
            for (int i = 0; i <= 40; i++) { AdrP2Drags(hand, form, size, i / 40d); host.Dress(); Check(pair.At is 0 or 1000 && pair.Phase == 0 && pair.Picture == null, $"{size}, {i}: a turn of the scramble is drawn ({pair.At}, {pair.Phase})"); Check(hand.Word is "Before" or "After" && hand.Number == "", hand.Number + " " + hand.Word); }
            hand.Release(); hand.Wheel(false, AdrP2Hand); Equal(pair.At, 0); hand.Wheel(true, AdrP2Hand); Equal(pair.At, 1000);
            foreach (int stop in new[] { 0, 1000 }) Check(hand.Tip(stop)!.Contains(PreviewPair.TwoEndsOnly[1..], StringComparison.Ordinal), "nothing says why it has no stops: " + hand.Tip(stop));
        }
    }

    private static void AdrP2DARepairSaysThatItIsWhole()
    {
        var (host, hand, _) = AdrP2AtTheSlider(12, "repair", true); Equal((hand.Tip(0), hand.Tip(12)), ("Before", "After")); Check(hand.Tip(5)!.StartsWith("Turn 5 of 12", StringComparison.Ordinal) && hand.Tip(5)!.Contains(RepairPreview.WholeRepair[1..], StringComparison.Ordinal), hand.Tip(5)!);
        // Its stops can be looked at, and none of them committed.
        foreach (int stop in Enumerable.Range(1, 11)) { Equal(host.Pair.Move(stop.ToString(), AdrP2Hand), null); host.Step(2); Equal((host.Pair.Refusal, host.Pair.Commit(AdrP2Key("Enter"))), (RepairPreview.WholeRepair, RepairPreview.WholeRepair)); } Equal(host.Sent.Count, 0);
        var (_, typed, _) = AdrP2AtTheSlider(); Equal(typed.Tip(5), "Turn 5 of 12"); Equal(typed.Tip(null), null);
    }

    private static void AdrP2DTheRowsMoveTheOneSlider()
    {
        var (host, hand, _) = AdrP2AtTheSlider(); var pair = host.Pair; UserEvent asked = UserEvent.Click("palette");
        foreach (string row in new[] { StopsHand.ScrubRow, PreviewFlips.Row, "preview.side.before", "preview.side.after", "preview.side.next", "preview.side.both" }) Check(StopsHand.Handles(row), row); Check(!StopsHand.Handles("operation.execute") && !StopsHand.Handles("preview.side.third"), "another row goes to the slider");
        foreach (var (row, argument, at) in new[] { ("preview.side.before", null, 0), ("preview.side.next", null, 12), ("preview.side.next", null, 0), ("preview.side.after", null, 12), (StopsHand.ScrubRow, "start", 0), (StopsHand.ScrubRow, "forward", 1), (StopsHand.ScrubRow, "7", 7), ("preview.side.next", null, 0), (StopsHand.ScrubRow, "end", 12), (StopsHand.ScrubRow, "back", 11) })
        { Equal((hand.Reason(row, argument), hand.Run(row, argument, asked)), ((string?)null, (string?)null), row); Equal(pair.At, at, row + " " + argument); }
        Equal((hand.Run("preview.side.both", null, asked), pair.At), (PreviewPair.ThirdNotThere, 11)); Check(hand.Reason(StopsHand.ScrubRow, "sideways") != null && hand.Run(StopsHand.ScrubRow, "sideways", asked) != null && pair.At == 11, "a word that names no stop");
        // No row moves it by itself, and without a preview each says so.
        Equal((hand.Run(StopsHand.ScrubRow, "start", null), pair.At), (RepairPreview.NeedsSolver, 11)); var idle = new StopsHand(new AdrP2Host().Pair); foreach (string row in new[] { StopsHand.ScrubRow, "preview.side.before", "preview.side.next" }) Equal(idle.Reason(row, "back"), RepairPreview.NoPreview, row);
    }

    private static void AdrP2DTheKeysOfTheSlider()
    {
        var (registry, _, _) = K2HooksData(); Keymap keys = Keymap.Load(FileAt("data/design/keymap.json"), registry); string[] stands = { "preview", "global" };
        foreach (var (key, argument, at) in new[] { ("Left", "back", 11), ("Home", "start", 0), ("Right", "forward", 1), ("End", "end", 12) })
        {
            Binding? to = keys.Resolve(key, stands); Equal((to?.Command, to?.Argument, string.IsNullOrEmpty(to?.Label)), (StopsHand.ScrubRow, argument, false), key); Equal(StopsHand.KeyOf(key), argument, key + " does something else with the keyboard on the slider"); Check(keys.Resolve(key, new[] { "global" })?.Command != StopsHand.ScrubRow, key + " moves a preview that does not stand");
            var (host, hand, _) = AdrP2AtTheSlider(); if (key is "Right" or "End") host.Pair.Move("start", AdrP2Key("Home")); Equal(hand.Run(to!.Command, to.Argument, AdrP2Key(key)), null, key); Equal(host.Pair.At, at, key);
        }
    }

    // Each style, each room, each size of the window, and every part that the solver may have in front: the slider is seen, or it is brought.
    private static void AdrP2DAPreviewNeverStandsWithoutASlider()
    {
        PlainStyle style = K0PlainStyle(); int seen = 0, lines = 0, brought = 0;
        foreach (var (name, plans) in K0Styles().Append((PlainStyle.Id, K0PlainPlans()))) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var size in K0Windows) foreach (bool focus in new[] { false, true })
        {
            FloorPlan plan = plans.Of(room, jumble); if (focus) plan = plans.Focus(plan); PlanWindow window = K0Window(size); Places places = plans.Lay(plans.Fit(plan, window), window, style); string where = $"{name}, {room}, Jumble {jumble}, {size}, focus {focus}";
            Seating Made() { var made = new Seating { InSight = part => part == Parts.Commit }; foreach (PartKind part in Parts.All.Where(part => part.Id != Parts.Further)) made.Put(part.Id, part.Seat); made.Take(places); return made; }
            // What stands in the seats of the slider and of the commit can be in front of them.
            foreach (string front in new[] { Parts.Stops, Parts.Commit }.SelectMany(part => Made().Of(part) is { Drawer: false } seat ? seat.Parts : new[] { part }).Distinct())
            {
                Seating seating = Made(); var place = new SliderPlace(); bool was = seating.Of(front) is { Drawer: false }; if (was) seating.Show(front); seen++;
                if (was) Check(seating.Shows(front), $"{where}: {front} cannot be brought to the front while a preview stands");
                if (place.Brings(("o2", 1), places, seating.Shows) is { } part) { brought++; Check(seating.Show(part), $"{where}, {front}: {part} does not come"); }
                string? by = SliderPlace.Of(seating.Shows); Check(by != null, $"{where}, {front} in front: no slider is seen"); if (by == Parts.Commit) lines++;
                // Once for each preview and each layout: what the solver closes then stays closed.
                place.Brings(("o2", 1), places, _ => false); Equal(place.Brings(("o2", 1), places, _ => false), null, where + ": it comes again and again"); Equal(place.Brings(("o2", 2), places, _ => false), Parts.Commit); Equal(place.Brings(("o3", 2), places, _ => false), Parts.Commit, "another solve counts from the start again"); Equal(place.Brings(("o3", 2), new object(), _ => false), Parts.Commit); Equal(place.Brings(null, places, _ => false), null);
            }
        }
        Check(seen > 300 && lines > 50, $"{seen} windows, {lines} with the line, {brought} brought");
    }
}
