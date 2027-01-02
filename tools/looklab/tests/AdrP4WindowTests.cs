using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// The round of the ADR changes, P4, the window's half without its drawing: the map's tiles and where they stand, the locks that hold a part, the
// sheet after a finished orbit, and whether a solve opens with the map. P4Hand answers solve.plan.take as rust/c600-command does.
internal static partial class Program
{
    private static IEnumerable<Action> AdrP4WindowTests() => new Action[]
    {
        AdrP4TheProgramNumbersNoTile, AdrP4ATileSaysWhatIsSo, AdrP4TheTilesStandInTheirPlaces, AdrP4TheEightSetsOfTicks, AdrP4TheSheetTakesNothingByItself,
        AdrP4ATakeOverAsksForWhatItLetsGo, AdrP4APlanThatChangedIsNotTaken, AdrP4TheSheetComesAfterAStepOnly, AdrP4TheSheetWaits, AdrP4NoMoreOfTheSheet,
        AdrP4ALockThatHoldsAPart, AdrP4NextIsOnItsOrbit, AdrP4WhereASolveOpens, AdrP4TheOldPaneIsTheMap, AdrP4TheThreePartsStandInTheProgram,
    };

    private sealed class P4Hand(P4Host of) : IHandHost
    {
        public readonly List<string> Taken = new(), Said = new();
        public readonly List<PlanTool> Chose = new();
        public readonly List<int> Locks = new();
        public SolveRoles Roles = new(9, false, false, false, []);
        public string? Unknown;
        public HandOver Hand = null!;
        private long order;

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => request.Json.Contains("solve.roles", StringComparison.Ordinal)
            ? new SolveTold<T>(present, (T)(object)Roles) : of.Read(request, present);
        public string? Prepare() => of.Prepare();
        public Unsent Unsent => of.Unsent;
        public void Say(string row, string why) => Said.Add(why);
        public void Say(string words) => Said.Add(words);
        public void Chosen(PlanTool tool) => Chose.Add(tool);
        public void Lock(int orbit) => Locks.Add(orbit);

        public SentCall Send(string row, string args, string expect)
        {
            Equal(row, "solve.plan.take"); Taken.Add(args); JsonNode given = JsonNode.Parse(args)!;
            if (Unknown is { } words && given["confirm"] == null) return new SentCall(SentState.Ended) { Receipt = of.Tell(row, words) with { Code = HandOver.Confirm } };
            of.Workspace++; int orbit = (int)given["orbit"]!;
            string? tool = (bool)given["tool"]! ? of.Of(orbit, "tool")!.ToJsonString() : null;
            return new SentCall(SentState.Ended) { Receipt = of.Tell(row) with { Tool = tool } };
        }

        // A step of the solver's own that finishes an orbit, as the window's one stream tells of it.
        public void Finish(int orbit, HistoryWay way = HistoryWay.Step, string? row = "turn.commit", long? same = null)
        {
            of.Left[orbit] = 0; of.State++; CommandReceipt receipt = of.Tell(row) with { Changed = HistoryChange.Mechanical, Way = way };
            Hand.Take(receipt); Hand.Finished(new SolveEvent("e", SolveKind.OrbitFinished, receipt.Moment, same ?? ++order, 1) { Receipt = receipt, Orbit = orbit });
        }
        public void Frames(bool busy = false) { of.Frames(); Hand.Step(busy); }
    }

    private const string P4Plans = """[{"set":"order","to":[7,12]},{"set":"note","orbit":12,"to":"From the top"},{"set":"tool","orbit":12,"to":{"record":"macro/three","version":2}},{"set":"buffers","orbit":12,"to":[4,9]}]""";

    private static (P4Host Host, P4Hand Hand) P4Sheet(string? edits = P4Plans, Action<P4Host>? as_ = null)
    {
        P4Host host = P4Open(edits, as_); var hand = new P4Hand(host); hand.Hand = new HandOver(host.Plan, hand); hand.Hand.Take(host.Tell()); host.Frames();
        return (host, hand);
    }

    private static (P4Host Host, K2RailHost Rail, PlanMap Map) P4Map(string? edits = null)
    {
        P4Host host = P4Open(edits); K2RailHost rail = K2RailOpen();
        return (host, rail, new PlanMap(rail.Rail, () => rail.Rail.Cells(false), host.Plan));
    }

    // Never 1: a place that the solver did not give.
    private static void AdrP4TheProgramNumbersNoTile()
    {
        var (host, rail, map) = P4Map(); int[] inRail = rail.Rail.Cells(false).Select(cell => cell.Orbit).ToArray();
        foreach (Action state in new Action[] { () => { }, () => { foreach (int orbit in new[] { 1, 4, 9, 20, 34 }) host.Left[orbit] = 0; host.Turn(); host.Frames(); }, () => { for (int i = 0; i < 35; i++) host.Left[i] = 35 - i; host.Turn(); host.Frames(); } })
        {
            state(); var (placed, others) = map.Tiles(); Equal(placed.Count, 0, "a tile has a number that nobody gave"); Sequence(others.Select(tile => tile.Orbit), inRail); Check(others.All(tile => tile.Number == null), "a number");
        }
        host.Plan.Set(PlanEdit.Order([20, 3])); host.Frames(); var now = map.Tiles(); Sequence(now.Placed.Select(tile => (tile.Orbit, tile.Number)), [(20, (int?)1), (3, 2)]);
        Sequence(now.Others.Select(tile => tile.Orbit), inRail.Where(orbit => orbit is not (20 or 3)), "the rail's order changed"); Sequence(rail.Rail.Cells(false).Select(cell => cell.Orbit), inRail, "the map changes the rail's order");
        foreach (string file in new[] { "app/Chrome/Model/PlanMap.cs", "app/Chrome/Model/HandOver.cs", "app/Chrome/Ui/OrbitMapView.cs", "app/Chrome/Ui/HandOverView.cs", "app/Chrome/Ui/PlanFields.cs" })
            Check(!System.Text.RegularExpressions.Regex.IsMatch(Read(file), @"OrderBy|\.Order\(\)|\.Sort\(|""[^""\n]*\b([Bb]est|[Ee]asiest|[Ss]hortest|[Rr]ecommend|[Ss]uggest|[Tt]ry)\b"), file + " ranks or proposes");
    }

    // P4.5, P4.6, P4.20.
    private static void AdrP4ATileSaysWhatIsSo()
    {
        var (host, rail, map) = P4Map("""[{"set":"order","to":[12]},{"set":"note","orbit":12,"to":"From the top\nthen the rest"},{"set":"aside","orbit":5,"to":true}]"""); host.Left[12] = 60; host.Left[7] = 0; host.Turn(); host.Frames();
        MapTile tile = map.Tile(12); Equal((tile.Number, tile.Says, tile.Note, tile.Time, tile.Aside), (1, "60 left", "From the top", "12 min", false)); Equal(map.Tile(7).Says, "finished"); Check(map.Tile(7).Finished && map.Tile(5).Aside, "finished and aside"); Equal(map.Tile(2).Lock, OrbitLock.Partial);
        Equal((PlanWords.Time(59), PlanWords.Time(60), PlanWords.Time(3600), PlanWords.Time(3600 * 1200 + 300)), ("under 1 min", "1 min", "1 h", "1,200 h 5 min"));
        Check(map.Tip(tile, false).Contains("then the rest", StringComparison.Ordinal) && map.Tip(tile, false).EndsWith("Press: its page", StringComparison.Ordinal), map.Tip(tile, false)); Equal(map.Tip(map.Tile(2), true), "Press: the locks that hold a part of it");
        // An earlier moment counts nothing, and Jumble says so and leaves the rest.
        host.State++; host.Tell(); rail.Change(); Equal((map.Tile(12).Left == null, map.Tile(12).Says, map.Tile(12).Note), (true, OrbitPlan.NotYet, "From the top"));
        host.Mode = rail.Mode = "jumble_on"; host.Turn(); rail.Change(); host.Frames(); K2RailFrames(rail); tile = map.Tile(12); Equal((tile.Left, tile.Says, tile.Number, tile.Note, tile.Time), ((int?)null, "not known with Jumble on", 1, "From the top", "12 min")); Equal(map.Head, "not known with Jumble on");
    }

    // P4.4 and P4.7: every tile has the same size, none lies over another, and a let-go is a gap of the order or none.
    private static void AdrP4TheTilesStandInTheirPlaces()
    {
        foreach (int width in new[] { 224, 320, 480, 584, 1200 }) foreach (int count in new[] { 0, 1, 4, 18, 35 })
        {
            int[] placed = Enumerable.Range(0, count).Reverse().ToArray(), others = Enumerable.Range(count, 35 - count).ToArray(); MapPlaces at = MapPlaces.Of(placed, others, width, 104, 64, 20, 6);
            Equal(at.Tiles.Count, 35); Equal(at.Tiles.Select(tile => (tile.At.Width, tile.At.Height)).Distinct().Count(), 1, "the tiles differ in size"); Check(at.Tiles.All(tile => tile.At.X >= 0 && tile.At.Right <= width && tile.At.Bottom <= at.High), "a tile stands outside");
            for (int i = 0; i < 35; i++) { PaneRect one = at.Tiles[i].At; Equal(at.At(one.X + one.Width / 2, one.Y + one.Height / 2), at.Tiles[i].Orbit); Check(!at.Tiles.Skip(i + 1).Any(two => two.At.X < one.Right && one.X < two.At.Right && two.At.Y < one.Bottom && one.Y < two.At.Bottom), "two tiles lie over each other"); }
            for (int i = 0; i < count; i++) Equal(at.Gap(at.Tiles[i].At.X + 2, at.Tiles[i].At.Y + 2, placed), i, "the gap before a tile"); if (count > 0) Equal(at.Gap(at.Tiles[count - 1].At.Right - 2, at.Tiles[count - 1].At.Bottom - 2, placed), count, "the gap at the end");
            Equal(at.Gap(5, at.Others.Y + 5, placed), null, "a place among those without one"); int from = at.Tiles[0].Orbit; var met = new HashSet<int> { from }; for (int i = 0; i < 40; i++) met.Add(from = at.Step(from, "Right")!.Value); Equal(met.Count, 35, "the keys do not reach each tile"); Equal(at.Step(from, "Home"), at.Tiles[0].Orbit);
            for (int i = 0; i < 40; i++) from = at.Step(from, "Up")!.Value; Equal(at.Tiles.Single(tile => tile.Orbit == from).At.Y, at.Tiles[0].At.Y, "Up does not lead to the top");
        }
    }

    // Never 2: each set of ticks sends what is ticked and nothing else.
    private static void AdrP4TheEightSetsOfTicks()
    {
        for (int set = 0; set < 8; set++)
        {
            var (host, hand) = P4Sheet(); bool orbit = (set & 1) != 0, tool = (set & 2) != 0, buffers = (set & 4) != 0; HandOver sheet = hand.Hand;
            hand.Finish(7); hand.Frames(); Check(sheet.Open, "the sheet does not come"); Equal((sheet.Title, sheet.Next!.Orbit), ("O07 is finished", 12)); Check(!new[] { "orbit", "tool", "buffers" }.Any(sheet.Ticked), "a tick stands already");
            if (orbit) Equal(sheet.Tick(HandOver.OrbitKey), HandOver.ToolKey, "the line to go on to"); if (tool) sheet.Tick(HandOver.ToolKey); if (buffers) sheet.Tick(HandOver.BuffersKey);
            Equal((sheet.Ticked("orbit"), sheet.Ticked("tool"), sheet.Ticked("buffers")), (orbit, orbit && tool, orbit && buffers), "the tool or the buffers go without their orbit"); sheet.Take();
            if (!orbit) { Equal((hand.Taken.Count, sheet.Open), (0, true), "something is taken without a tick"); continue; }
            Equal(hand.Taken.Count, 1); JsonNode sent = JsonNode.Parse(hand.Taken[0])!; Equal(((int)sent["orbit"]!, (bool)sent["tool"]!, (bool)sent["buffers"]!, sent["confirm"] == null), (12, tool, buffers, true)); Equal(sheet.Open, false, "the sheet stays");
            Sequence(hand.Chose.Select(one => (one.Record, one.Version)), tool ? [("macro/three", (long?)2)] : [], "the tool that was taken is the chosen one"); Equal((hand.Locks.Count, host.Sent.Count), (0, 0), "more than the take-over goes");
        }
        // The orbit's tick taken back takes the two others with it.
        var (_, again) = P4Sheet(); again.Finish(7); again.Frames(); again.Hand.Tick("orbit"); again.Hand.Tick("tool"); again.Hand.Tick("orbit"); again.Hand.Tick("orbit"); Check(!again.Hand.Ticked("tool"), "a tick comes back by itself");
        // A version that is gone, a pair with one side, and no entry at all have no tick.
        (P4Host gone, P4Hand of) = P4Sheet("""[{"set":"order","to":[7,12]},{"set":"tool","orbit":12,"to":{"record":"macro/three","version":2}},{"set":"buffers","orbit":12,"to":[4,null]}]""", one => one.Gone.Add("macro/three"));
        of.Finish(7); of.Frames(); of.Hand.Tick("orbit"); Equal((of.Hand.Tick("tool"), of.Hand.Tick("buffers")), ((string?)null, (string?)null)); Check(!of.Hand.Ticked("tool") && !of.Hand.Ticked("buffers"), "a tool that is gone is ticked"); Sequence(of.Said, [PlanWords.Missing, HandOver.OneSide]);
        of.Hand.Take(); Check(hand1(of.Taken.Single()), "a tool that is gone goes"); Equal(gone.Plan.Tile(12)!.Tool!.Name, "three", "another one stands in its place"); static bool hand1(string args) => !(bool)JsonNode.Parse(args)!["tool"]! && !(bool)JsonNode.Parse(args)!["buffers"]!;
        // Nothing in the order.
        (_, P4Hand none) = P4Sheet("""[{"set":"order","to":[7]}]"""); none.Finish(7); none.Frames(); Check(none.Hand.Open && none.Hand.Next == null, "the program names one"); none.Hand.Tick("orbit"); none.Hand.Take(); Equal(none.Taken.Count, 0);
    }

    private static void AdrP4TheSheetTakesNothingByItself()
    {
        var (host, hand) = P4Sheet(); hand.Finish(7); for (int i = 0; i < 50; i++) { hand.Frames(); host.Turn(); } Equal((hand.Taken.Count, hand.Locks.Count, hand.Chose.Count, host.Sent.Count), (0, 0, 0, 0)); Check(hand.Hand.Open, "a turn closes it");
        hand.Frames(); hand.Hand.Lock(); Sequence(hand.Locks, [7], "another orbit than the finished one"); Equal(hand.Hand.Rows().Count, 4); Check(hand.Hand.Rows().Single(row => row.Key == HandOver.NoteKey).Cells.All(cell => cell.Switch == SwitchSign.None), "the note has a tick"); hand.Hand.Leave(); Equal(hand.Hand.Open, false);
    }

    private static void AdrP4ATakeOverAsksForWhatItLetsGo()
    {
        var (_, hand) = P4Sheet(); hand.Roles = new(7, true, true, false, []); hand.Finish(7); hand.Frames(); hand.Hand.Tick("orbit"); hand.Hand.Take(); Equal(hand.Taken.Count, 0, "it goes before the answer"); Check(hand.Hand.Question!.Words.StartsWith("Take over for O12?", StringComparison.Ordinal) && hand.Hand.Question.Words.Contains("the Target and buffer A", StringComparison.Ordinal), hand.Hand.Question.Words);
        hand.Hand.Answer(false); Equal((hand.Taken.Count, hand.Hand.Open, hand.Hand.Ticked("orbit")), (0, true, true)); hand.Hand.Take(); hand.Hand.Answer(true); Equal(hand.Taken.Count, 1); Equal((bool?)JsonNode.Parse(hand.Taken[0])!["confirm"], true);
        // The host knows of a role that the window did not: its own words are the question, and it goes only on the answer.
        (_, hand) = P4Sheet(); hand.Unknown = "This lets buffer B go."; hand.Finish(7); hand.Frames(); hand.Hand.Tick("orbit"); hand.Hand.Take(); Check(hand.Hand.Question!.Words.Contains("buffer B", StringComparison.Ordinal), hand.Hand.Question.Words); Equal(hand.Hand.Open, true); hand.Frames(); hand.Hand.Answer(true); Equal((hand.Taken.Count, hand.Hand.Open), (2, false), string.Join("; ", hand.Said));
    }

    private static void AdrP4APlanThatChangedIsNotTaken()
    {
        // Between the press and the sending.
        var (host, hand) = P4Sheet(); hand.Finish(7); hand.Frames(); hand.Hand.Tick("orbit"); host.OnPrepare = () => { host.Writes("""[{"set":"order","to":[7,20,12]}]"""); host.Tell(); host.Frames(); }; hand.Hand.Take(); Equal((hand.Taken.Count, hand.Said[^1]), (0, OrbitPlan.Meanwhile)); Equal((hand.Hand.Next!.Orbit, hand.Hand.Ticked("orbit")), (20, false), "the tick goes over to another orbit");
        // The tool of a ticked line changes: its tick goes, and the orbit's stays.
        (host, hand) = P4Sheet(); hand.Finish(7); hand.Frames(); hand.Hand.Tick("orbit"); hand.Hand.Tick("tool"); hand.Hand.Tick("buffers"); host.Writes("""[{"set":"tool","orbit":12,"to":{"record":"macro/other","version":1}}]"""); host.Tell(); host.Frames(); Equal((hand.Hand.Ticked("orbit"), hand.Hand.Ticked("tool"), hand.Hand.Ticked("buffers")), (true, false, true));
        // Another solve is opened meanwhile.
        (host, hand) = P4Sheet(); hand.Finish(7); hand.Frames(); hand.Hand.Tick("orbit"); host.OnPrepare = () => { host.Opening = "o2"; hand.Hand.Take(host.Tell()); }; hand.Hand.Take(); Equal((hand.Taken.Count, hand.Hand.Open), (0, false));
    }

    // Never 4.
    private static void AdrP4TheSheetComesAfterAStepOnly()
    {
        foreach (HistoryWay way in Enum.GetValues<HistoryWay>().Where(way => way != HistoryWay.Step)) { var (_, no) = P4Sheet(); no.Finish(7, way); no.Frames(); Equal(no.Hand.Open, false, way + " brings it"); }
        foreach (string row in new[] { "session.open", "session.branch.take", "file.import" }) { var (_, no) = P4Sheet(); no.Finish(7, row: row); no.Frames(); Equal(no.Hand.Open, false, row + " brings it"); }
        // Two orbits of one step are one sheet.
        var (host, hand) = P4Sheet("""[{"set":"order","to":[7,9,12]}]"""); int comes = 0; hand.Hand.Comes += () => comes++; hand.Finish(7, same: 5); hand.Finish(9, same: 5); hand.Frames(); Equal((comes, hand.Hand.Title), (1, "O07, O09 are finished"));
        // Taken back it goes; the same step told again does not bring it a second time.
        host.Left[7] = host.Left[9] = 3; host.Turn(); host.Frames(); Equal(hand.Hand.Open, false, "it stands for an orbit that is not finished"); hand.Finish(7, HistoryWay.Redo, same: 5); hand.Frames(); Equal(comes, 1);
    }

    private static void AdrP4TheSheetWaits()
    {
        var (host, hand) = P4Sheet(); hand.Finish(7); for (int i = 0; i < 9; i++) hand.Frames(busy: true); Check(!hand.Hand.Open && hand.Hand.Waits, "it comes over a loose step"); hand.Frames(); Check(hand.Hand.Open, "it does not come later");
        (host, hand) = P4Sheet(); hand.Finish(7); hand.Frames(busy: true); host.Left[7] = 2; host.Turn(); hand.Frames(); Equal(hand.Hand.Open, false, "it comes for a step that was taken back"); Equal(hand.Hand.Waits, false);
        (host, hand) = P4Sheet(); hand.Finish(7); host.Opening = "o2"; hand.Hand.Take(host.Tell()); hand.Frames(); Equal(hand.Hand.Open, false, "another solve's sheet");
    }

    private static void AdrP4NoMoreOfTheSheet()
    {
        var (host, hand) = P4Sheet(); hand.Finish(7); hand.Frames(); hand.Hand.Never(); Equal(hand.Hand.Open, false); host.Frames(); Equal(host.Plan.Told, false); hand.Finish(12); hand.Frames(); Equal(hand.Hand.Open, false, "it comes again"); host.Plan.Set(PlanEdit.Told(true)); host.Frames(); host.Left[7] = 4; host.Turn(); hand.Finish(7); hand.Frames(); Check(hand.Hand.Open, "it cannot be turned on again");
    }

    // P5.24, P5.13: the window's locks.
    private static void AdrP4ALockThatHoldsAPart()
    {
        K2RailHost host = K2RailOpen(); host.Rail.Partly = orbit => orbit is 4 or 2; int shown = 0; host.Rail.Layers += () => shown++; Equal((K2RailCell(host, 4).Lock, K2RailCell(host, 2).Lock, K2RailCell(host, 5).Lock), (OrbitLock.Partial, OrbitLock.Whole, OrbitLock.None));
        host.Rail.Lock(4); Equal((host.Sent.Count, shown, host.Rail.Question), (0, 1, (RailQuestion?)null), "a press on a part changes a lock"); host.Rail.Lock(4, true); Equal(host.Sent.Count, 1, "the row cannot close the whole"); Check(host.Rail.Tip(4, true)!.EndsWith("Press: unlock O04", StringComparison.Ordinal) || host.Rail.Tip(4, true)!.Contains("lock", StringComparison.Ordinal), host.Rail.Tip(4, true)!);
    }

    private static void AdrP4NextIsOnItsOrbit()
    {
        K2RailHost host = K2RailOpen(); Check(host.Rail.Cells(false).All(cell => !cell.Next), "nobody kept a piece"); host.NextOrbit = 11; host.Change(); K2RailFrames(host); Sequence(host.Rail.Cells(false).Where(cell => cell.Next).Select(cell => cell.Orbit), [11]); Check(host.Rail.Tip(11, false)!.Contains("your Next is here", StringComparison.Ordinal), host.Rail.Tip(11, false)!);
    }

    // P4.18.
    private static void AdrP4WhereASolveOpens()
    {
        foreach (int? finished in new int?[] { null, 0, 1, 35 }) foreach (bool jumble in new[] { false, true }) foreach (bool practice in new[] { false, true })
            Equal(MapFirst.Opens(finished, jumble, practice), finished is 1 or 35 && !jumble && !practice, $"{finished} {jumble} {practice}");
    }

    private static void AdrP4TheOldPaneIsTheMap()
    {
        string old = WorkspaceSet.Parse(Read("data/design/workspaces.json")).Stored["finish-"].Replace("\"map\"", "\"orbits\"", StringComparison.Ordinal); Check(old.Contains("\"orbits\"", StringComparison.Ordinal) && WorkspaceSet.Holds(old, Parts.Map), "a stored arrangement of before loses the map");
        var model = new FrameModel(); model.AddDockPanel(DockSide.Right, "history"); Check(model.Apply(old), "it is refused"); Equal(K2EditorTree(model.Centre), "(pair | (map / record))");
    }

    // A control that nothing makes is none: the three parts are made where the others are, and their rows are the adapter's.
    private static void AdrP4TheThreePartsStandInTheProgram()
    {
        string parts = Repo(K2P4Shell + "ShellParts.cs"), own = Repo(K2P4Shell + "ShellAdapters.Rail.cs"), steps = Read("app/Chrome/Ui/FrameSteps.cs");
        foreach (string line in new[] { "new(Parts.Rail, chrome => ShellAdapters.Rail.Rail(chrome.Frame, chrome.Registry)", "new(Parts.Map, chrome => ShellAdapters.Rail.Map", "new(Parts.Handover, chrome => ShellAdapters.Rail.HandOver" }) Check(parts.Contains(line, StringComparison.Ordinal), line);
        foreach (string made in new[] { "new OrbitRail(_model", "new OrbitMapView(", "new HandOverView(", "new OrbitPlan(this)", "new HandOver(plan, this)", "_hand?.Finished(one)", "MapFirst.Opens(" }) Check(own.Contains(made, StringComparison.Ordinal), made);
        Check(Repo(K2P4Shell + "ShellAdapters.Services.cs").Contains("Rail.Plan?.Unsaved", StringComparison.Ordinal), "a close is silent about a note that is not saved");
        var registry = K2KeysRegistry(); registry.Relabel(PlanWords.RowWords); Equal((registry.Commands["solve.plan.set"].Label, registry.Commands["solve.plan.take"].Label), ("Orbit map", "Orbit done")); Check(own.Contains("registry.Relabel(PlanWords.RowWords)", StringComparison.Ordinal), "the finder has the rows under other names");
        foreach (string row in new[] { "solve.plan.set", "solve.plan.take" }) Check(!Instead.Rows.Contains(row), row + " is still not in this build"); Check(steps.Contains("Parts.Handover", StringComparison.Ordinal), "F7 does not reach the sheet");
    }
}
