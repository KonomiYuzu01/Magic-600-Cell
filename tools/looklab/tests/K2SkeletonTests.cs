using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell;
using K0Seats = Magic600.Chrome.Seats;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

// K0, the skeleton of the window (docs/progress/1.0/adr-round/K0.md): rooms, seats, parts, floor plans, and the one place where a part asks
// for its look. What must never happen is in section 3 of that file; the numbers in the names are those of its section 4.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2SkeletonTests() => new Action[]
    {
        K0T1EveryOldArrangementOpens, K0T1EveryPanelOfTodayHasAPartOrIsNamed, K0T2TheTableOfPartsIsTheFilesTable, K0T2ThePlansGiveWayAsTheFileSays,
        K0T2TheFilesOfTheStylesAreThePartsFile, K0T2TheThirdViewOpensInThePlaceOfTheViews, K0T2EveryPlanStandsInEveryWindow, K0T2EveryPlanStandsWithAndWithoutTheRest, K0T2AFaultyPlanFallsBackToPlain, K0T2SharesNeverGoUnderTheLeast,
        K0T2NothingChangesWhileAnEdgeIsDragged, K0T2APlanSaysWhereTheThirdViewStands, K0T2TheBandHasALineOfItsOwn, K0T2PartsOfASeatStandTogether, K0T2WhatStandsRoundAViewLeavesItWhole, K0T3TheKeysOfTheSecondWindow, K0T3AUnitLeavesAndComesHomeWhole, K0T4APreviewHasItsPlaceOrSaysSo, K0T4WhatHasNothingIsNoTab, K0T4SafeModeIsPlainForEveryPart, K0TheKeyboardGoesFromSeatToSeat, K0T4AWrongFileOfPlansIsSaidOnce, K0T4ADrawerFollowsTheText, K0T4AnotherStyleNeedsNoOtherPart, K0RoomsKeepTheirOldIds,
        K0NeedsGrowAndTheSwitchAddsNothing, K0WhatCameIsThereAtTheNextStart, K0T1AGonePaneIsNotDrawnAndKept, K0PlainAnswersEveryQuestion, K0OutlinesTellInsideFromOutside, K0T1WhatHasNoPlaceIsSaidAndKept, K0T1ThePairKeepsItsPlace, K0T6TheOneRowOfTheRooms, K0T6ThePictureStandsBesideTheWork, K0T6FocusLeavesTheViewsAlone, K0T6TheViewsComeBackLarge, K0T6WhatIsMadeAndNotPlacedGoes,
        K0T3EveryPartStandsOnce, K0T3ASeatKeepsItsTabAndOneDrawerIsOpen, K0T5AFormIsMadeOnce, K0T5TheGroundLiesBesideAnOutline, K0T5TheShellAsksTheFrame,
    }.Select(run => (run.Method.Name, run));

    private const string K0Parts = "docs/progress/1.0/k2-style-parts.json", K0Plain = "data/design/styles/plain/plans.json";
    // The one of these windows where a further view may have no room: then the pane that draws says so.
    private static readonly (int Width, int Height, double Text) K0Tight = (960, 600, 1.5);
    private static readonly (int Width, int Height, double Text)[] K0Windows = { (960, 600, 1), (1280, 720, 1), (1920, 1080, 1), (1280, 720, 1.5), (960, 600, 1.5) };
    private static PlanWindow K0Window((int Width, int Height, double Text) of) => new(of.Width, of.Height, of.Text);
    private static PlanSet K0PlainPlans() => PlanSet.Load(FileAt(K0Plain));
    private static PlainStyle K0PlainStyle() => new(SettingsLook().Resolve(), MotionTable.Parse(Read("data/design/motion.json"), Design));

    // The six styles of the parts file, each from its own file over `plain`, as the window reads them.
    private static IReadOnlyList<(string Style, PlanSet Plans)> K0Styles()
    {
        using JsonDocument file = JsonDocument.Parse(Repo(K0Parts)); JsonElement root = file.RootElement; PlanSet plain = K0PlainPlans();
        return root.GetProperty("plans").EnumerateArray().Select(plan => plan.GetProperty("style").GetString()!).Distinct().Select(style => (style, PlanSet.Load(FileAt($"data/design/styles/{style}/plans.json"), plain))).ToArray();
    }

    // ----- 1: old arrangements -----

    // What the data and the present tests store, and what a solver may have made: 200 frames after twenty random acts each.
    private static IReadOnlyList<string> K0Stored()
    {
        var all = new List<string> { K2C1Stacked };
        WorkspaceSet shipped = WorkspaceSet.Load(FileAt("data/design/workspaces.json")); all.AddRange(shipped.Order.Select(id => shipped.Stored[id]));
        void Find(JsonNode? node)
        {
            if (node is JsonArray list) foreach (JsonNode? one in list) Find(one);
            if (node is not JsonObject held) return;
            if (held.ContainsKey("docks") && held.ContainsKey("centre")) all.Add(held.ToJsonString());
            foreach (var one in held) Find(one.Value);
        }
        Find(JsonNode.Parse(Repo("renderer/bridge/host/tests/data/window-kept.json")));
        Check(all.Count >= 10, "the kept windows are not found: " + all.Count);
        var random = new Random(600);
        for (int i = 0; i < 200; i++) all.Add(K0RandomFrame(random).Store());
        return all;
    }

    private static readonly (DockSide Side, string Id)[] K0Docks =
    {
        (DockSide.Left, "library"), (DockSide.Left, "scripts"), (DockSide.Left, "tokens"), (DockSide.Left, "jumble.word"), (DockSide.Left, "jumble.corrections"), (DockSide.Right, "history"), (DockSide.Right, "inspector"),
        (DockSide.Right, "slot.1"), (DockSide.Right, "slot.2"), (DockSide.Right, "tune"), (DockSide.Right, "appearance"), (DockSide.Right, "tuning"), (DockSide.Right, "cards"), (DockSide.Right, "focus_layer.editor"),
        (DockSide.Bottom, "problems"), (DockSide.Bottom, "console"), (DockSide.Bottom, "tasks"), (DockSide.Bottom, "jumble.cap_map"),
    };
    private static readonly string[] K0Panes = { "editor", "preview", "canvas", "scriptview", "greybox", "orbits", "record", "steps", "research", "reference", "history.view", "OwnView", "gallery" };
    private static FrameModel K0Frame() { var frame = new FrameModel(); foreach (var (side, id) in K0Docks) frame.AddDockPanel(side, id); return frame; }
    private static FrameModel K0RandomFrame(Random random)
    {
        FrameModel frame = K0Frame(); T Any<T>(IReadOnlyList<T> of) => of[random.Next(of.Count)];
        for (int act = 0; act < 20; act++)
            switch (random.Next(5))
            {
                case 0: var dock = Any(K0Docks); frame.ToggleDock(dock.Side, dock.Id); break;
                case 1: case 2: frame.Drop(Any(K0Panes), Any(frame.Centre.Panes().ToArray()), Any(Enum.GetValues<DropZone>())); break;
                case 3: frame.SetPairArrangement(Any(FrameModel.PairArrangements), .2 + .6 * random.NextDouble()); break;
                default: frame.Close(Any(K0Panes)); break;
            }
        return frame;
    }

    private static void K0T1EveryOldArrangementOpens()
    {
        foreach (string stored in K0Stored())
        {
            FrameModel frame = K0Frame(); Check(frame.Apply(stored), "an old arrangement no longer opens: " + frame.Refusal + "\n" + stored);
            Check(frame.IsOpen(FrameModel.Pair), "the views are gone in " + stored);
            string[] names = frame.Docks.Values.Select(dock => dock.Open).OfType<string>().Concat(frame.Centre.Panes()).ToArray();
            string[] own = { "jumble.word", "jumble.corrections", "focus_layer.editor", "gallery" };
            // Every name has a part, or the window holds it itself, or it is said; and one that is said is still stored.
            IReadOnlyList<string> homeless = Parts.Homeless(names, own.Contains);
            foreach (string name in names.Where(name => name != FrameModel.Pair && !own.Contains(name))) Check(Parts.OfStored(name) is { } part ? Parts.Knows(part) && !homeless.Contains(name) : homeless.Contains(name), name + " is lost without a word");
            foreach (string name in homeless) { Check(Parts.Gone.ContainsKey(name), name + " has no place, and nobody decided that"); Check(frame.Store().Contains('"' + name + '"', StringComparison.Ordinal), name + " is no more in what is stored"); }
        }
    }

    // Never: a stored arrangement of an older build that opens as something else without a word.
    private static void K0T1WhatHasNoPlaceIsSaidAndKept()
    {
        // A window without the places that step 8 takes away, and without the panels of a window with Jumble.
        FrameModel Later() { var frame = new FrameModel(); foreach (var (side, id) in K0Docks) if (!Parts.Gone.ContainsKey(id) && !id.StartsWith("jumble.", StringComparison.Ordinal)) frame.AddDockPanel(side, id); return frame; }
        int said = 0;
        foreach (string stored in K0Stored())
        {
            FrameModel before = K0Frame(), frame = Later(); before.Apply(stored); Check(frame.Apply(stored), "an old arrangement no longer opens: " + frame.Refusal);
            string[] lost = before.Docks.Values.Select(dock => dock.Open).OfType<string>().Except(frame.Docks.Values.Select(dock => dock.Open).OfType<string>()).OrderBy(id => id, StringComparer.Ordinal).ToArray();
            Sequence(frame.Missing.OrderBy(id => id, StringComparer.Ordinal), lost, "a panel is gone from " + stored); Equal(frame.Store(), before.Store(), "what the window has no place for is not stored on");
            string? line = Parts.GoneLine("Solve", frame.Missing); Check((line == null) == (lost.Length == 0) && lost.All(id => line!.Contains(Parts.NameOf(id), StringComparison.Ordinal)), "no word of " + string.Join(", ", lost)); if (line != null) said++;
            // Back in a window that has it, all is as it was; and what the solver opens in its place stays.
            FrameModel again = K0Frame(); again.Apply(frame.Store()); Equal(again.Store(), before.Store());
            if (frame.Docks[DockSide.Right].Missing != null) { frame.ShowDock(DockSide.Right, "history"); Check(frame.Docks[DockSide.Right].Missing == null && frame.Store().Contains("\"right\":\"history\"", StringComparison.Ordinal), "the solver's own panel is not kept"); }
        }
        Check(said > 20, "no arrangement had a panel that is gone: " + said);
        Equal(Parts.GoneLine("Mine", new[] { "inspector" }), "Mine also had Inspector, for which this window has no place. The layout keeps it"); Equal(Parts.GoneLine("Mine", new[] { "inspector", "canvas", "slot.2" }), "Mine also had Inspector, Canvas and Script panel 2, for which this window has no place. The layout keeps them");
        // The window says it where a layout is opened.
        string frameSource = Read("app/Chrome/Ui/ChromeFrame.cs"); Check(frameSource[frameSource.IndexOf("public bool SelectWorkspace(", StringComparison.Ordinal)..].Split("return true;")[1].Contains("SayMissing(id)", StringComparison.Ordinal), "a layout opens without a word of what it lost");
    }

    private static void K0T1ThePairKeepsItsPlace()
    {
        FrameModel frame = K0Frame(); string main = frame.Store(); Check(!main.Contains("place", StringComparison.Ordinal), "an arrangement from before is written in another way");
        Check(frame.SetPairPlace("corner") && frame.Store().Contains("\"place\":\"corner\"", StringComparison.Ordinal), "the corner is not stored"); FrameModel other = K0Frame(); Check(other.Apply(frame.Store()) && other.PairPlace == "corner" && other.Store() == frame.Store(), "the corner is lost");
        Check(other.Apply(main) && other.PairPlace == "main" && other.Store() == main, "an arrangement without the key keeps the corner of the one before"); Check(!other.SetPairPlace("nowhere") && other.PairPlace == "main" && other.Refusal != null, "a pair in no place");
        Check(!other.Apply(main.Replace("\"ratio\":0.5", "\"ratio\":0.5,\"place\":\"nowhere\"", StringComparison.Ordinal)) && other.Store() == main, "a stored pair in no place"); Check(!other.Apply(main.Replace("\"ratio\":0.5", "\"ratio\":0.5,\"place\":null", StringComparison.Ordinal)), "a stored pair in the place null");
        // The hand's arrangement has its own.
        frame.Itself(() => frame.Close("none")); frame.Itself(() => frame.SetPairPlace("main")); FrameModel hand = K0Frame(); hand.Apply(frame.Arranged()); Equal(hand.PairPlace, "corner", "what the window did by itself is the solver's");
    }

    private static void K0T1EveryPanelOfTodayHasAPartOrIsNamed()
    {
        // The two lists of the shell, and the places that others fill.
        string lists = Repo("renderer/shell/project/ShellParts.cs").Split("Panels =")[1].Split("// End of today")[0];
        string[] ids = Regex.Matches(lists, "\\((?:DockSide\\.\\w+, )?\"([a-z0-9.]+)\", \"").Select(match => match.Groups[1].Value).ToArray();
        foreach (string id in ids) Check(Parts.OfStored(id) != null ^ Parts.Gone.ContainsKey(id), id + " has no part and is not named as gone, or it is both");
        foreach (string id in new[] { "history", "appearance", "tuning", "tokens", "cards", "steps", "research", "reference", "history.view", "OwnView", "jumble.cap_map" }) Check(Parts.OfStored(id) is { } part && Parts.Of(part) != null, id + " has no part");
        Equal(Parts.OfStored("Rubik.6cs"), null, "a document is a part"); Equal(Parts.OfStored("timeline"), Parts.Timeline, "a part does not have its own name");
        Equal((Parts.NameOf("inspector"), Parts.NameOf("library"), Parts.NameOf("steps")), ("Inspector", "Macros", "Steps"), "how the window says it");
        foreach (PartKind part in Parts.All) Check(K0Seats.All.Contains(part.Seat) && part.Name.Length > 0 && part.Wants.Holds(part.Least), part.Id + " has no seat, no name, or wants less than it needs");
        Equal(Parts.All.Count, Parts.All.Select(part => part.Id).Distinct().Count(), "a part stands twice in the table");
    }

    // ----- 2: plans -----

    private static void K0T2TheTableOfPartsIsTheFilesTable()
    {
        JsonNode file = JsonNode.Parse(Repo(K0Parts))!; string[] four = { Parts.History, Parts.Problems, Parts.Tasks, Parts.ScriptPanel };
        JsonNode[] theirs = file["parts"]!.AsArray().Where(part => (string)part!["kind"]! is "part" or "wanted").Select(part => part!).ToArray();
        Sequence(Parts.All.Select(part => part.Id).Except(four).OrderBy(id => id, StringComparer.Ordinal), theirs.Select(part => (string)part["id"]!).OrderBy(id => id, StringComparer.Ordinal), "the parts are not those of the file");
        foreach (JsonNode one in theirs)
        {
            PartKind part = Parts.Of((string)one["id"]!)!; PartSize Size(string key) => new((int)one[key]![0]!, (int)one[key]![1]!);
            Equal((part.Least, part.Wants), (Size("least"), Size("wants")), part.Id + ": other sizes"); Sequence(part.Points, one["points"]!.AsArray().Select(point => (string)point!), part.Id + ": other points");
            if ((string?)one["seat"] is { } seat) Equal(part.Seat, seat, part.Id + ": another seat");
        }
        Check(Parts.HasPoint("steps", "step.4") && !Parts.HasPoint("steps", "step.5") && Parts.HasPoint("shelf", "tile.200") && Parts.HasPoint("dial", "cap") && !Parts.HasPoint("dial", "cap.1") && !Parts.HasPoint("steps", "step.x") && !Parts.HasPoint("none", "cap"), "the points of a part");
    }

    private static string K0Words(PlanFit fit) => !fit.Holds ? "does not fit" : (fit.Small + fit.Given.Count) == "0" ? "whole"
        : string.Join(", ", (fit.Small == "" ? Array.Empty<string>() : new[] { $"small plan `{fit.Small}`" }).Concat(fit.Given.Select(step => step.Seat + ": " + step.To)));

    private static void K0T2ThePlansGiveWayAsTheFileSays()
    {
        // The windows that the file asks for, and 200 others, small and odd ones too.
        var random = new Random(41); (int Width, int Height, double Text)[] windows = K0Windows.Concat(Enumerable.Range(0, 200).Select(_ => (random.Next(400, 2600), random.Next(300, 1500), new[] { 1, 1.25, 1.5, 2 }[random.Next(4)]))).ToArray();
        var (code, table, error) = Run("python", new[] { "-B", "-c", $"""
            import json, sys
            sys.path.insert(0, "tools/design")
            import check_style_parts as parts
            doc = json.loads(parts.PARTS.read_text(encoding="utf-8"))
            assert doc["cases"] == {JsonSerializer.Serialize(K0Windows.Select(one => new[] { one.Width, one.Height, one.Text }))}
            doc["cases"] = {JsonSerializer.Serialize(windows.Select(one => new[] { one.Width, one.Height, one.Text }))}
            print(parts.table(doc))
            """ }); Equal(code, 0, error);
        var ours = new List<string>();
        foreach (var (style, plans) in K0Styles())
        {
            Check(plans.Faults.Count == 0, string.Join("\n", plans.Faults));
            foreach (var (room, jumble) in new[] { (Room.Solve, false), (Room.Solve, true), (Room.Write, false), (Room.Research, false), (Room.Review, false) })
                ours.Add($"| {style}, {room}{(jumble ? " + Jumble" : "")} | " + string.Join(" | ", windows.Select(window => K0Words(plans.Fit(plans.Of(room, jumble), K0Window(window))))) + " |");
        }
        string[] theirs = table.Split('\n').Select(line => line.Trim()).Where(line => line.StartsWith("| ", StringComparison.Ordinal)).Skip(2).ToArray();
        Equal(ours.Count, 30, "the plans of the styles");
        foreach (string line in ours) Check(theirs.Contains(line), "another table: " + line + "\n" + string.Join("\n", theirs.Where(one => one.Split('|')[1] == line.Split('|')[1])));
        foreach (string word in new[] { "whole", "does not fit", "drawer", "small plan" }) Check(table.Contains(word, StringComparison.Ordinal), "no window where it is " + word);
        Equal(theirs.Length, 30, "the table of the tool");
        // A style without plans of its own has those of `plain`.
        PlanSet none = PlanSet.Parse("""{"format":"magic600-style-plans","version":1,"style":"none","plans":[]}""", K0PlainPlans()); Equal(none.Of(Room.Solve, false).Style, PlainStyle.Id, "a style without a plan leaves the window empty");
    }

    // Never: a plan that was changed by hand in a style's folder, and nobody notices.
    private static void K0T2TheFilesOfTheStylesAreThePartsFile()
    {
        var (code, said, error) = Run("python", new[] { "-B", "tools/design/style_plans.py", "--check" }); Equal(code, 0, said + error);
        Equal(string.Join(" ", K0Styles().Select(one => one.Style)), "graphite graphite-expanded graphite-bold paper paper-expanded paper-bold", "the styles that have plans");
    }

    // Every plan and every small plan of the six styles, with and without a third view, with and without what stands beside the views.
    private static void K0T2EveryPlanStandsWithAndWithoutTheRest()
    {
        PlainStyle style = K0PlainStyle(); int plansSeen = 0, seen = 0; var small = new HashSet<string>(StringComparer.Ordinal); string[] side = { K0Seats.Aside, K0Seats.Lookup, K0Seats.Under };
        foreach (var (name, plans) in K0Styles())
        {
            foreach (var (room, jumble) in new[] { (Room.Solve, false), (Room.Solve, true), (Room.Write, false), (Room.Research, false), (Room.Review, false) })
            {
                FloorPlan plan = plans.Of(room, jumble); Equal(plan.Style, name, $"{name} has no plan of its own for {room}"); plansSeen++;
                foreach (var size in K0Windows) foreach (var third in new[] { null, PlanSet.Third }) foreach (bool panels in new[] { true, false })
                {
                    PlanWindow window = K0Window(size); string at = $"{name}, {room}, Jumble {jumble}, {size}, third {third != null}, panels {panels}"; seen++;
                    Func<string, bool>? stands = panels ? null : part => !side.Contains(plan.Tree.Leaves().FirstOrDefault(leaf => leaf.Parts.Contains(part))?.Seat ?? Parts.Of(part)?.Seat);
                    PlanFit fit = plans.Fit(plan, window, third, stands); Places places = plans.Lay(fit, window, style, stands); Check(fit.Holds, at + ": no arrangement fits"); Check(places.Faults().Count == 0, at + ": " + string.Join("; ", places.Faults()));
                    foreach (string view in new[] { Parts.Global, Parts.Local }) Equal(places.All.Count(place => place.Parts.Contains(view)), 1, at + ": " + view);
                    foreach (Place view in places.Views.Where(view => view.Seat.Id == K0Seats.Views)) Check(view.At.Width >= (int)(200 * size.Text) && view.At.Height >= (int)(128 * size.Text), at + ": a view of " + view.At);
                    // Where the plan gives way no less without the panels, the views are no smaller for it.
                    if (!panels && third == null && plans.Fit(plan, window) is var whole && K0Words(whole) == K0Words(fit)) Check(places.Views.Sum(view => view.At.Width * view.At.Height) >= plans.Lay(plans.Fit(plan, window), window, style).Views.Sum(view => view.At.Width * view.At.Height), at + ": the views are smaller without the panels");
                }
            }
            // Each small plan in the place of the plan that falls to it, and the views alone.
            JsonNode doc = JsonNode.Parse(Read($"data/design/styles/{name}/plans.json"))!;
            foreach (JsonNode? plan in doc["plans"]!.AsArray()) { string less = plan!["small"]!.GetValue<string>(); small.Add(less); (plan["tree"], plan["gives"]) = (doc["small"]![less]!["tree"]!.DeepClone(), doc["small"]![less]!["gives"]!.DeepClone()); plan.AsObject().Remove("third"); }
            PlanSet little = PlanSet.Parse(doc.ToJsonString(), K0PlainPlans()); Equal(little.Faults.Count, 0, string.Join("\n", little.Faults)); if (doc["small"]![name + ".focus"] != null) small.Add(name + ".focus");
            foreach (var (room, jumble) in new[] { (Room.Solve, false), (Room.Solve, true), (Room.Write, false), (Room.Research, false), (Room.Review, false) }) foreach (var size in K0Windows) foreach (bool focus in new[] { false, true })
            {
                FloorPlan plan = focus ? plans.Focus(plans.Of(room, jumble)) : little.Of(room, jumble); PlanWindow window = K0Window(size); PlanFit fit = little.Fit(plan, window); Places places = little.Lay(fit, window, style); string at = $"{name}, {room}, Jumble {jumble}, {(focus ? "focus mode" : "the small plan")}, {size}"; seen++;
                Check(fit.Holds && places.Faults().Count == 0, $"{at}: {fit.Holds}; {string.Join("; ", places.Faults())}"); foreach (string view in new[] { Parts.Global, Parts.Local }) Equal(places.All.Count(place => place.Parts.Contains(view)), 1, at + ": " + view);
            }
        }
        Equal((plansSeen, small.Count), (30, 9), "plans and small ones"); Check(seen >= 6 * 5 * 5 * 2, "too few cases: " + seen); Console.WriteLine($"  the plans of the styles: {plansSeen} plans, {small.Count} small ones, {seen} cases");
    }

    private static void K0T2TheThirdViewOpensInThePlaceOfTheViews()
    {
        PlanSet plain = K0PlainPlans(); PlainStyle style = K0PlainStyle(); IReadOnlyDictionary<string, string> beside = PlanSet.Third;
        FloorPlan solve = plain.Of(Room.Solve, false); PlanWindow window = new(1920, 1080, 1);
        Places without = plain.Lay(plain.Fit(solve, window), window, style), with = plain.Lay(plain.Fit(solve, window, beside), window, style);
        Check(without.Of(Parts.Further) == null && with.Of(Parts.Further) is { Seat.Id: K0Seats.Third }, "the third view");
        PaneRect Whole(Places of) { Place[] views = of.Views.ToArray(); int x = views.Min(v => v.At.X), y = views.Min(v => v.At.Y); return new(x, y, views.Max(v => v.At.Right) - x, views.Max(v => v.At.Bottom) - y); }
        Equal(Whole(with), Whole(without), "the third view takes room from its neighbours"); Equal(with.Views.Count(), 3); Equal(with.Faults().Count, 0, string.Join("\n", with.Faults()));
        foreach (Place view in with.Views) Check(view.At.Width >= 200 && view.At.Height >= 128, "a view is too small: " + view.At);
        // Where the pair stands in two seats, one of them on the dial, there is still one further view, and it takes no room from the dial.
        foreach (var (name, plans) in K0Styles().Append((PlainStyle.Id, plain))) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var size in K0Windows)
        {
            PlanWindow at = K0Window(size); PlanFit fit = plans.Fit(plans.Of(room, jumble), at, beside); Places places = plans.Lay(fit, at, style); string where = $"{name}, {room}, Jumble {jumble}, {size}";
            // A style may let it go before all else, in a window that is smaller than it says.
            bool has = fit.Shapes.Values.Contains(PlanSet.Beside) || fit.Further != null, small = plans.Of(room, jumble).Third is { } own && !new PartSize((int)(at.Width / at.Text), (int)(at.Height / at.Text)).Holds(own.From);
            Check(has != small || size == K0Tight, where + ": the further view has no place, or one that the style does not give it"); Equal(places.All.Count(place => place.Parts.Contains(Parts.Further)), has ? 1 : 0, where + ": further views"); Equal(places.Faults().Count, 0, where + ": " + string.Join("; ", places.Faults()));
            if (places.Of(Parts.Further) is { } third) Equal(third.On, null, where + ": the further view stands on " + third.On);
        }
    }

    // What the six stills need of a plan: the third view where it says, a line for the band, parts that stand together, and two seats over the views.
    private static void K0T2APlanSaysWhereTheThirdViewStands()
    {
        PlainStyle style = K0PlainStyle(); PlanSet plain = K0PlainPlans(); int own = 0, grown = 0;
        foreach (var (name, plans) in K0Styles()) foreach (Room room in Rooms.All) foreach (var size in K0Windows.Append((2560, 1440, 1)))
        {
            FloorPlan plan = plans.Of(room, false); if (plan.Third is not { } third) continue; PlanWindow window = K0Window(size); string where = $"{name}, {room}, {size}: ";
            PlanFit fit = plans.Fit(plan, window, PlanSet.Third); if (fit.Further == null) continue; own++;
            Places with = plans.Lay(fit, window, style), without = plans.Lay(fit with { Further = null }, window, style); Equal(with.Faults().Count, 0, where + string.Join("; ", with.Faults()));
            PaneRect all = without.All.First(place => place.Seat.Id == third.Seat && place.On == null).At, at = with.Of(Parts.Further)!.At; if (third.Seat == K0Seats.Views) foreach (Place view in without.All.Where(place => place.Seat.Id == third.Seat && place.On == null)) { int x = Math.Min(all.X, view.At.X), y = Math.Min(all.Y, view.At.Y); all = new(x, y, Math.Max(all.Right, view.At.Right) - x, Math.Max(all.Bottom, view.At.Bottom) - y); }
            // It stands at the side that the plan names, with its share or its least size, and nothing outside that seat moves.
            Check(third.Side switch { "left" => (at.X, at.Y, at.Height) == (all.X, all.Y, all.Height), "right" => (at.Right, at.Y, at.Height) == (all.Right, all.Y, all.Height), _ => (at.X, at.Bottom, at.Width) == (all.X, all.Bottom, all.Width) }, $"{where}the third view stands at {at} in {all}, and the plan says {third.Side}");
            double share = third.Beside ? (double)at.Width / all.Width : (double)at.Height / all.Height; PartSize least = plans.Size(K0Seats.Third, "view")!.Value; int length = third.Beside ? at.Width : at.Height, need = (int)((third.Beside ? least.Width : least.Height) * size.Text);
            Check(length >= need && (Math.Abs(share * 100 - third.Share) < 2 || length <= need + 1 || share * 100 < third.Share), $"{where}it has {share:0.00} and should have {third.Share}");
            // A seat that is too narrow for both grows, in a small window, and its neighbours give what they have over their least size.
            PartSize sits = plans.Size(third.Seat, without.All.First(place => place.Seat.Id == third.Seat && place.On == null).Shape)!.Value; if ((third.Beside ? all.Width : all.Height) < (int)((third.Beside ? sits.Width : sits.Height) * size.Text) + (int)(PlanSet.Gap * size.Text) + need) { grown++; continue; }
            foreach (Place place in without.All.Where(place => place.Seat.Id != third.Seat)) Equal(with.All.Single(one => one.Seat.Id == place.Seat.Id && one.Parts.SequenceEqual(place.Parts)).At, place.At, where + place.Seat.Id + " moved");
        }
        Check(own >= 18 && own - grown >= 6, $"a plan's own place for the third view is hardly ever used: {own}, and in {grown} of them the seat grew");
        JsonNode doc = JsonNode.Parse(Read(K0Plain))!; doc["style"] = "test"; foreach (JsonNode? one in doc["plans"]!.AsArray()) one!["style"] = "test";
        JsonNode solve = doc["plans"]!.AsArray().First(one => (string?)one!["room"] == "Solve" && !(bool)one["jumble"]!)!;
        foreach (var (third, good) in new[] { ("""{"in":"views","side":"left","share":30}""", true), ("""{"in":"attic","side":"left","share":30}""", false), ("""{"in":"views","side":"over","share":30}""", false), ("""{"in":"views","side":"left","share":100}""", false), ("7", false) })
        { solve["third"] = JsonNode.Parse(third); PlanSet set = PlanSet.Parse(doc.ToJsonString(), plain); Equal((set.Faults.Count == 0, set.Of(Room.Solve, false).Style), (good, good ? "test" : PlainStyle.Id), third + string.Join("; ", set.Faults)); }
        // A seat that gave way has no room for it: then it opens in the place of the views, and is not lost.
        solve["third"] = JsonNode.Parse("""{"in":"lookup","side":"right","share":40}"""); PlanSet drawer = PlanSet.Parse(doc.ToJsonString(), plain); PlanWindow narrow = new(1920, 1080, 1); FloorPlan of = drawer.Of(Room.Solve, false); Func<string, bool> some = part => part != Parts.Shelf;
        Check(drawer.Fit(of, narrow, PlanSet.Third).Further != null && drawer.Fit(of, narrow, PlanSet.Third, some) is { Further: null } old && old.Shapes.Values.Contains(PlanSet.Beside) && drawer.Lay(old, narrow, style, some).Of(Parts.Further) != null, "the third view went with the seat that it opens in");
    }

    // Never: a view that changes its place because a word comes or goes above it.
    private static void K0T2TheBandHasALineOfItsOwn()
    {
        PlainStyle style = K0PlainStyle(); int rows = 0;
        foreach (var (name, plans) in K0Styles()) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var size in K0Windows)
        {
            PlanWindow window = K0Window(size); FloorPlan plan = plans.Of(room, jumble); PlanFit fit = plans.Fit(plan, window); if (fit.Tree.Leaves().All(leaf => leaf.Seat != K0Seats.Band || leaf.Shape != PlanSet.BandRow)) continue;
            string where = $"{name}, {room}, Jumble {jumble}, {size}: "; rows++; Places full = plans.Lay(fit, window, style), empty = plans.Lay(plans.Fit(plan, window, null, part => part != Parts.Band), window, style, part => part != Parts.Band);
            Check(full.Of(Parts.Band) is { } band && band.At.Height >= (int)(20 * size.Text) && full.All.All(place => place == band || !place.At.Overlaps(band.At)), where + "something lies in the band's line"); Sequence(empty.Views.Select(view => view.At), full.Views.Select(view => view.At), where + "the views move with the band");
        }
        Check(rows > 100, "no plan has a line for the band: " + rows);
    }

    private static void K0T2PartsOfASeatStandTogether()
    {
        PlainStyle style = K0PlainStyle(); PlanSet plain = K0PlainPlans(); JsonNode Doc(string leaf)
        {
            JsonNode doc = JsonNode.Parse(Read(K0Plain))!; doc["style"] = "test"; doc["plans"] = new JsonArray(JsonNode.Parse("""{"style":"test","room":"Solve","jumble":false,"gives":[],"small":"solve","tree":{"col":[[5,{"seat":"bar","shape":"line","parts":["bar"]}],[5,{"seat":"tools","shape":"menu","parts":["tools"]}],[5,{"seat":"band","shape":"line","parts":["band"]}],[80,{"row":[[60,{"seat":"views","shape":"row","parts":["global","local"]}],[40,LEAF]]}],[5,{"seat":"keys","shape":"line","parts":["keys"]}]]}}""".Replace("LEAF", leaf, StringComparison.Ordinal)));
            return doc;
        }
        SeatNow Sits(string leaf, PlanWindow window, string? shown = null)
        {
            PlanSet set = PlanSet.Parse(Doc(leaf).ToJsonString(), plain); Equal(set.Faults.Count, 0, string.Join("; ", set.Faults)); var seating = new Seating(); foreach (string part in new[] { Parts.Global, Parts.Local, Parts.Source, Parts.Console, Parts.Steps, Parts.Commit, Parts.Repairs }) seating.Put(part, Parts.Of(part)!.Seat);
            FloorPlan plan = set.Of(Room.Solve, false); seating.Take(set.Lay(set.Fit(plan, window), window, style)); if (shown != null) seating.Show(shown); return seating.Now.First(seat => !seat.Drawer && seat.Parts.Contains(Parts.Commit));
        }
        const string Column = """{"seat":"aside","shape":"column","parts":["repairs","commit","steps"],"together":["repairs","commit"]}"""; PlanWindow large = new(1920, 1080, 1);
        SeatNow both = Sits(Column, large); Check(both.Shows(Parts.Repairs) && both.Shows(Parts.Commit) && !both.Shows(Parts.Steps) && !both.SideBySide, "the parts do not stand together: " + string.Join(", ", both.Fronts)); SeatNow one = Sits(Column, large, Parts.Steps); Sequence(one.Fronts, new[] { Parts.Steps }, "a tab beside them");
        Sequence(Sits(Column, large, Parts.Commit).Fronts, new[] { Parts.Repairs, Parts.Commit }, "the second of them brings both"); Sequence(Sits(Column.Replace(",\"together\":[\"repairs\",\"commit\"]", ""), large).Fronts, new[] { Parts.Repairs }, "tabs as before");
        // Where they have no room for all, the one in front stands alone and the others are its tabs.
        SeatNow tight = Enumerable.Range(20, 40).Select(high => Sits(Column.Replace("""["repairs","commit"]""", """["repairs","steps"]""", StringComparison.Ordinal), new PlanWindow(900, high * 10, 1))).First(seat => seat.Fronts.Count == 1 && seat.Parts.Count == 3); Equal((tight.Parts.Count, tight.Front), (3, Parts.Repairs), "parts under their least size");
        SeatNow low = Sits(Column, new PlanWindow(1920, 320, 1)), narrow = Sits(Column.Replace("""["repairs","commit"]""", """["repairs","steps"]""", StringComparison.Ordinal), new PlanWindow(900, 380, 1)); Check(low is { SideBySide: true, Fronts.Count: 2 } && narrow is { SideBySide: false, Fronts.Count: 2 } && narrow.Place.At.Width > narrow.Place.At.Height, $"a low seat has its parts side by side, and a narrow one over another: {low.Place.At}, {narrow.Place.At}");
        foreach (string wrong in new[] { """["repairs"]""", """["repairs","console"]""", """["repairs","repairs"]""" }) Check(PlanSet.Parse(Doc(Column.Replace("""["repairs","commit"]""", wrong, StringComparison.Ordinal)).ToJsonString(), plain).Faults.Any(fault => fault.Contains("together", StringComparison.Ordinal)), wrong);
        // Two seats over the views are two boxes, each with its own tabs, and each keeps its name in every layout. A third one is a fault.
        const string Two = """{"col":[[20,{"seat":"over","shape":"line","parts":["gauges"]}],[60,{"seat":"aside","shape":"column","parts":["commit"]}],[20,{"seat":"over","shape":"line","parts":["rail"]}]]}"""; PlanSet over = PlanSet.Parse(Doc(Two).ToJsonString(), plain); Equal(over.Faults.Count, 0, string.Join("; ", over.Faults));
        var seats = new Seating(); foreach (string part in new[] { Parts.Global, Parts.Local, Parts.Rail, Parts.Gauges, Parts.Commit }) seats.Put(part, Parts.Of(part)!.Seat); FloorPlan twice = over.Of(Room.Solve, false);
        foreach (PlanWindow window in new[] { large, new PlanWindow(1600, 1000, 1) }) { seats.Take(over.Lay(over.Fit(twice, window), window, style)); Equal((seats.Of(Parts.Gauges)!.Key, seats.Of(Parts.Rail)!.Key, seats.Shows(Parts.Gauges) && seats.Shows(Parts.Rail)), ("over", "over.rail", true), "two seats over the views"); }
        Check(PlanSet.Parse(Doc(Two.Replace("[60,{\"seat\":\"aside\",\"shape\":\"column\",\"parts\":[\"commit\"]}]", "[60,{\"seat\":\"over\",\"shape\":\"line\",\"parts\":[\"map\"]}]", StringComparison.Ordinal)).ToJsonString(), plain).Faults.Any(fault => fault.Contains("over stands twice", StringComparison.Ordinal)), "three seats over the views");
    }

    // ----- 6: the rooms -----

    // Never: a change of the room that is a step of the puzzle's history, or of the desk's.
    private static void K0T6TheOneRowOfTheRooms()
    {
        string table = Repo("docs/progress/1.0/command-table.json"); JsonNode? Row(JsonNode? of) => of switch { JsonObject held when (string?)(held["id"] as JsonValue) == Rooms.Row => held, JsonObject held => held.Select(one => Row(one.Value)).FirstOrDefault(one => one != null), JsonArray list => list.Select(Row).FirstOrDefault(one => one != null), _ => null };
        Equal((string?)Row(JsonNode.Parse(table))!["undo"], "none", "the row of the rooms has an undo");
        foreach (string id in new[] { "solve", "script", "analyse", "finish-", "reference", "mine", "gallery" }) Check(Rooms.Older("workspace.set", "layout:" + id) && !Rooms.Older(Rooms.Row, "layout:" + id), id + ": an older call is not led to the row");
        foreach (string? other in new[] { "layout:focus", "layout:maximise", "layout:", "save:Mine", "session:on", "Layout:solve", "", null }) Check(!Rooms.Older("workspace.set", other), $"\"{other}\" asks for no layout");
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"); int at = chrome.IndexOf("Rooms.Older(command, argument)) command = Rooms.Row;", StringComparison.Ordinal);
        Check(at > 0 && at < chrome.IndexOf("case \"workspace.set\":", at, StringComparison.Ordinal) && !chrome[..at].Contains("case \"workspace.set\":", StringComparison.Ordinal), "an older call keeps its own way");
        // The names from before stand in a solver's own file. Only they become the rooms' names.
        Sequence(new[] { ("script", "Script"), ("analyse", "Analyse"), ("finish-", "Finish"), ("script", "Mine"), ("mine", "Script"), ("solve", "Puzzle"), ("reference", "Learn") }.Select(one => Rooms.Called(one.Item1, one.Item2)), new[] { "Write", "Research", "Review", "Mine", "Script", "Puzzle", "Learn" }, "the names");
    }

    private static void K0T6ThePictureStandsBesideTheWork()
    {
        WorkspaceSet shipped = WorkspaceSet.Load(FileAt("data/design/workspaces.json"));
        foreach (Room room in Rooms.All)
        {
            string id = Rooms.Id(room); FrameModel frame = K0Frame(); Check(frame.Apply(shipped.Stored[id]), id); Equal(frame.Corner != null, room != Room.Solve, room + ": the picture in the corner"); if (frame.Corner is not { } corner) continue;
            Check(corner.Views.Tabs.Contains(FrameModel.Pair) && !corner.Work.Panes().Contains(FrameModel.Pair), room + ": what is the work"); Check(corner.Work.Panes().Concat(corner.Under.SelectMany(group => group.Tabs)).Append(FrameModel.Pair).ToHashSet().SetEquals(frame.Centre.Panes().Except(corner.Views.Tabs.Where(tab => tab != FrameModel.Pair))), room + ": a pane is nowhere");
            IReadOnlyList<LayoutBox> boxes = LayoutPreviews.Boxes(frame); LayoutBox[] views = boxes.Where(box => box.Kind == LayoutPreviews.ViewKind).ToArray(); Equal(views.Length, 2, room + ": the views in the small picture of the layout");
            Check(views.All(view => view.X > .5 && view.W < .3) && boxes.Where(box => box.Kind == LayoutPreviews.PaneKind).Max(box => box.W) > .35, room + ": the work does not have the most of the window");
            // One press brings the views back, one more puts them into the corner again, and neither closes a pane.
            string[] panes = frame.Centre.Panes().ToArray(); Check(frame.SetPairPlace("main") && frame.Corner == null && frame.Centre.Panes().SequenceEqual(panes), room + ": the views do not come back"); FrameModel later = K0Frame(); Check(later.Apply(frame.Store()) && later.PairPlaced && later.PairPlace == "main", room + ": the large views are lost");
            Check(frame.SetPairPlace("corner") && frame.Corner != null && frame.Centre.Panes().SequenceEqual(panes), room + ": the picture does not come back");
            // Focus mode and a maximised pair show the pair alone. An arrangement from before the rooms opens as it was made.
            frame.SetFocusMode(true); Check(frame.Corner == null, room + ": focus mode"); frame.SetFocusMode(false); frame.SetPairMaximised(true); Check(frame.Corner == null, room + ": maximised"); frame.SetPairMaximised(false);
            FrameModel says = K0Frame(); says.Apply(shipped.Stored[id]); string old = says.Store().Replace(",\"place\":\"corner\"", "", StringComparison.Ordinal); Check(old != says.Store(), room + ": the arrangement does not say the corner"); FrameModel before = K0Frame(); Check(before.Apply(old) && before.Corner == null && !before.PairPlaced && before.Store() == old, room + ": an arrangement from before opens as another");
        }
    }

    // Never: the views hidden, closed or covered. In focus mode they have the room of all seats beside, above and under them, the band and the commit stay, and
    // when it is over every part stands where it stood.
    private static void K0T6FocusLeavesTheViewsAlone()
    {
        PlainStyle style = K0PlainStyle(); string[] stay = { Parts.Global, Parts.Local, Parts.Band, Parts.Stops, Parts.Commit, Parts.Keys }, has = Parts.All.Select(part => part.Id).ToArray();
        foreach (var (name, plans) in K0Styles().Append((PlainStyle.Id, K0PlainPlans()))) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var size in K0Windows)
        {
            var seating = new Seating(); foreach (string part in has) seating.Put(part, Parts.Of(part)!.Seat); PlanWindow window = K0Window(size); FloorPlan plan = plans.Of(room, jumble), alone = plans.Focus(plan); string where = $"{name}, {room}, Jumble {jumble}, {size}: ";
            Check(ReferenceEquals(alone, plans.Focus(plan)), where + "a new plan at every layout"); PlanFit fit = plans.Fit(alone, window); Check(fit.Holds, where + "no arrangement fits");
            Places usual = plans.Lay(plans.Fit(plan, window), window, style); seating.Take(usual); seating.Show(Parts.Help); seating.Show(Parts.Locks); string Stand() => string.Join("; ", seating.Now.Select(seat => $"{seat.Key} {seat.Open} {seat.Front}: {string.Join(",", seat.Parts)}")); string was = Stand();
            var kept = seating.Keep(); Places places = plans.Lay(fit, window, style); Check(places.Faults().Count == 0, where + string.Join("; ", places.Faults())); seating.Take(places);
            foreach (string view in new[] { Parts.Global, Parts.Local }) Equal(places.All.Count(place => place.Parts.Contains(view)), 1, where + view);
            // The ring of orbits stays round Global in the style whose view stands in it.
            string[] with = name == "graphite-bold" ? stay.Append(Parts.Rail).ToArray() : stay; Check(places.All.SelectMany(place => place.Parts).ToHashSet().SetEquals(with), where + "beside the views stand " + string.Join(", ", places.All.SelectMany(place => place.Parts).Except(stay))); foreach (string part in new[] { Parts.Band, Parts.Commit }) Check(seating.Of(part) is { Drawer: false }, where + part + " is gone");
            foreach (string part in has.Except(with).Where(part => part != Parts.Further)) Check(seating.Of(part) is { Drawer: true }, where + part + " is no drawer"); int Room(Places of) => of.Views.Sum(view => view.At.Width * view.At.Height); Check(Room(places) >= Room(usual), where + $"the views have {Room(places)} and had {Room(usual)}");
            // A drawer still opens there. Then all is as it was.
            Check(seating.Show(Parts.Notebook) && seating.Shows(Parts.Notebook), where + "a drawer does not open"); seating.Take(usual); seating.Back(kept); Equal(Stand(), was, where + "after focus mode");
        }
        // A style may have a small plan of its own for it, `<style>.focus`: the lines that it does not name stand round it. A wrong one is said, and the views stand alone all the same.
        PlanSet plain = K0PlainPlans(); JsonNode doc = JsonNode.Parse(Read(K0Plain))!; doc["style"] = "test"; foreach (JsonNode? plan in doc["plans"]!.AsArray()) plan!["style"] = "test";
        PlanSet With(string focus) { doc["small"]!["test.focus"] = JsonNode.Parse(focus); return PlanSet.Parse(doc.ToJsonString(), plain); } const string Own = """{"tree":{"col":[[90,{"row":[[80,{"seat":"views","shape":"row","parts":["global","local"]}],[20,{"seat":"under","shape":"line","parts":["commit"]}]]}],[5,{"seat":"band","shape":"line","parts":["band"]}],[5,{"seat":"keys","shape":"line","parts":["keys"]}]]},"gives":[]}""";
        PlanSet own = With(Own); Equal(own.Faults.Count, 0, string.Join("; ", own.Faults)); string Lines(PlanSet of) => string.Join(" ", of.Focus(of.Of(Room.Write, false)).Tree.Leaves().Select(leaf => leaf.Seat)); Equal(Lines(own), "views under band keys hand", "a style's own plan for focus mode is not used");
        Equal(Lines(With("""{"tree":{"seat":"views","shape":"col","parts":["global","local"]},"gives":[]}""")), "band views under hand keys", "the lines round a plan that has the views alone");
        foreach (var (from, to, says) in new[] { ("\"global\",", "", "no global"), ("\"seat\":\"views\"", "\"seat\":\"corner\"", "large in focus mode") }) { PlanSet wrong = With(Own.Replace(from, to, StringComparison.Ordinal)); Check(wrong.Faults.Any(fault => fault.Contains(says, StringComparison.Ordinal)), says + ": " + string.Join("; ", wrong.Faults)); Check(wrong.Focus(wrong.Of(Room.Solve, false)).Tree.Leaves().Any(leaf => leaf.Parts.Contains(Parts.Commit)), says + ": the wrong plan is used"); }
        doc["small"]!["test.focus"] = 3; Check(PlanSet.Parse(doc.ToJsonString(), plain).Faults.Count > 0, "a plan that is a number is taken");
    }

    // One press on the picture in the corner: the views have the place of the room's work, and the work waits in its drawer.
    private static void K0T6TheViewsComeBackLarge()
    {
        PlainStyle style = K0PlainStyle();
        foreach (var (name, plans) in K0Styles().Append((PlainStyle.Id, K0PlainPlans()))) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var size in K0Windows)
        {
            FloorPlan plan = plans.Of(room, jumble), large = plans.Large(plan); PlanWindow window = K0Window(size); string where = $"{name}, {room}, Jumble {jumble}, {size}: "; Check(ReferenceEquals(large, plans.Large(plan)), where + "a new plan at every layout");
            PlanFit fit = plans.Fit(large, window); Check(fit.Holds, where + "no arrangement fits"); Places places = plans.Lay(fit, window, style), usual = plans.Lay(plans.Fit(plan, window), window, style); Check(places.Faults().Count == 0, where + string.Join("; ", places.Faults()));
            Check(places.Views.Count(view => view.Seat.Id == K0Seats.Views) == 2 && places.All.All(place => place.Seat.Id != K0Seats.Corner), where + "the views stand in " + string.Join(", ", places.Views.Select(view => view.Seat.Id)));
            int Room(Places of) => of.Views.Sum(view => view.At.Width * view.At.Height); Check(room == Magic600.Chrome.Room.Solve ? Room(places) >= Room(usual) : Room(places) > Room(usual), where + $"the large views have {Room(places)} and the picture has {Room(usual)}");
            var seating = new Seating(); foreach (string part in new[] { Parts.Global, Parts.Local, Parts.Notebook, Parts.Commit }) seating.Put(part, Parts.Of(part)!.Seat); seating.Take(usual); bool commits = plan.Tree.Leaves().Any(leaf => leaf.Parts.Contains(Parts.Commit)) && seating.Of(Parts.Commit) is { Drawer: false }; seating.Take(places); Check(!commits || seating.Of(Parts.Commit) is { Drawer: false }, where + "the commit is gone");
            if (room != Magic600.Chrome.Room.Solve) Check(seating.Of(Parts.Notebook) is { Drawer: true }, where + "the work of the room is still beside the views"); seating.Show(Parts.Notebook); Check(seating.Shows(Parts.Notebook), where + "the notebook does not open");
        }
    }

    // Every layout made eleven controls that stood nowhere and went with nothing. The window's lane counts them.
    private static void K0T6WhatIsMadeAndNotPlacedGoes()
    {
        string session = Read("app/Chrome/Ui/SessionPanels.cs"), field = Read("app/Chrome/Ui/InspectorPanels.cs");
        Check(session.Contains("SessionWidgets.Loose(ParameterRow, State, Reason); SessionWidgets.Clear(row);", StringComparison.Ordinal), "a refresh of the commit leaves what it placed nowhere"); Check(field.Contains("AddChild(Mark); AddChild(Caption); AddChild(Value); AddChild(Ladder);", StringComparison.Ordinal), "a fact leaves its mark and its ladder");
    }

    private static void K0T2EveryPlanStandsInEveryWindow()
    {
        PlainStyle style = K0PlainStyle(); PlanSet plain = K0PlainPlans(); Equal(plain.Faults.Count, 0, string.Join("\n", plain.Faults));
        int seen = 0;
        foreach (var (name, plans) in K0Styles().Append((PlainStyle.Id, plain)))
            foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var size in K0Windows)
            {
                FloorPlan plan = plans.Of(room, jumble); PlanWindow window = K0Window(size); PlanFit fit = plans.Fit(plan, window); string at = $"{name}, {room}, Jumble {jumble}, {size}"; seen++;
                Check(fit.Holds, at + ": no arrangement fits");
                Places places = plans.Lay(fit, window, style); Check(places.Faults().Count == 0, at + ": " + string.Join("; ", places.Faults()));
                // Never: the views hidden, closed or covered. Each stands once, and at its least size or over it.
                foreach (string part in new[] { Parts.Global, Parts.Local }) { Equal(places.All.Count(place => place.Parts.Contains(part)), 1, at + ": " + part); }
                if (room == Room.Solve && !jumble) foreach (Place view in places.Views) Check(view.At.Width >= (int)(200 * size.Text) && view.At.Height >= (int)(128 * size.Text), at + ": a view of " + view.At);
                foreach (Place place in places.All.Where(place => place.Seat.Kind != SeatKind.OnPoint && !K0Seats.IsView(place.Seat.Id)))
                {
                    PartSize least = plans.Size(place.Seat.Id, place.Shape)!.Value;
                    Check(place.At.Width >= (int)(least.Width * size.Text) && place.At.Height >= (int)(least.Height * size.Text), $"{at}: {place.Seat.Id} has {place.At}, and needs {least}");
                }
                // Every part that the tree names stands, or its seat gave way.
                foreach (PlanLeaf leaf in fit.Tree.Leaves()) foreach (string part in leaf.Parts) Check(places.Of(part) != null || places.Drawers.Any(drawer => drawer.Parts.Contains(part)), $"{at}: {part} is nowhere");
                // What a small plan leaves out has the seat that the plan had for it.
                foreach (string part in plan.Tree.Leaves().SelectMany(leaf => leaf.Parts)) Check(plan.SeatOf(part) != null, at + ": " + part + " has no seat");
                // The band moves no picture: with it and without it the views have the same places.
                if (places.Of(Parts.Band) is { } band && places.All.Any(place => place.Seat.Id == K0Seats.Views)) Check(band.Shape == PlanSet.BandRow ? places.All.Where(place => place != band).All(place => !place.At.Overlaps(band.At)) : places.Views.Any(view => view.At.Y == band.At.Y), at + ": the band has no line of its own, nor lies it over the upper edge of the views");
            }
        Equal(seen, 7 * 4 * 2 * 5);
        // The slider of the preview and the dial of turns never stand together, and with Jumble on both are there.
        PlanLeaf Leaf(string part) => plain.Of(Room.Solve, true).Tree.Leaves().Single(leaf => leaf.Parts.Contains(part));
        Equal((Leaf(Parts.Dial).Seat, Leaf(Parts.Stops).Seat), (K0Seats.Hand, K0Seats.Aside), "who has the hand with Jumble on");
        foreach (var size in K0Windows) { PlanWindow window = K0Window(size); FloorPlan jumble = plain.Of(Room.Solve, true); Places places = plain.Lay(plain.Fit(jumble, window), window, style); Check(places.Of(Parts.Dial)!.Seat.Id == K0Seats.Hand && (places.Of(Parts.Stops) ?? places.Drawers.Single(one => one.Parts.Contains(Parts.Stops))).Seat.Id == K0Seats.Aside, "the slider and the dial in " + size); }
        // The plans of the styles do not name the slider with Jumble on. It still never goes to the hand, which the dial has.
        foreach (var (name, plans) in K0Styles()) Equal((plans.Of(Room.Solve, true).SeatOf(Parts.Stops), plans.Of(Room.Solve, false).SeatOf(Parts.Stops)), (K0Seats.Aside, plans.Of(Room.Solve, false).Tree.Leaves().Single(leaf => leaf.Parts.Contains(Parts.Stops)).Seat), name + ": the seat of the slider");
        // An empty seat takes no room: without a macro on the shelf the views are wider.
        PlanWindow large = new(1920, 1080, 1); FloorPlan solve = plain.Of(Room.Solve, false); Func<string, bool> some = part => part != Parts.Shelf;
        Places all = plain.Lay(plain.Fit(solve, large), large, style), less = plain.Lay(plain.Fit(solve, large, null, some), large, style, some);
        Check(less.Of(Parts.Shelf) == null && less.Drawers.Count == 0 && less.Views.Sum(view => view.At.Width) > all.Views.Sum(view => view.At.Width), "an empty seat keeps its room");
    }

    private static void K0T2AFaultyPlanFallsBackToPlain()
    {
        PlanSet plain = K0PlainPlans(); JsonNode Fresh() { JsonNode doc = JsonNode.Parse(Read(K0Plain))!; doc["style"] = "test"; foreach (JsonNode? plan in doc["plans"]!.AsArray()) plan!["style"] = "test"; return doc; }
        PlanSet good = PlanSet.Parse(Fresh().ToJsonString(), plain); Equal((good.Faults.Count, good.Of(Room.Solve, false).Style), (0, "test"));
        void Wrong(string why, string says, Action<JsonNode, JsonArray> spoil)
        {
            JsonNode doc = Fresh(), solve = doc["plans"]![0]!; spoil(solve, solve["tree"]!["col"]!.AsArray()); PlanSet read = PlanSet.Parse(doc.ToJsonString(), plain);
            Check(read.Faults.Any(fault => fault.Contains(says, StringComparison.Ordinal)), why + " is taken: " + string.Join("; ", read.Faults));
            Equal(read.Of(Room.Solve, false).Style, PlainStyle.Id, why + ": the window has no plan"); Equal(read.Of(Room.Write, false).Style, "test", why + ": the other rooms fell with it");
        }
        Wrong("a row that is not whole", "not 100", (_, rows) => rows[0]![0] = 5);
        Wrong("a part that stands twice", "console stands twice", (_, rows) => rows[3]![1] = JsonNode.Parse("""{"seat":"keys","shape":"line","parts":["keys","console"]}"""));
        Wrong("a plan without the keys", "no keys", (_, rows) => rows[3]![1] = JsonNode.Parse("""{"seat":"keys","shape":"line","parts":["handover"]}"""));
        Wrong("a seat without a part", "nonempty", (_, rows) => rows[3]![1] = JsonNode.Parse("""{"seat":"keys","shape":"line","parts":[]}"""));
        Wrong("a share that is a word", "Solve", (_, rows) => rows[0]![0] = "much");
        Wrong("views that give way", "views never gives way", (plan, _) => plan["gives"] = JsonNode.Parse("""[["views","drawer"]]"""));
        Wrong("a seat that nobody knows", "attic is no seat", (_, rows) => rows[3]![1]!["seat"] = "attic");
        Wrong("a shape that nobody knows", "no shape wave", (_, rows) => rows[3]![1]!["shape"] = "wave");
        Wrong("a part that nobody knows", "radio is no part", (_, rows) => rows[3]![1]!["parts"]!.AsArray().Add("radio"));
        Wrong("the slider and the dial in one seat", "share keys", (_, rows) => { JsonNode tree = JsonNode.Parse(rows.ToJsonString().Replace("\"stops\",", ""))!; for (int i = 0; i < 4; i++) rows[i] = tree[i]!.DeepClone(); rows[3]![1]!["parts"] = JsonNode.Parse("""["keys","stops","dial"]"""); });
        Wrong("a mount on a view", "stands on a view", (_, rows) => { JsonNode middle = rows[2]![1]!.DeepClone(); rows[2]![1] = new JsonObject { ["base"] = middle, ["on"] = JsonNode.Parse("""[{"at":"views.centre","z":1,"node":{"seat":"corner","shape":"view","parts":["further"]}}]""") }; });
        Wrong("a small plan that is not there", "no small plan attic", (plan, _) => plan["small"] = "attic");
        // A part that is known and has no control yet is no fault.
        JsonNode known = Fresh(); known["plans"]![0]!["tree"]!["col"]![3]![1]!["parts"]!.AsArray().Add(Parts.Handover); Equal(PlanSet.Parse(known.ToJsonString(), plain).Faults.Count, 0, "a part without a control is a fault");
        Refuse(() => PlanSet.Parse("""{"format":"magic600-style-plans","version":2,"style":"x","plans":[]}""", plain), "version"); Refuse(() => PlanSet.Parse("""{"format":"plans","version":1,"style":"x","plans":[]}""", plain), "format");
        // A style without one plan stands whole in those of `plain`; and `plain` itself may lack none.
        PlanSet none = PlanSet.Parse("""{"format":"magic600-style-plans","version":1,"style":"none","plans":[]}""", plain); foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) Equal(none.Of(room, jumble).Style, PlainStyle.Id);
    }

    private static void K0T2SharesNeverGoUnderTheLeast()
    {
        var random = new Random(6);
        for (int turn = 0; turn < 2000; turn++)
        {
            int count = random.Next(1, 6); int[] shares = Enumerable.Range(0, count).Select(_ => random.Next(1, 60)).ToArray(), least = Enumerable.Range(0, count).Select(_ => random.Next(0, 300)).ToArray(); int length = random.Next(0, 1500);
            int[] sizes = PlanSet.ByShares(length, shares, least); Equal(sizes.Sum(), length, "pixels are lost"); Check(sizes.All(size => size >= 0), "a size under nothing");
            if (least.Sum() <= length) for (int i = 0; i < count; i++) Check(sizes[i] >= least[i], $"{sizes[i]} for a least of {least[i]}");
        }
        Sequence(PlanSet.ByShares(1000, new[] { 25, 75 }, new[] { 0, 0 }), new[] { 250, 750 }); Sequence(PlanSet.ByShares(1000, new[] { 10, 45, 45 }, new[] { 200, 0, 0 }), new[] { 200, 400, 400 });
    }

    private static void K0T2NothingChangesWhileAnEdgeIsDragged()
    {
        PlanSet plain = K0PlainPlans(); FloorPlan solve = plain.Of(Room.Solve, false); var choice = new PlanChoice();
        Check(choice.Take(plain, solve, new(1920, 1080, 1.5), false) && choice.Stands!.Given.Count == 0, "the first arrangement"); PlanFit whole = choice.Stands!;
        for (int width = 1900; width >= 960; width -= 20) Check(!choice.Take(plain, solve, new(width, 600, 1.5), true) && ReferenceEquals(choice.Stands, whole), "the arrangement moves under the pointer at " + width);
        Check(choice.Take(plain, solve, new(960, 600, 1.5), false) && choice.Stands != whole && choice.Stands!.Given.Count > 0 | choice.Stands.Small != "", "the drag ended, and nothing gave way");
        Check(!choice.Take(plain, solve, new(960, 600, 1.5), false), "the same arrangement is told as another one");
        // Another room is there at once.
        Check(choice.Take(plain, plain.Of(Room.Write, false), new(960, 600, 1.5), true) && choice.Plan!.Room == Room.Write, "a room waits for the pointer");
    }

    // ----- 3: a part's life, as far as it is data -----

    // Its one control stands in the main window, in the second one, or nowhere on its way.
    private sealed class K0Part : IPart
    {
        public K0Part(string id) { Id = id; }
        public string Id { get; }
        public string Title => Parts.Of(Id)!.Name; public bool Filled => true; public PartNeed Need { get; init; } = PartNeed.FromTheStart;
        public bool MayLeave => Parts.UnitOf(Id) != null;
        public string? Place = "main"; public bool Stuck, Lost; public int Settled;
        public void Shown(bool on) => Changed?.Invoke();
        public string? Settle() { Settled++; return null; }
        public void Leave() { if (Stuck) throw new InvalidOperationException(Id + " is stuck"); Place = null; }
        public bool Home() { Check(Place == null, $"{Id} goes home from {Place}"); if (Lost) return false; Place = "main"; return true; }
        public event Action? Changed;
    }

    private sealed class K0SecondWindow : ISecondWindow
    {
        public string? Take(string surface, ISurfaceBody body) { foreach (IPart part in ((PartsTogether)body).Parts) { var one = (K0Part)part; Check(one.Place == null, $"{one.Id} is taken from {one.Place}"); one.Place = "second"; } return null; }
        public void Front() { }
        public void Close() { }
    }

    private static void K0T3AUnitLeavesAndComesHomeWhole()
    {
        Sequence(Parts.UnitOf(Parts.Box)!.Parts, new[] { Parts.Notebook, Parts.Box }, "the notebook leaves without its box"); Equal(Parts.UnitOf(Parts.Timeline), null, "a part of the main window leaves it");
        Safe.Reset(); K0Part notebook = new(Parts.Notebook), box = new(Parts.Box); var surfaces = new Surfaces { Window = new K0SecondWindow() }; surfaces.Put(Surfaces.Editor, new PartsTogether(new[] { notebook, box }));
        void Both(string where, string why) => Equal((notebook.Place, box.Place), (where, where), why);
        foreach (SurfaceEnd end in Enum.GetValues<SurfaceEnd>())
        {
            Equal(surfaces.Show(Surfaces.Editor), null); Both("second", "the unit left in part"); surfaces.Home(end); Both("main", "the unit came home in part after " + end); Equal(surfaces.Second, null);
        }
        Check(notebook.Settled == box.Settled && box.Settled > 0 && Safe.Failures == 0, "the unit was not settled on its way: " + string.Join("; ", Safe.Log));
        // One of them cannot come home yet: the other waits with it, in the second window, and both come later.
        surfaces.Show(Surfaces.Editor); box.Lost = true; Equal(surfaces.Home(SurfaceEnd.Asked), surfaces.NotMoved(Surfaces.Editor)); Both("second", "half of the unit came home"); Equal(surfaces.Second, Surfaces.Editor);
        box.Lost = false; Equal(surfaces.Home(SurfaceEnd.Asked), null); Both("main", "the unit does not come home");
        // One of them cannot leave: the unit stays whole in the main window, and the solver hears of it.
        box.Stuck = true; Equal(surfaces.Show(Surfaces.Editor), surfaces.NotMoved(Surfaces.Editor)); Both("main", "half of the unit left"); Equal(surfaces.Second, null);
        // Even where one is stuck in the second window no part is nowhere, and the next press brings both.
        box.Stuck = false; surfaces.Show(Surfaces.Editor); box.Stuck = true; surfaces.Home(SurfaceEnd.Asked); Check(notebook.Place != null && box.Place == "second", "a part is nowhere"); box.Stuck = false; surfaces.Home(SurfaceEnd.Asked); Both("main", "the unit is lost after a fault"); Safe.Reset();
    }

    // Never: a part in two places or in none. Every room, window, style and set of parts.
    private static void K0T3EveryPartStandsOnce()
    {
        PlainStyle style = K0PlainStyle(); var random = new Random(3); int tabs = 0, drawers = 0;
        foreach (var (name, plans) in K0Styles().Append((PlainStyle.Id, K0PlainPlans())))
        {
            var seating = new Seating(); var has = new HashSet<string>(StringComparer.Ordinal); string[] all = Parts.All.Select(part => part.Id).Append("jumble.word").Append("focus_layer.editor").ToArray();
            for (int step = 0; step < 300; step++)
            {
                string one = all[random.Next(all.Length)];
                if (random.Next(3) == 0) { if (has.Remove(one)) Check(seating.Remove(one), one); } else if (has.Add(one)) seating.Put(one, Parts.Of(one)?.Seat ?? K0Seats.Lookup);
                if (random.Next(3) == 0) seating.Show(all[random.Next(all.Length)]);
                Room room = Rooms.All[random.Next(Rooms.All.Count)]; bool jumble = random.Next(2) == 0; PlanWindow window = K0Window(K0Windows[random.Next(K0Windows.Length)]);
                seating.Take(plans.Lay(plans.Fit(plans.Of(room, jumble), window, stands: has.Contains), window, style, has.Contains)); string where = $"{name}, {room}, {window}: ";
                string[] stand = seating.Now.SelectMany(seat => seat.Parts).ToArray(); Equal(stand.Length, stand.Distinct().Count(), where + "a part stands twice: " + string.Join(", ", stand.GroupBy(part => part).Where(part => part.Count() > 1).Select(part => part.Key)));
                Check(has.SetEquals(stand), where + "a part stands nowhere: " + string.Join(", ", has.Except(stand)) + "; or one that is not there: " + string.Join(", ", stand.Except(has)));
                Equal(seating.Now.Select(seat => seat.Key).Distinct().Count(), seating.Now.Count, where + "two seats of one name"); Check(seating.Now.Count(seat => seat.Drawer && seat.Open) <= 1, where + "two drawers are open");
                foreach (SeatNow seat in seating.Now)
                {
                    Check((seat.Front == null) == (seat.Parts.Count == 0) && (seat.Front == null || seat.Parts.Contains(seat.Front)), where + seat.Key + " shows " + seat.Front);
                    if (K0Seats.IsView(seat.Place.Seat.Id) && !seat.Drawer) Check(seat.Parts.Count <= 1, where + "tabs over an opening: " + string.Join(", ", seat.Parts)); if (seat.Parts.Count > 1) tabs++;
                    if (!seat.Drawer || !seat.Open) continue;
                    drawers++; PaneRect at = seat.Place.At; Check(!at.IsEmpty && at.X >= 0 && at.Y >= 0 && at.Right <= window.Width && at.Bottom <= window.Height, where + "a drawer outside the window: " + at);
                }
                // Whatever the window has can be brought to the front with one act.
                foreach (string part in has) { seating.Show(part); Check(seating.Shows(part), where + part + " cannot be shown"); }
            }
        }
        Check(tabs > 500 && drawers > 200, $"the walk saw too little: {tabs} seats with tabs, {drawers} open drawers"); var twice = new Seating(); twice.Put(Parts.Steps, K0Seats.Aside); bool refused = false; try { twice.Put(Parts.Steps, K0Seats.Page); } catch (ArgumentException) { refused = true; }
        Check(refused, "the window takes a part a second time");
    }

    private static void K0T3ASeatKeepsItsTabAndOneDrawerIsOpen()
    {
        PlanSet plans = K0PlainPlans(); PlainStyle style = K0PlainStyle(); var seating = new Seating(); foreach (string part in new[] { Parts.Global, Parts.Local, Parts.Steps, Parts.Piece, Parts.Locks, Parts.Shelf, Parts.History, Parts.Notebook, Parts.Help }) seating.Put(part, Parts.Of(part)!.Seat);
        void Room(Room room, int width = 1920, int height = 1080) { var window = new PlanWindow(width, height, 1); seating.Take(plans.Lay(plans.Fit(plans.Of(room, false), window, stands: seating.Has), window, style, seating.Has)); }
        Room(Magic600.Chrome.Room.Solve); Check(seating.Show(Parts.Locks) && seating.Shows(Parts.Locks) && !seating.Shows(Parts.Steps), "a tab does not come to the front"); Check(!seating.Show(Parts.Locks) && !seating.Show("nothing"), "a second press changes something");
        Room(Magic600.Chrome.Room.Write); Room(Magic600.Chrome.Room.Solve); Check(seating.Shows(Parts.Locks), "a seat forgets its tab when the room changes"); Room(Magic600.Chrome.Room.Solve, 960, 600); Room(Magic600.Chrome.Room.Solve); Check(seating.Shows(Parts.Locks), "a seat forgets its tab in a small window");
        // Help stands in no plan of Solve: it opens as a drawer over what is there, and another drawer closes it.
        Check(!seating.Shows(Parts.Help) && seating.Show(Parts.Help) && seating.Shows(Parts.Help), "Help does not open"); string drawer = seating.Drawer!; Check(seating.Of(Parts.Help)!.Place.At is { IsEmpty: false }, "Help has no place"); Check(seating.CloseDrawer() && !seating.Shows(Parts.Help) && seating.Drawer == null && !seating.CloseDrawer(), "the drawer does not close");
        seating.Show(Parts.Help); seating.Remove(Parts.Help); Check(seating.Drawer != drawer || seating.Of(Parts.Notebook)!.Key == drawer, "an empty drawer stays open");
    }

    // ----- 4: what a style's window may never do with a part -----

    // Never: the picture of the committed state under the name of a preview. A pane that draws with the core has an opening of its own, or it
    // stands in a drawer, where the frame gives it none and the pane says that it has no room.
    private static void K0T4APreviewHasItsPlaceOrSaysSo()
    {
        PlainStyle style = K0PlainStyle(); string[] panes = { Parts.Further, "history.view", "OwnView" };
        foreach (var (name, plans) in K0Styles().Append((PlainStyle.Id, K0PlainPlans()))) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var size in K0Windows)
        {
            var seating = new Seating(); foreach (string part in new[] { Parts.Global, Parts.Local, Parts.Notebook }) seating.Put(part, Parts.Of(part)!.Seat); foreach (string pane in panes) seating.Put(pane, K0Seats.Third);
            PlanWindow window = K0Window(size); FloorPlan plan = plans.Of(room, jumble); string where = $"{name}, {room}, Jumble {jumble}, {size}: ";
            Places places = plans.Lay(plans.Fit(plan, window, PlanSet.Third, seating.Has), window, style, seating.Has); seating.Take(places); SeatNow third = seating.Of(Parts.Further)!;
            if ((size == K0Tight || name == "graphite-bold" && size is (960, 600, 1) or (1280, 720, 1.5)) && third.Drawer) { Check(panes.All(pane => seating.Of(pane)!.Drawer) && places.Of(Parts.Further) == null, where + "a pane that draws has a seat that is no opening"); continue; }
            Check(!third.Drawer && panes.All(third.Parts.Contains), where + "the panes that draw stand in " + string.Join(", ", panes.Select(pane => seating.Of(pane)!.Key)));
            Check(places.All.Where(place => place != third.Place && place.Seat.Kind != SeatKind.OnPoint && place.Seat.Id != K0Seats.Band).All(place => !place.At.Overlaps(third.Place.At)), where + "something lies over the further view");
            foreach (string pane in panes) { seating.Show(pane); Check(seating.Shows(pane), where + pane + " does not come to the front"); }
            seating.Take(plans.Lay(plans.Fit(plan, window, null, seating.Has), window, style, seating.Has));
            Check(panes.All(pane => seating.Of(pane)!.Drawer || plan.Tree.Leaves().Any(leaf => leaf.Parts.Contains(pane))), where + "without a preview a pane that draws keeps a place");
        }
        // A window with no room for it stands as it would without.
        PlanSet plain = K0PlainPlans(); var little = new PlanWindow(640, 420, 1); FloorPlan solve = plain.Of(Room.Solve, false); PlanFit asked = plain.Fit(solve, little, PlanSet.Third), not = plain.Fit(solve, little);
        if (not.Holds) Check(asked.Holds, "a preview takes the last arrangement that fits"); else Equal(plain.Lay(asked, little, style).Of(Parts.Further), null, "a preview is squeezed in");
        // The shell: one way to an opening, which asks the frame first, and every answer but one is a refusal.
        static int Count(string text, string what) => text.Split(what).Length - 1;
        string shell = "renderer/shell/project/", hosts = Repo(shell + "HostPanes.cs"), preview = Repo(shell + "D02/ShellPreview.cs"); Equal(Count(hosts, "_seats.Ask("), 1, "who asks for an opening");
        foreach (string file in new[] { "D02/ShellPreview.cs", "ShellAdapters.Past.cs", "ShellAdapters.Own.cs" }) Equal((Count(Repo(shell + file), "_seats.Ask("), Count(Repo(shell + file), "AskFor(")), (0, 1), file + " asks for its opening past the frame");
        Check(hosts.Contains("Frame.OpensThere(pane) == false ? SeatAnswer.Overlaps", StringComparison.Ordinal) && preview.Contains("extras) == SeatAnswer.Taken)", StringComparison.Ordinal), "a refused preview is taken for one that has its picture");
        Check(preview.Contains("panel.Fits ? panel.DrawnOpenings()", StringComparison.Ordinal), "the ground stays open under a preview that was refused");
    }

    // One that has nothing to show takes no room and is no tab, and still comes when it is asked for.
    private static void K0T4WhatHasNothingIsNoTab()
    {
        PlanSet plans = K0PlainPlans(); PlainStyle style = K0PlainStyle(); var empty = new HashSet<string>(StringComparer.Ordinal); var seating = new Seating { Filled = part => !empty.Contains(part) };
        foreach (string part in new[] { Parts.Global, Parts.Local, Parts.Steps, Parts.Piece, Parts.Shelf, Parts.Commit }) seating.Put(part, Parts.Of(part)!.Seat);
        var window = new PlanWindow(1920, 1080, 1); bool Stands(string part) => seating.Has(part) && !empty.Contains(part);
        int Views() { Places at = plans.Lay(plans.Fit(plans.Of(Room.Solve, false), window, null, Stands), window, style, Stands); seating.Take(at); return at.Views.Sum(view => view.At.Width); }
        int wide = Views(); Check(!seating.Of(Parts.Piece)!.Drawer && !seating.Of(Parts.Shelf)!.Drawer, "the seats");
        empty.UnionWith(new[] { Parts.Piece, Parts.Shelf }); int wider = Views();
        Check(wider > wide && seating.Of(Parts.Piece)!.Drawer && seating.Of(Parts.Shelf)!.Drawer && !seating.Of(Parts.Steps)!.Parts.Contains(Parts.Piece), "a part with nothing has a place: " + string.Join("; ", seating.Now.Select(seat => seat.Key + " " + string.Join(",", seat.Parts))));
        Check(seating.Show(Parts.Piece) && seating.Shows(Parts.Piece), "a part with nothing cannot be asked for");
        Check(!Repo("tools/looklab/app/Chrome/Ui/FrameSeats.cs").Contains("space, PartStyles.Now, Seating.Has)", StringComparison.Ordinal), "the frame lays out what is there and not what has something");
    }

    // Safe mode is `plain` for every part that asks, whatever is chosen before it or in it.
    private static void K0T4SafeModeIsPlainForEveryPart()
    {
        IPartStyle? was = PartStyles.Chosen; var ring = new K0Ring(); PlainStyle plain = K0PlainStyle(); int told = 0; void Told() => told++;
        try
        {
            PartStyles.Put(ring); PartStyles.Changed += Told; PartStyles.Guard(plain); Check(ReferenceEquals(PartStyles.Now, plain) && told == 1, "safe mode keeps the chosen style");
            var other = new K0Counting(); PartStyles.Put(other); Check(ReferenceEquals(PartStyles.Now, plain) && told == 1, "a style that is chosen in safe mode stands in it"); Check(ReferenceEquals(PartStyles.Chosen, other), "the choice is lost");
            PartStyles.Guard(null); Check(ReferenceEquals(PartStyles.Now, other) && told == 2, "safe mode does not end");
        }
        finally { PartStyles.Changed -= Told; PartStyles.Guard(null); PartStyles.Put(was ?? K0PlainStyle()); }
        Check(Repo("renderer/shell/project/ShellChrome.cs").Contains("frame.SafeLook = live && overlay.SafeMode;", StringComparison.Ordinal), "the program's safe mode does not reach the look");
        // Who makes `plain` is the host's word at one place, and the frame knows it by its name and by no class.
        Check(PartStyles.Plain(SettingsLook().Resolve(), null) is PlainStyle && PartStyles.IsPlain(plain) && PartStyles.IsPlain(new K0Named(PlainStyle.Id)) && !PartStyles.IsPlain(ring), "what is plain");
        Check(!Regex.IsMatch(Repo("tools/looklab/app/Chrome/Ui/FrameSeats.cs") + Repo("tools/looklab/app/Chrome/Ui/ChromeFrame.cs"), @"\bPlainStyle\b"), "the frame makes or knows a style by its class");
    }

    // A file of plans that is wrong in whatever way is said once, and the window stands by those of `plain`.
    private static void K0T4AWrongFileOfPlansIsSaidOnce()
    {
        string folder = Path.Combine(Path.GetTempPath(), "k0-plans-" + Guid.NewGuid().ToString("N")); var said = new List<string>();
        try
        {
            void Write(string style, string text) { Directory.CreateDirectory(Path.Combine(folder, "styles", style)); File.WriteAllText(Path.Combine(folder, "styles", style, "plans.json"), text); }
            Write(PlainStyle.Id, Read(K0Plain)); Func<IPartStyle, PlanSet?> plans = PlanSet.From(folder, said.Add); Equal(plans(new K0Named("none")), null, "a style without a file"); Equal(said.Count, 0, string.Join("; ", said));
            const string Head = """{"format":"magic600-style-plans","version":1,"style":""";
            string[] bad = { "", "{", "[]", "5", "null", "{}", Head + "\"x\"}", Head + "5,\"plans\":[]}", Head + "\"x\",\"plans\":5}", Head + "\"x\",\"plans\":[5]}", Head + "\"x\",\"plans\":[{\"style\":\"x\"}]}", Head + "\"x\",\"shapes\":7,\"plans\":[]}", Head + "\"x\",\"shapes\":{\"aside\":{\"column\":[1]}},\"plans\":[]}", "\0" };
            for (int i = 0; i < bad.Length; i++)
            {
                string name = "bad" + i; Write(name, bad[i].Replace("\"x\"", "\"" + name + "\"")); said.Clear(); PlanSet? read = plans(new K0Named(name)); plans(new K0Named(name));
                Check(said.Count == 1 && said[0].Contains(name, StringComparison.Ordinal), $"{bad[i]}: said {said.Count} times: {string.Join("; ", said)}"); Equal(read, null, bad[i] + " is a plan");
            }
            // What only a layout shows is found before the window uses the plan: with forms that leave no hole, the ring covers its views.
            Write("ring", K0RingPlans); said.Clear(); PlanSet ring = plans(new K0Named("ring"))!; Check(said.Count == 1 && said[0].Contains("covers", StringComparison.Ordinal), "a ring without a hole: " + string.Join("; ", said));
            Equal(ring.Of(Room.Solve, false).Style, PlainStyle.Id, "a plan that covers the views is used"); Equal(PlanSet.Parse(K0RingPlans, K0PlainPlans()).Checked(new K0Ring()).Of(Room.Solve, false).Style, "ring", "a good plan is left out");
        }
        finally { if (Directory.Exists(folder)) Directory.Delete(folder, true); }
    }
    private sealed class K0Named : IPartStyle
    {
        private readonly PlainStyle plain = K0PlainStyle(); public K0Named(string name) => Name = name;
        public string Name { get; }
        public IPartForm Form(string part) => part == Parts.Timeline ? new Whole() : plain.Form(part); public Metrics Of(string part) => plain.Of(part); public Rgb Ink(string part, string role) => plain.Ink(part, role);
        public Move Move(string name) => plain.Move(name); public Play Play(in SolveEvent of) => plain.Play(of);
        // A form that leaves nothing of itself free.
        private sealed class Whole : IPartForm
        {
            public PartOutline Outline(PartSize size) => PartOutline.Box(size); public IReadOnlyList<PaneRect> Room(PartSize size) => Array.Empty<PaneRect>();
            public PartPoint Point(string name, PartSize size) => new(size.Width / 2f, size.Height / 2f);
        }
    }

    // F7 and back: every seat once and round again, the views among them, and never two seats that lead to each other alone.
    private static void K0TheKeyboardGoesFromSeatToSeat()
    {
        PlainStyle style = K0PlainStyle();
        foreach (var (name, plans) in K0Styles().Append((PlainStyle.Id, K0PlainPlans()))) foreach (Room room in Rooms.All) foreach (var size in K0Windows)
        {
            PlanWindow window = K0Window(size); Places places = plans.Lay(plans.Fit(plans.Of(room, false), window), window, style); string where = $"{name}, {room}, {size}";
            var stops = places.All.Where(place => !place.At.IsEmpty && !K0Seats.IsView(place.Seat.Id)).Select((place, i) => (Id: i + "." + place.Seat.Id, place.At)).Append((Id: SeatSteps.Views, places.Views.First().At)).ToArray();
            foreach (int by in new[] { 1, -1 })
            {
                var seen = new List<string>(); string? now = null; for (int i = 0; i < stops.Length; i++) seen.Add(now = SeatSteps.To(stops, now, by)!);
                Check(seen.Distinct().Count() == stops.Length && seen[^1] == SeatSteps.Views, where + ": " + string.Join(" ", seen)); foreach (var (id, _) in stops) Equal(SeatSteps.To(stops, SeatSteps.To(stops, id, by), -by), id, where + ": back from the seat after " + id);
            }
        }
        Equal(SeatSteps.To(Array.Empty<(string, PaneRect)>(), null, 1), null, "no seat"); var alone = new[] { (SeatSteps.Views, new PaneRect(0, 0, 9, 9)) }; Equal(SeatSteps.To(alone, SeatSteps.Views, 1), SeatSteps.Views, "the views alone");
        var columns = new[] { ("right", new PaneRect(90, 0, 9, 9)), ("low", new PaneRect(0, 50, 9, 9)), ("high", new PaneRect(0, 0, 9, 9)) }; Sequence(new[] { SeatSteps.To(columns, "high", 1), SeatSteps.To(columns, "low", 1), SeatSteps.To(columns, "right", 1) }, new[] { "low", "right", "high" }, "the order");
        // A row on one of the two keys, in the program's map or the solver's own, goes before them; the program's map has none.
        string frame = Repo("tools/looklab/app/Chrome/Ui/ChromeFrame.cs"); Check(frame.Contains("is not { } binding) return overlay == null && (SeatKey(key) || SecondKey(key));", StringComparison.Ordinal), "the solver's own row on F7 is not asked first");
        foreach (string map in new[] { "keymap.json", "keymap-d03.json" }) foreach (string key in SeatSteps.Words.Keys.Concat(SecondSteps.Words.Keys)) Check(!Read("data/design/" + map).Contains($"\"key\": \"{key}\"", StringComparison.Ordinal), $"{map} has a row on {key}");
    }

    // Never: what stands round a view lies over a sticker, or makes the view smaller than a view may be, or stands on one side wider than on the other.
    private static void K0T2WhatStandsRoundAViewLeavesItWhole()
    {
        PlainStyle style = K0PlainStyle(); int stood = 0, aside = 0;
        foreach (var (name, plans) in K0Styles()) foreach (Room room in Rooms.All) foreach (var size in K0Windows) foreach (int strip in new[] { -4, 0, 1, 28, 44, 400 })
        {
            PlanWindow window = K0Window(size); Place[] views = plans.Lay(plans.Fit(plans.Of(room, false), window), window, style).Views.ToArray(); string where = $"{name}, {room}, {size}, {strip}";
            foreach (Place view in views)
            {
                PaneRect at = view.At, open = RoundRoom.Opening(at, strip); bool stands = RoundRoom.Stands(at.Width, at.Height, strip); if (stands) stood++; else if (strip > 0) aside++;
                Equal((open.X - at.X, open.Y - at.Y, at.Right - open.Right, at.Bottom - open.Bottom), stands ? (strip, strip, strip, strip) : (0, 0, 0, 0), where); Check(!stands || open.Width >= FrameFit.MinViewWidth && open.Height >= FrameFit.MinSlotHeight, where + ": the view is " + open);
            }
            // The two openings never come nearer to each other than their places are.
            Check(views.Length < 2 || !RoundRoom.Opening(views[0].At, strip).Overlaps(RoundRoom.Opening(views[1].At, strip)), where + ": two openings overlap");
        }
        Check(stood > 100 && aside > 20, $"the walk saw too little: {stood} and {aside}");
    }

    // F8 sends what has the keyboard, and brings back what is there where nothing that may leave has it.
    private static void K0T3TheKeysOfTheSecondWindow()
    {
        foreach (string? there in Surfaces.All.Append(null)) foreach (string? at in Surfaces.All.Append(null))
            Equal(SecondSteps.Row(there, at), at != null && at != there ? (Surfaces.ShowRow, at) : there != null ? (Surfaces.CloseRow, there) : null, $"{at} has the keyboard and {there} is in the second window");
        foreach (var unit in Parts.Units) foreach (string part in unit.Parts) Equal(SecondSteps.Row(null, Parts.UnitOf(part)!.Id)?.Surface, unit.Id, part); Equal(Parts.UnitOf(Parts.Steps), null, "the steps leave");
        // Without a second window the two keys are nobody's and the list of keys does not name them.
        string steps = Repo("tools/looklab/app/Chrome/Ui/FrameSteps.cs"), list = Repo("tools/looklab/app/Chrome/Ui/KeyMapPanel.cs"); Check(steps.Contains("if (!HasSecond || !SecondSteps.Words.ContainsKey(key)) return false;", StringComparison.Ordinal) && list.Contains("bool has = frame.Surfaces?.Window != null;", StringComparison.Ordinal), "F8 is somebody's without a second window");
    }

    private static void K0T4ADrawerFollowsTheText()
    {
        PlanSet plans = K0PlainPlans(); PlainStyle style = K0PlainStyle();
        PaneRect At(double text) { var window = new PlanWindow(1920, 1080, text); return plans.Lay(plans.Fit(plans.Of(Room.Solve, false), window), window, style).DrawerAt(K0Seats.Page, new PartSize(400, 300)); }
        Equal((At(1).Width, At(1.5).Width), (400, 600), "the drawer of a part with larger text");
    }

    // ----- 4: another style -----

    // A ring with a hole for the pair, its steps on points of the ring, and a mount of its own. No part is changed for it.
    private sealed class K0Ring : IPartStyle
    {
        private readonly PlainStyle plain = K0PlainStyle();
        public string Name => "ring";
        public IPartForm Form(string part) => part == Parts.Timeline ? new Rim() : plain.Form(part);
        public Metrics Of(string part) => plain.Of(part);
        public Rgb Ink(string part, string role) => plain.Ink(part, role);
        public Move Move(string name) => plain.Move(name);
        public Play Play(in SolveEvent of) => plain.Play(of);
        private sealed class Rim : IPartForm
        {
            public PartOutline Outline(PartSize size) => new(Enumerable.Range(0, 64).Select(i => new PartPoint(size.Width / 2f * (1 + MathF.Cos(i * MathF.Tau / 64)), size.Height / 2f * (1 + MathF.Sin(i * MathF.Tau / 64)))).ToArray());
            public IReadOnlyList<PaneRect> Room(PartSize size) => new[] { new PaneRect(size.Width / 6, size.Height / 6, size.Width * 2 / 3, size.Height * 2 / 3) };
            public PartPoint Point(string name, PartSize size) => name == "now" ? new(size.Width, size.Height / 2f) : new(size.Width / 2f, size.Height / 2f);
        }
    }
    private const string K0RingPlans = """
        {"format":"magic600-style-plans","version":1,"style":"ring","plans":[{"style":"ring","room":"Solve","jumble":false,"gives":[["lookup","drawer"]],"small":"solve","tree":
        {"col":[[4,{"row":[[80,{"seat":"bar","shape":"line","parts":["bar"]}],[20,{"seat":"tools","shape":"menu","parts":["tools"]}]]}],[2,{"seat":"band","shape":"line","parts":["band"]}],
         [90,{"mount":"disc","row":[[20,{"seat":"lookup","shape":"column","parts":["shelf"]}],
          [55,{"base":{"seat":"under","shape":"rim","parts":["timeline"]},"on":[{"at":"under.centre","z":1,"node":{"row":[[50,{"seat":"views","shape":"one","parts":["global"]}],[50,{"seat":"views","shape":"one","parts":["local"]}]]}}]}],
          [25,{"seat":"aside","shape":"column","parts":["steps","commit","stops","piece","locks"]}]]}],
         [4,{"seat":"keys","shape":"line","parts":["keys"]}]]}}]}
        """;

    private static void K0T4AnotherStyleNeedsNoOtherPart()
    {
        PlanSet plans = PlanSet.Parse(K0RingPlans, K0PlainPlans()); Check(plans.Faults.Count == 0, string.Join("\n", plans.Faults)); var ring = new K0Ring();
        foreach (var size in K0Windows)
        {
            PlanWindow window = K0Window(size); PlanFit fit = plans.Fit(plans.Of(Room.Solve, false), window); Places places = plans.Lay(fit, window, ring); Check(fit.Holds && places.Faults().Count == 0, size + ": " + string.Join("; ", places.Faults()));
            Equal(places.Views.Count(), 2, "the views in " + size); if (fit.Small != "") continue;
            // The pair stands in the ring's hole, over the ring, which says where: nothing else in the window knows of it.
            PaneRect rim = places.Of(Parts.Timeline)!.At; foreach (Place view in places.Views) { Check(view.Seat.Kind == SeatKind.OnPoint && view.Z == 1 && view.Mount == "disc", "the seat on a point"); Check(new PaneRect(rim.X + rim.Width / 6, rim.Y + rim.Height / 6, rim.Width * 2 / 3, rim.Height * 2 / 3) is var hole && view.At.X >= hole.X && view.At.Right <= hole.Right && view.At.Y >= hole.Y && view.At.Bottom <= hole.Bottom, "a view on the ring"); }
            Equal(places.Point("timeline.now"), new PartPoint(rim.Right, rim.Y + rim.Height / 2f), "a point of the ring"); Equal(places.Point("dial.cap"), null, "a part that stands nowhere has a point");
        }
        Check(K0Windows.Any(size => plans.Fit(plans.Of(Room.Solve, false), K0Window(size)).Small == ""), "the ring never stands");
        // What covers a view is seen, and never passes in silence: a neighbour, the ring itself beside its hole, another view.
        var large = new PlanWindow(1920, 1080, 1); PlanFit same = plans.Fit(plans.Of(Room.Solve, false), large); Places covered = plans.Lay(same, large, new K0Ring()); PaneRect one = covered.Views.First().At;
        var wrong = new Places(covered.Window, covered.All.Select(place => place.Seat.Id == K0Seats.Aside ? place with { At = one } : place).ToArray(), covered.Drawers, ring); Check(wrong.Faults().Any(fault => fault.Contains("covers", StringComparison.Ordinal)), "a covered view passes");
        var beside = new Places(covered.Window, covered.All.Select(place => place.Seat.Id == K0Seats.Views ? place with { At = place.At.Offset(0, -place.At.Y) } : place).ToArray(), covered.Drawers, ring); Check(beside.Faults().Any(fault => fault.Contains("under (timeline) covers", StringComparison.Ordinal)), "a view on the ring passes");
        var two = new Places(covered.Window, covered.All.Select(place => place.Seat.Id == K0Seats.Views ? place with { At = one } : place).ToArray(), covered.Drawers, ring); Check(two.Faults().Any(fault => fault.Contains("overlap", StringComparison.Ordinal)), "two views in one place pass");
    }

    // A form, and the picture that it bakes, is made for a size and a style and never for a rebuild.
    private sealed class K0Counting : IPartStyle
    {
        private readonly PlainStyle plain = K0PlainStyle(); public int Asked;
        public string Name => "counting";
        public IPartForm Form(string part) { Asked++; return plain.Form(part); }
        public Metrics Of(string part) => plain.Of(part);
        public Rgb Ink(string part, string role) => plain.Ink(part, role);
        public Move Move(string name) => plain.Move(name);
        public Play Play(in SolveEvent of) => plain.Play(of);
    }

    private static void K0T5AFormIsMadeOnce()
    {
        IPartStyle? was = PartStyles.Stands ? PartStyles.Now : null; var one = new K0Counting(); PartStyles.Put(one); var forms = new PartForms(); var size = new PartSize(300, 200);
        try
        {
            PartForms.Made first = forms.Of(Parts.Steps, size); for (int i = 0; i < 50; i++) Check(ReferenceEquals(forms.Of(Parts.Steps, size), first), "a rebuild makes a form anew"); Equal((one.Asked, forms.Count), (1, 1), "forms asked for");
            PartForms.Made wide = forms.Of(Parts.Steps, new(400, 200)); Check(!ReferenceEquals(wide, first) && ReferenceEquals(wide.Form, first.Form) && wide.Outline.Contains(350, 100) && !first.Outline.Contains(350, 100), "another size"); Equal(one.Asked, 1, "another size asks for another form");
            forms.Of(Parts.Piece, size); PartStyles.Put(new K0Counting()); Check(!ReferenceEquals(forms.Of(Parts.Steps, new(400, 200)).Form, first.Form), "another style keeps the old form"); Equal(forms.Count, 4);
        }
        finally { PartStyles.Put(was ?? K0PlainStyle()); }
    }

    // The ground covers all of an opening that lies outside the outline of its view, and nothing of the view.
    private static void K0T5TheGroundLiesBesideAnOutline()
    {
        var size = new PartSize(240, 170); PartOutline Round(int corners) => new(Enumerable.Range(0, corners).Select(i => new PartPoint(120 + 118 * MathF.Cos(i * MathF.Tau / corners), 85 + 83 * MathF.Sin(i * MathF.Tau / corners))).ToArray());
        var star = new PartOutline(Enumerable.Range(0, 10).Select(i => new PartPoint(120 + (i % 2 == 0 ? 118 : 50) * MathF.Cos(i * MathF.Tau / 10 + .3f), 85 + (i % 2 == 0 ? 83 : 30) * MathF.Sin(i * MathF.Tau / 10 + .3f))).ToArray());
        foreach (PartOutline outline in new[] { Round(64), Round(3), star, new PartOutline(new PartPoint[] { new(20, 10), new(200, 10), new(200, 150), new(20, 150) }) })
        {
            var ground = new bool[size.Width, size.Height]; foreach (PaneRect piece in outline.Outside(size)) for (int x = piece.X; x < piece.Right; x++) for (int y = piece.Y; y < piece.Bottom; y++) { Check(!ground[x, y], $"{x},{y} is covered twice"); ground[x, y] = true; }
            for (int x = 0; x < size.Width; x++) for (int y = 0; y < size.Height; y++) Check(ground[x, y] != outline.Contains(x + .5f, y + .5f), $"{x},{y}: the ground and the view disagree");
        }
        Check(PartOutline.Box(size).IsBox(size) && PartOutline.Box(size).Outside(size).Count == 0 && !PartOutline.Box(size).IsBox(new(240, 171)), "a box has ground beside it"); Check(new PartOutline(Array.Empty<PartPoint>()).Outside(size).Sum(piece => piece.Width * piece.Height) == 240 * 170, "a view without an outline shows");
    }

    // What the shell does with the frame's answers; how the frame moves a part is the headless lane's (app/Live/K0SeatsUi.cs).
    private static void K0T5TheShellAsksTheFrame()
    {
        const string shell = "renderer/shell/project/"; string frame = Read("app/Chrome/Ui/ChromeFrame.cs"), chrome = Repo(shell + "ShellChrome.cs"), window = Repo(shell + "Shell.cs");
        string at = window.Substring(window.IndexOf("ulong? ViewAt(Vector2", StringComparison.Ordinal), 900); Check(at.IndexOf("_chrome?.Frame.OnGround(point) == true", StringComparison.Ordinal) is > 0 and var ground && ground < at.IndexOf("InOpening(point)", StringComparison.Ordinal), "a press beside a view's outline is a press on the view");
        Check(Repo(shell + "ShellAdapters.Overlay.cs").Contains("seat.Frame.SafeLook = Session.SafeMode;", StringComparison.Ordinal), "safe mode keeps the style"); Check(frame.Contains("if (dirty && !PartKeep.Composing(GetViewport())) Flush();", StringComparison.Ordinal), "a layout cuts off an input method");
        Check(chrome.IndexOf("ShellParts.Bring(this);", StringComparison.Ordinal) is > 0 and var bring && bring < chrome.IndexOf("frame.SelectWorkspace(frame.Workspaces.Order[0]);", StringComparison.Ordinal), "the parts come after the first layout");
        // One place hands a part to the frame: a package adds a line to the shell's table and changes nothing else.
        foreach (string file in Directory.GetFiles(FileAt("../../" + shell), "*.cs", SearchOption.TopDirectoryOnly)) if (Path.GetFileName(file) != "ShellParts.cs") Check(!File.ReadAllText(file).Contains("rame.Put(", StringComparison.Ordinal), Path.GetFileName(file) + " puts a part into the window");
    }

    // ----- the small models -----

    private static void K0RoomsKeepTheirOldIds()
    {
        WorkspaceSet shipped = WorkspaceSet.Load(FileAt("data/design/workspaces.json"));
        Sequence(Rooms.All.Select(Rooms.Id), new[] { "solve", "script", "analyse", "finish-" }); foreach (Room room in Rooms.All) { Check(shipped.Order.Contains(Rooms.Id(room)), room + " has no layout"); Equal(Rooms.Of(Rooms.Id(room)), (Room?)room); Equal(Rooms.Asked(Rooms.Row, Rooms.Asks(room)), (Room?)room); }
        Sequence(Rooms.All.Select(Rooms.Name), new[] { "Solve", "Write", "Research", "Review" }); Equal((Rooms.Of("reference"), Rooms.Opens("reference"), Rooms.Opens("solve")), ((Room?)Room.Solve, (string?)Parts.Help, (string?)null), "the lessons");
        Equal((Rooms.Of("my own"), Rooms.Asked(Rooms.Row, "preview:solve"), Rooms.Asked("workspace.set", "layout:solve"), Rooms.Asked(Rooms.Row, null)), ((Room?)null, (Room?)null, (Room?)null, (Room?)null), "what asks for no room");
        // The keys 1, 2, 3 and 5 ask for the rooms, and 4 for the lessons, as the keymap in force has them.
        JsonNode keys = JsonNode.Parse(Read("data/design/keymap-d03.json"))!; string? Asks(string key) => keys["bindings"]!.AsArray().Where(one => (string?)one!["key"] == key && (string?)one["command"] == Rooms.Row).Select(one => (string?)one!["argument"]).FirstOrDefault();
        Sequence(new[] { "1", "2", "3", "5" }.Select(Asks), Rooms.All.Select(Rooms.Asks), "the keys of the rooms"); Equal(Asks("4"), Rooms.Argument + Rooms.Lessons, "the key of the lessons");
    }

    private static SolveEvent K0Event(SolveKind kind) => new("s1:1:" + kind, kind, null, 1, 1);

    // K0: the parts that came are in the program's own settings, and a start has them again without a line. What another build put there stays.
    private static void K0WhatCameIsThereAtTheNextStart()
    {
        using var folder = new TestFolder(); Needs Fresh() { var needs = new Needs(); needs.Put(Parts.Locks, new(SolveKind.LockSet, "Locks: you locked an orbit")); needs.Put(Parts.Repairs, new(SolveKind.PreviewShown, "x")); return needs; }
        Needs first = Fresh(); Appearance look = SettingsLook(); var own = new OwnSettings(folder.Path) { Parts = first }; own.Lay(look); Equal(own.Keep(look), null); Check(!File.Exists(SettingsFile(folder)), "a start without a part that came writes a file");
        first.Happened(K0Event(SolveKind.LockSet)); Equal(own.Keep(look), null); JsonObject file = SettingsJson(folder); Check(file.ContainsKey("parts_came"), "what came is not kept"); file["parts_came"] = (string)file["parts_came"]! + " of_another_build"; File.WriteAllText(SettingsFile(folder), file.ToJsonString());
        foreach (bool safe in new[] { false, true })
        {
            Needs next = Fresh(); int lines = 0; next.Came += (_, _) => lines++; look = SettingsLook(); own = new OwnSettings(folder.Path) { Parts = next, Plain = safe }; own.Lay(look); Check(next.Has(Parts.Locks) && next.Waits(Parts.Repairs) && lines == 0, $"the next start, safe mode {safe}: {next.Store()}, {lines} lines");
            look.HighContrast = !look.HighContrast; Equal(own.Keep(look), null); Check(((string?)SettingsJson(folder)["parts_came"])?.Contains("of_another_build", StringComparison.Ordinal) == true, "another build's part is gone");
        }
        // The window makes it before the settings are laid, writes them when a part comes, and no later step puts an empty one in its place.
        string rows = Repo(SettingsWindow + "D03/RowsSettings.cs"); K2P4InOrder(rows, "the window's settings", "Parts = frame.Needs ??= new Needs(),", "own.Parts!.Changed += () => Kept?.Invoke();");
        foreach (string source in new[] { "ShellParts.cs", "ShellChrome.cs", "D03/RowsSettings.cs" }) Check(!Regex.IsMatch(Repo(SettingsWindow + source), @"Needs = new Needs\(\)"), source + " forgets what came");
    }

    // K0: a stored arrangement may name a pane that the window had and has no more. The rest of it stands as it stood, and the name stays stored.
    private static void K0T1AGonePaneIsNotDrawnAndKept()
    {
        foreach (string gone in Parts.Gone.Keys)
        {
            var frame = new FrameModel { Gone = pane => pane == gone }; PaneNode pair = PaneNode.Group(FrameModel.Pair), alone = PaneNode.Group(gone), beside = PaneNode.Group(gone, "reference"); beside.Active = 0;
            Check(alone.Seen(frame.Gone) == null && beside.Seen(frame.Gone) == beside && pair.Seen(frame.Gone) == pair, gone + ": one group");
            PaneNode split = PaneNode.Split(true, .5, pair, alone); Check(split.Seen(frame.Gone) == pair, gone + ": a side with nothing in it keeps its room"); PaneNode deep = PaneNode.Split(true, .6, PaneNode.Split(false, .5, pair, alone), beside); Check(deep.Seen(frame.Gone) == deep && deep.A!.Seen(frame.Gone) == pair, gone + ": deeper");
            frame.Bring("reference"); Check(frame.SetPairPlace("corner") && frame.Corner != null, "the fixture: a picture beside the work"); string stored = frame.Store().Replace("\"reference\"", $"\"{gone}\""); var old = new FrameModel { Gone = frame.Gone }; Check(old.Apply(stored), gone + ": the arrangement does not open");
            Check(old.Centre.Panes().Contains(gone) && !old.Seen.Panes().Contains(gone) && old.Seen.Panes().Contains(FrameModel.Pair) && old.Corner == null, $"{gone}: the views are a picture beside nothing"); Check(old.Arranged() is var kept && LayoutPreviews.Boxes(LayoutPreviews.CopyOf(old)).All(box => !box.Panes.Contains(gone)) && old.Arranged() == kept, gone + ": the drawing of the layout has it still"); Check(old.Store().Contains($"\"{gone}\"", StringComparison.Ordinal), gone + " is no more in what is stored");
        }
    }

    private static void K0NeedsGrowAndTheSwitchAddsNothing()
    {
        var needs = new Needs(); var told = new List<string>(); needs.Came += (part, why) => told.Add(part + ": " + why); int changed = 0; needs.Changed += () => changed++;
        needs.Put(new K0Part(Parts.Steps)); needs.Put(new K0Part(Parts.Locks) { Need = new(SolveKind.LockSet, "Locks: you locked an orbit") }); needs.Put(Parts.Repairs, new(SolveKind.PreviewShown, "Repairs: a twist is prepared"));
        Check(needs.Has(Parts.Steps) && !needs.Has(Parts.Locks) && !needs.Has("no such part"), "what is there from the start");
        Check(needs.Waits(Parts.Locks) && !needs.Waits(Parts.Steps) && !needs.Waits(Parts.Shelf), "a part that said nothing of when it comes is gone without a word");
        needs.Happened(K0Event(SolveKind.LockSet)); needs.Happened(K0Event(SolveKind.LockSet)); Sequence(told, new[] { "locks: Locks: you locked an orbit" }, "a part comes once, with its line"); Check(needs.Has(Parts.Locks) && changed == 1, "the part did not come");
        // A key that reaches a part shows it; nothing says "not yet".
        needs.Reach(Parts.Repairs); needs.Reach(Parts.Steps); Check(needs.Has(Parts.Repairs) && told.Count == 2, "a key did not bring the part"); string kept = needs.Store();
        // Show all, and back: the same window as before.
        var fresh = new Needs(); fresh.Put(Parts.Locks, new(SolveKind.LockSet, "x")); fresh.Put(Parts.Repairs, new(SolveKind.PreviewShown, "y")); fresh.Restore(kept + " of_another_build"); Check(fresh.Has(Parts.Locks) && fresh.Has(Parts.Repairs), "what came is lost over a restart"); Check(fresh.Store().Contains("of_another_build", StringComparison.Ordinal), "the name of another build is lost");
        fresh.Restore(""); string before = fresh.Store(); fresh.ShowAll(true); Check(fresh.Has(Parts.Locks) && fresh.Has("no such part"), "the switch shows not all"); fresh.ShowAll(false); Equal(fresh.Store(), before, "the switch leaves something behind"); Check(!fresh.Has(Parts.Locks), "the switch leaves a part behind");
        // What happens while all is shown is remembered, and comes without a line, since the part is on the screen.
        int lines = 0; fresh.Came += (_, _) => lines++; fresh.ShowAll(true); fresh.Happened(K0Event(SolveKind.LockSet)); fresh.ShowAll(false); Check(fresh.Has(Parts.Locks) && lines == 0, "what happened under the switch is forgotten");
        // One that has no event of its own waits for the call alone, and a key that reaches it is that call too.
        var asked = new Needs(); var said = new List<string>(); asked.Came += (part, why) => said.Add(part + ": " + why); asked.Put(Parts.Shelf, PartNeed.UntilReached("your first macro")); Check(asked.Waits(Parts.Shelf), "it is there from the start");
        foreach (SolveKind kind in Enum.GetValues<SolveKind>()) asked.Happened(K0Event(kind)); Check(asked.Waits(Parts.Shelf) && said.Count == 0, "an event brings it");
        asked.Reach(Parts.Shelf); asked.Reach(Parts.Shelf); Check(asked.Has(Parts.Shelf), "the call does not bring it"); Sequence(said, new[] { Parts.Shelf + ": your first macro" }, "its line");
        Check(PartNeed.FromTheStart.Always && !PartNeed.UntilReached("x").Always && !new PartNeed(SolveKind.LockSet, "x").Always && PartNeed.FromTheStart == new PartNeed(null, ""), "which are there from the start");
    }

    private static void K0PlainAnswersEveryQuestion()
    {
        Safe.Reset(); TokenSet tokens = SettingsLook().Resolve(); PlainStyle plain = K0PlainStyle(); JsonNode file = JsonNode.Parse(Repo(K0Parts))!;
        // Every row of the colour table but those of the puzzle has an ink, which is a token of that row.
        foreach (JsonNode? row in JsonNode.Parse(Repo("docs/architecture/1.0/design/colour-meanings.json"))!["rows"]!.AsArray())
        {
            string id = (string)row!["id"]!; if (id.StartsWith("ground.puzzle", StringComparison.Ordinal) || id.StartsWith("sticker.", StringComparison.Ordinal)) continue;
            string[] tokensOf = row["tokens"]!.AsArray().Select(token => (string)token!).ToArray(); Rgb ink = plain.Ink(Parts.Steps, id);
            Check(tokensOf.Length == 0 ? ink == tokens.Colour("text.secondary") || id == "ground.icon" : tokensOf.Select(tokens.Colour).Contains(ink), id + " has another colour than today");
        }
        Equal(Safe.Failures, 0, "plain has no answer: " + string.Join("; ", Safe.Log.Take(3)));
        foreach (JsonNode? move in file["moves"]!.AsArray()) { string id = (string)move!["id"]!; Move told = plain.Move(id); Equal(told.Ease.Count, 4, id); Check(told.Ms >= 0 && ((string)move["of"]! == "new") == PlainStyle.NotYet.Contains(id), id + " is a time of today, or it is none"); }
        Metrics steps = plain.Of(Parts.Steps); Equal((steps.Least, steps.Type.Count, steps.Type[TextRole.Value].Size, steps.Type[TextRole.Number].Tabular, steps.Type[TextRole.Code].Face), (new PartSize(200, 122), Enum.GetValues<TextRole>().Length, tokens.TypeSize("ui", "body"), true, "code"));
        foreach (PartKind part in Parts.All) foreach (string point in part.Points) { PartPoint at = plain.Form(part.Id).Point(point.Replace("0..n", "7").Replace("0..", ""), new(100, 60)); Check(at.X is >= 0 and <= 100 && at.Y is >= 0 and <= 60, part.Id + "." + point); }
        Equal(Safe.Failures, 0, "a known name is reported: " + string.Join("; ", Safe.Log.Take(3)));
        // What nobody knows is said once, and the window goes on.
        Equal(plain.Form(Parts.Dial).Point("lever", new(10, 10)), new PartPoint(5, 5)); plain.Form(Parts.Dial).Point("lever", new(10, 10)); plain.Move("no.such.move"); plain.Move("no.such.move"); Equal(Safe.Failures, 2, "a missing name is said once"); Safe.Reset();
        Equal(plain.Play(K0Event(SolveKind.Solved)), Play.None);
        // The window's style: whoever listens hears of another one once, and a listener that fails keeps nobody else from it.
        int heard = 0; Action fails = () => throw new InvalidOperationException("a part"), hears = () => heard++; PartStyles.Changed += fails; PartStyles.Changed += hears; PartStyles.Put(plain); PartStyles.Put(plain); PartStyles.Changed -= fails; PartStyles.Changed -= hears;
        Check(PartStyles.Stands && ReferenceEquals(PartStyles.Now, plain) && heard == 1 && Safe.Failures == 1, "the style of the window"); Safe.Reset();
        // The interfaces and models know nothing of Godot, so that they can be tested here.
        foreach (string name in new[] { "Room", "Parts", "FloorPlan", "PartStyle", "Needs", "StepsRow" }) Check(!Read($"app/Chrome/Model/{name}.cs").Contains("using Godot", StringComparison.Ordinal), name + " needs Godot");
        Equal((StepsRow.Empty.IsEmpty, (StepsRow.Empty with { Loose = new("1", RowStepKind.Turn, "A", "A", 1) }).IsEmpty), (true, false));
    }

    private static void K0OutlinesTellInsideFromOutside()
    {
        PartOutline box = PartOutline.Box(new(100, 50)); Check(box.Contains(1, 1) && box.Contains(99, 49) && !box.Contains(101, 20) && !box.Contains(50, -1), "a box");
        PartOutline round = new K0Ring().Form(Parts.Timeline).Outline(new(100, 100)); Check(round.Contains(50, 50) && round.Contains(98, 50) && !round.Contains(3, 3) && !round.Contains(97, 97), "a press outside a round view is a press on it");
    }
}
