using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// ADR-D03, track B (the preview and session model): its console tests. Program.cs registers this list once (build step A0); the track
// adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03BTests() => new (string, Action)[]
    {
        ("D03PreviewLateResultDiscarded", D03PreviewLateResultDiscarded),
        ("D03ResearchRefusedThroughLibrary", D03ResearchRefusedThroughLibrary),
        ("D03LibraryMacroPreviewChainAndPrefix", D03LibraryMacroPreviewChainAndPrefix),
        ("D03SampleSourcesNameTheirAuthor", D03SampleSourcesNameTheirAuthor),
        ("D03TwoTwistRepairIsWholeOnly", D03TwoTwistRepairIsWholeOnly),
        ("D03OneSignatureInLibraryPreviewHistory", D03OneSignatureInLibraryPreviewHistory),
        ("D03SessionCellShowsSampleStateHash", D03SessionCellShowsSampleStateHash),
        ("D03TuningOverrideShownWhenAdvancedOff", D03TuningOverrideShownWhenAdvancedOff),
        ("D03TruthRoundTripOnModelText", D03TruthRoundTripOnModelText),
        ("D03B7ResidualReadsItsUnit", D03B7ResidualReadsItsUnit),
        ("D03B8StripChangeSaysWhoMadeIt", D03B8StripChangeSaysWhoMadeIt),
        ("D03B9UndoWithdrawsTheCompletion", D03B9UndoWithdrawsTheCompletion),
        ("D03B9AnotherStepEarnsItAgain", D03B9AnotherStepEarnsItAgain),
        ("D03B9TheShellsCheckAtOneRevision", D03B9TheShellsCheckAtOneRevision),
        ("D03B10BlocksAreTheSolversLists", D03B10BlocksAreTheSolversLists),
        ("D03B11CardsCapAndRemoveAll", D03B11CardsCapAndRemoveAll),
        ("D03B12OneCommitBar", D03B12OneCommitBar),
        (nameof(D03B13CyclesSharesOneLayoutAndOnlyOperationDrawsArrows), D03B13CyclesSharesOneLayoutAndOnlyOperationDrawsArrows),
        (nameof(D03B14EachBuiltInToolFillsItsSlotAndOnlyReads), D03B14EachBuiltInToolFillsItsSlotAndOnlyReads),
        (nameof(D03B15PromoteSavesThePreviewsWordAsAMacro), D03B15PromoteSavesThePreviewsWordAsAMacro),
        (nameof(D03B16HistoryEntriesAreAWordAndScriptText), D03B16HistoryEntriesAreAWordAndScriptText),
        (nameof(D03B17TheTimersOneRowStartsAndPauses), D03B17TheTimersOneRowStartsAndPauses),
        (nameof(D03ReviewA4AToolReadsOnlyTheMacroTheSolverSelected), D03ReviewA4AToolReadsOnlyTheMacroTheSolverSelected),
        (nameof(D03ReviewA2TheResidualCountsPiecesNotExact), D03ReviewA2TheResidualCountsPiecesNotExact),
    };

    // The outside review of 8 December 2026, A-2 (ADR-D03.28): the Residual said "n of N not exact" with n the
    // positions not at Home, so a piece at Home in a wrong orientation was missed, and the expansion's "Exactly
    // solved" was N less that n. n is the count of pieces not exact: those not at Home and those at Home that are not
    // exact, a count the state's provider gives. Where it is not given and a class says there may be some, the words
    // state positions and "Exactly solved" is unknown.
    private static void D03ReviewA2TheResidualCountsPiecesNotExact()
    {
        var demo = new SolvingDemo(Atlas); Check(demo.Show("mid"), "the mid-solve state");
        SolvingState state = demo.State; int orbit = state.Orbit; OrbitResidual r = state.Residual;
        int pieces = state.Atlas.Orbits[orbit].Pieces; string name = OrbitAtlas.Name(orbit);
        string Row(string row) => state.Classes(orbit).Single(found => found.Class == row).Numeral;
        string Cell() => state.Cells().Single(cell => cell.Slot == "residual").Value;
        // The review's example: 3 displaced and 2 misoriented at Home are 5 pieces not exact.
        (r.NotHome, r.WrongBuffer, r.Orientation, r.UnknownFrames, r.HomeNotExact) = (3, 0, 2, 0, 2);
        Equal(state.ResidualReading(orbit), $"{name} \u00b7 5 of {pieces} not exact", "3 displaced and 2 misoriented at Home");
        Check(r.NotExact == 5 && r.Quantity == 5 && r.Solved(pieces) == pieces - 5 && r.Level(pieces) == 5 / (double)pieces && Cell() == "5", "the numeral, the rail's length and the reading are not the one count");
        Check(Row("Exactly solved") == (pieces - 5).ToString(CultureInfo.InvariantCulture) && Row("Positions not at Home") == "3" && Row("Orientation errors") == "2", "the expansion's classes");
        // The count is not given and a class says there may be such pieces: the words state positions.
        r.HomeNotExact = null;
        Equal(state.ResidualReading(orbit), $"{name} \u00b7 3 of {pieces} not at Home, not exact", "a count that is not known");
        Check(r.NotExact == null && r.Quantity == 3 && r.Solved(pieces) == null && Row("Exactly solved") == "unknown" && Cell() == "3" && r.Level(pieces) == 3 / (double)pieces, "an unknown count of pieces was stated");
        r.Orientation = 0; r.UnknownFrames = null;
        Equal(state.ResidualReading(orbit), $"{name} \u00b7 3 of {pieces} not at Home, not exact", "an unknown class");
        // No class says more: the positions not at Home are the pieces not exact.
        r.UnknownFrames = 0;
        Equal(state.ResidualReading(orbit), $"{name} \u00b7 3 of {pieces} not exact", "no orientation error and no unknown frame");
        Check(r.NotExact == 3 && Row("Exactly solved") == (pieces - 3).ToString(CultureInfo.InvariantCulture), "the pieces not exact with no class beside");
        // Every position at Home and two pieces misoriented there: two pieces are not exact, and the orbit is not solved.
        (r.NotHome, r.Orientation, r.HomeNotExact) = (0, 2, 2);
        Equal(state.ResidualReading(orbit), $"{name} \u00b7 2 of {pieces} not exact", "two pieces at Home, misoriented");
        Check(!r.ExactlySolved && r.Level(pieces) > 0, "an orbit with misoriented pieces reads solved");
        (r.Orientation, r.HomeNotExact) = (0, 0);
        Check(r.ExactlySolved && state.ResidualReading(orbit) == $"{name} \u00b7 0 of {pieces} not exact", "an exact orbit");
        // The sample gives its count: its orientation errors are of pieces not at Home, so its screens read as before.
        foreach (string id in new[] { "mid", "endgame", "fresh" })
        {
            var fresh = new SolvingDemo(Atlas); Check(fresh.Show(id), "no demo state " + id);
            foreach (OrbitResidual sample in fresh.State.Residuals.Values)
                Check(sample.NotHome == null ? sample.HomeNotExact == null && sample.NotExact == null : sample.HomeNotExact == 0 && sample.NotExact == sample.NotHome, id + ": the sample's count of pieces not exact");
        }
    }

    // The outside review of 8 December 2026, A-4 (the human-solve boundary, analysis only): with no selection in the
    // Library, the tools that read an operation reported on the Library's first macro, which the solver never
    // selected. They are refused with the words that ask for a selection, as Cycles is.
    private static void D03ReviewA4AToolReadsOnlyTheMacroTheSolverSelected()
    {
        SolvingState state = new SolvingDemo(Atlas).State;
        var library = new LibraryModel();
        var tools = new BuiltInTools(new ReleaseRecord());
        Equal(library.Selected, "Three-cycle A", "the Library's first selection");
        Equal(BuiltInTools.Operation(library, state).Macro?.Name, "Three-cycle A", "the operation the tools read");
        // The review's case: the Library filtered to no row, then Protection check.
        library.SetFilter("no record has these words");
        Check(library.Shown.Count == 0 && library.Current == null, "the filter left a selection");
        (LibraryRecord? macro, string? name, string? why) = BuiltInTools.Operation(library, state);
        Check(macro == null && name == null && why == BuiltInTools.NeedsMacro && why == CyclesTool.NoOperation, "an operation was read with no selection: " + name);
        foreach (BuiltInTool kind in new[] { BuiltInTool.ProtectionCheck, BuiltInTool.MacroFacts, BuiltInTool.CompareMacros })
        {
            Equal(tools.Run(kind, state, library), BuiltInTools.NeedsMacro, kind + " with no selection");
            ToolShown shown = tools.Shown(kind, state, library);
            Check(tools.Slot(kind).State == SlotState.Refused && shown.Lines.Count == 0 && shown.Signatures.Count == 0, kind + " shows a macro the solver did not select");
        }
        Check(tools.Shown(BuiltInTool.CompareMacros, state, library).Others.SequenceEqual(new[] { "Three-cycle A", "Swap pair B", "Orient twin" }), "the macros to compare with, with none selected");
        // The tools that read the state and the orbit need no selection.
        Check(tools.Run(BuiltInTool.Residuals, state, library) == null && tools.Run(BuiltInTool.Structure, state, library) == null, "a tool that reads no operation was refused");
        // With the filter gone the Library selects its first row again, and the tools read that selection.
        library.SetFilter("");
        Check(library.Selected == "Three-cycle A" && tools.Run(BuiltInTool.ProtectionCheck, state, library) == null
            && tools.Shown(BuiltInTool.ProtectionCheck, state, library).Lines[0].StartsWith("Three-cycle A: ", StringComparison.Ordinal), "the selection's check did not run");
    }

    // B17 (ADR-D01.71; D03-S-14): the Timer's one row. The toggle starts a paused timer and pauses a running one, so
    // it is never refused; it keeps the time as the table's two rows do, raises one change each time, and the two
    // rows keep their refusals beside it. The row is a draft row with no key: the clause says "one key" and names none.
    private static void D03B17TheTimersOneRowStartsAndPauses()
    {
        var timer = new SessionTimer(); int changes = 0;
        timer.Changed += () => changes++;
        Check(timer.Toggle(10) && timer.Running && timer.Row == "session.timer.stop", "the toggle did not start a paused timer");
        Equal(timer.Elapsed(14), 4.0, "the time after four seconds");
        Check(!timer.Toggle(14) && !timer.Running && timer.Row == "session.timer.start", "the toggle did not pause a running timer");
        Equal(timer.Elapsed(100), 4.0, "a paused timer's time");
        Check(timer.Toggle(100) && timer.Elapsed(103) == 7.0, "the toggle started again and lost the time: " + timer.Elapsed(103));
        Equal(changes, 3, "one change for each toggle");
        // The table's rows beside it: each still refuses the half that is already so, and the toggle follows either.
        Equal(timer.Start(104), "the timer is already running", "Start on a running timer");
        // The outside review's U-12: the two refusals have names, so a host can withdraw one when the timer changes.
        Check(SessionTimer.IsRefusal(SessionTimer.AlreadyRunning) && SessionTimer.IsRefusal("the timer is already paused")
            && !SessionTimer.IsRefusal("Applied the layout Stacked"), "the timer's refusals are not told from another notice");
        Equal(timer.Stop(105), null, "Stop on a running timer");
        Equal(timer.Stop(106), "the timer is already paused", "Stop on a paused timer");
        Check(timer.Toggle(110) && !timer.Toggle(111) && timer.Elapsed(200) == 10.0, "the toggle after the table's rows: " + timer.Elapsed(200));
        Equal(changes, 6, "a refused row raises no change");

        // The row: one draft row of ADR-D03's list, named by the model, with no argument and no key.
        Equal(SessionTimer.ToggleRow, "session.timer.toggle", "the row's id");
        using var drafts = System.Text.Json.JsonDocument.Parse(System.IO.File.ReadAllText(FileAt("data/design/command-rows-d03.json")));
        System.Text.Json.JsonElement[] rows = drafts.RootElement.GetProperty("commands").EnumerateArray().Where(r => r.GetProperty("id").GetString() == SessionTimer.ToggleRow).ToArray();
        Check(rows.Length == 1 && rows[0].GetProperty("label").GetString() == "Start or pause timer" && rows[0].GetProperty("kind").GetString() == "workspace"
            && rows[0].GetProperty("request").GetString() == "CR-D03-23" && !rows[0].TryGetProperty("key", out _), "the toggle is not one draft row with its request and no key");
        using var keys = System.Text.Json.JsonDocument.Parse(System.IO.File.ReadAllText(FileAt("data/design/keymap-d03.json")));
        Check(!keys.RootElement.GetRawText().Contains(SessionTimer.ToggleRow, StringComparison.Ordinal), "the D03 key overlay binds the Timer's row");
    }

    // B16 (ADR-D01.15; D03-P-27): entries of the move history as a reference a row names ("history:<ids>"), as a word
    // and as script text. The entries are read in their order in the history, an undone entry is an entry of the
    // line still, an entry on a kept branch is none, and reading changes nothing. The lab's registry takes the one
    // copy row from ADR-D03's draft file, and no key is bound to it.
    private static void D03B16HistoryEntriesAreAWordAndScriptText()
    {
        var moves = new MoveHistory();
        string a = Twist(117, 2, 1), b = Twist(4, 0, -1), c = Twist(30, 5, 2);
        HistoryEntry one = moves.Commit("hand", "first", "10:00", "commit first", new[] { a })!;
        HistoryEntry two = moves.Commit("macro", "Three-cycle A", "10:01", "commit Three-cycle A", new[] { b, c, a })!;
        HistoryEntry three = moves.Commit("script", "sweep", "10:02", "commit sweep", new[] { c })!;
        int revision = moves.Revision, actions = moves.Actions.Count;

        // The reference: the prefix, the ids with commas between them, and a name that may follow.
        Check(HistoryWord.Names("history:t-0001") && HistoryWord.Names("  history:t-0001 Name") && !HistoryWord.Names(null) && !HistoryWord.Names("macro:x") && !HistoryWord.Names("t-0001"),
            "what names entries of the history");
        Equal(HistoryWord.Of(two), "history:" + two.Id); Equal(HistoryWord.Of(new[] { one.Id, three.Id }), $"history:{one.Id},{three.Id}");
        (IReadOnlyList<string> ids, string? name) = HistoryWord.Split($" history:{three.Id},{one.Id},{three.Id}   My macro 2 ");
        Sequence(ids, new[] { three.Id, one.Id }, "the ids, each once"); Equal(name, "My macro 2", "the name after the ids");
        Check(HistoryWord.Split("history:" + one.Id) is { Ids.Count: 1, Name: null } && HistoryWord.Split("history:") is { Ids.Count: 0, Name: null } && HistoryWord.Split(null).Ids.Count == 0
            && HistoryWord.Split(one.Id).Ids.SequenceEqual(new[] { one.Id }), "a reference with no name, with no ids, and ids alone");
        // The read's major of #513: a comma may have spaces on either side, and the name begins only at a word that no
        // comma leads to. Before, "t-0001, t-0003" read as the entry t-0001 with the name "t-0003".
        (string Text, string[] Ids, string? Name)[] spaced =
        {
            ($"history:{one.Id}, {three.Id} name", new[] { one.Id, three.Id }, "name"),
            ($"history:{one.Id} ,{three.Id}", new[] { one.Id, three.Id }, null),
            ($"history:{one.Id} , {three.Id}  My macro 2", new[] { one.Id, three.Id }, "My macro 2"),
            ($"history: {one.Id},{three.Id}", new[] { one.Id, three.Id }, null),
            ($"history:{one.Id}, {three.Id}", new[] { one.Id, three.Id }, null),
            ($"history:{one.Id},", new[] { one.Id }, null),
            ($"history:{one.Id}, ,{three.Id},  ", new[] { one.Id, three.Id }, null),
            ($"history:{one.Id} A name, with a comma", new[] { one.Id }, "A name, with a comma"),
            ($"history:{one.Id}, Name", new[] { one.Id, "Name" }, null),
            ("history:   ", Array.Empty<string>(), null),
        };
        foreach ((string text, string[] wanted, string? rest) in spaced)
        {
            (IReadOnlyList<string> read, string? named) = HistoryWord.Split(text);
            Check(read.SequenceEqual(wanted) && named == rest, $"\"{text}\" reads as [{string.Join(" ", read)}] and the name \"{named}\"");
        }
        Check(HistoryWord.Find(moves, $"history:{one.Id}, {three.Id}").Select(entry => entry.Id).SequenceEqual(new[] { one.Id, three.Id })
            && HistoryWord.Word(HistoryWord.Find(moves, $"history:{one.Id} ,{three.Id} Both")).Count == one.Moves.Count + three.Moves.Count
            && HistoryWord.Reason(moves, $"history:{one.Id}, Name") == HistoryWord.NoSuch("Name"), "a spaced list does not name both entries, or a word after a comma is not an id");

        // Why a reference names no entries: none named, or one the line does not have.
        Equal(HistoryWord.Reason(moves, null), HistoryWord.NoEntry); Equal(HistoryWord.Reason(moves, "history:"), HistoryWord.NoEntry);
        Equal(HistoryWord.Reason(moves, $"history:{one.Id},t-0099 Name"), HistoryWord.NoSuch("t-0099")); Equal(HistoryWord.NoSuch("t-0099"), "the move history has no entry t-0099");
        Equal(HistoryWord.Reason(moves, HistoryWord.Of(two)), null);
        Check(HistoryWord.Find(moves, "history:t-0099").Count == 0 && HistoryWord.Find(moves, $"history:{one.Id},t-0099").Count == 0 && HistoryWord.Find(moves, null).Count == 0,
            "entries found for a reference that names none");

        // The entries come in their order in the history, whatever order they are named in.
        Sequence(HistoryWord.Find(moves, $"history:{three.Id},{one.Id} Name"), new[] { one, three }, "the entries' order");
        Sequence(HistoryWord.Word(HistoryWord.Find(moves, $"history:{three.Id},{two.Id}")), new[] { b, c, a, c }, "the entries' word");
        Equal(HistoryWord.Said(new[] { one, three }), $"{one.Id}, {three.Id}");

        // Script text: for each entry a comment that names it, then one statement for each move.
        Equal(HistoryWord.Script(two), $"# {two.Id}: Three-cycle A (macro, 10:01)\n{b};\n{c};\n{a};\n");
        Equal(HistoryWord.Script(new[] { one, three }), $"# {one.Id}: first (hand, 10:00)\n{a};\n# {three.Id}: sweep (script, 10:02)\n{c};\n");
        Check(HistoryWord.Script(new[] { one, two, three }).Split('\n', StringSplitOptions.RemoveEmptyEntries).All(line => line.StartsWith("# ", StringComparison.Ordinal) || line.EndsWith(");", StringComparison.Ordinal)),
            "a line of the script text is neither a comment nor a statement");
        Check(moves.Revision == revision && moves.Actions.Count == actions && moves.Entries.Count == 3, "reading the history changed it");

        // An undone entry is an entry of the line still; after a commit in its place it is on a kept branch, and none.
        Check(moves.Undo() && HistoryWord.Reason(moves, HistoryWord.Of(three)) == null && HistoryWord.Find(moves, HistoryWord.Of(three)).Single() == three, "an undone entry is not found");
        HistoryEntry other = moves.Commit("hand", "other", "10:03", "commit other", new[] { b })!;
        Check(moves.Branches.Count == 1 && HistoryWord.Reason(moves, HistoryWord.Of(three)) == HistoryWord.NoSuch(three.Id) && HistoryWord.Find(moves, HistoryWord.Of(other)).Single() == other,
            "an entry on a kept branch is still found, or the new entry is not");

        // The lab's registry takes the copy row, and only it, from ADR-D03's draft file. It has no key.
        CommandRegistry registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        int rows = registry.Order.Count;
        Check(!registry.Commands.ContainsKey(HistoryWord.CopyRow), "the table has history.copy: take the draft row out of command-rows-d03.json");
        HistoryRows.AddDrafts(registry, Read("data/design/command-rows-d03.json")); HistoryRows.AddDrafts(registry, Read("data/design/command-rows-d03.json"));
        Check(registry.Order.Count == rows + 1 && registry.Commands[HistoryWord.CopyRow] is { Label: "Copy history entries as script", Kind: "app" }, "the registry did not take the one copy row");
        Refuse(() => HistoryRows.AddDrafts(new CommandRegistry(), "{\"commands\": []}"), HistoryWord.CopyRow);
        CommandRegistry lab = LabRegistry();
        Equal(Keymap.Parse(Read("data/design/keymap.json"), lab).KeysFor(HistoryWord.CopyRow, null), "", "a key is bound to the copy row");
        IconSet icons = IconSet.Parse(Read("data/design/icons.json"));
        Check(icons.Icons["history.copy"] is { Glyph: "copy", Fallback: "C" } && icons.Icons["history.replay"] is { Glyph: "repeat-2", Fallback: "R" }, "the two tools' icons");
        Equal(CommandIcons.Parse(Read("data/design/command-icons.json")).Icons[HistoryWord.CopyRow], "history.copy");
    }

    // B14 (ADR-D01.76; ADR-D01.61; ADR-D01.70; D03-S-17, D03-S-02, D03-S-13): Residuals, Protection check, Macro facts,
    // Compare macros and Structure on sample results. With Setup search and Cycles they are the seven shipped tools.
    // Each has its class and its record and refuses without them. Each fills a tool slot: not run, then a result
    // that answers the request, stale when its input is no longer the one on screen, and shown again back at it.
    // Release numbers are one sequence. A tool that speaks of a macro shows the Library's signature of it. Unknown
    // is never zero. The tools read: the state and the Library's selection are as they were, and Compare macros
    // names no better macro.
    private static void D03B14EachBuiltInToolFillsItsSlotAndOnlyReads()
    {
        var demo = new SolvingDemo(Atlas);
        SolvingState state = demo.State;
        int revision = state.Revision, working = state.Orbit;
        var library = new LibraryModel();
        var releases = new ReleaseRecord();
        var tools = new BuiltInTools(releases);
        BuiltInTool[] kinds = BuiltInTools.Table.Select(row => row.Kind).ToArray();
        ToolShown Shown(BuiltInTool kind) => tools.Shown(kind, state, library);

        // The seven shipped tools, by the names the solver sees in the Library.
        Check(BuiltInTools.Table.Select(row => row.Name).Concat(new[] { SetupSearch.Declared.Name, CyclesTool.Name }).OrderBy(name => name, StringComparer.Ordinal)
            .SequenceEqual(LibraryModel.Sample.Where(record => record.Kind == LibraryKind.BuiltInTool).Select(record => record.Name).OrderBy(name => name, StringComparer.Ordinal)),
            "the tools are not the Library's seven built-in tools");
        Check(kinds.Length == 5 && kinds.Distinct().Count() == 5 && BuiltInTools.Table.Select(row => row.PanelId).Distinct().Count() == 5, "the five tools and their panels");
        foreach (BuiltInTool kind in kinds)
        {
            ToolDeclaration tool = tools.Tool(kind);
            Check(tool.Refusal() == null && tool.Class != null && tool.Principle is { Sample: true } && tool.Name == BuiltInTools.Name(kind), kind + " ships without its class or its record");
            Check(BuiltInTools.Of(BuiltInTools.PanelId(kind)) == kind && tools.Slot(kind).Id == BuiltInTools.PanelId(kind), kind + "'s panel does not name it");
            ToolShown empty = Shown(kind);
            Check(tools.Slot(kind).State == SlotState.Empty && empty.Word.Text == "not run" && empty.Lines.Count == 0 && !empty.Stale && empty.Tool == tool, kind + " shows a result before it is run");
        }
        Check(tools.Tool(BuiltInTool.ProtectionCheck).Class == BoundaryClass.Protection && tools.Tool(BuiltInTool.Residuals).Class == BoundaryClass.Analysis, "the tools' boundary classes");
        Check(BuiltInTools.Of(CyclesTool.PanelId) == null && BuiltInTools.Of("census.orbits") == null, "a panel that is no tool's names a tool");

        // Residuals: every orbit, the unknown ones as unknown and never as solved.
        Check(tools.Run(BuiltInTool.Residuals, state, library) == null && tools.Slot(BuiltInTool.Residuals).State == SlotState.Ready, "Residuals did not fill its slot");
        IReadOnlyList<string> residuals = Shown(BuiltInTool.Residuals).Lines;
        int unknown = state.Atlas.Orbits.Count(orbit => !state.Residuals[orbit.Id].Known), solved = state.Atlas.Orbits.Count(orbit => state.Residuals[orbit.Id].ExactlySolved);
        Check(residuals[0] == "Orbits: " + solved + " of " + state.Atlas.Orbits.Count + " exactly solved" + (unknown > 0 ? ", " + unknown + " unknown" : "") && residuals[^1] == BuiltInTools.SampleLine
            && residuals.Count(line => line.EndsWith(": unknown", StringComparison.Ordinal)) == unknown && residuals.Count == 2 + state.Atlas.Orbits.Count - solved,
            "Residuals reads " + string.Join(" | ", residuals));
        Check(Shown(BuiltInTool.Residuals).Word.Text == residuals.Count + " lines" && Shown(BuiltInTool.Residuals).Signatures.Count == 0, "Residuals' word, or a signature it has no macro for");

        // Structure: the working orbit's facts. Its release follows Residuals': one sequence.
        long first = tools.Slot(BuiltInTool.Residuals).Latest ?? -1;
        Check(tools.Run(BuiltInTool.Structure, state, library) == null && tools.Slot(BuiltInTool.Structure).Latest == first + 1, "the tools' releases are not one sequence");
        IReadOnlyList<string> structure = Shown(BuiltInTool.Structure).Lines;
        Check(structure[0] == OrbitAtlas.Name(working) + ": " + state.Facts.Pieces + " pieces" && structure[1] == "Orientation group: " + state.Facts.Orientation
            && structure[2] == "Stage " + state.Facts.Stage + " of " + state.Atlas.Orbits.Count && structure[3].StartsWith("Touches: ", StringComparison.Ordinal), "Structure reads " + string.Join(" | ", structure));

        // Macro facts: the selected macro, with the Library's signature of it.
        Equal(library.Selected, "Three-cycle A", "the Library's first selection");
        Check(tools.Run(BuiltInTool.MacroFacts, state, library) == null, "Macro facts did not run");
        ToolShown facts = Shown(BuiltInTool.MacroFacts);
        Check(facts.Lines[0] == "Three-cycle A: 4 twists, 4 after reduction" && facts.Lines.Contains("O28: 12 of 1440 pieces moved") && facts.Lines.Contains("O17: no piece moved")
            && facts.Lines.Contains(BuiltInTools.OtherOrbits) && facts.Lines[^1] == SampleCheck.Mark.Trim(), "Macro facts reads " + string.Join(" | ", facts.Lines));
        LibraryRecord macro = LibraryModel.Sample.First(record => record.IsMacro);
        Check(facts.Signatures.Count == 1 && facts.Signatures[0].Macro == macro.Name
            && LibraryModel.SignatureText(facts.Signatures[0].Signature) == LibraryModel.SignatureText(LibraryModel.Signature(macro.Word, state.Atlas.StageOrder)), "Macro facts does not show the Library's signature");

        // Protection check: a pass and a fail are both results; a word that cannot be evaluated is refused.
        Check(tools.Run(BuiltInTool.ProtectionCheck, state, library) == null, "Protection check did not run");
        Check(Shown(BuiltInTool.ProtectionCheck).Lines.SequenceEqual(new[] { "Three-cycle A: Protected orbits untouched." + SampleCheck.Mark, "Protected: O17 (sample orbit 4, locked)" }),
            "Protection check reads " + string.Join(" | ", Shown(BuiltInTool.ProtectionCheck).Lines));
        var own = new LibraryModel(new[]
        {
            new LibraryRecord("Breaker", LibraryKind.Macro, new[] { "twist(cell 3, axis 0, +1)" }, "moves the locked sample orbit"),
            new LibraryRecord("Typed", LibraryKind.Macro, new[] { "R U R'" }, "no typed twists"),
        });
        var checks = new BuiltInTools(releases);
        Check(checks.Run(BuiltInTool.ProtectionCheck, state, own) == null && checks.Slot(BuiltInTool.ProtectionCheck).State == SlotState.Ready
            && checks.Shown(BuiltInTool.ProtectionCheck, state, own).Lines[0] == "Breaker: Would move protected sample orbit 4: 2 pieces." + SampleCheck.Mark, "a failed check is not a result");
        Check(own.Select("Typed") == null && checks.Run(BuiltInTool.ProtectionCheck, state, own) == SampleCheck.NotTwists && checks.Slot(BuiltInTool.ProtectionCheck).State == SlotState.Refused
            && checks.Shown(BuiltInTool.ProtectionCheck, state, own).Lines.Count == 0 && checks.Run(BuiltInTool.MacroFacts, state, own) == SampleCheck.NotTwists, "a word that cannot be evaluated is not refused");

        // Compare macros: refused until it has another macro; then both macros' facts side by side, in orbit-id order.
        Check(tools.Run(BuiltInTool.CompareMacros, state, library) == BuiltInTools.NeedsOther && tools.Slot(BuiltInTool.CompareMacros).State == SlotState.Refused, "Compare macros ran with one macro");
        Check(Shown(BuiltInTool.CompareMacros).Others.SequenceEqual(new[] { "Swap pair B", "Orient twin" }) && Shown(BuiltInTool.CompareMacros).Other == null, "the macros to compare with");
        Check(tools.Compare("Three-cycle A", library) == null && tools.Run(BuiltInTool.CompareMacros, state, library) == BuiltInTools.NeedsOther, "a macro is compared with itself");
        Check(tools.Compare("Corner block", library) == BuiltInTools.NeedsOther && tools.Compare(null, library) == BuiltInTools.NeedsOther && tools.Other == "Three-cycle A", "a record that is no macro is taken to compare with");
        Check(tools.Compare("Swap pair B", library) == null && tools.Run(BuiltInTool.CompareMacros, state, library) == null, "Compare macros did not run with two macros");
        ToolShown compare = Shown(BuiltInTool.CompareMacros);
        string[] orbits = compare.Lines.Where(line => line.Length > 4 && line[0] == 'O' && char.IsDigit(line[1]) && line[3] == ':').Select(line => line.Substring(0, 3)).ToArray();
        Check(compare.Lines[0] == "Three-cycle A and Swap pair B" && compare.Lines[1] == "Twists: 4 and 3" && orbits.SequenceEqual(new[] { "O11", "O17", "O28", "O33", "O34" })
            && compare.Lines.Contains("O17: no piece moved by either") && compare.Lines.Count(line => line.StartsWith("Effect signatures: ", StringComparison.Ordinal)) == 1
            && compare.Lines.Contains(BuiltInTools.OtherOrbits) && compare.Other == "Swap pair B", "Compare macros reads " + string.Join(" | ", compare.Lines));
        Check(compare.Signatures.Select(s => s.Macro).SequenceEqual(new[] { "Three-cycle A", "Swap pair B" }), "Compare macros does not show both macros' signatures");
        foreach (string word in new[] { "better", "best", "worse", "prefer", "recommend", "shorter", "winner" })
            Check(!compare.Lines.Any(line => line.Contains(word, StringComparison.OrdinalIgnoreCase)), "Compare macros ranks: " + word);

        // Stale and back: another selection makes the macro's result stale, with its lines kept; back at the macro it
        // shows again, with no new request.
        long latest = tools.Slot(BuiltInTool.MacroFacts).Latest ?? -1;
        Check(library.Select("Orient twin") == null, "the third sample macro is not in the Library");
        tools.Follow(state, library);
        ToolShown stale = Shown(BuiltInTool.MacroFacts);
        Check(tools.Slot(BuiltInTool.MacroFacts).State == SlotState.Stale && stale.Stale && stale.Word.Text == "stale" && stale.Lines.SequenceEqual(facts.Lines)
            && stale.Signatures.Single().Macro == "Orient twin", "a result for another macro does not go stale");
        Check(tools.Slot(BuiltInTool.Residuals).State == SlotState.Ready && tools.Slot(BuiltInTool.Structure).State == SlotState.Ready, "a tool that reads no macro went stale with the selection");
        Check(library.Select("Three-cycle A") == null, "the first sample macro is not in the Library");
        tools.Follow(state, library);
        Check(tools.Slot(BuiltInTool.MacroFacts).State == SlotState.Ready && !Shown(BuiltInTool.MacroFacts).Stale && tools.Slot(BuiltInTool.MacroFacts).Latest == latest
            && tools.Slot(BuiltInTool.CompareMacros).State == SlotState.Ready, "back at its input a result does not show again");
        // Another state: Residuals answers the state it was run on.
        demo.NextState();
        tools.Follow(demo.State, library);
        Check(demo.State != state && tools.Slot(BuiltInTool.Residuals).State == SlotState.Stale && tools.Shown(BuiltInTool.Residuals, demo.State, library).Stale, "Residuals did not go stale with the state");

        // A tool without its declaration refuses every run.
        var bare = new BuiltInTools(new ReleaseRecord(), kind => new ToolDeclaration(BuiltInTools.Name(kind), null, null));
        Check(bare.Run(BuiltInTool.Residuals, state, library) == "Residuals ships without its BoundaryClass and its PrincipleRecord" && bare.Slot(BuiltInTool.Residuals).State == SlotState.Refused
            && bare.Shown(BuiltInTool.Residuals, state, library).Lines.Count == 0, "a tool without its declaration ran");

        // The tools read.
        Check(state.Revision == revision && state.Orbit == working && library.Selected == "Three-cycle A", "a tool changed the state or the Library's selection");
    }

    // B13 (ADR-D03.33; ADR-D01.76; T3-Q7 (A); D03-S-17): Cycles on the sample rule. The read covers the orbits the
    // sample check measures and moves as many pieces of each as the effect signature counts; every other orbit is
    // unknown, and a known zero is said as no piece moving. Before, Operation and After share one layout of fixed
    // positions that reads the cycles only; only Operation has arrows, one from each slot to the slot its piece goes
    // to, and After is Before carried along them. A read that is no set of cycles, a word the rule cannot evaluate
    // and a tool without its declaration are refused with the reason. The read changes nothing.
    private static void D03B13CyclesSharesOneLayoutAndOnlyOperationDrawsArrows()
    {
        var demo = new SolvingDemo(Atlas);
        SolvingState state = demo.State;
        int revision = state.Revision, working = state.Orbit; int? target = state.Target;
        LibraryRecord macro = LibraryModel.Sample.First(record => record.IsMacro);
        Equal(macro.Name, "Three-cycle A", "the first sample macro");

        // Every sample macro on every covered orbit: a set of cycles that holds what the signature counts.
        foreach (LibraryRecord word in LibraryModel.Sample.Where(record => record.IsMacro))
        {
            var covered = SampleCycles.Orbits(word.Word) ?? throw new InvalidOperationException(word.Name + " has no sample read");
            Check(covered.Select(o => o.Orbit).SequenceEqual(SampleCheck.RailOrbits.OrderBy(o => o)), "the read's orbits are not the sample check's, in orbit-id order");
            IReadOnlyList<OrbitEffect> effects = SampleCheck.Effects(word.Word)!;
            foreach ((int orbit, int moved) in covered)
            {
                Equal(moved, effects[SampleCheck.RailOrbits.ToList().IndexOf(orbit)].Moved, word.Name + ": the read and the signature count differently on " + OrbitAtlas.Name(orbit));
                CyclesRead read = SampleCycles.Read(word.Name, word.Word, orbit, state) ?? throw new InvalidOperationException("a covered orbit has no read");
                Check(read.Problem() == null, word.Name + ": the sample read is no set of cycles: " + read.Problem());
                Equal(read.Moved + read.InPlace, moved, word.Name + ": the cycles hold other pieces than the signature counts on " + OrbitAtlas.Name(orbit));
                Check(read.Sample && read.InPlace is 0 or 1 && read.Cycles.All(cycle => cycle.Count is 2 or 3), word.Name + ": the sample read's shape");
                if (read.Before is { } pieces && read.After is { } carried)
                    Check(carried.Values.OrderBy(p => p).SequenceEqual(pieces.Values.OrderBy(p => p)), word.Name + ": a piece is lost or made");
            }
        }

        var orbits = SampleCycles.Orbits(macro.Word)!;
        // The locked sample orbit: a known zero, said as no piece moving and never as unknown.
        int locked = SampleCheck.RailOrbits[SampleCheck.Locked];
        CyclesRead none = SampleCycles.Read(macro.Name, macro.Word, locked, state)!;
        Check(none.Cycles.Count == 0 && none.InPlace == 0 && none.Summary == "No piece of " + OrbitAtlas.Name(locked) + " goes to another slot", "a known zero does not read as no piece moving");
        CyclesShown still = CyclesTool.Of(macro.Name, macro.Word, state, locked);
        Check(still.Drawn is { Cycles.Count: 0 } && still.Orbit == locked && still.Lines.Count == 1 && still.Lines[0] == none.Summary + SampleCycles.Mark, "the panel's words for a known zero");
        // An orbit the rule does not cover is unknown: it has no read, and a pick of it is not shown.
        int outside = Atlas.Orbits.Select(o => o.Id).First(id => !SampleCheck.RailOrbits.Contains(id));
        Check(SampleCycles.Read(macro.Name, macro.Word, outside, state) == null, "an orbit the rule does not cover has a read");
        Check(CyclesTool.NotCovered(outside).EndsWith(": unknown", StringComparison.Ordinal), "an orbit that is not covered does not read as unknown");
        int first = orbits.Any(o => o.Orbit == working) ? working : orbits.First(o => o.Moved > 0).Orbit;
        Equal(CyclesTool.Of(macro.Name, macro.Word, state, null).Orbit, first, "the orbit shown without a pick");
        Equal(CyclesTool.Of(macro.Name, macro.Word, state, outside).Orbit, first, "a pick the read does not cover is shown");
        // A word the rule cannot evaluate, and no operation at all, are refused with the reason.
        Check(SampleCycles.Orbits(new[] { "R U R'" }) == null, "a word that is not typed twists has a read");
        CyclesShown typed = CyclesTool.Of("typed", new[] { "R U R'" }, state, null);
        Check(typed.Drawn == null && typed.Orbits.Count == 0 && typed.Lines.Single() == CyclesTool.Refused + SampleCheck.NotTwists, "a word that cannot be evaluated is not refused with its reason");
        CyclesShown nothing = CyclesTool.Of(null, null, state, null);
        Check(nothing.Drawn == null && nothing.Title == CyclesTool.Name && nothing.Lines.Single() == CyclesTool.Refused + CyclesTool.NoOperation, "no operation is not refused with its reason");

        // Three-cycle A on O28: twelve pieces in four cycles of three.
        CyclesShown shown = CyclesTool.Of(macro.Name, macro.Word, state, 28);
        CyclesRead six = shown.Drawn ?? throw new InvalidOperationException("the sample macro has no read on O28: " + shown.Refusal);
        Equal(shown.Title, "Three-cycle A on O28", "the panel's title");
        Equal(six.Summary, "12 pieces in 4 cycles: 4 of length 3", "the read's summary");
        Check(shown.Lines[0] == six.Summary + SampleCycles.Mark && shown.Lines.Skip(1).Take(4).SequenceEqual(Enumerable.Range(0, 4).Select(six.CycleLine))
            && shown.Lines[^1] == CyclesTool.Legend && shown.Lines.Count == 6, "the panel's words: " + string.Join(" | ", shown.Lines));
        Check(six.CycleLine(0) == "Cycle 1: (" + string.Join(" ", six.Cycles[0]) + ")", "a cycle is not in cycle notation");

        // One layout of fixed positions: each slot once, inside the pane, no two at one place; it reads the cycles
        // only, so the three panes share it.
        IReadOnlyList<CyclePlace> places = CyclesTool.Places(six);
        Check(places.Select(p => p.Slot).SequenceEqual(six.Cycles.SelectMany(cycle => cycle)), "the layout does not hold each slot once, in the read's order");
        Check(places.All(p => p.X > 0 && p.X < 1 && p.Y > 0 && p.Y < 1), "a place is outside the pane");
        Check(places.Select(p => (Math.Round(p.X, 6), Math.Round(p.Y, 6))).Distinct().Count() == places.Count, "two slots share a place");
        Check(CyclesTool.Places(six with { Before = null }).SequenceEqual(places) && CyclesTool.Places(six).SequenceEqual(places), "the layout is not fixed by the cycles alone");

        // Only Operation has arrows; After is Before carried along them.
        Check(CyclesTool.Arrows(six, CyclesPane.Before).Count == 0 && CyclesTool.Arrows(six, CyclesPane.After).Count == 0, "a pane other than Operation has arrows");
        var arrows = CyclesTool.Arrows(six, CyclesPane.Operation);
        Check(arrows.Count == six.Moved && arrows.Select(a => a.From).Distinct().Count() == six.Moved && arrows.Select(a => a.To).Distinct().Count() == six.Moved,
            "Operation does not have one arrow from each slot and one to each");
        IReadOnlyDictionary<int, int> before = six.Before ?? throw new InvalidOperationException("the state does not know O28's pieces"), after = six.After!;
        Check(arrows.All(a => after[a.To] == before[a.From]), "After is not Before carried along the arrows");
        int slot = six.Cycles[0][0];
        Check(CyclesTool.Text(six, CyclesPane.Before, slot) == CyclesTool.N(before[slot]) && CyclesTool.Text(six, CyclesPane.After, slot) == CyclesTool.N(after[slot])
            && CyclesTool.Text(six, CyclesPane.Operation, slot) == null, "a pane's words at a slot");
        Check(CyclesTool.Panes.Select(p => p.Word).SequenceEqual(new[] { "Before", "Operation", "After" }), "the panes' names and order");

        // Pieces that are unknown: the slots show without them, and the panel says so. Unknown is no piece number.
        CyclesRead blind = SampleCycles.Read(macro.Name, macro.Word, 28, null)!;
        Check(blind.Before == null && blind.After == null && blind.Cycles.Count == six.Cycles.Count && CyclesTool.Text(blind, CyclesPane.Before, slot) == CyclesTool.UnknownPiece
            && CyclesTool.Text(blind, CyclesPane.After, slot) == CyclesTool.UnknownPiece && CyclesTool.Arrows(blind, CyclesPane.Operation).Count == blind.Moved, "unknown pieces do not show as unknown");
        Check((shown with { Read = blind }).Lines.Contains(CyclesTool.PiecesUnknown(28)), "the panel does not say that the pieces are unknown");

        // A read that is no set of cycles is refused with its reason, and nothing is drawn from it.
        IReadOnlyList<IReadOnlyList<int>> Of(params int[][] cycles) => cycles;
        Equal((six with { Cycles = Of(new[] { 1, 2 }, new[] { 2, 3 }), Before = null }).Problem(), "slot 2 is in the read twice", "a slot in two cycles");
        Equal((six with { Cycles = Of(new[] { 1 }), Before = null }).Problem(), "cycle 1 has 1 slot: a cycle has two or more", "a cycle of one slot");
        Equal((six with { Cycles = Of(new[] { 1, 2 }), Before = new Dictionary<int, int> { [1] = 1 } }).Problem(), "slot 2 has no piece in the read", "a slot without its piece");
        CyclesShown bad = shown with { Read = six with { Cycles = Of(new[] { 1, 2 }, new[] { 2, 3 }), Before = null } };
        Check(bad.Drawn == null && bad.Lines.Single() == CyclesTool.Refused + "slot 2 is in the read twice", "a bad read is drawn");

        // More cycles than the layout holds are counted in words, never dropped in silence.
        var many = new CyclesRead("big", 6, Enumerable.Range(0, CyclesTool.Shown + 3).Select(i => (IReadOnlyList<int>)new[] { 2 * i, 2 * i + 1 }).ToArray(), null);
        Check(CyclesTool.Places(many).Select(p => p.Cycle).Distinct().Count() == CyclesTool.Shown && CyclesTool.Arrows(many, CyclesPane.Operation).Count == 2 * CyclesTool.Shown
            && (shown with { Read = many }).Lines.Contains("3 more cycles are not shown"), "cycles past the layout are dropped in silence");
        // A piece turned in place is in no cycle, and the summary counts it.
        Equal((six with { Cycles = Of(), InPlace = 1 }).Summary, "No piece of O28 goes to another slot; 1 piece turned in place", "a piece turned in place");

        // The tool ships with its class and its record; without them it refuses every read.
        Check(CyclesTool.Declared.Refusal() == null && CyclesTool.Declared.Class == BoundaryClass.Analysis && CyclesTool.SamplePrinciple.Sample, "the tool's declaration");
        CyclesShown undeclared = CyclesTool.Of(macro.Name, macro.Word, state, 28, new ToolDeclaration(CyclesTool.Name, null, null));
        Check(undeclared.Drawn == null && undeclared.Lines.Single() == CyclesTool.Refused + "Cycles ships without its BoundaryClass and its PrincipleRecord", "a tool without its declaration draws");

        // The operation is the Library's selection: a macro as it is, and any record that is no word is no operation.
        // The selection is read and never changed.
        var library = new LibraryModel();
        Equal(library.Selected, macro.Name, "the Library's first selection");
        Check(CyclesTool.For(library, state, 28).Title == "Three-cycle A on O28", "the panel does not show the selected macro");
        Check(library.Select("Swap pair B") == null && CyclesTool.For(library, state, 28).Title == "Swap pair B on O28" && CyclesTool.For(library, state, 28).Drawn != null, "the panel does not follow the selection");
        Check(library.Select("Corner block") == null, "the sample block is not in the Library");
        CyclesShown block = CyclesTool.For(library, state, 28);
        Check(block.Drawn == null && block.Operation == null && block.Lines.Single() == CyclesTool.Refused + CyclesTool.NoOperation && library.Selected == "Corner block", "a record that is no word is drawn as an operation");
        Check(library.Select("Three-cycle on roles") == null, "the sample Template is not in the Library");
        CyclesShown template = CyclesTool.For(library, state, 28);
        Check(template.Operation != null && template.Operation.StartsWith("Three-cycle on roles", StringComparison.Ordinal) && (template.Drawn != null || template.Refusal != null) && library.Selected == "Three-cycle on roles",
            "a Template is neither bound nor refused: " + template.Title);

        // The read changed nothing.
        Check(state.Revision == revision && state.Orbit == working && state.Target == target && demo.State == state, "the read changed the state");
    }

    private static readonly IReadOnlyList<OrbitEffect> D03BEffects = new[] { new OrbitEffect("orbit 1", 2, 10), new OrbitEffect("orbit 2", 0, 10) };
    private const string D03BProtection = "Protected orbits untouched.";

    private static Preview D03BShow(PreviewModel preview, string name, double now) =>
        preview.Show(Origin.Solver, "preview " + name, "test", new[] { name }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, now);

    // B1, row D03-P-18 (R6 J-4, N-1): every preview carries a release number from the one session sequence that checks
    // and tool jobs use. A check result for an older release, or for another revision, changes nothing, whatever order
    // the results arrive in; only a result for the latest release at the current revision is taken.
    private static void D03PreviewLateResultDiscarded()
    {
        var releases = new ReleaseRecord();
        int head = 7;
        var preview = new PreviewModel { Head = () => head, Releases = releases };
        int changes = 0; preview.Changed += () => changes++;
        var impossible = new PreviewCheck(PreviewStatus.Impossible, "a protected orbit moves", Array.Empty<OrbitEffect>(), "Protection fails.");

        // A tool job takes its number from the same sequence, so the preview after it is numbered after it.
        var slot = new ToolSlot("slot.tool.test");
        long job = releases.Next();
        slot.Request(job, "digest", "parameters");
        Preview first = D03BShow(preview, "a", 0);
        Check(first.Release > job, $"the preview's release {first.Release} is not after the tool job's {job}");
        Preview second = D03BShow(preview, "b", 1);
        Check(second.Release > first.Release, $"release numbers do not increase: {first.Release} then {second.Release}");
        Equal(preview.Latest, (long?)second.Release, "the latest release");

        // A late result for the first release arrives after the second preview: it changes nothing.
        int before = changes;
        Check(!preview.Finish(first.Release, impossible, 2), "a result for an older release was taken");
        Check(ReferenceEquals(preview.Pending, second) && preview.Pending!.Status == PreviewStatus.Ready && changes == before,
            "a result for an older release changed the preview");
        Check(!preview.Finish(second.Release + 1, impossible, 2), "a result for a release never made was taken");
        Check(ReferenceEquals(preview.Pending, second) && changes == before, "a result for an unknown release changed the preview");

        // A result for the latest release is taken; the shown preview changed, so the settle interval runs again.
        Check(preview.Finish(second.Release, impossible, 3), "the result for the latest release was not taken");
        Check(preview.Pending is { Status: PreviewStatus.Impossible, Reason: "a protected orbit moves" } p && p.Release == second.Release && p.Id == second.Id,
            "the latest result did not fill the preview it answers");
        Check(changes == before + 1, "taking the latest result raised " + (changes - before) + " changes");
        Check(preview.Settling(3.1), "a preview whose result just arrived commits without settling");

        // A result for the latest release made at another revision is discarded: the head moved since.
        Preview third = D03BShow(preview, "c", 4);
        head = 8;
        before = changes;
        Check(!preview.Finish(third.Release, impossible, 5), "a result for another revision was taken");
        Check(ReferenceEquals(preview.Pending, third) && changes == before, "a result for another revision changed the preview");

        // A refused preview stays refused: no check result admits it.
        head = 7;
        preview.SolvingSession = () => true;
        Preview refused = preview.Show(Origin.Research, "preview r", "test", new[] { "r" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 6);
        var ready = new PreviewCheck(PreviewStatus.Ready, null, D03BEffects, D03BProtection);
        Check(refused.Release > third.Release && !preview.Finish(refused.Release, ready, 7) && preview.Pending!.Status == PreviewStatus.Refused,
            "a check result admitted a refused preview");

        // After a discard no result is taken.
        preview.Discard();
        Check(!preview.Finish(refused.Release, ready, 8) && preview.Pending == null && preview.Latest == null, "a result was taken with no preview");
    }

    // B2, row D03-P-16 (R6 J-8): admission checks the word's provenance chain, not only the program that presents it. A
    // word whose own origin is Library and whose source was a research run's output is refused at a solving preview, with
    // the same sentence; outside a solving session it is admitted, and a chain without research is admitted anywhere.
    private static void D03ResearchRefusedThroughLibrary()
    {
        var preview = new PreviewModel { SolvingSession = () => true };
        Origin[] fromResearch = { Origin.Research };
        Preview macro = preview.Show(Origin.Library, "preview saved", "Library", new[] { "saved" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 0,
            provenance: fromResearch);
        Check(macro.Status == PreviewStatus.Refused && macro.Reason == PreviewAdmission.ResearchRefused && !macro.Evaluated,
            "a Library macro saved from research output was admitted at a solving preview: " + macro.Status + " " + macro.Reason);
        Equal(preview.CommitRefusal(10), PreviewAdmission.ResearchRefused, "the commit refusal");
        Sequence(macro.Provenance, fromResearch, "the preview does not keep its chain");
        Check(macro.Presenter == Origin.Library, "the presenter's origin was overwritten by the chain: " + macro.Presenter);

        // The solver's own program wrapping that macro: the research input is two links down, and still refused.
        Preview wrapped = preview.Show(Origin.Solver, "preview wrapped", "program", new[] { "saved" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 1,
            provenance: new[] { Origin.Library, Origin.Research });
        Check(wrapped.Status == PreviewStatus.Refused && wrapped.Reason == PreviewAdmission.ResearchRefused, "a program wrapping research output was admitted");

        // A chain without research is admitted; outside a solving session the research chain is admitted too (its evidence stays readable).
        Preview own = preview.Show(Origin.Solver, "preview own", "program", new[] { "own" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 2,
            provenance: new[] { Origin.Library, Origin.Solver });
        Check(own.Status == PreviewStatus.Ready, "a chain without research was refused: " + own.Reason);
        preview.SolvingSession = () => false;
        Check(preview.Show(Origin.Library, "preview saved", "Library", new[] { "saved" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 3,
            provenance: fromResearch).Status == PreviewStatus.Ready, "the research chain was refused outside a solving session");

        // The admission rule and the preview request carry the same chain.
        Equal(PreviewAdmission.Admit(Origin.Library, fromResearch, true), PreviewAdmission.ResearchRefused, "admission of a Library word from research");
        Equal(PreviewAdmission.Admit(Origin.Library, new[] { Origin.Solver, Origin.Library }, true), (string?)null, "admission of a chain without research");
        Equal(PreviewAdmission.Admit(Origin.Library, fromResearch, false), (string?)null, "admission outside a solving session");
        PreviewRequest request = PreviewRequest.Of(PreviewRequest.SamplePrefix + "1") with { Provenance = new[] { Origin.Library, Origin.Research } };
        Check(request.Refusal == null && request.Sample == 1 && PreviewRequest.Of(null).Provenance.Count == 0, "the request's own reading changed");
        preview.SolvingSession = () => true;
        Preview asked = preview.Show(Origin.Solver, "preview sample 1", "sample", new[] { "s1" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 4,
            provenance: request.Provenance);
        Check(asked.Status == PreviewStatus.Refused && asked.Reason == PreviewAdmission.ResearchRefused, "the request's chain was not admitted at the preview");
    }

    // The source hook as the lab sets it (LabSolve's constructor): the Library's chain, or a sample's author class.
    private static Func<string, string, PreviewOrigin?> D03BSourceOf(LibraryModel library) =>
        (source, statement) => source == LibraryModel.Source ? library.OriginOf(statement) : PreviewSamples.OriginOf(source);

    // B3, rows D03-P-14, D03-P-19 (part), D03-P-22 and D03-P-06 (part): a Library macro's preview, staged as the lab
    // stages it (LabDemo.StageMacro: its statement, the source "library", its sample-rule check), carries a release, the
    // Library in its chain and the solver's own author class, whose frame the overlay takes. Committed with the scrub
    // short of the end, the prefix is rechecked as its own preview (the sample rule, as LabDemo's Recheck), takes its own
    // release and keeps the chain and the class. A Library record saved from research output is refused at a solving
    // preview, through the same hook.
    // B15 (ADR-D01.11, .69; D03-P-21): Promote. macro.save puts a preview's word in the Library as a macro under the
    // name the solver gives, and opens its branch. Saving does not select, insert or execute: the selection, the filter
    // and the preview stay. A name in use, a name that is no name and a word of no twists are refused with their
    // reasons. LV7's fixture reads the saved record's row, by the name its task gives.
    private static void D03B15PromoteSavesThePreviewsWordAsAMacro()
    {
        var library = new LibraryModel();
        var history = new MoveHistory();
        var preview = new PreviewModel { Head = () => history.Revision, SolvingSession = () => true, SourceOf = D03BSourceOf(library) };
        var (macro, _) = library.Macro("Swap pair B");
        PreviewCheck whole = SampleCheck.Check(macro!.Word);
        Preview shown = preview.Show(Origin.Solver, LibraryModel.Statement(macro.Name), LibraryModel.Source, macro.Word, whole.Status, whole.Reason, whole.Effects, whole.Protection, 0);
        int records = library.Records.Count;
        library.Fold("Macros");
        Check(!library.IsOpen("Macros"), "the fixture: the Macros branch did not fold");
        string? selected = library.Selected; int changes = 0; library.Changed += () => changes++;

        Equal(library.Save(" First cycle ", shown.Moves, "saved from preview #" + shown.Id, shown.Provenance), null, "the save");
        LibraryRecord saved = library.Records[^1];
        Check(library.Records.Count == records + 1 && saved is { Name: "First cycle", Kind: LibraryKind.Macro, IsMacro: true } && saved.Word.SequenceEqual(macro.Word),
            "the saved record is not the preview's word under the name");
        Sequence(saved.Provenance, shown.Provenance, "the saved record lost the word's origins");
        Check(library.Selected == selected && library.Filter == "" && changes == 1, "saving selected, filtered or raised no change");
        Check(library.IsOpen("Macros") && library.Shown.Any(r => r.Name == "First cycle"), "the saved macro is not shown in its branch");
        Check(ReferenceEquals(preview.Pending, shown), "saving took the preview");
        // The record is a macro like any other, found by its name whatever the letters' case.
        Check(library.Macro("first cycle") is ({ Name: "First cycle" }, null), "the saved macro is not found by its name");
        // The sample's shipped records are not changed: another Library starts without it.
        Check(new LibraryModel().Records.Count == records && LibraryModel.Sample.Count == records, "the save changed the sample's records");

        foreach ((string? name, string why) in new (string?, string)[] { (null, LibraryModel.NoName), ("  ", LibraryModel.NoName), ("first CYCLE", "the library already has a macro named First cycle"),
            ("Corner block", "the library already has a block named Corner block"), ("-dash", LibraryModel.NameRule), ("a|b", LibraryModel.NameRule), ("a(b)", LibraryModel.NameRule),
            (new string('n', LibraryModel.NameLength + 1), LibraryModel.NameRule) })
        {
            Equal(library.NameReason(name), why, "the name " + (name ?? "(none)"));
            Equal(library.Save(name, shown.Moves, "x"), why, "a save under " + (name ?? "(none)"));
        }
        Equal(library.Save("Empty", Array.Empty<string>(), "x"), LibraryModel.NoWord, "a word of no twists");
        Equal(library.Save("Empty", null, "x"), LibraryModel.NoWord, "no word");
        Equal(library.NameReason(new string('n', LibraryModel.NameLength)), null, "a name of the full length");
        Equal(library.Records.Count, records + 1, "a refused save added a record");
        // A save is taken back by its name; a record the Library started with is not.
        Check(!library.Unsave("Swap pair B") && !library.Unsave(null) && !library.Unsave("No such record") && library.Records.Count == records + 1, "a record that no save added was taken back");
        var other = new LibraryModel();
        Check(other.Save("Kept", shown.Moves, "x") == null && other.Select("Kept") == null && other.Unsave(" kept ") && other.Records.Count == records && other.Selected == other.Shown[0].Name
            && !other.Unsave("Kept") && other.NameReason("Kept") == null, "a save was not taken back whole");

        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder);
        LearnFixture fixture = ladder.Fixtures["lv7-macro"];
        Check(fixture.Built && fixture.Level == "LV7" && fixture.State == "mid-solve" && fixture.Kind == LearnAnswerKind.Predicate && fixture.Predicate.Count == 1 &&
            fixture.Predicate["screen"] == "First cycle" && fixture.Task!.EndsWith(" under the name First cycle.", StringComparison.Ordinal), "lv7-macro is not built on the name its task gives");
        Check(ladder.Level("LV7")!.Fixture == "lv7-macro" && ladder.Blocked("LV7") == null && ladder.Try("LV7") && ladder.OpenFixture?.Id == "lv7-macro", "Try on LV7 does not open its fixture");
        Check(new LibraryModel().Records.All(r => r.Name != fixture.Predicate["screen"]), "the sample starts with a record of the fixture's name");
        Equal(ladder.Check("lv7-macro", LearnReading.State(new Dictionary<string, string> { ["screen"] = "Three-cycle A" }))?.Passed, false, "before the save");
        Equal(ladder.Check("lv7-macro", LearnReading.State(new Dictionary<string, string> { ["screen"] = library.Shown.First(r => r.Name == "First cycle").Name }))?.Passed, true, "after the save");
    }

    private static void D03LibraryMacroPreviewChainAndPrefix()
    {
        var library = new LibraryModel();
        var history = new MoveHistory();
        var preview = new PreviewModel { Head = () => history.Revision, SolvingSession = () => true, SourceOf = D03BSourceOf(library) };
        preview.Recheck = (_, moves) => SampleCheck.Check(moves);
        var (macro, why) = library.Macro("Three-cycle A");
        Check(why == null && macro is { IsMacro: true } && macro.Word.Count == 4, "the fixture: " + why);
        PreviewCheck whole = SampleCheck.Check(macro!.Word);
        Preview shown = preview.Show(Origin.Solver, LibraryModel.Statement(macro.Name), LibraryModel.Source, macro.Word, whole.Status, whole.Reason,
            whole.Effects, whole.Protection, 0);
        Check(shown.Status == PreviewStatus.Ready && shown.Release > 0, "the Library macro's preview is " + shown.Status + " " + shown.Reason);
        Sequence(shown.Provenance, new[] { Origin.Library }, "the Library macro's chain");
        Check(shown.Author == AuthorClass.Own && shown.Frame == ScriptMarks.Frame(AuthorClass.Own) && shown.Frame == "ScriptFrame",
            $"the Library macro's author class is {shown.Author} and its frame {shown.Frame}");
        Sequence(shown.Effects, whole.Effects, "the preview's effects are not the sample rule's");

        preview.SetScrub(3);
        Check(preview.AtPrefix && preview.CommitRefusal(1) == null, "the prefix cannot be committed: " + preview.CommitRefusal(1));
        Preview? taken = preview.Take(1);
        string[] prefix = macro.Word.Take(3).ToArray();
        Check(taken != null && taken.Moves.SequenceEqual(prefix) && taken.Statement == shown.Statement + " |> prefix(3)" && taken.Status == PreviewStatus.Ready &&
            taken.Effects.SequenceEqual(SampleCheck.Check(prefix).Effects), "the prefix was not rechecked as its own preview");
        Check(taken!.Release > shown.Release && taken.Id != shown.Id && taken.Source == LibraryModel.Source, "the prefix's recheck has no release of its own");
        Sequence(taken.Provenance, shown.Provenance, "the prefix lost its chain");
        Check(taken.Author == AuthorClass.Own && preview.Pending == null, "the prefix lost its author class or stayed pending");
        Check(library.OriginOf(taken.Statement).Provenance.SequenceEqual(new[] { Origin.Library }), "the prefix's statement does not name its macro");

        // A record saved from a research run's output: the hook names Research in its chain, and admission refuses it.
        var saved = new LibraryModel(new[]
        {
            new LibraryRecord("From the run", LibraryKind.Macro, new[] { "twist(cell 5, axis 1, +1)" }, "saved from a research run") { Provenance = new[] { Origin.Research } },
        });
        preview.SourceOf = D03BSourceOf(saved);
        PreviewCheck one = SampleCheck.Check(new[] { "twist(cell 5, axis 1, +1)" });
        Preview refused = preview.Show(Origin.Solver, LibraryModel.Statement("From the run"), LibraryModel.Source, new[] { "twist(cell 5, axis 1, +1)" },
            one.Status, one.Reason, one.Effects, one.Protection, 2);
        Check(refused.Status == PreviewStatus.Refused && refused.Reason == PreviewAdmission.ResearchRefused, "a Library record saved from research output was admitted");
        // C1, minor 1: the presenter keeps its own origin and the frame its class; admission alone reads the chain.
        Check(refused.Presenter == Origin.Solver && refused.Author == AuthorClass.Own && refused.Frame == "ScriptFrame",
            $"the refused macro is presented by {refused.Presenter}, of class {refused.Author}, in frame {refused.Frame}");
        Sequence(refused.Provenance, new[] { Origin.Library, Origin.Research }, "the saved record's chain");

        // An explicit chain wins over the hook; the hook is asked only when the caller names neither.
        Preview own = preview.Show(Origin.Solver, LibraryModel.Statement("From the run"), LibraryModel.Source, new[] { "twist(cell 5, axis 1, +1)" },
            one.Status, one.Reason, one.Effects, one.Protection, 3, provenance: new[] { Origin.Solver });
        Check(own.Status == PreviewStatus.Ready && own.Author == null, "the hook overrode an explicit chain");

        // The lab stages a Library macro with this statement and source, and sets this hook (LabDemo, LabSolve).
        Equal(LibraryModel.Statement("x"), "preview x", "the Library statement");
        Check(Read("app/Live/LabDemo.cs").Contains("ShowChecked(\"preview \" + name, \"library\", word,", StringComparison.Ordinal) && LibraryModel.Source == "library",
            "the lab stages a Library macro under another statement or source than the hook reads");
        Check(Read("app/Live/LabSolve.cs").Contains("session.Preview.SourceOf = (source, statement) => source == LibraryModel.Source ? Library.OriginOf(statement) : PreviewSamples.OriginOf(source);", StringComparison.Ordinal),
            "the lab does not set the source hook");
    }

    // B3, D03-P-14 and D03-P-06 (part): the sample sources name their author class, and the overlay's frame follows it: an
    // own macro or program has the solver's own frame, a package by another author the patterned one, a typed twist none.
    private static void D03SampleSourcesNameTheirAuthor()
    {
        Equal(PreviewSamples.OriginOf("own macro")!.Author, (AuthorClass?)AuthorClass.Own, "an own macro's class");
        Equal(PreviewSamples.OriginOf("own program")!.Author, (AuthorClass?)AuthorClass.Own, "an own program's class");
        Equal(PreviewSamples.OriginOf("package by another author")!.Author, (AuthorClass?)AuthorClass.Other, "a package's class");
        Equal(PreviewSamples.OriginOf("typed twist")!.Author, (AuthorClass?)null, "a typed twist's class");
        Check(PreviewSamples.OriginOf("no such source") == null && PreviewSamples.All.All(s => s.Provenance.Count == 0), "a sample names a chain or an unknown source an origin");
        var preview = new PreviewModel { SolvingSession = () => false, SourceOf = D03BSourceOf(new LibraryModel()) };
        foreach (PreviewSample sample in PreviewSamples.All)
        {
            PreviewCheck c = sample.Check();
            Preview p = preview.Show(Origin.Solver, sample.Statement, sample.Source, sample.Moves, c.Status, c.Reason, c.Effects, c.Protection, 0);
            Check(p.Author == sample.Author && p.Frame == (sample.Author is { } a ? ScriptMarks.Frame(a) : null), $"{sample.Name}: the frame is {p.Frame}");
        }
        Equal(ScriptMarks.Frame(AuthorClass.Other), "ScriptFrameOther", "the other author's frame");
    }

    // B4, row D03-P-23 (R6 J-6): a two-twist repair (z the identity) is whole-only too. Its sealed span holds two letters,
    // the bar says so, a prefix of it is refused, and with the scrub one letter back the commit still takes the whole
    // word, never a prefix. The fixture is wj-ia-300's cap-150 record with row 1's z set to the identity (no sample
    // record holds a two-twist row) and without its step records.
    private static void D03TwoTwistRepairIsWholeOnly()
    {
        JsonNode record = JsonNode.Parse(Read("data/samples/jumble/wj-ia-300/cap-150.json"))!;
        record["repair_list"]!["completed"]!["rows"]![0]![3] = RepairRow.Identity;
        record.AsObject().Remove("repair_steps");
        string text = record.ToJsonString();
        RepairListModel list = RepairListModel.From(text, 300)!;
        RepairRow two = list.Rows[0];
        Check(two.TwoTwist && two.Steps == 2 && two.Witness(list.Cap).Count == 2 && !list.Rows[1].TwoTwist, "the fixture has no two-twist row first");

        var ledger = new BoundaryLedger();
        var stage = new RepairStage(ledger, () => true);
        double clock = 0;
        var model = new PreviewModel { Head = () => 300 };
        var preview = new RepairPreview(stage, ledger, model, () => clock, word => PreviewFacts(1, word.Count), wordCommit: () => null);
        SealedSpan span = stage.Stage(list, two, RepairSteps.From(text), UserEvent.Key("1"), Origin.Solver)!;
        Check(span != null && span.Length == 2 && span.Row == two, "the two-twist row was not staged as one sealed span of two letters");
        Check(stage.WholeOnly && stage.Bar == RepairListModel.WholeOnly && stage.PrefixRefusal(1) == RepairListModel.WholeOnly && stage.PrefixRefusal(2) == null,
            "a prefix of the two-twist repair was admitted: " + stage.Bar);
        Check(model.Pending is { WholeOnly: true, Status: PreviewStatus.Ready } p && p.Moves.Count == 2, "the two-twist preview is not whole-only");
        preview.Scrub("back", UserEvent.Key("Left"));
        Check(model.Scrub == 1 && !model.AtPrefix, "the scrub made a prefix of a whole-only preview");
        clock = 1;
        Check(preview.CommitRefusal(UserEvent.Key("Ctrl+Enter")) == null, "the whole two-twist repair cannot commit: " + model.CommitRefusal(clock));
        Preview? taken = model.Take(clock);
        Check(taken is { WholeOnly: true } && taken.Moves.Count == 2, "the commit did not take the whole two-twist word");
        Check(stage.Remove(1) == 2 && stage.Word.Letters.Count == 0, "removing one letter of the span did not remove the whole repair");
        Check(ledger.Count == 0, "the ledger counted an asked act");
    }

    // B4, row D03-S-13 (part; R4 .70): the Library row, the preview and History draw one signature function. A Library
    // macro's signature from its word, its staged preview's from the preview's evaluated effects, and its History
    // entry's from the committed moves are the same, slot for slot, and none is certified. The three panels call that
    // one function, and no other code builds a signature. Compare macros is D03-S-17's.
    private static void D03OneSignatureInLibraryPreviewHistory()
    {
        int[] order = Enumerable.Range(0, OrbitAtlas.Count).Reverse().ToArray();
        var library = new LibraryModel();
        foreach (LibraryRecord macro in library.Records.Where(r => r.IsMacro))
        {
            EffectSignature row = LibraryModel.Signature(macro.Word, order);
            var history = new MoveHistory();
            var preview = new PreviewModel { Head = () => history.Revision, SolvingSession = () => true };
            PreviewCheck c = SampleCheck.Check(macro.Word);
            Preview shown = preview.Show(Origin.Solver, LibraryModel.Statement(macro.Name), LibraryModel.Source, macro.Word, c.Status, c.Reason, c.Effects, c.Protection, 0);
            EffectSignature staged = LibraryModel.Signature(shown.Effects, order);
            Preview taken = preview.Take(1)!;
            HistoryEntry entry = history.Commit("macro", macro.Name, "00:00", taken.Statement.Replace("preview ", "commit "), taken.Moves)!;
            EffectSignature committed = LibraryModel.Signature(entry.Moves, order);
            Check(row.Slots.SequenceEqual(staged.Slots) && staged.Slots.SequenceEqual(committed.Slots), macro.Name + ": the three signatures differ");
            Check(!row.Certified && !staged.Certified && !committed.Certified, macro.Name + ": a sample signature is certified");
            Check(row.Slots.Any(s => s.Mark == SignatureMark.Moved) && row.Slots.Any(s => s.Mark == SignatureMark.Unknown), macro.Name + ": the signature is not measured");
        }
        string panel = Read("app/Chrome/Ui/LibraryPanel.cs"), panels = Read("app/Chrome/Ui/SessionPanels.cs");
        Check(panel.Contains("LibraryModel.Signature(record.Word, order)", StringComparison.Ordinal), "the Library row does not draw LibraryModel.Signature");
        Check(panels.Contains("LibraryModel.Signature(p.Effects, order)", StringComparison.Ordinal) && panels.Contains("LibraryModel.Signature(entry.Moves, order)", StringComparison.Ordinal),
            "the preview or History does not draw LibraryModel.Signature");
        string[] builders = System.IO.Directory.EnumerateFiles(System.IO.Path.Combine(Lab, "app"), "*.cs", System.IO.SearchOption.AllDirectories)
            .Where(f => System.IO.File.ReadAllText(f).Contains("EffectSignature.Of(", StringComparison.Ordinal))
            .Select(f => System.IO.Path.GetFileName(f)).ToArray();
        Sequence(builders, new[] { "Library.cs" }, "another file builds a signature: " + string.Join(", ", builders));
    }

    // B4, row D03-S-15 (R4 .71): the Session cell shows the sample state's digest. In sample mode on the base puzzle the
    // state hash is the head's digest as the host reads it; on the jumbled puzzle, outside sample mode, or before a
    // digest is read, it waits for its row, as before.
    private static void D03SessionCellShowsSampleStateHash()
    {
        const string digest = "88d8b110bbf0eae42ca22a857c289ee36c5204d0f82631d5b56317611b9ab9cd";
        Equal(SessionCellModel.SampleStateHash(true, true, digest), digest, "the base puzzle's sample state hash");
        foreach (var (sample, basePuzzle, given) in new[] { (false, true, digest), (true, false, digest), (true, true, ""), (true, true, (string?)null) })
            Equal(SessionCellModel.SampleStateHash(sample, basePuzzle, given), (string?)null, $"the state hash with sample {sample}, base {basePuzzle}, digest {given ?? "none"}");
        var cell = new SessionCellModel();
        cell.Update(new SessionFacts(0, 0, 0, null, 1, SessionCellModel.SampleStateHash(true, true, digest), "sample session", "600-cell-Full sample", null), false, false);
        SessionFact hash = cell.Facts().Single(f => f.Name == "state hash");
        Check(hash.Value == digest && !hash.Waiting, "the cell does not show the sample state's digest: " + hash.Value);
        cell.Update(new SessionFacts(0, 0, 0, null, 1, SessionCellModel.SampleStateHash(true, false, digest), "sample session", "600-cell-Full sample", null), false, false);
        Check(cell.Facts().Single(f => f.Name == "state hash") is { Waiting: true, Value: "waits for its row" }, "the jumbled puzzle's state hash stopped waiting");
    }

    // B5, row D03-F-17 (ADR-D01.44): the Advanced switch never hides a value that differs from its default. The model lists
    // the roles the panel shows: with Advanced off, every overridden role and only those (the search box is hidden, so no
    // search narrows them); with Advanced on, the search's roles with the overridden ones first. The panel draws that list.
    private static void D03TuningOverrideShownWhenAdvancedOff()
    {
        var look = TuningLook(); var tuning = PresetTuning(look);
        Equal(tuning.ApplyPreset("paper"), null, "paper");
        Check(!tuning.Advanced && tuning.VisibleRoles(null).Count == 0, "with no override and Advanced off, roles are listed");
        Equal(tuning.Override("text.secondary=0.4 0.02 250"), null, "an override");
        tuning.SetAdvanced(false);
        Sequence(tuning.VisibleRoles(null), new[] { "text.secondary" }, "Advanced off hides the override: " + string.Join(",", tuning.VisibleRoles(null)));
        Sequence(tuning.VisibleRoles("jumble"), new[] { "text.secondary" }, "a search narrows the overrides while Advanced is off");
        tuning.SetAdvanced(true);
        IReadOnlyList<string> all = tuning.VisibleRoles(null), roles = tuning.AdvancedRoles(null);
        Check(all.Count == roles.Count && all[0] == "text.secondary" && all.Skip(1).SequenceEqual(roles.Where(r => r != "text.secondary")),
            "Advanced on does not list every role with the overridden one first");
        Sequence(tuning.VisibleRoles("jumble.height"), Tuning.HeightSlots, "Advanced's search");
        Equal(tuning.Override("text.secondary=reset"), null, "reset");
        tuning.SetAdvanced(false);
        Check(tuning.VisibleRoles(null).Count == 0, "a reset role is still listed with Advanced off");
        string panel = Read("app/Chrome/Ui/TuningPanel.cs");
        Check(panel.Contains("Model.VisibleRoles(search)", StringComparison.Ordinal) && !panel.Contains("Model.AdvancedRoles(", StringComparison.Ordinal)
            && !panel.Contains("if (!Model.Advanced) return;", StringComparison.Ordinal), "the panel keeps a role list of its own");
    }

    // B6, row D03-T-06 (part; R4 section 6 item 2): the truth round trip on model text. On each demo state (mid-solve, the
    // endgame and a fresh scramble), in both rail orders, and after the strip's facts change (another Target frame, a
    // Next on another orbit, a switch of orbit), the rail's and the strip's cells written to text read back to the same
    // cells; another state writes another text; a line that is not a whole cell is refused.
    private static void D03TruthRoundTripOnModelText()
    {
        var demo = new SolvingDemo(Atlas);
        var texts = new HashSet<string>(StringComparer.Ordinal);
        void RoundTrip(string what)
        {
            SolvingState state = demo.State;
            foreach (bool byId in new[] { false, true })
            {
                string text = TruthText.Write(state, byId);
                var (rail, strip) = TruthText.Read(text);
                Check(rail.SequenceEqual(OrbitRailModel.Cells(state, byId)), $"{what} ({(byId ? "by id" : "stage order")}): the rail did not read back");
                Check(strip.SequenceEqual(state.Cells()), $"{what}: the strip did not read back");
                Check(rail.Count == OrbitAtlas.Count && strip.Count == 8, $"{what}: the text holds {rail.Count} rail and {strip.Count} strip cells");
                texts.Add(text);
            }
        }
        foreach (string id in new[] { "mid", "endgame", "fresh" })
        {
            Check(demo.Show(id), "no demo state " + id);
            RoundTrip(id);
        }
        Check(demo.Show("endgame"), "the endgame");
        Equal(demo.SetFrame("captured"), null, "the Captured frame");
        RoundTrip("endgame, Captured");
        Equal(demo.SwitchOrbit(null), null, "the next orbit");
        RoundTrip("endgame, the next orbit");
        Check(demo.Show("mid"), "mid-solve");
        int other = demo.State.Atlas.StageOrder.First(o => o != demo.State.Orbit);
        demo.State.Next = (other, 0);
        RoundTrip("mid-solve, Next on another orbit");
        Check(texts.Count >= 6, $"only {texts.Count} distinct texts: the text does not follow the state");
        Refuse(() => TruthText.Read("rail\t1\tO01"), "truth");
        Refuse(() => TruthText.Read("strip\ttarget\tTarget\tp0001\t\tmaybe\t\textra"), "truth");
        Refuse(() => TruthText.Read("strip\ttarget\tTarget\tp0001\t\tset"), "truth");
        Refuse(() => TruthText.Read(TruthText.Write(demo.State, false).Replace("\tWhole\t", "\tAll\t").Replace("\tNone\t", "\tNo\t")), "truth");
    }

    // B7 (ADR-D03.28; T3-Q2 (i); run finding: "Residual 14" read as an orbit id): the strip's Residual reads
    // "<orbit> · <n> of <N> not exact". n is the cell's own numeral and the count the rail's length is drawn from, N the
    // orbit's positions; zero reads exactly solved only where the orbit is; unknown is said and is never zero.
    private static void D03B7ResidualReadsItsUnit()
    {
        var demo = new SolvingDemo(Atlas);
        foreach (string id in new[] { "mid", "endgame", "fresh" })
        {
            Check(demo.Show(id), "no demo state " + id);
            SolvingState state = demo.State;
            foreach (int orbit in state.Atlas.StageOrder)
            {
                OrbitResidual r = state.Residuals[orbit]; int pieces = state.Atlas.Orbits[orbit].Pieces; string name = OrbitAtlas.Name(orbit);
                string reading = state.ResidualReading(orbit);
                Check(reading.StartsWith(name + " \u00b7 ", StringComparison.Ordinal), $"{id} {name}: the reading does not start with the orbit: {reading}");
                if (r.NotHome is not { } n) { Equal(reading, name + " \u00b7 unknown", $"{id} {name}: an unknown residual"); Equal(r.Level(pieces), null, $"{id} {name}: an unknown level"); continue; }
                Check(reading.Contains($" {n} of {pieces} not ", StringComparison.Ordinal), $"{id} {name}: the reading does not hold {n} of {pieces}: {reading}");
                // The rail's length and the strip's numeral are one quantity.
                Equal(r.Level(pieces), Math.Clamp(n / (double)pieces, 0, 1), $"{id} {name}: the rail's level");
                Equal(reading.EndsWith(" not exact", StringComparison.Ordinal) && !reading.Contains("at Home", StringComparison.Ordinal), n > 0 || r.ExactlySolved, $"{id} {name}: zero reads exactly solved only where the orbit is: {reading}");
                Check(!reading.Contains("unknown", StringComparison.Ordinal), $"{id} {name}: a known residual reads unknown");
            }
            StripCell cell = state.Cells().Single(c => c.Slot == "residual");
            Equal(cell.Reading, state.ResidualReading(state.Orbit), id + ": the strip's cell carries the working orbit's reading");
            Equal(cell.Value, OrbitResidual.Numeral(state.Residual.NotHome), id + ": the cell's value stays the exact numeral");
            Check(state.Cells().Where(c => c.Slot != "residual").All(c => c.Reading == null), id + ": another cell has a reading");
        }
        // A zero that is exact, and a zero that is not: every position at Home with an orientation residual left.
        Check(demo.Show("endgame"), "the endgame");
        int solved = demo.State.Atlas.StageOrder.First(o => demo.State.Residuals[o].ExactlySolved);
        int all = demo.State.Atlas.Orbits[solved].Pieces;
        Equal(demo.State.ResidualReading(solved), $"{OrbitAtlas.Name(solved)} \u00b7 0 of {all} not exact", "an exactly solved orbit");
        demo.State.Residuals[solved].Orientation = 2;
        Equal(demo.State.ResidualReading(solved), $"{OrbitAtlas.Name(solved)} \u00b7 0 of {all} not at Home, not exact", "every position at Home, not exact");
        demo.State.Residuals[solved].NotHome = null;
        Equal(demo.State.ResidualReading(solved), OrbitAtlas.Name(solved) + " \u00b7 unknown", "unknown is never zero");
        // The screen shows the reading in the value's place (the view), and the bare numeral form is gone from it.
        string view = Read("app/Chrome/Ui/SolvingSurface.cs");
        Check(view.Contains("value.Text = undefined ? Numeral.Undefined.Word : reads ? cell.Reading! : cell.Value;", StringComparison.Ordinal), "the strip's view does not show the reading");
        Check(view.Contains("bool reads = readings && !undefined && cell.Reading != null;", StringComparison.Ordinal), "the reading shows without the host's switch");
    }

    // B8 (ADR-D03.29; T3-Q3 (A); run findings: orbit.switch with no argument unset five cells in silence, and E moved the
    // Target without saying so): a strip command leaves a record of the cells it changed, each with its old and its new
    // words, and of who asked. The notice's words fit a key's line; a changed cell's readout holds the record's facts;
    // the next command settles the record; a change of demo state leaves none.
    private static void D03B8StripChangeSaysWhoMadeIt()
    {
        var demo = new SolvingDemo(Atlas);
        Check(demo.Show("mid"), "mid-solve");
        Equal(demo.Delta, null, "a demo state on screen leaves a record");
        StripCell Cell(string slot) => demo.State.Cells().Single(c => c.Slot == slot);
        int settled = 0, changed = 0; demo.Settled += () => settled++; demo.Changed += () => changed++;

        // E: the Target steps to the following unfinished position, and the record says from where to where, and who.
        IReadOnlyList<StripCell> before = demo.State.Cells(); string was = Cell("target").Value;
        demo.By = "E" + KeyNotice.Separator + "Set Target";
        Equal(demo.SetTarget("next"), null, "E's row");
        demo.By = null;
        StripDelta e = demo.Delta ?? throw new InvalidOperationException("E left no record");
        string now = Cell("target").Value;
        Check(was != now, "the Target did not move");
        Equal(e.Cells[0].Slot, "target", "the cell the command names comes first");
        Equal((e.Cells[0].Was, e.Cells[0].Now), (was, now), "the Target's old and new value");
        Check(!e.OrbitChanged, "E changed the orbit");
        Check(e.Words().StartsWith("Target " + was + StripDelta.Arrow + now, StringComparison.Ordinal), "the notice does not say the Target's move: " + e.Words());
        Equal(e.Fact("target"), "Changed by E · Set Target: " + was + StripDelta.Arrow + StripDelta.Shown(Cell("target")), "the Target's readout");
        // Every cell whose words differ is in the record with both readings, and no other cell is.
        foreach (StripCell cell in demo.State.Cells())
        {
            StripCell old = before.Single(c => c.Slot == cell.Slot); StripChange? change = e.Cells.SingleOrDefault(c => c.Slot == cell.Slot);
            bool differs = StripDelta.Shown(old) != StripDelta.Shown(cell);
            Equal(change != null, differs, cell.Slot + ": in the record");
            Equal(e.Fact(cell.Slot) != null, differs, cell.Slot + ": a readout");
            if (change != null) Equal((change.Before, change.After, change.Word), (StripDelta.Shown(old), StripDelta.Shown(cell), cell.Word), cell.Slot + ": the old and the new words");
        }
        Check(e.Cells.Count >= 2 && e.Words().EndsWith(" changed", StringComparison.Ordinal), "the other changed cells are not named: " + e.Words());
        Check(KeyNotice.Count("E · Set Target · " + e.Words()) <= KeyNotice.Words, "E's notice is over a key line's words: " + e.Words());

        // orbit.switch with no argument: the following orbit, whose tuple is unset. The record says the orbit and counts.
        string orbit = OrbitAtlas.Name(demo.State.Orbit); before = demo.State.Cells();
        Equal(demo.SwitchOrbit(null), null, "orbit.switch");
        StripDelta s = demo.Delta ?? throw new InvalidOperationException("the switch left no record");
        Check(!ReferenceEquals(s, e), "the switch kept E's record");
        Equal(s.By, null, "no host named who asked");
        Check(s.Fact("target")!.StartsWith("Changed by " + StripDelta.Someone + ": ", StringComparison.Ordinal), "a change nobody is named for: " + s.Fact("target"));
        Equal((s.OrbitBefore, s.OrbitAfter), (orbit, OrbitAtlas.Name(demo.State.Orbit)), "the orbit before and after");
        int unset = demo.State.Cells().Count(c => c.Value == StripDelta.Unset && before.Single(b => b.Slot == c.Slot).Value != StripDelta.Unset);
        Check(unset >= 4, $"the switch unset {unset} cells: the demo's following orbit has a tuple");
        Equal(s.Cells.Count(c => c.Unset), unset, "the cells the switch unset");
        Check(s.Words().StartsWith("Orbit " + orbit + StripDelta.Arrow + OrbitAtlas.Name(demo.State.Orbit) + "; " + unset + " roles unset", StringComparison.Ordinal), "the notice does not say the switch: " + s.Words());
        Check(KeyNotice.Count("Tab · Switch orbit · " + s.Words()) <= KeyNotice.Words, "the switch's notice is over a key line's words: " + s.Words());
        Check(s.Cells.Any(c => c.Slot == "residual" && c.Before.StartsWith(orbit + " · ", StringComparison.Ordinal)), "the Residual's old reading is not in the record");

        // A refused command leaves the record; a command that changes nothing leaves an empty one, said as such.
        Check(demo.SetTarget("nowhere") != null, "a wrong position is not refused");
        Check(ReferenceEquals(demo.Delta, s), "a refused command changed the record");
        Equal(demo.SetFrame("home"), null, "Home on Home");
        Equal((demo.Delta!.Cells.Count, demo.Delta.Words()), (0, StripDelta.Nothing), "a command that changed nothing");

        // The next command settles the record once; a change of demo state leaves none.
        int told = changed;
        demo.Settle(); demo.Settle();
        Equal((demo.Delta, settled, changed), ((StripDelta?)null, 1, told), "settling");
        Equal(demo.SetTarget("next"), null, "a Target in the new orbit");
        Check(demo.Delta != null, "no record after settling");
        demo.NextState();
        Equal(demo.Delta, null, "another demo state kept a record");

        // The view keeps the edge and the readout only where the host turns the readings on; the live host says the record.
        string view = Read("app/Chrome/Ui/SolvingSurface.cs"), host = Read("app/Live/LabSolve.cs");
        foreach (string needs in new[] { "cells[cell.Slot].Hold(Reads ? Demo.Delta?.Fact(cell.Slot) : null);", "if (flash > 0 || held)", "demo.Settled += ", "string mark = StripDelta.Mark(cell.State);" })
            Check(view.Contains(needs, StringComparison.Ordinal), "the strip's view lacks: " + needs);
        foreach (string needs in new[] { "Demo.By = key == null ? label : key + KeyNotice.Separator + label;", "finally { Demo.By = key; }", "delta.Words() : StripDelta.Nothing" })
            Check(host.Contains(needs, StringComparison.Ordinal), "the live host lacks: " + needs);
    }

    // ADR-D03.35 (B9, after the re-read of block 2): the shell's check, at the sample state's one revision. The shell
    // keeps a CompletionWatch, which looks whenever the sample state or the History changes, so nothing here calls
    // the check by hand except to look twice. A step, an undo and a redo each change the completions that stand.
    private static void D03B9TheShellsCheckAtOneRevision()
    {
        var demo = new SolvingDemo(Atlas); var moves = new MoveHistory(); var log = new CompletionLog();
        var watch = new CompletionWatch(demo, moves, log, () => true);
        IReadOnlyList<CompletionEntry> Standing() => log.Standing(moves.Applied);
        // The opening: what is solved before any step has no earning step and always stands.
        CompletionEntry[] opened = log.Entries.ToArray();
        Check(opened.Length > 1 && opened[0].Moment && opened.All(entry => entry.AfterEntry == null), "the opening's completions");
        watch.Look();
        Equal(log.Entries.Count, opened.Length, "the opening twice");
        HistoryEntry first = moves.Commit("hand", "a", "10:00", "commit a", new[] { "a" })!;
        Equal(log.Entries.Count, opened.Length, "a step that solves nothing new");
        // The sample's other state shows more orbits solved: the applied step earns them.
        Check(demo.Show("endgame"), "the endgame state");
        int revision = demo.State.Revision;
        CompletionEntry[] earned = log.Entries.Skip(opened.Length).ToArray();
        Check(earned.Length > 0 && earned.All(entry => entry.AfterEntry == first.Id && !entry.Moment && entry.Revision == revision), "the step's completions");
        Sequence(Standing(), opened.Concat(earned), "the entries that stand after the step");
        // From here the sample state stays as it is, at its one revision, and only the History changes.
        // Undo: the step's completions are withdrawn. With no step applied the unchanged state earns nothing, at this
        // revision or another.
        Check(moves.Undo(), "undo");
        Equal(log.Entries.Count, opened.Length + earned.Length, "everything undone");
        Sequence(Standing(), opened, "the opening stands alone");
        demo.State.Revision = revision + 1; watch.Look();
        Equal(log.Entries.Count, opened.Length + earned.Length, "everything undone at another revision");
        demo.State.Revision = revision;
        Equal(log.Entries.Count(entry => entry.AfterEntry == null), opened.Length, "a completion with no earning step after the opening");
        // Another step at the same revision earns the orbits again: a step that does not stand never blocks it.
        HistoryEntry second = moves.Commit("hand", "b", "10:01", "commit b", new[] { "b" })!;
        CompletionEntry[] again = log.Entries.Skip(opened.Length + earned.Length).ToArray();
        Equal(demo.State.Revision, revision, "the sample's revision moved");
        Equal(again.Length, earned.Length, "the orbits earned again at the same revision");
        Check(again.All(entry => entry.AfterEntry == second.Id && entry.Revision == revision), "the entries earned again");
        Sequence(Standing(), opened.Concat(again), "the entries that stand after another step");
        watch.Look();
        Equal(log.Entries.Count, opened.Length + earned.Length + again.Length, "the second step twice");
        Check(moves.Undo(), "undo the second step");
        Sequence(Standing(), opened, "the entries that stand after the second undo");
        Check(moves.Redo(), "redo");
        Sequence(Standing(), opened.Concat(again), "the entries that stand after redo");
        Equal(log.Entries.Count, opened.Length + earned.Length + again.Length, "a duplicate");
        // Without the reward rule the watch records an orbit once, for good, after the last entry.
        var plainMoves = new MoveHistory(); var plain = new CompletionLog(); var plainDemo = new SolvingDemo(Atlas);
        _ = new CompletionWatch(plainDemo, plainMoves, plain, () => false);
        int before = plain.Entries.Count;
        HistoryEntry only = plainMoves.Commit("hand", "a", "10:00", "commit a", new[] { "a" })!;
        Check(plainDemo.Show("endgame") && plain.Entries.Count > before && plain.Entries.Skip(before).All(entry => entry.AfterEntry == only.Id), "the plain watch's entries");
        int kept = plain.Entries.Count;
        Check(plainMoves.Undo() && plainMoves.Commit("hand", "b", "10:01", "commit b", new[] { "b" }) != null, "the plain watch's second step");
        Equal(plain.Entries.Count, kept, "the plain watch recorded an orbit twice");
        // A step made before the one that earned an orbit never earns it afterwards, looked at before or not.
        var line = new MoveHistory(); var other = new CompletionLog(); SolvingState solved = demo.State;
        HistoryEntry older = line.Commit("hand", "a", "10:00", "commit a", new[] { "a" })!;
        HistoryEntry earner = line.Commit("hand", "b", "10:01", "commit b", new[] { "b" })!;
        int count = other.Check(solved, solved.Revision, line.LastApplied, sample: true, line.Applied).Count;
        Check(count > 0 && line.Undo() && line.LastApplied == older.Id, "the earning step undone");
        Equal(other.Check(solved, solved.Revision, line.LastApplied, sample: true, line.Applied).Count, 0, "an older step earned a withdrawn completion");
        Check(MoveHistory.MadeAfter(earner.Id, older.Id) && !MoveHistory.MadeAfter(older.Id, earner.Id) && !MoveHistory.MadeAfter(older.Id, older.Id), "the order of two entries");
        Check(MoveHistory.MadeAfter("t-10000", "t-9999") && !MoveHistory.MadeAfter("t-9999", "t-10000"), "the order past four digits");
        // The shell keeps this watch, the watch follows both the sample state and the History, and the log no longer
        // reads the revision to tell completions apart.
        string cells = Read("app/Chrome/Model/SessionCells.cs");
        Check(Repo("renderer/shell/project/D02/ShellSession.cs").Contains("if (sample?.Solve.Demo is { } demo && history != null) _ = new CompletionWatch(demo, history.Moves, log, () => history.EarnedMarks);", StringComparison.Ordinal), "the shell keeps no watch");
        Check(cells.Contains("demo.Changed += Look; moves.Changed += Look; Look();", StringComparison.Ordinal), "the watch does not follow the History");
        Check(!cells.Contains("kept.Revision == revision", StringComparison.Ordinal), "the log tells completions apart by the revision");
    }

    // ADR-D03.35 (B9, after the read of block 2): a completion whose step was undone is earned again when another step
    // solves the orbit, with the moment. Applying the old step again returns the old entries and adds none, and one
    // orbit never has two standing entries.
    private static void D03B9AnotherStepEarnsItAgain()
    {
        var demo = new SolvingDemo(Atlas); var moves = new MoveHistory();
        HistoryEntry before = moves.Commit("hand", "a", "10:00", "commit a", new[] { "a" })!;
        HistoryEntry first = moves.Commit("macro", "b", "10:01", "commit b", new[] { "b1", "b2" })!;
        SolvingState solved = demo.States[0];
        // The earning entry follows the same rule as Applied: none inside a partial undo of the only applied entry.
        Equal(moves.LastApplied, first.Id, "the last applied entry");
        var log = new CompletionLog();
        IReadOnlyList<CompletionEntry> earned = log.Check(solved, 7, moves.LastApplied, sample: true, moves.Applied);
        Check(earned.Count > 1 && earned[0].Moment, "the first completion");
        Equal(log.Check(solved, 7, moves.LastApplied, sample: true, moves.Applied).Count, 0, "the same check twice");
        Check(moves.StepBack(), "a partial undo");
        Equal(moves.LastApplied, before.Id, "the last applied entry inside a partial undo");
        Check(moves.Redo(), "the redo of the partial undo");
        // Undo: the entries are withdrawn. The sample's state is unchanged, so a check there is no new completion.
        Check(moves.Undo(), "undo");
        Equal(moves.LastApplied, before.Id, "the last applied entry after undo");
        Equal(log.Standing(moves.Applied).Count, 0, "after undo");
        Equal(log.Check(solved, 7, moves.LastApplied, sample: true, moves.Applied).Count, 0, "the unchanged state after undo");
        // Redo instead: the old entries stand again, and nothing is added.
        Check(moves.Redo(), "redo");
        Equal(log.Check(solved, 7, moves.LastApplied, sample: true, moves.Applied).Count, 0, "after redo");
        Sequence(log.Standing(moves.Applied), earned, "the old entries after redo");
        Equal(log.Entries.Count, earned.Count, "a duplicate after redo");
        // Another step solves the same orbits: the first step stays on a kept branch, and the orbits are earned again.
        Check(moves.Undo(), "undo again");
        HistoryEntry second = moves.Commit("hand", "c", "10:02", "commit c", new[] { "c" })!;
        Check(!moves.Applied(first.Id) && moves.Applied(second.Id), "the kept branch");
        IReadOnlyList<CompletionEntry> again = log.Check(solved, 7, moves.LastApplied, sample: true, moves.Applied);
        Equal(again.Count, earned.Count, "the orbits earned again");
        Check(again[0].Moment && again.Skip(1).All(entry => !entry.Moment) && again.All(entry => entry.AfterEntry == second.Id && entry.Revision == 7), "the entries earned again");
        Sequence(log.Standing(moves.Applied), again, "the entries that stand on the other line");
        Equal(CompletionLog.Earner(log.Standing(moves.Applied)), second.Id, "the moment's entry on the other line");
        Equal(log.Check(solved, 7, moves.LastApplied, sample: true, moves.Applied).Count, 0, "the second step's check twice");
        bool rule = again.Count > 0;
        Equal(log.Check(solved, 7, moves.LastApplied, sample: true, rule ? moves.Applied : null).Count, 0, "the rule passed as the shell passes it");
        // One orbit has one standing entry, whatever the log holds.
        IReadOnlyList<CompletionEntry> all = log.Standing(_ => true);
        Equal(all.Count, earned.Count, "two standing entries for one orbit");
        Equal(all.Select(entry => entry.Orbit).Distinct().Count(), all.Count, "an orbit stands twice");
        // Without the rule (no `applied`), the log is as before: one entry for an orbit, for good.
        var plain = new CompletionLog(); int once = plain.Check(solved, 7, first.Id, sample: true).Count;
        Equal(plain.Check(solved, 9, second.Id, sample: true).Count, 0, "the plain log recorded an orbit twice");
        Equal(plain.Entries.Count, once, "the plain log's entries");
        // The shell's watch earns by the last applied entry and passes the rule.
        string watch = Read("app/Chrome/Model/SessionCells.cs");
        Check(watch.Contains("string? earnedBy = rule ? moves.LastApplied : moves.Entries.LastOrDefault()?.Id;", StringComparison.Ordinal)
            && watch.Contains("log.Check(state, state.Revision, earnedBy, sample: true, rule ? moves.Applied : null, opening: moves.Entries.Count == 0);", StringComparison.Ordinal),
            "the watch does not earn by the last applied entry, or does not pass the rule");
    }

    // B9 (ADR-D03.35; T3-Q9 (A), T3-K2; the owner's reward rule of 2 October 2026): a completion entry and its moment
    // stand only while the step that earned them is applied in full. Undoing that step withdraws both, and applying it
    // again returns both: the log keeps the record. The reward switch is no part of this rule; it hides a drawing.
    private static void D03B9UndoWithdrawsTheCompletion()
    {
        var demo = new SolvingDemo(Atlas); var log = new CompletionLog(); var moves = new MoveHistory();
        HistoryEntry before = moves.Commit("hand", "a", "10:00", "commit a", new[] { "a" })!;
        HistoryEntry earned = moves.Commit("macro", "b", "10:01", "commit b", new[] { "b1", "b2" })!;
        IReadOnlyList<CompletionEntry> first = log.Check(demo.States[0], 7, earned.Id, sample: true);
        Check(first.Count > 1 && first[0].Moment && first.Skip(1).All(entry => !entry.Moment), "the first check");
        // Applied: every entry stands, and the mark sits on the History entry that earned it.
        Sequence(log.Standing(moves.Applied), first, "the entries that stand");
        Equal(CompletionLog.Earner(log.Standing(moves.Applied)), earned.Id, "the mark's entry");
        Check(moves.Applied(before.Id) && moves.Applied(earned.Id) && !moves.Applied("t-9999"), "which entries are applied");
        // One move back inside the completing step: it is no longer applied in full, so the entries and the moment go.
        Check(moves.StepBack() && !moves.Applied(earned.Id) && moves.Applied(before.Id), "a partial undo");
        Equal(log.Standing(moves.Applied).Count, 0, "after a partial undo");
        Equal(CompletionLog.Earner(log.Standing(moves.Applied)), (string?)null, "the mark after a partial undo");
        Check(moves.Redo() && moves.Applied(earned.Id), "the redo of a partial undo");
        Sequence(log.Standing(moves.Applied), first, "after that redo");
        // Undo of the completing step withdraws; the log keeps the record, so Redo returns it with its moment.
        Check(moves.Undo() && !moves.Applied(earned.Id), "undo");
        Equal(log.Standing(moves.Applied).Count, 0, "after undo");
        Equal(log.Entries.Count, first.Count, "the log's record");
        Check(moves.Redo(), "redo");
        Sequence(log.Standing(moves.Applied), first, "after redo");
        Equal(CompletionLog.Earner(log.Standing(moves.Applied)), earned.Id, "the mark after redo");
        // Another step after the undo puts the completing step on a kept branch: it is not applied, and its entries stay withdrawn.
        Check(moves.Undo(), "undo again");
        HistoryEntry other = moves.Commit("hand", "c", "10:02", "commit c", new[] { "c" })!;
        Check(!moves.Applied(earned.Id) && moves.Applied(other.Id), "the kept branch");
        Equal(log.Standing(moves.Applied).Count, 0, "on the other line");
        // An entry earned before any History entry always stands, and its mark stays on its own row.
        var early = new CompletionLog(); IReadOnlyList<CompletionEntry> opening = early.Check(demo.States[0], 1, null, sample: true);
        Sequence(early.Standing(_ => false), opening, "earned before any entry");
        Equal(CompletionLog.Earner(opening), (string?)null, "no History entry earned it");
        // Rewards are on by default, and the switch decides only whether the moment is drawn.
        Check(new MotionSettings().Rewards && Read("app/Chrome/Model/Appearance.cs").Contains("public bool Rewards { get; set; } = true;", StringComparison.Ordinal), "rewards are off by default");
        Check(MotionSettings.Shows(MotionUses.OrbitComplete, true) && !MotionSettings.Shows(MotionUses.OrbitComplete, false), "the switch");
        string panel = Read("app/Chrome/Ui/SessionPanels.cs");
        Check(panel.Contains("if (!drawn) return moment;", StringComparison.Ordinal) && panel.Contains("IReadOnlyList<CompletionEntry> standing = EarnedMarks ? log.Standing(Moves.Applied) : log.Entries;", StringComparison.Ordinal),
            "History does not keep the slot or read the entries that stand");
        // The switch is a row of the command table with no key (CR-D03-7; K2 SM-01), and no draft row beside it.
        Check(CommandRegistry.FromTable(Repo("docs/progress/1.0/command-table.json")).Commands.ContainsKey("reward.set") && !Read("data/design/command-rows-d03.json").Contains("rewards", StringComparison.Ordinal), "the switch has no row, or two");
        foreach (string keys in new[] { "data/design/keymap.json", "data/design/keymap-d03.json" })
            Check(!Read(keys).Contains("reward.set", StringComparison.Ordinal), "the switch has a key in " + keys);
    }

    // B10 (ADR-D03.21, .22; T2-Q5 (1), T2-Q6 (1)): a block is the solver's own list of pieces of one orbit. No block
    // changes the state; the active block is the Library's selected block, else the working orbit's Home block, and is
    // never chosen from the residual; Local outlines every block of the focus set, and Global outlines only the active
    // block and anchors the others.
    private static void D03B10BlocksAreTheSolversLists()
    {
        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State; int orbit = state.Orbit, other = state.Atlas.StageOrder.First(id => id != orbit);
        var library = new LibraryModel();
        BlockSet set = BlockSet.Sample(state.Atlas, library.Records, orbit);
        string[] named = library.Records.Where(record => record.Kind == LibraryKind.Block).Select(record => record.Name).ToArray();
        Check(named.Length >= 1, "the sample Library has no block record");
        // The sample blocks are the Library's block records, each with pieces of the one orbit.
        Sequence(set.Blocks.Select(block => block.Name), named, "the sample blocks");
        Check(set.Blocks.All(block => block.Kind == BlockKind.Named && block.Orbit == orbit && block.Members.Count == 3 && block.Members.All(piece => piece >= 0 && piece < state.Atlas.Orbits[orbit].Pieces)), "a sample block's pieces");
        Block corner = set.Find(named[0])!;

        // The active block: the Library's selected block; any other selection, or none, gives the working orbit's Home block.
        string before = TruthText.Write(state, false);
        Check(ReferenceEquals(set.Active(named[0], orbit), corner), "the selected block is not active");
        string macro = library.Records.First(record => record.Kind == LibraryKind.Macro).Name;
        Block home = set.Active(macro, orbit);
        Equal((home.Name, home.Kind, home.Orbit, home.Members.Count), (BlockSet.HomeName(orbit), BlockKind.Home, orbit, 0), "the default active block");
        Check(ReferenceEquals(set.Active(null, orbit), home) && ReferenceEquals(set.Home(orbit), home), "the Home block is made twice");
        Check(ReferenceEquals(set.Active(BlockSet.HomeName(orbit), other), set.Home(other)), "a Home block's name chose it from another orbit");
        // Never from the residual: with every residual changed, the same selection and working orbit give the same block.
        foreach (OrbitResidual residual in state.Residuals.Values) (residual.NotHome, residual.WrongBuffer, residual.Orientation, residual.UnknownFrames) = (null, null, null, null);
        state.Target = null;
        Check(ReferenceEquals(set.Active(named[0], orbit), corner) && ReferenceEquals(set.Active(null, orbit), home), "the residual or the Target changed the active block");
        demo.Reset(); state = demo.State;
        Equal(TruthText.Write(state, false), before, "the demo state");

        // The block keys: the piece at the Target joins the active block, and leaves it; each says why when nothing changed.
        int changes = 0; set.Changed += () => changes++;
        int piece = state.Occupant(state.Target ?? 0);
        Equal(set.Add(home, orbit, piece), (string?)null, "adding the piece at the Target");
        Check(home.Holds(piece) && home.Members.Count == 1 && changes == 1, "the piece did not join");
        Equal(set.Add(home, orbit, piece), OrbitAtlas.Piece(piece) + " is already in " + home.Name, "adding it twice");
        Equal(set.Add(home, other, piece),
            $"{home.Name} is a block of {OrbitAtlas.Name(orbit)}, and the Target is in {OrbitAtlas.Name(other)}; select a block of {OrbitAtlas.Name(other)} in the Library, or none, to use its Home block",
            "a piece of another orbit");
        Equal(set.Add(home, orbit, state.Atlas.Orbits[orbit].Pieces), $"{OrbitAtlas.Name(orbit)} has no piece {OrbitAtlas.Piece(state.Atlas.Orbits[orbit].Pieces)}", "a piece the orbit does not have");
        Equal(changes, 1, "a refused add told the views");
        Equal(set.Remove(home, orbit, piece), (string?)null, "removing it");
        Equal(set.Remove(home, orbit, piece), OrbitAtlas.Piece(piece) + " is not in " + home.Name, "removing it twice");
        Check(!home.Holds(piece) && changes == 2, "the piece did not leave");
        // No block changes the state: the strip and the rail read the same after every add and remove.
        Equal(TruthText.Write(state, false), before, "a block changed the state");

        // Stepping through a block's members follows the solver's order and goes around; an empty block has no step.
        Equal(BlockSet.After(home, null), (int?)null, "a step in an empty block");
        Sequence(new int?[] { BlockSet.After(corner, null), BlockSet.After(corner, corner.Members[0]), BlockSet.After(corner, corner.Members[2]), BlockSet.After(corner, -5) },
            new int?[] { corner.Members[0], corner.Members[1], corner.Members[0], corner.Members[0] }, "the steps");

        // The views. Local: every block of the focus set, no anchor. Global: only the active block, one anchor for each other.
        Block far = set.Define("Far block", other, 0, 1);
        Equal(set.Add(home, orbit, 9), (string?)null, "a member for the Home block");
        BlockMap local = set.Local((o, _) => o == orbit);
        Sequence(local.Outlined, new[] { corner, home }, "Local's outlines");
        Equal(local.Anchored.Count, 0, "Local anchors a block");
        Equal(set.Local((_, _) => false).Outlined.Count, 0, "a block outside the focus set is outlined");
        Sequence(set.Local((o, p) => o == other && p == 1).Outlined, new[] { far }, "a block with one member in focus");
        BlockMap global = set.Global(corner);
        Sequence(global.Outlined, new[] { corner }, "Global's outline");
        Sequence(global.Anchored, new[] { home, far }, "Global's anchors");
        // An empty block draws nothing, active or not.
        Block empty = set.Home(state.Atlas.StageOrder.First(id => id != orbit && id != other));
        Equal(set.Global(empty).Outlined.Count, 0, "an empty active block is outlined");
        Check(!set.Global(corner).Anchored.Contains(empty) && !set.Local((_, _) => true).Outlined.Contains(empty), "an empty block is drawn");
        // Two blocks never share a name, and a block holds each of its pieces once, from its own orbit.
        Refuse(() => set.Define("Far block", orbit, 3), "Far block");
        Refuse(() => set.Define("Twice", orbit, 3, 3), "Twice");
        Refuse(() => set.Define("Outside", orbit, state.Atlas.Orbits[orbit].Pieces), "Outside");
        // The model reads no state: its file names no residual, Target or solving state.
        string source = Read("app/Chrome/Model/Blocks.cs");
        foreach (string word in new[] { "SolvingState", "OrbitResidual", "Residuals", "NotHome", ".Target" })
            Check(!source.Contains(word, StringComparison.Ordinal), "the block model reads " + word);
    }

    // B11 (ADR-D03.34; T3-Q8 (A)): pinned cards are capped at 4 by default; the cap is set from 1 to 8, and one action
    // removes all. Lowering the cap removes no card.
    private static void D03B11CardsCapAndRemoveAll()
    {
        var cards = new PinnedCards(PinnedCards.SolveCap); int changes = 0; cards.Changed += () => changes++;
        Equal((PinnedCards.SolveCap, PinnedCards.MinCap, PinnedCards.MaxCap, cards.Cap), (4, 1, 8, 4), "the cap's default and range");
        for (int cap = 0; cap < 4; cap++) Equal(cards.Pin(cap), (string?)null, "pin " + cap);
        Equal(cards.Pin(4), "at most 4 pinned cards; unpin one first", "the fifth card");
        Equal(cards.CountWords, "4 of 4 pinned", "the count line");
        // The cap is set from 1 to 8; a refused cap changes nothing.
        Equal(cards.SetCap(0), "the cap is 1 to 8", "a cap of 0");
        Equal(cards.SetCap(9), "the cap is 1 to 8", "a cap of 9");
        Equal(cards.Cap, 4, "a refused cap");
        changes = 0;
        Equal(cards.SetCap(8), (string?)null, "a cap of 8");
        Equal((cards.Cap, changes), (8, 1), "the cap of 8");
        Equal(cards.SetCap(8), (string?)null, "the same cap again");
        Equal(changes, 1, "the same cap told the panel");
        for (int cap = 4; cap < 8; cap++) Equal(cards.Pin(cap), (string?)null, "pin " + cap);
        Equal(cards.Track(4021), "at most 8 pinned cards; unpin one first", "the ninth card");
        // Lowering the cap removes no card; it stops new pins until cards are unpinned.
        Equal(cards.SetCap(1), (string?)null, "a cap of 1");
        Equal((cards.Cards.Count, cards.CountWords), (8, "8 of 1 pinned"), "lowering the cap");
        Equal(cards.Pin(20), "at most 1 pinned card; unpin one first", "a pin over the lowered cap");
        // The cap is kept with the cards.
        var kept = new PinnedCards(PinnedCards.SolveCap); kept.Restore(cards.Store());
        Equal((kept.Cap, kept.Cards.Count), (1, 1), "the kept cap");
        // Remove all: every card goes in one action, and the reference state stays.
        cards.SetReference(new CardReader("saved")); changes = 0;
        Equal(cards.UnpinAll(), 8, "Remove all");
        Equal((cards.Cards.Count, cards.Reference, changes), (0, "saved", 1), "after Remove all");
        Equal(cards.UnpinAll(), 0, "Remove all with no card");
        Equal(changes, 1, "an empty Remove all told the panel");
        Equal(cards.Pin(20), (string?)null, "a pin after Remove all");
        // A host that names no cap keeps ADR-D01.24's default.
        Equal((new PinnedCards().Cap, PinnedCards.DefaultCap), (6, 6), "ADR-D01.24's default");
        // The shell's cards take the cap of 4 and ask the panel for its head.
        string shell = Repo("renderer/shell/project/D02/ShellCards.cs");
        Check(shell.Contains("new(PinnedCards.SolveCap)", StringComparison.Ordinal) && shell.Contains("{ CapControls = true }", StringComparison.Ordinal), "the shell's cards");
    }

    // B12 (ADR-D03.32; T3-Q6 (A)): the commit bar is one line for the Draft line and a presented preview, and folds into
    // two lines at the compact density; its check-mode chip reads unchecked where no check ran.
    private static void D03B12OneCommitBar()
    {
        DesignSystem system = DesignSystem.Parse(Read("data/design/system.json"));
        Check(system.Densities.Contains(CommitLines.FoldsAt), "the folding density is no preset");
        foreach (string density in system.Densities) Equal(CommitLines.Of(density), density == "compact" ? 2 : 1, "the lines at " + density);
        Check(system.Densities.Any(density => CommitLines.Of(density) == 1), "no density shows the bar on one line");
        string line = Read("app/Chrome/Ui/DraftLine.cs");
        Check(line.Contains("public int Lines => OneLine ? CommitLines.Of(tokens().Density) : 2;", StringComparison.Ordinal) && line.Contains("Vertical = Lines == 2;", StringComparison.Ordinal),
            "the bar does not follow the rule");
        // Where no check ran, the chip reads unchecked in each mode (A5 of part 1; the host's operation.check is K2's).
        Equal(CheckChipWords.Text(CheckChipWords.None), "Net \u00b7 unchecked", "the chip with no check");
    }
}
