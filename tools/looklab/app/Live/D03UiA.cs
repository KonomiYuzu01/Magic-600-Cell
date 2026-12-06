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
        BarCheckChipAndParameters(host, frame, fault);
        SampleDockUndoActsOnTheSampleHistory(host, frame, fault);
        LongHistoryBuildsTheRowsInView(host, frame, fault);
        PaletteRunsTheHintAsWritten(host, frame, fault);
    }

    // Fix 5: in the palette, the hint's phrase "jumble.cap.name 91" without ">" shows typed mode's one row before Enter,
    // and Enter runs that row, the same as "> jumble.cap.name 91"; a search is unchanged.
    private static void PaletteRunsTheHintAsWritten(Node host, ChromeFrame frame, string fault)
    {
        string root = OS.GetCmdlineUserArgs()[0];
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "docs/progress/1.0/command-table.json")));
        registry.AddRows(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design/command-rows-d02.json")));
        var keymap = Keymap.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design/keymap.json")), registry);
        var model = new PaletteModel(registry, keymap, (command, argument) => null);
        var palette = new CommandPalette(model, () => frame.Tokens);
        var ran = new List<PaletteRow>();
        palette.Run += ran.Add;
        host.AddChild(palette);
        palette.Open(); palette.Type("> jumble.cap.name 91");
        PaletteRow[] typed = palette.Rows.ToArray();
        palette.Open(); palette.Type("jumble.cap.name 91");
        Require(palette.Rows.Count == 1 && typed.Length == 1 && palette.Rows[0] == typed[0] && palette.Rows[0].Argument == "91", fault,
            "the hint's phrase does not list typed mode's row before Enter");
        Require(palette.Accept() && ran.Count == 1 && ran[0] == typed[0] && !palette.IsOpen, fault, "Enter on the hint's phrase did not run its row");
        palette.Open(); palette.Type("cap 91");
        Require(palette.Rows.SequenceEqual(model.Rows("cap 91")), fault, "a filter with another first word is no longer a search");
        palette.Close(); palette.QueueFree();
    }

    // A6 (D03-P-41): a History past LongLists.From entries builds the entries in view, with spacers for the rest. Before
    // its first layout the dock has no height, and it still builds a full window (LongLists.Unlaid rows), not a handful;
    // the rollback cursor line shows with its entry when that entry is in the window.
    private static void LongHistoryBuildsTheRowsInView(Node host, ChromeFrame frame, string fault)
    {
        var moves = new MoveHistory();
        int total = LongLists.From * 2;
        for (int i = 0; i < total; i++) moves.Commit("hand", $"twist(cell {i % 120}, axis 0, +1)", "10:00", "commit twist", new[] { "t" });
        var dock = new HistoryPanel(moves, new LayoutHistory(), () => frame.Tokens);
        host.AddChild(dock); dock.Refresh();
        int Entries() => dock.List.GetChildren().Count(row => row.HasMeta("entry"));
        bool Cursor() => dock.List.FindChild("RollbackCursor", false, false) != null;
        int entries = Entries();
        Require(entries >= LongLists.Unlaid && entries < LongLists.Unlaid + 10 && dock.List.FindChild("HistoryBelow", false, false) != null, fault,
            $"a long history built {entries} entry rows before its first layout");
        // The cursor near the top is in the window; rolled back far, its entry is out of view and so is its line.
        moves.RollTo(total - 3);
        Require(Cursor(), fault, "the rollback cursor line is missing with its entry in view");
        moves.RollTo(total / 2);
        Require(!Cursor() && Entries() >= LongLists.Unlaid, fault, "the rollback cursor line shows without its entry, or the window shrank");
        dock.QueueFree();
    }

    // A2 (D03-P-28): the sample dock's Undo and Redo, through the sample mount's run (SampleMount.SampleDockRun), move the
    // sample cursor and raise nothing to the host; a row the host does not keep still goes to the host. A standalone
    // sample session with a recording host stands in for the product shell's.
    private static void SampleDockUndoActsOnTheSampleHistory(Node host, ChromeFrame frame, string fault)
    {
        var hosted = new List<string>();
        LabDemo? demo = null;
        demo = new LabDemo(frame, frame.Keys!, SampleMount.SampleDockRun(() => demo!, (command, argument) => hosted.Add(command)));
        host.AddChild(demo.History); demo.History.Refresh();
        int cursor = demo.Moves.Cursor;
        Button Tool(string tip) => Buttons(demo.History).Single(b => b.TooltipText == tip);
        Tool("Undo the last entry (Ctrl+Z)").EmitSignal(BaseButton.SignalName.Pressed);
        Require(demo.Moves.Cursor == cursor - 1 && hosted.Count == 0, fault, "the sample dock's Undo did not move the sample cursor alone: " + string.Join(", ", hosted));
        Tool("Redo (Ctrl+Y)").EmitSignal(BaseButton.SignalName.Pressed);
        Require(demo.Moves.Cursor == cursor && hosted.Count == 0, fault, "the sample dock's Redo reached the host or left the cursor");
        Tool("Step back one move inside the last entry").EmitSignal(BaseButton.SignalName.Pressed);
        Require(hosted.SequenceEqual(new[] { "session.undo.partial" }), fault, "a row the dock does not own did not go to the host");
        demo.History.QueueFree(); demo.Bar.Free(); demo.PreviewView.Free();
    }

    // One ready sample preview on a standalone PreviewModel that no session reads; it passes no chain (track B's C1 lists this
    // file's one preview call).
    private static void ShowSample(PreviewModel model) =>
        model.Show(Origin.Solver, "preview my.corner_swap(cell 40)", "sample", new[] { "a", "b" }, PreviewStatus.Ready, null, new[] { new OrbitEffect("ring 1", 2, 20) }, "", 0);

    // A5 (D03-S-08, D03-P-21): the frame-mode bar shows the check-mode chip, unchecked with no result and off with its
    // reason after its words when the policy row is unavailable; a sample preview's numbers show as inline parameters.
    private static void BarCheckChipAndParameters(Node host, ChromeFrame frame, string fault)
    {
        const string why = "not in this build yet";
        var model = new PreviewModel();
        var bar = new CommitBar(model, () => frame.Tokens) { ShowCheck = true, Unavailable = (command, argument) => command == "protection.policy.set" ? why : null };
        host.AddChild(bar);
        ShowSample(model);
        bar.Refresh();
        Require(bar.CheckChip is { } chip && chip.Text == CheckChipWords.Text(CheckChipWords.None) && chip.Disabled
            && chip.TooltipText == CheckChipWords.Tip(CheckChipWords.None) + "\n" + RowGate.Prefix + why, fault, "the bar's check chip does not read unchecked with its reason");
        Require(bar.Parameters.Count >= 1 && bar.ParameterRow.GetChildren().OfType<SpinBox>().Any(), fault, "a sample preview's numbers show no inline parameter");
        bar.ShowCheck = false; bar.Refresh();
        Require(bar.CheckChip == null, fault, "a bar that shows no chip drew one");
        bar.QueueFree();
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
        ShowSample(model);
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
