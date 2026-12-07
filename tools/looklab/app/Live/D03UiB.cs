using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D03, track B (the preview and session model): its headless UI checks, which the d03-ui mode calls once on the mounted frame
// (Entry.cs, D03UiChecks; build step A0). A failed check throws with the fault's name, as LiveChecks does.
internal static class D03UiB
{
    public static void Run(Node host, ChromeFrame frame, string fault)
    {
        ScriptTablesTreesAndPlaceholder(host, frame, fault);
        CyclesDrawsThreePanesOnOneLayout(host, frame, fault);
    }

    // B13 (ADR-D03.33; ADR-D01.76; D03-S-17): the Cycles tool's panel. It mounts as a program's panel does, by its
    // id, and is framed as a built-in tool's. Under its title are the orbits the read covers, then three panes side
    // by side, Before, Operation and After, on one layout: a slot is at the same place in each. Only Operation
    // draws arrows. An orbit's button shows that orbit, and the panel follows the Library's selection. The panes
    // take no input and the state is as it was.
    private static void CyclesDrawsThreePanesOnOneLayout(Node host, ChromeFrame frame, string fault)
    {
        LabScripts scripts = LabFrame.ScriptsOf(frame); LabSolve solve = LabFrame.SolveOf(frame);
        string slots = scripts.Slots.Store(), layout = frame.Model.Store();
        string? selected = solve.Library.Selected;
        SolvingState state = solve.Demo.State; int revision = state.Revision;
        static T Part<T>(Node within, string name) where T : Node => within.FindChild(name, true, false) as T ?? throw new Exception("d03-ui B: " + name + " is not in the Cycles panel");
        static string Want(IReadOnlyDictionary<int, int>? pieces, int slot) => pieces == null ? CyclesTool.UnknownPiece : CyclesTool.N(pieces[slot]);
        try
        {
            Require(frame.FindChild(CyclesPanel.PanelName, true, false) == null, fault, "the Cycles panel shows before it is mounted");
            Require(solve.Library.Select("Three-cycle A") == null, fault, "the sample macro is not in the Library");
            scripts.Mount(CyclesTool.PanelId); frame.Flush();
            ScriptPanelHost slot = Find<ScriptPanelHost>(frame).Single(h => h.PanelId == CyclesTool.PanelId);
            Require(slot.Author == AuthorClass.BuiltIn && slot.Spec?.Title == CyclesTool.Name && slot.Spec.Program == CyclesTool.Program, fault, "the panel is not mounted as a built-in tool's");
            // An orbit's button shows that orbit.
            Part<Button>(Part<CyclesPanel>(frame, CyclesPanel.PanelName), CyclesPanel.OrbitName(6)).EmitSignal(BaseButton.SignalName.Pressed); frame.Flush();
            CyclesPanel panel = Part<CyclesPanel>(frame, CyclesPanel.PanelName);
            CyclesShown shown = panel.Shown;
            CyclesRead read = shown.Drawn ?? throw new Exception("d03-ui B: the sample macro has no cycles on O06: " + shown.Refusal);
            Require(shown.Orbit == 6 && Part<Label>(panel, CyclesPanel.TitleName).Text == "Three-cycle A on O06" && Part<Button>(panel, CyclesPanel.OrbitName(6)).ButtonPressed
                && !Part<Button>(panel, CyclesPanel.OrbitName(0)).ButtonPressed, fault, "an orbit's button did not show its orbit");
            Require(Part<Control>(panel, CyclesPanel.OrbitsName).GetChildren().Select(child => child.Name.ToString()).SequenceEqual(shown.Orbits.Select(o => CyclesPanel.OrbitName(o.Orbit)))
                && shown.Orbits.All(o => Part<Button>(panel, CyclesPanel.OrbitName(o.Orbit)).TooltipText == CyclesTool.OrbitTip(o.Orbit, o.Moved)), fault,
                "the orbits' buttons are not the orbits the read covers, each with what the operation does to it");
            // Three panes side by side, in their order, on one layout.
            IReadOnlyList<CyclesPaneView> panes = panel.Panes;
            Require(Part<Control>(panel, CyclesPanel.PanesName) is HBoxContainer && panes.Select(p => p.Pane).SequenceEqual(CyclesTool.Panes.Select(p => p.Pane))
                && panes.Select(p => p.Name.ToString()).SequenceEqual(CyclesTool.Panes.Select(p => CyclesPanel.PaneName(p.Pane)))
                && panes.Select(p => ((Label)p.GetParent().GetChild(0)).Text).SequenceEqual(new[] { "Before", "Operation", "After" }), fault,
                "the panes are not Before, Operation and After side by side");
            Require(panes.All(p => ReferenceEquals(p.Places, panes[0].Places) && p.Read == read) && panes[0].Places.Select(p => p.Slot).SequenceEqual(read.Cycles.SelectMany(cycle => cycle)), fault,
                "the three panes do not share one layout of the read's slots");
            foreach (CyclesPaneView pane in panes) pane.Size = new Vector2(180, 150);
            Require(panes[0].Places.All(place => panes.All(p => p.At(place) == panes[0].At(place)) && new Rect2(Vector2.Zero, panes[0].Size).HasPoint(panes[0].At(place))), fault,
                "a slot is not at the same place in the three panes, inside the pane");
            // Only Operation draws arrows: one from each slot to the slot its piece goes to.
            Require(panes[0].Arrows.Count == 0 && panes[2].Arrows.Count == 0 && panes[1].Arrows.Count == read.Moved && panes[1].Arrows.SequenceEqual(CyclesTool.Arrows(read, CyclesPane.Operation)), fault,
                "the operation arrows are not Operation's alone");
            Require(read.Cycles.SelectMany(cycle => cycle).All(s => panes[0].TextAt(s) == Want(read.Before, s) && panes[1].TextAt(s) == null && panes[2].TextAt(s) == Want(read.After, s)), fault,
                "Before and After do not give the piece each slot holds");
            // Its words are read from the screen, with the tool's declaration last.
            string[] said = ScreenText.Of(panel).Select(line => line.Text).ToArray();
            Require(shown.Lines.All(said.Contains) && said[^1] == CyclesTool.Declared.Line() && said[0] == shown.Title, fault, "the panel's words are not read from the screen: " + string.Join(" | ", said));
            // The panes take no input, and the panel's only controls are the orbits' buttons.
            Require(panes.All(p => p.MouseFilter == Control.MouseFilterEnum.Ignore) && Find<BaseButton>(panel).All(button => button.GetParent().Name == CyclesPanel.OrbitsName)
                && !Find<LineEdit>(panel).Any() && !Find<TextEdit>(panel).Any(), fault, "the panel has a control that is no orbit's button");
            // It follows the Library's selection and keeps its orbit.
            Require(solve.Library.Select("Swap pair B") == null, fault, "the second sample macro is not in the Library"); frame.Flush();
            panel = Part<CyclesPanel>(frame, CyclesPanel.PanelName);
            Require(panel.Shown.Operation == "Swap pair B" && panel.Shown.Orbit == 6 && Part<Label>(panel, CyclesPanel.TitleName).Text == "Swap pair B on O06", fault,
                "the panel does not follow the Library's selection, or lost its orbit");
            Require(state.Revision == revision && solve.Demo.State == state, fault, "the Cycles panel changed the state");
            GD.Print("LOOKLAB_D03_CYCLES panes=" + panes.Count + " arrows=" + panes[1].Arrows.Count + " cycles=" + read.Cycles.Count);
        }
        finally
        {
            if (selected != null) solve.Library.Select(selected);
            scripts.Slots.Restore(slots); frame.Model.Apply(layout); frame.Flush();
        }
    }

    // B6, rows D03-P-36 and D03-P-37 (ADR-D01.29, .30, .32): a program's panel draws a table and a tree with the host's
    // widgets, display only, and a panel whose program is missing keeps its slot and shows its placeholder. The panels are
    // standalone here, so the sample session the other tracks check is untouched.
    private static void ScriptTablesTreesAndPlaceholder(Node host, ChromeFrame frame, string fault)
    {
        var table = new TableWidget("cycles", "Cycles", new[] { "Orbit", "Length", "Count" },
            new IReadOnlyList<string>[] { new[] { "O07", "3", "12" }, new[] { "O12", "5" } });
        var tree = new TreeWidget("structure", "Structure", new[] { (0, "O07", "1200"), (1, "ring 4", "60"), (2, "cell 117", "6"), (1, "ring 5", "60") });
        var spec = new ScriptPanelSpec("sample.panel", "Sample panel", "sweep.6cs", Array.Empty<(string, string)>(), Array.Empty<(string, double)>())
        {
            Widgets = new PanelWidget[] { table, tree },
        };
        var panel = new ScriptPanelHost("sample.panel", spec, () => frame.Tokens, author: AuthorClass.Own);
        host.AddChild(panel);

        // The table: a grid with one column per column name, the names first, and every row padded to the columns.
        GridContainer grid = Find<GridContainer>(panel).SingleOrDefault(g => g.Name == "Widget_cycles")
            ?? throw Fail(fault, "the panel draws no table");
        string[] cells = grid.GetChildren().OfType<Label>().Select(l => l.Text).ToArray();
        Require(grid.Columns == 3, fault, $"the table has {grid.Columns} columns, not 3");
        Require(cells.SequenceEqual(new[] { "Orbit", "Length", "Count", "O07", "3", "12", "O12", "5", "" }), fault, "the table reads " + string.Join("|", cells));

        // The tree: one row per node, in order, each indented by its depth, with its text and its value.
        VBoxContainer column = Find<VBoxContainer>(panel).SingleOrDefault(c => c.Name == "Widget_structure")
            ?? throw Fail(fault, "the panel draws no tree");
        HBoxContainer[] rows = column.GetChildren().OfType<HBoxContainer>().ToArray();
        Require(rows.Length == tree.Nodes.Count, fault, $"the tree has {rows.Length} rows for {tree.Nodes.Count} nodes");
        float[] indents = rows.Select(r => r.GetChild<Control>(0).CustomMinimumSize.X).ToArray();
        for (int i = 0; i < rows.Length; i++)
        {
            // The row's last two labels are its text and its value; the label before them holds the fold glyph.
            string[] words = rows[i].GetChildren().OfType<Label>().TakeLast(2).Select(l => l.Text).ToArray();
            Require(words.SequenceEqual(new[] { tree.Nodes[i].Text, tree.Nodes[i].Value }), fault, $"tree row {i} reads " + string.Join("|", words));
            int first = Enumerable.Range(0, rows.Length).First(j => tree.Nodes[j].Depth == tree.Nodes[i].Depth);
            Require(indents[i] == indents[first], fault, $"tree row {i} is indented unlike the other rows of its depth");
        }
        Require(indents[0] == 0 && indents[1] > indents[0] && indents[2] > indents[1] && indents[3] == indents[1], fault,
            "the tree's indents do not follow the depths: " + string.Join(", ", indents));

        // Display only: neither widget holds a control that edits or commits.
        Require(!Find<BaseButton>(grid).Any() && !Find<LineEdit>(grid).Any() && !Find<BaseButton>(column).Any() && !Find<LineEdit>(column).Any(), fault,
            "a table or tree holds an editing control");
        panel.QueueFree();

        // A mounted panel whose program is missing keeps its slot and shows the placeholder.
        var slots = new ScriptSlots();
        Require(slots.Mount("gone.panel") == 0 && slots.Mount("sample.panel") == 1, fault, "the two slots did not take the two panels");
        string stored = slots.Store();
        var restored = new ScriptSlots(); restored.Restore(stored);
        Require(restored.Mounted.SequenceEqual(new[] { "gone.panel", "sample.panel" }), fault, "the slots were not restored by id: " + stored);
        var missing = new ScriptPanelHost("gone.panel", null, () => frame.Tokens);
        host.AddChild(missing);
        string[] said = Find<Label>(missing).Select(l => l.Text).ToArray();
        Require(said.Contains("Program missing, slot kept") && said.Contains("gone.panel"), fault, "the missing program's placeholder reads " + string.Join("|", said));
        Require(missing.Spec == null && missing.PanelId == "gone.panel" && missing.Author == AuthorClass.Other, fault, "the placeholder is not the missing panel's, or claims an author");
        Require(!Find<Control>(missing).Any(c => c.Name.ToString().StartsWith("Widget_", StringComparison.Ordinal)), fault, "the placeholder draws a widget");
        missing.QueueFree();
    }

    private static IEnumerable<T> Find<T>(Node root) where T : Node
    {
        foreach (Node child in root.GetChildren())
        {
            if (child is T found) yield return found;
            foreach (T inner in Find<T>(child)) yield return inner;
        }
    }

    private static Exception Fail(string fault, string message) => new((fault.Length > 0 ? fault : "d03-ui") + ": track B: " + message);

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw Fail(fault, message);
    }
}
