using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell;
using Magic600.Shell.Editor;

// k2-small: six small things in the window, each tested on the real model or control.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2SmallTests() => new (string, Action)[]
    {
        (nameof(K2SmallWordGoesToLibrary), K2SmallWordGoesToLibrary),
        (nameof(K2SmallRailCellClickKeepsViewChoice), K2SmallRailCellClickKeepsViewChoice),
        (nameof(K2SmallOrbitPageKeysStepPositions), K2SmallOrbitPageKeysStepPositions),
        (nameof(K2SmallF1InGlslStage), K2SmallF1InGlslStage),
        (nameof(K2SmallPreviewConsoleLine), K2SmallPreviewConsoleLine),
        (nameof(K2SmallNewSolveLostHeadingOnce), K2SmallNewSolveLostHeadingOnce),
    };

    // 1. A selected word in the editor and a word result in the Console open the Library's naming question filled with the word;
    // nothing is saved without a name; non-word text gives one sentence.
    private static void K2SmallWordGoesToLibrary()
    {
        K2MacHost host = K2MacHolds(("cycle", 1, 2));
        SolveMacros macros = K2MacOpen(host);

        // Non-word text gives one sentence and opens no naming question.
        foreach (string bad in new[] { "", "   ", "let x = 1;", "word[]", "word[0]", "word[1201]", "word[+1, foo]" })
        {
            string? why = macros.NameWord(bad);
            Check(!string.IsNullOrWhiteSpace(why) && !why.Contains('\n'), $"non-word '{bad}' gave no single sentence: {why}");
            Equal(macros.Asked, null, $"non-word '{bad}' opened a naming question");
        }

        // Valid word opens the naming question filled with the word, with empty name; nothing saves without a name.
        Equal(macros.NameWord("word[+1, +8, -1]"), null, "valid word was refused");
        Check(macros.Asked != null, "valid word opened no naming question");
        Equal(macros.Asked!.Name, "", "naming question prefilled a name");
        Check(macros.Asked.Text.Contains("word[+1, +8, -1]", StringComparison.Ordinal), "naming question does not show the word: " + macros.Asked.Text);
        K2MacFrames(macros, host, 1);
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, macros.Asked.Argument("")), LibraryModel.NoName, "empty name saved a macro");
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, macros.Asked.Argument("   ")), LibraryModel.NoName, "blank name saved a macro");

        // Giving a name sends macro.save with the word's recipe.
        MacroPress press = macros.Press(LibraryModel.SaveRow, macros.Asked.Argument("my_comm"));
        K2MacArgs(press, LibraryModel.SaveRow, """{"word":{"recipe":[{"kind":"word","moves":[1,8,-1]}]},"name":"my_comm","confirm":true}""");
        Check(press.Confirms, "macro.save did not confirm");

        // A turn in the same solve does not drop a literal word's naming question as a History question.
        macros.Take(host.Turn());
        Check(macros.Asked != null, "a turn dropped a literal word's naming question");

        // Menu word literal is also accepted.
        Equal(macros.NameWord("menu[57:17]"), null, "valid menu word was refused");
        Check(macros.Asked != null && macros.Asked.Text.Contains("menu[57:17]", StringComparison.Ordinal), "menu word naming question wrong");

        // RunLeft identifies Word results and formats them as word[...].
        var wordLeft = new RunLeft("[1, 8, -1]", "Word");
        Equal(wordLeft.Text, "word[+1, +8, -1]");
        Check(wordLeft.IsWord, "RunLeft Word result is not marked as a word");
        var natLeft = new RunLeft("""{"int":"5"}""", "Nat");
        Check(!natLeft.IsWord, "RunLeft Nat result is marked as a word");

        // Window wiring: Editor selection menu and Console line both offer "Save to Library" through MacrosAdapter.
        string editor = Repo("renderer/shell/project/Editor/EditorPanel.cs");
        string inspector = Repo("tools/looklab/app/Chrome/Ui/InspectorPanels.cs");
        string chrome = Repo("renderer/shell/project/ShellChrome.cs");
        string macrosAdapter = Repo("renderer/shell/project/ShellAdapters.Macros.cs");
        Check(editor.Contains("Save to Library", StringComparison.Ordinal) && editor.Contains("GetMenu()", StringComparison.Ordinal), "EditorPanel lacks Save to Library in selection menu");
        Check(inspector.Contains("Save to Library", StringComparison.Ordinal) && inspector.Contains("Saves", StringComparison.Ordinal), "FeedbackPanel lacks Save to Library on Console line");
        Check(chrome.Contains("console.Saves =", StringComparison.Ordinal), "ShellChrome does not wire Console Save to Library");
        Check(macrosAdapter.Contains("NameWord(", StringComparison.Ordinal), "MacrosAdapter lacks NameWord");
    }

    // 2. A click on a cell of the orbit rail keeps the chosen view (Global or Local) and starts no view drag.
    private static void K2SmallRailCellClickKeepsViewChoice()
    {
        Check(!InputRoutes.EndsChoice(PressOn.Rail), "a press on a rail cell ends the view choice");
        Check(!InputRoutes.EndsChoice(PressOn.View) && !InputRoutes.EndsChoice(PressOn.Menu), "a view or menu press ended choice");
        Check(InputRoutes.EndsChoice(PressOn.Panel) && InputRoutes.EndsChoice(PressOn.Dialog), "a panel or dialog press kept choice");

        // A press on a rail cell starts no view drag and keeps both Global and Local chosen.
        var routes = new InputRoutes();
        Equal(routes.Press(1, PressOn.Rail, ViewChoice.Global, false), false, "rail cell press started a view drag");
        Equal(routes.Dragging, false);
        Equal(routes.Release(1), null);
        foreach (string view in new[] { ViewChoice.Global, ViewChoice.Local })
        {
            var choice = new ViewChoice();
            choice.Take(view);
            if (InputRoutes.EndsChoice(PressOn.Rail)) choice.End();
            Equal(choice.Chosen, view, $"rail cell press lost {view}");
        }

        // Window wiring: WindowInput.Press checks rail cells, leaves view choice intact, and routes PressOn.Rail.
        string input = Repo("renderer/shell/project/Shell.Input.cs");
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        string orbitRail = Read("app/Chrome/Ui/OrbitRail.cs");
        Check(input.Contains("OnRailCell(", StringComparison.Ordinal) && input.Contains("PressOn.Rail", StringComparison.Ordinal) && input.Contains("else if (railCell) drawn = null;", StringComparison.Ordinal), "WindowInput.Press does not keep view choice on rail cells");
        Check(frame.Contains("OnRailCell(", StringComparison.Ordinal) && orbitRail.Contains("OnCell(", StringComparison.Ordinal), "ChromeFrame or OrbitRail lacks rail cell hit test");
    }

    // 3. Keys step through an orbit's positions on the orbit page: arrows by 1 and by 1 row, Home/End to first/last,
    // marked position drawn and told as a click would do, Enter does what a click does.
    private static void K2SmallOrbitPageKeysStepPositions()
    {
        K2OrbitHost host = K2OrbitOpen();
        // Positions: [115, 237, 431, 512, 600]
        Equal(host.Page.Chosen, null);

        // Down/Right move by 1 (and by 1 row when columns > 1); Chosen is updated as a click would do.
        Equal(host.Page.StepKey(1), 0, "first Right/Down moves to index 0");
        Equal(host.Page.Chosen, new OrbitPlace(115, 77), "marked position not chosen/told");
        Equal(host.Page.StepKey(1), 1, "step by 1");
        Equal(host.Page.Chosen, new OrbitPlace(237, 237));
        Equal(host.Page.StepKey(2), 3, "step by 1 row (columns=2)");
        Equal(host.Page.Chosen, new OrbitPlace(512, 431));
        Equal(host.Page.StepKey(-2), 1, "step up 1 row (columns=2)");
        Equal(host.Page.Chosen, new OrbitPlace(237, 237));
        Equal(host.Page.StepKey(-1), 0, "step back by 1");
        Equal(host.Page.Chosen, new OrbitPlace(115, 77));
        Equal(host.Page.StepKey(-1), 0, "clamps at first");

        // End and Home jump to last and first.
        Equal(host.Page.JumpEnd(true), 4, "End jumps to last");
        Equal(host.Page.Chosen, new OrbitPlace(600, 115));
        Equal(host.Page.JumpEnd(false), 0, "Home jumps to first");
        Equal(host.Page.Chosen, new OrbitPlace(115, 77));

        // Enter does what a click does: toggles the marked position off, then back on.
        host.Page.Enter();
        Equal(host.Page.Chosen, null, "Enter did not toggle chosen position off like a second click");
        host.Page.Enter();
        Equal(host.Page.Chosen, new OrbitPlace(115, 77), "second Enter did not choose the position again");

        // Stale list after a turn refuses Enter with SolveRail.Moved, just as a click does.
        host.Turn();
        host.Page.Enter();
        Equal(host.Page.Chosen, null);
        Check(host.Said.Count == 1 && host.Said[0].Contains(SolveRail.Moved, StringComparison.Ordinal), "stale Enter did not say Moved");

        // Window wiring: OrbitLines is focusable by keyboard, handles arrows/Home/End/Enter, scrolls into view, and draws focus.
        string view = Read("app/Chrome/Ui/OrbitPage.cs");
        Check(view.Contains("FocusMode = FocusModeEnum.All", StringComparison.Ordinal), "OrbitLines is not keyboard-focusable");
        foreach (string key in new[] { "Key.Up", "Key.Down", "Key.Left", "Key.Right", "Key.Home", "Key.End", "Key.Enter" })
            Check(view.Contains(key, StringComparison.Ordinal), "OrbitLines does not handle " + key);
        Check(view.Contains("VirtualRows.Into(", StringComparison.Ordinal), "OrbitLines does not scroll the marked row into view");
    }

    // 4. F1 in a GLSL stage script puts in only the name, never a 6cs form, and lists completion candidates first.
    private static void K2SmallF1InGlslStage()
    {
        Check(ScriptReference.IsGlslStage("edition \"6cs-1\";\nstage vertex s ops 40 overdraw 1 glsl;\nvec3 main(vec4 p, float t) { return p.xyz; }\n"), "vertex glsl stage");
        Check(ScriptReference.IsGlslStage("edition \"6cs-1\";\nstage fragment s ops 40 # remark\n overdraw 1 glsl;\nvec4 main(vec3 p) { return vec4(1.0); }\n"), "glsl stage with comment");
        Check(!ScriptReference.IsGlslStage("edition \"6cs-1\";\nmodule m requires [];\nfn glsl(a: Nat) -> Nat effects [] { return a; }\n"), "6cs module with fn glsl");
        Check(!ScriptReference.IsGlslStage("edition \"6cs-1\";\nstage vertex glsl ops 4 overdraw 1;\n"), "6cs stage named glsl");
        Check(!ScriptReference.IsGlslStage("edition \"6cs-1\";\nstage vertex s ops 4 overdraw 1;\n"), "6cs stage without glsl");

        var fits = new (string Label, string Kind)[] { ("length", "builtin"), ("return", "keyword"), ("vec3", "type"), ("helper", "declaration") };
        var shown = ScriptReference.List(fits, "", glsl: true);
        Sequence(shown.Select(e => e.Name), new[] { "length", "return", "vec3", "helper" }, "GLSL lookup offered 6cs entries or wrong order");
        foreach (RefEntry entry in shown)
        {
            Equal(entry.Kind, RefKind.Fits, "non-completion entry in GLSL lookup: " + entry.Name);
            Equal(entry.Template, entry.Name, "GLSL entry carries a 6cs form: " + entry.Template);
            Equal(entry.Form, entry.Name, "GLSL entry displays a 6cs form: " + entry.Form);
            Check(!entry.Template.Contains('«') && !entry.Template.Contains('('), "GLSL template has 6cs syntax: " + entry.Template);
        }
        // Inserting an entry in GLSL puts in only the name, with no 6cs form.
        var (inserted, _, _) = LookupInsert.Apply("float x = le", 10, 12, shown[0].Name);
        Equal(inserted, "float x = length");
        // Search still filters GLSL fits.
        var filtered = ScriptReference.List(fits, "vec", glsl: true);
        Sequence(filtered.Select(e => e.Name), new[] { "vec3" }, "GLSL search filter");

        // Window wiring: EditorLookup.cs and EditorPanel.OpenLookup / InsertLookup handle GLSL stages.
        string lookup = Repo("renderer/shell/project/Editor/EditorLookup.cs");
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs");
        Check(lookup.Contains("ScriptReference.List(_fits, _search.Text, _glsl)", StringComparison.Ordinal), "EditorLookup does not pass _glsl to ScriptReference.List");
        Check(panel.Contains("ScriptReference.IsGlslStage(", StringComparison.Ordinal), "EditorPanel does not check IsGlslStage");
    }

    // 5. Console's line for operation.preview shows the turn or word as written elsewhere (1-based cap, word[...]), never raw packed JSON.
    private static void K2SmallPreviewConsoleLine()
    {
        SessionFeed feed = K2P1Feed();
        var session = new K2P1Session();
        feed.Take(session.Open());

        // Cap 57 in JSON is C58 on screen.
        feed.Take(session.Did("operation.preview", null, outcome: "no_effect", args: new
        {
            draft = new { letters = new[] { new { cap = 57, letter = new { menu_id = "m", menu_order = "o", request = "LX9B1|M|57|17\n" } } } }
        }));
        feed.Take(session.Did("operation.preview", null, outcome: "no_effect", args: new
        {
            draft = new { repair = new[] { new { cap = 57, letter = new { request = "LX9B1|M|57|17\n" } }, new { cap = 0, letter = new { request = "LX9B1|M|0|3\n" } } } }
        }));
        feed.Take(session.Did("operation.preview", null, outcome: "no_effect", args: new
        {
            draft = new { recipe = new[] { new { kind = "word", moves = new[] { 1, 8, -1 } } } }
        }));
        feed.Take(session.Did("operation.preview", null, outcome: "no_effect", args: new
        {
            draft = new { record = "solving/draft" }
        }));
        feed.Take(session.Did("operation.preview", null, outcome: "no_effect", args: new
        {
            draft = new { macro = new { record = "macro/cycle", version = 2 } }
        }));
        feed.Take(session.Did("operation.preview", null, outcome: "no_effect", args: new
        {
            draft = new { part = new { preview = 7, first = 3 } }
        }));

        Sequence(feed.Console.Console, new[]
        {
            "operation.preview(\"C58·17\");",
            "operation.preview(\"C58·17 C1·3\");",
            "operation.preview(\"word[+1, +8, -1]\");",
            "operation.preview(\"draft\");",
            "operation.preview(\"macro cycle\");",
            "operation.preview(\"first 3 turns\");",
        }, "preview console lines: " + string.Join(" | ", feed.Console.Console));

        CommandRegistry registry = LabRegistry();
        foreach (string line in feed.Console.Console)
        {
            Check(!line.Contains('{') && !line.Contains('}'), "raw JSON in console line: " + line);
            Check(CallLine.Read(line, registry) != null, "preview console line does not read back: " + line);
        }
    }

    // 6. New solve's question shows the heading "This would be lost:" once, never twice (neither with multiple drops nor with unsaved texts).
    private static void K2SmallNewSolveLostHeadingOnce()
    {
        IReadOnlyList<Loss> drops = new[]
        {
            new Loss("Prepare: a typed word that is not entered", Of: "word[+1]"),
            new Loss("Core: a typed word that is not entered", Of: "word[+8]"),
        };

        // Case A: two drops, no unsaved texts (SolveQuestionSheet path: draws question.Lines).
        var window = new K2P2Window();
        window.Life.Drops = () => drops;
        Equal(window.Asks(SessionLifecycle.New, SessionLifecycle.Standard), new SolveCall(SolveEnd.Asked));
        SolveQuestion q1 = window.Life.Question!;
        int count1 = q1.Lines.Count(l => l.Contains(Loss.Lost, StringComparison.Ordinal));
        Equal(count1, 1, "SolveQuestionSheet heading count with two drops: " + string.Join(" | ", q1.Lines));
        Check(q1.Lines.Contains("Prepare: a typed word that is not entered") && q1.Lines.Contains("Core: a typed word that is not entered"), "drops missing from lines");

        // Case B: drop + unsaved text (QuestionSheet path: words = question.Lines, rows = Loss.Under(texts) filtered by WithoutRepeatHeadings).
        window = new K2P2Window();
        window.Life.Drops = () => drops;
        window.Text("let a = 1;");
        Equal(window.Asks(SessionLifecycle.New, SessionLifecycle.Standard), new SolveCall(SolveEnd.Asked));
        SolveQuestion q2 = window.Life.Question!;
        Equal(q2.Texts.Count, 1);
        var textLosses = q2.Texts.Select(t => new Loss("Untitled script", t.Id)).ToArray();
        var rawRows = Loss.Under(textLosses).SelectMany(p => p.Things.Select(x => (Words: x.Words, IsHeading: false)).Prepend((Words: p.Heading, IsHeading: true))).ToArray();
        var filteredRows = Loss.WithoutRepeatHeadings(q2.Lines, rawRows, r => r.IsHeading ? r.Words : null).ToArray();
        var sheetRows = q2.Lines.Concat(filteredRows.Select(r => r.Words)).ToArray();
        int count2 = sheetRows.Count(l => l.Contains(Loss.Lost, StringComparison.Ordinal));
        Equal(count2, 1, "QuestionSheet heading count with drop and unsaved text: " + string.Join(" | ", sheetRows));
        Check(sheetRows.Contains("Untitled script") && sheetRows.Contains("Prepare: a typed word that is not entered"), "sheet missing lost items");

        // Window wiring: QuestionSheet.Ask filters repeat headings against words so "This would be lost:" is never shown twice.
        string servicesUi = Repo("renderer/shell/project/ShellAdapters.Services.cs");
        Check(servicesUi.Contains("Loss.WithoutRepeatHeadings(", StringComparison.Ordinal), "QuestionSheet.Ask does not deduplicate headings against words");
    }
}
