using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// Package P8, pieces a and b: wiring (P8.1-P8.6) and the dial of turns (P8.7, P8.9-P8.15), plus "Must never happen".
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrP8WindowAll() => new (string, Action)[]
    {
        ("AdrP8SwitchOfSolveClearsDialChoice", AdrP8SwitchOfSolveClearsDialChoice),
        ("AdrP8StandUpdatesAllFiveModelsInOrder", AdrP8StandUpdatesAllFiveModelsInOrder),
        ("AdrP8PreviewHandlesScrambleAndMenuFixtures", AdrP8PreviewHandlesScrambleAndMenuFixtures),
        ("AdrP8StepsSeamSendsMenuAndNeverAppend", AdrP8StepsSeamSendsMenuAndNeverAppend),
        ("AdrP8LiveNuBandUsesExactLatticeFlag", AdrP8LiveNuBandUsesExactLatticeFlag),
        ("AdrP8FactAndPiecesManageOpenSections", AdrP8FactAndPiecesManageOpenSections),
        ("AdrP8DialSeatKeysShapesAndBlockers", AdrP8DialSeatKeysShapesAndBlockers),
        ("AdrP8UndecidedCutSliceAndStretchWords", AdrP8UndecidedCutSliceAndStretchWords),
        ("AdrP8NeverNamesCapByItself", AdrP8NeverNamesCapByItself),
        ("AdrP8WiringCreatesOneTableAndSitsIt", AdrP8WiringCreatesOneTableAndSitsIt),
        ("AdrP8DialControlAndStyleDiscipline", AdrP8DialControlAndStyleDiscipline),
    };

    // P8.3 and Never (2): after a switch of the solve the first press on the dial is a choice and never the confirming one.
    private static void AdrP8SwitchOfSolveClearsDialChoice()
    {
        var seats = AdrP8Seats();
        var dial = new TwistDial(seats);
        var steps = new AdrP8Steps();
        var head1 = new JumbleHead("o1", 5, AdrP8Digest(1));
        dial.Stand(57, head1, 0);
        dial.Digit(2, AdrP8Hand);
        Equal(dial.Press(30, AdrP8Hand, steps), null);
        Equal((dial.Chosen, steps.Yes), ((int?)30, 0));

        // Direct switch to another solve with the same revision and digest clears Chosen and Typed.
        var head2 = new JumbleHead("o2", 5, AdrP8Digest(1));
        steps.Empty();
        dial.Stand(57, head2, 0);
        Equal((dial.Chosen, dial.Typed), ((int?)null, ""), "solve switch kept dial choice or typed digits");
        Equal(dial.Take(AdrP8Hand, steps), TwistDial.NoPlace, "Enter after solve switch laid a twist from the old solve");
        Equal(steps.Turns.Count, 1, "Take after solve switch put a step");

        // First press in the new solve lays a loose step (choice), never confirming; second press confirms.
        Equal(dial.Press(30, AdrP8Hand, steps), null);
        Equal(steps.Yes, 0, "first press after solve switch confirmed");
        Equal(dial.Press(30, AdrP8Hand, steps), null);
        Equal(steps.Yes, 1, "second press did not confirm");

        // Switch via null (Forget / Jumble off) also clears Chosen and Typed.
        dial.Digit(1, AdrP8Hand);
        dial.Stand(null, null, null);
        Equal((dial.Chosen, dial.Typed), ((int?)null, ""), "leaving the solve kept dial choice");

        // Same through JumbleTable on solve switch.
        var table = new JumbleTable(seats) { Steps = new AdrP8Steps() };
        table.Stand(true, AdrP8Digest(1), 5, LiveJumble.Unknown, 57, 0, solveOpening: "o1");
        Equal(table.Press(30, AdrP8Hand), null);
        Equal(table.Dial.Chosen, (int?)30);
        table.Stand(true, AdrP8Digest(1), 5, LiveJumble.Unknown, 57, 0, solveOpening: "o2");
        Equal(table.Dial.Chosen, (int?)null, "JumbleTable solve switch kept dial choice");
        Equal(table.Take(AdrP8Hand), TwistDial.NoPlace);
    }

    // P8.2 and Never (4): Stand updates Facts, Line, Compare, Dial, then Gauges on every step (null included), distinguishing solves by Opening.
    private static void AdrP8StandUpdatesAllFiveModelsInOrder()
    {
        (LiveReads reads, _) = K2P7Shown();
        LiveJumble live = reads.Now;
        var table = new JumbleTable(AdrP8Seats());
        var order = new List<string>();
        table.Facts.Changed += () => order.Add("Facts");
        table.Line.Changed += () => order.Add("Line");
        table.Compare.Changed += () => order.Add("Compare");
        table.Dial.Changed += () => order.Add("Dial");

        table.Stand(true, live.Digest, live.Revision, live, 57, live.Protection);
        Sequence(order, new[] { "Facts", "Line", "Compare", "Dial" }, "Stand order must be Facts, Line, Compare, Dial");
        Equal(table.Gauges.N.NowText, "4,492", "Stand did not update Gauges");

        // Same revision & digest in another opening resets every model including Gauges' scale.
        table.Dial.Choose(15, AdrP8Hand);
        table.Stand(true, live.Digest, live.Revision, LiveJumble.Unknown, 57, 0, solveOpening: "o2");
        Equal((table.Facts.At?.Opening, table.Line.At?.Opening, table.Compare.At?.Opening, table.Dial.At?.Opening), ("o2", "o2", "o2", "o2"));
        Equal((table.Dial.Chosen, table.Gauges.N.End, table.Gauges.N.NowText), ((int?)null, (long?)null, Gauge.NotYet));

        // Null step (Jumble off) clears all five models immediately.
        table.Stand(false, "", 0, LiveJumble.Unknown, null, null);
        Equal((table.Facts.At, table.Line.At, table.Compare.At, table.Dial.At, table.Gauges.N.NowText), (null, null, null, null, LiveJumble.Off));
    }

    // P8.4: real recorded host_preview_answers.json menu word and host_jmixed_answers.json scramble (letters: null).
    private static void AdrP8PreviewHandlesScrambleAndMenuFixtures()
    {
        using JsonDocument jmixed = JsonDocument.Parse(Read("tests/host_jmixed_answers.json"));
        JsonElement scrambleResult = jmixed.RootElement.GetProperty("stopped when shown")[5].GetProperty("preview_result");
        ulong scrambleId = scrambleResult.GetProperty("preview").GetUInt64();
        string scrambleBase = scrambleResult.GetProperty("value").GetProperty("base").GetString()!;
        Equal(PreviewTurns.Read(scrambleResult.GetRawText(), scrambleId, scrambleBase), null, "scramble preview with null letters must yield null");

        string menuReal = K2P4Real("menu word", "result");
        using JsonDocument menuDoc = JsonDocument.Parse(menuReal);
        ulong menuId = menuDoc.RootElement.GetProperty("value").GetProperty("id").GetUInt64();
        string menuBase = menuDoc.RootElement.GetProperty("value").GetProperty("base").GetString()!;
        Sequence(PreviewTurns.Read(menuReal, menuId, menuBase)!, new[] { (0, 1), (3, 2) }, "real menu word fixture turns");
    }

    // P8.5 & P8.11: JumbleTable wired to real StepsModel in jumble_on sends jumble.twist.menu and never jumble.twist.append.
    private sealed class AdrP8RealSession : IStepsSession
    {
        public readonly List<(string Row, string Args)> Sent = new();
        public string? Prepare() => null;
        public SentCall Send(string row, string args, UserEvent? asked) { Sent.Add((row, args)); return new(SentState.NotSent, Why: "test stop"); }
        public string? Run(string row, UserEvent asked) => null;
        public HostPreview? Preview() => null;
        public string? Result(ulong preview) => null;
        public (string Name, long? Turns)? Macro(string record) => null;
        public string Letter(int item) => item.ToString(System.Globalization.CultureInfo.InvariantCulture);
        public void Say(string row, string why) { }
        public void Tell(string words) { }
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => request.Failed("test");
    }

    private static void AdrP8StepsSeamSendsMenuAndNeverAppend()
    {
        var session = new AdrP8RealSession();
        var steps = new StepsModel(session);
        var moment = new SolveMoment("o1", "s1", 1, "id", SolveCrossing.JumbleOn, "e0", 1, 0, 0, AdrP8Digest(1));
        steps.Take(new CommandReceipt(1, "session", null, null, null, Array.Empty<Letter>(), CommandOutcome.Committed, null, null, "s1", false,
            default, null, 0, default!, default!, null, null, default!, 2, false) { Moment = moment });

        var table = new JumbleTable(AdrP8Seats()) { Steps = steps };
        table.Stand(true, AdrP8Digest(1), 2, LiveJumble.Unknown, 57, 0, solveOpening: "o1");
        int place = table.Dial.PlaceOf(20);
        Equal(table.Press(place, AdrP8Hand), null);
        Equal((steps.Row.Loose?.Word, session.Sent.Count), (TurnRing.Argument(57, 20), 0), "first press must only lay a loose step");

        // Shadow stands, second press confirms via jumble.twist.menu, never jumble.twist.append.
        steps.Drawn(steps.Shadow!.Edition);
        table.Press(place, AdrP8Hand);
        Equal(session.Sent.Count, 1);
        Equal(session.Sent[0].Row, JumbleTurnRow.Row, "must send jumble.twist.menu, never jumble.twist.append");
        Check(session.Sent.All(s => s.Row != "jumble.twist.append"), "jumble.twist.append was sent");
    }

    // P8.6: exact lattice flag switch (never pending N), and live nu band at N = 0 when OrbitRail is shown.
    private static void AdrP8LiveNuBandUsesExactLatticeFlag()
    {
        // Exact lattice flag switches Undefined, never pending N.
        JumbleState offLattice = JumbleFeed.Read("""{"pose_ids_sha256":"aaa","off_lattice":3,"digest":"aaa"}""", 2);
        JumbleState onLattice = JumbleFeed.Read("""{"pose_ids_sha256":"bbb","off_lattice":0,"digest":"bbb"}""", 3);
        Check(JumbleNumerals.Undefined(offLattice) && !JumbleNumerals.Undefined(onLattice), "Undefined must follow exact LatticeFlag");

        var table = new JumbleTable(AdrP8Seats());
        var head = new JumbleHead("o1", 3, AdrP8Digest(3));
        var asked = new List<string>();
        string? observe(string req)
        {
            asked.Add(req);
            return AdrP8Says("nu", "complete", head, null, "{\"catalogue\":[],\"check\":null,\"nu\":{\"defined\":true,\"is_zero\":false,\"nonzero\":[[\"b8\",1],[\"C5_17\",2]],\"undefined\":null}}");
        }

        // Rail off or off-lattice asks nothing for nu.
        table.Stand(true, head.Digest, head.Revision, LiveJumble.Unknown, null, 0, solveOpening: "o1", latticeFlag: false);
        table.Shown(Parts.Rail, true);
        table.Follow(observe, LiveJumble.Unknown);
        Equal((asked.Count, table.NuRow), (0, null), "nu asked while off lattice");

        // On lattice (N = 0) with rail shown asks nu once and yields a valid 45-int row for NuBand.Of.
        int notified = 0;
        table.NuChanged += () => notified++;
        table.Stand(true, head.Digest, head.Revision, LiveJumble.Unknown, null, 0, solveOpening: "o1", latticeFlag: true);
        table.Follow(observe, LiveJumble.Unknown);
        Equal((asked.Count, notified), (1, 1));
        Check(table.NuRow != null && table.NuRow.Count == NuConstants.Count, "NuRow must hold 45 coordinates");
        NuBand band = NuBand.Of(JumbleTable.NuConstants, Enumerable.Range(0, OrbitAtlas.Count).ToArray(), table.NuRow, true, 0);
        Check(band.Shown && !band.Undefined, "NuBand must be shown and defined at N = 0");
        Equal(band.Cells[8].Bit, (int?)1);
        Equal(band.Cells[17].Dial, (int?)2);

        // Moving off lattice clears NuRow immediately.
        table.Stand(true, AdrP8Digest(4), 4, LiveJumble.Unknown, null, 0, solveOpening: "o1", latticeFlag: false);
        Equal(table.NuRow, null, "NuRow survived going off lattice");
    }

    // P8.1 & P8.14: JumbleTable.Fact and Pieces toggle/close sections cleanly, require UserEvent, and fetch straddlers for Dial.
    private static void AdrP8FactAndPiecesManageOpenSections()
    {
        var table = new JumbleTable(AdrP8Seats());
        string? closed = null;
        bool threw = false;
        try { table.Fact(CapFactKind.Nu, null, s => closed = s, null!); } catch (ArgumentNullException) { threw = true; }
        Check(threw, "Fact allowed null UserEvent");
        threw = false;
        try { table.Pieces(null, s => closed = s, null!); } catch (ArgumentNullException) { threw = true; }
        Check(threw, "Pieces allowed null UserEvent");

        // Opening a fact closes an open accordion section; pressing the same fact again closes it.
        table.Fact(CapFactKind.Nu, "repair_list", s => closed = s, AdrP8Hand);
        Equal((closed, table.Facts.Open), ("repair_list", (CapFactKind?)CapFactKind.Nu));
        table.Fact(CapFactKind.Nu, null, s => closed = s, AdrP8Hand);
        Equal(table.Facts.Open, (CapFactKind?)null);

        // Pieces opens Straddlers and keeps it open on repeat presses rather than toggling closed.
        closed = null;
        table.Pieces("twist_check", s => closed = s, AdrP8Hand);
        Equal((closed, table.Facts.Open), ("twist_check", (CapFactKind?)CapFactKind.Straddlers));
        table.Pieces(null, s => closed = s, AdrP8Hand);
        Equal(table.Facts.Open, (CapFactKind?)CapFactKind.Straddlers);

        // With Parts.Dial shown (even without Parts.Repairs), Pieces triggers straddler fetch into dial places.
        (LiveReads reads, _) = K2P7Shown();
        LiveJumble live = reads.Now;
        int cap = K2P7Blocked(live.Facts!.Caps);
        live.Facts.Caps.Count(cap, Numeral.Of(1), null);
        var head = new JumbleHead("o1", live.Revision, live.Digest);
        table.Shown(Parts.Dial, true);
        table.Stand(true, head.Digest, head.Revision, live, cap, 0);
        table.Pieces(null, _ => { }, AdrP8Hand);
        string row = """{"h_above":[1,0,1],"h_below":[0,1,2],"orbit":3,"piece":41,"vertex_above":1,"vertex_below":0}""";
        table.Follow(_ => AdrP8Says("straddlers", "complete", head, cap, $"{{\"blocked\":true,\"cap\":{cap},\"next\":null,\"rows\":[{row}],\"total\":1}}"), live);
        table.Follow(_ => AdrP8Says("straddlers", "complete", head, cap, $"{{\"blocked\":true,\"cap\":{cap},\"next\":null,\"rows\":[{row}],\"total\":1}}"), live);
        Sequence(table.Dial.Place(5).Pieces, new[] { 41 }, "Pieces did not populate blocking pieces onto the dial");
    }

    // P8.9, P8.10, P8.14: IsSeat, SeatKeyOf, KeyOf, and Blockers (caps and pieces).
    private static void AdrP8DialSeatKeysShapesAndBlockers()
    {
        SeatKeys seats = AdrP8Seats();
        var dial = new TwistDial(seats);
        foreach (string s in new[] { "Z", "X", "C", "S" }) Check(dial.IsSeat(s), "missing seat key " + s);
        foreach (string n in new[] { "I", "Q", "", "Semicolon" }) Check(!dial.IsSeat(n), "non-seat reported as seat: " + n);
        Equal((dial.SeatKeyOf(0), dial.SeatKeyOf(1), dial.SeatKeyOf(2), dial.SeatKeyOf(3), dial.SeatKeyOf(4)), (null, "Z", "X", "C", "S"));
        Equal(dial.KeyOf(dial.Place(0)), null, "rest has no key");
        Equal(dial.KeyOf(dial.Place(dial.PlaceOf(1))), "I");
        Equal(dial.KeyOf(dial.Place(dial.PlaceOf(24))), "Z+I");
        Equal(dial.KeyOf(dial.Place(dial.PlaceOf(25))), "Z+;");

        // Other menu has no seat keys.
        var other = new TwistDial(seats, "other", "other");
        Check(!other.IsSeat("Z") && other.SeatKeyOf(1) == null && other.KeyOf(other.Place(1)) == null, "other menu must have no seat keys");

        // Blockers lists blocking cap and blocking pieces for a blocked place, and nothing for non-blocked places.
        var head = new JumbleHead("o1", 2, AdrP8Digest(2));
        dial.Stand(57, head, 0);
        Equal(dial.Blockers(dial.Place(dial.PlaceOf(20))).Count, 0);
        dial.Watching((cap, item) => SliceAnswer.Read(K2P7No(cap, "7,1000"), item))(57, 20);
        IReadOnlyList<DialBlocker> blockers = dial.Blockers(dial.Place(dial.PlaceOf(20)));
        Equal(blockers.Count, 3, "expected blocking cap + 2 pieces");
        Equal(blockers[0], new DialBlocker(BlockerKind.Cap, 57, "Cap C58"));
        Equal(blockers[1], new DialBlocker(BlockerKind.Piece, 7, PlaceNames.Listed(7)));
        Equal(blockers[2], new DialBlocker(BlockerKind.Piece, 1000, PlaceNames.Listed(1000)));
    }

    // P8.13 and P8.15: undecided checks are never reported as failed or blocked in CutSlice or TwistStretch.
    private static void AdrP8UndecidedCutSliceAndStretchWords()
    {
        const string uncertain = """{"status":"ok","admissible":false,"failing_status":"uncertain"}""";
        SliceAnswer undecided = SliceAnswer.Read(uncertain, 2);
        Equal(undecided, SliceAnswer.Undecided);
        var stretch = new TwistStretch();
        stretch.Mark(2, 3);
        stretch.Start(150, 300, 0);
        stretch.Step(150, 300, 0, false, (_, _) => undecided);
        stretch.Step(150, 300, 0, false, (_, _) => SliceAnswer.Failed);
        Equal((stretch.Cells(0)[^1], stretch.Cells(1)[^1]), ("undecided", "no answer"));
        var window = new K2P7Window { Says = uncertain };
        window.LetGo(2);
        Equal((window.Down, window.Kept.Entries.Count, window.Slice.Refusal), (true, 0, "Undecided: the exact check stopped at its limit."));
        Check(Read("app/Chrome/Ui/TwistStretchView.cs").Contains("answer.State == SliceState.Undecided ? ScriptList.StateGlyph(t, \"pending\", \"Undecided: \"", StringComparison.Ordinal), "TwistStretchView draws undecided as failed");
    }

    // P8.7 and Never (6): the program never names a cap; LocalCap's default cap is drawn, never named; dial middle parses C1..C600 only.
    private static void AdrP8NeverNamesCapByItself()
    {
        var naming = new CapNaming();
        var local = new LocalCap();
        local.Follow(naming.Named, true);
        Equal((local.Shown, naming.Named), ((int?)LocalCap.Default, (int?)null), "default cap was named");
        var dial = new TwistDial(AdrP8Seats());
        dial.Stand(naming.Named, new JumbleHead("o1", 2, AdrP8Digest(2)), 0);
        dial.Choose(12, AdrP8Hand);
        var steps = new AdrP8Steps();
        Equal(dial.Take(AdrP8Hand, steps), TwistDial.NoCap);
        Equal(steps.Turns.Count, 0);
        Equal(CapNaming.Parse("C1"), ((int?)0, (string?)null));
        Equal(CapNaming.Parse("C58"), ((int?)57, (string?)null));
        Equal(CapNaming.Parse("C600"), ((int?)599, (string?)null));
        foreach (string bad in new[] { "", "58", "C0", "C01", "C601", "cap 58", "X58" })
            Equal(CapNaming.Parse(bad), ((int?)null, CapNaming.BadCap), "accepted invalid cap: " + bad);
        string dialView = Read("app/Chrome/Ui/TwistDialView.cs");
        Check(dialView.Contains("CapNaming.Parse(", StringComparison.Ordinal), "dial middle does not parse typed cap names");
    }

    // P8.1, P8.2, P8.4, P8.5, P8.6: shell wiring and solve-state registration.
    private static void AdrP8WiringCreatesOneTableAndSitsIt()
    {
        string jumble = Repo(K2P4Shell + "D02/ShellJumble.cs");
        string obs = Repo(K2P4Shell + "ShellAdapters.Observation.cs");
        string repairs = Repo(K2P4Shell + "ShellAdapters.Repairs.cs");
        string parts = Repo(K2P4Shell + "ShellParts.cs");
        string slice = Repo(K2P4Shell + "D02/ShellSlice.cs");
        string host = Read("app/Chrome/Ui/JumbleHost.cs");

        Check(jumble.Contains("new JumbleTable(", StringComparison.Ordinal), "ShellJumble does not create JumbleTable");
        Check(jumble.Contains("value.Sit(", StringComparison.Ordinal) && host.Contains("public void Sit(JumbleTable table)", StringComparison.Ordinal), "JumbleTable is not sat into JumbleHost");
        Check(jumble.Contains("ShellAdapters.Steps.Host", StringComparison.Ordinal), "P8.5: JumbleTable.Steps is not wired to ShellAdapters.Steps.Host");
        Check(jumble.Contains(".Stand(", StringComparison.Ordinal) && jumble.Contains(".Preview(", StringComparison.Ordinal) && jumble.Contains(".Follow(", StringComparison.Ordinal), "ShellJumble does not drive Stand/Preview/Follow");
        Check(jumble.Contains("ForgetHost()", StringComparison.Ordinal) && jumble[jumble.IndexOf("ForgetHost()", StringComparison.Ordinal)..].Contains(".Forget()", StringComparison.Ordinal), "ForgetHost does not forget JumbleTable");
        Check(jumble.Contains("CapStraddlers.Follow(Live, _host?.Naming.Named, host)", StringComparison.Ordinal), "CapStraddlers.Follow removed");
        Check(obs.Contains("seat.Waits()", StringComparison.Ordinal) && obs.Contains("PreviewState", StringComparison.Ordinal) && obs.Contains("PreviewResult", StringComparison.Ordinal), "P8.4: ObservationAdapter does not expose guarded preview state/result");
        Check(repairs.Contains("Compare.Listing(cap)", StringComparison.Ordinal), "RepairsAdapter does not call Compare.Listing(cap)");
        Check(parts.Contains("Parts.Dial", StringComparison.Ordinal) && parts.Contains("ShellJumble.Dial(", StringComparison.Ordinal), "ShellParts does not bring Parts.Dial");
        Check(parts.Contains("OrbitRail", StringComparison.Ordinal) && parts.Contains(".Solving(", StringComparison.Ordinal), "P8.6: live OrbitRail is not wired to JumbleHost.Solving");
        Check(slice.Contains(".Dial.Watching(", StringComparison.Ordinal), "P8.13/P8.15: ShellSlice does not feed TwistDial.Watching");
        Check(host.Contains("Table?.Forget();", StringComparison.Ordinal), "JumbleHost.ForgetSolve does not forget Table");
        Check(!host.Contains("Observation", StringComparison.Ordinal) && !host.Contains("ILiveHost", StringComparison.Ordinal), "JumbleHost mentions Observation or ILiveHost");

        // P8.3 & solve-state.json: TwistDial Chosen/Typed follow the solve, and JumbleTable + UI controls are classified.
        using JsonDocument state = JsonDocument.Parse(Repo("renderer/shell/solve-state.json"));
        string dialFollows = state.RootElement.GetProperty("follows").GetProperty("TwistDial").GetString()!;
        string dialWindow = state.RootElement.GetProperty("window").GetProperty("TwistDial").GetString()!;
        Check(dialFollows.Contains("Chosen", StringComparison.Ordinal) && dialFollows.Contains("Typed", StringComparison.Ordinal), "solve-state.json: TwistDial Chosen/Typed not in follows");
        Check(!dialWindow.Contains("Chosen", StringComparison.Ordinal) && !dialWindow.Contains("Typed", StringComparison.Ordinal), "solve-state.json: TwistDial Chosen/Typed still in window");
        Check(state.RootElement.GetProperty("follows").TryGetProperty("JumbleTable", out _), "solve-state.json missing JumbleTable");
    }

    // P8.9-P8.15 & Never (1): looks from PartStyles only, IOwnKeys + IKeepsKeys, no OrderBy over rows, no ranking words, UserEvent checks.
    private static void AdrP8DialControlAndStyleDiscipline()
    {
        string part = Read("app/Chrome/Ui/JumblePart.cs");
        string dial = Read("app/Chrome/Ui/TwistDialView.cs");
        string table = Read("app/Chrome/Model/JumbleTable.cs");
        string model = Read("app/Chrome/Model/TwistDial.cs");
        string jumble = Repo(K2P4Shell + "D02/ShellJumble.cs");

        Check(dial.Contains("IOwnKeys", StringComparison.Ordinal) && dial.Contains("IKeepsKeys", StringComparison.Ordinal), "TwistDialView must implement both IOwnKeys and IKeepsKeys");
        Check(!dial.Contains("jumble.twist.append", StringComparison.Ordinal) && !table.Contains("jumble.twist.append", StringComparison.Ordinal), "jumble.twist.append must never be sent");
        Check(dial.Contains("ground.cap_blocked", StringComparison.Ordinal), "P8.14: blocked place must use role ground.cap_blocked");
        Check(dial.Contains("TwistStretch", StringComparison.Ordinal) && dial.Contains("\"Check\"", StringComparison.Ordinal) && dial.Contains("\"Twist check\"", StringComparison.Ordinal), "P8.15: dial must drive TwistStretch and link Twist check");
        Check(dial.Contains("\"Look\"", StringComparison.Ordinal) && jumble.Contains("ShellLocal.Plan.Go(", StringComparison.Ordinal), "P8.14: Look must turn Local");
        Check(dial.Contains("LiveSeatHold.NormalizeKey(", StringComparison.Ordinal), "P8.11: dial must normalize seat/retained keys");
        Check(!dial.Contains("Observation", StringComparison.Ordinal) && !dial.Contains("ILiveHost", StringComparison.Ordinal), "TwistDialView must not call host directly");

        // Looks come only from PartStyles / TokenSet: no hardcoded hex colours or Color(...) literals in TwistDialView.
        Check(!dial.Contains("Color.FromHtml", StringComparison.Ordinal) && !Regex.IsMatch(dial, @"new\s+Color\s*\("), "TwistDialView defines its own colour");
        Check(!part.Contains("Color.FromHtml", StringComparison.Ordinal), "JumblePart defines a hardcoded colour");
        Check(part.Contains("PartStyles.Now", StringComparison.Ordinal) && dial.Contains("PartStyles.Now", StringComparison.Ordinal), "P8 controls must read PartStyles.Now");

        // Never (1): no OrderBy over repair rows, and no ranking words in any new P8 source.
        Check(!table.Contains("OrderBy", StringComparison.Ordinal) && !dial.Contains("OrderBy", StringComparison.Ordinal), "unexpected OrderBy in P8 table/dial");
        var ranks = new Regex(@"\b(best|better|good|great|worse|worst|bad|recommend\w*|suggest\w*|prefer\w*|optimal|ideal|improv\w*|safe\w*|favou?r\w*|winner|rank\w*|progress|should|try this|closer|ahead|warning|danger\w*)\b", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
        foreach (string source in new[] { model, table, part, dial })
            foreach (string row in source.Split('\n').Select(r => r.Trim()).Where(r => !r.StartsWith("//", StringComparison.Ordinal)))
                foreach (Match text in Regex.Matches(row, "\"((?:[^\"\\\\]|\\\\.)*)\""))
                    Check(!ranks.IsMatch(text.Groups[1].Value), "a word that ranks: " + text.Groups[1].Value);
    }
}
