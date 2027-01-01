using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2: the places that the live solve's missing parts write into. While nothing is in them the window is as it was: no box, no
// gap, no key, and a row that is only prepared runs nowhere. The three adapters are renderer/shell/project/ShellAdapters.Rail.cs,
// .Strip.cs and .Draft.cs, and ShellAdapters.Place puts up what they hand over.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2PlacesTests() => new (string, Action)[]
    {
        ("K2PlacesAPartThatHandsOverNothingLeavesNoTrace", K2PlacesAPartThatHandsOverNothingLeavesNoTrace),
        ("K2PlacesTheStepsStandInOneColumnBesideThePreview", K2PlacesTheStepsStandInOneColumnBesideThePreview),
        ("K2PlacesTheSampleKeepsItsRowsAndItsAnswers", K2PlacesTheSampleKeepsItsRowsAndItsAnswers),
        ("K2PlacesThePaletteSaysThatAPreparedRowIsNotBuilt", K2PlacesThePaletteSaysThatAPreparedRowIsNotBuilt),
    };

    // Never: the window looks or acts differently from before.
    private static void K2PlacesAPartThatHandsOverNothingLeavesNoTrace()
    {
        string adapters = Repo(K2P4Shell + "ShellAdapters.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs");
        // The three are asked for a control only once they are built, and before nothing of a place is made without one.
        K2P4InOrder(adapters, "the places", "public static void Place(ChromeFrame frame, CommandRegistry registry)", "of.Missing == null ? of.Part(frame, registry) : null;",
            "if (part(Rail) is { } rail) frame.SetPairHead(rail);", "if (part(Strip) is not { } target) return;", "Steps.Above = target;", "new SolvingSteps(", "frame.Model.Changed +=");
        Check(adapters.Contains("Control? Part(ChromeFrame frame, CommandRegistry registry) => null;", StringComparison.Ordinal), "a part hands over a control without saying so");
        foreach (string part in new[] { "Rail", "Strip" })
        {
            string own = Repo(K2P4Shell + "ShellAdapters." + part + ".cs");
            // A part that is not built says so by the default, and draws and answers nothing.
            if (!own.Contains("string? Missing", StringComparison.Ordinal)) Check(Regex.IsMatch(own, "class " + part + "Adapter : IPartAdapter\\s*\\{\\s*\\}"), part + " has a member and does not say whether it is built");
        }
        // One call puts them up, and no other line of the shell uses the place over the views.
        Equal(Regex.Matches(chrome, @"ShellAdapters\.Place\(").Count, 1); Check(!chrome.Contains("SetPairHead", StringComparison.Ordinal), "the shell fills the rail's place itself");
    }

    // The pick "Right: the steps of solving from top to bottom": the column stands right of the two views, and a preview between them and it
    // ("The preview stands beside the steps").
    private static void K2PlacesTheStepsStandInOneColumnBesideThePreview()
    {
        static string Tree(PaneNode node) => node.IsSplit ? (node.Horizontal ? "(" + Tree(node.A!) + " | " + Tree(node.B!) + ")" : "(" + Tree(node.A!) + " / " + Tree(node.B!) + ")") : string.Join("+", node.Tabs);
        const string pair = FrameModel.Pair;
        // Without steps the preview opens where it always did.
        var plain = new FrameModel(); string before = plain.Store(); var unused = new SolvingSteps(plain);
        plain.Changed += unused.Follow; Equal(plain.Store(), before);
        plain.Drop("preview", pair, DropZone.Right); Equal(Tree(plain.Centre), "(pair | preview)");
        var model = new FrameModel(); var steps = new SolvingSteps(model); model.Changed += steps.Follow;
        steps.Show(); Equal(Tree(model.Centre), "(pair | steps)");
        void Opens() { model.Drop("preview", pair, DropZone.Right); Equal(Tree(model.Centre), "(pair | (preview | steps))"); }
        Opens(); model.Close("preview"); Equal(Tree(model.Centre), "(pair | steps)"); Opens();
        // The solver moves the preview: it stays there.
        model.Drop("preview", pair, DropZone.Left); Equal(Tree(model.Centre), "((preview | pair) | steps)");
        model.Resize(model.Centre, .7); Equal(Tree(model.Centre), "((preview | pair) | steps)");
        // Closed steps stay closed, and shown again they stand beside the preview that is open.
        model.Close("steps"); Equal(Tree(model.Centre), "(preview | pair)");
        steps.Show(); Equal(Tree(model.Centre), "(pair | (preview | steps))");
        // The parts stand in the column in the order of the solve.
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Steps.cs"), "the column", "return _view = new StepsRowView(", "Above", "ShellAdapters.Draft.Below("); K2P4InOrder(Read("app/Chrome/Ui/StepsRowView.cs"), "the column", "above", "below");
    }

    // Never: the sample mode loses a row or takes its answers from an empty adapter.
    private static void K2PlacesTheSampleKeepsItsRowsAndItsAnswers()
    {
        string adapters = Repo(K2P4Shell + "ShellAdapters.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs");
        CommandRegistry shell = D03RunFixBShellRegistry(), lab = D03RunFixBLabRegistry();
        foreach (CommandRegistry registry in new[] { shell, lab })
            foreach ((string row, string label, string kind) in new[] { (SetupSearch.Search, "Setup search", "query"), (SetupSearch.Use, "Use setup row", "workspace") })
            {
                ChromeCommand? found = registry.Commands.TryGetValue(row, out ChromeCommand? known) ? known : null;
                Check(found != null && found.Label == label && found.Kind == kind && found.Contexts.SequenceEqual(new[] { "solve" }) && found.Help.Contains("you ", StringComparison.Ordinal), row + " is not the sample's row any more");
            }
        Check(adapters.Contains("ShellChrome.SampleOn ? null : All.FirstOrDefault(adapter => adapter.Missing == null", StringComparison.Ordinal), "an empty adapter answers a row");
        K2P4InOrder(chrome, "the sample answers its setup rows", "_ when sample != null && SetupSearch.Ids.Contains(command) => sample.Unavailable(command, argument),", "_ => NotHere,");
        // The sample's rail and strip stand in the same places, so nothing is put up there.
        Check(Regex.IsMatch(chrome, @"if \(sample == null\)\s*\{\s*frame\.SetStrip\(bar\);\s*ShellAdapters\.Place\(frame, registry\);\s*\}"), "the places are filled in sample mode");
    }

    // Never: the palette offers a prepared row as if it could run.
    private static void K2PlacesThePaletteSaysThatAPreparedRowIsNotBuilt()
    {
        CommandRegistry registry = CommandRegistry.FromTable(Repo("docs/progress/1.0/command-table.json"));
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        // The shell's own question, as ShellChrome.cs asks it in the solver's start.
        Check(Repo(K2P4Shell + "ShellChrome.cs").Contains("_ when ShellJumble.Solving && SampleRows.Has(command) => NotHere,", StringComparison.Ordinal), "the shell does not refuse a sample's row");
        var palette = new PaletteModel(registry, keys, (row, _) => SampleRows.Has(row) ? RowWords.NotBuilt : null);
        // Every row that the table still holds: a row leaves it when the session answers for it.
        string[] prepared = registry.Order.Where(SampleRows.Has).ToArray();
        Check(prepared.Length > 0, "no row is prepared only, so this test proves nothing");
        var offered = prepared.Where(row =>
        {
            var listed = palette.Rows(registry.Commands[row].Label).Where(r => r.Command == row).ToArray();
            return listed.Length == 0 || listed.Any(r => r.Unavailable != RowWords.NotBuilt);
        });
        Equal(string.Join(", ", offered), "");
    }
}
