using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The lab's script interface (ADR-D01 section 6 and ADR-D01.57 to ADR-D01.59): the editor with its run queue and
// results, the Scripts dock, the console, the script panel slots, the six mounts, the canvas, packages by others
// and the solver's own key bindings. The entry points of the sample programs give sample results here; every
// other part (entry points as commands, queue, key binding, presets, slots, diagnostics, fixes) is the chrome library.
internal sealed class LabScripts
{
    public const string DefaultPreset = "default", CensusPanel = "census.orbits", TunerPanel = "mounts.tuner", FactsPanel = "mounts.facts", RingView = "scriptview";
    // ADR-D03 D13 (ADR-D03.38): the sample notebook, a panel of the census module whose one widget is a notebook
    // column of the module's cells. It is mounted by panel.mount with its id, and by nothing else.
    public const string NotebookPanel = "census.notebook", NotebookModule = "census";
    private readonly NotebookRuns cellRuns = new();
    // The notebook's cells while one of them is typed in, and the module text they are the cells of.
    private IReadOnlyList<NotebookCell>? heldCells;
    private string? heldSource;
    // The panel host that draws the notebook now, if its panel is the one shown in its slot.
    private ScriptPanelHost? notebookHost;
    public static string SlotId(int slot) => "slot." + (slot + 1);
    public SixCsEditor Editor { get; }
    public ScriptList List { get; }
    public ScriptCanvas Canvas { get; }
    public ScriptCanvas View { get; }
    public ConsentSheet Consent { get; }
    public CommandBar Bar { get; }
    public FeedbackPanel EditorConsole { get; }
    public SlotTabs Slots { get; } = new();
    public RunQueue Queue { get; } = new();
    public ResultStore Results { get; } = new();
    public MountSet Mounts { get; } = new();
    public PackageStore Installed { get; } = new();
    public IReadOnlyList<PackageManifest> Packages => packages;
    public KeymapOverrides Overrides { get; private set; } = new();
    public LineHistory Lines { get; } = new();
    public string Preset { get; private set; } = DefaultPreset;
    public Keymap Keys { get; private set; }
    public IReadOnlyList<ScriptProgram> Programs => programs;
    public string? LastResult { get; private set; }
    public bool Solving { get; private set; } = true;
    public bool SafeMode { get; private set; }
    // The puzzle element a chosen problem row is about: both views mark it.
    public string? Marked { get; private set; }
    public IReadOnlyList<string> Presets => presets.Keys.Prepend(DefaultPreset).ToArray();
    private static readonly (string Id, string Label, string Help)[] BuiltIns =
    {
        ("script.restart", "Scripts: restart", "Load every program again and empty the queue."),
        ("script.safe", "Scripts: safe mode", "Scripts stay off, also at the next start."),
        ("script.abort", "Scripts: abort runs", "End every run that waits or runs."),
        ("script.faults", "Editor: sample faults", "One diagnostic of each severity in the open program."),
        ("script.unused", "Editor: select unused definitions", "Select every definition nothing uses."),
        ("script.reference", "Editor: insert the selection", "A typed reference to the selection at the caret."),
        ("script.bar", "Command bar", "One line about the selection. Enter never commits."),
    };
    private readonly List<ScriptProgram> programs = new();
    private readonly List<PackageManifest> packages = new();
    private readonly SortedDictionary<string, string> presets = new(StringComparer.Ordinal);
    private readonly Dictionary<int, int> tasks = new();
    private readonly HashSet<string> ran = new(StringComparer.Ordinal), failed = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> tuner = new(StringComparer.Ordinal) { ["ring"] = "4", ["mode"] = "0", ["mirror"] = "off", ["anchor"] = "cell 117", ["tint"] = "state.preview" };
    private static readonly string[] Tints = { "state.preview", "accent.strong", "severity.ok", "severity.warning" };
    private readonly ChromeFrame frame;
    private readonly LabDemo demo;
    private readonly SampleInspect inspect;
    private readonly FeedbackModel feedback;
    private readonly CommandRegistry registry;
    private readonly Keymap defaults;
    private readonly Action<string, string?> run;
    private readonly Action<Keymap> keysChanged;
    private readonly string exportPath, root;
    private readonly Button presetButton, safeButton, solvingButton;
    private ScriptPanelHost? facts;
    private string? followed;
    // D4 (D03-E-02, part): the cells each script output marks; a pick on one reveals the line that drew it.
    public OutputCells Outputs { get; } = new();
    private const string RingOutput = "script.mounts.annotate_ring", RingCell = "117";
    // D4 (D03-E-01): the sample states after each line of the caret's sample script, or none if its file is unreadable.
    private CaretStates? caret;
    // The caret rested on a line whose sample state is this one; the host shows it (sample mode only).
    public event Action<string>? CaretState;
    private bool quiet;
    private string exported = "";

    public LabScripts(ChromeFrame frame, LabDemo demo, SampleInspect inspect, CommandRegistry registry, Keymap defaults, string root, Action<string, string?> run, Action<Keymap> keysChanged)
    {
        this.frame = frame; this.demo = demo; this.inspect = inspect; feedback = inspect.Feedback; this.registry = registry; this.defaults = defaults; this.run = run; this.keysChanged = keysChanged; Keys = defaults;
        this.root = root; exportPath = Path.Combine(root, "work/loop-memory/looklab/keymap-export.json");
        foreach (string path in Directory.GetFiles(Path.Combine(root, "tools/looklab/data/samples/packages"), "*.json").OrderBy(p => p, StringComparer.Ordinal))
            packages.Add(PackageManifest.Parse(File.ReadAllText(path)));
        foreach (string path in Directory.GetFiles(Path.Combine(root, "tools/looklab/data/design/keymaps"), "*.json").OrderBy(p => p, StringComparer.Ordinal))
        {
            string text = File.ReadAllText(path); Keymap.Parse(text, registry, defaults); presets[Path.GetFileNameWithoutExtension(path)] = text;
        }
        foreach ((string id, string label, string help) in BuiltIns)
            if (!registry.Commands.ContainsKey(id)) registry.Add(new ChromeCommand(id, label, "app", new[] { "any" }, help));
        Load(); Register(); exported = string.Join(" ", programs.SelectMany(x => x.Entries).Select(x => x.Command));
        Editor = new SixCsEditor(() => frame.Tokens, Queue, Results);
        List = new ScriptList(() => frame.Tokens)
        {
            KeysOf = e => Keys.KeysFor(e.Command, null), Mounts = Mounts, MarkOf = e => Results.Of(e.Command)?.Mark ?? -1,
            StateOf = e => Queue.Active.Any(i => i.Command == e.Command) ? "pending" : failed.Contains(e.Command) ? "failed" : Results.Of(e.Command) is { Since: not null } ? "stale" : ran.Contains(e.Command) ? "ok" : "",
            ConflictOf = e => Overrides.Bindings.Where(b => b.Command == e.Command).Select(b => KeyRules.Conflict(Base(), b.Key, b.Context, b.Command) is { } other ? $"{b.Key} also ran: {LabelOf(other)}" : null).FirstOrDefault(c => c != null),
        };
        Canvas = new ScriptCanvas(() => frame.Tokens); View = new ScriptCanvas(() => frame.Tokens, "ScriptView", "No script view yet");
        Consent = new ConsentSheet(() => frame.Tokens); Bar = new CommandBar(() => frame.Tokens); frame.Overlays.AddChild(Consent); frame.Overlays.AddChild(Bar);
        EditorConsole = new FeedbackPanel(feedback, FeedbackPanel.Kind.Console, () => frame.Tokens) { Name = "EditorConsole", Completer = Words };
        inspect.Console.Completer = Words;
        Editor.SetPrograms(programs); List.SetPrograms(programs);
        Editor.AddLower("console", "panel.console", "Console", EditorConsole);
        Editor.Run += (program, entry) =>
        {
            if (entry == null) Fail("no entry point here");
            else run(entry.Command, null);
        };
        Editor.CommitKey += () => run(KeyRules.Commit, null);
        Editor.Abort += AbortRuns;
        Editor.Rerun += result => run(result.Command, null);
        // D4: the caret's line names the sample state after it, which the host shows.
        Editor.CaretRested += (program, line) => { if (caret?.StateAt(program.File, line) is { } state) Safe.Raise(CaretState, state); };
        // The caret is the focus source: resting in a preview entry point stages its preview.
        Editor.Focused += (program, entry) =>
        {
            if (entry.Kind != ScriptKind.Preview || SafeMode || !Editor.Code.HasFocus() || (followed == entry.Command && demo.Preview.Pending != null) || Queue.Active.Any()) return;
            followed = entry.Command; run(entry.Command, null);
        };
        Editor.Edited += program => ProgramEdited(program, false);
        List.Opened += (program, line) => Open(program.Id, line);
        List.RunEntry += entry => run(entry.Command, null);
        List.BindEntry += entry => Capture(entry.Command);
        List.InstallAsked += Consent.Ask;
        List.Revoked += package => { Installed.Revoke(package.Id); Reload(); Say(ConsoleKind.Echo, $"revoked {package.Title}"); };
        Consent.Decided += (package, install) =>
        {
            if (!install) { Say(ConsoleKind.Echo, $"declined {package.Title}"); return; }
            if (Installed.Install(package)) { Reload(); Say(ConsoleKind.Echo, $"installed {package.Title}"); }
        };
        Bar.Entered += RunLine;
        presetButton = ChromeWidgets.Tool("", "Keymap preset: click for the next one. Your own bindings stay on top."); presetButton.Name = "KeymapPreset";
        presetButton.Pressed += () => { IReadOnlyList<string> all = Presets; SetPreset(all[(all.ToList().IndexOf(Preset) + 1) % all.Count]); };
        Button export = SessionWidgets.Named("keymap.export", "Export keys", "Export your own bindings as a keymap file", frame.Tokens, () => run("file.keymap.export", null)); export.Name = "KeymapExport";
        Button back = SessionWidgets.Named("keymap.defaults", "Default keys", "Drop your own bindings", frame.Tokens, () => run("keymap.defaults", null)); back.Name = "KeymapDefaults";
        Button restart = SessionWidgets.Named("scripts.restart", "Restart", "Restart scripts: load every program again", frame.Tokens, () => run("script.restart", null)); restart.Name = "ScriptsRestart";
        safeButton = SessionWidgets.Named("scripts.safe", "Safe mode", "Safe mode: scripts stay off, also at the next start", frame.Tokens, () => run("script.safe", null)); safeButton.Name = "SafeMode"; safeButton.ToggleMode = true;
        solvingButton = SessionWidgets.Named("lock", "Solving", "Solving session: a package prepares no preview", frame.Tokens, () => { Solving = !Solving; Apply(); }); solvingButton.Name = "SolvingSession"; solvingButton.ToggleMode = true;
        foreach (Button b in new[] { presetButton, export, back, restart, safeButton, solvingButton }) List.Tools.AddChild(b);
        inspect.Console.Entered += RunLine; EditorConsole.Entered += RunLine;
        inspect.Problems.Opened += p =>
        {
            Marked = p.Element; frame.Invalidate();
            if (programs.FirstOrDefault(x => x.File == p.Source) is { } program) Open(program.Id, p.Line);
        };
        // A commit or an undo dims the results computed before it and names what came between (ADR-D01.58).
        demo.Moves.Changed += () =>
        {
            string name = demo.Moves.Cursor > 0 && demo.Moves.Cursor <= demo.Moves.Entries.Count ? demo.Moves.Entries[demo.Moves.Cursor - 1].Name : "the first state";
            if (Results.StateChanged(name) > 0 && GodotObject.IsInstanceValid(List)) List.Refresh();
            Callable.From(Sources).CallDeferred();
        };
        Queue.Finished += item =>
        {
            if (tasks.Remove(item.Id, out int task)) feedback.Finish(task, true);
            RunEntry(item.Command, item.Echo);
        };
        Queue.Changed += () => { if (GodotObject.IsInstanceValid(List)) List.Refresh(); };
        // ADR-D03 D13: a mounted notebook shows each cell's run and result as they change.
        Queue.Changed += ShowNotebook; Results.Changed += ShowNotebook;
        // A cancelled task takes its run with it: Esc and a commit both cancel through the task list.
        feedback.Ended += task =>
        {
            if (task.State != TaskState.Cancelled) return;
            int[] runs = tasks.Where(t => t.Value == task.Id).Select(t => t.Key).ToArray();
            foreach (int id in runs) { tasks.Remove(id); Queue.Abort(i => i.Id == id); }
        };
        var clock = new Timer { WaitTime = .05, Autostart = true, Name = "ScriptRunClock" };
        clock.Timeout += () =>
        {
            Queue.Advance(clock.WaitTime);
            if (Queue.Items.FirstOrDefault(i => i.State == RunState.Running) is { } now && tasks.TryGetValue(now.Id, out int task)) feedback.Progress(task, now.Progress);
        };
        frame.AddChild(clock);
        Slots.Changed += ShowSlots; Mounts.Changed += () => { ApplyMounts(); if (GodotObject.IsInstanceValid(List)) List.Refresh(); };
        inspect.Inspector.Changed += () => { Targets(); Callable.From(Sources).CallDeferred(); };
        frame.SetContent("editor", Editor); frame.SetContent("scripts", List); frame.SetContent("canvas", Canvas); frame.SetContent(RingView, View);
        frame.Rebuilt += Refresh; frame.Recoloured += Refresh;
        ShowSlots(); Apply();
    }

    private IReadOnlyList<string> Words(string prefix) =>
        SixCsService.LineCompletions(prefix, programs.SelectMany(p => p.Entries).Select(e => e.Program + "." + e.Name).Concat(BuiltIns.Select(b => b.Id)));

    private string LabelOf(Binding b) => b.Label ?? registry.Commands[b.Command].Label;

    // The sample programs on file and the programs of the installed packages.
    private void Load()
    {
        programs.Clear();
        // D4: the caret's sample states; an unreadable or refused file leaves the caret without a state, and says why.
        try { caret = CaretStates.Parse(File.ReadAllText(Path.Combine(root, "tools/looklab/data/samples/caret-states.json"))); }
        catch (Exception error) when (error is IOException or FormatException or System.Text.Json.JsonException or UnauthorizedAccessException)
        {
            caret = null; Safe.Report(error);
        }
        foreach (string path in Directory.GetFiles(Path.Combine(root, "tools/looklab/data/samples"), "*.6cs").OrderBy(p => p, StringComparer.Ordinal))
            programs.Add(new ScriptProgram(Path.GetFileNameWithoutExtension(path), Path.GetFileName(path), File.ReadAllText(path).Replace("\r\n", "\n")));
        foreach (PackageManifest package in packages.Where(p => Installed.Installed.Contains(p.Id)))
            programs.Add(new ScriptProgram(Path.GetFileNameWithoutExtension(package.File), package.File, package.Source));
    }

    private PackageManifest? PackageOf(string program) => packages.FirstOrDefault(p => Path.GetFileNameWithoutExtension(p.File) == program);

    // The author class the host records for a program (ADR-D01.4 item 4): a sample program on file is the
    // solver's own, an installed package's program is another author's, and anything else is of unknown origin.
    // No shipped built-in tool runs in this lab; the gallery shows that frame.
    public AuthorClass AuthorOf(string? program)
    {
        if (program == null) return AuthorClass.Other;
        string name = program.EndsWith(".6cs", StringComparison.Ordinal) ? Path.GetFileNameWithoutExtension(program) : program.Split('.')[0];
        return ScriptMarks.Of(shipped: false, digestMatches: false, own: programs.Any(p => p.Id == name) && PackageOf(name) == null);
    }

    private void Reload()
    {
        Load(); Register(); Editor.SetPrograms(programs); List.Packages = packages.Select(p => (p, Installed.Installed.Contains(p.Id))).ToArray(); List.SetPrograms(programs);
        ShowSlots(); ApplyMounts();
    }

    // Restart scripts: every program is loaded again, the queue and the results are emptied.
    public void Restart()
    {
        foreach (int task in tasks.Values.ToArray()) feedback.Cancel(task);
        tasks.Clear(); cellRuns.Clear(); heldCells = null; Queue.Clear(); Results.Clear(); ran.Clear(); failed.Clear(); followed = null;
        Reload(); Say(ConsoleKind.Echo, $"restarted {programs.Count} programs");
    }

    public void SetSafeMode(bool on)
    {
        SafeMode = on;
        if (on) { AbortRuns(); }
        Apply(); ShowSlots(); ApplyMounts();
        frame.Say(on ? "Safe mode: scripts are off" : "Scripts are on", on);
    }

    private void Refresh()
    {
        Editor.Refresh(); List.Refresh(); Canvas.Repaint(); View.Repaint(); EditorConsole.Refresh();
        foreach (ScriptPanelHost host in frame.FindChildren("ScriptPanel_*", "", true, false).OfType<ScriptPanelHost>()) host.Refresh();
        ShowOverlay(); Sources();
    }

    // Every exported fn or command is a command row of its own, so the palette lists it and a key can be bound to it.
    private void Register()
    {
        foreach (ScriptProgram p in programs)
            foreach (ScriptEntry e in p.Entries)
                if (!registry.Commands.ContainsKey(e.Command))
                    registry.Add(new ChromeCommand(e.Command, $"{p.File}: {e.Name}", e.Kind == ScriptKind.View ? "view" : "query", new[] { "any" },
                        $"Entry point of {p.File}; a run ends in {(e.Kind == ScriptKind.Preview ? "a preview" : e.Kind == ScriptKind.View ? "a view or layout change" : "a read result")}, never a commit."));
    }

    public ScriptEntry? Find(string command) => programs.SelectMany(p => p.Entries).FirstOrDefault(e => e.Command == command);
    private static bool BuiltIn(string command) => BuiltIns.Any(b => b.Id == command);

    public string? Unavailable(string command)
    {
        if (BuiltIn(command)) return null;
        if (Find(command) is not { } entry) return "its program no longer exports it";
        if (SafeMode) return "safe mode is on";
        return Mounts.IsOn(entry.Program, MountKind.Palette) ? null : "its entries are switched off";
    }

    public void Open(string program, int line = 0)
    {
        if (!frame.Model.IsOpen("editor")) frame.Model.Drop("editor", FrameModel.Pair, DropZone.Right); else frame.Model.Activate("editor");
        Editor.Show(program, line);
    }

    private void Say(ConsoleKind kind, string text, string? notice = null)
    {
        feedback.Log(ConsoleRows.Write(kind, text));
        frame.Say(notice ?? text, kind is ConsoleKind.Error or ConsoleKind.Lock);
    }

    private void Fail(string text) => Say(ConsoleKind.Error, text);

    // ADR-D03 C20 (ADR-D03.6): on a frame that holds layout previews a program re-tiles nothing. Its layout is prepared
    // as a preview, by the whole value its change gives on a copy of the arrangement, and the solver applies it from
    // its chip. On Look Lab's own frame, which holds none, the run arranges the frame as it always did.
    private bool Prepared(string command, ScriptEntry entry, string name, Func<FrameModel, bool> change)
    {
        if (frame.Previews is not { } previews) return false;
        string id = entry.Program + "." + entry.Name;
        string? refused = previews.Prepare(id, name, entry.Program + ".6cs", change);
        if (refused == null) Say(ConsoleKind.Echo, id + ": a layout is prepared", LayoutPreviews.PreparedLine(previews.Current!));
        else if (refused == LayoutPreviews.Same) Say(ConsoleKind.Echo, id + ": " + refused, name + ": " + refused);
        else { failed.Add(command); Fail(id + ": " + refused); }
        return true;
    }

    private void Result(ScriptEntry entry, string value, string? notice = null)
    {
        Results.Set(entry, value); LastResult = $"{entry.Program}.{entry.Name}({Argument(entry)}) = {value}";
        Say(ConsoleKind.Result, LastResult, notice ?? $"{entry.Name} = {value}");
    }

    private string Argument(ScriptEntry entry) => programs.First(p => p.Id == entry.Program).Source.Split('\n')[entry.Line - 1].Contains("ring: Nat") ? tuner["ring"] : "";

    // The .6cs line a command-layer action is echoed as in the console log (ADR-D01.57). K2 P0 (R5 of ADR-D03's
    // acceptance): the echo says that a call ran, so a program's entry is echoed when its run starts (RunEntry), not here.
    public void Echo(string command, string? argument)
    {
        if (quiet || command is "command.find" or "help.open" or "transient.close" or PaletteSelection.ShowAllRow || command.StartsWith("radial.", StringComparison.Ordinal)) return;
        if (command.StartsWith("script.", StringComparison.Ordinal) && !BuiltIn(command)) return;
        feedback.Log(argument == null ? command + "();" : $"{command}(\"{argument}\");");
    }

    // A program's text changed, in the editor or in a notebook cell: its entry points, its problems and what its
    // declarations mount follow. Nothing is run. While a notebook cell is typed in, the script slots are not drawn
    // again under the caret: what the declarations mount follows when the cell is left (NotebookLeft).
    private void ProgramEdited(ScriptProgram program, bool typing)
    {
        programs[programs.FindIndex(p => p.Id == program.Id)] = program;
        Register(); List.SetPrograms(programs);
        feedback.ClearSource(program.File);
        foreach (ScriptDiagnostic d in SixCsService.Diagnose(program.Source)) feedback.Report(d.Severity, d.Text, program.File, d.Line);
        string now = string.Join(" ", programs.SelectMany(x => x.Entries).Select(x => x.Command));
        if (now != exported && !typing) { exported = now; ShowSlots(); ApplyMounts(); }
        else ShowNotebook();
    }

    // ADR-D03 D13: a module's cells. The notebook's module keeps the cells it holds while one of them is typed in,
    // for as long as its text is the one they were held for.
    private IReadOnlyList<NotebookCell> CellsOf(ScriptProgram module)
    {
        if (module.Id != NotebookModule) return Notebook.Cells(module);
        if (heldCells == null || heldSource != module.Source) { heldCells = Notebook.Cells(module); heldSource = module.Source; }
        return heldCells;
    }

    // The notebook's cells as the column shows them: each with its key, a run that waits or failed, the result of
    // its last run and that result's note.
    private IReadOnlyList<NotebookShown> NotebookCells(ScriptProgram module) => CellsOf(module).Select(cell =>
    {
        string? command = cell.Entry?.Command; ScriptResult? result = command == null ? null : Results.Of(command);
        string? state = command == null ? null : Queue.Active.Any(item => item.Command == command) ? "pending" : failed.Contains(command) ? "failed" : null;
        string keys = command == null ? "" : Keys.KeysFor(command, null);
        return new NotebookShown(cell, keys.Length > 0 ? keys : null, state, result?.Text, result == null ? null : Notebook.Note(cellRuns.EditedSince(cell), result.Since));
    }).ToArray();

    // The notebook's panel, if a slot shows it, takes the module's cells as they are now: its column shows them in
    // place, and the panel keeps them for the next time it is drawn (a new target, a theme).
    private void ShowNotebook()
    {
        if (notebookHost == null || !GodotObject.IsInstanceValid(notebookHost)) return;
        ScriptPanelSpec? spec = Spec(NotebookPanel);
        notebookHost.Take(spec);
        if (spec?.Widgets.OfType<NotebookWidget>().FirstOrDefault() is { } widget && notebookHost.FindChild(NotebookColumn.ColumnName, true, false) is NotebookColumn column) column.Show(widget.Cells);
    }

    // The cell typed in was left: the module is split into its cells again, and what its declarations mount follows.
    private void NotebookLeft()
    {
        heldCells = null;
        string now = string.Join(" ", programs.SelectMany(x => x.Entries).Select(x => x.Command));
        if (now != exported) { exported = now; ShowSlots(); ApplyMounts(); }
        else ShowNotebook();
    }

    // ADR-D03 D13: a use of the notebook's widget. Run goes through the host's run, as a key or the palette would
    // send it. An edit replaces the cell's region of its module, which the editor takes, and runs nothing.
    private void NotebookUsed(string value)
    {
        if (programs.FirstOrDefault(p => p.Id == NotebookModule) is not { } module) return;
        (string verb, int at, string? text) = Notebook.Read(value);
        if (verb == Notebook.LeaveVerb) { NotebookLeft(); return; }
        IReadOnlyList<NotebookCell> cells = CellsOf(module);
        if (at < 0 || at >= cells.Count) return;
        NotebookCell cell = cells[at];
        if (verb == Notebook.RunVerb)
        {
            if (cell.Entry is { } entry) run(entry.Command, null);
            return;
        }
        if (verb != Notebook.EditVerb || text == null || text == cell.Text || Notebook.Edit(module.Source, cell, text) is not { } source) return;
        ScriptProgram edited = module with { Source = source };
        heldCells = Notebook.Held(cells, at, text); heldSource = source;
        Editor.Take(edited);
        ProgramEdited(edited, true);
    }

    // Every run goes through the visible queue; the lab's own script commands act at once. The run takes the echo of its call
    // with it to its turn; a typed line's run has none, because the console holds the line as it was typed.
    public void Start(string command, string? argument = null)
    {
        switch (command)
        {
            case "script.restart": Restart(); return;
            case "script.safe": SetSafeMode(!SafeMode); return;
            case "script.abort": AbortRuns(); return;
            case "script.faults": Editor.ToggleFaults(); return;
            case "script.unused": int n = Editor.SelectUnused(); frame.Say(n == 0 ? "Every definition is used" : $"{n} unused selected"); return;
            case "script.reference": Editor.InsertReference(SixCsService.Reference("cell", "117")); return;
            case "script.bar": Bar.Ask($"{inspect.Inspector.SelectionCount} {inspect.Inspector.SelectionKind}"); return;
        }
        if (Find(command) is not { } entry) { Fail(command + ": its program no longer exports it"); return; }
        // K2 P0 (R5): refused where it is asked, so that the caller and the command bar have the answer at once.
        if (Refused(command, entry)) return;
        (int first, int last) = SixCsService.Region(programs.First(p => p.Id == entry.Program).Source, entry.Line);
        // ADR-D03 D13: the notebook cell's text at this run, so a later edit of the cell is said on its result.
        if (entry.Program == NotebookModule && CellsOf(programs.First(p => p.Id == entry.Program)).FirstOrDefault(c => c.Entry?.Command == command) is { } cell) cellRuns.Ran(cell);
        RunItem item = Queue.Enqueue(entry, first, last, quiet ? null : CallLine.Echo(entry.Program + "." + entry.Name, argument)); failed.Remove(command);
        tasks[item.Id] = feedback.Start($"{entry.Program}.{entry.Name}", "script", entry.Kind != ScriptKind.View).Id;
    }

    // ADR-D03 D7 (ADR-D03.54): a stopped run asked again from its Tasks row goes through the host's run, as a key or the
    // palette would send it, and joins the visible queue as a new run.
    public void Rerun(TaskItem task)
    {
        ScriptEntry? entry = programs.SelectMany(p => p.Entries).FirstOrDefault(e => $"{e.Program}.{e.Name}" == task.Name);
        if (entry == null) { Fail(task.Name + ": its program no longer exports it"); return; }
        run(entry.Command, null);
    }

    // Runs what waits to its end at once: the checks use it instead of waiting.
    public void Drain() { for (int i = 0; i < 1000 && Queue.Active.Any(); i++) Queue.Advance(RunQueue.Cost); }

    public void AbortRuns()
    {
        foreach (RunItem item in Queue.Active.ToArray()) if (tasks.Remove(item.Id, out int task)) feedback.Cancel(task);
        int count = Queue.Abort();
        if (count > 0) Say(ConsoleKind.Echo, $"aborted {count} run(s)");
    }

    // Refuses an entry that the package policy refuses now (PackageStore.PreviewRefusal), as a refused preview with its
    // reason, and says whether it did. A program of the solver's own is never refused here.
    private bool Refused(string command, ScriptEntry entry)
    {
        if (PackageOf(entry.Program) is not { } package || PackageStore.PreviewRefusal(package, entry.Kind, Solving) is not { } refusal) return false;
        failed.Add(command); demo.Refuse($"{entry.Program}.{entry.Name}(ring {tuner["ring"]})", package.File, refusal);
        Say(ConsoleKind.Lock, refusal); List.Refresh(); return true;
    }

    public void RunEntry(string command, string? echo = null)
    {
        if (Find(command) is not { } entry) { Fail(command + ": its program no longer exports it"); return; }
        ran.Add(command);
        // Asked again when the run's turn comes: a solving session may have begun since it joined the queue. The call is echoed
        // only here, after the answer and before the run's own lines.
        if (Refused(command, entry)) return;
        if (echo != null) feedback.Log(echo);
        switch (command)
        {
            case "script.sweep.ring":
                demo.Stage(1); Say(ConsoleKind.Echo, "sweep.ring: preview of 12 moves staged", "Preview staged · 12 moves"); break;
            case "script.sweep.reach":
                Result(entry, "record { cells: 30, orbits: 5, stickers: 12990 }"); break;
            case "script.census.orbits":
                frame.Model.ShowDock(DockSide.Right, SlotId(Slots.Mount(CensusPanel)));
                Result(entry, "record { cells: 600, faces: 1200, edges: 720, vertices: 120 }", "Census panel mounted"); break;
            case "script.census.fibres":
                Canvas.Show(Fibres(), "census.fibres", AuthorOf("census"));
                if (!frame.Model.IsOpen("canvas")) frame.Model.Drop("canvas", FrameModel.Pair, DropZone.Bottom); else frame.Model.Activate("canvas");
                Result(entry, "12", "12 fibres drawn"); break;
            case "script.layout.side_by_side":
                if (Prepared(command, entry, "Side by side", model => model.SetPairArrangement("side", .5))) break;
                demo.LayoutRun("Script: side by side", () => frame.Model.SetPairArrangement("side", .5)); frame.Say("Side by side"); break;
            case "script.layout.stacked":
                if (Prepared(command, entry, "Stacked", model => model.SetPairArrangement("stacked", .5))) break;
                demo.LayoutRun("Script: stacked", () => frame.Model.SetPairArrangement("stacked", .5)); frame.Say("Stacked"); break;
            case "script.layout.studio":
                // C20: a layout preview holds the arrangement alone; the run's density and key steps are not part of it.
                if (Prepared(command, entry, "Studio", model => model.SetPairArrangement("stacked", .6))) break;
                // Layout, density and a key in one run: one step of the layout history.
                demo.LayoutRun("Script: studio", () =>
                {
                    quiet = true;
                    try { frame.Model.SetPairArrangement("stacked", .6); run("density.preset.set", null); Bind("F10", "script.layout.side_by_side"); }
                    finally { quiet = false; }
                });
                frame.Say("Studio layout · F10 returns"); break;
            case LocalPlans.OrbitStudyRow:
                // ADR-D03.15 (C11): the sample plan of the working orbit, set through the plan's own model. The .6cs
                // binding for Local plans is K2's.
                if (Plans is not { } plans || workingOrbit == null) { frame.Say("orbit_plan: this host shapes no Local plan", true); break; }
                LocalPreset study = LocalPlans.OrbitStudy(workingOrbit());
                if (plans.Set(study) is { } refused) { failed.Add(command); Fail("layout.orbit_plan: " + refused); break; }
                frame.Say($"Local plan {study.Name}: {study.Words()}"); break;
            case "script.mounts.neighbours":
                Result(entry, "set of 12 cells"); break;
            case "script.mounts.facts":
                Result(entry, $"record {{ cells: {inspect.Inspector.SelectionCount}, rings: 1 }}", "Inspector section added"); ApplyMounts();
                frame.Model.ShowDock(DockSide.Right, "inspector"); break;
            case "script.mounts.tuner":
                if (Mounts.IsOn("mounts", MountKind.Panel)) frame.Model.ShowDock(DockSide.Right, SlotId(Slots.Mount(TunerPanel)));
                Result(entry, tuner["ring"], "Tuner panel mounted"); break;
            case "script.mounts.ring_view":
                ApplyMounts(); frame.Say("Script view opened"); break;
            case "script.mounts.annotate_ring":
                Result(entry, "30", "Ring marked in both views"); ApplyMounts(); break;
            default:
                // An entry point without a sample of its own: a read gives a plain result, a preview the next sample.
                if (entry.Kind == ScriptKind.Read) Result(entry, "ok");
                else if (entry.Kind == ScriptKind.Preview) { demo.Stage(); Say(ConsoleKind.Echo, $"{entry.Program}.{entry.Name}: preview staged", "Preview staged"); }
                else frame.Say(entry.Name + ": nothing to change");
                break;
        }
        List.Refresh();
    }

    // The mounts follow their switches: a part shows when its entry point has run and its mount is on.
    private void ApplyMounts()
    {
        if (!GodotObject.IsInstanceValid(frame)) return;
        bool Shown(string entry, MountKind kind) => !SafeMode && ran.Contains("script.mounts." + entry) && Find("script.mounts." + entry) != null && Mounts.IsOn("mounts", kind);
        // Inspector section.
        if (facts != null && GodotObject.IsInstanceValid(facts)) { ChromeWidgets.Detach(facts); facts.QueueFree(); }
        facts = null;
        if (Shown("facts", MountKind.Inspector))
        {
            facts = new ScriptPanelHost(FactsPanel, Spec(FactsPanel), () => frame.Tokens, false, AuthorOf(Spec(FactsPanel)?.Program)); inspect.InspectorColumn.AddChild(facts); Targets();
        }
        // Docked panel.
        if (!Mounts.IsOn("mounts", MountKind.Panel) && Slots.SlotOf(TunerPanel) >= 0) Slots.Unmount(TunerPanel);
        // Free view.
        bool view = Shown("ring_view", MountKind.View);
        if (view)
        {
            View.Show(RingCensus(), "mounts.ring_view", AuthorOf("mounts"));
            if (!frame.Model.IsOpen(RingView)) frame.Model.Drop(RingView, FrameModel.Pair, DropZone.Bottom); else frame.Model.Activate(RingView);
        }
        else if (frame.Model.IsOpen(RingView)) frame.Model.Close(RingView);
        frame.Invalidate();
    }

    public bool Annotated => !SafeMode && ran.Contains("script.mounts.annotate_ring") && Find("script.mounts.annotate_ring") != null && Mounts.IsOn("mounts", MountKind.Overlay);

    // ADR-D03.15 (C11): a Local plan is the whole of what a script shapes in Local. The host hands the scripts Local's
    // focus layers and the working orbit's name; `changed` draws the views' marks again. A host that does not, has no
    // plan, and the sample entry says so.
    public LocalPlans? Plans { get; private set; }
    private Func<string>? workingOrbit;
    public void ShapeLocal(FocusLayers local, Func<string> orbit, Action changed)
    {
        Plans = new LocalPlans(local); workingOrbit = orbit;
        Plans.Changed += changed;
    }

    // The plan's mark on Local's frame; none under the default plan.
    public IEnumerable<(string Glyph, string Text, string Colour, string Tip)> LocalMarks()
    {
        if (Plans?.Mark is { } mark) yield return (mark.Glyph, mark.Text, mark.Colour, mark.Tip);
    }

    // The marks the frame of each main view shows for the scripts: the annotation and the element of a problem row.
    public IEnumerable<(string Glyph, string Text, string Colour, string Tip)> ViewMarks()
    {
        if (Annotated) yield return ("script.mark", "ring " + tuner["ring"], tuner["tint"], "Marked by mounts.6cs");
        if (Marked != null) yield return ("severity.warning", Marked, "severity.warning", "The element of the chosen problem");
    }

    // The overlay annotation: a display-only drawing over both views with a legend that leads to its line. D02-CU-03:
    // each view's drawing lies in that view's drawn opening, in its normalised coordinates, clipped there: never over
    // the controls below Local's opening, and gone while that opening is closed.
    // D4 (D03-E-02, part): a real pick on a cell that a script output marks reveals the output's line in the editor,
    // without taking focus (Reveal moves the caret and flashes the region; it never grabs focus).
    public void Picked(int? cell)
    {
        if (Outputs.At(cell) is { } command && Find(command) is { } entry) Editor.Reveal(entry);
    }

    private void ShowOverlay()
    {
        // The ring annotation marks the cell its legend references (the sample's one output with cells).
        if (Annotated) Outputs.Mark(RingOutput, new[] { int.Parse(RingCell, CultureInfo.InvariantCulture) }); else Outputs.Clear(RingOutput);
        foreach (ViewFrame view in new[] { frame.Global, frame.Local })
        {
            if (view.Slot.FindChild("ScriptOverlay", false, false) is { } old) { view.Slot.RemoveChild(old); old.QueueFree(); }
            if (!Annotated) continue;
            var layer = new AnnotationLayer(frame, view); view.Slot.AddChild(layer); layer.SetAnchorsAndOffsetsPreset(Control.LayoutPreset.FullRect);
            Control overlay = layer.Area;
            var surface = new CanvasSurface(() => frame.Tokens, true); overlay.AddChild(surface); surface.SetAnchorsAndOffsetsPreset(Control.LayoutPreset.FullRect);
            var marks = new List<CanvasMark> { new("circle", .5, .5, .31, 0, tuner["tint"]) };
            for (int i = 0; i < 30; i++) marks.Add(new CanvasMark("dot", .5 + .31 * Math.Cos(i * Math.Tau / 30), .5 + .31 * Math.Sin(i * Math.Tau / 30), .006, 0, tuner["tint"]));
            surface.Show(marks);
            var legend = new PanelContainer { Name = "ScriptLegend" }; ScriptFrames.Apply(legend, AuthorOf("mounts")); overlay.AddChild(legend);
            legend.Position = new Vector2(frame.Tokens.Px("space.2"), frame.Tokens.Px("control.height") + 3 * frame.Tokens.Px("space.2"));
            Button reveal = SessionWidgets.Tool("script.mark", "Drawn by mounts.6cs, a schematic mark in this view's opening: show its line. Drag it into the editor for a reference.", frame.Tokens,
                () => { if (Find("script.mounts.annotate_ring") is { } entry) { Open(entry.Program, entry.Line); Editor.Reveal(entry); } }, "ring " + tuner["ring"]);
            ScriptDrag.Source(reveal, () => SixCsService.Reference("cell", RingCell)); legend.AddChild(reveal);
        }
    }

    // History rows and inspector facts can be dragged into the editor as typed references.
    private void Sources()
    {
        if (!GodotObject.IsInstanceValid(frame) || !GodotObject.IsInstanceValid(demo.History.List)) return;
        foreach (Control row in demo.History.List.GetChildren().OfType<Control>().Where(r => r.HasMeta("entry")))
        {
            string id = row.GetMeta("entry").AsString(); ScriptDrag.Source(row, () => SixCsService.Reference("history", id));
        }
        foreach (ValueField field in inspect.Panel.Fields.Where(f => GodotObject.IsInstanceValid(f) && f.Field.IsFact))
        {
            string id = field.Field.Id; ScriptDrag.Source(field.Value, () => SixCsService.Reference("fact", id));
        }
    }

    // A script panel's target is the selection, unless the panel is pinned.
    private void Targets()
    {
        if (!GodotObject.IsInstanceValid(frame)) return;
        string target = $"{inspect.Inspector.SelectionCount} {inspect.Inspector.SelectionKind}";
        foreach (ScriptPanelHost host in frame.FindChildren("ScriptPanel_*", "", true, false).OfType<ScriptPanelHost>()) host.SetTarget(target);
        if (facts != null && GodotObject.IsInstanceValid(facts)) facts.SetTarget(target);
    }

    // The radial menu of a view with the context action of the sample program, when its mount is on.
    public RadialMenu WithContext(RadialMenu menu) =>
        !SafeMode && Find("script.mounts.neighbours") != null && Mounts.IsOn("mounts", MountKind.Context) && menu.Entries.Count < 8
            ? new RadialMenu(menu.Id, menu.Label, menu.Entries.Append(new RadialEntry("script.mounts.neighbours", null, "Neighbours")).ToArray()) : menu;

    // A typed line of the console, the command bar or the palette's typed mode: an entry point or a command id. It never commits.
    public void RunLine(string text)
    {
        string line = text.Trim().TrimStart('>').Trim().TrimEnd(';').Trim();
        if (line.Length == 0) return;
        Lines.Add(line); feedback.Log(ConsoleRows.Write(ConsoleKind.Typed, line));
        if (CommitPaths.TypedRefusal(line) is { } never) { Say(ConsoleKind.Lock, never); return; }
        // Whatever the line runs knows it came from a typed line, so nothing it runs writes the move history:
        // in Direct a typed twist is staged, not committed (ADR-D01.58).
        quiet = true; demo.Surface = InputSurface.TypedLine;
        try
        {
            Match call = Regex.Match(line, @"^(?:preview\s+|run\s+)?([a-z_][a-z0-9_]*)\.([a-z_][a-z0-9_]*)\s*(?:\(.*\))?$");
            string[] parts = line.Split(' ', 2);
            if (call.Success && Find($"script.{call.Groups[1].Value}.{call.Groups[2].Value}") is { } entry) run(entry.Command, null);
            // ADR-D03 D6 (ADR-D03.52): a typed line reads a call as the palette does: the echoed form with its brackets
            // and quotes, or bare words; several arguments are joined as the row's handler takes them.
            else if (CallLine.Read(line, registry) is { } typed) run(typed.Command, typed.Argument);
            else if (registry.Commands.ContainsKey(parts[0])) run(parts[0], parts.Length > 1 ? parts[1].Trim() : null);
            else Fail($"unknown word `{parts[0]}`");
        }
        finally { quiet = false; demo.Surface = InputSurface.Key; }
    }

    // The next key pressed becomes the binding of the command; Esc leaves it.
    public void Capture(string command)
    {
        List.SetBinding(command); frame.Say("Press the key to bind · Esc leaves");
        frame.KeyCapture = key =>
        {
            List.SetBinding(null);
            if (key != "Escape") Bind(key, command);
        };
    }

    public bool Bind(string key, string command)
    {
        // A run key and the commit key never share a key in one context (ADR-D01.58).
        if (KeyRules.Runs(command) && Keys.Bindings.Any(b => b.Key == key && KeyRules.Commits(b.Command))) { Say(ConsoleKind.Lock, $"{key} is the commit key. A run never shares it."); return false; }
        Binding? old = KeyRules.Conflict(Keys, key, Keymap.Global, command);
        Overrides.Bind(key, Keymap.Global, command); Apply();
        frame.Say($"{key} runs {registry.Commands[command].Label}" + (old != null ? $" · it ran {LabelOf(old)}" : ""), old != null);
        return true;
    }

    public void SetPreset(string preset)
    {
        if (preset != DefaultPreset && !presets.ContainsKey(preset)) { Fail("No keymap preset is named " + preset); return; }
        // ADR-D01.74: the line names each key the change gave another meaning.
        Keymap before = Keys; Preset = preset; Apply();
        frame.Say(KeyMapModel.Said(preset + (Overrides.Bindings.Count > 0 ? " with your bindings" : ""), KeyMapModel.Changes(before, Keys, registry)));
    }

    // Drops the own bindings and the own radial menu edits, and goes back to the default key set. The line names each.
    // A host with a layout history runs it as one step (SampleMount), so an undo puts all three back.
    public void Defaults()
    {
        Keymap before = Keys; int radials = Overrides.Radials.Count; Overrides.Clear(); Preset = DefaultPreset; Apply();
        frame.Say("Own bindings dropped · " + (radials > 0 ? SettingsList.Count(radials, "radial menu") + " as shipped · " : "")
            + KeyMapModel.Said(DefaultPreset, KeyMapModel.Changes(before, Keys, registry)));
    }

    // ADR-D03.49 (A17): radial.edit on the keys in force. The edited menu joins the own overrides, which the keymap
    // file (Export, Store) and so the layout state carry. Returns why not, or null with what was done in `said`.
    public string? RadialEditReason(string? argument) => RadialEdits.Apply(Keys, registry, argument, out _, out _);
    public string? EditRadial(string? argument, out string said)
    {
        string? why = RadialEdits.Apply(Keys, registry, argument, out RadialMenu? edited, out said);
        if (why == null) { Overrides.SetRadial(edited!); Apply(); }
        return why;
    }

    public void Export()
    {
        Directory.CreateDirectory(Path.GetDirectoryName(exportPath)!); File.WriteAllText(exportPath, Overrides.ToJson());
        frame.Say($"Exported {Overrides.Bindings.Count} own bindings");
    }

    private Keymap Base() => Preset == DefaultPreset ? defaults : Keymap.Parse(presets[Preset], registry, defaults);

    private void Apply()
    {
        Keys = Overrides.Over(Base(), registry); keysChanged(Keys);
        presetButton.Text = Preset; safeButton.SetPressedNoSignal(SafeMode); solvingButton.SetPressedNoSignal(Solving);
        List.Packages = packages.Select(p => (p, Installed.Installed.Contains(p.Id))).ToArray(); List.Refresh();
    }

    public string Store() => Preset + "\n" + Overrides.ToJson();

    public void Restore(string stored)
    {
        int cut = stored.IndexOf('\n');
        if (cut < 0) return;
        string preset = stored.Substring(0, cut);
        if (preset != DefaultPreset && !presets.ContainsKey(preset)) return;
        try { Preset = preset; Overrides = KeymapOverrides.Parse(stored.Substring(cut + 1), registry, Base()); }
        catch (FormatException) { Preset = DefaultPreset; Overrides = new KeymapOverrides(); }
        Apply();
    }

    // What a restart keeps of the scripts: safe mode, the mount switches, the installed packages, the session kind.
    public string StoreState() => string.Join("|", SafeMode ? "safe" : "on", Mounts.Store(), Installed.Store(), Solving ? "solving" : "practice");

    public void RestoreState(string stored)
    {
        string[] parts = stored.Split('|');
        if (parts.Length != 4) return;
        SafeMode = parts[0] == "safe"; Mounts.Restore(parts[1]); Installed.Restore(parts[2]); Solving = parts[3] != "practice";
        Reload(); Apply();
    }

    // ADR-D03 B13 (ADR-D01.76; ADR-D01.30): the built-in tools' panels. A shipped tool mounts as a program's panel
    // does, by panel.mount with its id. The solving surface's host gives each panel's spec and takes its widgets'
    // words; a panel it does not name is a program's.
    private Func<string, ScriptPanelSpec?>? toolSpec;
    private Action<string, string, string>? toolUsed;
    private readonly Dictionary<string, ScriptPanelHost> toolHosts = new(StringComparer.Ordinal);
    public void HostTools(Func<string, ScriptPanelSpec?> spec, Action<string, string, string> used) { toolSpec = spec; toolUsed = used; }

    // A tool's panel is drawn again where it is mounted: its read follows the state and the Library. No other
    // panel is drawn again.
    public void ToolChanged(string panel)
    {
        if (!toolHosts.TryGetValue(panel, out ScriptPanelHost? host) || !GodotObject.IsInstanceValid(host)) return;
        host.Take(Spec(panel)); host.Refresh();
    }

    public bool Mount(string panel)
    {
        frame.Model.ShowDock(DockSide.Right, SlotId(Slots.Mount(panel)));
        return true;
    }

    private double Ring => double.Parse(tuner["ring"], CultureInfo.InvariantCulture);

    private ScriptPanelSpec? Spec(string id)
    {
        if (toolSpec?.Invoke(id) is { } tool) return tool;
        if (id == CensusPanel && Find("script.census.orbits") != null)
            return new ScriptPanelSpec(id, "Element census", "census.6cs",
                new (string, string)[] { ("Cells", "600"), ("Sticker slots per cell", "433"), ("Sticker slots", "259,800"), ("Legal generators", "1,200") },
                new (string, double)[] { ("vertices", 120), ("cells", 600), ("edges", 720), ("faces", 1200) });
        if (id == TunerPanel && Find("script.mounts.tuner") != null)
        {
            int ring = (int)Ring;
            var heat = Enumerable.Range(0, 30).Select(i => ((i + 1).ToString(), 3.0 + (i * 7 + ring * 3) % 5)).ToArray();
            return new ScriptPanelSpec(id, "Ring tuner", "mounts.6cs", Array.Empty<(string, string)>(), Array.Empty<(string, double)>())
            {
                Widgets = new PanelWidget[]
                {
                    new NumberWidget("ring", "Ring", 0, 19, 1, ring),
                    new ChoiceWidget("mode", "Sweep", new[] { "one axis", "two axes", "all axes" }, int.Parse(tuner["mode"], CultureInfo.InvariantCulture)),
                    new SwitchWidget("mirror", "Mirror", tuner["mirror"] == "on"),
                    new ReferenceWidget("anchor", "Anchor", "cell", tuner["anchor"]),
                    new TokenWidget("tint", "Mark", Tints, tuner["tint"]),
                    new TableWidget("reach", "", new[] { "Reach", "count" }, new IReadOnlyList<string>[] { new[] { "cells", "30" }, new[] { "orbits", "5" }, new[] { "sticker slots", "12,990" } }),
                    new TreeWidget("orbits", "", new (int, string, string)[] { (0, "ring " + ring, "30"), (1, "sample orbit 1", "6"), (1, "sample orbit 2", "12"), (1, "sample orbit 3", "12") }),
                    new ChartWidget("by-orbit", "Cells by orbit", "bars", new (string, double)[] { ("1", 6), ("2", 12), ("3", 12), ("4", 0), ("5", 0) }, tuner["tint"]),
                    new ChartWidget("by-depth", "Reach by depth", "line", Enumerable.Range(1, 6).Select(d => (d.ToString(), (double)Math.Min(600, 30 * d * d - ring))).ToArray(), tuner["tint"]),
                    new ChartWidget("around", "Stickers moved around the ring", "heat", heat, tuner["tint"]),
                    new CanvasWidget("diagram", "", RingCensus()),
                },
            };
        }
        if (id == NotebookPanel && programs.FirstOrDefault(p => p.Id == NotebookModule) is { } module)
            return new ScriptPanelSpec(id, "Census notebook", module.File, Array.Empty<(string, string)>(), Array.Empty<(string, double)>())
            {
                Widgets = new PanelWidget[] { new NotebookWidget("cells", "", NotebookCells(module)) },
            };
        if (id == FactsPanel && Find("script.mounts.facts") != null)
            return new ScriptPanelSpec(id, "Selection rings", "mounts.6cs", new (string, string)[] { ("Cells", inspect.Inspector.SelectionCount.ToString()), ("Rings", "1"), ("Orbits", "5") }, Array.Empty<(string, double)>())
            {
                Widgets = new PanelWidget[] { new ChartWidget("around", "", "heat", Enumerable.Range(0, 30).Select(i => ((i + 1).ToString(), 1.0 + (i * 5) % 7)).ToArray()) },
            };
        return null;
    }

    private void Edit(string panel, string widget, string value)
    {
        if (panel == NotebookPanel) { NotebookUsed(value); return; }
        if (toolSpec?.Invoke(panel) != null) { toolUsed?.Invoke(panel, widget, value); ToolChanged(panel); return; }
        if (panel != TunerPanel || !tuner.ContainsKey(widget)) return;
        tuner[widget] = widget == "anchor" ? "cell " + (117 + 13 * (int.Parse(tuner["anchor"].Substring(5), CultureInfo.InvariantCulture) - 104) % 600 % 483 + 0) : value;
        ShowSlots(); if (ran.Contains("script.mounts.ring_view")) ApplyMounts(); else frame.Invalidate();
    }

    private void ShowSlots()
    {
        if (!GodotObject.IsInstanceValid(frame)) return;
        notebookHost = null; toolHosts.Clear();
        for (int i = 0; i < SlotTabs.Count; i++)
        {
            string? id = Slots.Shown(i);
            if (id == null || SafeMode) { frame.SetContent(SlotId(i), ChromeWidgets.Empty(SafeMode ? "scripts.safe" : i == 0 ? "panel.slot1" : "panel.slot2", SafeMode ? "Safe mode" : "Empty panel slot")); continue; }
            var column = new VBoxContainer(); column.AddThemeConstantOverride("separation", 0);
            if (Slots.Tabs(i).Count > 1)
            {
                // Two slots, then tabs inside them.
                var tabs = new HBoxContainer { Name = "SlotTabs" }; column.AddChild(tabs);
                foreach (string panel in Slots.Tabs(i))
                {
                    string name = panel; Button tab = ChromeWidgets.Tool(Spec(name)?.Title ?? name, name, true, "TabButton"); tab.SetPressedNoSignal(name == id); tab.ClipText = true; tab.SizeFlagsHorizontal = Control.SizeFlags.ExpandFill;
                    tab.Pressed += () => Slots.Mount(name); tabs.AddChild(tab);
                }
            }
            bool builtIn = toolSpec?.Invoke(id) != null;
            var host = new ScriptPanelHost(id, Spec(id), () => frame.Tokens, true, builtIn ? AuthorClass.BuiltIn : AuthorOf(Spec(id)?.Program)) { SizeFlagsVertical = Control.SizeFlags.ExpandFill }; host.Unmount += panel => run("panel.unmount", panel);
            host.Edited += (widget, value) => Edit(id, widget, value);
            if (id == NotebookPanel) notebookHost = host;
            if (builtIn) toolHosts[id] = host;
            var scroll = new ScrollContainer { SizeFlagsVertical = Control.SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled }; scroll.AddChild(host); host.SizeFlagsHorizontal = Control.SizeFlags.ExpandFill;
            column.AddChild(scroll); frame.SetContent(SlotId(i), column);
        }
        Targets();
    }

    // The census of one ring: its thirty cells in a ring, each with a bar and every fifth with its count.
    private IReadOnlyList<CanvasMark> RingCensus()
    {
        int ring = (int)Ring; string tint = tuner["tint"];
        var marks = new List<CanvasMark> { new("circle", .5, .5, .3, 0, "border.strong"), new("text", .41, .5, 0, 0, "text", $"ring {ring}"), new("text", .41, .56, 0, 0, "text.dim", "30 cells") };
        for (int i = 0; i < 30; i++)
        {
            double a = i * Math.Tau / 30 - Math.PI / 2; int count = 3 + (i / 5 + i * 2 + ring) % 5; double far = .3 + .022 * count;
            marks.Add(new CanvasMark("line", .5 + .3 * Math.Cos(a), .5 + .3 * Math.Sin(a), .5 + far * Math.Cos(a), .5 + far * Math.Sin(a), tint));
            marks.Add(new CanvasMark("dot", .5 + .3 * Math.Cos(a), .5 + .3 * Math.Sin(a), .011, 0, i % 5 == 0 ? "accent.strong" : tint));
            if (i % 5 == 0) marks.Add(new CanvasMark("text", .5 + .47 * Math.Cos(a) - .012, .5 + .47 * Math.Sin(a) + .012, 0, 0, "text", count.ToString()));
        }
        return marks;
    }

    // The twelve Hopf fibres of the 120 vertices sit over the corners of an icosahedron: seen along a fivefold
    // axis, two pentagons and the two poles at the centre.
    private static IReadOnlyList<CanvasMark> Fibres()
    {
        var marks = new List<CanvasMark> { new("circle", .5, .5, .42, 0, "border.strong"), new("dot", .5, .5, .022, 0, "accent.strong"), new("text", .53, .49, 0, 0, "text.dim", "2 poles") };
        for (int ring = 0; ring < 2; ring++)
        {
            double radius = ring == 0 ? .2 : .36, turn = ring * Math.PI / 5;
            for (int i = 0; i < 5; i++)
            {
                double a = turn + i * Math.Tau / 5 - Math.PI / 2, b = turn + (i + 1) * Math.Tau / 5 - Math.PI / 2;
                marks.Add(new CanvasMark("line", .5 + radius * Math.Cos(a), .5 + radius * Math.Sin(a), .5 + radius * Math.Cos(b), .5 + radius * Math.Sin(b), ring == 0 ? "state.preview" : "script.frame"));
                marks.Add(new CanvasMark("dot", .5 + radius * Math.Cos(a), .5 + radius * Math.Sin(a), .018, 0, "accent.strong"));
            }
        }
        marks.Add(new CanvasMark("text", .08, .97, 0, 0, "text", "12 fibres × 10 vertices = 120"));
        return marks;
    }
}

// D02-CU-03 (Astra round 1): a script's drawing over one view. It covers the view's slot, and its Area, where the marks
// and the legend go, follows the view's drawn opening (FrameFit.AnnotationArea) and clips there; while that opening is
// closed the Area is hidden. Marks in normalised coordinates of the Area so stay over the picture they mark.
internal sealed partial class AnnotationLayer : Control
{
    private readonly ChromeFrame frame;
    private readonly ViewFrame view;
    public Control Area { get; } = new() { Name = "ScriptArea", ClipContents = true, MouseFilter = MouseFilterEnum.Ignore };

    public AnnotationLayer(ChromeFrame frame, ViewFrame view)
    {
        this.frame = frame; this.view = view; Name = "ScriptOverlay"; MouseFilter = MouseFilterEnum.Ignore;
        AddChild(Area);
    }

    public override void _Ready() => Place();
    public override void _Process(double delta) => Place();

    private static PaneRect Pixels(Rect2 rect) =>
        new((int)Math.Round(rect.Position.X), (int)Math.Round(rect.Position.Y), (int)Math.Floor(rect.Size.X), (int)Math.Floor(rect.Size.Y));

    private void Place()
    {
        if (!GodotObject.IsInstanceValid(frame) || !GodotObject.IsInstanceValid(view) || !view.Slot.IsInsideTree()) return;
        PaneRect? area = FrameFit.AnnotationArea(Pixels(view.Slot.GetGlobalRect()), frame.DrawnOpening(view) is { } open ? Pixels(open) : null);
        Area.Visible = area != null;
        if (area is not { } a) return;
        var position = new Vector2(a.X, a.Y); var size = new Vector2(a.Width, a.Height);
        if (Area.Position != position) Area.Position = position;
        if (Area.Size != size) Area.Size = size;
    }
}
