using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

/// <summary>K2 P7.44 and P7.45: the solver's own tools that the host has now, by the names of their modules, and what each command left last. A tool is there by
/// its activation, a cell's run or the start of the program (ScriptsBack), and goes with the solve.</summary>
public sealed class OwnTools
{
    /// <summary>P7.46: a stage of the solver's own in the third view, and P7.30: the pause of the notebook in hand.</summary>
    public const string StageRow = "work.stage.show", PauseRow = "work.notebook.pause", StageWord = "Show in the third view", StageHelp = "Shows the stage that the script in hand describes in a view of its own.";
    /// <summary>Draft rows: a script by the word that names its tab, and a tool by its module's name.</summary>
    public const string RunRow = "work.script.run", ShowRow = "work.tool.show", OpenRow = "file.document.open";
    public const string RunHelp = "Enter checks it and runs it where it has one command, and else opens it at the reason. Shift+Enter opens it.";
    public static readonly IReadOnlyList<ChromeCommand> Rows = new[]
    {
        new ChromeCommand(RunRow, "Run a script", "view", new[] { "any" }, "Runs an open script by its name. " + RunHelp),
        new ChromeCommand(ShowRow, "Show a tool", "view", new[] { "any" }, "Shows your tool by its module's name: its inputs, its last result and its key."),
        new ChromeCommand(StageRow, StageWord, "view", new[] { "any" }, StageHelp),
        new ChromeCommand(PauseRow, "Pause cells that run by themselves", "view", new[] { "any" }, "Cells of this notebook that only read wait for you, or run again after an edit once more."),
    };

    private readonly SortedDictionary<string, string[]> tools = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> last = new(StringComparer.Ordinal);

    public event Action? Changed;
    public IReadOnlyCollection<string> Names => tools.Keys;
    /// <summary>The tool whose panel the solver opened, or null.</summary>
    public string? Chosen { get; private set; }

    public static string Row(string module, string entry) => $"tool.{module}.{entry}";
    public IReadOnlyList<(string Entry, string Row)> Commands(string module) => tools.TryGetValue(module, out string[]? entries) ? entries.Select(entry => (entry, Row(module, entry))).ToArray() : Array.Empty<(string, string)>();

    /// <summary>A version of a module has these commands now. What an earlier version left stays as the last result until a run leaves another.</summary>
    public void Set(string module, IEnumerable<string> entries)
    {
        tools[module] = entries.ToArray();
        if (tools[module].Length == 0) { tools.Remove(module); if (Chosen == module) Chosen = null; }
        Safe.Raise(Changed);
    }

    /// <summary>A run of a row ended with these words.</summary>
    public void Ended(string row, string words) { if (last.GetValueOrDefault(row) == words) return; last[row] = words; Safe.Raise(Changed); }
    public string? Last(string row) => last.GetValueOrDefault(row);

    /// <summary>Opens a tool's panel: why it cannot, or null. Null as a name puts it away.</summary>
    public string? Choose(string? module)
    {
        if (module != null && !tools.ContainsKey(module)) return tools.Count == 0 ? "no tool of yours is active: press Activate in its script" : $"no tool of yours is called {module}";
        Chosen = module; Safe.Raise(Changed);
        return null;
    }

    public void Forget() { tools.Clear(); last.Clear(); Chosen = null; Safe.Raise(Changed); }
}
