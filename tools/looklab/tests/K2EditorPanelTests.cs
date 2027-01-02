using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;
using Magic600.Shell.Editor;

// K2 round 2, package A3: the editor's buttons, its line and its list of modules (A-03 to A-08), and what the line says of a script that is not
// shown. The rules are KeptRows, ModuleRows, TextWords, SaidLine, ScriptLines and ActivatePress; the window's own part needs Godot and is read
// from its source. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2EditorPanelTests() => new Action[]
    {
        K2EditorPanelARowKeepsItsPlace, K2EditorPanelACopyMovesNoModule, K2EditorPanelAPressHasItsColumn, K2EditorPanelAPlaceInWords, K2EditorPanelTheMarkIsUnderTheWord,
        K2EditorPanelTheWholeOfALine, K2EditorPanelActivateChecksFirst, K2EditorPanelNoTextIsActiveUnchecked, K2EditorPanelAPressStaysWhereItWasMade,
        K2EditorPanelOnePressActivatesOnce, K2EditorPanelARefusedCheckEndsThePress, K2EditorPanelNoAnswerIsLost, K2EditorPanelALineStaysWithItsScript,
        K2EditorPanelAnEndIsSaidOnItsScript, K2EditorPanelTheWindowsOwnPart,
    }.Select(run => (run.Method.Name, run));

    private static string K2EditorPanelRows(KeptRows rows) => string.Join(" ", rows.Rows.Select(row => row.There ? row.Key : "(" + row.Key + ")"));

    // A-03 and A-04: a row that stays keeps its place, whatever order the answer has; a new one comes last; the place of one that went stays empty.
    private static void K2EditorPanelARowKeepsItsPlace()
    {
        var rows = new KeptRows(); rows.Follow(new[] { "b", "c", "d" }); Equal(K2EditorPanelRows(rows), "b c d");
        rows.Follow(new[] { "a", "b", "c", "d" }); Equal(K2EditorPanelRows(rows), "b c d a", "a new row pushes the others"); rows.Follow(new[] { "d", "a", "c" }); Equal((K2EditorPanelRows(rows), rows.Gaps), ("(b) c d a", true), "a row that went closes up under the pointer");
        rows.Follow(new[] { "a", "b", "c", "d" }); Equal((K2EditorPanelRows(rows), rows.Gaps), ("b c d a", false), "a row that comes back has another place");
        rows.Follow(new[] { "c", "c", "a" }); Sequence(rows.Sweep(), new[] { "b", "d" }, "the places that close"); Equal(K2EditorPanelRows(rows), "c a"); Equal(rows.Sweep().Count, 0, "a place closes twice"); rows.Clear(); Equal(rows.Rows.Count, 0);
    }

    // A-04: the list as the host gives it has a new copy under its module, which moved every module after it. No row moves by a copy.
    private static void K2EditorPanelACopyMovesNoModule()
    {
        IReadOnlyList<ModuleLine> samples = OwnModules.Samples(K2ModulesExamples, false); var kept = new KeptRows();
        IReadOnlyList<ModuleRow> Read(string more) { IReadOnlyList<ModuleRow> rows = ModuleRows.Of(samples, K2ModulesRead(K2ModulesList(more)).Lines); kept.Follow(rows.Select(row => row.Key)); return rows; }
        IReadOnlyList<ModuleRow> first = Read(""); string[] before = kept.Rows.Select(row => row.Key).ToArray(); string a = K2ModulesDigest('a')[..12];
        Sequence(before.Take(5), new[] { "example Reads, standard puzzle", "example Draw points, standard puzzle", "module pick", "module words", $"file words_2 ({a})" }, "the modules do not stand together");
        // The copy's name sorts before every other copy.
        IReadOnlyList<ModuleRow> then = Read("," + K2ModulesCopy('7', "whole", "words_1")); Sequence(kept.Rows.Select(row => row.Key).Take(before.Length), before, "a copy moved a row");
        Equal(kept.Rows[^1].Key, $"file words_1 ({K2ModulesDigest('7')[..12]})", "the new copy is not the last"); Equal(then.Count, first.Count + 1);
        // It is no longer under its module, so it names it; a file that does not read has none.
        Equal(first.Single(row => row.Key.StartsWith("file words_2", StringComparison.Ordinal)).Stands, "for words · in use"); Equal(then[^1].Of ?? "none", "none", "a damaged file has a module"); Equal(first.Single(row => row.Key == "module pick").Stands, "built-in; pick_2 cannot be used");
        // Safe mode: the modules are the same rows, with nothing to press. Two rows of one name are two.
        Sequence(ModuleRows.Of(Array.Empty<ModuleLine>(), K2ModulesRead(K2ModulesList(safe: true)).Lines).Select(row => row.Key), new[] { "module pick", "module words" }, "safe mode");
        Equal(ModuleRows.Of(samples.Concat(samples).ToArray(), Array.Empty<ModuleLine>()).Select(row => row.Key).Distinct().Count(), 4, "rows of one name");
        // A row is drawn anew only when it says or does something else.
        ModuleRow words = first.Single(row => row.Key == "module words"); Check(words.Same(then.Single(row => row.Key == "module words")), "a row that is the same is exchanged"); Check(!words.Same(words with { Line = words.Line with { Stands = "built-in" } }), "a row with another state stays");
    }

    // A-04: the word that was pressed never has another one in its place: a row's buttons have columns, not an order.
    private static void K2EditorPanelAPressHasItsColumn()
    {
        foreach (ModuleRow row in ModuleRows.Of(OwnModules.Samples(K2ModulesExamples, false), K2ModulesRead(K2ModulesList()).Lines))
        {
            Check(row.Line.Presses.All(press => ModuleRow.Words[ModuleRow.Column(press)].Contains(press.Word)), "a press has no column of its own: " + row.Key);
            Equal(row.Line.Presses.Select(ModuleRow.Column).Distinct().Count(), row.Line.Presses.Count, "two presses in one place: " + row.Key);
        }
        Equal(ModuleRow.Words.Length, ModuleRow.Columns); Check(ModuleRow.Words[0].Concat(ModuleRow.Words[1]).All(word => word is "Open" or "Copy"), "what changes something stands where Open or Copy may stand");
    }

    // A-05: the place in words, in the editor and in Problems. A row of the sample stays as it was.
    private static void K2EditorPanelAPlaceInWords()
    {
        Equal((TextWords.Place(1, 2), TextWords.Place(3, 0), TextWords.Place(0, 0)), ("line 1, column 2", "line 3", "")); Equal((EditorWords.Mistake(1, 2, "no value"), EditorWords.Mistake(0, 0, "no value")), ("line 1, column 2: no value", "no value"));
        var window = new K2Problems(); Document doc = window.Host.Set.Active!; var row = new Problem(1, Severity.Error, "no value", "Untitled script", 1, null, 1);
        Equal(TextWords.Place(row), "Untitled script:1", "a row of the sample"); row = row with { At = new TextPlace(doc, doc.Digest, 2, false, null) };
        Equal(TextWords.Place(row), "Untitled script, line 1, column 2"); Equal(TextWords.Place(row with { Line = 0 }), "Untitled script", "a mistake of the whole text");
    }

    // A-08: the mark is under the word that begins at the place, and a place without one has a mark too.
    private static void K2EditorPanelTheMarkIsUnderTheWord()
    {
        const string line = "let seed_2 = (7";
        Equal(EditorWords.Marked(line, 5), (4, 10), "a name"); Equal(EditorWords.Marked(line, 12), (11, 12), "a sign"); Equal(EditorWords.Marked(line, 16), (14, 15), "the end of the line");
        Equal(EditorWords.Marked(line, 99), (14, 15), "a place after the line"); Equal(EditorWords.Marked(line, 0), (0, 3), "a line without a column"); Equal(EditorWords.Marked("", 1), (0, 0), "an empty line");
        // Godot counts scalars, and so does the library.
        Equal(EditorWords.Marked("\U0001d538 abc", 3), (2, 5), "a sign of two parts");
    }

    // A-06: the box has the whole of what the line begins with: the value as a script writes it, what became of it, or the sentence.
    private static void K2EditorPanelTheWholeOfALine()
    {
        string list = "[" + string.Join(",", Enumerable.Range(1, 400)) + "]"; var left = new RunLeft(list, "list<Nat>"); var line = new SaidLine("the macro returned [1,2", left);
        Equal(line.Whole, left.Text, "the whole value"); Check(line.Whole.Contains("400", StringComparison.Ordinal), "the end of the list is not there"); Equal(new SaidLine("a long sentence").Whole, "a long sentence");
        left.Drop(); Equal(line.Whole, RunLeft.Gone, "a value that is not kept"); Check(new SaidLine("", new RunLeft(new string('7', 90_000), null)).Whole.Length < SaidLine.Longest + 200, "a value without an end holds the frame");
    }

    // The panel as Activate, Candidate and OnFrame use the three classes: the field, the script, the solve and the library.
    private sealed class K2EditorPress
    {
        public readonly K2EditorReads Reads = new();
        public readonly ActivatePress Press = new();
        public readonly List<string> Active = new(), Said = new();
        public string Text = "one", Script = "script-1", Solve = "1";
        public string? Refuses;
        private TextAsk? clean;
        private TextAsk Shown => K2EditorText(Text);
        public void Activate()
        {
            ActivateStep step = Press.Step((Script, Solve), Shown, clean, Reads.Checks.Busy);
            if (step == ActivateStep.Gone) Said.Add("gone");
            if (step == ActivateStep.Changed) Said.Add("changed");
            if (step == ActivateStep.Check) { Said.Add("checks"); Reads.Checks.Ask(Shown with { Candidate = true }); }
            if (step == ActivateStep.Switch) { Active.Add(clean!.Text); Said.Add("active"); }
        }
        public void Checks() { Press.Ends(); clean = null; Reads.Checks.Ask(Shown with { Candidate = true }); }
        public void Frame()
        {
            bool free = !Reads.Checks.Busy;
            foreach (TextFound found in Reads.Checks.Take(Shown).Where(found => found.Of.Candidate))
                if (found.Failed != null || found.Of.Text == Refuses) { clean = null; Said.Add(Press.Ends() ? "not activated" : "not checked"); } else { clean = found.Of; if (!Press.Waits) Said.Add("checked"); }
            if (free && Press.Waits && !Reads.Checks.Busy) Activate();
        }
        // The read that runs ends, and the frames after it.
        public void Ends(int reads = 1) { Reads.Go(reads); Reads.Idle(); Frame(); Frame(); }
    }

    // A-07: one press checks the text and goes on. A text whose check was clean is active at once.
    private static void K2EditorPanelActivateChecksFirst()
    {
        var panel = new K2EditorPress(); panel.Activate(); panel.Reads.Began(); Equal(panel.Active.Count, 0, "it is active before its check"); panel.Frame(); Equal(panel.Active.Count, 0, "a frame activates what is still read");
        panel.Ends(); Sequence(panel.Active, new[] { "one" }); Sequence(panel.Said, new[] { "checks", "active" }, "what the press says"); Check(!panel.Press.Waits, "the press goes on");
        panel = new K2EditorPress(); panel.Checks(); panel.Reads.Began(); panel.Ends(); Sequence(panel.Said, new[] { "checked" }, "Check activates"); Equal(panel.Active.Count, 0, "Check activates");
        panel.Activate(); Sequence(panel.Active, new[] { "one" }, "a checked text is checked again"); Equal(panel.Reads.Read.Count, 1, "a checked text is read again");
        // Pressed while the solver's own Check still runs: that check is the one that it waits for.
        panel = new K2EditorPress(); panel.Checks(); panel.Reads.Began(); panel.Activate(); panel.Ends(); Sequence(panel.Active, new[] { "one" }); Equal(panel.Reads.Read.Count, 1, "the text is checked twice");
    }

    // Never: a text that has no clean check of its own becomes active, however the text changes between the press, the check and its answer.
    private static void K2EditorPanelNoTextIsActiveUnchecked()
    {
        // Changed after a clean check.
        var panel = new K2EditorPress(); panel.Checks(); panel.Reads.Began(); panel.Ends(); panel.Text = "two"; panel.Activate(); Equal(panel.Active.Count, 0, "a changed text is active unchecked"); panel.Reads.Began(); panel.Ends(); Sequence(panel.Active, new[] { "two" });
        // Changed while the press waits: the press held for the text that stood there and ends with a sentence; the newer text activates only on a new press.
        panel = new K2EditorPress(); panel.Activate(); panel.Reads.Began(); panel.Text = "two"; panel.Ends(); Equal(panel.Active.Count, 0, "the check of another text counts"); Check(!panel.Press.Waits, "the press held on for edited text"); Sequence(panel.Said, new[] { "checks", "changed" }, "edited text end");
        panel.Activate(); panel.Reads.Began(); panel.Ends(); Sequence(panel.Active, new[] { "two" }, "the text that was changed"); Sequence(panel.Reads.Read, new[] { "digest of one", "digest of two" });
        // Changed after the answer and before the next frame: also ends the press instead of activating the edit.
        panel = new K2EditorPress(); panel.Activate(); panel.Reads.Began(); panel.Reads.Go(); panel.Reads.Idle(); panel.Text = "two"; panel.Frame(); Equal(panel.Active.Count, 0); Check(!panel.Press.Waits, "the press held on after edit"); Sequence(panel.Said, new[] { "checks", "changed" }, "edited after check");
        panel.Activate(); panel.Reads.Began(); panel.Ends(); Sequence(panel.Active, new[] { "two" });
        // The same bytes of another author, of other modules or for another puzzle are another text.
        TextAsk own = K2EditorText("one"); foreach (TextAsk other in new[] { K2EditorText("one", "imported"), own with { Modules = "pick_2" }, own with { Lineage = "[1]" } }) Equal(new ActivatePress().Step("here", other, own, false), ActivateStep.Check, "a check of another class counts");
    }

    // Never: a press goes on in another script or another solve than it was made on. It ends, and says so.
    private static void K2EditorPanelAPressStaysWhereItWasMade()
    {
        foreach (bool script in new[] { true, false })
        {
            // The other script has the same text, so only the place differs.
            var panel = new K2EditorPress(); panel.Activate(); panel.Reads.Began(); if (script) panel.Script = "script-2"; else panel.Solve = "2"; panel.Ends();
            Equal(panel.Active.Count, 0, "a press goes on elsewhere"); Sequence(panel.Said, new[] { "checks", "gone" }, "its end is not said"); Check(!panel.Press.Waits, "the press waits on");
            // The next press is a press there.
            panel.Activate(); Sequence(panel.Active, new[] { "one" }, "the next press");
        }
    }

    // Never: one press, or two on the same text, activates twice; and a Check that is pressed meanwhile activates nothing.
    private static void K2EditorPanelOnePressActivatesOnce()
    {
        var panel = new K2EditorPress(); panel.Activate(); panel.Reads.Began(); panel.Activate(); panel.Frame(); panel.Activate(); panel.Ends(); panel.Frame(); panel.Frame(); Sequence(panel.Active, new[] { "one" }, "two presses while it waits"); Equal(panel.Reads.Read.Count, 1, "each press has its own check");
        panel = new K2EditorPress(); panel.Activate(); panel.Reads.Began(); panel.Checks(); panel.Ends(); Equal(panel.Active.Count, 0, "the newest press was Check"); Equal(panel.Said[^1], "checked");
    }

    // Never: a press ends without a sentence. A refusal and a check that fails end it, and nothing comes after.
    private static void K2EditorPanelARefusedCheckEndsThePress()
    {
        foreach (bool fails in new[] { false, true })
        {
            var panel = new K2EditorPress { Refuses = fails ? null : "one" }; if (fails) panel.Reads.Fails = _ => "the library answered 3"; panel.Activate(); panel.Reads.Began(); panel.Ends(); panel.Frame();
            Equal(panel.Active.Count, 0, "a refused text is active"); Sequence(panel.Said, new[] { "checks", "not activated" }, "its end"); Check(!panel.Press.Waits, "it asks again and again");
        }
    }

    // One question for a text that is being read is one read. A text whose answer the window dropped is read again, however close the two are.
    private static void K2EditorPanelNoAnswerIsLost()
    {
        var reads = new K2EditorReads(); TextAsk one = K2EditorText("one", candidate: true); reads.Checks.Ask(one); reads.Began(); reads.Checks.Ask(one); reads.Checks.Ask(K2EditorText("one")); reads.Go(9); reads.Idle(); Equal((reads.Read.Count, reads.Checks.Take(one).Count), (1, 1), "a text is read twice");
        reads = new K2EditorReads(); reads.Checks.Ask(K2EditorText("one")); reads.Began(); reads.Checks.Ask(one); reads.Go(9); reads.Idle(); Equal(reads.Checks.Take(one)[^1].Checked, "candidate of one", "the check that was asked while the text was read");
        var quick = new TextChecks(ask => new TextFound(ask, "")); TextAsk other = K2EditorText("other");
        for (int turn = 0; turn < 2000; turn++)
        {
            quick.Ask(one); while (quick.Busy && turn % 2 == 0) { } quick.Take(other); quick.Ask(one); int found = 0;
            for (int at = 0; found == 0 && at < 4000; at++) { found = quick.Take(one).Count; if (found == 0) System.Threading.Thread.Sleep(at < 50 ? 0 : 5); }
            Check(found > 0, "a text is never read"); while (quick.Busy) { } quick.Take(null);
        }
    }

    // Reader's point b: script A, then B, then A again: A has its own line, with its value. With another text it says nothing.
    private static void K2EditorPanelALineStaysWithItsScript()
    {
        var lines = new ScriptLines(); var left = new RunLeft("[1,2]", "list<Nat>"); var line = new SaidLine("the macro returned [1,2]", left, true); lines.Leaves("a", "aa", line); Equal(lines.Back("b", "bb"), SaidLine.None, "a script that was never left"); lines.Leaves("b", "bb", SaidLine.None);
        Equal(lines.Back("a", "aa"), line, "its own line"); Equal(lines.Back("a", "a2"), SaidLine.None, "the line of another text"); Equal((lines.Of("a"), lines.Of("c"), lines.Of(null)), ("aa", null, null)); lines.Leaves(null, "", line); Equal(lines.Back(null, ""), SaidLine.None, "a field without a script");
        // Another script may get the id of one that was closed, and another solve has none of them.
        lines.Only(new[] { "b" }); Equal(lines.Back("a", "aa"), SaidLine.None, "a closed script"); lines.Tells("b", line); Equal(lines.Back("b", "bb"), line); lines.Forget(); Equal(lines.Back("b", "bb"), SaidLine.None, "another solve");
    }

    // Points a and b: a run that began and ended is said on the script that it is of, and "is running" stands nowhere after its end.
    private static void K2EditorPanelAnEndIsSaidOnItsScript()
    {
        const string row = "tool.tree.draw"; var lines = new ScriptLines(); lines.Leaves("a", "aa", new SaidLine(EditorWords.Runs(row))); lines.Leaves("b", "bb", new SaidLine("activated: tree"));
        lines.Ended("tool.tree.count", "the run ended: failed"); Equal(lines.Back("a", "aa").Text, EditorWords.Runs(row), "the end of another run"); lines.Ended(row, "the run ended: you stopped it");
        Equal((lines.Back("a", "aa").Text, lines.Back("b", "bb").Text), ("the run ended: you stopped it", "activated: tree")); lines.Tells("a", new SaidLine("the macro returned 7")); Equal(lines.Back("a", "aa").Text, "the macro returned 7", "what the newest run left"); lines.Tells("c", new SaidLine("x")); Equal(lines.Of("c"), null, "a script that nobody left");
        // Which script a row is of, before its run begins.
        var runs = new RunScripts(); runs.Activated("tree", new[] { "draw" }, "a", "aa"); Check(runs.Here(row, "a", "a2") && runs.Here(row, "z", "aa") && !runs.Here(row, "b", "bb") && runs.Here("tool.other.go", "b", "bb"), "whose row it is"); Equal((runs.ScriptOf(row), runs.ScriptOf("tool.other.go"), runs.Script), ("a", null, null)); runs.Follow(1, row); Equal(runs.Script, "a");
        Sequence(EditorWords.Ends("""{"ends":[{"module":"tree","entry":"draw","status":"completed","code":null,"detail":null},{"module":"m","entry":"e","status":"failed","code":"RT1:x","detail":"no value"}]}"""), new[] { (row, "the run ended: completed"), ("tool.m.e", "the run ended: no value") }, "how the runs ended");
    }

    // What only Godot runs: read from the source.
    private static void K2EditorPanelTheWindowsOwnPart()
    {
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs"), sheet = Repo("tools/looklab/app/Chrome/Ui/OwnModulesSheet.cs"), frame = K2P4Body(panel, "public void OnFrame(HostLibrary.Submitted frame, long qpc)");
        // A-03: the parts of a changing height are in the upper part; the buttons, the rows and the line are in the lower one, whose share stays.
        Sequence(Regex.Matches(panel, @"\bupper\.AddChild\((\w+)").Select(match => match.Groups[1].Value), new[] { "_header", "_offers", "_controls", "_code", "_whole", "_choice", "_whose", "_library_", "_takes", "_record", "_other", "new", "_diagnostics" }, "what takes its room from the text"); Sequence(Regex.Matches(panel, @"\blower\.AddChild\((\w+)").Select(match => match.Groups[1].Value), new[] { "own", "_scroll", "_line" }, "what never moves");
        // A button that stays is the same one, and nothing closes up under the pointer or while a button is down.
        string rows = K2P4Body(panel, "private void RefreshPalette()"), sweep = K2P4Body(panel, "private void SweepRows()"); K2P4InOrder(rows, "the buttons", "if (!_buttons.TryGetValue(row, out var button))", "_rows.AddChild(button);", "_kept.Follow(now);", ".Disabled = !place.There;", "SweepRows();"); Check(!rows.Contains("QueueFree", StringComparison.Ordinal), "a button that stays is made anew");
        K2P4InOrder(sweep, "a place closes", "Input.GetMouseButtonMask() != 0", "HasPoint(_scroll.GetGlobalMousePosition())", "return;", "_kept.Sweep()"); K2P4InOrder(frame, "it closes later", "if (_kept.Gaps)", "SweepRows();", "Sync();");
        K2P4InOrder(K2P4Body(sheet, "private void Lay()"), "a line of the modules is exchanged", "Input.GetMouseButtonMask() != 0", "row.Same(shows)", "if (down || ", "HasPoint(line.Holder.GetGlobalMousePosition())", "continue;", "Write(line, row);");
        Check(sheet.Contains("rows == null || list == null) Fill(list, samples); else Follow(list, samples);", StringComparison.Ordinal), "an answer builds the open list anew");
        // A-05 and A-08: the place in words, and the mark goes with the text that it is of.
        Check(Repo("tools/looklab/app/Chrome/Ui/InspectorPanels.cs").Contains("ChromeWidgets.Text(TextWords.Place(p), \"CodeLabel\")", StringComparison.Ordinal), "Problems"); Check(!panel.Contains("{line}:{column}", StringComparison.Ordinal), "a place without words");
        K2P4InOrder(K2P4Body(panel, "private void GoTo(int index)"), "the first mistake is said", "GoTo(line, column);", "Say(EditorWords.Mistake(line, column, what));"); Check(K2P4Body(panel, "private void Unread(TextAsk? ask)").Contains("Mark(null);", StringComparison.Ordinal), "the mark of another text");
        // A-07: a press that waits is asked again once the answers are taken, and only by a library that has no text left.
        K2P4InOrder(frame, "a press that waits", "!_checks.Busy", "Take();", "if (free && _press.Waits && !_checks.Busy)", "Activate();"); K2P4InOrder(K2P4Body(panel, "private void Activate()"), "a press that cannot go on", "Held() is { } held", "_press.Ends();", "Say("); K2P4InOrder(K2P4Body(panel, "private void Check()"), "Check alone", "_press.Ends();", "Candidate = true");
        // The readers' points: the line goes with its script and comes back with it; a run of another script is on that one's line, and the frame says that it began.
        K2P4InOrder(K2P4Body(panel, "private void Show(ScriptView view)"), "another script is shown", "Leaves();", "_script = ", "Sync(Opened);", "Back();"); K2P4InOrder(K2P4Body(panel, "private void Invoke(string row)"), "a run of another script", "!_runs.Here(row, _script, _document)", "_lines.Tells(_runs.ScriptOf(row), ", "tells(EditorWords.Runs(row), false);", "return;", "Say(call.State");
        K2P4InOrder(K2P4Body(panel, "private void Pump()"), "a run that ended", "EditorWords.Ends(ends)", "_lines.Ended(row, words);", "Shown(run, result);"); K2P4InOrder(panel, "a customisation that is refused", "Say(ShellAdapters.Overlay.Session.Prepare(changes.GetRawText()));", "D03.DocumentProblems.Ran([", "return;"); Check(K2P4Body(panel, "public void Forget()").Contains("_lines.Forget();", StringComparison.Ordinal), "another solve");
    }
}
