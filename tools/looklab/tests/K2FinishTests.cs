using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 gap package 8a: the fifth layout, Finish, and the plain map of the 35 orbits in it. Each "never" of its brief has its
// test here. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2FinishTests() => new (string, Action)[]
    {
        (nameof(K2FinishASolversLayoutsStayAsTheyWere), K2FinishASolversLayoutsStayAsTheyWere),
        (nameof(K2FinishNoSavedLayoutHasItsId), K2FinishNoSavedLayoutHasItsId),
        (nameof(K2FinishIsKeptResetAndRestored), K2FinishIsKeptResetAndRestored),
        (nameof(K2FinishAChoiceMovesOnlyTheFrame), K2FinishAChoiceMovesOnlyTheFrame),
        (nameof(K2FinishTheMapSaysOnlyWhatIsSoNow), K2FinishTheMapSaysOnlyWhatIsSoNow),
        (nameof(K2FinishNotKnownIsNotZero), K2FinishNotKnownIsNotZero),
        (nameof(K2FinishTheProgramRearrangesNothing), K2FinishTheProgramRearrangesNothing),
        (nameof(K2FinishEveryPlaceIsThereAndReached), K2FinishEveryPlaceIsThereAndReached),
        (nameof(K2FinishTheBarHasFive), K2FinishTheBarHasFive),
        (nameof(K2FinishAPressOpensThePageOnce), K2FinishAPressOpensThePageOnce),
    };

    private static readonly string[] K2FinishFour = { "solve", "script", "analyse", "reference" };
    private static string K2FinishId(WorkspaceSet of) => of.Order.Single(id => of.Names[id] == Rooms.Name(Room.Review));
    // What ChromeFrame.OwnHolds answers: whether the layout's own arrangement has the map.
    private static bool K2FinishHas(K2C1Window window) => WorkspaceSet.Holds(window.Layouts.Stored.GetValueOrDefault(window.Layout) ?? window.Keeps!.Stored(window.Layout), OrbitMap.Pane);

    // Never 1: the solver's file from before this package. Its four are as the solver left them, the fifth is as shipped, and the
    // solver's own layout with the same name hides nothing.
    private static void K2FinishASolversLayoutsStayAsTheyWere()
    {
        WorkspaceSet shipped = K2C1Product().Layouts; string id = K2FinishId(shipped), mine = LayoutKeeps.FileId("Finish", K2FinishFour.Append("gallery").Contains), script = shipped.Stored["script"];
        var was = new K2C1Custom('a')
        {
            Layouts = new() { ["solve"] = ("Solve", script), ["script"] = ("Script", K2C1Stacked), ["analyse"] = ("Look", K2C1Stacked), ["reference"] = ("Learn", script), [mine] = ("Finish", K2C1Stacked) },
        };
        var host = new K2C1Host(was); string file = host.File.Text; var window = new K2C1Window(host);
        Check(window.Layouts.Order.Contains(id) && K2C1Same(window.Layouts.Stored[id], shipped.Stored[id]), "the fifth layout is not as the program ships it beside the solver's own: " + window.Tabs);
        foreach (var (own, (name, arrangement)) in was.Layouts) { Check(K2C1Same(window.Layouts.Stored[own], arrangement), "the solver's " + own + " is changed"); Equal(window.Layouts.Names[own], name); }
        Equal((window.Layout, window.Layouts.Order.Count), ("solve", shipped.Order.Count + 1), "the layout at the start, and how many there are");
        window.Pick(id); window.Pick(mine); window.Pick("solve"); Equal((host.File.Text, string.Join("; ", window.Overlay.Lost)), (file, ""), "the solver's file, and what closing lets go");
        // Safe mode has the five as they ship, and none of the solver's.
        var safe = new K2C1Window(new K2C1Host(was), safeMode: true); Sequence(safe.Layouts.Order, shipped.Order); Check(safe.Layouts.Order.All(one => K2C1Same(safe.Layouts.Stored[one], shipped.Stored[one])), "a layout in safe mode is not as shipped");
    }

    // An earlier version of the program gave the solver's saved layouts their ids without knowing this one.
    private static void K2FinishNoSavedLayoutHasItsId()
    {
        string id = K2FinishId(K2C1Product().Layouts);
        foreach (string name in new[] { "Finish", "finish", " FINISH ", "Finish-", "-finish-", "finish -", "Fi nish", id })
            for (int taken = 0; taken < 3; taken++) { int left = taken; Check(LayoutKeeps.FileId(name, _ => left-- > 0) != id, $"a layout that was saved as \"{name}\" has the id of the shipped one"); }
        Check(id.All(c => char.IsAsciiLetterLower(c) || char.IsAsciiDigit(c) || c is '-' or '_'), "the solver's file takes no such id: " + id);
    }

    // It is kept, put back and restored as each of the others is.
    private static void K2FinishIsKeptResetAndRestored()
    {
        foreach (string id in new[] { "analyse", K2FinishId(K2C1Product().Layouts) })
        {
            var host = new K2C1Host(); var window = new K2C1Window(host); string own = window.Layouts.Stored[id]; window.Pick(id); window.Tracker.Record(); string stands = window.Model.Store();
            window.Arrange(.7); Check(window.Overlay.Lost.Count == 1, id + ": a rearranged layout is not told at the close"); window.ResetLayout(id); window.Tracker.Record(); Equal((window.Model.Store(), window.Overlay.Lost.Count), (stands, 0), id + ": reset");
            window.Arrange(.7); window.Pick("solve"); window.Pick(id); Equal(window.Model.PairRatio, .7, id + ": chosen again"); window.Tracker.Record(); window.Keep(); Equal(window.Overlay.Lost.Count, 0, id + ": kept");
            var next = new K2C1Window(host.Reopened()); next.Pick(id); Equal(next.Model.PairRatio, .7, id + ": the next start"); next.Back("layouts." + id); Check(K2C1Same(next.Layouts.Stored[id], own), id + ": put back"); Equal(next.Model.PairRatio, .5, id + ": put back");
        }
    }

    // Never 2: a choice asks the host for nothing, and the layouts that are left keep what they had. The views stand as in Solve.
    private static void K2FinishAChoiceMovesOnlyTheFrame()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); string id = K2FinishId(window.Layouts); window.Arrange(.7); window.Pick("script"); window.Arrange(.3); int steps = window.Steps.Length; host.Calls.Clear();
        window.Pick(id); Equal((host.Calls.Count, window.Overlay.Lost.Count), (0, 2), "a choice of Finish"); Equal((window.Model.PairArrangement, window.Model.PairRatio), ("side", .5), "the two views");
        window.Pick("solve"); Equal(window.Model.PairRatio, .7); window.Pick("script"); Equal(window.Model.PairRatio, .3); Equal(steps, window.Steps.Length, "a choice of a layout is a step");
        // The map asks nothing and sends nothing when it is drawn.
        K2RailHost solve = K2RailOpen(); int reads = solve.Reads; OrbitMap.Head(solve.Rail); foreach (RailCell cell in solve.Rail.Cells(false)) { OrbitMap.Words(cell, solve.Rail); OrbitMap.Tip(cell, solve.Rail); }
        Equal((solve.Sent.Count, solve.Reads, solve.Said.Count), (0, reads, 0), "the map, drawn");
        // Whoever hears of the choice in the window arranges panes, and nothing else; the first one is the private record of a unit, and the last ends what a style plays.
        string[] heard = System.IO.Directory.GetFiles(System.IO.Path.Combine(Root, "renderer/shell/project"), "*.cs").Concat(System.IO.Directory.GetFiles(System.IO.Path.Combine(Lab, "app/Chrome"), "*.cs", System.IO.SearchOption.AllDirectories))
            .SelectMany(System.IO.File.ReadLines).Where(line => line.Contains("WorkspaceSelected +=", StringComparison.Ordinal)).Select(line => line.Trim()).ToArray();
        Sequence(heard, new[] { "chrome.Frame.WorkspaceSelected += _ => Shown();", "frame.WorkspaceSelected += _ => show();", "frame.WorkspaceSelected += Left;" }, "what hears of a choice: " + string.Join(" | ", heard));
    }

    private static string K2FinishWords(K2RailHost host, int orbit) => OrbitMap.Words(K2RailCell(host, orbit), host.Rail);
    private static string K2FinishAll(IRailSource source) => string.Join("\n", source.Cells(false).Select(cell => OrbitMap.Words(cell, source)).Append(OrbitMap.Head(source)));

    // Never 3: "finished" is said only of the state that the numbers are of, and goes with an undo.
    private static void K2FinishTheMapSaysOnlyWhatIsSoNow()
    {
        K2RailHost host = K2RailOpen(); int Pieces(int orbit) => Atlas.Orbits[orbit].Pieces;
        foreach (JsonNode? row in K2RailRecorded()["value"]!["facts"]!["orbits"]!.AsArray())
        {
            int orbit = (int)row!["orbit"]!, left = Pieces(orbit) - (int)row["home"]!; Equal(K2FinishWords(host, orbit), left == 0 ? "finished" : left.ToString("N0", CultureInfo.InvariantCulture) + " left", OrbitAtlas.Name(orbit));
        }
        Check(!host.Rail.Cells(false).Any(cell => cell.Solved), "the recorded solve has a finished orbit, so this proves less"); Equal(OrbitMap.Head(host.Rail), "0 of 35 finished");
        // An orbit becomes finished, and the solver takes it back.
        host.Home(5, Pieces(5)); host.Rail.Take(host.Receipt()); Check(!Regex.IsMatch(K2FinishAll(host.Rail), "(?<!was )finished"), "an orbit is finished before it is counted"); K2RailFrames(host);
        Equal((K2FinishWords(host, 5), OrbitMap.Head(host.Rail)), ("finished", "1 of 35 finished"));
        host.Home(5, Pieces(5) - 1); host.Rail.Take(host.Receipt()); Equal((K2FinishWords(host, 5), OrbitMap.Head(host.Rail)), ("was finished", SolveRail.EarlierState), "after an undo, before the count");
        Check(!Regex.IsMatch(K2FinishAll(host.Rail), "(?<!was )finished") && OrbitMap.Stale(host.Rail), "the map says finished of the state before"); K2RailFrames(host); Equal((K2FinishWords(host, 5), OrbitMap.Head(host.Rail)), ("1 left", "0 of 35 finished"), "after an undo");
        // The number is the host's own for every orbit and every count, never rounded to none.
        foreach (OrbitFacts facts in Atlas.Orbits) for (int home = 0; home < facts.Pieces; home++)
            if (OrbitMap.Left(new RailCell(0, "", "", (double)(facts.Pieces - home) / facts.Pieces, false, OrbitLock.None, false, false, "open"), facts.Pieces) != facts.Pieces - home) Check(false, $"{facts.Pieces - home} of {facts.Pieces} is another number");
        // The lock and the working orbit are the rail's own.
        Sequence(host.Rail.Cells(false).Where(cell => OrbitMap.Name(cell).EndsWith(" · locked", StringComparison.Ordinal)).Select(cell => cell.Orbit).Order(), new[] { 2, 30 });
        Check(OrbitMap.Tip(K2RailCell(host, 33), host.Rail).EndsWith("press: what is left", StringComparison.Ordinal), "the working orbit: " + OrbitMap.Tip(K2RailCell(host, 33), host.Rail));
    }

    private sealed class K2FinishCells(string? note, params RailCell[] cells) : IRailSource
    {
        public event Action? Changed { add { } remove { } }
        public OrbitAtlas Atlas => Program.Atlas;
        public string? Note => note;
        public RailQuestion? Question => null;
        public IReadOnlyList<RailCell> Cells(bool byId) => cells;
        public RailPress Press(int orbit) => RailPress.Done;
        public int? Answer(bool yes) => null;
    }

    // Never 3: a number that is not known is none, and the head says why.
    private static void K2FinishNotKnownIsNotZero()
    {
        void Nothing(IRailSource rail, string why, string when) { Equal(OrbitMap.Head(rail), why, when); Check(!Regex.IsMatch(K2FinishAll(rail), "[0-9]|finished"), when + ": the map has a number: " + K2FinishAll(rail)); }
        var none = new K2RailHost(); none.Rail = new SolveRail(Atlas, none); Nothing(none.Rail, SessionRows.NoSession, "before any receipt"); none.Rail.Take(none.Receipt()); Nothing(none.Rail, SolveRail.NotRead, "before the first reading");
        Nothing(K2RailOpen(host => host.Counts["facts"] = null).Rail, SolveRail.NotKnown, "no counts"); Nothing(K2RailOpen(host => host.Fails = "the host is busy").Rail, "the host is busy", "a reading that failed");
        Nothing(K2RailOpen(host => host.Mode = "jumble_on").Rail, SolveRail.JumbleOff, "Jumble is on");
        K2RailHost open = K2RailOpen(); open.Opening = "o2"; open.Rail.Take(open.Receipt()); Nothing(open.Rail, SolveRail.NotRead, "another solve"); open.Rail.Close(); Nothing(open.Rail, SessionRows.NoSession, "no solve");
        // One orbit alone is not known, and one whose pieces are all in their places is not finished yet: neither has a number.
        static RailCell Cell(int orbit, double? level, bool solved) => new(orbit, OrbitAtlas.Name(orbit), "", level, solved, OrbitLock.None, false, false, solved ? "solved" : "unknown_frame");
        var some = new K2FinishCells(null, Cell(0, 0, true), Cell(1, null, false), Cell(2, 0, false));
        Sequence(some.Cells(false).Select(cell => OrbitMap.Words(cell, some)), new[] { "finished", OrbitMap.NotKnown, OrbitMap.NotKnown }); Equal(OrbitMap.Head(some), "1 of 35 finished, 2 not known");
    }

    // Never 4: the steps of solving go to each layout by themselves, but not to one that has the map in their place. So nothing in
    // it is the program's rearrangement, and what the solver does there is told as theirs.
    private static void K2FinishTheProgramRearrangesNothing()
    {
        var (window, model, asks) = K2EditorOpened(); string id = K2FinishId(window.Layouts); var steps = new SolvingSteps(model); model.Changed += steps.Follow; bool Stands(bool changed = false) => steps.Stand(window.Layout, changed, K2FinishHas(window));
        window.Pick(id); string own = K2EditorTree(model.Centre); Check(!Stands() && !steps.Owed && !model.IsOpen(SolvingSteps.Pane), "the steps come into Finish: " + K2EditorTree(model.Centre)); Equal((K2EditorTree(model.Centre), asks()), (own, ""), "Finish, chosen");
        // Rearranged, left and chosen again, or as it was kept: the steps are not given later either.
        Check(!Stands(true) && !steps.Owed, "the steps are owed to a rearranged Finish"); steps.Give(id); Equal(K2EditorTree(model.Centre), own);
        // The others have them as before, and a preview goes to its own place.
        window.Pick("solve"); Check(Stands() && model.IsOpen(SolvingSteps.Pane), "Solve has no steps"); Equal(asks(), "", "the steps in Solve"); window.Pick(id); Stands(); Equal((K2EditorTree(model.Centre), asks()), (own, ""), "Finish after Solve");
        model.Bring(SolvingSteps.Preview); Equal(asks(), "", "a preview in Finish"); model.Itself(() => model.Close(SolvingSteps.Preview)); Equal((K2EditorTree(model.Centre), asks()), (own, ""), "a preview that ends");
        // The solver's own hand there is the solver's: the steps, and the map closed. A layout that they save from it is without the steps as well.
        model.Drop(SolvingSteps.Pane, FrameModel.Pair, DropZone.Right); Check(!Stands(true), "steps that the solver opened count as the program's"); Equal(asks(), "Layout Review: panes rearranged", "steps that the solver opened");
        model.Close(SolvingSteps.Pane); model.Close(OrbitMap.Pane); Equal(asks(), "Layout Review: panes rearranged", "the map, closed"); Check(!Stands(true) && !steps.Owed, "the steps come where the solver closed the map");
        window.ResetLayout(id); window.SaveAs("Last orbits"); Check(!Stands() && !model.IsOpen(SolvingSteps.Pane), "the steps come into a layout that was saved from Finish");
    }

    // Never 5: each pane and panel that it names is in the window and in the Look Lab, the map is filled and each of its cells acts.
    private static void K2FinishEveryPlaceIsThereAndReached()
    {
        WorkspaceSet shipped = K2C1Product().Layouts; string id = K2FinishId(shipped); JsonNode arrangement = JsonNode.Parse(shipped.Stored[id])!, docks = arrangement["docks"]!; var model = new FrameModel(); model.AddDockPanel(DockSide.Right, "history"); Check(model.Apply(shipped.Stored[id]), "it is refused");
        Equal(K2EditorTree(model.Centre), "(pair | (orbits / record))"); Equal(((string?)docks["left"], (string?)docks["right"], (string?)docks["bottom"]), (null, "history", null));
        string shell = Repo("renderer/shell/project/ShellChrome.cs"), lab = Repo("tools/looklab/app/Live/LabFrame.cs"), parts = Repo("renderer/shell/project/ShellParts.cs");
        foreach (var (pane, title) in new[] { (OrbitMap.Pane, "Orbits"), ("record", "Record") }) Check(parts.Contains($"(\"{pane}\", \"{title}\")", StringComparison.Ordinal) && lab.Contains($"(\"{pane}\", \"{title}\",", StringComparison.Ordinal), "no window has the pane " + pane);
        Check(!shell.Contains(id, StringComparison.Ordinal) && !shell.Contains("OrbitMap", StringComparison.Ordinal), "ShellChrome.cs has a case of the fifth layout's own");
        K2P4InOrder(Repo("renderer/shell/project/ShellAdapters.Rail.cs"), "the map of the open solve", "_rail = new OrbitRail(_model", "frame.SetContent(OrbitMap.Pane, _map = new OrbitMapPane(_rail, ", "_model?.Step(_map?.IsVisibleInTree() == true || _rail?.IsVisibleInTree() == true,");
        K2P4InOrder(Repo("tools/looklab/app/Live/LabSolve.cs"), "the map of the sample", "frame.SetPairHead(Rail);", "frame.SetContent(OrbitMap.Pane, new OrbitMapPane(Rail, ");
        K2P4InOrder(Repo("tools/looklab/app/Chrome/Ui/OrbitMapPane.cs"), "a cell of the map", "ChromeWidgets.Tool(", ".Pressed += () => { open(orbit);");
        // The rail's hover text says what the press does; the sample has none of its own, and the map says it there.
        var sample = new SampleRail(new SolvingDemo(Atlas)); Check(sample.Cells(false).All(cell => OrbitMap.Tip(cell, sample).Contains("ress: ", StringComparison.Ordinal)), "a cell of the sample does not say what a press does");
    }

    // The bar has the four rooms, each with its picture; the key and the ring's place go by the same order. The help, and the Gallery, a page of
    // the program's own parts, have no tab and are still chosen by key, from the ring and by the search.
    private static void K2FinishTheBarHasFive()
    {
        var (shipped, keys, registry, _) = K2C1Product(); string id = K2FinishId(shipped); string[] bar = shipped.Order.Where(shipped.InBar).ToArray(); Sequence(bar, K2FinishFour.Append(id).Except(new[] { "reference" }), "the bar: " + string.Join(", ", bar));
        JsonNode icons = JsonNode.Parse(Repo("tools/looklab/data/design/icons.json"))!["icons"]!, rows = JsonNode.Parse(Repo("tools/looklab/data/design/command-icons.json"))!; string used = rows.ToJsonString(); JsonObject signs = JsonNode.Parse(Repo("tools/looklab/data/design/styles/plain/icons.json"))!["signs"]!.AsObject();
        for (int i = 0; i < bar.Length; i++)
        {
            string layout = "layout:" + bar[i]; Equal(keys.Resolve((shipped.Order.ToList().IndexOf(bar[i]) + 1).ToString(CultureInfo.InvariantCulture), new[] { "global" })?.Argument, layout, "the key"); Check(icons["workspace." + bar[i]] != null && used.Contains($"\"workspace.set {layout}\":\"workspace.{bar[i]}\"", StringComparison.Ordinal), bar[i] + " has no picture");
            foreach (string step in new[] { "full", "simple" }) Check(signs.Count(sign => sign.Value![step]!.ToJsonString() == signs["workspace." + bar[i]]![step]!.ToJsonString()) == 1, bar[i] + " has the picture of something else");
        }
        foreach (string file in new[] { "keymap.json", "keymap-d03.json" })
        {
            JsonNode map = JsonNode.Parse(Repo("tools/looklab/data/design/" + file))!; string[] ring = map["radials"]!.AsObject().SelectMany(of => of.Value is JsonArray list ? list : of.Value!["entries"]!.AsArray()).Select(entry => (string?)entry!["argument"] ?? "").Where(argument => argument.StartsWith("layout:", StringComparison.Ordinal)).ToArray();
            Sequence(ring, shipped.Order.Select(one => "layout:" + one), file + ": the ring: " + string.Join(", ", ring)); JsonNode five = map["bindings"]!.AsArray().Single(bound => (string)bound!["key"]! == "5" && (string)bound["context"]! == "global")!; Equal(((string?)five["argument"], (string?)five["label"]), ("layout:" + id, "Room: Review"), file);
        }
        // A set that comes back from the host has no word of the bar, so the frame asks the one that the program ships.
        Check(Repo("tools/looklab/app/Chrome/Ui/ChromeFrame.cs").Contains("if (!shipped.InBar(id) && id != Workspace) continue;", StringComparison.Ordinal), "the bar does not ask the shipped set"); Check(shipped.InBar("mine"), "a layout of the solver's has no tab");
        Refuse(() => WorkspaceSet.Parse(Repo("tools/looklab/data/design/workspaces.json").Replace("\"bar\": false", "\"bar\": 0", StringComparison.Ordinal)), "bar is true or false");
    }

    // A press on the map is the rail's own press, with its question. The page then opens for the orbit that was pressed, once, and never
    // for a press that came to nothing.
    private static void K2FinishAPressOpensThePageOnce()
    {
        (K2RailHost, OrbitWish) Asked(int orbit, Action<K2RailHost>? change = null) { K2RailHost of = K2RailOpen(change); var made = new OrbitWish(of.Rail); made.Ask(orbit); of.Rail.Press(orbit); return (of, made); }
        var (host, wish) = Asked(33); Equal((wish.Met(), wish.Met(), host.Sent.Count), (33, null, 0), "the working orbit");
        // With roles named it asks; the page waits for the answer and for the reading after it.
        (host, wish) = Asked(5); Check(host.Rail.Question is { Orbit: 5 } && host.Sent.Count == 0, "a press lets roles go unasked"); Equal(wish.Met(), null, "asked"); host.Rail.Answer(true); Equal((wish.Met(), host.Sent.Count), (null, 1), "not read yet"); K2RailFrames(host); Equal((wish.Met(), wish.Met()), (5, null), "the page of O05");
        // Stay, a refusal, another solve, and another press: nothing opens later.
        void Never(K2RailHost of, OrbitWish made, string when) { K2RailFrames(of); Equal(made.Met(), null, when); of.Change(() => of.Orbit = 5); K2RailFrames(of); Equal(made.Met(), null, when + ", and O05 is worked on later"); }
        (host, wish) = Asked(5); host.Rail.Answer(false); Never(host, wish, "Stay");
        (host, wish) = Asked(5, of => of.Busy = "a turn runs"); Equal(host.Said.Count, 1, "a refusal is said"); host.Busy = null; Never(host, wish, "a refusal");
        (host, wish) = Asked(5); host.Opening = "o2"; host.Rail.Take(host.Receipt()); Never(host, wish, "another solve"); (host, wish) = Asked(5); wish.Drop(); Never(host, wish, "a press on the rail itself");
    }
}
