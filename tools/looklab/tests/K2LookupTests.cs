using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell;
using Magic600.Shell.Editor;

// K2 group B (Q9.4, list B-15): F1 cursor reference (ordering, search, placement, gap insertion),
// wrong-name suggestions ("did you mean ...") by plain edit distance over possible names,
// find and replace (next/prev, all in one undo step, counts), and persisted wrapping (off for scripts, on for notes).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2LookupTests() => new Action[]
    {
        K2LookupFitsFirstThenCategoriesAndSearch,
        K2LookupPlacementNeverCoversCaretLine,
        K2LookupInsertSelectsFirstGap,
        K2LookupWrongNameNearestSuggestions,
        K2LookupProblemFixesMatchLiveAndSkipStale,
        K2LookupFindNextPrevAndReplaceAll,
        K2LookupWrapDefaultsAndPersistenceWithOwnSettings,
        K2LookupWindowWiringAndShortcuts,
        K2LookupStepsStartAtTheSelection,
        K2LookupOnlyTheLanguagesWordsBringTheirForm,
        K2LookupACompletedWordBeganBeforeTheCaret,
        K2LookupAsksTheLibraryForFewNames,
        K2LookupAWrongNameIsReplacedWhereItStands,
        K2LookupAMarkHasARowForEachRowOfItsWord,
        K2LookupATakenKeyEndsWithItsPress,
    }.Select(run => (run.Method.Name, run));

    // 1. F1 reference lists completion fits first, then reads (with fields), operations, records, inks, statements.
    private static void K2LookupFitsFirstThenCategoriesAndSearch()
    {
        var fits = ScriptReference.ParseCompletions("""{"candidates":[{"label":"local_x","kind":"local"},{"label":"length","kind":"builtin"}]}""");
        Equal(fits.Count, 2, "parsed completion candidates");
        var all = ScriptReference.List(fits, "");
        Check(all.Count > 40, "catalogue too small: " + all.Count);
        Equal((all[0].Kind, all[0].Name), (RefKind.Fits, "local_x"), "first fit");
        Equal((all[1].Kind, all[1].Name), (RefKind.Fits, "length"), "second fit");
        Check(all[1].Summary.Length > 0 && all[1].Form.Contains("(", StringComparison.Ordinal), "builtin fit enriched with form and summary");
        // Category order after Fits: Read, Operation, Record, Ink, Statement.
        RefKind[] order = all.Select(e => e.Kind).Distinct().ToArray();
        Sequence(order, new[] { RefKind.Fits, RefKind.Read, RefKind.Operation, RefKind.Record, RefKind.Ink, RefKind.Statement }, "category order");
        // Every read shows its name, form, summary, and fields.
        foreach (RefEntry read in all.Where(e => e.Kind == RefKind.Read))
        {
            Check(read.Name.Length > 0 && read.Form.Contains("read_snapshot", StringComparison.Ordinal), "read form: " + read.Name);
            Check(read.Summary.Length > 0 && !string.IsNullOrWhiteSpace(read.Fields), "read fields: " + read.Name);
        }
        // Search filters across name, form, summary, fields, and category while keeping Fits first.
        var pos = ScriptReference.List(fits, "positions");
        Check(pos.Any(e => e.Kind == RefKind.Read && e.Name == "positions"), "positions read found");
        var inks = ScriptReference.List(fits, "tint.jumble");
        Check(inks.Count >= 4 && inks.All(e => e.Kind == RefKind.Ink), "jumble inks found");
        var none = ScriptReference.List(fits, "zzz_no_such_entry_999");
        Equal(none.Count, 0, "no match for unknown query");
    }

    // 2. Reference opens beside the cursor and never overlaps the caret line, even in a 960x600 window.
    private static void K2LookupPlacementNeverCoversCaretLine()
    {
        static void AssertDisjoint(BoxRect caret, BoxRect box, float w, float h, string label)
        {
            Check(box.X >= 0 && box.Y >= 0 && box.X + box.Width <= w + 0.5f && box.Y + box.Height <= h + 0.5f, $"{label}: outside area {box}");
            Check(box.Width > 0 && box.Height > 0, $"{label}: empty box {box}");
            bool overlapsY = box.Y < caret.Y + caret.Height && box.Y + box.Height > caret.Y;
            Check(!overlapsY, $"{label}: popup {box} covers caret line {caret}");
        }
        // Near top of editor -> opens below caret line.
        var topCaret = new BoxRect(80, 24, 12, 22);
        var below = LookupPlace.Place(topCaret, 420, 260, 640, 420);
        AssertDisjoint(topCaret, below, 640, 420, "top");
        Check(below.Y >= topCaret.Y + topCaret.Height, "expected below caret");
        // Near bottom of editor -> opens above caret line.
        var botCaret = new BoxRect(80, 380, 12, 22);
        var above = LookupPlace.Place(botCaret, 420, 260, 640, 420);
        AssertDisjoint(botCaret, above, 640, 420, "bottom");
        Check(above.Y + above.Height <= botCaret.Y, "expected above caret");
        // Near right edge in narrow 960x600 pane at 1.5x -> clamped horizontally, still disjoint vertically.
        var rightCaret = new BoxRect(350, 180, 14, 30);
        var clamped = LookupPlace.Place(rightCaret, 460, 280, 380, 360);
        AssertDisjoint(rightCaret, clamped, 380, 360, "narrow");
    }

    // 3. Inserting a form strips template markers and selects the first gap cleanly.
    private static void K2LookupInsertSelectsFirstGap()
    {
        var plan = LookupInsert.Parse("exact_add(«a», «b»)");
        Equal((plan.Text, plan.GapStart, plan.GapLength), ("exact_add(a, b)", 10, 1), "first gap parsed");
        var (text, s, e) = LookupInsert.Apply("let x = ;", 8, 8, "exact_add(«a», «b»)");
        Equal(text, "let x = exact_add(a, b);", "inserted form");
        Equal(text[s..e], "a", "first gap selected");
        // Replaces partial prefix when completing a word at the caret.
        var (text2, s2, e2) = LookupInsert.Apply("let x = exa;", 8, 11, "exact_add(«a», «b»)");
        Equal(text2, "let x = exact_add(a, b);", "prefix replaced");
        Equal(text2[s2..e2], "a", "gap selected after prefix replace");
        // Entry with no gap places empty selection at end.
        var (text3, s3, e3) = LookupInsert.Apply("return ", 7, 7, "true");
        Equal((text3, s3, e3), ("return true", 11, 11), "no gap places caret at end");
    }

    // 4. Wrong name extraction + plain edit distance over possible names (max 3; none when nothing is near).
    private static void K2LookupWrongNameNearestSuggestions()
    {
        Equal(NameSuggestions.WrongName("`lenth` is not bound"), "lenth");
        Equal(NameSuggestions.WrongName("unknown type `Natt`"), "Natt");
        Equal(NameSuggestions.WrongName("unbound name `swep` in a closure"), "swep");
        Equal(NameSuggestions.WrongName("module `recipes` declares no function `word_stp`"), "word_stp");
        Equal(NameSuggestions.WrongName("unknown name `swep`"), "swep");
        // A stage in GLSL (rust/c600-syntax/src/glsl.rs): a name and a function, and no sentence about what GLSL has here.
        Equal(NameSuggestions.WrongName("there is no `dept` here"), "dept");
        Equal(NameSuggestions.WrongName("there is no function `awya`"), "awya");
        Equal(NameSuggestions.WrongName("there is no `switch`: use `if` and `else`"), null, "a word that GLSL lacks here is no slip");
        Equal(NameSuggestions.WrongName("there is no `vec4 == mat2`"), null, "an operation is no name");
        Equal(NameSuggestions.WrongName("`total` is not bound; the built-in constructor `total` is called with its type"), null, "constructor hint is not a wrong name");
        Equal(NameSuggestions.Distance("lenth", "length"), 1);
        Equal(NameSuggestions.Distance("lenght", "length"), 2);
        var possible = new[] { "length", "let", "list", "lookup", "concat", "compose", "contains", "exact_add", "exact_eq", "exact_mul" };
        var near = NameSuggestions.Nearest("lenth", possible);
        Check(near.Count >= 1 && near.Count <= 3 && near[0] == "length", "nearest to lenth: " + string.Join(",", near));
        // Cap at 3 even when many candidates are distance 1-2.
        var many = NameSuggestions.Nearest("aa", new[] { "ab", "ac", "ad", "ae", "af" });
        Sequence(many, new[] { "ab", "ac", "ad" }, "at most 3 in neutral order");
        // Nothing near -> nothing offered.
        Equal(NameSuggestions.Nearest("zzzzzzzz", possible).Count, 0, "far name offers nothing");
        // Exact match is never suggested for itself.
        Check(!NameSuggestions.Nearest("length", possible).Contains("length"), "exact match excluded");
    }

    // 5. ProblemFixes matches live Problems rows, skips dimmed/stale rows, and clears on solve switch.
    private static void K2LookupProblemFixesMatchLiveAndSkipStale()
    {
        var window = new K2Problems();
        window.Host.Opened("a.6cs", "let x = lenth(xs);");
        window.Checks(new TextFinding("`lenth` is not bound", 1, 9, "LG1:ir.rejected"));
        Problem live = window.Tab.Problems.Single();
        var fixes = new ProblemFixes();
        string? applied = null;
        fixes.Set(live.At!.Of.Id, live.At.Digest, new[] { new ProblemFix("lenth", 1, 9, new[] { "length" }, name => applied = name) });
        ProblemFix? found = fixes.For(live);
        Check(found != null && found.Candidates.SequenceEqual(new[] { "length" }), "live problem finds fix");
        found!.Apply!("length");
        Equal(applied, "length", "button invokes replacement");
        // After the text changes, the row becomes dim and offers no stale fix.
        window.Box.Type("let x = length(xs);");
        window.Refresh();
        Problem stale = window.Tab.Problems.Single();
        Equal(fixes.For(stale), null, "dim problem offers no stale fix");
        fixes.Forget();
        Equal(fixes.For(live), null, "cleared on solve switch");
    }

    // 6. Find next/prev with wrap-around, match count, and ReplaceAll in one step with count.
    private static void K2LookupFindNextPrevAndReplaceAll()
    {
        const string source = "let a = foo(1);\nlet b = foo(2) + foo(3);";
        var matches = EditorSearch.FindAll(source, "foo");
        Equal(matches.Count, 3, "three matches");
        Equal((matches[0].Line, matches[0].Column, matches[0].EndColumn), (0, 8, 11));
        Equal((matches[1].Line, matches[1].Column, matches[1].EndColumn), (1, 8, 11));
        Equal((matches[2].Line, matches[2].Column, matches[2].EndColumn), (1, 17, 20));
        Equal(EditorSearch.NextIndex(matches, 0, true), 0, "first match forward from start");
        Equal(EditorSearch.NextIndex(matches, matches[0].Start + 1, true), 1, "second match forward");
        Equal(EditorSearch.NextIndex(matches, matches[2].Start + 1, true), 0, "wraps to first");
        Equal(EditorSearch.NextIndex(matches, matches[0].Start, false), 2, "wraps backwards to last");
        Equal(EditorSearch.NextIndex(matches, matches[2].Start, false), 1, "previous match");
        Equal(EditorSearch.MatchCount(1, 3, "foo"), "2 of 3");
        Equal(EditorSearch.MatchCount(-1, 0, "bar"), "0 places");
        var (replaced, count) = EditorSearch.ReplaceAll(source, "foo", "foobar");
        Equal(count, 3, "replaced count");
        Equal(replaced, "let a = foobar(1);\nlet b = foobar(2) + foobar(3);", "non-overlapping replace all");
        Equal(EditorSearch.ReplacedCount(count), "replaced 3 places");
        Equal(EditorSearch.ReplacedCount(1), "replaced 1 place");
        Equal(EditorSearch.ReplacedCount(0), "no places replaced");
    }

    // 7. Wrapping defaults (off for scripts, on for notes) and persistence in settings.json alongside OwnSettings.
    private static void K2LookupWrapDefaultsAndPersistenceWithOwnSettings()
    {
        Equal(EditorWrapSettings.IsNote("solve.6cs"), false);
        Equal(EditorWrapSettings.IsNote("Untitled script"), false);
        Equal(EditorWrapSettings.IsNote("plan.md"), true);
        Equal(EditorWrapSettings.IsNote("notes.txt"), true);
        using var folder = new TestFolder();
        // Fresh folder: defaults without writing a file.
        var wrap = new EditorWrapSettings(folder.Path);
        Equal((wrap.For("a.6cs"), wrap.For("notes.md")), (false, true), "defaults");
        Check(!File.Exists(Path.Combine(folder.Path, OwnSettings.FileName)), "no file before change");
        // Write OwnSettings first, then toggle script wrap -> both survive restart!
        var look = SettingsLook();
        var own = new OwnSettings(folder.Path);
        own.Lay(look);
        look.HighContrast = true;
        Equal(own.Keep(look), null);
        Equal(wrap.Set("a.6cs", true), null, "persist script wrap");
        Equal(wrap.Set("notes.md", false), null, "persist note wrap");
        // Restart: OwnSettings and EditorWrapSettings both read back cleanly without damaging each other.
        var look2 = SettingsLook();
        var own2 = new OwnSettings(folder.Path);
        own2.Lay(look2);
        Equal((own2.Line, look2.HighContrast), (null, true), "OwnSettings intact after EditorWrapSettings write");
        var wrap2 = new EditorWrapSettings(folder.Path);
        Equal((wrap2.For("a.6cs"), wrap2.For("notes.md")), (true, false), "wrap persisted across restart");
        // Another OwnSettings write preserves editor wrap settings too.
        look2.ReducedMotion = true;
        Equal(own2.Keep(look2), null);
        var wrap3 = new EditorWrapSettings(folder.Path);
        Equal((wrap3.For("a.6cs"), wrap3.For("notes.md")), (true, false), "wrap survives OwnSettings write");
    }

    // 8. Window wiring checks for Godot controls not compiled into LookLab.Tests.
    private static void K2LookupWindowWiringAndShortcuts()
    {
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs");
        string keys = Repo("renderer/shell/project/Editor/EditorRunKey.cs");
        string lookup = Repo("renderer/shell/project/Editor/EditorLookup.cs");
        string inspector = Repo("tools/looklab/app/Chrome/Ui/InspectorPanels.cs");
        // F1, Ctrl+F, Ctrl+H intercepted in EditorRunKey; Shown untouched.
        Check(keys.Contains("Key.F1", StringComparison.Ordinal) && keys.Contains("Key.F", StringComparison.Ordinal) && keys.Contains("Key.H", StringComparison.Ordinal), "EditorRunKey handles F1, Ctrl+F, Ctrl+H");
        Check(panel.Contains("GuttersDrawLineNumbers = true", StringComparison.Ordinal), "line numbers enabled on CodeEdit");
        Check(lookup.Contains("BeginComplexOperation()", StringComparison.Ordinal) && lookup.Contains("EndComplexOperation()", StringComparison.Ordinal), "single undo step in EditorLookup");
        Check(panel.Contains("EditorLookupPopup.InsertForm(", StringComparison.Ordinal) && panel.Contains("EditorLookupPopup.ReplaceWord(", StringComparison.Ordinal), "EditorPanel delegates edits to single-undo helpers");
        Check(panel.Contains("ProblemFixes.Current.Forget()", StringComparison.Ordinal), "ProblemFixes cleared on Forget");
        Check(inspector.Contains("Fixes.For(p)", StringComparison.Ordinal) && inspector.Contains("did you mean", StringComparison.Ordinal), "Problems rows offer did you mean buttons");
        // The reference belongs to the text that it was opened over, and Enter takes the row that has the focus.
        Check(panel.Contains("_code.TextChanged += _lookup.TextChanged;", StringComparison.Ordinal) && lookup.Contains("_code.Text != _text", StringComparison.Ordinal), "a changed text leaves the reference open");
        Check(lookup.Contains("btn.FocusEntered += () => Select(index);", StringComparison.Ordinal), "the focus on a row selects no row");
        // Escape is asked for before the shell, which would drop the pending preview; the find bar's fields take every language.
        Check(panel.Contains("EditorRunKey.Nearest(key, _code, Offers, _lookup, _find)", StringComparison.Ordinal), "Escape in the find bar and the reference is the shell's");
        Equal(lookup.Split("OwnWords = true").Length - 1, 2, "a field of the find bar takes no input method");
        Check(panel.Contains("EditorWords.Stands(", StringComparison.Ordinal) && panel.Contains("EditorWords.Marks(", StringComparison.Ordinal) && panel.Contains("WrongNames.Near(", StringComparison.Ordinal), "the panel does not use what is tested here");
    }

    // 9. Next, Previous and typing start at the selection's start: the caret stands at the end of the match that was found.
    private static void K2LookupStepsStartAtTheSelection()
    {
        var pairs = EditorSearch.FindAll("a))))b))", "))");
        Sequence(pairs.Select(m => m.Start), new[] { 1, 3, 6 }, "the matches stand side by side");
        (int, int) On(int i) => (pairs[i].Start, pairs[i].End);
        Sequence(new[] { 0, 1, 2 }.Select(i => EditorSearch.Step(pairs, On(i), true)), new[] { 1, 2, 0 }, "forward: none is passed over");
        Sequence(new[] { 0, 1, 2 }.Select(i => EditorSearch.Step(pairs, On(i), false)), new[] { 2, 0, 1 }, "back: it moves");
        // The caret in front of a match, and a selection that is none, go to the match at their start.
        Equal(EditorSearch.Step(pairs, (3, 3), true), 1, "the match at the caret is passed over");
        Equal(EditorSearch.Step(pairs, (1, 8), true), 0, "the match in the selection is passed over");
        // Typing goes on in the match that the letters before it found.
        const string text = "f fo foo"; int start = 0;
        foreach (var (typed, at) in new[] { ("f", 0), ("fo", 2), ("foo", 5) })
        {
            var found = EditorSearch.FindAll(text, typed); start = found[EditorSearch.NextIndex(found, start, true)].Start;
            Equal(start, at, "typed " + typed);
        }
    }

    // 10. A name of the script's own that is also a form's, such as lock or step, is put in as it is and hides no form.
    private static void K2LookupOnlyTheLanguagesWordsBringTheirForm()
    {
        var fits = new[] { ("lock", "local(let)"), ("step", "local(parameter)"), ("text", "declaration"), ("snapshot", "effect"), ("exact_add", "builtin"), ("record", "keyword"), ("fn", "keyword") };
        var all = ScriptReference.List(fits, ""); var shown = all.TakeWhile(e => e.Kind == RefKind.Fits).ToArray();
        Sequence(shown.Select(e => e.Form), new[] { "lock", "step", "text", "snapshot", "exact_add(a, b)", "record { field = value }", "fn" }, "what a choice puts in");
        Sequence(shown.Select(e => e.Summary).Take(4), new[] { "Name bound with let", "Parameter", "Function of this script", "Effect" }, "what the name is");
        foreach (string form in new[] { "lock", "step", "snapshot", "text" }) Check(all.Any(e => e.Kind != RefKind.Fits && e.Name == form), "the form is hidden by a name: " + form);
        Check(!all.Any(e => e.Kind == RefKind.Operation && e.Name == "exact_add"), "a form that fits is listed twice");
        // Where a declaration begins, fn is one.
        Check(ScriptReference.List(new[] { ("export", "keyword"), ("fn", "keyword") }, "")[1].Form.StartsWith("fn name(", StringComparison.Ordinal), "fn begins no declaration");
        // No kind of the library's is shown as the library writes it.
        foreach (string kind in new[] { "keyword", "builtin", "order", "type", "effect", "capability", "local(generic)", "local(parameter)", "local(let)", "local(closureparameter)", "local(matchbinder)", "declaration", "import", "member", "field" })
            Check(ScriptReference.KindWords(kind) is { Length: > 0 } words && !words.Contains('(') && words != ScriptReference.KindWords("?"), "raw kind: " + kind);
    }

    // 11. The word at the caret is completed only where it began before the caret.
    private static void K2LookupACompletedWordBeganBeforeTheCaret()
    {
        const string words = """{"prefix":"","replace":{"start":4,"end":9,"line":1,"column":5},"candidates":[]}""";
        Equal(ScriptReference.ParseReplace(words, 6), (4, 9), "inside the word");
        Equal(ScriptReference.ParseReplace(words, 9), (4, 9), "after the word");
        Equal(ScriptReference.ParseReplace(words, 4), null, "in front of the word, which a choice would write over");
        Equal(ScriptReference.ParseReplace("""{"replace":null}""", 4), null);
    }

    // 12. Each wrong name costs one more reading of the text: five at most.
    private static void K2LookupAsksTheLibraryForFewNames()
    {
        string One(string name, int at) => $$"""{"summary":"`{{name}}` is not bound","at":{"start":{{at}},"end":{{at + 5}},"line":{{at}},"column":1} }""";
        string text = "{\"diagnostics\":[{\"summary\":\"`lenth` is not bound\",\"at\":null},{\"summary\":\"expected `;`\",\"at\":{\"start\":0,\"end\":1,\"line\":1,\"column\":1}},"
            + string.Join(",", Enumerable.Range(1, 9).Select(i => One(i == 2 ? "zzzzzzzz" : "lenth", i))) + "]}";
        var asked = new List<ulong>();
        var near = WrongNames.Near(text, at => { asked.Add(at); return at == 3 ? null : """{"candidates":[{"label":"length","kind":"builtin"}]}"""; });
        Sequence(asked, new ulong[] { 1, 2, 3, 4, 5 }, "the places that were asked about");
        Sequence(near.Select(one => one.Line), new[] { 1, 4, 5 }, "the names with an offer");
        Check(near.All(one => one.Wrong == "lenth" && one.Candidates.SequenceEqual(new[] { "length" })), "the offers");
    }

    // 13. A wrong name is replaced only where that name still stands.
    private static void K2LookupAWrongNameIsReplacedWhereItStands()
    {
        Equal(EditorWords.Stands("let x = lenth(xs);", 9, "lenth"), (8, 13));
        Equal(EditorWords.Stands("let \U0001F600 = lenth;", 9, "lenth"), (8, 13), "columns count signs");
        foreach (var (line, column) in new[] { ("let x = length(xs);", 9), ("let xy = lenth(xs);", 9), ("let x = lenth2;", 9), ("lenth", 9), ("", 1) })
            Equal(EditorWords.Stands(line, column, "lenth"), null, line);
    }

    // 14. A marked word that wrapping broke has one mark in each row, and none across the text between.
    private static void K2LookupAMarkHasARowForEachRowOfItsWord()
    {
        BoxRect Sign(float x, float y, float width = 10) => new(x, y, width, 20);
        Sequence(EditorWords.Marks(new[] { Sign(30, 0), Sign(40, 0), Sign(50, 0) }), new[] { new BoxRect(30, 0, 30, 20) }, "one row");
        // The field gives the last sign of a row that goes on no width, at the start of the next one.
        Sequence(EditorWords.Marks(new[] { Sign(80, 0), Sign(5, 20, 0), Sign(5, 20), Sign(15, 20) }), new[] { new BoxRect(80, 0, 20, 20), new BoxRect(5, 20, 20, 20) }, "two rows");
        Sequence(EditorWords.Marks(new[] { new BoxRect(-1, -1, 0, 0), Sign(5, 20) }), new[] { new BoxRect(5, 20, 10, 20) }, "a part out of sight");
        Equal(EditorWords.Marks(new[] { new BoxRect(-1, -1, 0, 0) }).Count, 0, "out of sight");
        Equal(EditorWords.Marks(new[] { Sign(5, 0, 0) }).Count, 1, "an empty line keeps its mark");
    }

    // 15. The repeats and the release of a taken key are taken; a press after a lost release is a new one.
    private static void K2LookupATakenKeyEndsWithItsPress()
    {
        var taken = new TakenKey(); const long enter = 5, other = 6;
        Check(!taken.Holds(enter, true, false), "nothing was taken"); taken.Take(enter);
        Check(taken.Holds(enter, true, true) && taken.Holds(enter, true, true), "a repeat gets through");
        Check(!taken.Holds(other, true, false) && !taken.Holds(other, false, false), "another key is swallowed");
        Check(taken.Holds(enter, false, false), "the release gets through"); Check(!taken.Holds(enter, true, false), "the next press is swallowed");
        taken.Take(enter); Check(!taken.Holds(enter, true, false) && !taken.Holds(enter, true, true) && !taken.Holds(enter, false, false), "the press after a lost release is swallowed");
    }
}
