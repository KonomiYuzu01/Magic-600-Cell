using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2, what this build does not answer (Instead). Never: a row of the table that says no more than "not in this build yet"; a
// sentence that sends the solver to a row that is not answered either; a sentence that stays when the window answers the row.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2InsteadTests() => new (string, Action)[]
    {
        ("K2InsteadEveryRowOfTheTableIsAnsweredOrSaysTheWay", K2InsteadEveryRowOfTheTableIsAnsweredOrSaysTheWay),
        ("K2InsteadEachWayIsAnswered", K2InsteadEachWayIsAnswered),
        ("K2InsteadTheWindowAndTheFeedSayIt", K2InsteadTheWindowAndTheFeedSayIt),
    };

    // The rows of the list that the window's own code names all the same, and why each stays: a part of the window sends it to the
    // host or takes it with an argument of its own, only a sample answers it, or its name is an icon's. When a package answers one
    // of them for the solver, its sentence goes and it leaves this table. structure.compare is also the name of a read of the
    // language, which the editor's reference lists: a script reads it, and the window still answers no row of that name.
    // The models of the ADR round name the rows of sockets before a control stands for them.
    // P3: so does the model of the solve's tree with those of goals, lines and stretches. They leave the table with the time line and the list.
    // P6: the desk of macros names those of a kept copy and of a combination too. They leave the table with the shelf and its controls (P6.28).
    // P1: the draft line of the samples names the route of the keys and the clean-up, which a solver's row of steps has no use for.
    // P4: the model of the solver's plan names its two rows before the map and the sheet stand for them (P4.21 takes them out of both lists).
    // P11: the models of the keys, of the log's file, of the backup and of the day send file.* and solve.plan.set to the host. Their sentences go with the step that seats the window's parts.
    private static readonly string[] K2InsteadNamed =
    {
        "file.keymap.check", "file.keymap.export", "file.log.summary", "file.session.backup", "input.destination.set", "intent.set", "jumble.corrections.check", "jumble.scramble", "jumble.straddlers", "jumble.word.commit",
        "keymap.defaults", "macro.compose", "macro.metadata.set", "macro.replace", "macro.socket.set", "macro.variant.create", "object.inspect.clear", "operation.cleanup.from_prepare", "palette.pin", "radial.edit",
        "recording.stretch.set", "research.claim.edit", "research.claim.make", "session.branch.drop", "session.branch.name", "session.branch.open", "session.branch.select", "session.branch.take", "session.scramble",
        "solve.goal.begin", "solve.goal.end", "solve.goal.name", "solve.plan.set", "solve.plan.take", "structure.compare", "structure.filter.compose", "target.frame.set", "twist.apply", "view.names", "view.residuals",
        "work.surface.close", "work.surface.show",
    };

    // The names of rows that the window's code holds, but for the two lists of what is not answered.
    private static HashSet<string> K2InsteadCode()
    {
        var names = new HashSet<string>(StringComparer.Ordinal);
        foreach (string folder in new[] { "renderer/shell/project", "tools/looklab/app/Chrome" })
            foreach (string file in Directory.EnumerateFiles(Path.Combine(Root, folder), "*.cs", SearchOption.AllDirectories))
                if (Path.GetFileName(file) is not ("Instead.cs" or "SampleRows.cs") && !file.Contains(Path.DirectorySeparatorChar + ".godot" + Path.DirectorySeparatorChar))
                    foreach (Match name in Regex.Matches(File.ReadAllText(file), "\"([a-z_0-9]+(?:\\.[a-z_0-9]+)+)\"")) names.Add(name.Groups[1].Value);
        return names;
    }

    private static CommandRegistry K2InsteadLabels()
    {
        CommandRegistry registry = K2KeysRegistry(); registry.Relabel(Read("data/design/command-labels.json"));
        return registry;
    }

    private static void K2InsteadEveryRowOfTheTableIsAnsweredOrSaysTheWay()
    {
        string[] table = CommandRegistry.FromTable(Repo("docs/progress/1.0/command-table.json")).Commands.Keys.ToArray(), said = Instead.Rows.ToArray();
        HashSet<string> code = K2InsteadCode();
        Equal(string.Join(" ", table.Where(row => !code.Contains(row) && !said.Contains(row)).Order(StringComparer.Ordinal)), "", "nothing answers the row, and it does not say what to do instead");
        Equal(string.Join(" ", said.Except(table)), "", "no row of the table"); Equal(said.Distinct().Count(), said.Length, "a row twice");
        Equal(string.Join(" ", said.Where(code.Contains).Order(StringComparer.Ordinal)), string.Join(" ", K2InsteadNamed), "the window names a row that says it is not here: take its sentence out, or say in the table above why it stays");
    }

    private static void K2InsteadEachWayIsAnswered()
    {
        CommandRegistry registry = K2InsteadLabels();
        var missing = new HashSet<string>(Instead.Rows, StringComparer.Ordinal);
        // These rows are refused while Jumble is off, where the solve starts: only a row of Jumble may lead to one of them.
        string[] jumbled = registry.Commands.Where(row => row.Key.StartsWith("jumble.", StringComparison.Ordinal) || row.Key is "grip.select" or "grip.frame.next" or "card.pin" or "card.reference.set")
            .Where(row => row.Key != "jumble.on").Select(row => row.Value.Label).ToArray();
        string[] answered = registry.Commands.Where(row => !missing.Contains(row.Key) && !SampleRows.Has(row.Key)).Select(row => row.Value.Label).ToArray();
        foreach ((string of, string words) in Instead.Rows.Concat(Instead.OfSamples).Select(row => (row, Instead.Of(row))))
        {
            Check(words != RowWords.NotBuilt && words.Length <= 120, of + ": " + words);
            Equal(RowWords.Plain(words), words, "a development name");
            Check(!Regex.IsMatch(words, @"\b[a-z_]+\.[a-z_]+\b") && !words.EndsWith('.'), of + " names a row by its id: " + words);
            foreach (Match label in Regex.Matches(words, "\"([^\"]+)\"")) 
            {
                Check(answered.Contains(label.Groups[1].Value), of + " leads to a row that nothing answers: " + label.Value);
                Check(of.StartsWith("jumble.", StringComparison.Ordinal) || !jumbled.Contains(label.Groups[1].Value), of + " leads to a row that is refused while Jumble is off: " + label.Value);
            }
        }
        Equal(Instead.Of("target.frame.set"), "not in this build yet; \"Set Target\" takes a piece to its home"); Equal(Instead.Of("solve.open"), "use \"Resume\"");
    }

    private static void K2InsteadTheWindowAndTheFeedSayIt()
    {
        // A reason of its own stays; a row without a sentence, such as a draft row, is told as before.
        Equal((Instead.Told("solve.open", null), Instead.Told("solve.open", "no session is open"), Instead.Told("jumble.on", RowWords.NotBuilt)), ((string?)null, "no session is open", RowWords.NotBuilt));
        Equal(Instead.Told("solve.open", RowWords.NotBuilt), Instead.Of("solve.open"));
        string chrome = Repo(K2P4Shell + "ShellChrome.cs");
        foreach (string line in new[] { "ShellJumble.Solving ? Instead.Told(command, RowWords.Plain(explored(command, argument))) : RowWords.Plain(explored(command, argument));",
            "Stands => ShellJumble.Solving ? RowWords.NotBuilt : NotHere;", "ShellParts.Panels.Where(panel => ShellParts.Here(panel.Id))", "ShellParts.Panes.Where(pane => ShellParts.Here(pane.Id))" })
            Check(chrome.Contains(line, StringComparison.Ordinal), line);
        // The rows that only a sample carries out: those of the table are told above, and every other one here.
        Equal(string.Join(" ", Instead.Rows.Where(SampleRows.Has).Concat(Instead.OfSamples).Order(StringComparer.Ordinal)), string.Join(" ", K2StartSampleRows.Concat(ResearchRows.Cr17).Order(StringComparer.Ordinal)), "the rows of a sample");
        // Every panel and pane of the lists is filled by a part of the window, or is one of the empty places, which only a sample still has.
        string[] filled = { "library", "slot.1", "problems", "console", "tasks", "editor", "orbits", "record" };
        string[] places = Regex.Matches(Repo(K2P4Shell + "ShellParts.cs").Split("Panels =\n")[1].Split("// End of today")[0], "\\((?:DockSide\\.\\w+, )?\"([a-z.0-9]+)\", \"").Select(place => place.Groups[1].Value).ToArray();
        Sequence(places.Except(filled).Order(StringComparer.Ordinal), Parts.Gone.Keys.Order(StringComparer.Ordinal), "the empty places"); WorkspaceSet layouts = WorkspaceSet.Load(FileAt("data/design/workspaces.json"));
        foreach (string id in layouts.Order) foreach (string gone in Parts.Gone.Keys.Where(gone => gone != "preview" || id != "analyse")) Check(!layouts.Stored[id].Contains($"\"{gone}\"", StringComparison.Ordinal), $"the layout {id} opens the empty {gone}");
    }
}
