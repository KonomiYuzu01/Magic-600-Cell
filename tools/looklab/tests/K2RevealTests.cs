using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2, faults A-14 to A-22: a command opens the panel that it needs, and the fields for names of pieces, numbers and commands take plain
// keys. Never: a panel opens without a command of the solver, the opening is kept as the solver's own arrangement, a command runs twice,
// once by the opening and once by its row, or the keyboard is lost. The adapters are read as text: they need the window.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2RevealTests() => new (string, Action)[]
    {
        (nameof(K2RevealNoRowIsRefusedForAClosedPanel), K2RevealNoRowIsRefusedForAClosedPanel),
        (nameof(K2RevealTheDoorOpensFirstAndRunsOnce), K2RevealTheDoorOpensFirstAndRunsOnce),
        (nameof(K2RevealAPanelOpensInEveryLayout), K2RevealAPanelOpensInEveryLayout),
        (nameof(K2RevealTheStepsComeAndThePreviewStays), K2RevealTheStepsComeAndThePreviewStays),
        (nameof(K2RevealALockStillAsksFirst), K2RevealALockStillAsksFirst),
        (nameof(K2RevealAMacroRowWaitsForTheLibraryAndRunsOnce), K2RevealAMacroRowWaitsForTheLibraryAndRunsOnce),
        (nameof(K2RevealAWaitingRowNeverRunsElsewhere), K2RevealAWaitingRowNeverRunsElsewhere),
        (nameof(K2RevealAnExportReadsWithoutTheLibrary), K2RevealAnExportReadsWithoutTheLibrary),
        (nameof(K2RevealAFindGivesTheViewBack), K2RevealAFindGivesTheViewBack),
        (nameof(K2RevealPlainKeysHaveOneField), K2RevealPlainKeysHaveOneField),
        (nameof(K2RevealTheFinderFindsTheTurn), K2RevealTheFinderFindsTheTurn),
        (nameof(K2RevealTheRecordKeepsToTheSolver), K2RevealTheRecordKeepsToTheSolver),
    };

    private static IEnumerable<(string Name, string Text)> K2RevealSources() => new[] { "renderer/shell/project", "tools/looklab/app/Chrome" }
        .SelectMany(folder => Directory.EnumerateFiles(Path.Combine(Root, folder.Replace('/', Path.DirectorySeparatorChar)), "*.cs", SearchOption.AllDirectories))
        .Where(path => !Regex.IsMatch(path, @"[\\/](obj|bin|\.godot)[\\/]")).Select(path => (Path.GetFileName(path), File.ReadAllText(path)));

    // Rule 1: no refusal is left that sends the solver to open a panel. What is told of the marks in the views is no refusal, and the
    // sample's own jump on its rail has none of a live solve's rows.
    private static void K2RevealNoRowIsRefusedForAClosedPanel()
    {
        var left = new List<string>();
        foreach (var (name, text) in K2RevealSources())
            foreach (string line in text.Split('\n').Where(line => !line.TrimStart().StartsWith("//", StringComparison.Ordinal)))
                foreach (Match said in Regex.Matches(line, "\"[^\"]*(?:(?:not|out of|n't) (?:in )?sight|[Oo]pen the (?:Library|History|Steps|Inspector|Problems|rail|panel)|(?:rail|panel|dock|steps) is not (?:shown|open))[^\"]*\""))
                    left.Add(name + ": " + said.Value);
        (string File, string Words)[] allowed = { ("ShellAdapters.Strip.cs: ", ".Word)}: not in sight in {string.Join("), ("OrbitJumpRow.cs: ", "the orbit rail is not shown") };
        Equal(string.Join("; ", left.Where(one => !allowed.Any(two => one.StartsWith(two.File, StringComparison.Ordinal) && one.Contains(two.Words, StringComparison.Ordinal)))), "", "refusals for a closed panel"); Equal(left.Count, allowed.Length, "what the test finds");
        Check(K2RevealSources().All(file => !file.Name.StartsWith("ShellAdapters.", StringComparison.Ordinal) || !file.Text.Contains("OutOfSight", StringComparison.Ordinal)), "a refusal has its old name");
        // The rows of the four points go by the one door.
        foreach ((string file, string row) in new[]
        {
            ("Rail", "else OnRail(SolveRail.SwitchRow, () => _rail?.Open(orbit));"), ("Rail", "else OnRail(command, () => _model?.Lock(orbit, command == SolveRail.LockRow));"),
            ("Rail", "OnRail(SolveRail.SwitchRow, () => _model?.Press(orbit));"), ("Rail", "ShellAdapters.Reveal(seat, row, () => _rail, _ => { }, ask);"),
            ("Draft", "ShellAdapters.Reveal(seat, command, () => _line, ShellAdapters.OpenSteps, () => Carry(command, argument, asked));"),
            ("Strip", "ShellAdapters.Reveal(seat, command, () => _strip, ShellAdapters.OpenSteps, () => _model?.Search(SolveStrip.Way(argument)!));"),
            ("Macros", "ShellAdapters.Reveal(seat, command, () => _panel, OpenPanel, () => _macros.Hold(command, argument, why =>"),
            ("History", "ShellAdapters.Reveal(seat, SolveHistory.OpenRow, () => _panel, OpenPanel, () => { });"),
        }) Check(Repo(K2P4Shell + "ShellAdapters." + file + ".cs").Contains(row, StringComparison.Ordinal), file + " lacks " + row);
    }

    // The door: what stands in sight opens nothing, else the place opens, then the row runs, in one of two branches and never in both.
    // Where the place does not come, the row does not run and says why.
    private static void K2RevealTheDoorOpensFirstAndRunsOnce()
    {
        string rail = Repo(K2P4Shell + "ShellAdapters.Rail.cs"), door = rail[rail.IndexOf("public static void Reveal(", StringComparison.Ordinal)..rail.IndexOf("private const string NoRoom", StringComparison.Ordinal)];
        K2P4InOrder(door, "the door", "if (seen())", "then();", "return;", "GuiGetFocusOwner();", "open(frame);", "var why = ReferenceEquals(frame.Model.Refusal, earlier) ? null : frame.Model.Refusal;", "Callable.From(() =>", "frame.Flush();", "GuiGetFocusOwner() is null) held.GrabFocus();", "if (seen()) then();", "else frame.Say(", "why ?? NoRoom", "}).CallDeferred();");
        Equal((Regex.Matches(door, @"\bthen\(\);").Count, Regex.Matches(door, @"\bopen\(frame\);").Count), (2, 1), "how often the row and the opening stand there");
        // What opens is the window's own work, in every place that opens something.
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"), reveal = frame[frame.IndexOf("public bool Reveal(DockSide side, string id)", StringComparison.Ordinal)..frame.IndexOf("public void RevealAndFocus(", StringComparison.Ordinal)];
        K2P4InOrder(reveal, "Reveal", "return false;", "Model.Itself(() => { if (Model.FocusMode) Model.SetFocusMode(false); opened = Model.RevealDock(side, id, folded); });", "return opened;");
        K2P4InOrder(rail, "the steps", "OpenSteps(ChromeFrame frame) => frame.Model.Itself(() =>", "SetFocusMode(false)", "SetPairMaximised(false)", "frame.Model.Bring(SolvingSteps.Pane)", "else new SolvingSteps(frame.Model).Show();", "});");
        // The rows of these panels do not go by the opening that is kept as the solver's.
        foreach (string file in new[] { "Rail", "Draft", "Strip", "Macros", "History" }) Check(!Repo(K2P4Shell + "ShellAdapters." + file + ".cs").Contains(".RevealAndFocus(DockSide", StringComparison.Ordinal), file + " keeps the opening as the solver's step");
    }

    // A-22 and A-17: History and the Library come into their docks in every shipped layout, folded or not, out of focus mode too, and the
    // solver's arrangement is the one of before.
    private static void K2RevealAPanelOpensInEveryLayout()
    {
        foreach ((string name, FrameModel _) in K2PanelsLayouts().ToArray())
            foreach (var (side, id) in new[] { (DockSide.Right, "history"), (DockSide.Left, "library") })
                foreach (bool folded in new[] { false, true })
                    foreach (bool focus in new[] { false, true })
                    {
                        FrameModel model = K2PanelsLayouts().Single(one => one.Name == name).Model; if (focus) model.SetFocusMode(true);
                        string theirs = model.Arranged(), what = $"{name}, {id}, folded {folded}, focus mode {focus}"; bool opened = false;
                        model.Itself(() => { if (model.FocusMode) model.SetFocusMode(false); opened = model.RevealDock(side, id, folded); });
                        Check(opened && model.Docks[side].Shown(folded) == id && !model.FocusMode, what + ": it is not shown: " + model.Refusal); Equal(model.Arranged(), theirs, what + ": the solver's arrangement");
                    }
        // A panel that is not there says so, which is what the door tells.
        var bare = new FrameModel(); Check(!bare.RevealDock(DockSide.Right, "history", false) && bare.Refusal != null, "nothing is said");
    }

    // The steps come into sight closed, behind a tab, in focus mode and with the two views alone; a preview stays open.
    private static void K2RevealTheStepsComeAndThePreviewStays()
    {
        // As ShellAdapters.OpenSteps, which K2RevealTheDoorOpensFirstAndRunsOnce reads.
        void Open(FrameModel model) => model.Itself(() =>
        {
            if (model.FocusMode) model.SetFocusMode(false);
            if (model.PairMaximised) model.SetPairMaximised(false);
            if (model.IsOpen(SolvingSteps.Pane)) model.Bring(SolvingSteps.Pane); else new SolvingSteps(model).Show();
        });
        foreach (var (what, set) in new (string, Action<FrameModel>)[]
        {
            ("closed", _ => { }), ("focus mode", model => model.SetFocusMode(true)), ("the pair alone", model => model.SetPairMaximised(true)),
            ("with a preview", model => model.Bring(SolvingSteps.Preview)), ("in focus mode with a preview", model => { model.Bring(SolvingSteps.Preview); model.SetFocusMode(true); }),
            ("behind the preview", model => { model.Bring(SolvingSteps.Pane); model.Bring(SolvingSteps.Preview); model.Itself(() => { model.Drop(SolvingSteps.Preview, SolvingSteps.Pane, DropZone.Tab); model.Activate(SolvingSteps.Preview); }); }),
        })
        {
            var model = new FrameModel(); set(model); bool preview = model.IsOpen(SolvingSteps.Preview); string theirs = model.Arranged(); Open(model);
            Check(!model.OnlyPairShown && K2RevealShown(model.Centre).Contains(SolvingSteps.Pane), what + ": the steps are not in sight: " + K2EditorTree(model.Centre));
            Equal((model.IsOpen(SolvingSteps.Preview), model.Arranged()), (preview, theirs), what + ": the preview and the solver's arrangement");
        }
    }

    private static IEnumerable<string> K2RevealShown(PaneNode node) => node.IsSplit ? K2RevealShown(node.A!).Concat(K2RevealShown(node.B!)) : new[] { node.Tabs[node.Active] };

    // The safe question stays: a lock asks on the rail, with the keyboard on Cancel, and only its answer sends it.
    private static void K2RevealALockStillAsksFirst()
    {
        string rail = Read("app/Chrome/Ui/OrbitRail.cs"); K2P4InOrder(rail, "the question", "new OwnedButton(ConfirmName", "new OwnedButton(CancelName", "no.GrabFocus()");
        string adapter = Repo(K2P4Shell + "ShellAdapters.Rail.cs"); Check(!adapter.Contains(".Answer(true)", StringComparison.Ordinal), "the adapter answers for the solver");
        K2P4InOrder(adapter[adapter.IndexOf("public void Execute(string command", StringComparison.Ordinal)..], "a typed lock", "if (command == SolveRail.SwitchRow) Switch(orbit);", "else OnRail(command, () => _model?.Lock(orbit, command == SolveRail.LockRow));");
    }

    // A-17: macro.select with the Library closed. The row is not refused, waits for the reading in the open Library, and runs once.
    private static void K2RevealAMacroRowWaitsForTheLibraryAndRunsOnce()
    {
        K2MacHost host = K2MacHolds(("cycle", 1, 4), ("turns", 2, 6)); var macros = new SolveMacros(clock: () => host.Now); macros.Take(host.Receipt()); macros.Step(host, seen: false, waits: false);
        var told = new List<string?>(); const string wanted = "macro:2:turns";
        Equal(macros.Why(SolveMacros.SelectRow, wanted), null, "it is refused"); Check(macros.Opens(SolveMacros.SelectRow, wanted), "the Library stays closed"); macros.Hold(SolveMacros.SelectRow, wanted, told.Add);
        // A second row does not take its place, and is told so.
        var second = new List<string?>(); macros.Hold(SolveMacros.AddRow, null, second.Add); Sequence(second, new[] { SolveMacros.Again }); Equal(told.Count, 0, "it ran before the reading");
        // A turn that moves lets it wait; then it runs once, and stays run.
        macros.Step(host, seen: true, waits: true); Equal(told.Count, 0, "it ran in a turn"); K2MacFrames(macros, host, 20); Sequence(told, new string?[] { null }); K2MacFrames(macros, host, 20); Equal(told.Count, 1, "it ran again");
        K2MacArgs(macros.Press(SolveMacros.SelectRow, wanted), SolveMacros.SelectRow, macros.Press(SolveMacros.SelectRow, wanted).Args!); Check(!macros.Opens(SolveMacros.SelectRow, wanted), "it opens what is open");
        // What is wrong with the row itself is said without opening anything: a phase that is none.
        macros.Step(host, seen: false, waits: false); Equal((macros.Opens(SolveMacros.PhaseRow, "Core"), macros.Opens(SolveMacros.OpenRow, null)), (false, false));
        string adapter = Repo(K2P4Shell + "ShellAdapters.Macros.cs"); Equal(Regex.Matches(adapter, @"\bCarry\(command, argument, asked\);").Count, 2, "where the row is carried out");
        K2P4InOrder(adapter, "the row", "if (_macros.Opens(command, argument))", "if (why is null) Carry(command, argument, asked);", "else Say(seat, command, why);", "return;", "Carry(command, argument, asked);", "private void Carry(");
    }

    // Never: a row goes over to another solve, or acts later in a Library that the solver closed again.
    private static void K2RevealAWaitingRowNeverRunsElsewhere()
    {
        (K2MacHost Host, SolveMacros Macros, List<string?> Told) Waits() { K2MacHost host = K2MacHolds(("cycle", 1, 4)); var macros = new SolveMacros(clock: () => host.Now); macros.Take(host.Receipt()); macros.Step(host, seen: false, waits: false); var told = new List<string?>(); macros.Hold(SolveMacros.SelectRow, "macro:1:cycle", told.Add); return (host, macros, told); }
        var (host, macros, told) = Waits(); macros.Take(host.Receipt() with { Moment = host.Receipt().Moment! with { Opening = "another" } }); Sequence(told, new[] { SessionRows.OtherSession }); K2MacFrames(macros, host, 20); Equal(told.Count, 1, "it ran in the other solve");
        (host, macros, told) = Waits(); macros.Step(host, seen: false, waits: false); Sequence(told, new[] { SolveMacros.Shut }); K2MacFrames(macros, host, 20); Equal(told.Count, 1, "it ran after the Library was closed");
        // A library that never answers ends the wait: the row then says why itself, and nothing is sent.
        (host, macros, told) = Waits(); var silent = new K2RevealSilent(); for (int i = 0; i < SolveMacros.Patience + 2; i++) macros.Step(silent, seen: true, waits: false); Equal(told.Count, 1, "it waits for ever"); var press = macros.Press(SolveMacros.SelectRow, "macro:1:cycle"); K2MacNotSent(press, press.Why, "a row on what was not read"); Check(press.Why is { Length: > 0 }, "nothing is said");
    }

    private sealed class K2RevealSilent : ISolveReader
    {
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment at) where T : class => new SolveUntold<T>(new SolveRefusal(SolveRequests.Stale, SolveRequests.Changed));
    }

    // An export of the chosen macro needs no panel: it is read with the Library closed.
    private static void K2RevealAnExportReadsWithoutTheLibrary()
    {
        K2MacHost host = K2MacHolds(("cycle", 1, 4)); host.Chosen = ("cycle", 1); var macros = new SolveMacros(clock: () => host.Now); macros.Take(host.Receipt());
        for (int i = 0; i < 8; i++) macros.Step(host, seen: false, waits: false);
        Check(!macros.Chosen.Stands, "it reads without being asked"); Equal(macros.ExportTargets().Why, SolveMacros.Again);
        for (int i = 0; i < 8; i++) macros.Step(host, seen: false, waits: false);
        var (targets, why) = macros.ExportTargets(); Equal((targets.Count, why), (1, null), "the chosen macro");
    }

    // A-18: a find that selected something gives the keyboard back to the view that was chosen last, and takes it from nobody.
    private static void K2RevealAFindGivesTheViewBack()
    {
        var choice = new ViewChoice(); Equal(choice.Back(false, false), ViewChoice.Global, "no view was chosen yet"); choice.Take(ViewChoice.Local); Equal(choice.Back(false, false), null, "a view is chosen");
        choice.End(); Equal((choice.Back(false, false), choice.Back(false, true), choice.Back(true, false)), (ViewChoice.Local, ViewChoice.Global, null), "after typing"); Equal(new ViewChoice(kept: true).Back(false, false), null, "the sample");
        string find = Repo(K2FindOwn); K2P4InOrder(find, "the find field", "if (selected) Back(seat);", "if (end.Refused) return;", "field.Clear(); field.ReleaseFocus();", "Back(seat);", "private void Back(AdapterSeat seat)", "GuiGetFocusOwner()", "seat.Frame.Choose(view);");
        // The words of what Global does not show: one sentence, with the name and the cell.
        Check(find.Contains("$\"{what}{(what.Contains(' ') ? \",\" : \" is\")} on {CapNaming.Cell(cell)}, outside Global's picture\"", StringComparison.Ordinal) && !find.Contains("zoom out", StringComparison.Ordinal), "the words of what is outside the picture");
    }

    // Rule 2, A-19 and A-20: one class keeps the input method off. Any other field that is made in the window takes the solver's own words,
    // in every language, and stands here with what it takes. A new one fails until it has its place.
    private static void K2RevealPlainKeysHaveOneField()
    {
        var own = new Dictionary<string, string>
        {
            ["SaveNameField"] = "a layout's name", ["LibraryFilter"] = "macros by name", ["MacrosFilter"] = "macros by name", ["MacroName"] = "a macro's name", ["RecordingName"] = "a recording's name",
            ["PromoteField"] = "a macro's name", ["NameField"] = "a macro's name", ["PlaceName"] = "a mark's name", ["FocusLayerSaveName"] = "a filter's name", ["Search documents"] = "files by name", ["New name"] = "a macro's name",
        };
        var made = new List<string>(); int spins = 0, kept = 0;
        foreach (var (name, text) in K2RevealSources().Where(file => file.Name != "Gallery.cs"))
        {
            foreach (Match one in Regex.Matches(text, @"new LineEdit\b|\bLineEdit[^\n;=]*=[^\n;]*?\bnew\(\)|\bLineEdit \w+\([^\n]*\) =>\s*new\(\)"))
            {
                string field = text.Substring(one.Index, Math.Min(260, text.Length - one.Index));
                if (!own.Keys.Any(key => Regex.IsMatch(field, "(?:Name = \"?|PlaceholderText = \")" + Regex.Escape(key) + "\\b"))) made.Add(name + ": " + field.Split('\n')[0].Trim());
            }
            spins += Regex.Matches(text, @"new SpinBox\b").Count; kept += Regex.Matches(text, @"PlainField\.Keep\(\w+\.GetLineEdit\(\)\);").Count;
        }
        Sequence(made, Array.Empty<string>(), "fields that let an input method take their keys"); Equal((spins, kept), (1, 1), "the number fields with arrows");
        foreach ((string file, string field) in new[]
        {
            ("tools/looklab/app/Chrome/Ui/DraftLine.cs", "new PlainField { Name = \"Word\" + name"), (K2FindOwn, "new PlainField { Name = \"FindField\""), ("tools/looklab/app/Chrome/Ui/CommandPalette.cs", "Query { get; } = new PlainField {"),
            (K2P4Shell + "D02/ShellFilter.cs", "OwnWords = name == \"FilterName\""), ("tools/looklab/app/Chrome/Ui/ResearchPane.cs", "OwnWords = name == \"ResearchNameBox\""),
        }) Check(Repo(file).Contains(field, StringComparison.Ordinal), file + " lacks " + field);
        Equal(K2RevealSources().Sum(file => Regex.Matches(file.Text, "SetImeActive").Count), 1, "the places that switch the input method");
    }

    // A-21: with Jumble on, "turn" in the finder finds the row that turns and the one that names a cap, and so does the start of "twist".
    // The whole word is the label of a row, twist.apply, which it lists alone (PaletteModel.Exactly). Every search word names a row.
    private static void K2RevealTheFinderFindsTheTurn()
    {
        string table = Repo("docs/progress/1.0/command-table.json"), rows = Read("data/design/command-rows-d02.json"), labels = Read("data/design/command-labels.json");
        CommandRegistry registry = CommandRegistry.FromTable(table); registry.AddRows(rows); registry.Relabel(labels);
        var model = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (_, _) => null) { Forms = LiveArguments.Form };
        foreach (string word in new[] { "turn", "Turn", "twis" }) { var found = model.Find(word).Select(row => row.Command).ToArray(); Check(found.Contains("jumble.twist.menu") && found.Contains("jumble.cap.name"), word + " finds " + string.Join(", ", found)); }
        // The words stand for a row that comes after them too, and none names nothing.
        CommandRegistry late = CommandRegistry.FromTable(table); late.Relabel(labels); late.AddRows(rows); Equal(late.ShippedAlias("jumble.cap.name"), registry.ShippedAlias("jumble.cap.name"));
        using JsonDocument read = JsonDocument.Parse(labels); foreach (JsonProperty alias in read.RootElement.GetProperty("aliases").EnumerateObject()) Check(registry.Commands.ContainsKey(alias.Name), alias.Name + " has search words and is no row");
    }

    // The private record: a key in an open list is told as any other, once, and the picture that the finder moves is no step of the solver's.
    private static void K2RevealTheRecordKeepsToTheSolver()
    {
        string evidence = Repo(K2P4Shell + "Shell.Evidence.cs"); K2P4InOrder(evidence, "what is heard", "private void Heard(InputEvent input)", "is Popup { Visible: true, Unfocusable: false });", "if (_heard) Received(input);", "private void Received(InputEvent input)", "InputEventKey key => (long)key.PhysicalKeycode", "input is InputEventKey { Pressed: true, Echo: false }", "Evidence(1, _received);");
        Check(Repo(K2P4Shell + "Shell.cs").Contains("if (_evidence != null && !_heard) Received(@event);", StringComparison.Ordinal), "a key is told twice");
        string pan = Repo(K2P4Shell + "D02/ShellPan.cs"); Equal(Regex.Matches(pan, @"\bSteps\+\+;").Count, 1); Check(pan.Contains("if (Dragging) Steps++;", StringComparison.Ordinal), "every move is counted");
        Check(Repo(K2P4Shell + "D03/RowsC.cs").Contains("[\"pan_steps\"] = ShellJumble.Pan.Steps", StringComparison.Ordinal) && Repo(K2FindOwn).Contains("pan.Move(HostLibrary.View,", StringComparison.Ordinal), "the count or the finder's move is another one");
    }
}
