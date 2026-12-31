using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading;
using Magic600.Chrome;
using Magic600.Shell;
using Magic600.Shell.Editor;

// K2 gap package 10: the live editor in the frame. The rules are renderer/shell/project/Editor/EditorModel.cs and ScriptField.cs,
// run here; the panel itself needs Godot, so its own part is read from its source. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2EditorTests() => new Action[]
    {
        K2EditorALongTextHoldsNoFrame, K2EditorWhatIsFoundIsOfTheShownText, K2EditorOneCheckAtATime, K2EditorAFailedReadIsSaid, K2EditorTheEndWaitsForTheCheck,
        K2EditorStandsInOnePlace, K2EditorAScriptHasOnePane, K2EditorTheMissingFileIsNamed, K2EditorOpensEmpty, K2EditorTypedTextStays, K2EditorTheWindowsOwnPart,
        K2EditorAShownScriptIsNoRearrangement, K2EditorNoPaneOfTheWindowsIsLostWork, K2EditorTheSolversHandIsTold, K2EditorTheWindowSaysWhatIsItsOwn,
        K2EditorTheCheckNamesTheTextsOfItsImports, K2EditorACopyInUseAsksForAnotherRead,
    }.Select(run => (run.Method.Name, run));

    // The library's work on a text, which stands still until it may go on.
    private sealed class K2EditorReads
    {
        private readonly SemaphoreSlim go = new(0), began = new(0);
        private int now;
        public readonly List<string> Read = new();
        public int Most;
        public Func<TextAsk, string>? Fails;
        public TextChecks Checks { get; }
        public K2EditorReads() => Checks = new TextChecks(One);
        private TextFound One(TextAsk ask)
        {
            Most = Math.Max(Most, Interlocked.Increment(ref now)); lock (Read) Read.Add(ask.Digest);
            began.Release(); bool went = go.Wait(TimeSpan.FromMilliseconds(500)); Interlocked.Decrement(ref now);
            if (Fails?.Invoke(ask) is { } why) throw new InvalidOperationException(why);
            return new TextFound(ask, went ? "read " + ask.Text : "stood", ask.Candidate ? "candidate of " + ask.Text : null);
        }
        public void Began() => Check(began.Wait(TimeSpan.FromSeconds(20)), "no read began");
        public void Go(int reads = 1) => go.Release(reads);
        public void Idle() { for (int at = 0; Checks.Busy; at++) { Check(at < 4000, "the reads do not end"); Thread.Sleep(5); } }
    }

    private static TextAsk K2EditorText(string text, string author = "own", bool candidate = false, ulong? caret = null) => new(text, "digest of " + text, author, "[]", candidate, caret);

    // Never 6: the frame that hands a long text over goes on at once, whatever its check costs, and so does the one that takes the answer.
    private static void K2EditorALongTextHoldsNoFrame()
    {
        var reads = new K2EditorReads(); TextAsk ask = K2EditorText(new string('a', 200_000)); int frame = Environment.CurrentManagedThreadId;
        var clock = System.Diagnostics.Stopwatch.StartNew(); reads.Checks.Ask(ask); IReadOnlyList<TextFound> early = reads.Checks.Take(ask);
        Check(clock.ElapsedMilliseconds < 250 && early.Count == 0, $"the frame waited {clock.ElapsedMilliseconds} ms for the check of a long text");
        reads.Began(); Check(reads.Checks.Busy, "a check that runs is not known"); reads.Go(); reads.Idle();
        Equal(reads.Checks.Take(ask).Count, 1, "the answer of a long text"); Equal(reads.Checks.Take(ask).Count, 0, "an answer is taken twice");
        int worker = 0; var other = new TextChecks(one => { worker = Environment.CurrentManagedThreadId; return new TextFound(one, ""); }); other.Ask(ask); for (int at = 0; other.Busy && at < 4000; at++) Thread.Sleep(5);
        Check(worker != 0 && worker != frame, "the check runs in the frame's own thread");
    }

    // Never 2: what was found is of the bytes, and of the author, that the field shows now. An answer for any other is dropped.
    private static void K2EditorWhatIsFoundIsOfTheShownText()
    {
        var reads = new K2EditorReads(); TextAsk one = K2EditorText("one", candidate: true), two = K2EditorText("two"), three = K2EditorText("three");
        reads.Checks.Ask(one); reads.Began(); reads.Checks.Ask(two); reads.Checks.Ask(three); reads.Go(9); reads.Idle();
        Sequence(reads.Checks.Take(three).Select(found => found.Diagnosis), new[] { "read three" }, "the answers for the text that is shown");
        Sequence(reads.Read, new[] { "digest of one", "digest of three" }, "a text that nobody sees any more was read");
        // The solver goes back to the first text: its earlier answer went with it, and the candidate is not made without another press.
        reads.Checks.Ask(K2EditorText("one")); reads.Idle(); TextFound again = reads.Checks.Take(K2EditorText("one")).Single(); Equal((again.Diagnosis, again.Checked), ("read one", (string?)null), "the first text again");
        // The same bytes with another author class are another text: the check is for the class.
        reads.Checks.Ask(K2EditorText("one", "imported")); reads.Idle(); Equal(reads.Checks.Take(K2EditorText("one")).Count, 0, "an answer for another author class is taken");
        reads.Checks.Ask(one); reads.Idle(); Equal(reads.Checks.Take(null).Count, 0, "an answer without a text in the field"); Equal(reads.Checks.Take(one).Count, 0, "an answer comes back after the field had none");
    }

    // The library's handle is for one caller at a time. What the solver asked of a text that still waits is asked of it once.
    private static void K2EditorOneCheckAtATime()
    {
        var reads = new K2EditorReads(); reads.Checks.Ask(K2EditorText("one")); reads.Began();
        reads.Checks.Ask(K2EditorText("two", candidate: true)); reads.Checks.Ask(K2EditorText("two")); reads.Checks.Ask(K2EditorText("two", caret: 3)); reads.Go(9); reads.Idle();
        TextFound found = reads.Checks.Take(K2EditorText("two")).Single(); Equal((found.Checked, found.Of.Caret), ("candidate of two", (ulong?)3), "what was asked of a waiting text");
        Equal(reads.Most, 1, "two checks ran at once"); Equal(reads.Read.Count, 2, "a waiting text was read twice");
    }

    // A read that fails says why, for its own text, and the next one runs.
    private static void K2EditorAFailedReadIsSaid()
    {
        var reads = new K2EditorReads { Fails = ask => ask.Text == "bad" ? "m6e_set_text answered 3" : null! }; TextAsk bad = K2EditorText("bad"), good = K2EditorText("good"); reads.Go(9);
        string? said; try { reads.Checks.Ask(bad); reads.Idle(); said = reads.Checks.Take(bad).Single().Failed; } catch (InvalidOperationException error) { said = "thrown: " + error.Message; }
        Equal(said, "m6e_set_text answered 3", "a failed read"); reads.Checks.Ask(good); reads.Idle(); Equal(reads.Checks.Take(good).Single().Failed, null, "the read after it");
    }

    // The library goes only after its last call, and a text that waited is not read any more.
    private static void K2EditorTheEndWaitsForTheCheck()
    {
        var reads = new K2EditorReads(); reads.Checks.Ask(K2EditorText("one")); reads.Began(); reads.Checks.Ask(K2EditorText("two"));
        bool ended = false; var end = new Thread(() => { reads.Checks.End(); ended = true; }); end.Start(); Thread.Sleep(50); Check(!ended, "the end does not wait for the check that runs");
        reads.Go(9); Check(end.Join(TimeSpan.FromSeconds(20)), "the end does not come"); reads.Checks.Ask(K2EditorText("three")); reads.Checks.End();
        Sequence(reads.Read, new[] { "digest of one" }, "a text was read after the end");
    }

    // Never 4 and item 1: the frame has the editor in its pane, with or without the switch; sample mode never; a window without a frame
    // with the switch only.
    private static void K2EditorStandsInOnePlace()
    {
        foreach (bool asked in new[] { false, true })
        {
            Equal(EditorPlace.Of(frame: true, sample: false, asked), EditorStand.Pane, $"the frame, switch {asked}"); Equal(EditorPlace.Of(true, true, asked), EditorStand.None, $"sample mode, switch {asked}");
            Equal(EditorPlace.Of(false, false, asked), asked ? EditorStand.Window : EditorStand.None, $"no frame, switch {asked}"); Equal(EditorPlace.Of(false, true, asked), EditorStand.None, $"sample without a frame, switch {asked}");
        }
        Check(Repo("tools/looklab/data/design/workspaces.json").Contains('"' + EditorPlace.Pane + '"', StringComparison.Ordinal), "no layout has the pane");
    }

    // Item 3: a script is shown by the pane `editor`; without the live editor (a missing library, sample mode) in its own pane. Logs keep theirs.
    private static void K2EditorAScriptHasOnePane()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "script"); host.Run("file.document.new", "log");
        Sequence(host.Set.Documents.Select(document => EditorPlace.PaneOf(document, true)), new[] { null, "editor", "document:untitled-2" }, "with the live editor");
        Sequence(host.Set.Documents.Select(document => EditorPlace.PaneOf(document, false)), new[] { null, "document:untitled-1", "document:untitled-2" }, "without it");
    }

    // Item 1: the pane names the file that is missing, and never its folder.
    private static void K2EditorTheMissingFileIsNamed()
    {
        Equal(EditorPlace.Missing(@"C:\private\editor\c600_shell_editor.dll", _ => false), "the file c600_shell_editor.dll is missing", "a missing library"); Equal(EditorPlace.Missing("editor/c600_shell_editor.dll", _ => true), null, "a library that is there");
        foreach (string? none in new[] { null, "" }) Equal(EditorPlace.Missing(none, _ => true), "the start did not name the editor's library", "no path at all");
    }

    // Item 5 and never 5: with no script the field is empty, takes nothing and says so; a new script is as the session made it.
    private static void K2EditorOpensEmpty()
    {
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs");
        Check(!panel.Contains("edition \\\"6cs-1\\\"", StringComparison.Ordinal), "the field opens with a starter text");
        Equal(Regex.Matches(panel, @"_code\.Text = ").Count, 1, "the text is set in another place than the session's view of it"); Check(!Regex.IsMatch(panel, @"_code\.(InsertText|InsertLine|SetLine|ConfirmCodeCompletion|DoIndent|Paste)"), "the program puts words into the text");
        Check(!Regex.IsMatch(panel, "AutoBraceCompletionEnabled|IndentAutomatic"), "the field adds what nobody typed");
        var host = new K2P3Host(); var box = new K2P3Box(host); Equal((box.Text, box.Editable, box.View!.Unavailable), ("", false, ScriptField.NoScript), "the field without a script");
    }

    // Never 1: what the solver typed is the session's in the same event, so no pane, layout, theme or workspace has it alone; what the
    // session refused stays in the field through all of them, through a save that is refused, and through another solve.
    private static void K2EditorTypedTextStays()
    {
        var (host, box) = K2P3Script(); box.Type("typed"); Equal(host.Doc("solves/a.6cs").Text, "typed", "the session has the change");
        host.Refuses = "the disk is full"; host.Run("file.document.save", null); Equal((box.Text, box.Editable, host.Doc("solves/a.6cs").Text), ("typed", true, "typed"), "after a refused save"); host.Refuses = null;
        host.Show("session"); host.Services.Field.Bind(true); Equal(box.Text, "typed", "while the session is shown"); host.Show("solves/a.6cs"); Equal(box.Text, "typed", "the script again");
        host.Switch("s2"); host.Switch("s1"); Check(host.Set.Documents.All(document => document.Kind != DocumentKind.Script) || host.Doc("solves/a.6cs").Text == "typed", "a switch of the solve changed the text");
    }

    // ----- whose change of the layout it is (Frame.cs, "whose change it is") -----

    // A window with the question of its close: what it would name, or nothing.
    private static (K2C1Window Window, FrameModel Model, Func<string> Asks) K2EditorOpened()
    {
        var window = new K2C1Window(new K2C1Host(), keySteps: false); var docs = new K2P3Host();
        return (window, window.Model, () => { window.Tracker.Record(); return docs.Leaves(window.Overlay.Lost.ToArray()); });
    }

    private const string K2EditorSolve = "Layout Solve: panes rearranged";
    private static string K2EditorTree(PaneNode node) => node.IsSplit ? "(" + K2EditorTree(node.A!) + (node.Horizontal ? " | " : " / ") + K2EditorTree(node.B!) + ")" : string.Join("+", node.Tabs);

    // The restored script comes forward in Solve at the opening. The solver picks Script and closes: they rearranged nothing.
    private static void K2EditorAShownScriptIsNoRearrangement()
    {
        var (window, model, asks) = K2EditorOpened(); model.Bring("editor"); Equal(K2EditorTree(model.Centre), "(pair | editor)", "the restored script"); Equal(asks(), "", "a restored script at the opening");
        window.Pick("script"); Equal(asks(), "", "a restored script, and the layout Script picked"); Sequence(window.Own, Array.Empty<string>(), "the own changes: " + string.Join("; ", window.Own));
        // Its tab shows it, there and where the window brought it; it still stands where the solver left it.
        model.Bring("editor"); model.Activate("editor"); Equal(asks(), "", "a script that is shown by its tab in Script"); window.Pick("solve"); Equal(K2EditorTree(model.Centre), "(pair | editor)", "the script in Solve again");
        model.Activate("editor"); Equal(asks(), "", "a script that is shown by its tab in Solve"); model.Close("editor"); Equal((K2EditorTree(model.Centre), asks()), ("pair", ""), "a script that is closed by its tab");
    }

    // The same for a log, the preview and the steps of solving with the draft: opened, moved and taken away by the window, also in a
    // layout that has a place for the pane, which keeps it.
    private static void K2EditorNoPaneOfTheWindowsIsLostWork()
    {
        foreach (string pane in new[] { "document:a.m6", SolvingSteps.Preview })
        {
            var (window, model, asks) = K2EditorOpened(); model.Bring(pane); Equal(asks(), "", pane + " opens"); model.Itself(() => model.Close(pane)); Equal((K2EditorTree(model.Centre), asks()), ("pair", ""), pane + " goes");
        }
        // One log in the place of another.
        var (_, log, logs) = K2EditorOpened(); log.Bring("document:a.m6"); log.Itself(() => { log.Close("document:a.m6"); log.Bring("document:b.m6"); }); Equal((K2EditorTree(log.Centre), logs()), ("(pair | document:b.m6)", ""), "another log");
        // Analyse has a place for the preview: a preview that ends takes the pane, and the layout has its place all the same.
        var (at, own, ends) = K2EditorOpened(); at.Pick("analyse"); own.Bring(SolvingSteps.Preview); own.Itself(() => own.Close(SolvingSteps.Preview)); Check(!own.IsOpen(SolvingSteps.Preview), "the preview stays"); Equal(ends(), "", "a preview that ends in Analyse");
        own.Bring(SolvingSteps.Preview); Equal(ends(), "", "the next preview in Analyse"); at.Pick("solve"); Equal(ends(), "", "Analyse, left");
        // The steps stand in each layout, and a preview goes beside them.
        var (all, model2, steps) = K2EditorOpened(); var column = new SolvingSteps(model2); model2.Changed += column.Follow; column.Show(); model2.Bring(SolvingSteps.Preview);
        Equal((K2EditorTree(model2.Centre), steps()), ("(pair | (preview | steps))", ""), "the steps with a preview"); all.Pick("script"); column.Show(); Equal(steps(), "", "the steps in Script"); all.Pick("solve");
        model2.Itself(() => model2.Close(SolvingSteps.Preview)); Equal((K2EditorTree(model2.Centre), steps()), ("(pair | steps)", ""), "the steps alone");
    }

    // What the solver's own hand does is told as before, beside a pane of the window's and with it. Only the hand's part is written.
    private static void K2EditorTheSolversHandIsTold()
    {
        var (window, model, asks) = K2EditorOpened(); model.Bring("editor"); window.Arrange(.7); Equal(asks(), K2EditorSolve, "the views' divider beside a restored script");
        window.Keep(); Equal((asks(), K2EditorTree(model.Centre), model.PairRatio), ("", "(pair | editor)", .7), "after Keep: " + window.Notice); Check(!window.Host.File.Text.Contains("editor", StringComparison.Ordinal), "the file has the window's pane: " + window.Host.File.Text);
        model.Close("editor"); Equal(asks(), "", "the script closed after Keep"); window.Arrange(.5); Equal(asks().StartsWith("Layout Solve: ", StringComparison.Ordinal), true, "a change after Keep");
        // The window's pane in the solver's hand is the solver's: dragged, moved by the keys, or its divider.
        foreach (Action<FrameModel> hand in new Action<FrameModel>[] { of => of.Drop("editor", FrameModel.Pair, DropZone.Left), of => of.MoveToEdge("editor", DropZone.Bottom), of => of.Resize(of.Centre, .45) })
        {
            (window, model, asks) = K2EditorOpened(); model.Bring("editor"); hand(model); Equal(asks(), K2EditorSolve, "the hand on the script's pane: " + K2EditorTree(model.Centre));
            // The window shows it again: it stays where the solver put it, and is theirs.
            string put = K2EditorTree(model.Centre); model.Bring("editor"); Equal((K2EditorTree(model.Centre), asks()), (put, K2EditorSolve), "shown again"); model.Close("editor"); Equal(asks(), "", "closed again, nothing is left of it");
        }
        // A pane that the hand closes in the layout that has it of its own is a rearrangement, whoever showed it last. So is a pane dropped on the window's.
        (window, model, asks) = K2EditorOpened(); window.Pick("script"); model.Bring("editor"); model.Close("editor"); Equal(asks(), "Layout Script: panes rearranged", "the editor's pane closed in Script");
        (window, model, asks) = K2EditorOpened(); model.Bring("editor"); model.Drop("canvas", "editor", DropZone.Tab); Equal((K2EditorTree(model.Centre), asks()), ("(pair | editor+canvas)", K2EditorSolve), "a pane dropped on the script's");
        // A log that the solver moved and the window takes away leaves nothing to keep.
        (window, model, asks) = K2EditorOpened(); model.Bring("document:a.m6"); model.Drop("document:a.m6", FrameModel.Pair, DropZone.Bottom); Equal(asks(), K2EditorSolve, "a moved log"); model.Itself(() => model.Close("document:a.m6")); Equal(asks(), "", "a moved log that is gone");
        // The same beside the steps, which stand in every layout: the hand on the log takes the log alone, the hand on the steps' own divider the steps.
        (window, model, asks) = K2EditorOpened(); new SolvingSteps(model).Show(); model.Bring("document:a.m6"); Equal(K2EditorTree(model.Centre), "((pair | document:a.m6) | steps)", "a log beside the steps");
        model.Resize(model.Centre.A!, .45); Equal(asks(), K2EditorSolve, "the log's divider"); model.Itself(() => model.Close("document:a.m6")); Equal((K2EditorTree(model.Centre), asks()), ("(pair | steps)", ""), "the log is gone, and its divider with it");
        model.Bring("document:a.m6"); model.Resize(model.Centre, .7); model.Itself(() => model.Close("document:a.m6")); Equal(asks(), K2EditorSolve, "the steps' divider"); window.Keep(); Equal(asks(), "", "kept: " + window.Notice);
        (window, model, asks) = K2EditorOpened(); new SolvingSteps(model).Show(); model.MoveToEdge(FrameModel.Pair, DropZone.Right); Equal((K2EditorTree(model.Centre), asks()), ("(steps | pair)", K2EditorSolve), "the views moved to the other side of the steps");
        // A layout's file has one arrangement, whoever made it.
        (window, model, asks) = K2EditorOpened(); model.Bring("editor"); Check(LayoutKeeps.ArrangementReason(model.Plain()) == null && LayoutKeeps.ArrangementReason(model.Arranged()) == null && LayoutKeeps.ArrangementReason(model.Store()) != null, "a file with two arrangements is read");
        // The layout history has both: its undo takes back the solver's step and leaves the script the window's.
        (window, model, asks) = K2EditorOpened(); model.Bring("editor"); window.Tracker.Record(); window.Arrange(.7); window.Press(K2C1Undo); Equal((K2EditorTree(model.Centre), asks()), ("(pair | editor)", ""), "the undo of the solver's step"); window.Press(K2C1Redo); Equal(asks(), K2EditorSolve, "its redo");
        // "Save as" takes what is shown, with the script's pane.
        (window, model, asks) = K2EditorOpened(); model.Bring("editor"); window.SaveAs("Mine"); window.Pick("solve"); Equal(K2EditorTree(model.Centre), "(pair | editor)", "the layout that Save as left"); window.Pick("user:Mine"); Equal(K2EditorTree(model.Centre), "(pair | editor)", "the saved layout");
        Equal(asks(), "Layout Mine: new", "a saved layout beside the one it was made of");
    }

    // The window's own parts say so, each in the one way: nobody in the shell opens, shows or takes a pane as if the solver had.
    private static void K2EditorTheWindowSaysWhatIsItsOwn()
    {
        const string project = "renderer/shell/project"; int shown = 0;
        foreach (string file in Directory.GetFiles(Path.Combine(Root, project), "*.cs", SearchOption.AllDirectories).Where(file => !Path.GetRelativePath(Path.Combine(Root, project), file).Split('/', '\\').Any(part => part.StartsWith('.') || part is "obj" or "bin")))
        {
            // What a function of the window's own does (Itself) is its own as a whole.
            string text = string.Join("\n", File.ReadAllText(file).Replace("\r\n", "\n").Split('\n').Where(line => !line.TrimStart().StartsWith("//", StringComparison.Ordinal))); shown += Regex.Matches(text, @"\b[Mm]odel\.(?:Itself|Bring)\(").Count;
            text = Regex.Replace(text, @"[Mm]odel\.Itself\(\(\) =>\n\s*\{.*?\n\s*\}\);", "", RegexOptions.Singleline);
            if (text.Contains("=> frame.Model.Itself(() => Show(frame, set));", StringComparison.Ordinal)) text = Regex.Replace(text, @"\n    private static void Show\(.*?\n    \}\n", "", RegexOptions.Singleline);
            foreach (string line in text.Split('\n')) Check(!Regex.IsMatch(line, @"(?:\b[Ff]rame\.Model|(?<![.\w])model)\.(?:Drop|Activate|Close|MoveToEdge)\(") || line.Contains("odel.Itself(", StringComparison.Ordinal), Path.GetFileName(file) + " changes the layout as if the solver had: " + line.Trim());
        }
        Check(shown >= 6, "the window's own changes are said in " + shown + " places");
        // A pane whose content is gone goes by the window, on the one way there is; and what the frame tells as rearranged is the hand's part.
        string frame = Repo("tools/looklab/app/Chrome/Ui/ChromeFrame.cs"); Check(frame.Contains("if (Model.IsOpen(id)) Model.Itself(() => Model.Close(id));", StringComparison.Ordinal), "RemovePane is the solver's");
        Check(frame.Contains("public bool WorkspaceModified => Model.Arranged() != baseline", StringComparison.Ordinal) && !Regex.IsMatch(frame, @"baseline = Model\.(?!Arranged\(\))"), "the frame measures the window's own part");
    }

    // K2 gap 26b: the check's sentence says for each import which text it uses, and nothing where the script imports nothing.
    private static void K2EditorTheCheckNamesTheTextsOfItsImports()
    {
        static string Line(string answer) { using var read = System.Text.Json.JsonDocument.Parse(answer); return ScriptImports.Line(read.RootElement); }
        string digest = new string('a', 12) + new string('b', 52);
        string Row(string alias, string module, string copy, bool pinned) => $$"""{"alias":"{{alias}}","module":"{{module}}","copy":{{(copy == "" ? "null" : $"\"{copy}\"")}},"digest":{{(copy == "" ? "null" : $"\"{digest}\"")}},"pinned":{{(pinned ? "true" : "false")}}}""";
        Equal(Line("""{"module":"mine","active":null}"""), "", "a script without an import");
        Equal(Line($$"""{"imports":[{{Row("w", "words", "", false)}}]}"""), "; w is the built-in words", "a built-in module");
        Equal(Line($$"""{"imports":[{{Row("w", "words", "words_2", false)}},{{Row("fixed", "words", "", true)}},{{Row("t", "trees", "", false)}}]}"""),
            "; w is your own words_2 (aaaaaaaaaaaa) in the place of words, fixed is the built-in words by its digest, t is the built-in trees", "a copy, a pinned text and a built-in module");
        Check(ScriptImports.In("module m requires [];\nimport w \"words\";\n") && !ScriptImports.In("module m requires [];\n"), "the host is asked for a script that imports, and for no other");
        Equal(ScriptImports.Ask, """{"do":"stands"}""", "the host's question");
        // The puzzle travels with the copies: a script is read for the one that the open solve is at.
        const string identity = """{"puzzle":"jumbling","version":1}""", stands = """{"stands":[{"replaces":"words"}],"version":1}""";
        Equal((ScriptImports.With("", ""), ScriptImports.With("", stands), ScriptImports.With(identity, "")), ("", stands, $$"""{"identity":{{identity}}}"""), "one of the two alone");
        Equal(ScriptImports.With(identity, stands), $$"""{"identity":{{identity}},"stands":[{"replaces":"words"}]}""", "both");
        static string For(string answer) { using var read = System.Text.Json.JsonDocument.Parse(answer); return ScriptImports.For(read.RootElement); }
        Equal((For("""{"puzzle":"full"}"""), For("""{"puzzle":"jumbling"}"""), For("{}")), ("", " for the jumbled puzzle", ""), "the check says for which puzzle");
    }

    // K2 gap 26b, never 1: what was read with one text of a module is not taken for the same script with another.
    private static void K2EditorACopyInUseAsksForAnotherRead()
    {
        TextAsk shipped = K2EditorText("one"), own = shipped with { Modules = "words is words_2" };
        Check(!own.Same(shipped) && !shipped.Same(own) && own.Same(own with { Candidate = true }), "the modules in use are part of what was read");
        var reads = new K2EditorReads(); reads.Checks.Ask(shipped); reads.Go(); reads.Idle();
        Equal(reads.Checks.Take(own).Count, 0, "an answer with the other text of the module");
    }

    // What only Godot runs: read from the source.
    private static void K2EditorTheWindowsOwnPart()
    {
        static string Body(string text, string head) => text.Split(head)[1].Split("\n    }\n")[0];
        static void InOrder(string body, string what, params string[] words)
        {
            int at = 0;
            foreach (string word in words) { int next = body.IndexOf(word, at, StringComparison.Ordinal); Check(next >= 0, $"{what}: no \"{word}\" in its place"); at = next + word.Length; }
        }
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs"), adapter = Repo("renderer/shell/project/ShellAdapters.Editor.cs"), documents = Repo("renderer/shell/project/D02/ShellDocuments.cs"), shell = Repo("renderer/shell/project/Shell.cs");
        // Never 6: the library reads a text in one place, which the worker calls.
        Equal(Regex.Matches(panel, @"_library\.(SetText|Diagnose|Check|Complete)\(").Count, 4, "a call of the library beside the worker's"); string read = Body(panel, "private TextFound Read(IntPtr editor, TextAsk ask)");
        foreach (string call in new[] { "_library.SetText(", "_library.Diagnose(", "_library.Check(", "_library.Complete(" }) Check(read.Contains(call, StringComparison.Ordinal), "the worker does not have " + call);
        Check(!Regex.IsMatch(read, @"Context\.|_code|_status|Say\("), "the worker touches the window or the host");
        // The editor is in every frame now, and its question for a run's end routes each waiting key in the frame's own thread (m6h_program_result,
        // ShellHost::turns): it is asked only while no key is on its way, so a turn never holds a frame.
        InOrder(Body(panel, "public void OnFrame("), "a run's end is asked for between the keys", "Sync();", "Take();", "if (Away)", "return;", "Pump();");
        // Never 2: the library read the bytes whose digest the host knows, or the read fails.
        InOrder(read, "the bytes that are read", "_library.SetText(editor, ask.Text)", "!= ask.Digest", "throw", "_library.SetAuthor(editor, ", "_library.Diagnose(editor)", "_library.Check(editor)");
        InOrder(Body(panel, "private void Activate()"), "an activation is of the shown text", "SyncNow();", "_press.Step(", "ask, _checked?.Of, _checks.Busy)", "step != ActivateStep.Switch", "return;", "Switch(_editor, ");
        // The puzzle of the open solve goes with each text, and a crossing has the text read again and drops the candidate for the other puzzle.
        InOrder(Body(panel, "private void Sync("), "the puzzle of a text", "GetProperty(\"identity\").GetRawText()", "ScriptImports.With(puzzle, stands)", "ask.Same(_ask)");
        InOrder(panel, "a crossing", "Lifecycle.ModeChanged += Crossed;", "private void Crossed(string? was, string? now) => (_dirty, _checked) = (true, null);", "Lifecycle.ModeChanged -= Crossed;");
        InOrder(Body(panel, "private void Pump()"), "a result of another text", "Shown(run, result);", "GetProperty(\"source\").GetString() != _document", "not the text that is shown");
        InOrder(Body(panel, "public void Dispose()"), "the library goes last", "_checks?.End();", "_library.Destroy(");
        // Never 3: a rebuild of the frame takes the field out and puts it back. Nobody hears of it, and the keys are the field's again before the next one comes.
        InOrder(panel, "the field's focus", "_code.TreeExiting +=", "_code.HasFocus()", "Callable.From(Return).CallDeferred();"); InOrder(Body(panel, "private void Return()"), "the way back", "IsVisibleInTree()", "GuiGetFocusOwner() == null", "_code.GrabFocus();", "Focus(false);");
        // Never 1: the body is made once and only its owner frees it.
        Equal(Regex.Matches(adapter, @"\.AddPane\(|QueueFree\(|new CodeEdit").Count, 0, "the adapter makes or frees a field"); Check(Body(documents, "private static bool DropClosed(").Contains("Shown.Where(", StringComparison.Ordinal) && Body(documents, "private static void ShowActive(").Contains("EditorPlace.Pane", StringComparison.Ordinal), "the editor's pane goes with a script");
        // Never 4: one question decides where the editor stands, and nobody else makes one.
        Equal(Regex.Matches(shell + adapter + documents, @"new (?:Editor\.)?EditorPanel\(").Count, 1, "the editor is made in more than one place"); InOrder(adapter, "where it stands", "EditorPlace.Of(", "ShellChrome.SampleOn", "EditorStand.None", "new EditorPanel(");
    }
}
