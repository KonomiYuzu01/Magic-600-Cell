using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D03, track A (registry and reach): its headless UI checks, which the d03-ui mode calls once on the mounted frame
// (Entry.cs, D03UiChecks; build step A0). A failed check throws with the fault's name, as LiveChecks does.
internal static class D03UiA
{
    public static void Run(Node host, ChromeFrame frame, string fault)
    {
        DockAndBarReadRows(host, frame, fault);
    }

    // A1 (D03-P-27, D03-P-29, D03-P-24): the History dock and the commit bar read each row's state before the press. An
    // unavailable row is off with its reason and a press of it raises nothing; an available row is raised once, and the
    // bar's Commit raises operation.execute (PV-7). The panels are standalone here, on their own histories, so the
    // sample session the other tracks check is untouched.
    private static void DockAndBarReadRows(Node host, ChromeFrame frame, string fault)
    {
        const string why = "not in this build yet";
        var moves = new MoveHistory();
        moves.Commit("hand", "twist(cell 5, axis 0, +1)", "10:02", "commit twist(cell 5, axis 0, +1)", new[] { "twist(cell 5, axis 0, +1)" });
        var dock = new HistoryPanel(moves, new LayoutHistory(), () => frame.Tokens)
        {
            Unavailable = (command, argument) => command is "session.undo" or "history.entry.toggle" ? why : null,
        };
        var raised = new List<string>();
        dock.Command += (command, argument) => raised.Add(command);
        host.AddChild(dock); dock.Refresh();
        Button[] off = Buttons(dock).Where(b => b.Disabled && b.TooltipText == RowGate.Prefix + why).ToArray();
        Require(off.Length == 2, fault, $"the dock shows {off.Length} unavailable rows, not the undo and the fold");
        foreach (Button button in off) button.EmitSignal(BaseButton.SignalName.Pressed);
        Require(raised.Count == 0, fault, "a press of an unavailable row raised it: " + string.Join(", ", raised));
        Button redo = Buttons(dock).Single(b => b.TooltipText == "Redo (Ctrl+Y)");
        Require(!redo.Disabled, fault, "an available row is off");
        redo.EmitSignal(BaseButton.SignalName.Pressed);
        Require(raised.SequenceEqual(new[] { "session.redo" }), fault, "an available row was not raised once");
        dock.QueueFree();

        var model = new PreviewModel();
        var bar = new CommitBar(model, () => frame.Tokens) { Unavailable = (command, argument) => command == "macro.save" ? why : null };
        var asked = new List<string>();
        bar.Command += (command, argument) => asked.Add(command);
        host.AddChild(bar);
        model.Show(Origin.Solver, "preview my.corner_swap(cell 40)", "sample", new[] { "a", "b" }, PreviewStatus.Ready, null, new[] { new OrbitEffect("ring 1", 2, 20) }, "", 0);
        bar.Refresh();
        Button promote = Buttons(bar).Single(b => b.TooltipText.StartsWith(RowGate.Prefix, StringComparison.Ordinal));
        Require(promote.Disabled && promote.TooltipText == RowGate.Prefix + why, fault, "Promote does not read unavailable before the press");
        promote.EmitSignal(BaseButton.SignalName.Pressed);
        Require(asked.Count == 0, fault, "Promote raised macro.save while it is unavailable");
        Require(!bar.Commit.Disabled, fault, "the bar's Commit is off for a ready preview");
        bar.Commit.EmitSignal(BaseButton.SignalName.Pressed);
        Require(asked.SequenceEqual(new[] { "operation.execute" }), fault, "the bar's Commit did not raise operation.execute: " + string.Join(", ", asked));
        bar.QueueFree();
    }

    private static IEnumerable<Button> Buttons(Node node)
    {
        foreach (Node child in node.GetChildren())
        {
            if (child is Button button) yield return button;
            foreach (Button inner in Buttons(child)) yield return inner;
        }
    }

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : "d03-a") + ": " + message);
    }
}
