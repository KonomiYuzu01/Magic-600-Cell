using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 wiring package P0: R1 to R7 of ADR-D03's acceptance (docs/wiki/decisions/owner-decisions-2026-12-09-d03-acceptance.md),
// on the lab's registry and the sample demo. What needs a mounted control is in Live/D03UiA.cs (the d03-ui lane); the
// shell's own wiring is read from its source, because the lab does not build it. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P0Tests() => new (string, Action)[]
    {
        ("K2P0R1ASwitchThatUnsetsRolesIsAsked", K2P0R1ASwitchThatUnsetsRolesIsAsked),
        ("K2P0R2AnUnknownFrameSaysWhy", K2P0R2AnUnknownFrameSaysWhy),
        ("K2P0R3SetTargetWithoutAPositionNamesNothing", K2P0R3SetTargetWithoutAPositionNamesNothing),
        ("K2P0R3ABufferRoleAloneMovesNothing", K2P0R3ABufferRoleAloneMovesNothing),
        ("K2P0R4TypedTextRunsNoSeriesOfKeys", K2P0R4TypedTextRunsNoSeriesOfKeys),
        ("K2P0R4SeparateKeysStillRun", K2P0R4SeparateKeysStillRun),
        ("K2P0R4TheShellAsksBeforeAnyKeyRuns", K2P0R4TheShellAsksBeforeAnyKeyRuns),
        ("K2P0R5ATypedRoleIsKept", K2P0R5ATypedRoleIsKept),
        ("K2P0R5TheHintSpellsTheCallAsTheEchoDoes", K2P0R5TheHintSpellsTheCallAsTheEchoDoes),
        ("K2P0R5ARefusedCallIsNotEchoed", K2P0R5ARefusedCallIsNotEchoed),
        ("K2P0R6NoExampleIsAnAnswer", K2P0R6NoExampleIsAnAnswer),
        ("K2P0R7F1AnswersForTheControlOrSaysThereIsNone", K2P0R7F1AnswersForTheControlOrSaysThereIsNone),
    };

    private static readonly string[] K2P0Roles = { "Target", "Occupant", "Wanted", "Buffer A", "Buffer B" };

    // R1: a switch that would leave a role unset, which is set now, is asked first. Declining leaves everything as it
    // was; confirming names the orbit once. With nothing to lose no question opens, and any change of the strip closes one.
    private static void K2P0R1ASwitchThatUnsetsRolesIsAsked()
    {
        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State; var gate = new OrbitGate(demo);
        int home = state.Orbit, other = Atlas.StageOrder.First(o => o != home);
        Sequence(state.UnsetBy(other), K2P0Roles, "the roles a switch would unset: " + string.Join(", ", state.UnsetBy(other)));
        IReadOnlyList<StripCell> before = state.Cells();
        Check(gate.Ask(other) && gate.Asking == other, "the switch is not asked");
        Check(gate.Question.Contains(OrbitAtlas.Name(other), StringComparison.Ordinal) && K2P0Roles.All(role => gate.Question.Contains(role, StringComparison.Ordinal)),
            "the question does not name the orbit and the roles: " + gate.Question);
        Check(state.Orbit == home && state.Cells().SequenceEqual(before), "the question changed the state");
        gate.Decline();
        Check(gate.Asking == null && gate.Confirm() == null && state.Orbit == home && state.Cells().SequenceEqual(before), "declining did not leave everything as it was");
        Check(gate.Ask(other), "the question does not open again");
        Equal(gate.Confirm(), (int?)other, "the confirmed orbit");
        Check(gate.Asking == null && gate.Confirm() == null, "one question was confirmed twice");
        // The orbit that was left kept its roles, so going back unsets nothing and needs no question.
        Equal(demo.SwitchOrbit(OrbitAtlas.Name(other)), null, "the switch");
        Equal(demo.State.UnsetBy(home).Count, 0, "an orbit with no role set has something to lose");
        Check(!gate.Ask(home) && gate.Asking == null, "a switch with nothing to lose is asked");
        Equal(demo.SwitchOrbit(OrbitAtlas.Name(home)), null, "the way back");
        Check(demo.State.Cells().SequenceEqual(before), "the roles did not come back");
        // Only what is lost is named: with its own Target set, the other orbit keeps Target, Occupant and Wanted.
        Equal(demo.SwitchOrbit(OrbitAtlas.Name(other)), null, "the switch again");
        Equal(demo.SetTarget(OrbitAtlas.Position(0)), null, "a Target there");
        Equal(demo.SwitchOrbit(OrbitAtlas.Name(home)), null, "and back");
        Sequence(state.UnsetBy(other), new[] { "Buffer A", "Buffer B" }, "the roles named are not the ones lost");
        // Any change of the strip closes a standing question: it was about another state.
        Check(gate.Ask(other), "the question");
        Equal(demo.SetTarget(OrbitAtlas.Position(1)), null, "a change of the strip");
        Equal(gate.Asking, null, "a question about an older state stands");
        Check(!gate.Ask(home) && !gate.Ask(-1) && !gate.Ask(OrbitAtlas.Count), "the working orbit, or no orbit, is asked");
    }

    // R2: an orbit whose frame is unknown is told apart from one that is known, and says why. A count of zero is known.
    private static void K2P0R2AnUnknownFrameSaysWhy()
    {
        SolvingState state = new SolvingDemo(Atlas).State;
        IReadOnlyList<RailCell> cells = OrbitRailModel.Cells(state, false);
        string? Why(RailCell cell) => state.Residuals[cell.Orbit].FrameUnknown;
        Equal(Why(cells.Single(c => c.Orbit == Atlas.StageOrder[20])), "no counts are given for this orbit", "an orbit with no counts");
        Equal(Why(cells.First(c => state.Residuals[c.Orbit].UnknownFrames == 12)), "12 pieces have no known frame", "an orbit with unknown frames");
        foreach (RailCell cell in cells) Equal(Why(cell) != null, cell.Status == "unknown_frame", cell.Id + ": the reason and the status disagree");
        Check(cells.Any(c => Why(c) == null) && cells.Where(c => c.Solved).All(c => Why(c) == null), "a known orbit reads as unknown");
        var one = new OrbitResidual { NotHome = 0, WrongBuffer = 0, Orientation = 0, UnknownFrames = 1 };
        Equal(one.FrameUnknown, "1 piece has no known frame", "one piece");
        one.UnknownFrames = 0; Equal(one.FrameUnknown, null, "zero unknown frames");
        one.Orientation = null; Equal(one.FrameUnknown, "no count is given of its orientation errors", "one count that is not given");
        // Whoever gives the state may give the reason; it is said only while the frame is unknown.
        one.UnknownGiven = "the scan has not finished"; Equal(one.FrameUnknown, "the scan has not finished", "a given reason");
        one.Orientation = 0; Equal(one.FrameUnknown, null, "a given reason on a known orbit");
        string rail = Read("app/Chrome/Ui/OrbitRail.cs");
        Check(Regex.Matches(rail, @"FrameLine\(").Count >= 3, "the rail's tip and its opened cell do not say it");
    }

    // R3: Set Target with no position names nothing and says what it needs. The step stays under the word "next" alone.
    private static void K2P0R3SetTargetWithoutAPositionNamesNothing()
    {
        foreach (string id in new[] { "mid", "endgame", "fresh" })
        {
            var demo = new SolvingDemo(Atlas); Check(demo.Show(id), "no state " + id);
            IReadOnlyList<StripCell> before = demo.State.Cells(); int raised = 0; demo.Changed += () => raised++;
            foreach (string? argument in new[] { null, "", "p####", "nowhere" })
            {
                Equal(demo.SetTarget(argument), "it needs a position p####", $"{id}: Set Target with \"{argument}\"");
                Check(demo.State.Cells().SequenceEqual(before) && raised == 0, $"{id}: Set Target with \"{argument}\" changed the strip");
            }
        }
        var named = new SolvingDemo(Atlas); int from = named.State.Target!.Value;
        Equal(named.SetTarget("next"), null, "the step the solver asks for by its name");
        Check(named.State.Target != from && named.State.Unfinished().Contains(named.State.Target!.Value) && named.State.Problems().Count == 0, "the named step is not the next unfinished position");
        Equal(named.SetTarget(OrbitAtlas.Position(from)), null, "a named position"); Equal(named.State.Target, (int?)from, "the named position");
        // The live view's picked cell keeps its way: with no argument the shell asks its own pick first.
        string shell = Repo("renderer/shell/project/ShellChrome.cs");
        Check(shell.Contains("case \"target.current.set\" when pickedTarget != null && argument == null: pickedTarget(); break;", StringComparison.Ordinal), "a picked piece lost its way to the Target");
        // The rows that rest on the solver's own lists are as they were.
        Equal(new SolvingDemo(Atlas).SetNext(null), null, "Next bookmarks the Wanted piece the solver's Target names");
    }

    // R3: a buffer's role alone moves no buffer; "A:next" is the step, and it passes the other roles as before.
    private static void K2P0R3ABufferRoleAloneMovesNothing()
    {
        foreach (string role in new[] { "A", "B" })
        {
            var demo = new SolvingDemo(Atlas); IReadOnlyList<StripCell> before = demo.State.Cells();
            foreach (string argument in new[] { role, role.ToLowerInvariant(), role + ":", role + ":p####" })
                foreach (Func<string, string?> run in new Func<string, string?>[] { a => demo.AssignBuffer(a), a => demo.AssignBufferPassing(a) })
                {
                    Equal(run(argument), "it needs a position p####", "Assign Buffer with \"" + argument + "\"");
                    Check(demo.State.Cells().SequenceEqual(before), "Assign Buffer with \"" + argument + "\" moved a buffer");
                }
            Equal(demo.AssignBufferPassing(role + ":next"), null, "the step by its name");
            Check(demo.State.Problems().Count == 0 && !demo.State.Cells().SequenceEqual(before), "the step made an ill-formed tuple, or none was made");
        }
        Equal(new SolvingDemo(Atlas).AssignBufferPassing(null), "it needs the role A or B", "no role");
    }

    // What a run of presses does: the keys that reach the keymap, at a steady pace and with no text field focused.
    private static string K2P0Reached(TypedRun run, string text, double start, double pace, Func<char, bool>? own = null) =>
        string.Concat(text.Where((letter, i) => !run.Press(start + i * pace, letter.ToString(), true, false, own?.Invoke(letter) == true, false)));

    // R4: a word typed with no field focused reaches at most its first key, and a word whose field lost the focus none.
    private static void K2P0R4TypedTextRunsNoSeriesOfKeys()
    {
        CommandRegistry registry = LabRegistry(); Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        const string word = "beach";
        Check(word.Count(c => keys.Resolve(char.ToUpperInvariant(c).ToString(), new[] { Keymap.Global }) != null) >= 3, "the fixture: the word holds too few global keys");
        Equal(K2P0Reached(new TypedRun(), word, 10, .12), "b", "the keys that a typed word reaches");
        // The word began in a field, which lost the focus by itself: no key of the rest runs, a twist key included.
        var run = new TypedRun();
        foreach (int i in new[] { 0, 1 }) Check(!run.Press(5 + i * .2, "x", true, true, false, false), "a field's own letters were taken from it");
        Equal(K2P0Reached(run, "jab", 5.4, .2, c => c == 'j'), "", "the rest of a word whose field lost the focus");
        Check(run.Running, "the run does not say that it stands");
        // A pause ends it; so do Enter, Escape and a click, after which the next key works at once.
        Equal(run.Press(5.8 + TypedRun.Pause + .01, "h", true, false, false, false), false, "a key after a pause");
        run = new TypedRun(); Check(!run.Press(5, "x", true, true, false, false), "a field's letter"); run.End();
        Equal(run.Press(5.05, "j", true, false, true, false), false, "a twist key straight after Enter or a click");
    }

    // R4: what is no typing keeps its keys: one key again and again, keys at the pace of separate acts, a chain of the
    // session's own twist keys however fast, and a surface that takes keys of its own.
    private static void K2P0R4SeparateKeysStillRun()
    {
        Equal(K2P0Reached(new TypedRun(), "eeeee", 1, .06), "eeeee", "one key pressed again and again");
        Equal(K2P0Reached(new TypedRun(), "hxcse", 1, .4), "hxcse", "separate keys");
        Equal(K2P0Reached(new TypedRun(), "jkljkl", 1, .05, _ => true), "jkljkl", "a chain of twist keys");
        Equal(K2P0Reached(new TypedRun(), "hjk", 1, .1, c => c != 'h'), "hjk", "a twist after a view key");
        var run = new TypedRun();
        foreach ((int i, char digit) in "012".Select((c, i) => (i, c)))
            Equal(run.Press(1 + i * .1, digit.ToString(), true, false, false, true), false, "a key of an open menu, a held seat or a key capture");
        Equal(run.Press(1.35, "h", true, false, false, false), false, "the first key after it");
        // A key that prints nothing (a chord, an arrow) is never typing.
        run = new TypedRun();
        for (int i = 0; i < 4; i++) Equal(run.Press(1 + i * .05, "Ctrl+" + i, false, false, false, false), false, "a chord");
    }

    // R4: the shell asks before a key reaches the host keys, the keymap or the session, and lets every held key go when
    // the window loses the focus.
    private static void K2P0R4TheShellAsksBeforeAnyKeyRuns()
    {
        string shell = Repo("renderer/shell/project/ShellChrome.cs"), hold = Read("app/Chrome/Ui/KeyHold.cs"), rail = Read("app/Chrome/Ui/OrbitRail.cs");
        string take = shell.Split("internal bool TakePreviewKey(InputEventKey key)")[1].Split("\n    }\n")[0];
        Check(take.Contains("if (Stray(key)) return true;", StringComparison.Ordinal), "a key of a typed run reaches the session");
        Check(take.IndexOf("Stray(key)", StringComparison.Ordinal) < take.IndexOf("_preview is not", StringComparison.Ordinal), "a pending preview takes a typed letter first");
        Check(hold.Contains("public event Action? FocusLost;", StringComparison.Ordinal), "the key hold does not say that the focus was lost");
        Check(shell.Contains("keyHold.FocusLost += ", StringComparison.Ordinal) && shell.Contains("if (radial.Held) radial.Close();", StringComparison.Ordinal)
            && shell.Contains("keyMap.Shown.Release(double.PositiveInfinity)", StringComparison.Ordinal), "a held radial menu or key map outlives the focus");
        Check(rail.Contains("public override void _Notification(int what)", StringComparison.Ordinal), "the rail's held orbit key outlives the focus");
        // Released at an endless time, the key map's hold is never read as the tap that pins it.
        var map = new KeyMapShow(); map.Press(1); map.Release(double.PositiveInfinity);
        Check(!map.Held && !map.Pinned, "the lost focus pinned the key map");
    }

    // R5: Enter on a role that was typed keeps it and asks for the position.
    private static void K2P0R5ATypedRoleIsKept()
    {
        PaletteModel model = D03RunFixPalette(true);
        foreach ((string typed, string? given) in new (string, string?)[]
        {
            ("> buffer.assign B", "B"), ("> buffer.assign b", "B"), ("buffer.assign B", "B"), ("assign buffer B", "B"), ("buffer b", "B"),
            ("buffer.assign(\"B\");", "B"), ("buffer.assign", null), ("Assign Buffer A or B", null), ("assign", null),
        })
        {
            PaletteRow row = model.Find(typed).First(r => r.Command == "buffer.assign");
            Check(model.Lacks(row), $"\"{typed}\" runs with no position");
            Equal(model.Given(typed, row), given, $"what \"{typed}\" gives");
        }
        string entry = PaletteModel.Entry("buffer.assign", "B");
        Equal(entry, "> buffer.assign B ", "the line that asks for the position");
        Check(model.Find(entry) is { Count: 1 } waiting && waiting[0].Argument == "B" && model.Lacks(waiting[0]), "the line with the role does not wait for its position");
        Check(model.Find(entry + "p0001") is { Count: 1 } whole && whole[0].Argument == "B:p0001" && !model.Lacks(whole[0]), "the role was lost when the position was typed");
        Check(model.Lacking("buffer.assign(\"B\");") != null && model.Lacking("buffer.assign(\"B:p0001\");") == null && model.Lacking("buffer.assign(\"B:next\");") == null, "a typed call");
        // A word that is no role is no part of the argument: the handler says what is wrong with it.
        Check(model.Typed("buffer.assign", "C") is { } wrong && !model.Lacks(wrong), "a wrong role is kept as a role");
        string palette = Read("app/Chrome/Ui/CommandPalette.cs");
        Check(palette.Contains("Model.Given(Query.Text, row)", StringComparison.Ordinal), "Enter in the palette does not keep what was typed");
    }

    // R5: the hint writes a call as the echo writes it, by the one speller, and asks only for what is still missing.
    private static void K2P0R5TheHintSpellsTheCallAsTheEchoDoes()
    {
        PaletteModel model = D03RunFixPalette(true);
        Equal(model.Needs("target.current.set", null), "Set Target: it needs a position p####, as in " + CallLine.Echo("target.current.set", "p####"), "Set Target's hint");
        Equal(model.Needs("buffer.assign", null), "Assign Buffer A or B: it needs the role A or B and a position p####, as in buffer.assign(\"role:p####\");", "the hint with nothing typed");
        Equal(model.Needs("buffer.assign", "B"), "Assign Buffer A or B: it needs a position p####, as in buffer.assign(\"B:p####\");", "the hint with the role typed");
        string palette = Read("app/Chrome/Ui/CommandPalette.cs");
        Check(!palette.Contains("as in > {", StringComparison.Ordinal), "the palette spells a call in a second way");
    }

    // R5: the console's echo says that a call ran, so a refused one is not echoed.
    private static void K2P0R5ARefusedCallIsNotEchoed()
    {
        Check(CallResult.Refused(4, (5, "Set Target: it needs a position p####", true)), "a handler's refusal reads as a run");
        Check(!CallResult.Refused(4, (4, "Set Target: it needs a position p####", true)), "an older refusal is read as this run's");
        Check(!CallResult.Refused(4, (5, "Target p0001", false)), "a result reads as a refusal");
        Check(!CallResult.Refused(4, (5, "invalid: Target and Buffer A are one position", true)), "a call that ran and left an ill-formed tuple reads as refused");
        string solve = Read("app/Live/LabSolve.cs");
        Check(solve.Contains("bad.Count > 0 ? \"" + CallResult.Invalid + "\" + bad[0].Text", StringComparison.Ordinal), "the words of a call that ran changed");
        string run = Repo("renderer/shell/project/ShellChrome.cs").Split("void ExecuteAt(string command")[1].Split("void Echo(string command")[0];
        int handled = run.IndexOf("case var handled when sample != null", StringComparison.Ordinal), echoed = run.LastIndexOf("Echo(command, argument);", StringComparison.Ordinal);
        Check(handled > 0 && echoed > handled, "the shell echoes a call before its handler has answered");
        Check(run.Contains("CallResult.Refused(", StringComparison.Ordinal), "the shell echoes a call whatever its handler answered");
    }

    // R6: no example that a hint, a placeholder or a refusal shows names a position, a piece, an orbit or a cap.
    private static void K2P0R6NoExampleIsAnAnswer()
    {
        var concrete = new Regex(@"\b(pc?\d{2,}|O\d{2}|cap \d+)\b");
        CommandRegistry registry = LabRegistry(); PaletteModel model = D03RunFixPalette(true); int forms = 0;
        foreach (string command in registry.Commands.Keys)
            if (model.Form(command) is { } form)
            {
                forms++;
                Check(!concrete.IsMatch(form.Words) && !concrete.IsMatch(form.Example) && !form.Example.Any(char.IsDigit), $"{command}'s hint names one: {form.Words}, {form.Example}");
                // The schematic form is no argument: typed as it stands it names nothing.
                Check(form.Kinds.Select((kind, i) => (kind, word: form.Example.Split(CallLine.Join).ElementAtOrDefault(i) ?? "")).All(x => ArgumentReader.Read(x.kind, x.word) == null), command + "'s example reads as an argument");
            }
        Check(forms >= 4, $"only {forms} rows have a form");
        var demo = new SolvingDemo(Atlas);
        foreach (string? why in new[] { demo.SetTarget("x"), demo.AssignBuffer("A:x"), demo.SetNext("x"), BlockKeys.BadPosition, SampleSelections.NoSelection })
            Check(why != null && !concrete.IsMatch(why), "a refusal names one: " + why);
        // The words on screen in this package's files; "from O00 to O34" is a range and no example.
        foreach (string file in new[] { "Model/PaletteArguments", "Model/BlockKeys", "Model/Solving", "Model/Commands", "Ui/CommandPalette", "Ui/KeyHold", "Ui/OrbitRail" })
            foreach (string line in Read("app/Chrome/" + file + ".cs").Split('\n'))
            {
                string code = Regex.Replace(line, @"^\s*//.*$|\s//\s.*$", "");
                foreach (Match text in Regex.Matches(code, "\"([^\"]*)\""))
                    Check(!concrete.IsMatch(text.Value.Replace("from O00 to O34", "", StringComparison.Ordinal)), file + ".cs shows one: " + text.Value);
            }
    }

    // R7: F1 answers for the control under the pointer or the focus; with no help for it, it says so, and it never opens
    // the palette. A hint that sends the solver to the palette names the palette's own key, in every mode.
    private static void K2P0R7F1AnswersForTheControlOrSaysThereIsNone()
    {
        Equal(HelpRoute.Topic("cap", "orbit", "relationship-strip"), "cap", "a named topic");
        Equal(HelpRoute.Topic(null, "orbit", "relationship-strip"), "orbit", "the pointer's control");
        Equal(HelpRoute.Topic(null, null, "relationship-strip"), "relationship-strip", "the focused control");
        Equal(HelpRoute.Topic(null, null, null), null, "no control with help");
        string shell = Repo("renderer/shell/project/ShellChrome.cs"), help = shell.Split("case \"help.open\":")[1].Split("break;")[0];
        Check(!help.Contains("palette.Open", StringComparison.Ordinal), "F1 opens the palette");
        Check(help.Contains("frame.Say(HelpRoute.None, true)", StringComparison.Ordinal) && help.Contains("GuiGetFocusOwner()", StringComparison.Ordinal), "F1 does not read the focus, or is silent with no help");
        string route = shell.Split("// B32 findings: ")[1].Split("var sentences =")[0];
        Check(!route.Contains("if (sample != null)", StringComparison.Ordinal), "outside sample mode a hint still sends the solver to the palette by F1");
    }
}
