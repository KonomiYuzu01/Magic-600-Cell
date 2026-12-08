using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D03, track E (learning and the run): its headless UI checks, which the d03-ui mode calls once on the mounted frame
// (Entry.cs, D03UiChecks; build step A0). A failed check throws with the fault's name, as LiveChecks does.
// Look Lab's frame does not mount the Learn pane (the shell's ShellChrome does), so E2's check builds the pane on the
// repository's glossary and ladder beside the frame, drives its controls and reads its words as a dump reads them.
internal static class D03UiE
{
    public static void Run(Node host, ChromeFrame frame, string fault)
    {
        // The checkout root, which the harness passes first (Entry.cs).
        string root = OS.GetCmdlineUserArgs()[0];
        CheckLadder(host, frame, root, fault);
        CheckStarCycle(frame, root, fault);
        CheckGlance(frame, root, fault);
        CheckTaskLine(frame, fault);
    }

    // E10 (ADR-D03.63): the glance kit's states on sample data, through the lab's rows, which the shell's sample mode
    // runs too. After each state's rows the screen says what the kit states for it, read as the kit's reader reads a
    // frame's dump (renderer/shell/glance.py, truth): the orbits locked as a whole from the rail's lines, where the
    // Wanted piece is and the Target frame from the strip's cells. The working orbit and the route are the model's.
    // Each state starts from the lab's own state, which the lab gets back.
    // The outside review's T-11 (8 December 2026): a learning task has a line of its own. It wraps and is never cut,
    // Close takes it away, and it is left out of the layout that shows the task itself.
    private static void CheckTaskLine(ChromeFrame frame, string fault)
    {
        const string words = "Make O33 the working orbit and read the strip's Residual: how many of its positions are not at Home.";
        Label? Line() => frame.FindChild(ChromeFrame.TaskTextName, true, false) as Label;
        try
        {
            Require(frame.Task == null && Line() == null, fault, "a task's line shows before a task is given");
            frame.ShowTask("  " + words + " "); frame.Flush();
            Require(frame.Task == words && Line() is { } line && line.Text == words && line.AutowrapMode == TextServer.AutowrapMode.WordSmart && !line.ClipText
                && line.TextOverrunBehavior == TextServer.OverrunBehavior.NoTrimming && ChromeWidgets.Shortened(line) == null, fault, "the task's line cuts its words");
            Require(ScreenText.Of(frame).Any(read => read.Text == words), fault, "the task is not in the screen's text");
            Require(frame.FindChild(ChromeFrame.TaskCloseName, true, false) is Button { Text: "Close" } close && close.TooltipText == ChromeFrame.TaskCloseTip, fault, "the task's line has no Close");
            (frame.FindChild(ChromeFrame.TaskCloseName, true, false) as Button)!.EmitSignal(BaseButton.SignalName.Pressed); frame.Flush();
            Require(frame.Task == null && Line() == null, fault, "Close does not take the task's line away");
            frame.ShowTask(words, frame.Workspace); frame.Flush();
            Require(frame.Task == words && Line() == null, fault, "the line shows in the layout that shows the task itself");
            frame.ShowTask(words, "another layout"); frame.Flush();
            Require(Line() != null, fault, "the line does not show outside the layout that is named");
            frame.ShowTask(" "); frame.Flush();
            Require(frame.Task == null && Line() == null, fault, "an empty task keeps its line");
        }
        finally { frame.ShowTask(null); frame.Flush(); }
    }

    private static void CheckGlance(ChromeFrame frame, string root, string fault)
    {
        using var file = System.Text.Json.JsonDocument.Parse(File.ReadAllText(Path.Combine(root, "tools/looklab/data/learn/glance.json")));
        LabKit kit = LabFrame.KitOf(frame); LabSolve solve = LabFrame.SolveOf(frame);
        string layout = frame.Workspace, stored = frame.Model.Store();
        SolvingState first = solve.Demo.State;
        int orbit = first.Orbit; int? target = first.Target;
        var whole = Enumerable.Range(0, OrbitAtlas.Count).Where(o => first.Residuals[o].Protection.HasFlag(ProtectionKinds.Orbit)).ToHashSet();
        static System.Text.RegularExpressions.Match Match(string text, string pattern) => System.Text.RegularExpressions.Regex.Match(text, pattern);
        string Said()
        {
            frame.Flush();
            List<string> words = ScreenText.Of(frame).SelectMany(line => line.Text.Split('\n')).ToList();
            string locked = string.Join(",", words.Select(w => Match(w, @"^(O\d\d) lock: whole orbit$")).Where(m => m.Success).Select(m => m.Groups[1].Value).Distinct().OrderBy(o => o, StringComparer.Ordinal));
            int at = words.FindIndex(w => w == "Wanted" || w.StartsWith("Wanted \u00b7 ", StringComparison.Ordinal));
            string wanted = "?";
            if (at >= 0)
            {
                List<string> after = words.Skip(at + 1).Take(3).ToList();
                var place = after.Select(w => Match(w, @"^(?:at (p\d{4})|in (Target|A|B))$")).FirstOrDefault(m => m.Success);
                wanted = place != null ? (place.Groups[1].Success ? place.Groups[1].Value : place.Groups[2].Value) : after.FirstOrDefault() == "unset" ? "unset" : "?";
            }
            int cell = words.FindIndex(w => w == "Target frame" || w.StartsWith("Target frame \u00b7 ", StringComparison.Ordinal));
            string kind = cell >= 0 && cell + 1 < words.Count ? words[cell + 1] : "?";
            return string.Join(" | ", OrbitAtlas.Name(solve.Demo.State.Orbit), locked, wanted, kind, solve.Draft.Route.ToString());
        }
        // A row as the shell's sample mode runs it: the lock rows go to the solving sample (RowsA), the rest to the kit.
        void Row(string command, string? argument)
        {
            if (BlockKeys.Handles(command)) solve.BlockKey(command, argument, command); else kit.Run(command, argument);
        }
        // The Target another orbit had when a state arrived in it; that orbit gets it back before the lab leaves it.
        int? arrived = null;
        void Restore()
        {
            kit.Run("target.frame.set", "home");
            if (solve.Demo.State.Orbit != orbit) solve.Demo.State.Target = arrived;
            // The acceptance run of 8 December 2026 (A11): a switch to the working orbit is refused, so it runs only to leave another.
            if (solve.Demo.State.Orbit != orbit) kit.Run("orbit.switch", OrbitAtlas.Name(orbit));
            kit.Run("target.frame.set", "home");
            if (target is int t) solve.Demo.SetTarget(OrbitAtlas.Position(t));
            kit.Run("input.destination.set", "draft");
            foreach (int o in Enumerable.Range(0, OrbitAtlas.Count))
            {
                bool now = solve.Demo.State.Residuals[o].Protection.HasFlag(ProtectionKinds.Orbit);
                if (now != whole.Contains(o)) Row(now ? BlockKeys.OrbitUnlockRow : BlockKeys.OrbitSetRow, OrbitAtlas.Name(o));
            }
        }
        // D17 (ADR-D03.27, .31): the other arm of each comparison, on a state. The rail's tick arm stands a tick before
        // every fifth cell, says what the state says and changes nothing a layout stores; turned off, the rail draws
        // none. The strip's row arm is the views stacked with the strip between them, by the sample program's layout
        // row; the screen says the same, and the layout's undo puts the views side by side again.
        int[] every = { 5, 10, 15, 20, 25, 30 }; int ticked = 0, rows = 0;
        int[] Ticks()
        {
            var cells = ScreenWords.Rail(solve.Rail.Cells(), solve.Rail.Undefined, solve.Rail.Instruments, solve.Rail.Ticks);
            return Enumerable.Range(0, cells.Count).Where(i => cells[i].ContainsKey("tick")).ToArray();
        }
        void OtherArms(string id, string stated)
        {
            string kept = frame.Model.Store();
            Require(!solve.Rail.Ticks && Ticks().Length == 0, fault, id + ": the rail has ticks before the arm is asked for");
            solve.Rail.Ticks = true;
            try
            {
                Require(Ticks().SequenceEqual(every), fault, id + ": the tick arm's ticks stand before the cells at " + string.Join(",", Ticks()));
                Require(Said() == stated, fault, $"{id}: under the tick arm the screen says {Said()}; the kit states {stated}");
                Require(frame.Model.Store() == kept, fault, id + ": the tick arm changed what a layout stores");
                ticked++;
            }
            finally { solve.Rail.Ticks = false; }
            Require(Ticks().Length == 0, fault, id + ": the rail keeps its ticks after the arm is turned off");
            Require(frame.Model.PairArrangement == "side" && frame.FindChild("PairSeam", true, false) is HBoxContainer && solve.Strip.GetChild(0) is VBoxContainer,
                fault, id + ": the strip is not a column between views side by side before the row arm");
            LabScripts scripts = LabFrame.ScriptsOf(frame);
            scripts.Start("script.layout.stacked");
            try
            {
                scripts.Drain(); frame.Flush();
                Require(frame.Model.PairArrangement == "stacked" && frame.FindChild("PairSeam", true, false) is VBoxContainer && solve.Strip.GetChild(0) is HBoxContainer,
                    fault, $"{id}: the row arm is not the strip as a row between stacked views ({frame.Message})");
                Require(Said() == stated, fault, $"{id}: under the row arm the screen says {Said()}; the kit states {stated}");
                rows++;
            }
            finally { kit.Run("layout.undo", null); frame.Flush(); }
            Require(frame.Model.PairArrangement == "side" && frame.Model.Store() == kept, fault, $"{id}: the layout's undo does not put the views side by side as they were ({frame.Message})");
        }
        try
        {
            frame.SelectWorkspace("solve"); frame.Flush();
            string start = Said(); int states = 0;
            foreach (System.Text.Json.JsonElement state in file.RootElement.GetProperty("states").EnumerateArray())
            {
                string id = state.GetProperty("id").GetString()!;
                Require(Said() == start, fault, id + " does not start from the lab's own state: " + Said());
                foreach (System.Text.Json.JsonElement row in state.GetProperty("rows").EnumerateArray())
                {
                    Row(row[0].GetString()!, row[1].ValueKind == System.Text.Json.JsonValueKind.Null ? null : row[1].GetString());
                    if (row[0].GetString() == "orbit.switch") arrived = solve.Demo.State.Target;
                }
                System.Text.Json.JsonElement truth = state.GetProperty("truth");
                string stated = string.Join(" | ", truth.GetProperty("working").GetString(), string.Join(",", truth.GetProperty("locked").EnumerateArray().Select(o => o.GetString())),
                    truth.GetProperty("wanted").GetString(), truth.GetProperty("frame").GetString(), truth.GetProperty("route").GetString());
                Require(Said() == stated, fault, $"{id}: the screen says {Said()}; the kit states {stated} ({frame.Message})");
                OtherArms(id, stated);
                Restore(); states++;
            }
            int frames = states * file.RootElement.GetProperty("families").GetArrayLength() * file.RootElement.GetProperty("conditions").GetArrayLength();
            GD.Print($"LOOKLAB_D03_GLANCE states={states} frames={frames}");
            GD.Print($"LOOKLAB_D03_GLANCE_ARMS ticks={ticked} rows={rows} every={RailTicks.Every}");
        }
        finally
        {
            Restore();
            frame.SelectWorkspace(layout); frame.Model.Apply(stored); frame.Flush();
        }
    }

    // E12 (ADR-D03.62; T3-Q10): one whole star cycle on sample data, through the lab's rows, which the shell's sample
    // mode runs too. The solver names the Target and reads the strip, runs the setup search for it, adds the star's
    // word to Core (the Template bound to the strip's roles), fills Prepare and Cleanup from a row, reads the check
    // and commits with the table's row. Each part is read from the screen's words, as the fixture's rule reads a
    // unit's dumps (renderer/shell/d03_e.py, cycle_missing). The lab's session gets its history, its Target and its
    // layout back.
    private static void CheckStarCycle(ChromeFrame frame, string root, string fault)
    {
        LearnLadder ladder = LearnLadder.Load(Path.Combine(root, "tools/looklab/data/learn"));
        Require(ladder.Fixtures.TryGetValue("lv8-star", out LearnFixture? fixture) && fixture.Built && fixture.Task != null, fault, "the star cycle has no built fixture");
        string position = System.Text.RegularExpressions.Regex.Match(fixture!.Task!, @"\bp\d{4}\b").Value;
        LabKit kit = LabFrame.KitOf(frame); LabSolve solve = LabFrame.SolveOf(frame); LabDemo demo = LabFrame.DemoOf(frame);
        string layout = frame.Workspace, stored = frame.Model.Store();
        SolvingState state = solve.Demo.State;
        int? target = state.Target; int entries = demo.Moves.Entries.Count;
        Require(solve.Demo.Index == 0 && solve.Draft.Count == 0 && demo.Preview.Pending == null, fault, "the lab is not at the mid-solve state with an empty draft and no preview");
        List<string> Screen() { frame.Flush(); return ScreenText.Of(frame).Select(line => line.Text).ToList(); }
        // The lab's clock, held here: a commit waits for the preview's settle interval (ADR-D01.11).
        Func<double> clock = demo.Clock; double now = 1000;
        // A strip cell reads its word and then its value, as the driver's rule reads them.
        static bool Reads(List<string> words, string slot, string value) =>
            Enumerable.Range(0, Math.Max(0, words.Count - 1)).Any(i => (words[i] == slot || words[i].StartsWith(slot + " \u00b7 ", StringComparison.Ordinal)) && words[i + 1] == value);
        bool Matches(string text, string pattern) => System.Text.RegularExpressions.Regex.IsMatch(text, pattern);
        try
        {
            demo.Clock = () => now;
            frame.SelectWorkspace("solve"); frame.Flush();
            // Name and read: the strip's Target cell reads the position, and the strip says where its Wanted piece is.
            kit.Run("target.current.set", position);
            List<string> named = Screen();
            Require(Reads(named, "Target", position), fault, "the strip's Target cell does not read " + position + ": " + string.Join(" | ", named.Take(60)));
            Require(named.Contains(state.WantedPlace()) && Matches(state.WantedPlace(), @"^at p\d{4}$"), fault, "the strip does not read where the Wanted piece is");
            // Set up: the search answers for the named Target.
            kit.Run(SetupSearch.Search, null);
            Require(Screen().Contains("for " + position + ", the Target") && solve.Setup.Current is { Rows.Count: > 0 }, fault, "the setup slot does not show rows for the named Target: " + frame.Message);
            // The outside review's U-6: each row's line is whole in the slot. It wraps and is not cut, with its buttons under it.
            var rowLines = solve.Strip.FindChildren(SetupSlotView.RowLineName, "Label", true, false).OfType<Label>().ToList();
            Require(rowLines.Count == solve.Setup.Current!.Rows.Count && rowLines.All(line => !line.ClipText && line.AutowrapMode == TextServer.AutowrapMode.WordSmart
                && line.Text.Contains("  len ") && line.GetParent().GetChildCount() == 2 && line.GetParent().GetChild(1).GetChildCount() == 2), fault,
                $"a setup row's line is cut or its buttons are beside it: {rowLines.Count} lines for {solve.Setup.Current.Rows.Count} rows");
            // Add: the star's word joins Core, and the screen says which Target it is bound to.
            kit.Run("macro.add", "Three-cycle on roles");
            string added = frame.Message ?? "";
            Require(Matches(added, "^Core: Three-cycle on roles\\(Target " + position + ", A p\\d{4}, B p\\d{4}\\) added \\(4 twists in the draft\\)$") && Screen().Contains(added), fault,
                "the screen does not say the star's word joined Core for the named Target: " + added);
            // The draft line reads the word that joined: the star's four twists alone in Core. The driver's rule reads
            // these cells (d03_e.py, STAR_WORD and draft_cells), so the lab's screen is held to the same words.
            const string Mark = "^(\u25b8 )?";
            string? Cell(List<string> words, string phase) => words.FirstOrDefault(line => Matches(line, Mark + phase + "  .+$")) is { } cell ? cell.Substring(cell.IndexOf("  ", StringComparison.Ordinal) + 2) : null;
            int Count(string? cell) => cell is null or "empty" ? 0 : cell.Split("; ").Length;
            string? core = Cell(Screen(), "Core");
            Require(core != null && Matches(core, @"^twist\(cell (\d+), axis 1, \+1\); twist\(cell \d+, axis 2, -1\); twist\(cell \1, axis 1, -1\); twist\(cell \d+, axis 2, \+1\)$")
                && Cell(Screen(), "Prepare") == "empty" && Cell(Screen(), "Cleanup") == "empty", fault,
                "the draft line's Core cell does not read the star's four twists alone: " + core);
            // Fill and check: the row around Core; the draft line's chip reads the check in force, passed; the draft is
            // staged as the preview, ready.
            kit.Run(SetupSearch.Use, "1");
            int twists = solve.Draft.Count;
            string filled = "Setup row 1: Prepare and Cleanup set around Core (" + twists + " twists in the draft)";
            List<string> staged = Screen();
            Require(frame.Message == filled && staged.Contains(filled) && twists > 4, fault, "the row did not fill Prepare and Cleanup around Core: " + frame.Message);
            Require(Cell(staged, "Core") == core && Count(Cell(staged, "Prepare")) > 0 && Count(Cell(staged, "Prepare")) == Count(Cell(staged, "Cleanup"))
                && Count(Cell(staged, "Prepare")) + 4 + Count(Cell(staged, "Cleanup")) == twists, fault,
                "the draft line does not read the row around the star's word: " + Cell(staged, "Prepare") + " | " + Cell(staged, "Core") + " | " + Cell(staged, "Cleanup"));
            Require(staged.Contains("Net \u00b7 passed") && demo.Preview.Pending is { Source: "draft", Status: PreviewStatus.Ready } pending && pending.Moves.Count == twists, fault,
                "the screen does not read the check as passed on the staged draft");
            // Commit: not while the preview has just changed; after the settle interval it is one History entry, named
            // as the driver's rule reads it, and the draft is empty again.
            kit.Run("operation.execute", null);
            Require(frame.Message == "Not committed: " + PreviewModel.JustChanged && demo.Moves.Entries.Count == entries, fault, "a preview that has just changed was committed: " + frame.Message);
            now += 2 * PreviewModel.Settle;
            kit.Run("operation.execute", null);
            string committed = frame.Message ?? "";
            Require(Matches(committed, "^Committed \\S+: operation \\(" + twists + " twists\\) \\(" + twists + " moves\\)$") && Screen().Contains(committed), fault,
                "the screen does not say the operation was committed: " + committed);
            Require(demo.Moves.Entries.Count == entries + 1 && demo.Preview.Pending == null && solve.Draft.Count == 0, fault, "the commit is not one History entry that empties the draft");
            GD.Print("LOOKLAB_D03_STAR_CYCLE parts=6 twists=" + twists);
        }
        finally
        {
            demo.Clock = clock;
            if (demo.Preview.Pending != null) demo.Preview.Discard();
            solve.Draft.Clear();
            if (demo.Moves.Entries.Count > entries) kit.Run("session.undo", null);
            if (target is int t) solve.Demo.SetTarget(OrbitAtlas.Position(t));
            frame.SelectWorkspace(layout); frame.Model.Apply(stored); frame.Flush();
        }
    }

    // E2 (rows D03-L-03, D03-L-06; PV-1): the ladder is a third column of the Learn pane; a card opens as visible words;
    // the controls ask the host for the two rows with the level id; a mark changes only after a check.
    // E7 (ADR-D03.45): the column holds a sequence diagram, one node per level in the file's order, each with its card,
    // Try and its two marks in fixed places; a node's two controls take the keyboard focus.
    private static void CheckLadder(Node host, ChromeFrame frame, string root, string fault)
    {
        var commands = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(root, "docs/progress/1.0/command-table.json")));
        var catalog = HelpCatalog.Load(Path.Combine(root, "docs/progress/1.0/glossary/terms.json"),
            Path.Combine(root, "tools/looklab/data/design/help-figures.json"), commands);
        LearnLadder ladder = LearnLadder.Load(Path.Combine(root, "tools/looklab/data/learn"));
        // Without a ladder (the shell with D02 off) the pane has no ladder column.
        var plain = new LearnPane(new LearnModel(catalog), () => frame.Tokens);
        host.AddChild(plain);
        bool bare = plain.FindChild("LearnLadder", true, false) == null && plain.Ladder == null;
        host.RemoveChild(plain); plain.QueueFree();
        Require(bare, fault, "the Learn pane shows a ladder column with no ladder");
        // A pane outside the shown layout is out of the scene tree; the frame still answers it by its id, which is
        // how the shell's Learn rows find the Learn pane from any layout.
        var apart = new LearnPane(new LearnModel(catalog, ladder), () => frame.Tokens);
        const string apartId = "d03.e.apart";
        frame.AddPane(apartId, "Apart", apart);
        try
        {
            frame.Flush();
            Require(!apart.IsInsideTree() && ReferenceEquals(frame.PaneContent(apartId), apart), fault, "the frame does not answer a pane outside the shown layout");
            Require(frame.PaneContent("d03.e.none") == null, fault, "the frame answers a pane it does not have");
            Require(apart.OpenCard(ladder.Levels[0].Id) && apart.Ladder?.Selected?.Id == ladder.Levels[0].Id, fault, "a card does not open in a pane outside the shown layout");
        }
        finally
        {
            frame.RemovePane(apartId); apart.QueueFree(); frame.Flush();
        }
        Require(frame.PaneContent(apartId) == null, fault, "a removed pane is still answered");
        ladder = LearnLadder.Load(Path.Combine(root, "tools/looklab/data/learn"));
        var pane = new LearnPane(new LearnModel(catalog, ladder), () => frame.Tokens);
        host.AddChild(pane);
        try
        {
            Require(pane.FindChild("LearnLadder", true, false) is ScrollContainer, fault, "the ladder column is missing");
            Require(pane.FindChild("LearnDiagram", true, false) is Container, fault, "the ladder is not a diagram");
            var boxes = ladder.Levels.Select(level => pane.FindChild("LearnNode" + level.Id, true, false) as PanelContainer).ToArray();
            Require(boxes.All(box => box != null), fault, "a level has no node");
            Require(boxes.Select(box => box!.GetIndex()).SequenceEqual(Enumerable.Range(0, boxes.Length)),
                fault, "the nodes are not the diagram's children in the file's order");
            Require(ladder.Levels.All(level => ladder.Diagram.Node(level.Id) != null), fault, "a level has no place in the diagram");
            foreach (LearnLevel level in ladder.Levels)
            {
                HBoxContainer row = Row(pane, level.Id);
                Button[] buttons = row.GetChildren().OfType<Button>().ToArray();
                Require(buttons.Length == 2 && buttons[1].Text == LearnPane.TryLabel, fault, row.Name + " has no Try");
                Require(buttons.All(button => button.FocusMode == Control.FocusModeEnum.All), fault, row.Name + " does not take the keyboard focus");
                Require(Marks(pane, level.Id) == (ladder.Marks.Open, ladder.Marks.NotMeasured), fault, row.Name + " starts with a mark");
            }
            // The node of LJ6 names the step of the language path it comes after, which has no node here.
            Require(Words(pane).Any(word => word.Contains("S1", StringComparison.Ordinal)), fault, "LJ6's node does not name S1");
            // The keyboard reaches a node: Open card gives it the focus while the pane shows.
            if (pane.IsVisibleInTree())
                Require(pane.FocusNode("LV7") && Buttons(pane, "LV7")[0].HasFocus(), fault, "LV7's node did not take the keyboard focus");
            Require(!pane.FocusNode("LV99"), fault, "a level that is not there took the focus");
            LearnLevel rail = ladder.Levels.First(level => level.Id == "LV3");
            Button card = Buttons(pane, "LV3")[0], tryIt = Buttons(pane, "LV3")[1];
            Require(!Words(pane).Contains(rail.Card), fault, "a card is open before one is asked for");
            // With no host listening, Open card opens here and Try does nothing.
            card.EmitSignal(BaseButton.SignalName.Pressed);
            Require(ladder.Selected == rail && Words(pane).Contains(rail.Card) && Words(pane).Contains(string.Join(" · ", rail.Keys)),
                fault, "Open card did not show the card and its disclosed rows");
            tryIt.EmitSignal(BaseButton.SignalName.Pressed);
            Require(ladder.OpenFixture == null, fault, "Try ran without the host");
            // With the host listening, both controls only ask for their row.
            var asked = new List<(string, string?)>();
            pane.Command += (row, argument) => asked.Add((row, argument));
            Buttons(pane, "LV5")[0].EmitSignal(BaseButton.SignalName.Pressed);
            Buttons(pane, "LV5")[1].EmitSignal(BaseButton.SignalName.Pressed);
            Require(asked.SequenceEqual(new (string, string?)[] { (LearnPane.CardRow, "LV5"), (LearnPane.TryRow, "LV5") }),
                fault, "the controls did not ask for learn.card.open and learn.level.try with the level");
            Require(ladder.Selected == rail, fault, "a control acted past the host");
            // E8: a level's reward reads on its card, on a named surface; with rewards off the surface keeps its place
            // and hides its words. A card with no reward shows no surface.
            Control reward = pane.FindChild("LearnReward", true, false) as Control ?? throw new Exception("d03-ui E: no reward surface");
            Require(!reward.Visible, fault, "a card with no reward shows the reward surface");
            pane.OpenCard("LV8");
            Label rewardWords = reward.GetChildren().OfType<Label>().Single();
            Require(reward.Visible && rewardWords.Text == ladder.RewardLine("LV8") && reward.GetMeta("slot").AsString() == "reward.unlock.first_insertion",
                fault, "LV8's card does not show its reward on the surface named for its slot");
            pane.Rewards = false;
            Require(reward.Visible && rewardWords.Modulate.A == 0, fault, "with rewards off the surface lost its place or kept its words");
            pane.Rewards = true;
            Require(rewardWords.Modulate.A == 1, fault, "with rewards on again the words stayed hidden");
            pane.OpenCard("LV3");
            // Opening cards and Try change no mark.
            Require(ladder.Levels.All(level => Marks(pane, level.Id) == (ladder.Marks.Open, ladder.Marks.NotMeasured)), fault, "a card or Try changed a mark");
        }
        finally
        {
            host.RemoveChild(pane);
            pane.QueueFree();
        }
    }

    private static HBoxContainer Row(Control pane, string level) =>
        pane.FindChild("LearnLevel" + level, true, false) as HBoxContainer ?? throw new Exception("d03-ui E: no row for " + level);

    private static Button[] Buttons(Control pane, string level) => Row(pane, level).GetChildren().OfType<Button>().ToArray();

    // A node's two marks, each in its own place: open or passed, then transferred or "not measured".
    private static (string Passed, string Transferred) Marks(Control pane, string level)
    {
        Label[] marks = (pane.FindChild("LearnMarks" + level, true, false) as HBoxContainer ?? throw new Exception("d03-ui E: no marks for " + level))
            .GetChildren().OfType<Label>().ToArray();
        if (marks.Length != 2) throw new Exception("d03-ui E: " + level + " has " + marks.Length + " mark places");
        return (marks[0].Text, marks[1].Text);
    }

    private static List<string> Words(Control pane) => ScreenText.Of(pane).Select(line => line.Text).ToList();

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : "d03-ui E") + ": " + message);
    }
}
