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
