using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// Window package P2 (docs/progress/1.0/k2-round/P2.md): what a reader found in the slider and in the commit part before they came into the window
// (piece F). The host and the row of steps are those of AdrP2Tests.cs, the part's host is AdrP2Part, and the check's AdrP2Policy.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrP2Seats() => new (string, Action)[]
    {
        ("AdrP2FTheReceiptComesAfterTheNumber", AdrP2FTheReceiptComesAfterTheNumber),
        ("AdrP2FALongBeginningIsWaitedFor", AdrP2FALongBeginningIsWaitedFor),
        ("AdrP2FAStepThatComesUnderTheHand", AdrP2FAStepThatComesUnderTheHand),
        ("AdrP2FAnotherPressIsNoWordAboutTheStep", AdrP2FAnotherPressIsNoWordAboutTheStep),
        ("AdrP2FTheCheckIsOfTheNewNumberAtOnce", AdrP2FTheCheckIsOfTheNewNumberAtOnce),
        ("AdrP2FTheLookWaitsForKeysAndAsksAgain", AdrP2FTheLookWaitsForKeysAndAsksAgain),
        ("AdrP2FAButtonThatIsOffKeepsNoKey", AdrP2FAButtonThatIsOffKeepsNoKey),
        ("AdrP2FTheQuestionEndsAtACrossing", AdrP2FTheQuestionEndsAtACrossing),
        ("AdrP2FEveryRowThatCommitsAsksForThePress", AdrP2FEveryRowThatCommitsAsksForThePress),
        ("AdrP2FARoomWithoutViewsKeepsTheRow", AdrP2FARoomWithoutViewsKeepsTheRow),
        ("AdrP2FAnotherSolveIsToldNothing", AdrP2FAnotherSolveIsToldNothing),
        ("AdrP2FNoStyleAndNoSettingTakesTheMarkAway", AdrP2FNoStyleAndNoSettingTakesTheMarkAway),
        ("AdrP2FAPieceInAPreviewHasNoCell", AdrP2FAPieceInAPreviewHasNoCell),
        ("AdrP2FTheShadowIsToldOnceAndKeptOnce", AdrP2FTheShadowIsToldOnceAndKeptOnce),
        ("AdrP2FAViewWithItsDefaultsBarsNoCommit", AdrP2FAViewWithItsDefaultsBarsNoCommit),
        ("AdrP2FALooseTurnIsNotMadeOverAnotherPreview", AdrP2FALooseTurnIsNotMadeOverAnotherPreview),
        ("AdrP2FViewsThatAreMadeAnewGetTheMark", AdrP2FViewsThatAreMadeAnewGetTheMark),
        ("AdrP2FAKeyTurnsTheCapThatIsShown", AdrP2FAKeyTurnsTheCapThatIsShown),
        ("AdrP2FATurningKeyWaitsForTheClickBeforeIt", AdrP2FATurningKeyWaitsForTheClickBeforeIt),
    };

    private static void AdrP2FTheReceiptComesAfterTheNumber()
    {
        // The session can end the work between the window's reading of its receipts and its reading of the preview. The beginning is ours all the same.
        foreach (int slow in new[] { 1, 3 }) foreach (int late in new[] { 0, 1, 2, 3 })
        {
            string where = $"slow {slow}, {late} late"; var host = new AdrP2Host { Slow = slow, Late = late }; var pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step(2); Equal(pair.Commit(AdrP2Key("Enter")), null); host.Step(12);
            Equal(host.Made.Count, 1, where + ": Commit 5/12 lets go: " + pair.Why); Sequence(host.Made.Single(), Enumerable.Range(100, 5), where);
            // Another one of the same length, from elsewhere, is never taken for it, however long the receipt takes.
            host = new AdrP2Host { Slow = slow + 2, Late = late }; pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step(2); pair.Commit(AdrP2Key("Enter")); host.Step(); host.Other(5, 12); host.Step(StepsModel.Patience + 20);
            Equal((host.Made.Count, pair.Waits), (0, false), where + ": another beginning is committed"); Check(pair.Why != null && pair.Slider is { Steps: 5 }, where + ": the other one does not stand");
        }
    }

    private static void AdrP2FALongBeginningIsWaitedFor()
    {
        // 5,000 turns are worked out for longer than the picture of a short word is waited for. Nothing says meanwhile that it lets go.
        foreach (bool own in new[] { false, true })
        {
            AdrP2Row? row = own ? new() : null; AdrP2Host host = row?.Host ?? new(); var pair = host.Pair; void Frames(int count) { if (row == null) host.Step(count); else row.Frames(count); }
            if (row == null) host.Hold(12); else row.Fill(12);
            Frames(3); host.Slow = 2 * StepsModel.Patience; pair.Move("5", AdrP2Key("Left")); Frames(2); Equal(pair.Commit(AdrP2Key("Enter")), null); Frames(StepsModel.Patience + 50); Equal((pair.Waits, pair.LetsGo, host.Made.Count), (true, false, 0), $"own {own}: given up while it is worked out: {pair.Why}");
            Check(!AdrP2Face(host).Tip.Contains("lets go by itself", StringComparison.Ordinal), "it says that it ends by itself"); Frames(StepsModel.Patience); Equal(host.Made.Count, 1, $"own {own}: {pair.Why}"); Equal(host.Made.Single().Length, 5);
        }
        // Esc ends it at any time, and the whole stays.
        var other = new AdrP2Host { Slow = int.MaxValue }; ulong whole = other.Hold(12); other.Step(3); other.Pair.Move("5", AdrP2Key("Left")); other.Step(2); other.Pair.Commit(AdrP2Key("Enter")); other.Step(900); Equal(other.Pair.Cancel(AdrP2Key("Esc")), null); other.Step(3); Equal((other.Pair.Waits, other.Working, other.Pending, other.Made.Count), (false, 0UL, whole, 0));
    }

    private static void AdrP2FAStepThatComesUnderTheHand()
    {
        // A turn is put into the row while the hand holds the slider between two stops. The slider goes, and nothing stays between two stops behind it.
        foreach (bool drags in new[] { false, true })
        {
            var (host, hand, form) = AdrP2AtTheSlider(); var pair = host.Pair; PartSize size = AdrP2Shapes[0]; PartPoint end = form.Point("stop.12", size); hand.Press(form, size, end.X, end.Y, AdrP2Hand); AdrP2Drags(hand, form, size, 11.7); host.Step();
            host.Row = new(new StepShadow(2, 4, 3, 5, 0, 1), ShadowState.Stands, 1, false, null); host.Step(2); Equal((pair.Slider, hand.Drags), ((PairSlider?)null, false));
            if (drags) AdrP2Drags(hand, form, size, 11.6); hand.Release(); host.Row = null; host.Step(4);
            Equal((pair.At, pair.Phase, pair.Refusal), (12, 0f, null), $"drags {drags}: Commit stays off"); Equal(pair.Commit(AdrP2Key("Enter")), null); host.Step(6); Equal(host.Made.Single().Length, 12);
        }
    }

    private static void AdrP2FAnotherPressIsNoWordAboutTheStep()
    {
        // A press that waited behind the loose step was refused. That says nothing of the step, which the views show and Enter makes.
        var row = new AdrP2Row(); var (host, pair) = (row.Host, row.Host.Pair); row.Fill(2); Equal(row.Model.Put(StepTurns.Of(3, 20), AdrP2Key("t")), null); row.Frames(6); host.Row = null; PairRow stands = row.Row;
        foreach (string? said in new[] { null, "the twist is in the row already" })
        {
            var alone = new AdrP2Host { Row = stands with { Refusal = said } }; alone.Hold(3); alone.Row = stands with { Refusal = said, Preview = alone.Pending }; alone.Step(4);
            Equal((alone.Pair.Refusal, AdrP2Face(alone).On), (null, true), "the button is off for another press: " + said); Equal(alone.Pair.Commit(AdrP2Key("Enter")), null); Equal(alone.Yes.Count, 1);
            // What holds the word itself does.
            alone = new AdrP2Host { Says = answer => AdrP2With(answer, "value", "verdict", "\"moves\"") }; alone.Hold(3); alone.Row = stands with { Refusal = said, Preview = alone.Pending }; alone.Step(4); Check(alone.Pair.Refusal is { } held && held != said, "a word that is held is offered");
            // And nothing is offered before it has been read.
            alone = new AdrP2Host { Dark = 2 }; alone.Hold(3); alone.Row = stands with { Refusal = said, Preview = alone.Pending }; alone.Step(); Equal(alone.Pair.Refusal, HostPreview.NotShown);
        }
    }

    private static void AdrP2FTheCheckIsOfTheNewNumberAtOnce()
    {
        var part = new AdrP2Part(); var (host, hand) = (part.Host, part.Hand); host.Hold(12); part.Step(3); Equal(AdrP2Chip(hand.Check), "Net \u00b7 passed"); int told = part.Events;
        // A key is on its way, so nothing is read: what stands now was not checked.
        host.Keys = true; host.Hold(7); part.Step(); Equal(AdrP2Chip(hand.Check), "Net \u00b7 unchecked", "the chip says of the new one what was said of the one before"); Check(part.Events > told, "the part is not told");
        part.Step(3); Equal(AdrP2Chip(hand.Check), "Net \u00b7 unchecked"); host.Keys = false; part.Step(2); Equal(AdrP2Chip(hand.Check), "Net \u00b7 passed");
        host.Keys = true; host.Gone(); part.Step(); Equal(AdrP2Chip(hand.Check), "Net \u00b7 unchecked", "nothing stands, and it passed");
    }

    private static void AdrP2FTheLookWaitsForKeysAndAsksAgain()
    {
        // Every reading of a preview ends the keys that are on their way: the solver would lose the press.
        var part = new AdrP2Part(new AdrP2Host { Keys = true }); var (host, hand) = (part.Host, part.Hand); host.Hold(12); part.Step(3); if (!hand.List.Open) hand.List.Toggle(); part.Step(4); Equal((part.Looks.Count, part.Followed), (0, 0), "a key is ended by the last look");
        Check(part.Words.Contains(CommitRows.Reading, StringComparison.Ordinal), "the list claims that nothing is told: " + part.Words); host.Keys = false; part.Step(); Equal(part.Looks.Count, 1); part.Step(5); Equal(part.Looks.Count, 1, "it is asked for at every step"); Check(hand.Look != null && !part.Words.Contains(CommitRows.Reading, StringComparison.Ordinal), part.Words);
        // While a cycle is followed the next piece waits for the keys as well.
        int before = part.Followed; host.Keys = true; part.Step(4); Equal(part.Followed, before, "a piece is followed while a key is on its way"); host.Keys = false;
        // One look that fails is no answer. It is asked for again, and not without an end.
        part = new AdrP2Part { Told = false }; part.Host.Hold(12); part.Step(3); if (!part.Hand.List.Open) part.Hand.List.Toggle(); part.Step(); int asked = part.Looks.Count; Check(asked > 0 && part.Words.Contains(CommitRows.Reading, StringComparison.Ordinal), "one failed look is said to be all: " + part.Words); part.Told = true; part.Step(); Check(part.Hand.Look != null, "it is never asked for again");
        part = new AdrP2Part { Told = false }; part.Host.Hold(12); part.Step(3); if (!part.Hand.List.Open) part.Hand.List.Toggle(); part.Step(2 * PreviewPair.Tries); Equal(part.Looks.Count, PreviewPair.Tries); Check(part.Words.Contains(CommitLook.NotTold, StringComparison.Ordinal), part.Words);
        // Another piece is another question.
        part.Chosen++; part.Told = true; part.Step(); Check(part.Hand.Look != null, "the look at another piece is not asked for");
    }

    private static void AdrP2FAButtonThatIsOffKeepsNoKey()
    {
        // Enter commits what stands. A button of the part that is off and has the keyboard would swallow it.
        foreach (string key in new[] { "Enter", "Kp Enter", "Space" }) Equal((CommitHand.Presses(key, true), CommitHand.Presses(key, false)), (true, false), key);
        foreach (string key in new[] { "Esc", "K", "Left", "Ctrl+Enter" }) Equal((CommitHand.Presses(key, true), CommitHand.Presses(key, false)), (false, false), key);
    }

    private static void AdrP2FTheQuestionEndsAtACrossing()
    {
        // The policy is of the puzzle and not of a turn, so a turn leaves the question. With Jumble on or off it is another policy's.
        var host = new AdrP2Policy(); var check = new CommitCheck(); var sent = new List<string>(); string? Send(string args) { sent.Add(args); return null; }
        check.Step(host, host.Moment, 0, _ => null); check.Press(null, Send); Check(check.Question != null, "nothing is asked"); host.State++; check.Step(host, host.Moment, 0, _ => null); Check(check.Question != null, "a turn takes the question away");
        foreach (string mode in new[] { "jumble_on", "jumble_off" }) { host.Mode = mode; check.Step(host, host.Moment, 0, _ => null); Equal((check.Question, check.Press(SolveDraft.Agrees + "strict", Send), sent.Count), (null, CommitCheck.Moved, 0), mode + ": a yes from the other side of the crossing"); check.Press(null, Send); Check(check.Question != null, mode); }
    }

    private static void AdrP2FEveryRowThatCommitsAsksForThePress()
    {
        // The palette and the menus show no picture of what stands in the views, so they give no press for a row that commits it (Presses.Commits). One
        // that the part takes for its commit and that this list does not know would be committed from there unseen.
        bool any = false;
        foreach (string row in LabRegistry().Order.Concat(new[] { CommitHand.CommitRow, CommitHand.MenuRow, CommitHand.OldRow }).Distinct())
        {
            var part = new AdrP2Part(); part.Host.Hold(3); part.Step(4); part.Hand.Run(row, null, AdrP2Key("Enter")); part.Step(2); bool makes = part.Host.Made.Count > 0;
            Check(!makes || Presses.Commits(row), row + " commits, and a palette may press it"); any |= makes;
            part = new AdrP2Part(); part.Host.Hold(3); part.Step(4); part.Hand.Run(row, null, null); part.Step(4); Equal(part.Host.Made.Count, 0, row + " commits without a press");
        }
        Check(any, "no row commits at all");
        // The older row is the same press (ShellPreview.Execute). The row that cut a beginning for the old pane can be typed, and is none.
        Check(Presses.Commits(CommitHand.OldRow) && !Presses.Commits(PreviewWords.BuildRow), "a palette may press the older row, or a typed line commits");
    }

    private static void AdrP2FARoomWithoutViewsKeepsTheRow()
    {
        // The notebook can have the whole window: no view is drawn for a while. The row, its preview and the place of the slider wait for the views to come back.
        var row = new AdrP2Row(); var (host, pair) = (row.Host, row.Host.Pair); row.Fill(12); row.Frames(4); pair.Move("5", AdrP2Key("Left")); row.Frames(3); int[] word = row.Kept.ToArray(); PairView[] both = host.Views;
        host.Views = Array.Empty<PairView>(); row.Frames(30); Equal((pair.Slider?.Steps, pair.At, host.Cleared, host.Dropped), (12, 5, 0, 0), "the preview goes with the views"); Sequence(row.Kept, word, "the row goes with the views");
        Check(pair.Commit(AdrP2Key("Enter")) != null, "Enter is taken for what nobody sees"); row.Frames(6);
        host.Views = both; row.Frames(20); Equal(host.Made.Count, 0, "a press of then commits now"); Equal((pair.At, pair.Refusal), (5, null)); Sequence(row.Kept, word, "the row comes back short"); Equal(pair.Commit(AdrP2Key("Enter")), null); row.Frames(8); Equal(host.Made.Single().Length, 5);
    }

    private static void AdrP2FAnotherSolveIsToldNothing()
    {
        // The preview goes with its solve (ShellPreview.Forget): the next one is asked for nothing, and the earlier picture leaves both views at once.
        foreach (int at in new[] { 0, 5, 12 })
        {
            var host = new AdrP2Host(); var pair = host.Pair; host.Hold(12); host.Step(3); pair.Move(at.ToString(), AdrP2Key("Left")); host.Step(3); int sent = host.Sent.Count;
            pair.Follow(new PairNow(new PairStand("", 0, 0), null, null, 0, Array.Empty<PairView>()), _ => null);
            Equal((pair.Holds, pair.Slider, pair.Picture, pair.Wish, pair.Sight.Mark, host.Sent.Count, host.Cleared), (false, null, null, PairFlags.State, PairMark.None, sent, 0), "at " + at);
            host.Reopened(); host.Step(3); Equal((pair.Holds, pair.Sight), (false, new PairSight(PairFlags.State, PairMark.None)), "the next solve shows the earlier one's preview"); Check(pair.Commit(AdrP2Key("Enter")) != null, "it is committed there"); host.Step(3); Equal(host.Made.Count, 0);
        }
    }

    private static void AdrP2FNoStyleAndNoSettingTakesTheMarkAway()
    {
        // ADR-D01.10: the mark is read in each style of the program, and the user's own colours do not hide it: neither its own on the ground, nor the ground on it.
        var styles = new StyleResolver(FileAt("data/design"), Design, Themes(), D01Motions()) { Strict = true, Report = line => throw new Exception(line) };
        foreach (ThemeFamily theme in Themes()) foreach (bool high in new[] { false, true })
        {
            TokenSet With(Dictionary<string, Oklch>? own) => new(Design, theme, "compact", 1, null, own, high);
            void Seen(TokenSet on, double least, string with)
            {
                double plain = Oklch.Contrast(on.Colour("mark.preview"), on.Colour("surface.panel")); Check(plain >= least, $"{theme.Id}, high contrast {high}, {with}: {plain:0.00}");
                foreach (string id in styles.Ids)
                {
                    StyleLook look = styles.Look(id, on);
                    foreach (string view in new[] { Parts.Global, Parts.Local }) { double at = Oklch.Contrast(look.Ink(view, "mark.preview"), look.Ink(view, "surface.panel")); Check(at >= least, $"{id} in {theme.Id}, {view}, high contrast {high}, {with}: {at:0.00}"); }
                }
            }
            Seen(With(null), 3, "as shipped");
            for (double light = 0; light <= 1; light += .05)
            {
                var ground = new Oklch(light, 0, 0);
                Seen(With(new() { ["surface.panel"] = ground }), TokenSet.LeastEdge, "own ground " + light); Seen(With(new() { ["surface.panel"] = ground, ["mark.preview"] = ground, ["state.preview"] = ground }), TokenSet.LeastEdge, "own mark on own ground " + light);
            }
        }
    }

    private static void AdrP2FAPieceInAPreviewHasNoCell()
    {
        // At the other stops a pick takes the piece that is seen there: the cell under the pointer is not the one that it has in the puzzle, and the line says so.
        var piece = new PieceInspection(4021, 17, null, false, null); Check(piece.Line.EndsWith(" · off lattice", StringComparison.Ordinal), piece.Line);
        foreach (int? cell in new int?[] { null, 117 }) { string line = (piece with { Cell = cell, InPreview = true }).Line; Check(line.EndsWith(" · in a preview", StringComparison.Ordinal) && !line.Contains("cell " + CapNaming.Cell(117), StringComparison.Ordinal), line); }
    }

    private static void AdrP2FTheShadowIsToldOnceAndKeptOnce()
    {
        foreach (int late in new[] { 0, 3 })
        {
            (K2EvHost _, K2EvWindow window) = K2EvOpen(); var row = new P1Bench { Late = () => late, LatePreview = () => late };
            string Told(int frames = 12) { for (int i = 0; i < frames; i++) { row.Frames(); window.Events.Shadow(row.Model.Row, row.Model.State); } return window.Told(); }
            Equal(Told(), "", "a row without a step tells something");
            Equal(row.Put(3, 5), null); window.Events.Shadow(row.Model.Row, ShadowState.Waits); Equal(window.Told(), "", "a shadow that no frame showed is told"); Equal(Told(), "ShadowShown@10"); Equal(Told(), "", "it is told in each frame");
            Equal(row.Model.Keep(P1Press), null); Equal(Told(), "ShadowKept@10", $"kept, {late} late"); Equal(Told(), "");
            // Another turn in its place, and an Esc: nothing was kept.
            row.Put(3, 1); Equal(Told(), "ShadowShown@10"); row.Put(3, 10); Equal(Told(), "ShadowShown@10", "another loose step"); Check(row.Model.Drop(), "nothing to drop"); Equal(Told(), "", "a step that was dropped is kept");
            Equal(window.All.Select(one => one.Id).Distinct().Count(), window.All.Count, "two events have one name");
            // The next solve begins with nothing of it, and the end of these events tells nothing.
            row.Put(3, 5); Equal(Told(), "ShadowShown@10"); window.Events.End(); row.Model.Keep(P1Press); Equal(Told(), "", "a solve that was left is told");
        }
        // A turn alone that is made is the puzzle's news and no kept step.
        (K2EvHost _, K2EvWindow made) = K2EvOpen(); var bench = new P1Bench(); void Say() { for (int i = 0; i < 12; i++) { bench.Frames(); made.Events.Shadow(bench.Model.Row, bench.Model.State); } }
        bench.Put(3, 5); Say(); bench.Put(3, 5); Say(); Equal((made.Told(), bench.Made.Count), ("ShadowShown@10", 1));
    }

    private static void AdrP2FAViewWithItsDefaultsBarsNoCommit()
    {
        // The two views as the window makes them (ShellPreview.Hides): Local draws the surroundings of one cap, and Global is whole, with a filter that hides too. What a
        // filter leaves out of the preview is told beside its view and bars nothing; a whole turn is 3,094 pieces.
        byte[] moved = Enumerable.Range(0, 177_120).Select(piece => (byte)(piece < 3_094 ? 1 : 0)).ToArray();
        FocusLayers Layers(int cycles, bool focus) { var layers = new FocusLayers(); for (int i = 0; i < cycles; i++) layers.Cycle(); if (focus) { layers.AddPredicate("orbit.33", "O33", Numeral.Of(100)); Check(layers.Focus("orbit.33"), "no focus"); } return layers; }
        foreach (var (what, global, hidden) in new (string, FocusLayers?, long)[] { ("no layers yet", null, 0), ("as it opens", new FocusLayers(), 0), ("dimmed", Layers(1, true), 0), ("hidden", Layers(2, true), 3_094 - 40) })
        {
            var host = new AdrP2Host { Views = new[] { PairView.Global(global, piece => piece < 40 || piece > 100_000, moved, null), PairView.Local(new FocusLayers(), null, moved, null) } }; var pair = host.Pair; host.Hold(12); host.Step(4);
            Equal((pair.Refusal, CommitFace.Of(pair, "").On), ((string?)null, true), what); Equal(pair.Hidden[0].Line, HiddenEffect.Line(hidden, false), what); Check(pair.Hidden[0].Line != null == hidden > 0, what + ": it is hidden in silence");
            foreach (string stop in new[] { "5", "end" }) { pair.Move(stop, AdrP2Key("x")); host.Step(4); Equal(pair.Refusal, null, what + ", at " + stop); }
            Equal(pair.Commit(AdrP2Key("Enter")), null); host.Step(4); Equal(host.Made.Count, 1, what + ": nothing is made");
        }
        // What is no whole view says so: Local alone, or no view at all.
        foreach (PairView[] views in new[] { new[] { PairView.Local(null, null, moved, null) }, Array.Empty<PairView>() }) { var host = new AdrP2Host { Views = views }; host.Hold(12); host.Step(4); Equal(host.Pair.Refusal, PreviewPair.PartsOnly); }
    }

    private static void AdrP2FALooseTurnIsNotMadeOverAnotherPreview()
    {
        // The row is empty and a preview stands that is not the row's: a repair, an entry of the history, the word of a program.
        foreach (string kind in new[] { "repair", "typed", "script" })
        {
            var row = new AdrP2Row(); var (host, pair) = (row.Host, row.Host.Pair); host.Hold(12, kind); row.Frames(4); Equal(host.Sight, new PairSight(PairFlags.After, PairMark.Preview), kind);
            Equal(row.Model.Put(StepTurns.Of(3, 20), AdrP2Key("t")), null); pair.Follow(pair.Now with { Row = row.Row }, host.Result);
            // At once both views are to draw the puzzle as it stands with the turn over it. Nobody can make the turn before they do.
            Equal((pair.Wish, pair.Aside), (PairFlags.State, true), kind); Check(pair.Commit(AdrP2Key("Enter")) != null, "a turn is made under the picture of another word"); Equal(pair.Refusal, StepsModel.Early);
            row.Frames(6); Equal((host.Sight, pair.Picks, pair.Slider), (new PairSight(PairFlags.State, PairMark.Preview), PairPicks.Piece, (PairSlider?)null), kind); Equal((row.Model.State, pair.Refusal, pair.Button), (ShadowState.Stands, (string?)null, "Commit")); Equal(pair.Said, PreviewWords.None); Check(pair.Hidden.All(view => view.Line == null), "it speaks of the other word");
            // Esc drops the loose turn, and the other preview comes back. It has to be seen again before it can be committed.
            Equal(pair.Cancel(AdrP2Key("Esc")), null); pair.Follow(pair.Now with { Row = row.Row }, host.Result); Equal((pair.Wish, pair.Aside), (PairFlags.After, false)); Check(pair.Refusal != null, "a picture of before counts"); row.Frames(6); Equal((host.Sight.Flags, pair.Slider?.Steps, host.Made.Count), (PairFlags.After, 12, 0), kind);
            // The same while a hand leads a grip, and not over the preview of the row itself.
            pair.Follow(pair.Now with { Row = row.Row with { Led = true } }, host.Result); Equal((pair.Wish, pair.Sight.Mark), (PairFlags.State, PairMark.Preview), kind + ", led"); Check(pair.Commit(AdrP2Key("Enter")) != null && host.Made.Count == 0, "the other word is committed under the hand");
            pair.Follow(pair.Now with { Row = row.Row }, host.Result); Equal(pair.Wish, PairFlags.After);
        }
        var own = new AdrP2Row(); own.Fill(2); own.Frames(4); PreviewPair its = own.Host.Pair; its.Follow(its.Now with { Row = own.Row with { Led = true } }, own.Host.Result); Equal((its.Wish, its.Aside), (PairFlags.After, false), "the kept steps leave the views");
    }

    // Never: a preview stands in a view without its mark. In the program the mark went with each change of the room.
    private static void AdrP2FViewsThatAreMadeAnewGetTheMark()
    {
        var views = new MarkedViews();
        object global = new(), local = new(), other = new();
        Check(views.Anew(global, local, PairMark.Preview), "views that nobody marked");
        views.Marked(global, local, PairMark.Preview);
        Check(!views.Anew(global, local, PairMark.Preview), "the same two views are not dressed again in each step");
        Check(views.Anew(other, local, PairMark.Preview), "another room has a new Global");
        Check(views.Anew(global, other, PairMark.Preview), "a part that opens makes Local anew");
        Check(views.Anew(global, null, PairMark.Preview), "Local is hidden");
        // The frame dresses the views as soon as it has made them, and they have no pane then.
        views.Marked(other, local, PairMark.None);
        Check(views.Anew(other, local, PairMark.Preview), "the views were marked with nothing while they had no pane");
    }

    private static void AdrP2FAKeyTurnsTheCapThatIsShown()
    {
        // Nothing is chosen in a new solve: the cap that Local shows, without grips, and after a turn the one that was turned, with them.
        var cap = new TurnCap(); cap.Open(4); Equal(cap.Of(null, 4), (TurnCap.First, (string?)null)); Equal(cap.Shown(null, 4), null);
        cap.Turned(7, 4); Equal((cap.Of(null, 4).Cap, cap.Shown(null, 4)), ((int?)7, (int?)7));
        // A click that hit nothing, or that was lost, means no cap any more: never the one turned last, without a word.
        Equal(cap.Of(null, 5), ((int?)null, TurnCap.None)); Equal(cap.Shown(null, 5), null); Equal(cap.Of(null, 4).Cap, 7);
        // The chosen sticker's cell, and after a click beside it none.
        var chosen = new ChosenCap(50, 9_000, 20); Equal((cap.Of(chosen, 5).Cap, cap.Shown(chosen, 5)), ((int?)20, (int?)20)); cap.Turned(20, 5); Equal(cap.Of(null, 6), ((int?)null, TurnCap.None));
        // Between a commit and the host's word on its new place it is where it was last; another sticker without a place has none.
        Equal(cap.Of(chosen, 6).Cap, 20); Equal(cap.Of(chosen with { Cell = null }, 6).Cap, 20); Equal(cap.Of(chosen with { Cell = 31 }, 6).Cap, 31); Equal(cap.Of(chosen with { Cell = null }, 6).Cap, 31);
        Equal(cap.Of(new ChosenCap(51, 9_100, null), 6), ((int?)null, TurnCap.None));
        // One that the picture has on its way is in no cell, and the cell where it was before is not meant.
        cap.Of(chosen, 6); Equal(cap.Of(chosen with { Cell = null, Hidden = true }, 6), ((int?)null, TurnCap.OnItsWay)); Equal(cap.Shown(chosen with { Cell = null, Hidden = true }, 6), null); Equal(cap.Of(chosen with { Cell = null }, 6).Cap, null);
        cap.Open(9); Equal(cap.Of(null, 9).Cap, TurnCap.First);
    }

    private static void AdrP2FATurningKeyWaitsForTheClickBeforeIt()
    {
        // Click, J, Shift+Equal, fast: the turn is of the cap that was clicked, and what was pressed after it stays behind it.
        var sent = new List<string>(); void Send(MotionKey key) => sent.Add(key.Chord + (key.Pressed ? "" : " up"));
        var queue = new MotionQueue { Clicking = true }; var turn = new MotionKey("KeyJ", "KeyJ", true, false, 1) { OfClick = 3 };
        Check(queue.TryQueue(turn, .1), "the key does not wait for the click"); Check(queue.TryQueue(new MotionKey("Equal", "Shift+Equal", true, false, 2) { Own = new OwnPress("Shift+Equal", new Binding("Shift+Equal", "", "draft.append", null, null), default) }, .1), "a later press goes first");
        queue.Drain(Send); Equal(sent.Count, 0); queue.Clicking = false; queue.Drain(Send); Sequence(sent, new[] { "KeyJ", "Shift+Equal" });
        // Without a click on its way nothing waits.
        Check(!new MotionQueue().TryQueue(new MotionKey("KeyJ", "KeyJ", true, false, 1) { Own = new OwnPress("KeyJ", new Binding("KeyJ", "", "x", null, null), default) }, .1), "every key waits");
    }
}
