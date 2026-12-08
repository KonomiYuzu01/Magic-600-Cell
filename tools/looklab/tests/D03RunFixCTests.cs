using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using Magic600.Chrome;

// The acceptance run of 8 December 2026 (A9 to A15): the fixes to the lock rows, the cap naming, the orbit row and
// residual view, the rail's words, F1 and the sample's notices and facts. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03RunFixCTests() => new (string, Action)[]
    {
        (nameof(D03RunFixA9LockRowsReadTheirStateBeforeTheyRun), D03RunFixA9LockRowsReadTheirStateBeforeTheyRun),
        (nameof(D03RunFixA9TheLockRowIsFoundAndSaysItsKind), D03RunFixA9TheLockRowIsFoundAndSaysItsKind),
        (nameof(D03RunFixA10CapMapCellsAreClickedByNumber), D03RunFixA10CapMapCellsAreClickedByNumber),
        (nameof(D03RunFixA10TheCutSliceSaysNoCapIsNamed), D03RunFixA10TheCutSliceSaysNoCapIsNamed),
        (nameof(D03RunFixA10ReadoutValuesCarryTheirNames), D03RunFixA10ReadoutValuesCarryTheirNames),
        (nameof(D03RunFixA11ASwitchToTheWorkingOrbitIsRefused), D03RunFixA11ASwitchToTheWorkingOrbitIsRefused),
        (nameof(D03RunFixA11TheResidualViewTakesTheOrbit), D03RunFixA11TheResidualViewTakesTheOrbit),
        (nameof(D03RunFixA11ClassesCountNoUnsetRole), D03RunFixA11ClassesCountNoUnsetRole),
        (nameof(D03RunFixA12RailCellsSayTheirState), D03RunFixA12RailCellsSayTheirState),
        (nameof(D03RunFixA13F1IsContextualHelpInSampleMode), D03RunFixA13F1IsContextualHelpInSampleMode),
        (nameof(D03RunFixA15SampleNoticesAndFacts), D03RunFixA15SampleNoticesAndFacts),
    };

    private static string RunFixRepo(string path) => File.ReadAllText(Path.Combine(Root, path.Replace('/', Path.DirectorySeparatorChar)));

    // A9: "Unlock orbit" was offered while O12 was not locked, and the lock while it was: the host's gate now reads the
    // orbit's lock before the row runs, in the words the row itself refuses with.
    private static void D03RunFixA9LockRowsReadTheirStateBeforeTheyRun()
    {
        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State;
        int open = state.Orbit, locked = Atlas.StageOrder.First(o => state.Residuals[o].Protection.HasFlag(ProtectionKinds.Orbit));
        string openName = OrbitAtlas.Name(open), lockedName = OrbitAtlas.Name(locked);
        Check(!state.Residuals[open].Protection.HasFlag(ProtectionKinds.Orbit), "the fixture: the working orbit has a whole lock");
        Equal(BlockKeys.StateReason(BlockKeys.OrbitUnlockRow, openName, state), openName + " is not locked", "the unlock of an open orbit");
        Equal(BlockKeys.StateReason(BlockKeys.OrbitSetRow, lockedName, state), lockedName + " is already locked", "the lock of a locked orbit");
        Equal(BlockKeys.StateReason(BlockKeys.OrbitSetRow, openName, state), (string?)null, "the lock of an open orbit");
        Equal(BlockKeys.StateReason(BlockKeys.OrbitUnlockRow, lockedName, state), (string?)null, "the unlock of a locked orbit");
        Equal(BlockKeys.StateReason(BlockKeys.OrbitSetRow, "O99", state), BlockKeys.BadOrbit, "an orbit the puzzle has not");
        Equal(BlockKeys.StateReason(BlockKeys.ProtectRow, null, state), (string?)null, "a position row reads its argument alone");
        // The row refuses in the same words, and the gate's words follow the lock once it changes.
        Equal(BlockKeys.Run(BlockKeys.OrbitSetRow, lockedName, demo, new BlockSet(state.Atlas), new PositionLocks(), null, out _), lockedName + " is already locked", "the row's own refusal");
        Equal(BlockKeys.Run(BlockKeys.OrbitSetRow, openName, demo, new BlockSet(state.Atlas), new PositionLocks(), null, out string said), (string?)null, "the lock of an open orbit ran");
        Check(said.StartsWith("Locked " + openName, StringComparison.Ordinal), "the lock's words: " + said);
        Equal(BlockKeys.StateReason(BlockKeys.OrbitSetRow, openName, state), openName + " is already locked", "the gate after the lock");
        Equal(BlockKeys.StateReason(BlockKeys.OrbitUnlockRow, openName, state), (string?)null, "the unlock after the lock");
        // The shell's gate asks the state before the argument-only arm, which stays as it was.
        string rows = RunFixRepo("renderer/shell/project/D03/RowsA.cs");
        int stated = rows.IndexOf("BlockKeys.StateReason(command, argument, held.Solve.Demo.State)", StringComparison.Ordinal);
        int argued = rows.IndexOf("_ when BlockKeys.Handles(command) => BlockKeys.ArgumentReason(command, argument),", StringComparison.Ordinal);
        Check(stated > 0 && argued > stated, "the shell's gate does not read the lock before the row runs");
    }

    // A9: a search for "lock orbit" found only the unlock row; the lock row is "Lock orbit" under its own id, keeps the
    // table's words as a search word, and its help names the lock kind it sets.
    private static void D03RunFixA9TheLockRowIsFoundAndSaysItsKind()
    {
        CommandRegistry registry = LabRegistry();
        Equal(registry.Commands[BlockKeys.OrbitSetRow].Label, "Lock orbit", "the lock row's label");
        Check(registry.Commands[BlockKeys.OrbitSetRow].Help.Contains("whole-orbit lock", StringComparison.Ordinal), "the lock row's help names no kind: " + registry.Commands[BlockKeys.OrbitSetRow].Help);
        Check(registry.Commands[BlockKeys.OrbitUnlockRow].Help.Contains("whole-orbit lock", StringComparison.Ordinal), "the unlock row's help names no kind");
        var palette = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (command, argument) => null);
        IReadOnlyList<string> found = palette.Find("lock orbit").Select(row => row.Command).ToArray();
        Check(found.Contains(BlockKeys.OrbitSetRow) && found.Contains(BlockKeys.OrbitUnlockRow), "\"lock orbit\" finds " + string.Join(", ", found));
        Check(palette.Find("set protected orbits").Any(row => row.Command == BlockKeys.OrbitSetRow), "the table's words no longer find the lock row");
        // Help for a row the registry has not is refused, as a label is.
        bool refused = false;
        try { registry.Relabel("{\"labels\": {}, \"help\": {\"no.such.row\": \"words\"}}"); }
        catch (Exception) { refused = true; }
        Check(refused, "help for an unknown row was taken");
    }

    // A10: "click '91' was not found": a cap map cell is clicked by its cap's number, as a rail cell by its id.
    private static void D03RunFixA10CapMapCellsAreClickedByNumber()
    {
        Equal(CapLayout.Clicked("91"), (int?)91, "a cap's number");
        Equal(CapLayout.Clicked("cap 91"), (int?)91, "a cap's name");
        Equal(CapLayout.Clicked("0"), (int?)0, "cap 0");
        Equal(CapLayout.Clicked("599"), (int?)599, "the last cap");
        foreach (string other in new[] { "600", "091", "", "N_c", "9a", "cap", "-1", "O12" })
            Equal(CapLayout.Clicked(other), (int?)null, "not a cap: " + other);
        string player = RunFixRepo("renderer/shell/project/D02/ShellJumble.cs");
        Check(player.Contains("case CapMapControl map when CapLayout.Clicked(wanted) is int cap && map.CellRect(cap) is Rect2 cell:", StringComparison.Ordinal), "click_text does not find cap map cells");
        // The map draws what it drew: each cell's N_c numeral.
        Check(Read("app/Chrome/Ui/CapMapControl.cs").Contains("Map.Numeral(", StringComparison.Ordinal), "the cap map no longer draws N_c");
        // The mode cell shows no glyph stand-in ("J", as the views' marks read) without the icon font.
        Check(Read("app/Chrome/Ui/ChromeFrame.cs").Contains("if (ChromeIcons.Glyph(modeGlyph) != null)", StringComparison.Ordinal), "the mode cell still shows its glyph's stand-in");
    }

    // A10: Local read "Cut slice at cap 0 (blocked)" before any cap was named.
    private static void D03RunFixA10TheCutSliceSaysNoCapIsNamed()
    {
        var slice = new CutSlice();
        string none = slice.Line(0, true, false);
        Check(none.StartsWith("Cut slice at cap 0: " + CutSlice.NoCapNamed, StringComparison.Ordinal) && !none.Contains("blocked", StringComparison.Ordinal), "with no cap named: " + none);
        Check(none.Contains(CutSlice.CutCellsUnavailable, StringComparison.Ordinal), "the unavailable cut cells are not said");
        Check(slice.Line(0, true).Contains("(blocked)", StringComparison.Ordinal) && slice.Line(0, true, true) == slice.Line(0, true), "a named blocked cap no longer says so");
        Check(RunFixRepo("renderer/shell/project/Shell.cs").Contains("D02.ShellSlice.Line(cap, _chrome?.Jumble?.Naming.Named != null)", StringComparison.Ordinal), "the shell does not say whether a cap is named");
    }

    // A10: Local's readout values were read apart from their labels ("A", "u"); the row's screen words name each value.
    private static void D03RunFixA10ReadoutValuesCarryTheirNames()
    {
        var readout = new CapReadout(91, Numeral.Of(530), Numeral.Of(611), Numeral.Of(92), Numeral.Of(957), Numeral.Of(81), Numeral.Of(0));
        Equal(ReadoutSlot.Line(readout.Slots("seams")), "cap 91 · In 530 · Out 611 · A 92 · N_c 957 seams · floor 81 · u 0", "the row's words");
        var pending = new CapReadout(5, Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Pending, Numeral.Pending);
        Check(ReadoutSlot.Line(pending.Slots("seams")).Contains("A pending", StringComparison.Ordinal), "a pending value lost its name");
        Check(Read("app/Chrome/Ui/ScreenText.cs").Contains("ReadoutRow readout => readout.Words,", StringComparison.Ordinal), "the screen's text does not read the row's words");
        Check(Read("app/Chrome/Ui/JumbleReadouts.cs").Contains("public string Words => ReadoutSlot.Line(shownSlots);", StringComparison.Ordinal), "the row has no words");
    }

    // A11: "Switch working orbit" naming the working orbit ran and changed nothing. It is refused before it runs, with
    // the argument form; with no argument it steps on (ADR-D03.29), and its notice says it is not undone.
    private static void D03RunFixA11ASwitchToTheWorkingOrbitIsRefused()
    {
        var demo = new SolvingDemo(Atlas); int working = demo.State.Orbit; string name = OrbitAtlas.Name(working);
        string refused = name + " is already the working orbit; it needs another orbit from O00 to O34";
        Equal(OrbitSwitch.Reason(demo.State, name), refused, "the gate");
        Equal(OrbitSwitch.Reason(demo.State, working.ToString(CultureInfo.InvariantCulture)), refused, "the gate, by number");
        Equal(OrbitSwitch.Reason(demo.State, "O99"), ResidualsView.NoOrbit, "an orbit the puzzle has not");
        Equal(OrbitSwitch.Reason(demo.State, "orbit"), ResidualsView.NoOrbit, "no orbit");
        Equal(OrbitSwitch.Reason(demo.State, null), (string?)null, "the step to the next orbit");
        Equal(OrbitSwitch.Reason(demo.State, OrbitAtlas.Name((working + 1) % OrbitAtlas.Count)), (string?)null, "another orbit");
        // The gate refuses what the row would refuse in the same words: an orbit outside the atlas.
        Equal(demo.SwitchOrbit("O99"), OrbitSwitch.Reason(demo.State, "O99"), "the row's own refusal");
        Check(Read("app/Live/SampleMount.cs").Contains("\"orbit.switch\" => OrbitSwitch.Reason(Solve.Demo.State, argument),", StringComparison.Ordinal), "the shell's sample gate does not ask");
        Check(Read("app/Live/LabFrame.cs").Contains("OrbitSwitch.Reason(switching.Demo.State, argument)", StringComparison.Ordinal), "Look Lab's gate does not ask");
        // The step unsets roles, which Undo does not bring back; the notice says so within a key line's words.
        Equal(demo.SwitchOrbit(null), (string?)null, "the step");
        StripDelta step = demo.Delta!;
        Check(step.OrbitChanged && step.Cells.Any(c => c.Unset), "the fixture: the step unset no role");
        Check(step.Words().EndsWith(", " + StripDelta.NoUndo, StringComparison.Ordinal), "the notice does not say the switch is not undone: " + step.Words());
        Check(KeyNotice.Count("Tab · Switch orbit · " + step.Words()) <= KeyNotice.Words, "the notice is over a key line's words: " + step.Words());
    }

    // A11: view.residuals read "it does not take the selection in this build" over an orbit.
    private static void D03RunFixA11TheResidualViewTakesTheOrbit()
    {
        PaletteSelection over = SampleSelections.Orbit(12);
        Equal(over.Argument(ResidualsView.Row), "O12", "the residual view's argument");
        CommandRegistry registry = LabRegistry();
        var palette = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (command, argument) => null);
        palette.Over(over);
        PaletteRow row = palette.Rows("").Single(r => r.Command == ResidualsView.Row);
        Check(row.Argument == "O12" && row.Unavailable == null, $"the residual view over O12: {row.Argument} / {row.Unavailable}");
        Equal(ResidualsView.Orbit(0, row.Argument), (int?)12, "the orbit the row opens");
    }

    // A11: the classes summed to 2402 of 2400, with 2 wrong buffer occupants while no buffer was set; the rail's tip
    // said "Not at Home" where the strip said "not exact".
    private static void D03RunFixA11ClassesCountNoUnsetRole()
    {
        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State; int left = state.Orbit;
        int other = Atlas.StageOrder.First(o => o != left && Atlas.Orbits[o].Pieces > 342);
        int pieces = Atlas.Orbits[other].Pieces;
        Equal(demo.SwitchOrbit(OrbitAtlas.Name(other)), (string?)null, "the fixture: the switch");
        Check(state.Orbit == other && state.BufferA == null && state.BufferB == null, "the fixture: a buffer is set after the switch");
        OrbitResidual r = state.Residuals[other];
        (r.NotHome, r.WrongBuffer, r.Orientation, r.UnknownFrames, r.HomeNotExact) = (pieces - 342, 2, 0, 0, 0);
        IReadOnlyList<(string Class, string Numeral)> rows = ResidualClasses.Of(state, other);
        Equal(rows.Single(c => c.Class == ResidualClasses.WrongBuffer).Numeral, "0", "a wrong buffer occupant with no buffer set");
        Equal(rows.Sum(c => int.Parse(c.Numeral, CultureInfo.InvariantCulture)), pieces, "the classes' sum");
        Equal(string.Join("|", rows.Where(c => c.Class != ResidualClasses.WrongBuffer)), string.Join("|", state.Classes(other).Where(c => c.Class != ResidualClasses.WrongBuffer)), "another class changed");
        // With a buffer set the occupants are the state's count; an unknown count stays unknown; another orbit's classes
        // are the state's, since its tuple is kept inside the state.
        state.BufferB = 7;
        Equal(ResidualClasses.Of(state, other).Single(c => c.Class == ResidualClasses.WrongBuffer).Numeral, "2", "the occupants with Buffer B set");
        state.BufferB = null; r.WrongBuffer = null;
        Equal(ResidualClasses.Of(state, other).Single(c => c.Class == ResidualClasses.WrongBuffer).Numeral, "unknown", "an unknown count read as zero");
        Equal(string.Join("|", ResidualClasses.Of(state, left)), string.Join("|", state.Classes(left)), "the orbit left behind");
        string surface = Read("app/Chrome/Ui/SolvingSurface.cs"), rail = Read("app/Chrome/Ui/OrbitRail.cs");
        Check(surface.Contains("in ResidualClasses.Of(state, state.Orbit))", StringComparison.Ordinal) && rail.Contains("in ResidualClasses.Of(s, orbit))", StringComparison.Ordinal), "a class list does not read the buffers");
        // The rail's tip and the Inspector say the residual in the strip's words.
        Check(!rail.Contains("Not at Home: {", StringComparison.Ordinal) && rail.Contains("RailStates.Words(", StringComparison.Ordinal), "the rail's tip keeps its own residual words");
        RailCell cell = OrbitRailModel.Cells(state, false).Single(c => c.Orbit == other);
        Check(RailStates.Words(cell, state).StartsWith(state.ResidualReading(other), StringComparison.Ordinal), "the cell's words are not the strip's");
        // The unfinished positions past the first 120 have a control.
        Check(rail.Contains("$\"Show all {open.Count}\"", StringComparison.Ordinal) && rail.Contains("all.Name = \"UnfinishedAll\";", StringComparison.Ordinal), "\"… and n more\" has no control");
    }

    // A12 (ADR-D01.4 item 7): the rail's text said only "Oxx lock: …"; each cell's state is said beside it, short, and
    // the lock lines keep their form.
    private static void D03RunFixA12RailCellsSayTheirState()
    {
        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State;
        IReadOnlyList<RailCell> cells = OrbitRailModel.Cells(state, false);
        RailCell working = cells.Single(c => c.Working), next = cells.Single(c => c.Next), solved = cells.First(c => c.Solved);
        string Words(RailCell c) => RailStates.Words(c, state);
        Check(Words(working).Contains(" · working", StringComparison.Ordinal) && Words(working).EndsWith(" · open", StringComparison.Ordinal), "the working cell: " + Words(working));
        Check(Words(next).Contains(" · Next", StringComparison.Ordinal), "the Next cell: " + Words(next));
        Check(Words(solved).EndsWith(" · solved", StringComparison.Ordinal) && !Words(solved).Contains("working", StringComparison.Ordinal), "a solved cell: " + Words(solved));
        Check(cells.All(c => Words(c).StartsWith(c.Id + " · ", StringComparison.Ordinal)), "a cell's words do not begin with its id");
        Check(cells.All(c => OrbitRailModel.Line(c) == c.Id + " lock: " + Protections.Words(c.Protection)), "a lock line changed its form");
        string screen = Read("app/Chrome/Ui/ScreenText.cs");
        Check(screen.Contains("RailCells cells => cells.LockWords,", StringComparison.Ordinal) && screen.Contains("OrbitRail rail => rail.StateWords,", StringComparison.Ordinal), "the screen's text does not read the cells' states");
    }

    // A13: the top bar said "hold F1" for the key map while the key map named F1 "Read contextual help". keymap.json binds
    // F1 to contextual help and Shift+/ to the key list, and sample mode now follows it, as the shell does outside it.
    private static void D03RunFixA13F1IsContextualHelpInSampleMode()
    {
        CommandRegistry registry = LabRegistry();
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Check(keys.Resolve("F1", new[] { Keymap.Global }) is { Command: "help.open", Argument: null }, "F1 is not contextual help");
        Check(keys.Resolve("Shift+Slash", new[] { Keymap.Global }) is { Command: "help.open", Argument: HelpCatalog.Keys }, "Shift+/ is not the key list");
        Check(Read("app/Live/SampleMount.cs").Contains("new KeyMapPanel(frame, registry) { ShowArgument = HelpCatalog.Keys }", StringComparison.Ordinal), "the sample's key map still holds F1");
        string shell = RunFixRepo("renderer/shell/project/ShellChrome.cs");
        Check(shell.Contains("keyMap = new KeyMapPanel(frame, registry) { ShowArgument = HelpCatalog.Keys };", StringComparison.Ordinal) && shell.Contains("keyMap = sample.Keys;", StringComparison.Ordinal), "the two modes' key maps differ");
        Check(shell.Contains("Key map: hold {keyMap?.ShowKey", StringComparison.Ordinal), "the top bar's words do not follow the key map's key");
        // Local's hint still names the palette's own key in sample mode, routed from F1's binding.
        Check(shell.Contains("string? taken = keymap.Bindings.FirstOrDefault(b => b.Command == \"help.open\" && b.Argument == null)?.Key;", StringComparison.Ordinal), "the hint's route lost F1");
    }

    // A15: the palette's key notice outlived the palette; the sample's revision and state hash read "waits for its row";
    // "Chosen by the current twist" stood with no twist made.
    private static void D03RunFixA15SampleNoticesAndFacts()
    {
        string shell = RunFixRepo("renderer/shell/project/ShellChrome.cs");
        Check(shell.Contains("palette.Closed += () => frame.Unsay(line => line.EndsWith(KeyNotice.Separator + registry.Commands[\"command.find\"].Label, StringComparison.Ordinal));", StringComparison.Ordinal), "the palette's notice stays after it closes");
        var cell = new SessionCellModel();
        cell.Update(new SessionFacts(0, 0, 0, null, null, null, "sample session", "600-cell-Full sample", null, Sample: true), false, false);
        foreach (string name in new[] { "revision", "state hash" })
            Check(cell.Facts().Single(f => f.Name == name) is { Value: SessionCellModel.SampleWord, Waiting: true }, "the sample's " + name);
        cell.Update(new SessionFacts(0, 0, 0, null, null, null, null, null, null), false, false);
        Check(cell.Facts().Single(f => f.Name == "revision") is { Value: SessionCellModel.Waits, Waiting: true }, "outside the sample a fact no longer waits for its row");
        Check(RunFixRepo("renderer/shell/project/D02/ShellSession.cs").Contains("Sample: sampleOn", StringComparison.Ordinal), "the shell does not say the facts are the sample's");
        var moves = new MoveHistory();
        Equal(PickFacts.SourceOf(moves), PickFacts.NoTwist, "no twist made");
        moves.Commit("hand", "a twist", "00:00", "twist(1, 2, 1);", new[] { "c1a2+" });
        Equal(PickFacts.SourceOf(moves), PickFacts.CurrentTwist, "one twist made");
        Check(moves.Undo(), "the fixture: undo");
        Equal(PickFacts.SourceOf(moves), PickFacts.NoTwist, "the twist undone");
        string inspect = Read("app/Live/SampleInspect.cs");
        Check(inspect.Contains("Inspector.AddFact(PickFacts.Source, chosen, PickFacts.SourceOf(demo.Moves));", StringComparison.Ordinal) && inspect.Contains("demo.Moves.Changed +=", StringComparison.Ordinal), "the Inspector does not follow the history");
    }
}
