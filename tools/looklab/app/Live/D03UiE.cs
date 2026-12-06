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

    // E2 (rows D03-L-03, D03-L-06; PV-1): the ladder is a third column of the Learn pane, one row per level in the file's
    // order with its card, Try and its marks; a card opens as visible words; the controls ask the host for the two rows
    // with the level id; a mark changes only after a check.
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
        var pane = new LearnPane(new LearnModel(catalog, ladder), () => frame.Tokens);
        host.AddChild(pane);
        try
        {
            Require(pane.FindChild("LearnLadder", true, false) is ScrollContainer, fault, "the ladder column is missing");
            var rows = ladder.Levels.Select(level => pane.FindChild("LearnLevel" + level.Id, true, false) as HBoxContainer).ToArray();
            Require(rows.All(row => row != null), fault, "a level has no row");
            Require(rows.Select(row => row!.GetIndex()).Zip(rows.Skip(1).Select(row => row!.GetIndex())).All(pair => pair.First < pair.Second),
                fault, "the rows are not in the file's order");
            foreach (HBoxContainer row in rows.OfType<HBoxContainer>())
            {
                Button[] buttons = row.GetChildren().OfType<Button>().ToArray();
                Require(buttons.Length == 2 && buttons[1].Text == LearnPane.TryLabel, fault, row.Name + " has no Try");
                Require(row.GetChildren().OfType<Label>().Single().Text == ladder.Marks.Open, fault, row.Name + " starts with a mark");
            }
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
            // Opening cards and Try change no mark.
            Require(ladder.Levels.All(level => Marks(pane, level.Id) == ladder.Marks.Open), fault, "a card or Try changed a mark");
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

    private static string Marks(Control pane, string level) => Row(pane, level).GetChildren().OfType<Label>().Single().Text;

    private static List<string> Words(Control pane) => ScreenText.Of(pane).Select(line => line.Text).ToList();

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : "d03-ui E") + ": " + message);
    }
}
