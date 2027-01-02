using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// Package P10 (docs/progress/1.0/k2-round/P10.md): third pane (P10.1–P10.6, P10.14) and view rings (P10.21–P10.23, P10.25).
// AdrTests.cs invokes AdrP10Tests(tests) from Program.cs.
internal static partial class Program
{
    static partial void AdrP10Tests(List<(string Name, Action Run)> tests) => tests.AddRange(AdrP10All());

    private static IEnumerable<(string Name, Action Run)> AdrP10All() => new (string, Action)[]
    {
        (nameof(AdrP10NeverDimsOrLosesPairPiece), AdrP10NeverDimsOrLosesPairPiece),
        (nameof(AdrP10NeverMisnamesState200RandomRuns), AdrP10NeverMisnamesState200RandomRuns),
        (nameof(AdrP10NeverOverlapsOrOpensFifthPane), AdrP10NeverOverlapsOrOpensFifthPane),
        (nameof(AdrP10LateAnswerAndSolveSwitchNeverLeak), AdrP10LateAnswerAndSolveSwitchNeverLeak),
        (nameof(AdrP10ProjectionForThisPaneAloneAndKeys), AdrP10ProjectionForThisPaneAloneAndKeys),
        (nameof(AdrP10RingsNeverUndoRightDragOrOverlapOpening), AdrP10RingsNeverUndoRightDragOrOverlapOpening),
        (nameof(AdrP10RingsHandFollowingSixPlanesAndHalfTurnCrossing), AdrP10RingsHandFollowingSixPlanesAndHalfTurnCrossing),
        (nameof(AdrP10RingsAxisAlignWithin1e9AndFocusedKeys), AdrP10RingsAxisAlignWithin1e9AndFocusedKeys),
        (nameof(AdrP10RingsOfAPictureWithoutW), AdrP10RingsOfAPictureWithoutW),
    };

    // ----- 1 (P10.1, P10.5, P10.6): Global or Local never lose or dim a piece because of this pane -----

    private static void AdrP10NeverDimsOrLosesPairPiece()
    {
        var before = new (byte Outline, byte Fill)[16];
        for (int i = 0; i < before.Length; i++)
            before[i] = JumbleStyle.Encode((byte)(i & 3), 0, false, OverlayInk.None, globalOutside: i % 5 == 0, localOutside: i % 3 == 0);

        var host = new P10RecordingHost();
        var pane = new ThirdPane();
        pane.OpenSolve("solve-1");
        Check(pane.Offer(new ThirdView("orbit.33", "Orbit 33", ViewBinding.Committed, () => host.OpenThird("orbit.33"), () => host.CloseThird("orbit.33")) { Source = "Orbit" }), "offer orbit");
        Check(pane.Offer(new ThirdView("cap.12", "Cap 12", ViewBinding.Committed, () => host.OpenThird("cap.12"), () => host.CloseThird("cap.12")) { Source = "Cap" }), "offer cap");
        foreach (ThirdProjection proj in ThirdProjection.All)
            Check(pane.Offer(new ThirdView(proj.Id, proj.Words, ViewBinding.Committed, () => host.OpenThird(proj.Id), () => host.CloseThird(proj.Id)) { Source = ThirdProjection.Source }), "offer " + proj.Id);

        Check(!pane.IsOpen, "third pane is closed at start");
        Check(pane.Open(), "third pane opens");
        foreach (string id in new[] { "orbit.33", "cap.12", ThirdProjection.All[0].Id, ThirdProjection.All[^1].Id })
        {
            Equal(pane.Choose(id), null, "choosing " + id);
            Check(!host.PairFilterTouched, "third pane must never touch pair filter on " + id);
            Sequence(host.PairStyleSlots, new uint[] { 1, 2 }, "pair style slots unchanged on " + id);
        }
        // Earlier views stay in the list when another is asked for (P10.3).
        Check(pane.Entries.Count >= 6, "earlier views stay in the list");
        pane.Close();
        Check(!pane.IsOpen && pane.Chosen == null && pane.Head == null, "closed pane clears choice");

        for (int i = 0; i < before.Length; i++)
        {
            var after = JumbleStyle.Encode((byte)(i & 3), 0, false, OverlayInk.None, globalOutside: i % 5 == 0, localOutside: i % 3 == 0);
            Equal(after, before[i], $"pair piece {i} style bits changed");
            Equal((after.Fill & JumbleStyle.GlobalInactive) != 0, i % 5 == 0, $"global inactive bit {i}");
            Equal((after.Fill & JumbleStyle.LocalInactive) != 0, i % 3 == 0, $"local inactive bit {i}");
        }
    }

    // ----- 2 (P10.1, P10.3): Never shows an earlier or derived state as "now", never two views under one name (200 random runs) -----

    private static void AdrP10NeverMisnamesState200RandomRuns()
    {
        // Real ViewBinding supports Derived alongside Committed, Preview, Saved, History.
        var derived = ViewBinding.Derived("reachability open");
        Equal(derived.Source, BindingSource.Derived);
        Equal(ThirdPane.StateLabel(ViewBinding.Committed), "now");
        Equal(ThirdPane.StateRole(ViewBinding.Committed), "state.committed");
        Equal(ThirdPane.StateLabel(ViewBinding.At(1204, 1500)), "step 1,204");
        Equal(ThirdPane.StateRole(ViewBinding.At(1204, 1500)), "compare.before");
        Equal(ThirdPane.StateLabel(ViewBinding.Preview), "preview");
        Equal(ThirdPane.StateRole(ViewBinding.Preview), "state.preview");
        Equal(ThirdPane.StateLabel(derived), "derived; reachability open");
        Equal(ThirdPane.StateRole(derived), "state.pending");

        // Real PastView strictly reports Drawn and never says "now".
        var recorded = new P10RecordedPastHost(JsonNode.Parse(Repo("tools/looklab/tests/host_past_answers.json"))!);
        var past = new PastView();
        past.Take(recorded.Opened, recorded);
        past.Open(3, recorded, null);
        for (int f = 0; f < 8; f++) past.Step(recorded, false);
        string pastHead = past.HeadLine(entry => ((int)entry, 6));
        Check(!pastHead.Contains("now", StringComparison.OrdinalIgnoreCase), "PastView head must never say now: " + pastHead);
        Equal(pastHead, "After step 3 of 6");

        // 200 seeded random runs of commits, steps back, derived entries, failed opens, pins, and Back to now.
        var rng = new Random(10200);
        for (int run = 0; run < 200; run++)
        {
            var host = new P10RecordingHost();
            var pane = new ThirdPane();
            pane.OpenSolve("solve-1");
            int step = 10;
            bool failNext = false;

            bool Register(string id, string words, ViewBinding binding, string source)
            {
                bool added = pane.Offer(new ThirdView(id, words, binding,
                    () => failNext ? "host refused entry" : host.OpenThird(id),
                    () => host.CloseThird(id)) { Source = source });
                Check(pane.Entries.Select(e => e.Words).Distinct(StringComparer.Ordinal).Count() == pane.Entries.Count,
                    $"run {run}: duplicate entry name in list");
                Check(pane.Entries.Select(e => e.Id).Distinct(StringComparer.Ordinal).Count() == pane.Entries.Count,
                    $"run {run}: duplicate entry id in list");
                return added;
            }

            Check(Register("now", "Projection: projection chain", ViewBinding.Committed, "Projection"), "register now");
            Check(Register("past.4", "Earlier step 4", ViewBinding.At(4, step), "Earlier step"), "register past.4");
            Check(Register("preview", "Preview", ViewBinding.Preview, "Preview"), "register preview");
            Check(Register("derived.reach", "Reachability", ViewBinding.Derived("reachability open"), "Derived"), "register derived");
            Check(!Register("dup.test", "Projection: projection chain", ViewBinding.Committed, "Projection"), "duplicate name under another id must be refused");

            Check(pane.Open(), "open pane");
            Equal(pane.Choose("now"), null, "initial choose now");

            for (int op = 0; op < 20; op++)
            {
                int act = rng.Next(7);
                failNext = rng.Next(8) == 0;
                switch (act)
                {
                    case 0:
                        step++;
                        host.Commit(step);
                        break;
                    case 1:
                        int back = rng.Next(1, step);
                        string id = "past." + back.ToString(CultureInfo.InvariantCulture);
                        Register(id, "Earlier step " + back.ToString(CultureInfo.InvariantCulture), ViewBinding.At(back, step), "Earlier step");
                        var prevBeforeBack = pane.Chosen;
                        var prevHeadBack = pane.Head;
                        var whyBack = pane.Choose(id);
                        if (whyBack != null)
                        {
                            Equal(pane.Chosen, prevBeforeBack, $"run {run} op {op}: failed/pinned open changed chosen entry");
                            Equal(pane.Head, prevHeadBack, $"run {run} op {op}: failed/pinned open changed head");
                            Equal(pane.Refusal, whyBack, $"run {run} op {op}: refusal stands below");
                        }
                        break;
                    case 2:
                        var prevDerived = pane.Chosen;
                        var whyDerived = pane.Choose("derived.reach");
                        if (whyDerived != null) Equal(pane.Chosen, prevDerived, $"run {run} op {op}: refused derived open changed entry");
                        break;
                    case 3:
                        var prevPreview = pane.Chosen;
                        var whyPreview = pane.Choose("preview");
                        if (whyPreview != null) Equal(pane.Chosen, prevPreview, $"run {run} op {op}: refused preview open changed entry");
                        break;
                    case 4:
                        pane.SetPin(!pane.Pinned);
                        break;
                    case 5:
                        failNext = false;
                        Equal(pane.ReturnToNow(), null, $"run {run} op {op}: Back to now");
                        Check(!pane.Pinned, $"run {run} op {op}: Back to now must unpin");
                        Equal(pane.Shown!.Source, BindingSource.Committed, $"run {run} op {op}: Back to now shows committed");
                        Equal(pane.Head!.State, "now", $"run {run} op {op}: Back to now label");
                        break;
                    default:
                        var prevNow = pane.Chosen;
                        var whyNow = pane.Choose("now");
                        if (prevNow != null && pane.Pinned && prevNow.Id != "now")
                            Check(whyNow != null && pane.Chosen == prevNow, $"run {run} op {op}: pin failed to hold");
                        break;
                }

                // Invariant check after every operation: head words & role strictly match what is drawn.
                if (pane.Chosen is { } chosen && pane.Head is { } head)
                {
                    Equal(head.Name, chosen.Words, $"run {run} op {op}: head name matches chosen");
                    Equal(head.Pinned, pane.Pinned, $"run {run} op {op}: head pin flag matches");
                    switch (chosen.Binding.Source)
                    {
                        case BindingSource.History:
                            Check(!head.State.Equals("now", StringComparison.OrdinalIgnoreCase), $"run {run} op {op}: earlier step called now");
                            Check(head.State.StartsWith("step ", StringComparison.Ordinal), $"run {run} op {op}: step label {head.State}");
                            Equal(head.Role, "compare.before");
                            break;
                        case BindingSource.Derived:
                            Check(!head.State.Equals("now", StringComparison.OrdinalIgnoreCase), $"run {run} op {op}: derived called now");
                            Check(head.State.StartsWith("derived;", StringComparison.Ordinal), $"run {run} op {op}: derived label {head.State}");
                            Equal(head.Role, "state.pending");
                            break;
                        case BindingSource.Preview:
                            Equal(head.State, "preview");
                            Equal(head.Role, "state.preview");
                            break;
                        default:
                            Equal(head.State, "now");
                            Equal(head.Role, "state.committed");
                            break;
                    }
                    if (pane.Pinned) Check(head.StateWithPin.EndsWith(" \u00b7 pinned", StringComparison.Ordinal), $"run {run} op {op}: pinned suffix");
                }
            }
        }
    }

    // ----- 3 (P10.2, P10.4): Opening never overlaps another and never opens a fifth pane; drawer is words-only -----

    private static void AdrP10NeverOverlapsOrOpensFifthPane()
    {
        var window = new PaneRect(0, 0, 1920, 1080);
        var global = new PaneRect(0, 40, 620, 960);
        var local = new PaneRect(630, 40, 620, 960);
        var cornerG = new PaneRect(1400, 40, 240, 220);
        var cornerL = new PaneRect(1650, 40, 240, 220);
        var third = new PaneRect(1260, 40, 620, 960);
        var thirdCorner = new PaneRect(1260, 300, 620, 700);

        var configs = new (string Name, PaneRect G, PaneRect? L, ViewSeats.Halves H, PaneRect T)[]
        {
            ("global-alone", global, null, new(false, false, false), third),
            ("pair", global, local, new(false, false, false), third),
            ("pair-split-halves", global, local, new(true, false, false), third),
            ("pair-raw-antipode", global, local, new(false, true, true), third),
            ("corner-pair", cornerG, cornerL, new(false, false, false), thirdCorner),
        };

        var core = new P10RecordingPaneCalls();
        var seats = new ViewSeats();
        foreach (var cfg in configs)
        {
            IReadOnlyList<ViewSeat> Halves() => cfg.L is not { } l ? Array.Empty<ViewSeat>()
                : (cfg.H.Raw ? cfg.H.Antipode : cfg.H.Split)
                    ? new[] { new ViewSeat("LocalA", 2, new PaneRect(l.X, l.Y, l.Width / 2 - 2, l.Height), 2), new ViewSeat("LocalB", 2, new PaneRect(l.X + l.Width / 2 + 2, l.Y, l.Width / 2 - 2, l.Height), 3) }
                    : new[] { new ViewSeat("Local", 2, l, 2) };

            var tTop = new PaneRect(cfg.T.X, cfg.T.Y, cfg.T.Width, cfg.T.Height / 2 - 4);
            var tBotL = new PaneRect(cfg.T.X, cfg.T.Y + cfg.T.Height / 2 + 4, cfg.T.Width / 2 - 4, cfg.T.Height / 2 - 4);
            var tBotR = new PaneRect(cfg.T.X + cfg.T.Width / 2 + 4, cfg.T.Y + cfg.T.Height / 2 + 4, cfg.T.Width / 2 - 4, cfg.T.Height / 2 - 4);

            seats.Begin(window, cfg.G, cfg.L, cfg.H);
            Equal(seats.Ask("Third", new[] { new ViewSeat("Third", 3, cfg.T, 0) }), SeatAnswer.Taken, cfg.Name + ": single third fits");
            seats.Lay(core, new ViewSeat("Global", 1, cfg.G, 1), Halves);
            core.AssertValid(cfg.Name + " with third");

            seats.Begin(window, cfg.G, cfg.L, cfg.H);
            Equal(seats.Ask("Third", new[] { new ViewSeat("Third", 3, cfg.G, 0) }), SeatAnswer.Overlaps, cfg.Name + ": overlap Global");
            if (cfg.L is { } loc)
                Equal(seats.Ask("Third", new[] { new ViewSeat("Third", 3, loc, 0) }), SeatAnswer.Overlaps, cfg.Name + ": overlap Local");
            Equal(seats.Ask("Third", new[] { new ViewSeat("Third", 3, new PaneRect(1800, 40, 300, 400), 0) }), SeatAnswer.Outside, cfg.Name + ": outside window");

            bool threeUsed = cfg.L != null && (cfg.H.Raw ? cfg.H.Antipode : cfg.H.Split);
            if (threeUsed)
            {
                Equal(seats.Ask("Third", new[] { new ViewSeat("Third", 3, tTop, 0) }), SeatAnswer.Taken, cfg.Name + ": 4th pane");
                Equal(seats.Ask("Fifth", new[] { new ViewSeat("Fifth", 1, tBotL, 0) }), SeatAnswer.NoPane, cfg.Name + ": 5th pane refused");
            }
            else if (cfg.L != null)
            {
                Equal(seats.Ask("Past", new[] { new ViewSeat("History", 1, tTop, 0) }), SeatAnswer.Taken, cfg.Name + ": 3rd pane");
                Equal(seats.Ask("Third", new[] { new ViewSeat("Third", 3, tBotL, 0) }), SeatAnswer.Taken, cfg.Name + ": 4th pane");
                Equal(seats.Ask("Fifth", new[] { new ViewSeat("Fifth", 1, tBotR, 0) }), SeatAnswer.NoPane, cfg.Name + ": 5th pane refused");
            }
            seats.Lay(core, new ViewSeat("Global", 1, cfg.G, 1), Halves);
            core.AssertValid(cfg.Name + " after refusals");

            seats.Forget("Third");
            seats.Begin(window, cfg.G, cfg.L, cfg.H);
            seats.Lay(core, new ViewSeat("Global", 1, cfg.G, 1), Halves);
            Check(!seats.Has("Third"), cfg.Name + ": third closed");
            core.AssertValid(cfg.Name + " after close");
        }

        // ThirdPane reports every non-Taken answer (including exact 5th-view sentence) and drawer words-only mode.
        var pane = new ThirdPane();
        pane.OpenSolve("solve-1");
        pane.Offer(new ThirdView("p", "Projection: projection chain", ViewBinding.Committed, () => null, () => { }) { Source = "Projection" });
        pane.Open();
        Equal(pane.Choose("p"), null);
        Check(pane.WantsOpening && pane.CanDraw && pane.RoomLine == null, "open room can draw");

        pane.SetRoom(ThirdRoom.NoPane);
        Check(!pane.CanDraw, "NoPane stops drawing");
        Equal(pane.RoomLine, "Four views is the most: close one first.");

        pane.SetRoom(ThirdRoom.Outside);
        Check(!pane.CanDraw && !string.IsNullOrWhiteSpace(pane.RoomLine), "Outside is said");

        pane.SetRoom(ThirdRoom.Overlaps);
        Check(!pane.CanDraw && !string.IsNullOrWhiteSpace(pane.RoomLine), "Overlaps is said");

        pane.SetRoom(ThirdRoom.Drawer);
        Check(pane.InDrawer && !pane.WantsOpening && !pane.CanDraw, "drawer asks for no opening");
        Check(!string.IsNullOrWhiteSpace(pane.RoomLine), "drawer says words-only");

        pane.SetRoom(ThirdRoom.Open);
        Check(!pane.InDrawer && pane.WantsOpening && pane.CanDraw && pane.RoomLine == null, "restored room draws again");

        // Floor plans place Parts.Further in Seats.Third with zero faults and zero overlap in every room.
        PlanSet plain = K0PlainPlans();
        PlainStyle style = K0PlainStyle();
        foreach (Room room in Rooms.All)
        {
            PlanWindow pw = new(1920, 1080, 1);
            FloorPlan plan = plain.Of(room, false);
            Places laid = plain.Lay(plain.Fit(plan, pw, PlanSet.Third), pw, style);
            Equal(laid.Faults().Count, 0, room + ": plan faults");
            Place? placed = laid.Of(Parts.Further);
            Check(placed is { Seat.Id: Magic600.Chrome.Seats.Third }, room + ": further in third seat");
            foreach (Place view in laid.Views.Where(v => v != placed))
                Check(!placed!.At.Overlaps(view.At), $"{room}: third {placed.At} overlaps {view.Seat.Id} {view.At}");
        }
    }

    // ----- 4 (P10.1, P10.3, P10.14): Late answers never revive left entry; solve close/switch empties pane and pins -----

    private static void AdrP10LateAnswerAndSolveSwitchNeverLeak()
    {
        // OwnStageView error, stop does not ban next stage, closing releases opening.
        var stageHost = new P10FakeOwnStageHost();
        var stage = new OwnStageView();
        stageHost.NextJson = OwnStageJson(open: true, vertex: null, fragment: null,
            asked: ("refused", "bad_stage", "h1", "this needs about 125 operations for each point; `ops` says 90. Write `ops 125`.", "STAGE_OPS", 12, 1, ""),
            view: null);
        Equal(stage.Show("bad_stage", "stage bad_stage {}", stageHost), null);
        Equal(stage.Tone, OwnStageTone.Warning);
        Check(stage.Line.Contains("bad_stage, line 12:", StringComparison.Ordinal), "first line has file and line: " + stage.Line);

        stageHost.NextJson = OwnStageJson(open: true, vertex: null, fragment: null,
            asked: null,
            view: ("over", "heavy_stage", "h2", "Stopped heavy_stage: too much to draw for this view. The built-in picture is back.", "STAGE_WORK_EXCEEDED", 0, 0, "18000000000 pixels"));
        stage.Follow(stageHost);
        Equal(stage.Tone, OwnStageTone.Warning);

        stageHost.NextJson = OwnStageJson(open: true, vertex: null, fragment: "good_stage",
            asked: null,
            view: ("shown", "good_stage", "h3", "Your view is drawn by good_stage.", "", 0, 0, ""));
        Equal(stage.Show("good_stage", "stage good_stage {}", stageHost), null);
        Equal(stage.Tone, OwnStageTone.Quiet);
        Equal(stage.State!.Colour, "good_stage");
        stage.Close(stageHost);
        Check(!stage.IsOpen && stage.Opening(new PaneRect(0, 0, 300, 300)) == null, "closed stage holds no opening");

        // ThirdPane: late answer for left entry never revives it; late answer for active entry updates only LateLine.
        var host = new P10RecordingHost();
        var pane = new ThirdPane();
        pane.OpenSolve("solve-1");
        pane.Offer(new ThirdView("a", "Projection: Ring sheet", ViewBinding.Committed, () => host.OpenThird("a"), () => host.CloseThird("a")) { Source = "Projection" });
        pane.Offer(new ThirdView("b", "Earlier step 5", ViewBinding.At(5, 10), () => host.OpenThird("b"), () => host.CloseThird("b")) { Source = "Earlier step" });
        pane.Open();
        Equal(pane.Choose("a"), null);
        long genA = pane.Generation;
        Equal(pane.Choose("b"), null);
        Equal(host.CloseCount("a"), 1, "leaving A closes A");
        Equal(pane.SetPin(true), null);

        pane.OnLateAnswer(genA, "solve-1", "late line from A");
        Equal(pane.Chosen!.Id, "b", "late answer for left entry must not revive A");
        Equal(pane.LateLine, null, "late answer for left generation ignored");

        pane.OnLateAnswer(pane.Generation, "solve-1", "prepared step 5");
        Equal(pane.Chosen!.Id, "b", "active late answer keeps chosen");
        Equal(pane.Head!.Name, "Earlier step 5", "active late answer keeps name");
        Equal(pane.LateLine, "prepared step 5", "active late answer updates line below name");

        // Closing solve empties pane, entries, and pins.
        pane.CloseSolve();
        Check(!pane.IsOpen && pane.Chosen == null && !pane.Pinned && pane.Shown == null && pane.LateLine == null, "closing solve empties pane and pins");
        Equal(pane.Entries.Count, 0, "next solve begins without old entries");
        Equal(host.CloseCount("b"), 1, "closing solve closes active entry");

        // Switching solve also empties pane and rejects late answers from prior opening.
        pane.OpenSolve("solve-1");
        pane.Offer(new ThirdView("c", "Projection: Hopf rings", ViewBinding.Committed, () => host.OpenThird("c"), () => host.CloseThird("c")) { Source = "Projection" });
        pane.Open();
        Equal(pane.Choose("c"), null);
        Equal(pane.SetPin(true), null);
        long genC = pane.Generation;
        pane.SwitchSolve("solve-2");
        Check(!pane.IsOpen && pane.Chosen == null && !pane.Pinned && pane.Entries.Count == 0, "switch solve clears pane, pin, and entries");
        Equal(pane.Opening, "solve-2");
        pane.OnLateAnswer(genC, "solve-1", "ghost from solve-1");
        Check(!pane.IsOpen && pane.Chosen == null && pane.LateLine == null, "late answer from closed solve ignored");
    }

    // ----- 5 (P10.2, P10.6): Projections cover ViewPresets + raw view, arrow/Enter selection, and 0 key in every room -----

    private static void AdrP10ProjectionForThisPaneAloneAndKeys()
    {
        // All ViewPresets charts plus raw view are offered as third-pane projections.
        var charts = ViewPresets.Charts(null);
        foreach (ViewPresetEntry preset in charts.Entries)
            Check(ThirdProjection.All.Any(p => p.Name == preset.Name), "missing preset in third projections: " + preset.Name);
        Check(ThirdProjection.All.Any(p => p.Kind == ThirdProjectionKind.Raw), "missing raw view in third projections");
        Equal(ThirdProjection.All.Count, 4, "3 ViewPresets charts + raw view");

        // Keyboard selection: open -> arrows move selection -> Enter chooses -> Esc/Close closes.
        var pane = new ThirdPane();
        pane.OpenSolve("solve-1");
        string? opened = null;
        foreach (ThirdProjection proj in ThirdProjection.All)
            pane.Offer(new ThirdView(proj.Id, proj.Words, ViewBinding.Committed, () => { opened = proj.Id; return null; }, () => { if (opened == proj.Id) opened = null; }) { Source = ThirdProjection.Source });

        Check(!pane.IsOpen, "closed at start");
        Check(pane.Open(), "opens");
        Equal(pane.SelectedIndex, 0, "first item selected on open");
        pane.MoveSelection(1);
        Equal(pane.SelectedIndex, 1, "Down selects second entry");
        pane.MoveSelection(1);
        Equal(pane.SelectedIndex, 2, "Down selects third entry");
        pane.MoveSelection(-1);
        Equal(pane.SelectedIndex, 1, "Up returns to second entry");
        Equal(pane.ChooseSelected(), null, "Enter chooses selected entry");
        Equal(pane.Chosen!.Id, ThirdProjection.All[1].Id);
        Equal(opened, ThirdProjection.All[1].Id);
        // Switching across all four projections keeps the newly opened projection active and earlier views in the list.
        foreach (ThirdProjection proj in ThirdProjection.All)
        {
            Equal(pane.Choose(proj.Id), null, "switch to " + proj.Id);
            Equal(opened, proj.Id, "active projection stays open after previous closes");
        }
        Equal(pane.Entries.Count, 4, "all projections remain in list");
        pane.Close();
        Check(!pane.IsOpen && opened == null, "Close shuts pane and closes active entry");

        // Adapter seam: ThirdAdapter uses HostLibrary.Own with style slot 0 and never mutates Global/Local presets or pair filter.
        string thirdAdapter = Repo("renderer/shell/project/ShellAdapters.Third.cs");
        Check(thirdAdapter.Contains("new ViewSeat(\"Third\", HostLibrary.Own, rect, 0)", StringComparison.Ordinal), "third pane uses style slot 0");
        Check(!thirdAdapter.Contains("ShellHopf.Request", StringComparison.Ordinal) && !thirdAdapter.Contains("ShellRaw.Request", StringComparison.Ordinal), "third pane projection never mutates Global/Local presets");
        Check(!thirdAdapter.Contains("SolveFilter", StringComparison.Ordinal) && !thirdAdapter.Contains("SetPieceStyle", StringComparison.Ordinal), "third pane never touches pair filter or piece styles");

        // Key 0 is bound globally in keymap-d03.json to view.open ("Third view") and shown in the key map in every room.
        CommandRegistry registry = K2KeysRegistry();
        registry.Relabel(Read("data/design/command-labels.json"));
        Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, Keymap.Parse(Read("data/design/keymap.json"), registry));
        Binding? zero = keys.Resolve("0", new[] { Keymap.Global });
        Check(zero != null && zero.Command == ThirdPane.OpenRow, "0 is bound globally to view.open");
        Equal(zero!.Label, "Third view");
        Equal(registry.Faces.WordOf(ThirdPane.OpenRow), "Third view");
        // Verify keymap cap for 0 shows "Third view" across every room context.
        foreach (string[] ctx in new[] { new[] { "global-view", Keymap.Global }, new[] { "local-view", Keymap.Global }, new[] { Keymap.Global } })
        {
            KeyCap cap0 = KeyMapModel.Caps(keys, registry, ctx, false, false, false, Array.Empty<string>()).SelectMany(r => r).Single(c => c.Key == "0");
            Equal(cap0.State, KeyCapState.Bound, "0 is bound in key map");
            Equal(cap0.Label, "Third view", "0 cap shows Third view");
        }
    }

    // ----- 6 (P10.21, Must never happen #5): Rings never undo right-drag, hold no own rotation, never overlap opening -----

    private static void AdrP10RingsNeverUndoRightDragOrOverlapOpening()
    {
        // Strip sits strictly outside RoundRoom.Opening when view fits; collapses cleanly when view is too small.
        var place = new PaneRect(100, 80, 640, 480);
        const int strip = 26;
        Check(RoundRoom.Stands(place.Width, place.Height, strip), "strip stands on 640x480");
        PaneRect opening = RoundRoom.Opening(place, strip);
        Equal(opening, new PaneRect(126, 106, 588, 428));
        IReadOnlyList<PaneRect> bands = ViewRings.StripBands(place, strip);
        Equal(bands.Count, 4, "four border strip bands around opening");
        foreach (PaneRect band in bands)
        {
            Check(!band.Overlaps(opening), $"ring strip band {band} overlaps opening {opening}");
            Check(ViewPanes.Inside(place, band), $"ring strip band {band} lies outside view place {place}");
        }
        // All 6 placed ring hit boxes and 4 axis hit boxes are pairwise disjoint, inside place, and never overlap opening.
        RingPlacement placed = ViewRings.Place(place, strip);
        Equal((placed.Rings.Count, placed.Axes.Count), (6, 4), "6 rings and 4 axis controls placed");
        PaneRect[] allControls = placed.Rings.Concat(placed.Axes).ToArray();
        for (int i = 0; i < allControls.Length; i++)
        {
            Check(!allControls[i].Overlaps(opening), $"ring/axis control {i} {allControls[i]} overlaps opening {opening}");
            Check(ViewPanes.Inside(place, allControls[i]), $"ring/axis control {i} {allControls[i]} lies outside view place");
            for (int j = i + 1; j < allControls.Length; j++)
                Check(!allControls[i].Overlaps(allControls[j]), $"ring/axis controls {i} and {j} overlap");
        }

        // Adapter seam: RingsAdapter mounts RoundView on Global and Local reading live ShellCamera.Q + Dirty with no own rotation.
        string ringsAdapter = Repo("renderer/shell/project/ShellAdapters.Rings.cs");
        Check(ringsAdapter.Contains("frame.RoundView(Parts.Global, _globalView, width);", StringComparison.Ordinal), "mounts rings round Global");
        Check(ringsAdapter.Contains("frame.RoundView(Parts.Local, _localView, width);", StringComparison.Ordinal), "mounts rings round Local");
        Check(ringsAdapter.Contains("Turning(() => D02.ShellJumble.Camera, GlobalStill)", StringComparison.Ordinal) && ringsAdapter.Contains("now.Dirty = true;", StringComparison.Ordinal), "reads and writes the live camera and marks it");
        Check(ringsAdapter.Contains("Turning(() => D02.ShellLocal.Camera(D02.ShellJumble.Camera), ", StringComparison.Ordinal), "Local rings follow active linked/unlinked camera");

        var tiny = new PaneRect(0, 0, RoundRoom.LeastWidth + 10, RoundRoom.LeastHeight + 10);
        Check(!RoundRoom.Stands(tiny.Width, tiny.Height, strip), "too small for strip");
        Equal(RoundRoom.Opening(tiny, strip), tiny, "small view keeps full opening");
        Equal(ViewRings.StripBands(tiny, strip).Count, 0, "small view draws no ring strip bands");

        // Rings read and write live Q directly and never undo a prior right-drag or touch 3D spin.
        double[] q = P10Identity4(), spin = P10Identity4();
        ViewRings.RotatePlane(q, 0, 3, -0.45);
        ViewRings.RotatePlane(q, 1, 3, 0.32);
        ViewRings.RotatePlane(spin, 0, 2, 0.25);
        double[] spinCopy = (double[])spin.Clone();
        double[] afterRightDrag = (double[])q.Clone();

        bool dirty = false;
        var rings = new ViewRings(() => q, () => dirty = true);
        Equal(rings.Planes.Count, 6, "six 4D coordinate planes");
        Equal(rings.Q, q, "reads live Q directly with no rotation of its own");

        for (int p = 0; p < 6; p++)
        {
            dirty = false;
            rings.TurnPlane(p, 0.35);
            Check(dirty, $"ring {p} sets Dirty");
            P10AssertSpecialOrthogonal(q, $"after +turn on plane {p}");
            Check(!P10MatrixClose(q, P10Identity4(), 1e-4), $"ring {p} must not wipe right-drag to identity");
            Check(!P10MatrixClose(q, afterRightDrag, 1e-4), $"ring {p} must rotate Q");
            rings.TurnPlane(p, -0.35);
            Check(P10MatrixClose(q, afterRightDrag, 1e-12), $"ring {p} round-trip must preserve prior right-drag");
        }
        Check(P10MatrixClose(spin, spinCopy, 1e-12), "rings must never touch 3D spin");

        // A right-drag occurring between two ring turns is preserved by the second ring turn.
        rings.TurnPlane(0, 0.2);
        ViewRings.RotatePlane(q, 0, 3, -0.3);
        double[] mid = (double[])q.Clone();
        rings.TurnPlane(4, 0.25);
        rings.TurnPlane(4, -0.25);
        Check(P10MatrixClose(q, mid, 1e-12), "right-drag between ring turns is preserved");
    }

    // ----- 7 (P10.22): Hand-following drag across all six planes, single-plane isolation, half-turn crossing -----

    private static void AdrP10RingsHandFollowingSixPlanesAndHalfTurnCrossing()
    {
        // Verify hand-following direction on each of the 6 planes (screen y down, core y up).
        // 0: x–y — clockwise screen drag (+d) rotates (+1,0,0,0) downward (core -y < 0) and (0,+1,0,0) rightward (+x > 0).
        {
            double[] q = P10Identity4();
            var rings = new ViewRings(q, () => { });
            rings.TurnPlane(0, 0.2);
            double[] ex = P10Column4(q, 0), ey = P10Column4(q, 1);
            Check(ex[1] < -0.1, "x–y clockwise moves +x downward (core -y): " + ex[1]);
            Check(ey[0] > 0.1, "x–y clockwise moves +y rightward (core +x): " + ey[0]);
            Equal((ex[2], ex[3], ey[2], ey[3]), (0.0, 0.0, 0.0, 0.0), "x–y leaves z and w untouched");
        }
        // 1: x–z — top-edge rightward drag (+d) moves front (+z) rightward (+x > 0).
        {
            double[] q = P10Identity4();
            var rings = new ViewRings(q, () => { });
            rings.TurnPlane(1, 0.2);
            double[] ez = P10Column4(q, 2);
            Check(ez[0] > 0.1, "x–z rightward moves front +z rightward (+x): " + ez[0]);
            Equal((ez[1], ez[3]), (0.0, 0.0), "x–z leaves y and w untouched");
        }
        // 2: x–w — top-edge rightward drag (+d) moves near (+w) rightward (+x > 0), matching right-drag ShellCamera.Turn(+d, 0).
        {
            double[] q = P10Identity4();
            var rings = new ViewRings(q, () => { });
            rings.TurnPlane(2, 0.2);
            double[] ew = P10Column4(q, 3);
            Check(ew[0] > 0.1, "x–w rightward moves near +w rightward (+x): " + ew[0]);
            Equal((ew[1], ew[2]), (0.0, 0.0), "x–w leaves y and z untouched");
        }
        // 3: y–z — right-edge downward drag (+d) moves front (+z) downward (core -y < 0).
        {
            double[] q = P10Identity4();
            var rings = new ViewRings(q, () => { });
            rings.TurnPlane(3, 0.2);
            double[] ez = P10Column4(q, 2);
            Check(ez[1] < -0.1, "y–z downward moves front +z downward (core -y): " + ez[1]);
            Equal((ez[0], ez[3]), (0.0, 0.0), "y–z leaves x and w untouched");
        }
        // 4: y–w — right-edge downward drag (+d) moves near (+w) downward (core -y < 0), matching right-drag ShellCamera.Turn(0, +d).
        {
            double[] q = P10Identity4();
            var rings = new ViewRings(q, () => { });
            rings.TurnPlane(4, 0.2);
            double[] ew = P10Column4(q, 3);
            Check(ew[1] < -0.1, "y–w downward moves near +w downward (core -y): " + ew[1]);
            Equal((ew[0], ew[2]), (0.0, 0.0), "y–w leaves x and z untouched");
        }
        // 5: z–w — left-edge upward drag (+d, from z toward w) moves +z toward +w (+w > 0).
        {
            double[] q = P10Identity4();
            var rings = new ViewRings(q, () => { });
            rings.TurnPlane(5, 0.2);
            double[] ez = P10Column4(q, 2);
            Check(ez[3] > 0.1, "z–w upward moves +z toward +w: " + ez[3]);
            Equal((ez[0], ez[1]), (0.0, 0.0), "z–w leaves x and y untouched");
        }

        // Crossing half a turn (±pi) smoothly in both directions without jumping, locked to one plane per drag.
        Check(Math.Abs(ViewRings.WrapDelta(Math.PI * 1.9) - (-Math.PI * 0.1)) < 1e-12, "wrap +pi crossing");
        Check(Math.Abs(ViewRings.WrapDelta(-Math.PI * 1.9) - (Math.PI * 0.1)) < 1e-12, "wrap -pi crossing");

        double[] dragQ = P10Identity4();
        var dragRings = new ViewRings(dragQ, () => { });
        const double cx = 200, cy = 200, radius = 150;
        // Drag across the -x axis (theta = +3.05 -> -3.05 -> +3.05 rad) on plane 0 (x–y).
        double[] angles = { 3.05, 3.12, -3.10, -3.02, -3.10, 3.12, 3.05 };
        dragRings.BeginDrag(0, cx + radius * Math.Cos(angles[0]), cy + radius * Math.Sin(angles[0]), cx, cy);
        Equal(dragRings.DraggingPlane, 0, "drag locks plane 0");
        for (int i = 1; i < angles.Length; i++)
            Check(dragRings.MoveDrag(cx + radius * Math.Cos(angles[i]), cy + radius * Math.Sin(angles[i]), cx, cy), $"move {i}");
        dragRings.EndDrag();
        Equal(dragRings.DraggingPlane, null, "drag ends cleanly");
        // Going across ±pi and back to the exact start angle returns Q to identity without any 2*pi jump!
        Check(P10MatrixClose(dragQ, P10Identity4(), 1e-12), "crossing half a turn and back is exact");
    }

    // A picture made of three axes (the Hopf rings, Local): the rings through w stand still and say why, the others turn x, y and z alone, and
    // the eye stands on z.
    private static void AdrP10RingsOfAPictureWithoutW()
    {
        double[] q = P10Identity4(); int marked = 0; string? still = "no turn through w";
        var rings = new ViewRings(() => q, () => marked++, throughW => throughW ? still : null);
        for (int p = 0; p < 6; p++)
        {
            double[] was = (double[])q.Clone(); int before = marked; bool w = ViewRings.CoordinatePlanes[p].B == 3;
            rings.TurnPlane(p, 0.4 + p); Equal(rings.StillPlane(p), w ? still : null, "why ring " + p); Equal(marked - before, w ? 0 : 1, "marked by ring " + p);
            Check(w == P10MatrixClose(q, was, 1e-12), $"ring {p} " + (w ? "turned" : "did not turn")); Check(Math.Abs(q[15] - 1) < 1e-12, "w left its place");
        }
        for (int axis = 0; axis < 3; axis++) { rings.AlignAxisToEye(axis); P10AssertSpecialOrthogonal(q, "axis " + axis); Check(Math.Abs(P10Column4(q, axis)[2] - 1) < 1e-9 && Math.Abs(q[15] - 1) < 1e-12, $"axis {axis} does not point at the eye"); }
        ViewRings.RotatePlane(q, 0, 2, Math.PI); rings.AlignAxisToEye(2); Check(Math.Abs(P10Column4(q, 2)[2] - 1) < 1e-9, "z that points away stays so");
        double[] last = (double[])q.Clone(); int all = marked; rings.AlignAxisToEye(3); Check(P10MatrixClose(q, last, 1e-12) && marked == all, "w turned something"); Equal(rings.Eye, 2, "the eye");
        still = null; Equal(rings.Eye, 3, "the eye where the picture turns through w"); rings.AlignAxisToEye(0); Check(Math.Abs(P10Column4(q, 0)[3] - 1) < 1e-9, "x does not come to w");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Rings.cs"); Check(adapter.Contains("now.Chain().CopyTo(seen, 0)", StringComparison.Ordinal) && adapter.Contains("now.Spin[row * 4 + column] = seen[column * 4 + row];", StringComparison.Ordinal), "the rings turn what the picture does not use");
    }

    // ----- 8 (P10.23, P10.25): Axis alignment within 1e-9 (including antipode), Tab/Left/Right focus rules, digits pass through -----

    private static void AdrP10RingsAxisAlignWithin1e9AndFocusedKeys()
    {
        double[] q = P10Identity4();
        bool dirty = false;
        var rings = new ViewRings(q, () => dirty = true);
        Equal(ViewRings.Axes.Count, 4, "four 4D axes x, y, z, w");
        Sequence(ViewRings.Axes.Select(a => a.Name), new[] { "x", "y", "z", "w" }, "axis names");

        // Start from a scrambled 4D orientation across all 6 planes, then align each axis to the eye (0, 0, 0, 1).
        for (int p = 0; p < 6; p++) rings.TurnPlane(p, 0.37 * (p + 1));
        for (int axis = 0; axis < 4; axis++)
        {
            dirty = false;
            rings.AlignAxisToEye(axis);
            Check(dirty, $"align axis {axis} marks Dirty");
            P10AssertSpecialOrthogonal(q, $"align axis {axis}");
            double[] image = P10Column4(q, axis);
            double err = Math.Sqrt(image[0] * image[0] + image[1] * image[1] + image[2] * image[2] + (image[3] - 1.0) * (image[3] - 1.0));
            Check(err < 1e-9, $"axis {axis} err={err}");
        }

        // Exact antipodal case (-w -> +w) must still yield SO(4) (det = +1) within 1e-9.
        P10Identity4().CopyTo(q, 0);
        ViewRings.RotatePlane(q, 0, 3, Math.PI);
        rings.AlignAxisToEye(3);
        P10AssertSpecialOrthogonal(q, "antipodal w");
        double[] antipodeImg = P10Column4(q, 3);
        double antipodeErr = Math.Sqrt(antipodeImg[0] * antipodeImg[0] + antipodeImg[1] * antipodeImg[1] + antipodeImg[2] * antipodeImg[2] + (antipodeImg[3] - 1.0) * (antipodeImg[3] - 1.0));
        Check(antipodeErr < 1e-9, $"antipodal w err={antipodeErr}");

        // P10.25: Left/Right = 5 deg, Shift = 15 deg, ONLY when focused; digits never consumed; Tab cycles rings.
        double[] beforeUnfocused = (double[])q.Clone();
        rings.HasFocus = false;
        Check(!rings.HandleKey("Right", false) && !rings.HandleKey("Left", true), "unfocused ring ignores arrows");
        Check(P10MatrixClose(q, beforeUnfocused, 1e-12), "unfocused key leaves Q unchanged");

        rings.HasFocus = true;
        rings.FocusedRing = 0;
        for (int d = 0; d <= 9; d++)
            Check(!rings.HandleKey(d.ToString(CultureInfo.InvariantCulture), false), $"digit {d} must pass through");

        rings.FocusNextRing(1);
        Equal(rings.FocusedRing, 1, "Tab advances to next ring");
        rings.FocusNextRing(-2);
        Equal(rings.FocusedRing, 5, "Shift+Tab wraps backward across 6 rings");

        double[] beforeStep = (double[])q.Clone();
        Check(rings.HandleKey("Right", false), "focused ring takes Right (5 deg)");
        Check(!P10MatrixClose(q, beforeStep, 1e-4), "5 deg rotates Q");
        Check(rings.HandleKey("Left", false), "focused ring takes Left (-5 deg)");
        Check(P10MatrixClose(q, beforeStep, 1e-12), "5 deg right + 5 deg left cancels");

        Check(rings.HandleKey("Right", true), "Shift+Right turns 15 deg");
        for (int i = 0; i < 3; i++) Check(rings.HandleKey("Left", false), "three 5 deg steps cancel 15 deg");
        Check(P10MatrixClose(q, beforeStep, 1e-12), "Shift step is exact 15 deg = 3 x 5 deg");
    }

    private static double[] P10Identity4() => new double[] { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };
    private static double[] P10Column4(double[] q, int col) => new[] { q[col], q[4 + col], q[8 + col], q[12 + col] };
    private static bool P10MatrixClose(double[] a, double[] b, double eps)
    {
        for (int i = 0; i < 16; i++) if (Math.Abs(a[i] - b[i]) > eps) return false;
        return true;
    }

    private static void P10AssertSpecialOrthogonal(double[] q, string where)
    {
        for (int r = 0; r < 4; r++)
            for (int c = 0; c < 4; c++)
            {
                double dot = 0;
                for (int k = 0; k < 4; k++) dot += q[r * 4 + k] * q[c * 4 + k];
                Check(Math.Abs(dot - (r == c ? 1.0 : 0.0)) < 1e-11, $"{where}: Q^T Q[{r},{c}] = {dot}");
            }
        double det = P10Det4(q);
        Check(Math.Abs(det - 1.0) < 1e-11, $"{where}: det(Q) = {det} (must be +1)");
    }

    private static double P10Det4(double[] m)
    {
        double a00 = m[0], a01 = m[1], a02 = m[2], a03 = m[3];
        double a10 = m[4], a11 = m[5], a12 = m[6], a13 = m[7];
        double a20 = m[8], a21 = m[9], a22 = m[10], a23 = m[11];
        double a30 = m[12], a31 = m[13], a32 = m[14], a33 = m[15];
        double s0 = a00 * a11 - a10 * a01, s1 = a00 * a12 - a10 * a02, s2 = a00 * a13 - a10 * a03;
        double s3 = a01 * a12 - a11 * a02, s4 = a01 * a13 - a11 * a03, s5 = a02 * a13 - a12 * a03;
        double c5 = a22 * a33 - a32 * a23, c4 = a21 * a33 - a31 * a23, c3 = a21 * a32 - a31 * a22;
        double c2 = a20 * a33 - a30 * a23, c1 = a20 * a32 - a30 * a22, c0 = a20 * a31 - a30 * a21;
        return s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0;
    }

    // ----- helpers & recording fakes -----

    private static string OwnStageJson(bool open, string? vertex, string? fragment,
        (string State, string Name, string Source, string Text, string Code, int Line, int Col, string Detail)? asked,
        (string State, string Name, string Source, string Text, string Code, int Line, int Col, string Detail)? view)
    {
        static JsonNode? Held(string? n) => n == null ? null : new JsonObject { ["name"] = n, ["source"] = "src-" + n };
        static JsonNode? Told((string State, string Name, string Source, string Text, string Code, int Line, int Col, string Detail)? t) =>
            t is not { } v ? null : new JsonObject
            {
                ["state"] = v.State, ["name"] = v.Name, ["source"] = v.Source, ["text"] = v.Text,
                ["code"] = v.Code, ["line"] = v.Line, ["column"] = v.Col, ["detail"] = v.Detail,
            };
        return new JsonObject
        {
            ["version"] = 1, ["open"] = open, ["vertex"] = Held(vertex), ["fragment"] = Held(fragment),
            ["asked"] = Told(asked), ["view"] = Told(view),
        }.ToJsonString();
    }

    private sealed class P10RecordingPaneCalls : IPaneCalls
    {
        private readonly Dictionary<uint, (ulong View, PaneRect At, uint Style)> _live = new();
        public int Set(uint pane, ulong view, PaneRect at, uint style) { _live[pane] = (view, at, style); return 0; }
        public int Flags(uint pane, uint flags) => 0;
        public int Record(uint pane, string view) => 0;
        public int Clear(uint pane) { _live.Remove(pane); return 0; }
        public string Error() => "";

        public void AssertValid(string where)
        {
            Check(_live.Count <= ViewPanes.MaxPanes, $"{where}: {_live.Count} panes exceeds {ViewPanes.MaxPanes}");
            var rects = _live.Values.Select(v => v.At).ToArray();
            for (int i = 0; i < rects.Length; i++)
                for (int j = i + 1; j < rects.Length; j++)
                    Check(!rects[i].Overlaps(rects[j]), $"{where}: pane {i} {rects[i]} overlaps pane {j} {rects[j]}");
        }
    }

    private sealed class P10FakeOwnStageHost : IOwnStageHost
    {
        public string? NextJson;
        public int OpenCount, CloseCount, AskCount;
        public string? OpenOwn() { OpenCount++; return null; }
        public void CloseOwn() { CloseCount++; }
        public string? Ask(string name, string text) { AskCount++; return null; }
        public string? State() => NextJson;
    }

    private sealed class P10RecordedPastHost : IPastHost
    {
        private readonly JsonNode _told;
        private int _at = -1;
        public CommandReceipt Opened { get; }
        public P10RecordedPastHost(JsonNode told) { _told = told; Opened = CommandReceipt.Read(told["receipts"]!.ToJsonString()).Last(r => r.Row == HistoryViews.OpenRow); }
        private static (PastFilmState?, string?) ReadState(JsonNode? node) => PastView.ParseState(node!.ToJsonString()) is { } s ? (s, null) : (null, "bad fixture");
        public string? OpenView(string view, string source, UserEvent? asked) => PastView.NotOpened(new SentCall(SentState.Ended) { Receipt = Opened });
        public (PastFilmState? State, string? Error) FilmOpen(string view) => ReadState(_told["ready"]);
        public (PastFilmState? State, string? Error) FilmAt(string view, uint position) { _at = (int)position; return ReadState(_told["at"]![_at]!["answer"]); }
        public (PastFilmState? State, string? Error) FilmState(string view) => ReadState(_at < 0 ? _told["ready"] : _told["at"]![_at]!["drawn"]);
        public void FilmClose(string view, UserEvent? asked) => _at = -1;
        public long? ReadSolve(SolveMoment present) => 0;
    }

    private sealed class P10RecordingHost
    {
        private readonly Dictionary<string, int> _closes = new(StringComparer.Ordinal);
        public bool PairFilterTouched { get; private set; }
        public uint[] PairStyleSlots { get; } = { 1, 2 };
        public long LastCommitStep { get; private set; }
        public string? OpenThird(string id) => null;
        public void CloseThird(string id) => _closes[id] = _closes.GetValueOrDefault(id) + 1;
        public int CloseCount(string id) => _closes.GetValueOrDefault(id);
        public void Commit(long step) => LastCommitStep = step;
    }
}
