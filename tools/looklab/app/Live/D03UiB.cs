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
