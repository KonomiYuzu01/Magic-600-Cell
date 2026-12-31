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
        ("K2P0R2AnUndefinedRailGivesNoFrameCount", K2P0R2AnUndefinedRailGivesNoFrameCount),
        ("K2P0R3SetTargetWithoutAPositionNamesNothing", K2P0R3SetTargetWithoutAPositionNamesNothing),
        ("K2P0R3ABufferRoleAloneMovesNothing", K2P0R3ABufferRoleAloneMovesNothing),
        ("K2P0R3OnlyAPositionNamesATargetOrABuffer", K2P0R3OnlyAPositionNamesATargetOrABuffer),
        ("K2P0R3ABufferTakesOnePositionAndNoMore", K2P0R3ABufferTakesOnePositionAndNoMore),
        ("K2P0R4TypedTextRunsNoSeriesOfKeys", K2P0R4TypedTextRunsNoSeriesOfKeys),
        ("K2P0R4SeparateKeysStillRun", K2P0R4SeparateKeysStillRun),
        ("K2P0R4AMixedBurstIsTyping", K2P0R4AMixedBurstIsTyping),
        ("K2P0R4ABurstEndsWithItsPace", K2P0R4ABurstEndsWithItsPace),
        ("K2P0R4AStallBeginsNoRun", K2P0R4AStallBeginsNoRun),
        ("K2P0R4NoSingleKeyCommitsOrUndoes", K2P0R4NoSingleKeyCommitsOrUndoes),
        ("K2P0R4TheShellAsksBeforeAnyKeyRuns", K2P0R4TheShellAsksBeforeAnyKeyRuns),
        ("K2P0R4AHeldOrbitKeyLeavesATextFieldItsDigits", K2P0R4AHeldOrbitKeyLeavesATextFieldItsDigits),
        ("K2P0R5ATypedRoleIsKept", K2P0R5ATypedRoleIsKept),
        ("K2P0R5ATypedIdWinsOverPinnedAndUsedRows", K2P0R5ATypedIdWinsOverPinnedAndUsedRows),
        ("K2P0R5ATypedRoleComesBeforeARankedStep", K2P0R5ATypedRoleComesBeforeARankedStep),
        ("K2P0R5TheHintSpellsTheCallAsTheEchoDoes", K2P0R5TheHintSpellsTheCallAsTheEchoDoes),
        ("K2P0R5ARefusedCallIsNotEchoed", K2P0R5ARefusedCallIsNotEchoed),
        ("K2P0R5TheBarAndTheScriptRowsEchoNoRefusedCall", K2P0R5TheBarAndTheScriptRowsEchoNoRefusedCall),
        ("K2P0R6NoExampleIsAnAnswer", K2P0R6NoExampleIsAnAnswer),
        ("K2P0R6LocateAndInspectOfferNoObject", K2P0R6LocateAndInspectOfferNoObject),
        ("K2P0R7F1AnswersForTheControlOrSaysThereIsNone", K2P0R7F1AnswersForTheControlOrSaysThereIsNone),
        ("K2P0TheMatrixNamesTestsThatExist", K2P0TheMatrixNamesTestsThatExist),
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

    // R2: while the rail's solving numerals are undefined (pieces off the lattice), the frame's reason, which is a count,
    // shows neither in the opened cell nor in the hover text, one that is up already included. Source text: the rail is
    // a control, and U drives it (AnUndefinedRailGivesNoFrameCount).
    private static void K2P0R2AnUndefinedRailGivesNoFrameCount()
    {
        string rail = Read("app/Chrome/Ui/OrbitRail.cs");
        Check(rail.Contains("private string? FrameLine(int orbit) => Undefined || ", StringComparison.Ordinal), "the frame's reason does not ask whether the rail is undefined");
        Equal(Regex.Matches(rail, @"\.FrameUnknown\b(?! says)").Count, 1, "the places that read the frame's reason past FrameLine");
        Check(rail.Split("public void SetUndefined(bool on)")[1].Split("\n    }\n")[0].Contains("cells.Retip();", StringComparison.Ordinal), "a hover text that is up keeps its count");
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

    // R3: only a position names a Target or a buffer: p and digits, or the bare number. An orbit, a piece and a repeated
    // prefix are refused with the schematic hint and change nothing, by the handler and as the palette hands them over.
    private static void K2P0R3OnlyAPositionNamesATargetOrABuffer()
    {
        PaletteModel model = D03RunFixPalette(true);
        foreach (string other in new[] { "O12", "pc0012", "pp0012", "ppc0012", "cp12", "Op12", "p", "pc", "p-1", "p 12", "p12x" })
        {
            var demo = new SolvingDemo(Atlas); IReadOnlyList<StripCell> before = demo.State.Cells(); int raised = 0; demo.Changed += () => raised++;
            Equal(demo.SetTarget(other), "it needs a position p####", "Set Target with " + other);
            foreach (string role in new[] { "A", "B" })
            {
                Equal(demo.AssignBuffer(role + ":" + other), "it needs a position p####", "Assign Buffer " + role + " with " + other);
                Equal(demo.AssignBufferPassing(role + ":" + other), "it needs a position p####", "the row's handler, Buffer " + role + " with " + other);
            }
            Check(demo.State.Cells().SequenceEqual(before) && raised == 0, other + " changed the strip");
        }
        foreach ((string line, string? argument) in new[] { ("> target.current.set O12", "O12"), ("> buffer.assign B pc0012", "B:pc0012") })
            Check(model.Find(line) is { Count: 1 } one && one[0].Argument == argument, "the fixture: the palette does not hand over what was typed: " + line);
        foreach ((string named, int at) in new[] { ("p0012", 12), ("p12", 12), ("12", 12), ("0", 0) })
        {
            var demo = new SolvingDemo(Atlas);
            Equal(demo.SetTarget(named), null, "Set Target with " + named); Equal(demo.State.Target, (int?)at, "the Target named " + named);
            Equal(demo.AssignBufferPassing("B:" + named), null, "Buffer B with " + named); Equal(demo.State.BufferB, (int?)at, "the Buffer B named " + named);
        }
    }

    // R3: a buffer takes one position, or next, and no more. A part too many is refused before anything moves, so it never
    // reaches a step that does not pass the Target and the other buffer; every step is the passing one.
    private static void K2P0R3ABufferTakesOnePositionAndNoMore()
    {
        const string full = "every unfinished position in this orbit is the Target or Buffer A";
        var demo = new SolvingDemo(Atlas); Check(demo.Show("endgame"), "no state endgame");
        Equal(demo.AssignBufferPassing("B:next"), full, "the fixture: the endgame leaves Buffer B a step");
        IReadOnlyList<StripCell> before = demo.State.Cells(); int raised = 0; demo.Changed += () => raised++;
        PaletteModel model = D03RunFixPalette(true);
        string typed = CallLine.Read("buffer.assign(\"B\", \"next\", \"extra\");", LabRegistry())!.Argument!;
        foreach (string argument in new[] { "B:next:extra", "B:next:", "B:p0001:p0002", "B:p0001:", typed, model.Find("> buffer.assign B:next:extra")[0].Argument! })
        {
            Equal(demo.AssignBufferPassing(argument), "it needs a position p####", "Assign Buffer with " + argument);
            Equal(demo.AssignBuffer(argument), "it needs a position p####", "the plain handler with " + argument);
        }
        Equal(demo.AssignBuffer("B:next"), full, "the plain handler's step does not pass the Target and Buffer A");
        Check(demo.State.Cells().SequenceEqual(before) && raised == 0 && demo.State.Problems().Count == 0, "a refused argument moved a buffer");
    }

    // What a run of presses does: the keys that reach the keymap, at a steady pace and with no text field focused.
    private static string K2P0Reached(TypedRun run, string text, double start, double pace, Func<char, bool>? own = null) =>
        string.Concat(text.Where((letter, i) => !run.Press(start + i * pace, letter.ToString(), true, false, own?.Invoke(letter) == true, false)));

    // R4: a text that a machine or a paste types with no field focused reaches its first key only, and a word whose field
    // lost the focus none.
    private static void K2P0R4TypedTextRunsNoSeriesOfKeys()
    {
        CommandRegistry registry = LabRegistry(); Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        const string word = "beach";
        Check(word.Count(c => keys.Resolve(char.ToUpperInvariant(c).ToString(), new[] { Keymap.Global }) != null) >= 3, "the fixture: the word holds too few global keys");
        foreach (double pace in new[] { 0, .01, .05 }) Equal(K2P0Reached(new TypedRun(), word, 10, pace), "b", $"the keys that a word typed by a machine reaches, one each {pace} s");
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

    // R4: a person's keys keep their rows, quick shortcuts included: one key again and again, different keys at any pace
    // that hands keep, a chain of the session's own twist keys however fast, and a surface that takes keys of its own.
    private static void K2P0R4SeparateKeysStillRun()
    {
        Equal(K2P0Reached(new TypedRun(), "eeeee", 1, .06), "eeeee", "one key pressed again and again");
        Equal(K2P0Reached(new TypedRun(), "ea", 1, .12), "ea", "E, then A 120 ms later");
        foreach (double pace in new[] { .07, .12, .2, .4 }) Equal(K2P0Reached(new TypedRun(), "hxcse", 1, pace), "hxcse", $"different keys, one each {pace} s");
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

    // R4: of two different keys closer than the gap the second is typing, unless both are twist keys: a shortcut and a twist
    // in either order are no chain of twists. J, K and L are the twist keys here, as in the shell.
    private static bool K2P0Twist(char key) => key is 'j' or 'k' or 'l';
    private static void K2P0R4AMixedBurstIsTyping()
    {
        Equal(K2P0Reached(new TypedRun(), "bj", 1, .04, K2P0Twist), "b", "B, then the twist key J 40 ms later");
        Equal(K2P0Reached(new TypedRun(), "jb", 1, .04, K2P0Twist), "j", "the twist key J, then B 40 ms later");
        foreach (double pace in new[] { 0, .01, .04, .06, .2 }) Equal(K2P0Reached(new TypedRun(), "jk", 1, pace, K2P0Twist), "jk", $"two twist keys {pace} s apart");
        Equal(K2P0Reached(new TypedRun(), "bjb", 1, .15, K2P0Twist), "bjb", "a shortcut and a twist at the pace of a hand");
    }

    // R4: a run that began with no field lasts as long as its pace, so a false start costs one key and no chain after it.
    private static void K2P0R4ABurstEndsWithItsPace()
    {
        static string Reached(params (double At, char Key)[] keys)
        {
            var run = new TypedRun();
            return string.Concat(keys.Where(k => !run.Press(k.At, k.Key.ToString(), true, false, K2P0Twist(k.Key), false)).Select(k => k.Key));
        }
        Equal(Reached((1, 'e'), (1.04, 'j'), (1.19, 'k'), (1.34, 'l'), (1.49, 'j')), "eklj", "E and J in a burst, then K, L, J 150 ms apart");
        Equal(Reached((1, 'e'), (1.04, 'a'), (1.19, 'k'), (1.34, 'l'), (1.49, 'j')), "eklj", "E and A in a burst, then K, L, J 150 ms apart");
        Equal(Reached((1, 'e'), (1.04, 'a'), (1.08, 'k'), (1.12, 'k'), (1.25, 'h')), "eh", "a burst with a twist key in it, then a shortcut");
    }

    // R4: the shell times a key when it handles it, so after a frame longer than the gap it cannot tell how far apart two
    // keys were: no run begins with such a key, neither with one handled beside it nor with the next frame's. A word begun
    // in a text field stays text, since the time that surely passed is what counts there.
    private static void K2P0R4AStallBeginsNoRun()
    {
        var run = new TypedRun(); const double frame = .016, stall = .3;
        Check(!run.Press(1, "e", true, false, false, false, stall) && !run.Press(1, "a", true, false, false, false, stall), "two keys handled together after a stall");
        run = new TypedRun();
        Check(!run.Press(1, "e", true, false, false, false, stall) && !run.Press(1 + frame, "a", true, false, false, false, frame), "a key handled after a stall, and one of the next frame");
        Check(run.Press(1.03, "c", true, false, false, false, frame), "the fixture: with both keys timed no run begins");
        Check(new TypedRun() is { } timed && !timed.Press(1, "e", true, false, false, false, frame) && timed.Press(1.01, "a", true, false, false, false, frame), "the fixture: a burst at a steady frame is no typing");
        run = new TypedRun();
        Check(!run.Press(5, "x", true, true, false, false, frame) && run.Press(5.9, "a", true, false, false, false, .85), "a word begun in a field runs a key after a stall");
        Check(run.Press(5.9, "j", true, false, true, false, .85) && run.Press(6.1, "h", true, false, false, false, frame), "the rest of the word runs a key");
        Check(!run.Press(6.1 + TypedRun.Pause + .05, "h", true, false, false, false, frame), "a pause does not end the word");
        // The shell passes what it measured and decides nothing itself.
        string shell = Repo("renderer/shell/project/ShellChrome.cs");
        Check(shell.Split("private void ReadTyping(InputEvent input)")[1].Split("\n    }\n")[0].Contains("field, own, other, now - _steppedAt)", StringComparison.Ordinal), "the shell does not say how long the frame was");
        Check(Repo("renderer/shell/project/Shell.cs").Split("public override void _Process(double delta)")[1].Split("return;")[0].Contains("_chrome?.FrameBegan();", StringComparison.Ordinal), "the shell does not time its frames");
    }

    // The bindings of printing keys without Ctrl or Alt (a key name holds no Meta) whose row commits, deletes, resets, undoes
    // or redoes, by the row's kind and by the words of its id. The session's twist row is the exception by decision.
    private static string[] K2P0Undoing(CommandRegistry registry, Keymap keys)
    {
        var silent = new Regex(@"^(F\d+|Escape|Enter|KpEnter|Tab|Backspace|Delete|Insert|Home|End|PageUp|PageDown|Left|Right|Up|Down)$");
        var undoing = new Regex(@"(^|[._])(commit|execute|delete|remove|clear|discard|drop|reset|undo|redo|rollback|revert|restore)($|[._])");
        return keys.Bindings.Where(b => !b.Key.Contains("Ctrl+", StringComparison.Ordinal) && !b.Key.Contains("Alt+", StringComparison.Ordinal) && !silent.IsMatch(Keymap.KeyOf(b.Key)))
            .Where(b => !KeyMapModel.IsTwist(b.Command) && (registry.Commands[b.Command].Kind == "commit" || undoing.IsMatch(b.Command)))
            .Select(b => $"{b.Key} in {b.Context}: {b.Command}").ToArray();
    }

    // R4: what stands in for a guess at typing by time. The first key of a stray word always runs its row, and so do the
    // others at a hand's pace, so on the shipped default key map no single printing key may commit, delete, reset, undo or
    // redo. The keys named here break that today and stay as they are bound: Reset view (the camera, not the puzzle) and,
    // in the overlay that the shell puts over the default map with Jumble on, Remove from the block. A new one fails here.
    private static void K2P0R4NoSingleKeyCommitsOrUndoes()
    {
        CommandRegistry registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" }) registry.AddRows(Read(rows));
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry), overlaid = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, keys);
        string[] camera = { "R in global-view: view.reset", "R in local-view: view.reset" };
        Sequence(K2P0Undoing(registry, keys), camera, "the default key map: " + string.Join("; ", K2P0Undoing(registry, keys)));
        Sequence(K2P0Undoing(registry, overlaid), camera.Concat(new[] { "Shift+C in global-view: block.remove", "Shift+C in local-view: block.remove" }),
            "the default key map under its overlay: " + string.Join("; ", K2P0Undoing(registry, overlaid)));
        // The check sees what it looks for: undo and redo on single keys, which a shipped preset has.
        Sequence(K2P0Undoing(registry, Keymap.Parse(Read("data/design/keymaps/left-hand.json"), registry, keys)), camera.Concat(new[] { "Z in global: session.undo", "X in global: session.redo" }),
            "the left-hand preset: " + string.Join("; ", K2P0Undoing(registry, Keymap.Parse(Read("data/design/keymaps/left-hand.json"), registry, keys))));
        // The one twist row on a printing key, exempt above: in Direct it commits its twist, as the session's own keys do.
        Sequence(keys.Bindings.Where(b => KeyMapModel.IsTwist(b.Command)).Select(b => b.Key), new[] { "J" }, "the default map's twist keys");
    }

    // R4: a held orbit key gives its digits up to a text field, as an armed jump does, and its release is read whatever
    // modifiers are down. Source text for the rail's part: U drives it (AHeldOrbitKeyLeavesATextFieldItsDigits).
    private static void K2P0R4AHeldOrbitKeyLeavesATextFieldItsDigits()
    {
        var jump = new OrbitJump(); var armed = new ArmedJump(jump);
        armed.Hold(); Check(armed.KeyDown && !armed.Armed, "a held key does not read as held");
        armed.Release(); Check(!armed.KeyDown && !jump.Held && armed.Digit(0) == null && armed.Digit(1) == null, "digits after the release name an orbit");
        armed.Arm(); Check(armed.Armed && !armed.KeyDown, "an armed jump reads as a held key"); armed.LetGo();
        string input = Read("app/Chrome/Ui/OrbitRail.cs").Split("public override void _Input(InputEvent @event)")[1].Split("\n    }\n")[0];
        Check(input.Contains("if (Jump.Held && key.Pressed)", StringComparison.Ordinal), "a text field takes the digits from an armed jump only");
        Check(input.Contains("|| (!key.Pressed && Armed.KeyDown)", StringComparison.Ordinal), "a release with a modifier down leaves the jump held");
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

    // R5: a whole command id with the first words of its argument names that row, whatever the solver pinned, used or named:
    // Enter keeps the role and asks for its position, and no step of the other buffer comes first.
    private static void K2P0R5ATypedIdWinsOverPinnedAndUsedRows()
    {
        foreach (string step in new[] { "A:next", "B:next" })
            foreach (string way in new[] { "pinned", "used", "named" })
            {
                PaletteModel model = D03RunFixPalette(true); PaletteRow row = model.All("").Single(r => r.Command == "buffer.assign" && r.Argument == step);
                if (way == "pinned") model.Pin(row, true); else if (way == "used") model.Used(row); else model.Alias(row, "A B role");
                foreach (string role in new[] { "A", "B" })
                    foreach (string typed in new[] { "buffer.assign " + role, "buffer.assign " + role.ToLowerInvariant(), "> buffer.assign " + role })
                    {
                        PaletteRow first = model.Find(typed)[0];
                        Check(first.Command == "buffer.assign" && model.Lacks(first), $"with {step} {way}, Enter on \"{typed}\" runs {first.Id}");
                        Equal(model.Given(typed, first), role, $"with {step} {way}, what \"{typed}\" gives");
                    }
                // The id alone, and an id with a word that is no part of its argument, stay a search.
                Check(model.AsTyped("buffer.assign") == null && model.AsTyped("buffer.assign position") == null, "a search reads as a call");
            }
    }

    // R5: a search whose last word is a buffer's role and whose other words find the row lists that unfinished row first,
    // before every step that the solver pinned, used or named, so that Enter asks for the position and moves no buffer. A
    // text that is a row's whole alias names that row as it did.
    private static void K2P0R5ATypedRoleComesBeforeARankedStep()
    {
        foreach (string step in new[] { "A:next", "B:next" })
            foreach (string way in new[] { "pinned", "used", "named and pinned", "named and used" })
                foreach (string role in new[] { "A", "B" })
                {
                    PaletteModel model = D03RunFixPalette(true); PaletteRow row = model.All("").Single(r => r.Command == "buffer.assign" && r.Argument == step);
                    if (way.StartsWith("named", StringComparison.Ordinal)) model.Alias(row, "A B role");
                    if (way.EndsWith("pinned", StringComparison.Ordinal)) model.Pin(row, true); else model.Used(row);
                    string typed = "buffer " + role.ToLowerInvariant(); IReadOnlyList<PaletteRow> found = model.Find(typed);
                    // Without the alias only the step of the same role answers the search.
                    bool answers = step[0] == role[0] || way.StartsWith("named", StringComparison.Ordinal);
                    Check(model.Rows(typed).Count > 1 && (model.Rows(typed)[0].Id == row.Id) == answers, "the fixture: the ranking does not put the step first");
                    Check(found[0].Command == "buffer.assign" && model.Lacks(found[0]), $"with {step} {way}, Enter on \"{typed}\" runs {found[0].Id}");
                    Equal(model.Given(typed, found[0]), role, $"with {step} {way}, what \"{typed}\" gives");
                    Sequence(found.Skip(1), model.Rows(typed).Where(r => r != found[0]), "the other rows changed their order");
                    model.Alias(row, typed.ToUpperInvariant());
                    Equal(model.Find(typed)[0].Id, row.Id, $"with {step} {way}, a whole alias does not name its row");
                    // The alias on another row than the one that the ranking puts first: the row that asks, and another step.
                    foreach (PaletteRow other in new[] { found[0], model.All("").First(r => r.Command == "buffer.assign" && r.Argument != null && r.Argument != step) })
                    {
                        PaletteModel rival = D03RunFixPalette(true); PaletteRow top = rival.All("").Single(r => r.Id == row.Id), named = rival.All("").Single(r => r.Id == other.Id);
                        rival.Alias(top, typed + " step"); rival.Pin(top, true); rival.Alias(named, typed);
                        Equal(rival.Rows(typed)[0].Id, top.Id, "the fixture: the pinned step does not lead the ranking"); Equal(rival.Find(typed)[0].Id, named.Id, $"with {step} pinned, the whole alias of {named.Id} does not name it");
                    }
                }
        // A search with no role in it keeps its ranking.
        PaletteModel plain = D03RunFixPalette(true); PaletteRow pinned = plain.All("").Single(r => r.Command == "buffer.assign" && r.Argument == "B:next"); plain.Pin(pinned, true);
        Equal(plain.Find("buffer")[0].Id, pinned.Id, "a search without a role lost its pinned row");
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

    // R5: the command bar shows a refusal without the call. A script row that the package policy refuses is refused where it
    // is asked and again when its turn comes, and the one echo of a run follows that second question. The hosts are read as
    // source text; U runs them on the lab's frame (ARefusedCallLeavesNoEcho, AQueuedRunRefusedAtItsTurnLeavesNoEcho).
    private static void K2P0R5TheBarAndTheScriptRowsEchoNoRefusedCall()
    {
        string label = LabRegistry().Commands["buffer.assign"].Label, call = CallLine.Echo("buffer.assign", "B"), why = label + ": it needs a position p####";
        Equal(KeyNotice.Bar(call, label, why, true), why, "the bar after a refused call");
        Equal(KeyNotice.Bar(call, label, "Buffer B p0001", false), call + " \u00b7 Buffer B p0001", "the bar after a call that ran");
        Equal(KeyNotice.Bar("nonsense words", null, "unknown word `nonsense`", true), "nonsense words \u00b7 unknown word `nonsense`", "a line that is no call");
        string shell = Repo("renderer/shell/project/ShellChrome.cs").Split("commandBar.Ran += typedLine =>")[1].Split("};")[0];
        Check(shell.Contains("KeyNotice.Bar(", StringComparison.Ordinal) && shell.Contains("CallResult.Refused(barSaid, (frame.Said, frame.Message, frame.MessageWarns))", StringComparison.Ordinal), "the shell's command bar echoes a refused call");
        string scripts = Read("app/Live/LabScripts.cs");
        string Method(string head) => scripts.Split(head)[1].Split("\n    }\n")[0];
        string echo = Method("public void Echo(string command, string? argument)"), start = Method("public void Start(string command, string? argument = null)"), run = Method("public void RunEntry(string command, string? echo = null)");
        Check(echo.IndexOf("if (command.StartsWith(\"script.\", StringComparison.Ordinal) && !BuiltIn(command)) return;", StringComparison.Ordinal) is >= 0 and var own && own < echo.IndexOf("feedback.Log(", StringComparison.Ordinal), "a program's run is echoed before its turn");
        Check(start.IndexOf("if (Refused(command, entry)) return;", StringComparison.Ordinal) is >= 0 and var asked && asked < start.IndexOf("Queue.Enqueue(", StringComparison.Ordinal) && !start.Contains("feedback.Log(", StringComparison.Ordinal), "a package's refused preview joins the queue, or a run is echoed as it joins");
        int again = run.IndexOf("if (Refused(command, entry)) return;", StringComparison.Ordinal), told = run.IndexOf("if (echo != null) feedback.Log(echo);", StringComparison.Ordinal);
        Check(again >= 0 && again < told && told < run.IndexOf("switch (command)", StringComparison.Ordinal), "a run is not echoed after the policy's answer and before its own lines");
        Check(scripts.Contains("RunEntry(item.Command, item.Echo);", StringComparison.Ordinal), "a queued run does not carry its echo to its turn");
        var queue = new RunQueue(); var entry = new ScriptProgram("p", "p.6cs", "export fn x() -> Nat effects [snapshot] {\n    return 1;\n}\n").Entries[0]; var ended = new List<string?>(); queue.Finished += item => ended.Add(item.Echo);
        queue.Enqueue(entry, 0, 1, "p.x();"); queue.Enqueue(entry, 0, 1); for (int i = 0; i < 4; i++) queue.Advance(RunQueue.Cost);
        Sequence(ended, new[] { "p.x();", null }, "the queue loses a run's echo");
        string lab = Read("app/Live/LabFrame.cs").Split("void Execute(string command, string? argument)")[1].Split("palette.Run += ")[0];
        Check(lab.IndexOf("CallResult.Refused(", StringComparison.Ordinal) > lab.IndexOf("LabSolve.Handles(solving)", StringComparison.Ordinal), "Look Lab's own frame echoes a call before its handler has answered");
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

    // R6: what Locate and Inspect answer to a wrong or missing argument offers no piece and no position. The solver's own
    // word may stand in the answer, since it names what the solver typed.
    private static void K2P0R6LocateAndInspectOfferNoObject()
    {
        var concrete = new Regex(@"\bpc?\d+\b"); SolvingState state = new SolvingDemo(Atlas).State; PaletteModel model = D03RunFixPalette(true); CommandRegistry registry = LabRegistry();
        Equal(ObjectRows.Form, "it takes a piece pc#### or a position p#### of the working orbit", "the form");
        foreach (string? typed in new[] { null, "", "  ", "nonsense", "pc", "p", "O12", "pc99999", "p99999", "pc####", "p1 p2 p3" })
        {
            string why = ObjectRows.Reason(state, typed) ?? throw new Exception("the fixture: \"" + typed + "\" names an object");
            string own = string.IsNullOrWhiteSpace(typed) ? why : why.Replace(typed.Trim(), "", StringComparison.Ordinal);
            Check(!concrete.IsMatch(own), $"the answer to \"{typed}\" offers an object: {why}");
        }
        foreach (string text in new[] { ObjectRows.Nothing, model.Needs(ObjectRows.LocateRow, null), registry.Commands[ObjectRows.LocateRow].Help, registry.Commands[ObjectRows.InspectRow].Help })
            Check(!concrete.IsMatch(text), "a hint of Locate or Inspect offers an object: " + text);
        // The rows reach these words and no others: the gate and the handler both ask ObjectRows.
        string solve = Read("app/Live/LabSolve.cs");
        Check(solve.Contains("ObjectRows.LocateRow => ObjectRows.Reason(Demo.State, argument),", StringComparison.Ordinal) && solve.Contains("why = ObjectRows.Reason(Demo.State, argument);", StringComparison.Ordinal), "Locate's gate or handler has words of its own");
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

    // The matrix of R1 to R10: each test it names exists, each row that names one says how it checks (model, source text,
    // mounted control), and each test of this file is named.
    private static void K2P0TheMatrixNamesTestsThatExist()
    {
        string matrix = Repo("docs/progress/1.0/k2-r1-r10-matrix.md"), mounted = Read("app/Live/D03UiA.cs"); string[] core = K2P0Tests().Select(t => t.Name).ToArray();
        string[][] rows = matrix.Split('\n').Where(line => line.StartsWith("| R", StringComparison.Ordinal)).Select(line => line.Trim('|', ' ').Split('|').Select(cell => cell.Trim()).ToArray()).ToArray();
        Check(rows.Length >= 30 && rows.All(row => row.Length == 4), "the matrix has rows without the four columns");
        foreach (string[] row in rows)
        {
            string[] names = Regex.Matches(row[1], "`([A-Za-z0-9]+)`").Select(m => m.Groups[1].Value).ToArray();
            foreach (string name in names)
                Check(core.Contains(name) || Regex.IsMatch(mounted, @"\bprivate static void " + name + @"\("), "the matrix names a test that does not exist: " + name);
            Check(names.Length == 0 ? row[1].StartsWith("To write", StringComparison.Ordinal) && row[2] == "-" : Regex.IsMatch(row[2], "^(Model|Source text|Mounted control)(, (model|source text|mounted control))*$"),
                $"the row does not say how it is checked: {row[0]}: {row[2]}");
        }
        foreach (string name in core.Where(name => name != nameof(K2P0TheMatrixNamesTestsThatExist)))
            Check(matrix.Contains("`" + name + "`", StringComparison.Ordinal), "the matrix does not name " + name);
        // What the matrix says of E, A and B is what the key map binds them to.
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), LabRegistry());
        string[] handed = new[] { "E", "A", "B" }.Select(key => keys.Resolve(key, new[] { Keymap.Global })?.Argument ?? "nothing").ToArray();
        Check(matrix.Split('\n').Single(line => line.StartsWith("- R3: ", StringComparison.Ordinal)).Contains($"E, A and B and the strip's clicks hand over `{handed[0]}`, `{handed[1]}` and `{handed[2]}`", StringComparison.Ordinal), "the matrix does not say what E, A and B hand over: " + string.Join(", ", handed));
    }
}
