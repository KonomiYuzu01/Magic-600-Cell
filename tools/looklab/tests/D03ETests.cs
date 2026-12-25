using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// ADR-D03, track E (learning and the run): its console tests. Program.cs registers this list once (build step A0); the track
// adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03ETests() => new (string, Action)[]
    {
        ("D03ELadderKeepsTheFilesOrder", D03ELadderKeepsTheFilesOrder),
        ("D03ELadderMarksChangeOnlyAfterACheck", D03ELadderMarksChangeOnlyAfterACheck),
        ("D03ELadderCheckNamesNoMove", D03ELadderCheckNamesNoMove),
        ("D03ELadderTryOpensTheFixtureAndNoMark", D03ELadderTryOpensTheFixtureAndNoMark),
        ("D03ELadderOnlyWhenTheHostAsks", D03ELadderOnlyWhenTheHostAsks),
        ("D03ELevelOpensItsKeys", D03ELevelOpensItsKeys),
        ("D03ELadderEnablesNothing", D03ELadderEnablesNothing),
        ("D03EPassedLevelsStartQuiet", D03EPassedLevelsStartQuiet),
        ("D03EFixturesLieBeyondAFivePressWalk", D03EFixturesLieBeyondAFivePressWalk),
        ("D03EDiagramUsesEveryLevelOnce", D03EDiagramUsesEveryLevelOnce),
        ("D03EAnArrowEnablesNothing", D03EAnArrowEnablesNothing),
        ("D03ERewardsReadOnTheirCards", D03ERewardsReadOnTheirCards),
        ("D03E12AStarCycleOnTheSample", D03E12AStarCycleOnTheSample),
        ("D03E10TheGlanceKitsStatesReadTrue", D03E10TheGlanceKitsStatesReadTrue),
        ("D03D17TheGlanceTestsOtherArms", D03D17TheGlanceTestsOtherArms),
        ("D03E11TheLockFixtureIsBuiltAndTheRestStayBlocked", D03E11TheLockFixtureIsBuiltAndTheRestStayBlocked),
    };

    private static string D03ELearnFolder => FileAt("data/learn");

    // E10 (ADR-D03.63; ADR-D01 revision 4, section 6, experiment 1): the glance test's kit. The card has the six
    // questions in the experiment's order, and the last one's required answer is "none". A frame is a state under a
    // family and a condition, and the kit lists no more frames than its cap. Each state's rows run on the sample's
    // model, and the truth the kit states for it is what the model then says: the working orbit, the orbits locked
    // as a whole, where the Wanted piece is, the Target frame and the route.
    private static void D03E10TheGlanceKitsStatesReadTrue()
    {
        using var kit = JsonDocument.Parse(File.ReadAllText(Path.Combine(D03ELearnFolder, "glance.json")));
        JsonElement root = kit.RootElement;
        Equal(root.GetProperty("format").GetString(), "magic600-d03-glance-kit/1", "the kit's format");
        string[] questions = root.GetProperty("questions").EnumerateArray().Select(q => q.GetProperty("id").GetString()!).ToArray();
        Check(questions.SequenceEqual(new[] { "working", "locked", "wanted", "frame", "route", "next" }), "the card's questions are not the experiment's six, in its order");
        JsonElement last = root.GetProperty("questions").EnumerateArray().Last();
        Check(last.GetProperty("required").GetString() == "none" && root.GetProperty("questions").EnumerateArray().Count(q => q.TryGetProperty("required", out _)) == 1,
            "only the last question has a required answer, and it is none");
        Equal(root.GetProperty("pass_bar").GetDouble(), .9, "the pass bar"); Equal(root.GetProperty("card_seconds").GetInt32(), 120, "the card's time");
        string[] families = root.GetProperty("families").EnumerateArray().Select(f => f.GetString()!).ToArray();
        Check(families.OrderBy(f => f, StringComparer.Ordinal).SequenceEqual(Directory.GetFiles(FileAt("data/design/themes"), "*.json").Select(Path.GetFileNameWithoutExtension).OrderBy(f => f, StringComparer.Ordinal)),
            "the kit's families are not the design's theme families");
        string[] conditions = root.GetProperty("conditions").EnumerateArray().Select(c => c.GetProperty("id").GetString()!).ToArray();
        Check(conditions.SequenceEqual(new[] { "normal", "protan", "deutan", "tritan", "high-contrast", "rail-ticks", "strip-row" }),
            "the conditions are not normal, the three simulations, high contrast and the two comparison arms");
        Check(conditions.Skip(1).Take(3).All(c => ColourMetric.Simulations.Contains(c)), "a simulation the product does not run");
        Equal(root.GetProperty("density").GetString(), "compact", "the density");
        JsonElement[] states = root.GetProperty("states").EnumerateArray().ToArray();
        int frames = states.Length * families.Length * conditions.Length;
        Check(frames > 0 && frames <= root.GetProperty("frame_cap").GetInt32() && root.GetProperty("frame_cap").GetInt32() == 300, $"{frames} frames against the cap");
        var ids = new HashSet<string>(states.SelectMany(s => families.SelectMany(f => conditions.Select(c => $"{s.GetProperty("id").GetString()}-{f}-{c}"))));
        string[] card = root.GetProperty("card").EnumerateArray().Select(f => f.GetString()!).ToArray();
        Check(card.Length == 4 && card.Distinct().Count() == 4 && card.All(ids.Contains), "the card's frames are not four of the kit's");
        Check(families.All(f => card.Any(c => c.Contains("-" + f + "-"))) && card.Any(c => c.EndsWith("-high-contrast", StringComparison.Ordinal))
            && card.Any(c => ColourMetric.Simulations.Any(s => c.EndsWith("-" + s, StringComparison.Ordinal))), "the card does not cover both families, a simulation and high contrast");

        var seen = new HashSet<string>(); var wrong = new List<string>();
        foreach (JsonElement state in states)
        {
            string id = state.GetProperty("id").GetString()!;
            var demo = new SolvingDemo(Atlas); var draft = new OperationDraft(); var set = new BlockSet(demo.State.Atlas); var locks = new PositionLocks();
            foreach (JsonElement row in state.GetProperty("rows").EnumerateArray())
            {
                string command = row[0].GetString()!; string? argument = row[1].ValueKind == JsonValueKind.Null ? null : row[1].GetString();
                string? why = command switch
                {
                    "orbit.switch" => demo.SwitchOrbit(argument),
                    "target.frame.set" => demo.SetFrame(argument),
                    "target.current.set" => demo.SetTarget(argument),
                    "input.destination.set" => draft.SetRoute(argument),
                    BlockKeys.OrbitSetRow or BlockKeys.OrbitUnlockRow => BlockKeys.Run(command, argument, demo, set, locks, null, out _),
                    _ => "the kit names a row this test does not run",
                };
                Equal(why, null, $"{id}: {command} {argument}");
            }
            SolvingState s = demo.State;
            string place = s.WantedPlace();
            string truth = string.Join(" | ", OrbitAtlas.Name(s.Orbit),
                string.Join(",", OrbitRailModel.Cells(s, true).Where(c => c.Protection.HasFlag(ProtectionKinds.Orbit)).Select(c => c.Id)),
                place.Length == 0 ? "unset" : place.StartsWith("at ", StringComparison.Ordinal) || place.StartsWith("in ", StringComparison.Ordinal) ? place.Substring(3) : place,
                s.Frame.ToString(), draft.Route.ToString());
            JsonElement stated = state.GetProperty("truth");
            string kitSays = string.Join(" | ", stated.GetProperty("working").GetString(), string.Join(",", stated.GetProperty("locked").EnumerateArray().Select(o => o.GetString())),
                stated.GetProperty("wanted").GetString(), stated.GetProperty("frame").GetString(), stated.GetProperty("route").GetString());
            if (kitSays != truth) wrong.Add($"{id}: the kit says {kitSays}; the sample says {truth}");
            Check(Regex.IsMatch(truth.Split(" | ")[2], @"^(p\d{4}|Target|A|B|unset)$"), $"{id}: the Wanted piece's place reads {place}");
            seen.Add(truth);
        }
        Check(wrong.Count == 0, string.Join("; ", wrong));
        // The states differ, so a frame's answers cannot be carried over from another's.
        Check(seen.Count == states.Length, "two states of the kit have the same answers");
        Check(states.Select(s => s.GetProperty("truth").GetProperty("working").GetString()).Distinct().Count() >= 3
            && states.Any(s => s.GetProperty("truth").GetProperty("locked").GetArrayLength() == 0) && states.Any(s => s.GetProperty("truth").GetProperty("locked").GetArrayLength() > 1)
            && new[] { "Home", "Captured" }.All(f => states.Any(s => s.GetProperty("truth").GetProperty("frame").GetString() == f))
            && new[] { "Draft", "Direct" }.All(r => states.Any(s => s.GetProperty("truth").GetProperty("route").GetString() == r)),
            "the states do not vary the working orbit, the locks, the frame and the route");
    }

    // E11 (D03-L-06; PV-4): the fixture of the level whose row the sample now carries out. lv4-protect names an orbit
    // and its predicate is that orbit's line of the rail's screen text. The line is not on the start's rail; no lock,
    // block or solving row run without its argument, one to five times, makes it true, and X locks only the rail
    // cell it is hovered on; the orbit's lock row with the named orbit makes it true and says so. The finder reads
    // the typed row. Every fixture still blocked names a row that neither the solving surface, the lock rows nor the
    // setup rows carry out.
    // ADR-D03 D17 (ADR-D03.27, .31, .63): the other arm of each comparison the glance test settles. The rail's tick
    // arm stands a tick before every fifth cell, in the rail's draw order whichever order that is, and is one field of
    // the cells it stands before; without it the rail's dump is what it was. The kit names the tick arm and the stacked
    // pair as conditions, each the arm of one comparison against normal.
    private static void D03D17TheGlanceTestsOtherArms()
    {
        Equal(RailTicks.Every, 5, "a tick every five cells");
        Sequence(Enumerable.Range(0, OrbitAtlas.Count).Where(RailTicks.Before), new[] { 5, 10, 15, 20, 25, 30 }, "the cells a tick stands before");
        var demo = new SolvingDemo(Atlas);
        foreach (bool byId in new[] { false, true })
            foreach (bool undefined in new[] { false, true })
                foreach (bool instruments in new[] { false, true })
                {
                    var cells = OrbitRailModel.Cells(demo.State, byId);
                    var plain = ScreenWords.Rail(cells, undefined, instruments);
                    var same = ScreenWords.Rail(cells, undefined, instruments, false);
                    var ticked = ScreenWords.Rail(cells, undefined, instruments, true);
                    Check(plain.All(cell => !cell.ContainsKey("tick")) && same.All(cell => !cell.ContainsKey("tick")), "a rail with no ticks names one");
                    Sequence(Enumerable.Range(0, ticked.Count).Where(i => ticked[i].ContainsKey("tick")), new[] { 5, 10, 15, 20, 25, 30 }, "the ticks of the dump");
                    for (int i = 0; i < ticked.Count; i++)
                    {
                        bool has = ticked[i].ContainsKey("tick");
                        Equal(ticked[i].Count, plain[i].Count + (has ? 1 : 0), "the tick is the one field added to " + cells[i].Id);
                        if (has) Equal(ticked[i]["tick"], true, "the tick's value");
                        Check(plain[i].All(pair => Equals(ticked[i][pair.Key], pair.Value)), "the tick arm changed another field of " + cells[i].Id);
                    }
                }

        using var kit = JsonDocument.Parse(File.ReadAllText(Path.Combine(D03ELearnFolder, "glance.json")));
        JsonElement[] conditions = kit.RootElement.GetProperty("conditions").EnumerateArray().ToArray();
        JsonElement[] arms = conditions.Where(c => c.TryGetProperty("arm", out _)).ToArray(), pairs = conditions.Where(c => c.TryGetProperty("pair", out _)).ToArray();
        Check(arms.Length == 1 && arms[0].GetProperty("id").GetString() == "rail-ticks" && arms[0].GetProperty("arm").GetString() == "rail.ticks"
            && arms[0].GetProperty("rows").GetArrayLength() == 0 && arms[0].GetProperty("after").GetArrayLength() == 0, "the tick arm is not one condition with no row");
        Check(pairs.Length == 1 && pairs[0].GetProperty("id").GetString() == "strip-row" && pairs[0].GetProperty("pair").GetString() == "stacked", "the row arm is not one condition with the pair stacked");
        // The row arm's rows: the sample program's entry prepares the layout, Apply takes it, and the layout's undo puts
        // the views side by side again. The entry is one the sample's layout program exports.
        // The entry's run goes through the run queue, so the kit waits longer than a run costs before Apply.
        string[] Rows(string list) => pairs[0].GetProperty(list).EnumerateArray().Select(r => r[0].GetString() + " " + (r[1].ValueKind == JsonValueKind.Null ? "" : r[1].GetString())).ToArray();
        Sequence(Rows("prepare"), new[] { "script.layout.stacked " }, "the row arm's program");
        Sequence(Rows("rows"), new[] { LayoutPreviews.ApplyRow + " " + LayoutPreviews.Argument + "layout.stacked" }, "the row arm's Apply");
        Check(kit.RootElement.GetProperty("prepare_ms").GetInt32() >= 1000 * RunQueue.Cost * 2 - 1e-9, "the wait after the program's row is under twice a run's cost");
        Sequence(pairs[0].GetProperty("after").EnumerateArray().Select(r => r[0].GetString()!), new[] { "layout.undo" }, "the row arm's way back");
        Check(SixCs.Entries("layout", File.ReadAllText(FileAt("data/samples/layout.6cs"))).Any(e => e.Command == "script.layout.stacked"), "the sample's layout program exports no stacked entry");
        var compared = kit.RootElement.GetProperty("comparisons").EnumerateArray().ToDictionary(c => c.GetProperty("clause").GetString()!, c => c);
        Sequence(compared.Keys.OrderBy(k => k, StringComparer.Ordinal), new[] { "ADR-D03.27", "ADR-D03.31" }, "the comparisons");
        Equal(compared["ADR-D03.27"].GetProperty("condition").GetString(), "strip-row", "the strip's other arm");
        Equal(compared["ADR-D03.31"].GetProperty("condition").GetString(), "rail-ticks", "the rail's other arm");
        Check(compared.Values.All(c => c.GetProperty("baseline").GetString() == "normal"), "a comparison's built arm is not normal");
    }

    private static void D03E11TheLockFixtureIsBuiltAndTheRestStayBlocked()
    {
        OrbitAtlas atlas = Atlas;
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder);
        Check(ladder.Fixtures.TryGetValue("lv4-protect", out LearnFixture? fixture) && fixture.Built && fixture.Level == "LV4" && fixture.State == "mid-solve"
            && fixture.Kind == LearnAnswerKind.Predicate && fixture.Predicate.Count == 1, "lv4-protect is not a built predicate fixture of LV4 on the mid-solve state");
        Check(ladder.Level("LV4")!.Fixture == "lv4-protect" && ladder.Blocked("LV4") == null && ladder.Try("LV4") && ladder.OpenFixture?.Id == "lv4-protect", "Try on LV4 does not open its fixture");
        string name = Regex.Match(fixture!.Task!, @"\bO\d\d\b").Value; int orbit = int.Parse(name.Substring(1), System.Globalization.CultureInfo.InvariantCulture);
        string line = fixture.Predicate["screen"];
        Equal(line, name + " lock: whole orbit", "the predicate is not the named orbit's whole-orbit line");
        string Line(SolvingDemo d) => OrbitRailModel.Lines(OrbitRailModel.Cells(d.State, true), true).First(l => l.StartsWith(name + " ", StringComparison.Ordinal));
        Equal(Line(new SolvingDemo(atlas)), name + " lock: none", "the named orbit is not open at the start");

        foreach (string row in new[] { BlockKeys.OrbitSetRow, BlockKeys.OrbitUnlockRow, BlockKeys.ProtectRow, BlockKeys.ReleaseRow, BlockKeys.AddRow, BlockKeys.RemoveRow, BlockKeys.NextRow })
            for (int presses = 1; presses <= 5; presses++)
            {
                var d = new SolvingDemo(atlas); var blocks = new BlockSet(atlas); var locks = new PositionLocks();
                for (int i = 0; i < presses; i++) BlockKeys.Run(row, null, d, blocks, locks, null, out _);
                Check(Line(d) != line, $"{row} without its argument, run {presses} time(s), locks {name}");
            }
        foreach (string command in D03ESolvingCommands)
            for (int presses = 1; presses <= 5; presses++)
            {
                var d = new SolvingDemo(atlas);
                for (int i = 0; i < presses; i++) D03ESolve(d, command, null);
                Check(Line(d) != line, $"{command} without its argument, run {presses} time(s), locks {name}");
            }
        var demo = new SolvingDemo(atlas);
        Check(BlockKeys.OnRail(BlockKeys.ProtectRow, null, null, demo.State) == null, "X with no rail cell hovered runs an orbit's lock");
        Check(BlockKeys.OnRail(BlockKeys.ProtectRow, null, orbit, demo.State) == (BlockKeys.OrbitSetRow, name), "X on the named orbit's cell is not its lock row");
        Equal(BlockKeys.Run(BlockKeys.OrbitSetRow, name, demo, new BlockSet(atlas), new PositionLocks(), null, out string said), null, "the lock row with the named orbit");
        Equal(said, $"Locked {name}: whole orbit");
        Equal(Line(demo), line, "after its lock row the named orbit's line is not the predicate's");
        Equal(ladder.Check("lv4-protect", LearnReading.State(new Dictionary<string, string> { ["screen"] = Line(demo) }))?.Passed, true);

        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        TypedCall? call = CallLine.Read("> " + BlockKeys.OrbitSetRow + " " + name, registry);
        Check(call != null && call.Command == BlockKeys.OrbitSetRow && call.Argument == name, $"the typed lock row reads as {call?.Command} with {call?.Argument ?? "no argument"}");

        var blocked = ladder.Fixtures.Values.Where(f => !f.Built).ToList();
        Sequence(blocked.Select(f => f.Id).OrderBy(id => id, StringComparer.Ordinal),
            new[] { "lv11-sets", "lv12-keys", "lv13-orient", "lv2-return", "lv6-draft", "lv9-reuse" }, "the blocked fixtures changed");
        foreach (LearnFixture f in blocked)
            Check(registry.Commands.ContainsKey(f.Blocked!) && !D03ESolvingCommands.Contains(f.Blocked!) && !BlockKeys.Handles(f.Blocked!) && !SetupSearch.Ids.Contains(f.Blocked!),
                $"{f.Id} is blocked by {f.Blocked}, which the sample carries out");
    }

    // E12 (ADR-D03.62; T3-Q10): one whole star cycle on the sample's model, part by part, as the fixture lv8-star asks.
    // The solver names the Target and reads the strip; the setup search answers for the named Target; the star's word
    // is the Template bound to the strip's roles, and it joins Core; a setup row fills Prepare and Cleanup around it
    // and never an empty Core; the check passes in both modes, so the draft can be committed; in chronological order
    // the word is the setup, the star's word and the setup undone. Every row of this Target passes its check, so a
    // unit may take any row. The typed call of each row is read as the finder reads it: a macro's name takes the rest
    // of the line, in the bare form and in the echoed call form.
    private static void D03E12AStarCycleOnTheSample()
    {
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder);
        Check(ladder.Fixtures.TryGetValue("lv8-star", out LearnFixture? fixture) && fixture.Built && fixture.Level == "LV8" && fixture.State == "mid-solve"
            && fixture.Kind == LearnAnswerKind.Predicate, "lv8-star is not a built predicate fixture of LV8 on the mid-solve state");
        string position = Regex.Match(fixture!.Task!, @"\bp\d{4}\b").Value;
        Check(fixture.Predicate.Count == 1 && fixture.Predicate["screen"] == position, "the predicate does not read the named Target on the last screen");
        // LV8's own check stays transfer only: the level names no fixture, and Try opens its card.
        Check(ladder.Level("LV8")!.Fixture == null && ladder.Try("LV8") && ladder.OpenFixture == null, "Try on LV8 opens a fixture");

        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        SetupRows.AddDrafts(registry, File.ReadAllText(FileAt("data/design/command-rows-d02.json")));
        const string star = "Three-cycle on roles";
        foreach ((string typed, string command, string? argument) in new (string, string, string?)[]
        {
            ("> target.current.set " + position, "target.current.set", position), ("> setup.search", SetupSearch.Search, null),
            ("> macro.add " + star, "macro.add", star), ("macro.add(\"" + star + "\");", "macro.add", star), ("> macro.add", "macro.add", null),
            ("> setup.row.use 1", SetupSearch.Use, "1"), ("> operation.execute", "operation.execute", null),
            // A choice between listed values and an id stay one word each.
            ("> protection.policy.set strict", "protection.policy.set", "strict"), ("> buffer.assign B p3599", "buffer.assign", "B:p3599"),
        })
        {
            TypedCall? call = CallLine.Read(typed, registry);
            Check(call != null && call.Command == command && call.Argument == argument, $"{typed} reads as {call?.Command} with {call?.Argument ?? "no argument"}");
        }
        var palette = new PaletteModel(registry, Keymap.Parse(File.ReadAllText(FileAt("data/design/keymap.json")), registry), (_, _) => null);
        Equal(palette.AsTyped("macro.add(\"" + star + "\");"), "> macro.add " + star, "the echoed call as typed mode");
        Check(palette.Find("macro.add(\"" + star + "\");") is [{ Command: "macro.add", Argument: star }], "the echoed call does not name the one row with the macro's name");

        var demo = new SolvingDemo(Atlas);
        SolvingState s = demo.State;
        // Name and read.
        Equal(demo.SetTarget(position), null, "naming the Target");
        Check(s.Cells().First(c => c.Slot == "target").Value == position, "the strip's Target cell does not read the named position");
        string wanted = s.WantedPlace();
        Check(Regex.IsMatch(wanted, @"^at p\d{4}$") && wanted != "at " + position, "the strip does not read where the Wanted piece is: " + wanted);
        // Set up: the search answers for the named Target, and a row fills nothing around an empty Core.
        var setup = new SetupSearch(); var draft = new OperationDraft(); var library = new LibraryModel();
        var asked = UserEvent.Click("Fill");
        Equal(setup.Run(s, null), null, "the setup search");
        Equal(setup.NamedLine(), "for " + position + ", the Target", "the setup slot's named line");
        SetupResult found = setup.Current ?? throw new InvalidOperationException("the setup search shows no result");
        Check(found.Rows.Count > 0 && setup.Fill("1", draft, asked) != null && draft.Count == 0, "a row filled an empty Core");
        // Add: the star's word is the Template bound to the strip's roles, named by its binding.
        (LibraryRecord? bound, string? why) = library.Macro(star, s);
        if (bound == null) throw new InvalidOperationException("the Template does not bind to the strip: " + why);
        Check(Regex.IsMatch(bound.Name, "^" + Regex.Escape(star) + @"\(Target " + position + @", A p\d{4}, B p\d{4}\)$"), "the bound word is not named by its binding: " + bound.Name);
        Equal(library.Insert(draft, star, s), null, "adding the star's word");
        Check(draft.Active == 1 && draft.Twists(1).SequenceEqual(bound.Word) && draft.Count == bound.Word.Count, "the star's word did not join Core");
        // Fill, check and the word's order.
        Equal(setup.Fill("1", draft, asked), null, "filling from row 1");
        SetupRow row = found.Rows[0];
        Check(draft.Twists(0).SequenceEqual(row.Word) && draft.Twists(2).SequenceEqual(row.Inverse) && draft.Twists(1).SequenceEqual(bound.Word), "the row did not fill Prepare and Cleanup around Core");
        Check(draft.Word.SequenceEqual(row.Word.Concat(bound.Word).Concat(row.Inverse)), "the word is not the setup, the star's word and the setup undone, in that order");
        Check(draft.Checked == CheckResult.Passed && draft.Result(CheckMode.Strict) == CheckResult.Passed && draft.StagedCheck().Status == PreviewStatus.Ready && draft.CanCommit,
            "the star cycle's draft does not pass its check");
        for (int n = 1; n <= found.Rows.Count; n++)
        {
            var other = new OperationDraft(); var again = new SetupSearch();
            Check(library.Insert(other, star, s) == null && again.Run(s, null) == null && again.Fill(n.ToString(System.Globalization.CultureInfo.InvariantCulture), other, asked) == null && other.CanCommit,
                $"row {n} of {position}'s setup does not pass the check");
        }
    }

    // A small ladder for the rules: two levels, a value fixture, a predicate fixture and a blocked one.
    private const string D03ELevels = """
        {"format":"magic600-d03-levels/2","note":"","marks":{"open":"open","passed":"passed","transferred":"transferred","not_measured":"not measured"},
         "levels":[
          {"id":"LV0","name":"Arrive","card":"Find any command.","discloses":{"layout":"solve","keys":["command.find"]},"fixture":null,"after":[],"reward":null},
          {"id":"LV3","name":"Read the rail","card":"Read a residual level.","discloses":{"layout":"solve","keys":[]},"fixture":"f-lv3","after":["LV0"],"reward":null},
          {"id":"LV4","name":"Protect","card":"Lock an orbit.","discloses":{"layout":"solve","keys":[]},"fixture":"f-lv4","after":["LV3"],"reward":{"slot":"reward.unlock.first_block","words":"a small note"}},
          {"id":"LV5","name":"Name a target","card":"Name a Target.","discloses":{"layout":"solve","keys":[]},"fixture":"f-lv5","after":["LV3","S1"],"reward":null}
         ]}
        """;
    private const string D03EFixtures = """
        {"format":"magic600-d03-fixtures/1","note":"","fixtures":[
          {"id":"f-lv3","level":"LV3","state":"s1","digest":"d1","task":"Read the count.","answer":{"kind":"value","value":12}},
          {"id":"f-lv4","level":"LV4","state":"s1","digest":"d1","task":"Lock it.","answer":{"kind":"predicate","value":{"locked":"orbit 3","digest":"d1"}}},
          {"id":"f-lv5","level":"LV5","state":null,"digest":null,"task":null,"answer":null,"blocked":"target.current.set"}
        ]}
        """;
    private const string D03EProgress = """{"format":"magic600-d03-progress/1","note":"","passed":[],"transferred":["LV0"]}""";

    // E1: the ladder's rows are levels.json's, in the file's order; the folder is found beside the design folder.
    private static void D03ELadderKeepsTheFilesOrder()
    {
        Equal(LearnLadder.FolderBeside(FileAt("data/design")), Path.GetFullPath(D03ELearnFolder));
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder);
        using var file = JsonDocument.Parse(File.ReadAllText(Path.Combine(D03ELearnFolder, LearnLadder.LevelsFile)));
        var ids = file.RootElement.GetProperty("levels").EnumerateArray().Select(row => row.GetProperty("id").GetString()).ToArray();
        Sequence(ladder.Levels.Select(level => level.Id), ids, "the ladder does not keep the file's order");
        Equal(ladder.Levels.Count, 22);
        Equal(ladder.Levels[0].Id, "LV0"); Equal(ladder.Levels[15].Id, "LV15"); Equal(ladder.Levels[^1].Id, "LJ6");
        Check(ladder.Levels.All(level => LearnLadder.Words(level.Card) <= LearnLadder.CardWords), "a card is over its words");
        Check(ladder.Levels.All(level => !ladder.Passed(level.Id) && !ladder.Transferred(level.Id)), "the sample store starts with a mark");
        Check(ladder.Selected == null && ladder.LastCheck == null, "a card or a check is open on load");
        // E3: five built fixtures and nine blocked ones; a level's Try opens its named fixture, and LV3 owns a second.
        // E12: a sixth, the star cycle, which LV8 owns and does not name. E11: a seventh, LV4's, once blocked. B15: an
        // eighth, LV7's, once blocked.
        // C25: a ninth, LV1's, once blocked.
        Equal(ladder.Fixtures.Values.Count(fixture => fixture.Built), 9);
        Equal(ladder.Fixtures.Values.Count(fixture => !fixture.Built), 6);
        Check(ladder.Try("LV3") && ladder.OpenFixture?.Id == "lv3-residual" && ladder.Fixtures["lv3-unknown"].Level == "LV3", "LV3's fixtures");
        Check(ladder.Blocked("LV6")?.Blocked == "operation.check" && ladder.Blocked("LV4") == null && !ladder.Passed("LV3"), "LV6 is not blocked by its row");
        // A repeated level, an over-long card and a fixture its level does not name are refused.
        Refuse(() => new LearnLadder(D03ELevels.Replace("\"id\":\"LV3\"", "\"id\":\"LV0\""), D03EFixtures.Replace("\"level\":\"LV3\"", "\"level\":\"LV0\""), D03EProgress), "LV0");
        Refuse(() => new LearnLadder(D03ELevels.Replace("Find any command.", string.Join(' ', Enumerable.Repeat("word", 51))), D03EFixtures, D03EProgress), "LV0");
        Refuse(() => new LearnLadder(D03ELevels.Replace("\"fixture\":\"f-lv3\"", "\"fixture\":\"f-lv4\""), D03EFixtures, D03EProgress), "LV3");
        Refuse(() => new LearnLadder(D03ELevels, D03EFixtures.Replace(",\"blocked\":\"target.current.set\"", ""), D03EProgress), "f-lv5");
        Refuse(() => new LearnLadder(D03ELevels, D03EFixtures.Replace("\"task\":null,\"answer\":null", "\"task\":\"Name it.\",\"answer\":null"), D03EProgress), "f-lv5");
    }

    // E1: opening a card changes no mark; passed changes only after a check that matches; transferred comes from the store.
    private static void D03ELadderMarksChangeOnlyAfterACheck()
    {
        var ladder = new LearnLadder(D03ELevels, D03EFixtures, D03EProgress);
        // E7: a node's two marks have fixed places. The first reads open or passed; the second reads transferred, or
        // "not measured" for a level the store does not list.
        Equal(ladder.FixedMarks("LV3"), ("open", "not measured"));
        Equal(ladder.FixedMarks("LV0"), ("open", "transferred"));
        Check(ladder.Select("LV3") && ladder.Selected?.Id == "LV3" && !ladder.Passed("LV3"), "opening a card changed a mark");
        Check(!ladder.Select("LV99") && ladder.Selected?.Id == "LV3", "an unknown card opened");
        Equal(ladder.Check("f-lv3", LearnReading.Of("11")), new LearnCheck("LV3", "f-lv3", false));
        Check(!ladder.Passed("LV3"), "a missed check marked the level");
        Equal(ladder.Check("f-lv3", LearnReading.Of(" 12 ")), new LearnCheck("LV3", "f-lv3", true));
        Equal(ladder.FixedMarks("LV3"), ("passed", "not measured"));
        var unlocked = new Dictionary<string, string> { ["digest"] = "d1" };
        Equal(ladder.Check("f-lv4", LearnReading.State(unlocked))?.Passed, false);
        unlocked["locked"] = "orbit 3";
        Equal(ladder.Check("f-lv4", LearnReading.State(unlocked))?.Passed, true);
        // A blocked or unknown fixture runs no check and changes nothing.
        Check(ladder.Check("f-lv5", LearnReading.Of("7")) == null && !ladder.Passed("LV5"), "a blocked fixture was checked");
        Check(ladder.Check("f-none", LearnReading.Of("7")) == null, "an unknown fixture was checked");
        Equal(ladder.LastCheck, new LearnCheck("LV4", "f-lv4", true));
        Check(!ladder.Transferred("LV3") && !ladder.Transferred("LV4"), "a check marked a transfer");
    }

    // E1: a check's result carries the level, the fixture and the outcome, and nothing that could name a move; the ladder
    // exposes no member that enables, gates or stages anything.
    private static void D03ELadderCheckNamesNoMove()
    {
        Sequence(typeof(LearnCheck).GetProperties().Select(p => p.Name).OrderBy(n => n, StringComparer.Ordinal),
            new[] { "Fixture", "Level", "Passed" }, "a check's result carries more than its outcome");
        // The compiler's own accessors (add_Changed, remove_Changed, get_ and set_) are not the ladder's names.
        string[] members = typeof(LearnLadder).GetMembers()
            .Where(member => member is not System.Reflection.MethodInfo { IsSpecialName: true })
            .Select(member => member.Name).Distinct().ToArray();
        foreach (string word in new[] { "Enable", "Unlock", "Grant", "Gate", "Stage", "Suggest", "Next", "Hint", "Move", "Twist" })
            Check(!members.Any(name => name.Contains(word, StringComparison.OrdinalIgnoreCase)), "the ladder has a member named " + word);
    }

    // E2: Try opens the level's card and its built fixture and changes no mark; a level with no fixture opens its card
    // only; a blocked fixture is named for the host's refusal and never opens.
    private static void D03ELadderTryOpensTheFixtureAndNoMark()
    {
        var ladder = new LearnLadder(D03ELevels, D03EFixtures, D03EProgress);
        Check(ladder.Try("LV3") && ladder.Selected?.Id == "LV3" && ladder.OpenFixture?.Id == "f-lv3", "Try did not open the fixture");
        Check(!ladder.Passed("LV3") && ladder.LastCheck == null, "Try changed a mark or ran a check");
        Check(ladder.Try("LV0") && ladder.Selected?.Id == "LV0" && ladder.OpenFixture == null, "Try on a level without a fixture opened one");
        Equal(ladder.Blocked("LV5")?.Blocked, "target.current.set");
        Check(ladder.Blocked("LV3") == null && ladder.Blocked("LV0") == null && ladder.Blocked("LV99") == null, "a level that Try can run is blocked");
        Check(ladder.Try("LV5") && ladder.OpenFixture == null, "a blocked fixture opened");
        Check(!ladder.Try("LV99"), "Try ran on an unknown level");
        Sequence(ladder.Levels.Select(level => ladder.FixedMarks(level.Id)), new[] { ("open", "transferred"), ("open", "not measured"), ("open", "not measured"), ("open", "not measured") });
    }

    // E7 (ADR-D03.45; T5-Q1 (2); D03-L-03): the ladder as a sequence diagram. Each level is one node. A node's column is
    // its rank by the arrows into it, and its row is its turn in that column, in the file's order.
    private static void D03EDiagramUsesEveryLevelOnce()
    {
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder); LearnDiagram diagram = ladder.Diagram;
        Sequence(diagram.Nodes.Select(node => node.Level), ladder.Levels.Select(level => level.Id), "the nodes are not the levels, once each, in the file's order");
        Equal(diagram.Nodes.Select(node => (node.Column, node.Row)).Distinct().Count(), diagram.Nodes.Count, "two nodes share a place");
        // The solving levels are one row of sixteen columns. The Jumble levels start beside LV7, because LJ1 comes after LV6.
        for (int i = 0; i <= 15; i++) Equal(diagram.Node("LV" + i), new LearnNode("LV" + i, i, 0));
        for (int i = 1; i <= 6; i++) Equal(diagram.Node("LJ" + i), new LearnNode("LJ" + i, 6 + i, 1));
        Equal((diagram.Columns, diagram.Rows), (16, 2));
        Equal(diagram.Node("LV99"), (LearnNode?)null);
        // An arrow joins two levels and runs to a later column: fifteen along the solving levels, LV6 to LJ1, and five
        // along the Jumble levels. A source outside the ladder is a step of the language path, kept as a word on the node.
        Equal(diagram.Arrows.Count, 21);
        Check(diagram.Arrows.All(arrow => diagram.Node(arrow.From)!.Column < diagram.Node(arrow.To)!.Column), "an arrow runs to an earlier column");
        Check(diagram.Arrows.Contains(new LearnArrow("LV6", "LJ1")) && diagram.Arrows.Contains(new LearnArrow("LV12", "LV13")) && diagram.Arrows.Contains(new LearnArrow("LJ5", "LJ6")), "an arrow of the figure is missing");
        Sequence(ladder.Level("LJ6")!.After, new[] { "LJ5", "S1" });
        Sequence(diagram.Outside("LJ6"), new[] { "S1" });
        Check(ladder.Levels.Where(level => level.Id != "LJ6").All(level => diagram.Outside(level.Id).Count == 0) && diagram.Outside("LV99").Count == 0, "another level names a step outside the ladder");
        // The small ladder: two levels after LV3 share a column, in the file's order.
        LearnDiagram small = new LearnLadder(D03ELevels, D03EFixtures, D03EProgress).Diagram;
        Sequence(small.Nodes, new[] { new LearnNode("LV0", 0, 0), new LearnNode("LV3", 1, 0), new LearnNode("LV4", 2, 0), new LearnNode("LV5", 2, 1) });
        Sequence(small.Arrows, new[] { new LearnArrow("LV0", "LV3"), new LearnArrow("LV3", "LV4"), new LearnArrow("LV3", "LV5") });
        Sequence(small.Outside("LV5"), new[] { "S1" });
        // An arrow names a level of the file or a step of the language path, once, and the arrows never come back.
        Refuse(() => new LearnLadder(D03ELevels.Replace("\"after\":[\"LV0\"]", "\"after\":[\"LV0\",\"LV0\"]"), D03EFixtures, D03EProgress), "LV3");
        Refuse(() => new LearnLadder(D03ELevels.Replace("\"after\":[\"LV0\"]", "\"after\":[\"LV9\"]"), D03EFixtures, D03EProgress), "LV3");
        Refuse(() => new LearnLadder(D03ELevels.Replace("\"after\":[\"LV0\"]", "\"after\":[\"Step\"]"), D03EFixtures, D03EProgress), "LV3");
        // The language path has the steps S1 to S7 and no other.
        Equal(LearnLadder.LanguageSteps, 7, "the language path's steps");
        foreach (string step in new[] { "S1", "S7" })
            Sequence(new LearnLadder(D03ELevels.Replace("\"after\":[\"LV0\"]", "\"after\":[\"" + step + "\"]"), D03EFixtures, D03EProgress).Diagram.Outside("LV3"), new[] { step });
        foreach (string none in new[] { "S0", "S8", "S99", "S01", "S", "s1" })
            Refuse(() => new LearnLadder(D03ELevels.Replace("\"after\":[\"LV0\"]", "\"after\":[\"" + none + "\"]"), D03EFixtures, D03EProgress), "LV3");
        Refuse(() => new LearnLadder(D03ELevels.Replace("\"fixture\":null,\"after\":[]", "\"fixture\":null,\"after\":[\"LV4\"]"), D03EFixtures, D03EProgress), "LV0");
        Refuse(() => new LearnLadder(D03ELevels.Replace("\"after\":[\"LV3\"]", "\"after\":[\"LV4\"]"), D03EFixtures, D03EProgress), "LV4");
        Refuse(() => new LearnLadder(D03ELevels.Replace(",\"after\":[\"LV0\"]", ""), D03EFixtures, D03EProgress), "level");
    }

    // E7: an arrow is the order in which cards are offered and never a gate (the sequence's rule R1). With no level
    // passed, every card opens and every Try runs, the last node first; a Try that cannot run names a command row,
    // never a level. The layout reads the arrows alone: no mark, no store and no fixture.
    private static void D03EAnArrowEnablesNothing()
    {
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder);
        Check(ladder.Levels.All(level => !ladder.Passed(level.Id) && !ladder.Transferred(level.Id)), "a level starts with a mark");
        foreach (LearnLevel level in ladder.Levels.AsEnumerable().Reverse())
        {
            Check(ladder.Select(level.Id) && ladder.Selected == level, level.Id + ": its card did not open before the levels it comes after");
            Check(ladder.Try(level.Id), level.Id + ": Try did not run before the levels it comes after");
            if (ladder.Blocked(level.Id) is { } blocked)
                Check(blocked.Blocked != null && ladder.Level(blocked.Blocked) == null && !blocked.Blocked.StartsWith("S", StringComparison.Ordinal), level.Id + ": Try is held by a level");
        }
        Check(ladder.Levels.All(level => !ladder.Passed(level.Id)), "opening the cards against the arrows changed a mark");
        var disclosure = new KeyDisclosure();
        ladder.Disclose(disclosure, "LV15");
        Sequence(disclosure.Opened.OrderBy(c => c, StringComparer.Ordinal), ladder.Level("LV15")!.Keys.OrderBy(c => c, StringComparer.Ordinal), "LV15 opened other keys than its own");
        // Passing a level moves no node and adds no arrow.
        LearnNode[] before = ladder.Diagram.Nodes.ToArray(); int arrows = ladder.Diagram.Arrows.Count;
        LearnFixture built = ladder.Fixtures.Values.First(fixture => fixture.Built && fixture.Kind == LearnAnswerKind.Value);
        Check(ladder.Check(built.Id, LearnReading.Of(built.Value!))?.Passed == true && ladder.Passed(built.Level), "a built fixture's own answer did not pass");
        Sequence(ladder.Diagram.Nodes, before, "a passed level moved a node");
        Equal(ladder.Diagram.Arrows.Count, arrows);
        string model = Read("app/Chrome/Model/Learn.cs");
        int from = model.IndexOf("public sealed class LearnDiagram", StringComparison.Ordinal), to = model.IndexOf("public sealed class LearnLadder", StringComparison.Ordinal);
        Check(from > 0 && to > from, "the diagram's class is not before the ladder's");
        string layout = model.Substring(from, to - from);
        foreach (string reads in new[] { "Passed", "Transferred", "Fixture", "Blocked", "Marks" })
            Check(!layout.Contains(reads, StringComparison.Ordinal), "the layout reads " + reads);
    }

    // E8 (ADR-D03.35; T5-Q3 (1); D03-L-05): what a level's reward is reads on its card, in place. Three levels carry one,
    // each named by the slot the learning sequence proposes for it; the surface is words only.
    private static void D03ERewardsReadOnTheirCards()
    {
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder);
        Sequence(ladder.Levels.Where(level => level.Reward != null).Select(level => (level.Id, level.Reward!.Slot)),
            new[] { ("LV8", "reward.unlock.first_insertion"), ("LV10", "reward.unlock.first_block"), ("LV15", "moment.whole_puzzle") }, "the levels that carry a reward");
        Sequence(LearnLadder.RewardSlots, new[] { "reward.unlock.first_insertion", "reward.unlock.first_block", "moment.whole_puzzle" });
        // The card's line: the word Reward, then what it is. A level with no reward has no line.
        Equal(ladder.RewardLine("LV8"), "Reward: " + ladder.Level("LV8")!.Reward!.Words);
        Check(ladder.RewardLine("LV8")!.Contains("a diagram or a theory note", StringComparison.Ordinal), "LV8's card does not say what the reward is");
        Check(ladder.RewardLine("LV0") == null && ladder.RewardLine("LV14") == null && ladder.RewardLine("LV99") == null, "a level with no reward surface has a reward line");
        // The card with its disclosed rows and its reward stays within the card's words.
        Check(ladder.Levels.All(level => LearnLadder.Words(level.Card) + level.Keys.Count + (ladder.RewardLine(level.Id) is { } line ? LearnLadder.Words(line) : 0) <= LearnLadder.CardWords), "a card with its reward is over its words");
        // A reward is words on a card: opening the card earns nothing and changes no mark.
        Check(ladder.Select("LV8") && !ladder.Passed("LV8") && !ladder.Transferred("LV8"), "opening a card with a reward changed a mark");
        // The file names a known surface, once, with its words.
        var small = new LearnLadder(D03ELevels, D03EFixtures, D03EProgress);
        Equal(small.Level("LV4")!.Reward, new LearnReward("reward.unlock.first_block", "a small note"));
        Equal(small.RewardLine("LV4"), "Reward: a small note");
        Refuse(() => new LearnLadder(D03ELevels.Replace("reward.unlock.first_block", "reward.unlock.other"), D03EFixtures, D03EProgress), "LV4");
        Refuse(() => new LearnLadder(D03ELevels.Replace("\"after\":[\"LV3\",\"S1\"],\"reward\":null", "\"after\":[\"LV3\",\"S1\"],\"reward\":{\"slot\":\"reward.unlock.first_block\",\"words\":\"another\"}"), D03EFixtures, D03EProgress), "LV5");
        Refuse(() => new LearnLadder(D03ELevels.Replace(",\"words\":\"a small note\"", ""), D03EFixtures, D03EProgress), "LV4");
        Refuse(() => new LearnLadder(D03ELevels.Replace("\"after\":[],\"reward\":null", "\"after\":[]"), D03EFixtures, D03EProgress), "level");
    }

    // CS M2 (Fable, 6 December 2026): a level opens its commands' keys in the key map's disclosure when its card is
    // opened or it is tried. With disclosure on, an opened level's keys read disclosed and an unopened level's unbound.
    private static void D03ELevelOpensItsKeys()
    {
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder);
        var disclosure = new KeyDisclosure();
        Check(disclosure.State("orbit.switch", "Tab") == null, "disclosure is on before a level opened a key");
        ladder.Disclose(disclosure, "LV3");
        Check(disclosure.On, "opening a level left disclosure off");
        Sequence(disclosure.Opened.OrderBy(c => c, StringComparer.Ordinal), ladder.Level("LV3")!.Keys.OrderBy(c => c, StringComparer.Ordinal), "LV3 opened other keys");
        Equal(disclosure.State("orbit.switch", "Tab"), KeyCapState.Disclosed);
        Equal(disclosure.State("view.residuals", "R"), KeyCapState.Disclosed);
        Equal(disclosure.State("target.current.set", "T"), (KeyCapState?)null);
        ladder.Disclose(disclosure, "LV99");
        Equal(disclosure.Opened.Count, ladder.Level("LV3")!.Keys.Count);
        // A level with no key opens nothing; the user's own choice stays.
        disclosure.Set("off");
        ladder.Disclose(disclosure, "LV8");
        Check(!disclosure.On, "a level turned disclosure back on after the user turned it off");
    }

    // Fable's answer to M2's open point (6 December 2026): a unit starts with the levels its profile has passed opened
    // and used in the key map's disclosure, so their keys read as quiet bound keys; the levels it has not passed start
    // unopened, and only what the agent opens during the unit shows as new (PV-3's word).
    private static void D03EPassedLevelsStartQuiet()
    {
        const string progress = """{"format":"magic600-d03-progress/1","note":"","passed":["LV3"],"transferred":[]}""";
        var ladder = new LearnLadder(File.ReadAllText(Path.Combine(D03ELearnFolder, LearnLadder.LevelsFile)),
            File.ReadAllText(Path.Combine(D03ELearnFolder, LearnLadder.FixturesFile)), progress);
        var bindings = new[]
        {
            new Binding("Tab", "any", "orbit.switch", null, null),
            new Binding("R", "any", "view.residuals", null, null),
            new Binding("T", "any", "target.current.set", null, null),
            // A working key whose row no level's discloses.keys names, so no card can ever open it (O1).
            new Binding("H", "any", "appearance.high_contrast.set", null, null),
        };
        var disclosure = new KeyDisclosure();
        ladder.StartDisclosure(disclosure, bindings);
        Check(disclosure.On, "a passed level left disclosure off");
        Equal(disclosure.State("orbit.switch", "Tab"), KeyCapState.Bound);
        Equal(disclosure.State("view.residuals", "R"), KeyCapState.Bound);
        Equal(disclosure.State("target.current.set", "T"), (KeyCapState?)null);
        Equal(disclosure.State("appearance.high_contrast.set", "H"), (KeyCapState?)null);
        // What the agent opens during the unit is new.
        ladder.Disclose(disclosure, "LV5");
        Equal(disclosure.State("target.current.set", "T"), KeyCapState.Disclosed);
        // A profile that has passed nothing opens nothing and leaves disclosure off: every key shows its label as it is
        // (A12, ADR-D03.46; part 1's O1 workaround is gone).
        var none = new KeyDisclosure();
        LearnLadder.Load(D03ELearnFolder).StartDisclosure(none, bindings);
        Check(none.Opened.Count == 0 && !none.On, "a profile with no passed level opened keys");
        Equal(none.State("appearance.high_contrast.set", "H"), (KeyCapState?)null);
        Equal(none.State("orbit.switch", "Tab"), (KeyCapState?)null);
    }

    // Rule R1, by behaviour (CS minor 5): the ladder is handed no command registry and no key binding, so it cannot
    // change a row's availability or a key; trying and disclosing every level leaves a registry's rows as they were,
    // and the disclosure holds only the commands the levels disclose, never a used key.
    private static void D03ELadderEnablesNothing()
    {
        Check(!typeof(LearnLadder).GetMethods().SelectMany(m => m.GetParameters()).Any(p =>
            p.ParameterType == typeof(CommandRegistry) || p.ParameterType == typeof(Keymap) || p.ParameterType == typeof(ChromeCommand)),
            "the ladder takes a registry, a key map or a command");
        var registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        string Rows() => string.Join("|", registry.Commands.Keys.OrderBy(id => id, StringComparer.Ordinal));
        string before = Rows();
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder);
        var disclosure = new KeyDisclosure();
        foreach (LearnLevel level in ladder.Levels) { ladder.Try(level.Id); ladder.Disclose(disclosure, level.Id); }
        Equal(Rows(), before);
        Check(disclosure.Used.Count == 0, "the ladder used a key");
        Check(disclosure.Opened.All(command => ladder.Levels.Any(level => level.Keys.Contains(command))), "the ladder opened a command no level discloses");
    }

    // E2 after the fresh read: the ladder exists only when the host asks (the shell with D02 on). A design folder staged
    // as the shell stages it, with learn/ beside it, gives no ladder by default, and the ladder when asked.
    private static void D03ELadderOnlyWhenTheHostAsks()
    {
        string folder = Path.Combine(Path.GetTempPath(), "d03e-" + Guid.NewGuid().ToString("N"));
        try
        {
            string design = Path.Combine(folder, "design"), learn = Path.Combine(folder, "learn");
            Directory.CreateDirectory(design); Directory.CreateDirectory(learn);
            File.Copy(Path.Combine(Root, "docs/progress/1.0/glossary/terms.json"), Path.Combine(design, "glossary-terms.json"));
            File.Copy(FileAt("data/design/help-figures.json"), Path.Combine(design, "help-figures.json"));
            foreach (string name in new[] { LearnLadder.LevelsFile, LearnLadder.FixturesFile, LearnLadder.ProgressFile })
                File.Copy(Path.Combine(D03ELearnFolder, name), Path.Combine(learn, name));
            var commands = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
            var catalog = HelpCatalog.Load(Path.Combine(design, "glossary-terms.json"), Path.Combine(design, "help-figures.json"), commands);
            var off = new LearnModel(catalog);
            Check(off.Ladder == null && off.LadderProblem == null, "the ladder showed without the host asking");
            var on = new LearnModel(catalog, findLadder: true);
            Equal(on.Ladder?.Levels.Count, 22);
            // A broken ladder file leaves no ladder and says why; the glossary is unchanged.
            File.WriteAllText(Path.Combine(learn, LearnLadder.LevelsFile), "{}");
            var broken = new LearnModel(catalog, findLadder: true);
            Check(broken.Ladder == null && broken.LadderProblem != null && broken.Levels.Count == off.Levels.Count, "a broken ladder file was not contained");
        }
        finally
        {
            if (Directory.Exists(folder)) Directory.Delete(folder, true);
        }
    }

    // F-4 (Fable, gate 6): the commands LabSolve.Execute sends to the solving demo, and its dispatch, which
    // tests/test_d03_e.py pins against LabSolve.cs. The acceptance run of 8 December 2026 (A4): a buffer's step passes
    // the Target and the other buffer (BufferSteps), as LabSolve's dispatch now does.
    private static readonly string[] D03ESolvingCommands =
        { "target.current.set", "buffer.assign", "target.frame.set", "orbit.switch", "target.next.set", "target.next.clear", "target.next.activate" };

    private static void D03ESolve(SolvingDemo demo, string command, string? argument)
    {
        _ = command switch
        {
            "target.current.set" => demo.SetTarget(argument),
            "buffer.assign" => demo.AssignBufferPassing(argument),
            "target.frame.set" => demo.SetFrame(argument),
            "orbit.switch" => demo.SwitchOrbit(argument),
            "target.next.set" => demo.SetNext(argument),
            "target.next.clear" => demo.ClearNext(),
            _ => demo.ActivateNext(),
        };
    }

    // F-4: on the real demo, no run of one to five presses of one key of the default key map, of one solving row run
    // without its argument, or of LabSolve's host key F11, reaches a fixture's named item: lv3's orbit as the working
    // orbit, lv5-wanted's position as the Target and lv5-buffer's as Buffer B in the start's working orbit; nor does a
    // run of one to five Down or Up presses in the cap prompt, then Enter, name lj1-cap's cap. Each fixture's answer is
    // what the strip (or the cap map) reads once its item is named.
    private static void D03EFixturesLieBeyondAFivePressWalk()
    {
        OrbitAtlas atlas = Atlas;
        var tasks = new Dictionary<string, (string Task, string Answer)>(StringComparer.Ordinal);
        using (JsonDocument fixtures = JsonDocument.Parse(File.ReadAllText(Path.Combine(D03ELearnFolder, "fixtures.json"))))
            foreach (JsonElement f in fixtures.RootElement.GetProperty("fixtures").EnumerateArray())
                if (f.GetProperty("state").ValueKind == JsonValueKind.String)
                    tasks[f.GetProperty("id").GetString()!] = (f.GetProperty("task").GetString()!, f.GetProperty("answer").GetProperty("value").ToString());
        Sequence(tasks.Keys.OrderBy(k => k, StringComparer.Ordinal), new[] { "lj1-cap", "lv1-locate", "lv3-residual", "lv3-unknown", "lv4-protect", "lv5-buffer", "lv5-wanted", "lv7-macro", "lv8-star" }, "the built fixtures changed: walk the new ones too");
        int Named(string id, string pattern) => int.Parse(Regex.Match(tasks[id].Task, pattern).Groups[1].Value, System.Globalization.CultureInfo.InvariantCulture);
        int Orbit(string id) => Named(id, @"\bO(\d\d)\b");
        int Position(string id) => Named(id, @"\bp(\d{4})\b");

        var runs = new List<(string Name, Action<SolvingDemo> Press)>();
        using (JsonDocument keys = JsonDocument.Parse(File.ReadAllText(FileAt("data/design/keymap.json"))))
            foreach (JsonElement b in keys.RootElement.GetProperty("bindings").EnumerateArray())
            {
                string command = b.GetProperty("command").GetString()!;
                if (!D03ESolvingCommands.Contains(command)) continue;
                string? argument = b.TryGetProperty("argument", out JsonElement a) && a.ValueKind == JsonValueKind.String ? a.GetString() : null;
                runs.Add((b.GetProperty("key").GetString()!, d => D03ESolve(d, command, argument)));
            }
        Check(runs.Count >= 7, $"the key map's solving keys were not found ({runs.Count})");
        foreach (string command in D03ESolvingCommands) runs.Add(("row " + command, d => D03ESolve(d, command, null)));
        runs.Add(("F11", d => d.NextState()));

        int working = new SolvingDemo(atlas).State.Orbit;
        foreach (var run in runs)
            for (int presses = 1; presses <= 5; presses++)
            {
                var demo = new SolvingDemo(atlas);
                for (int i = 0; i < presses; i++) run.Press(demo);
                SolvingState s = demo.State;
                string at = $"{run.Name} pressed {presses} time(s)";
                foreach (string id in new[] { "lv3-residual", "lv3-unknown" })
                    Check(s.Orbit != Orbit(id), $"{at} makes {id}'s orbit O{Orbit(id):00} the working orbit");
                Check(!(s.Orbit == working && s.Target == Position("lv5-wanted")), $"{at} names lv5-wanted's position as the Target");
                Check(!(s.Orbit == working && s.BufferB == Position("lv5-buffer")), $"{at} names lv5-buffer's position as Buffer B");
                Check(!(s.Orbit == working && s.Target == Position("lv8-star")), $"{at} names lv8-star's position as the Target");
            }

        // B15: lv7-macro's name reaches the Library only by a save that gives it: the save row without its argument,
        // run one to five times, saves nothing.
        string saveName = Regex.Match(tasks["lv7-macro"].Task, @"under the name (.+)\.$").Groups[1].Value;
        var library = new LibraryModel();
        for (int presses = 1; presses <= 5; presses++)
            Check(library.Save(null, LibraryModel.Sample[0].Word, "walk") == LibraryModel.NoName, $"macro.save without its argument, run {presses} time(s), saved a record");
        Check(saveName.Length > 0 && library.Records.Count == LibraryModel.Sample.Count && library.Records.All(r => r.Name != saveName), "the walk put lv7-macro's name in the Library");

        // C25: lv1-locate's piece is located only by the row that names it: the row without its argument names
        // nothing, in the start state and in every state a walk reaches. The answer is the place the row's line reads,
        // and it is not the piece's Home.
        string located = Regex.Match(tasks["lv1-locate"].Task, @"\bpc\d{4}\b").Value;
        foreach (var run in runs)
        {
            var demo = new SolvingDemo(atlas);
            for (int presses = 1; presses <= 5; presses++) { run.Press(demo); Check(ObjectRows.Read(demo.State, null) == null && ObjectRows.Reason(demo.State, null) == ObjectRows.Form, $"object.locate without its argument names an object after {run.Name}"); }
        }
        var start = new SolvingDemo(atlas).State;
        LocatedObject named = ObjectRows.Read(start, located)!;
        Equal(OrbitAtlas.Position(named.Place(start)), tasks["lv1-locate"].Answer, "lv1-locate's answer is not where the sample holds the piece");
        Check(named.IsPiece && named.Place(start) != named.Index && ObjectRows.Line(start, named).Contains(" is at " + tasks["lv1-locate"].Answer + ";", StringComparison.Ordinal), "the locate row's line does not read lv1-locate's answer");

        string Cell(SolvingDemo d, string slot, bool detail) { StripCell c = d.State.Cells().First(x => x.Slot == slot); return detail ? c.Detail : c.Value; }
        foreach (string id in new[] { "lv3-residual", "lv3-unknown" })
        {
            var d = new SolvingDemo(atlas);
            Check(d.SwitchOrbit($"O{Orbit(id):00}") == null, $"{id}'s orbit cannot be made the working orbit");
            Equal(Cell(d, "residual", false), tasks[id].Answer, $"{id}'s answer is not the strip's Residual");
        }
        var wanted = new SolvingDemo(atlas);
        Check(wanted.SetTarget($"p{Position("lv5-wanted"):0000}") == null, "lv5-wanted's position cannot be the Target");
        Equal(wanted.State.WantedPlace(), tasks["lv5-wanted"].Answer, "lv5-wanted's answer is not where the strip says the Wanted piece is");
        var buffer = new SolvingDemo(atlas);
        Check(buffer.AssignBuffer($"B:p{Position("lv5-buffer"):0000}") == null, "lv5-buffer's position cannot be Buffer B");
        Equal(Cell(buffer, "buffer_b", true), tasks["lv5-buffer"].Answer, "lv5-buffer's answer is not the piece the strip says Buffer B holds");

        CapMapModel map = Rim("wj-ia-300");
        int cap = Named("lj1-cap", @"\bcap C(\d+)\b") - 1;
        foreach (int by in new[] { 1, -1 })
            for (int presses = 1; presses <= 5; presses++)
            {
                var prompt = new CapPrompt(() => map, c => CapNaming.Refusal(c, true, null));
                for (int i = 0; i < presses; i++) prompt.Move(by);
                Check(prompt.Accept() != cap, $"{(by > 0 ? "Down" : "Up")} pressed {presses} time(s) and Enter names lj1-cap's cap");
            }
        Check(new CapPrompt(() => map, c => CapNaming.Refusal(c, true, null)).Accept() == null, "Enter on the open prompt names a cap");
        Equal(map.Nc(cap)?.ToString(System.Globalization.CultureInfo.InvariantCulture), tasks["lj1-cap"].Answer, "lj1-cap's answer is not the cap's N_c");
    }
}
