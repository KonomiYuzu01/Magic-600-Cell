using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell;

// K2, run 1 of the solver agent: its plain faults with files, the finder and the documents (F1, F10, F11, F14, F23, F24, F28). What only a
// real window shows is not here. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2FaultsATests() => new Action[]
    {
        K2FaultsThePathIsTypedInTheRowsLine, K2FaultsEnterTakesThePathOfItsOwnRow, K2FaultsAnExportNeverReplacesAFileUnasked, K2FaultsATypedSaveAsksOverAFile, K2FaultsEveryRowTakesATypedPath, K2FaultsEveryCallerAsksInOnePlace, K2FaultsResearchTakesATypedPath, K2FaultsATypedImportOpensItsFile, K2FaultsNobodyRunsScriptsInTheFinder, K2FaultsACapIsNamedInOneLine,
        K2FaultsTheActiveTabStaysInView, K2FaultsAnUnsavedDocumentAsksBeforeItCloses, K2FaultsDiscardDropsOnlyWhatItNamed, K2FaultsASolveFromElsewhereHasAWayBack, K2FaultsANewerFileMarksTheTab,
    }.Select(run => (run.Method.Name, run));

    private static TypedPath K2FaultsLine(FileQuestion question, string? folder = null, Action<IReadOnlyList<string>>? chosen = null, string row = K2Open) => new(row, question, chosen ?? (_ => { }), folder);

    // F1: what is typed after the row's id is its path, whatever is in it, and the words name what works.
    private static void K2FaultsThePathIsTypedInTheRowsLine()
    {
        using var world = new TestFolder(); string files = Directory.CreateDirectory(Path.Combine(world.Path, "files", "two words")).Parent!.FullName; File.WriteAllText(Path.Combine(files, "two words", "a (1).6cs"), "x");
        var open = new FileQuestion(FileAsk.Open, "Open", null, new FileKind("Logs and scripts", ".c600log", ".6cs")); TypedPath line = K2FaultsLine(open, files);
        Equal(line.Line, "> file.document.open "); Equal(line.Words, "Type the path of the file, as in files/name.c600log, then Enter.");
        foreach (var (text, of) in new (string, string?)[] { (line.Line, ""), ("> file.document.open", ""), ("> file.document.open files/two words/a (1).6cs", "files/two words/a (1).6cs"), ("> file.document.opened", null), ("> file.document.save_as x", null), ("open document x", null), ("", null) }) Equal(line.Of(text), of, text);
        string there = Path.Combine(files, "two words", "a (1).6cs"); foreach (string typed in new[] { "files/two words/a (1).6cs", "two words/a (1).6cs", "\"files/two words/a (1).6cs\"" }) Equal(line.Read(typed), (there, null), typed);
        Equal(line.Read(""), (null, "give a path")); Equal(line.Read("files/b.6cs"), (null, "not found")); foreach (string bad in new[] { there, "../b.6cs", "files/../../b.6cs" }) Check(line.Read(bad) is { Path: null, Why: not null }, "a path outside the folder: " + bad);
        // Without a unit's folder the path is a full one.
        line = K2FaultsLine(open); Equal(line.Words, "Type the full path of the file, then Enter."); Equal(line.Read(there), (there, null)); Equal(line.Read("a.6cs"), (null, "give a full path"));
        // A new file gets the ending of its kind, and a folder is asked for as one.
        string? taken = null; line = K2FaultsLine(new FileQuestion(FileAsk.Save, "Save", "plan.6cs", new FileKind("Scripts", ".6cs")), files, paths => taken = paths.Single(), K2SaveAs); Equal(line.Words, "Type the path of the file, as in files/plan.6cs, then Enter.");
        line.Take(line.Read("files/new").Path!); Equal(taken, Path.Combine(files, "new.6cs")); Equal(K2FaultsLine(new FileQuestion(FileAsk.Folder, "Solve folder"), files, row: SessionLifecycle.Resume).Words, "Type the path of the folder, as in files/name, then Enter.");
    }

    // F1 and F10: each row of files that asks for one runs with the path typed in its place, in a unit and elsewhere.
    private static void K2FaultsEveryRowTakesATypedPath()
    {
        using var world = new TestFolder(); string files = Directory.CreateDirectory(Path.Combine(world.Path, "files")).FullName; string? before = SessionServices.StartFolder;
        foreach (bool unit in new[] { true, false })
        {
            SessionServices.StartFolder = unit ? files : null;
            try
            {
                K2P3Host Asked(string row, string typed, string? argument = null)
                {
                    var host = new K2P3Host(); foreach (var (name, text) in new[] { ("a b (1).6cs", "one"), ("m.c600log", "a good log") }) { host.File(name, text, files); File.WriteAllText(Path.Combine(files, name), text); }
                    if (row == K2SaveAs) host.Run("file.document.new", "script");
                    if (argument != null) host.Show("session");
                    var none = new FileChoice((_, _, _) => FileChoice.NoDialog); var (question, chosen) = host.Services.Choose(row, argument, "Title") ?? throw new Exception(row + " asks for no file");
                    Equal(none.Ask(question, _ => { }), FileChoice.NoDialog); var line = new TypedPath(row, question, paths => chosen(paths[0]), SessionServices.StartFolder, SessionServices.Typed);
                    var (path, why) = line.Read(unit ? "files/" + typed : Path.Combine(files, typed)); Equal(why, null, row + " refuses " + typed); line.Take(path!); return host;
                }
                Equal(Asked(K2Open, "a b (1).6cs").Set.Active.Name, "a b (1).6cs", "Open document");
                var saved = Asked(K2SaveAs, "new plan"); Equal(saved.Disk.ContainsKey(Path.Combine(files, "new plan.6cs")), true, "Save as"); saved = Asked(K2SaveAs, "left", "untitled-1:"); Equal(saved.Doc("untitled-1").Path, "files/left.6cs", "Save as of a document that the row names");
                Check(Asked(K2Export, "out").Sent[^1].Contains("\"destination\":\"files/out.c600log\"", StringComparison.Ordinal), "Export"); Equal(Asked(K2Import, "m.c600log").Sent[^1], """file.log.check {"file":"files/m.c600log"}""", "Import");
            }
            finally { SessionServices.StartFolder = before; }
        }
    }

    // F1: whoever asks for a file asks through the one call that has the line, and the palette holds that line by itself.
    private static void K2FaultsEveryCallerAsksInOnePlace()
    {
        string shell = Path.Combine(Root, "renderer/shell/project"); int asks = 0;
        foreach (string file in Directory.GetFiles(shell, "*.cs", SearchOption.AllDirectories).Where(file => !System.Text.RegularExpressions.Regex.IsMatch(file, @"[\\/](obj|bin|\.godot)[\\/]")))
        {
            string text = File.ReadAllText(file); if (Path.GetFileName(file) != "FileDialogs.cs") Check(!text.Contains("Files.Ask(", StringComparison.Ordinal), Path.GetFileName(file) + " asks for a file where no dialog may show");
            asks += text.Split("FileDialogs.Ask(").Length - 1;
        }
        Equal(asks, 6, "the callers: documents, solves, record, research, the box and a package"); Check(Repo("renderer/shell/project/FileDialogs.cs").Contains("?.Open(new TypedPath(row, question, chosen, SessionServices.StartFolder, resolve))", StringComparison.Ordinal), "the palette is not asked");
    }

    // F1: Enter on the row's own line takes its path once. On another line, after Esc or after a new opening it takes none.
    private static void K2FaultsEnterTakesThePathOfItsOwnRow()
    {
        using var world = new TestFolder(); string files = Directory.CreateDirectory(Path.Combine(world.Path, "files")).FullName, there = Path.Combine(files, "a (1).6cs"); File.WriteAllText(there, "x");
        CommandRegistry registry = CommandRegistry.FromTable(Repo("docs/progress/1.0/command-table.json")); var model = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (_, _) => "a press alone runs it") { Forms = LiveArguments.Form };
        var taken = new List<string>(); TypedPath asks = K2FaultsLine(new FileQuestion(FileAsk.Open, "Open"), files, paths => taken.AddRange(paths));
        Equal(model.Enter(asks.Line + "files/a (1).6cs"), null, "a path is taken that nobody asked for"); model.Ask(asks);
        // The right row, with nothing, with a file that is not there, and with its path.
        Equal(model.Find(asks.Line).Select(row => (row.Command, row.Unavailable)).Single(), (K2Open, (string?)null)); Equal(model.Enter(asks.Line), (null, model.Label(K2Open) + ": give a path")); Equal(model.Enter(asks.Line + "files/b.6cs"), (null, model.Label(K2Open) + ": not found")); Equal(taken.Count, 0);
        var (does, why) = model.Enter(asks.Line + "files/a (1).6cs")!.Value; Equal((why, taken.Count), (null, 0), "the path is used while the palette is open"); model.Ask(null); does!(); Sequence(taken, new[] { there });
        // Another row's line, an empty one and a search are not its own, and Find goes on as ever.
        model.Ask(asks); foreach (string line in new[] { "> file.document.save_as files/a (1).6cs", "", ">", "files/a (1).6cs", "open document" }) { Equal(model.Enter(line), null, line); Check(!model.Waits(line), line); }
        Equal(model.Find("> file.document.save_as files/x.6cs").Single().Command, K2SaveAs); Check(model.Waits(asks.Line), "a look at another row ends the question");
        // Esc, or the palette opened anew: the line is an ordinary one again.
        model.Ask(null); Equal(model.Enter(asks.Line + "files/a (1).6cs"), null, "the path is taken after the end"); Equal(taken.Count, 1);
    }

    // The read of FA: a research export asks before it writes over a file, and nothing goes to the host before the yes.
    private static void K2FaultsAnExportNeverReplacesAFileUnasked()
    {
        using var dir = new TestFolder(); string files = Path.Combine(dir.Path, "files"), there = Path.Combine(files, "kept.zip"); Directory.CreateDirectory(Path.Combine(files, "check")); File.WriteAllText(there, "mine");
        foreach (string row in new[] { ResearchRows.Save, ResearchRows.ExportObligation })
        {
            var window = new ResearchWindow(); var desk = window.Desk; (desk.UnitMode, desk.UnitRoot) = (true, files); Check(desk.OpenTyped("files/check"), "unit open"); window.Step();
            var asked = new List<(string Words, Action Yes)>(); desk.Replaces = (words, yes) => asked.Add((words, yes)); int Exports() { window.Step(); return window.Host.Sent.Count(one => one.Row == row); }
            var line = new TypedPath(row, new FileQuestion(FileAsk.Save, "Save"), paths => desk.Export(row, ResearchR01, paths[0]), files, desk.PathOf); void Types(string path) { var (file, why) = line.Read(path); Equal(why, null, path); line.Take(file!); }
            Types("files/kept.zip"); Equal((asked.Count, Exports(), window.Host.Calls.Any(call => call.Contains("out/kept.zip")), File.ReadAllText(there)), (1, 0, false, "mine"), row + " writes over a file unasked"); Equal(asked[0].Words, "kept.zip is there already.");
            asked[0].Yes(); Equal(Exports(), 1, "a yes writes nothing"); Types("files/new.zip"); Equal((asked.Count, Exports()), (1, 2), "a new file is asked about");
            // A yes for a research that is closed by then, and a window that can ask nobody, write nothing.
            Types("files/kept.zip"); desk.Close(); window.Step(); asked[1].Yes(); Equal(Exports(), 2, "a yes goes to another research"); Check(desk.OpenTyped("files/check"), "unit open"); window.Step(); asked[1].Yes(); Equal(Exports(), 2, "a yes goes to another research");
            desk.Replaces = null; Types("files/kept.zip"); Equal((Exports(), window.Said[^1]), (2, "Research: kept.zip is there already.")); Equal(File.ReadAllText(there), "mine");
        }
        K2P4InOrder(Repo("renderer/shell/project/ResearchLive.cs"), "the question", "Replaces = ", "ShellAdapters.Services.Asks(", "QuestionSheet.Replace,", "QuestionSheet.ReplaceWord, QuestionSheet.StayWord");
    }

    // The same for the other rows that write: the host has the file, says so, and the window asks. A yes writes it.
    private static void K2FaultsATypedSaveAsksOverAFile()
    {
        using var world = new TestFolder(); string files = Directory.CreateDirectory(Path.Combine(world.Path, "files")).FullName; string? before = SessionServices.StartFolder; SessionServices.StartFolder = files;
        try
        {
            foreach (var (row, name) in new[] { (K2SaveAs, "kept.6cs"), (K2Export, "kept.c600log") })
            {
                var host = new K2P3Host(); string there = host.File(name, "mine", files); if (row == K2SaveAs) host.Run("file.document.new", "script"); var (question, chosen) = host.Services.Choose(row, null, "Title")!.Value;
                var line = new TypedPath(row, question, paths => chosen(paths[0]), files, SessionServices.Typed); line.Take(line.Read("files/kept").Path!); for (ulong job = 1; job < 4 && !host.Services.Asks; job++) { host.Finish(job); host.Services.Settle(); }
                Equal((host.Services.Asks, host.Disk[there]), (true, "mine"), row + " writes over a file unasked"); Replacing file = host.Services.TakeQuestion()!; Equal(file.Words, "files/" + name + " is there already.");
                Equal(host.Disk[there], "mine"); int sent = host.Sent.Count; host.Services.Replace(file, UserEvent.Click("replace file")); Equal(host.Sent.Count, sent + 1, "a yes writes nothing");
            }
        }
        finally { SessionServices.StartFolder = before; }
    }

    // F1: a research file may be typed as the folder's list shows it, and a new one never takes the name of a listed one.
    private static void K2FaultsResearchTakesATypedPath()
    {
        using var dir = new TestFolder(); string files = Path.Combine(dir.Path, "files"); Directory.CreateDirectory(Path.Combine(files, "check", "deep")); File.WriteAllText(Path.Combine(files, "check", "deep", "R01.json"), "{}");
        var window = new ResearchWindow(); (window.Desk.UnitMode, window.Desk.UnitRoot) = (true, files); Check(window.Desk.OpenTyped("files/check"), "unit open"); window.Step();
        Equal(window.Desk.PathOf("R01.json", true), (Path.Combine(files, "check", "deep", "R01.json"), null)); Equal(window.Desk.PathOf("files/R01.json", false), (Path.Combine(files, "R01.json"), null)); Equal(window.Desk.PathOf("R01.json", false).Path, Path.Combine(files, "R01.json"), "an export goes over a listed file");
        foreach (ChromeCommand row in ResearchDesk.WindowRows) Check(row.Help.Contains("> " + row.Id, StringComparison.Ordinal), "the help names no line that works: " + row.Help);
    }

    // F1: a path after an import's row does what the dialog's answer does. A word that is no path is refused as before.
    private static void K2FaultsATypedImportOpensItsFile()
    {
        var host = K2Left(); string log = host.File("a (1) b.c600log", "a good log");
        Equal(host.Run(K2Import, log), null, "a typed log"); Equal((host.Set.Active.Name, host.Sent[^1]), ("a (1) b.c600log", """file.log.check {"file":"solves/a (1) b.c600log"}"""), "the log is not opened and checked");
        host.Finish(1); Check(host.Services.Question.AskingOf(host.Set.Active) && host.Rows(K2Import) == 0, "nobody asked the solver");
        Equal(K2Left().Run(K2Import, "yes"), LogImport.Words); Equal(K2Left().Run(MacroFiles.ImportRow, "yes"), LogImport.Words);
        string macros = Path.Combine(K2P3Folder, "m" + MacroFiles.Extension); host = K2Left(); Equal(host.Services.Reason(MacroFiles.ImportRow, macros), host.Services.Reason(MacroFiles.CheckRow, macros), "a typed macro set is refused as a word");
    }

    // F23: where no part of the window runs scripts, a typed call with a bracket is its row, and any other line stays with the reason.
    private static void K2FaultsNobodyRunsScriptsInTheFinder()
    {
        string palette = Repo("tools/looklab/app/Chrome/Ui/CommandPalette.cs"); Check(palette.Contains("TypedLine != null", StringComparison.Ordinal) && palette.Contains("if (!scripts) return Refuse(NoScripts);", StringComparison.Ordinal), "a line with a bracket goes to nobody and the finder closes");
        PaletteModel model = D03RunFixPalette(true);
        foreach (var (line, calls) in new[] { ("file.document.save_as(\"files/plan.6cs\")", true), ("session.undo();", true), ("session.undo()", true), ("let x = f(1)", false), ("file.document.opened(\"a\")", false), ("file.document.save_as(\"a", false) })
        {
            Equal(model.Calls(line), calls, line); if (calls) Equal(model.Find("> " + line).Count, 1, "the row of " + line);
        }
    }

    // F28: "Name a cap C248" is a line of the live window, as it is one of the sample's.
    private static void K2FaultsACapIsNamedInOneLine()
    {
        ArgumentForm form = LiveArguments.Form("jumble.cap.name") ?? throw new Exception("the live row has no form"); Check(!form.Needed, "without a cap the row opens its list");
        CommandRegistry registry = CommandRegistry.FromTable(Repo("docs/progress/1.0/command-table.json")); registry.AddRows(Read("data/design/command-rows-d02.json"));
        var model = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (_, _) => null) { Forms = LiveArguments.Form };
        foreach (string text in new[] { model.Label("jumble.cap.name") + " C248", "jumble.cap.name C248", "> jumble.cap.name C248" }) Equal(model.Find(text).Select(row => (row.Command, row.Argument)).Single(), ("jumble.cap.name", (string?)"C248"), text);
    }

    // F24: the session and the active document have a tab in every strip, and the other tabs get what is left.
    private static void K2FaultsTheActiveTabStaysInView()
    {
        float[] tabs = { 100, 80, 80, 80, 80 };
        int[] Shown(int active, float width)
        {
            float?[] strip = DocumentSet.Strip(tabs, active, width, 4, 44); int[] shown = Enumerable.Range(0, tabs.Length).Where(at => strip[at] != null).ToArray(); bool all = shown.Length == tabs.Length;
            Check(strip.Sum(one => one ?? 0) + 4 * (shown.Length - 1) + (all ? 0 : 44) <= width + .01f, $"the strip of {width} is too narrow for tab {active}"); return shown;
        }
        Sequence(Shown(4, 436), new[] { 0, 1, 2, 3, 4 }, "every tab fits"); Sequence(Shown(0, 320), new[] { 0, 1, 2 }); Sequence(Shown(2, 320), new[] { 0, 1, 2 });
        Sequence(Shown(4, 320), new[] { 0, 1, 4 }, "the active tab is behind More"); Sequence(Shown(3, 250), new[] { 0, 3 }); Sequence(Shown(0, 60), new[] { 0 });
        float?[] narrow = DocumentSet.Strip(tabs, 4, 150, 4, 44); Check(narrow[0] > 25 && narrow[4] > 60, "a narrow strip leaves no room for one of the two: " + string.Join(" ", narrow)); Sequence(Shown(-1, 60), new[] { 0 }, "no active tab");
        string row = Repo("tools/looklab/app/Chrome/Ui/DocumentTabs.cs"); Check(row.Contains("DocumentSet.Strip(", StringComparison.Ordinal) && row.Contains(".Where(document => every || !tabbed.Contains(document))", StringComparison.Ordinal), "the row shows other tabs, or lists others behind More");
    }

    // F24: the solver who closes an unsaved document is asked, and a program is refused as before.
    private static void K2FaultsAnUnsavedDocumentAsksBeforeItCloses()
    {
        var (host, box) = K2P3Script(); const string a = "solves/a.6cs"; string? Asks(string? argument) => host.Services.Closing(K2FaultsClose, argument)?.Id;
        Equal(Asks(null), null, "a saved document asks"); box.Type("two", false); Equal((Asks(null), Asks(a), host.Services.Closing("file.document.save", null)), (a, a, null), "what was typed last goes without a question");
        Equal((Asks("discard"), Asks(a + ":discard"), Asks("session"), Asks("gone.6cs")), (null, null, null, null)); host.Show("session"); Equal((Asks(null), Asks(a)), (null, a), "the session asks, or a document that the row names does not");
        host.Services.Run(K2FaultsClose, a, null); Equal((host.Tabs, host.Said[^1]), ("Session, a.6cs*", "refused: unsaved changes \u00b7 save or discard before closing"), "a program closes it");
        host.Run(K2FaultsClose, a + ":discard"); Equal(host.Tabs, "Session");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Services.cs");
        K2P4InOrder(adapter, "a close", "|| services.Closing(command, argument) != null ? null : services.Reason(command, argument)", "asked != null && services.Closing(command, argument) is { } text", "Ask(seat, QuestionSheet.Drop,", "new(QuestionSheet.DropWord,", "QuestionSheet.KeepWord");
    }
    private const string K2FaultsClose = "file.document.close";
    private static readonly (string, string) K2FaultsCloseA = (K2FaultsClose, """{"document":"solves/a.6cs","discard":true}""");

    // F24: Discard drops the text that the question named and no other one.
    private static void K2FaultsDiscardDropsOnlyWhatItNamed()
    {
        const string a = "solves/a.6cs"; var press = UserEvent.Click("close in a question");
        (K2P3Host, K2P3Box, HeldDocument) Asked() { var (host, box) = K2P3Script(); box.Type("two", false); return (host, box, host.Services.Closing(K2FaultsClose, null)!); }
        var (host, box, text) = Asked(); Equal(host.Services.Drop(text, press), null); Equal((host.Tabs, host.Disk[K2P3Path("a.6cs")]), ("Session", "one"), "the text that was named stays, or is written");
        // The text changed while the question stood: the newer one stays, and a yes to it drops that one.
        (host, box, text) = Asked(); box.Type("three", false); HeldDocument? now = host.Services.Drop(text, press); Equal((now?.Id, now?.Text, host.Texts), (a, "three", "three"), "a text that the question did not name is dropped");
        Equal(host.Services.Drop(now!, press), null); Equal(host.Tabs, "Session");
        // Saved meanwhile: nothing is lost, and it closes. Closed and opened again with another text: that one stays.
        (host, box, text) = Asked(); host.Run("file.document.save", a); Equal(host.Services.Drop(text, press), null); Equal((host.Tabs, host.Disk[K2P3Path("a.6cs")]), ("Session", "two"));
        (host, box, text) = Asked(); host.Elsewhere(K2FaultsCloseA, K2P3OpenA); host.Show(a); box.Type("other", false); Equal(host.Services.Drop(text, press)?.Text, "other", "the document that took the name is closed"); Equal(host.Tabs, "Session, a.6cs*");
        // Gone meanwhile: the row says so, and the document shown now stays.
        (host, box, text) = Asked(); host.Run("file.document.new", "script"); host.Elsewhere(K2FaultsCloseA); host.Services.Drop(text, press); Equal((host.Tabs, host.Said[^1]), ("Session, Untitled script 1*", "refused: no open document `" + a + "`"));
    }

    // F14: a solve from another folder has its row in the list for as long as the program runs, and a new solve says where the last one is.
    private static void K2FaultsASolveFromElsewhereHasAWayBack()
    {
        const string one = @"D:\kept\one", two = @"E:\two"; var list = new SolveFolders(); list.Stands(K2SolvesRoot + "a"); list.Stands(one); list.Stands(K2SolvesRoot + "b"); list.Stands(two); list.Stands(null); list.Stands(K2SolvesRoot + "a");
        list.Look(); Sequence(list.Elsewhere, Array.Empty<string>(), "a solve is called one from elsewhere before the list is read"); list.Take(K2SolvesPage(list, 9, K2SolvesEntry("c")));
        Sequence(list.Elsewhere, new[] { two, one }, "the solves from other folders"); list.Look(); Sequence(list.Elsewhere, new[] { two, one }, "a look forgets them");
        list.Stands(one); Sequence(list.Elsewhere, new[] { two }, "the open solve has a way back to itself"); list.Stands(two); Sequence(list.Elsewhere, new[] { one }); Equal((list.Pick(list.Elsewhere[0]), list.Folder("one")), ("one", one));
        string panel = Repo("tools/looklab/app/Chrome/Ui/SolveListPanel.cs"); K2P4InOrder(panel, "the list", "column.AddChild(solves)", "column.AddChild(elsewhereTitle)", "column.AddChild(elsewhere)", "column.AddChild(copiesTitle)");
        Check(panel.Contains("Safe.Raise(Chosen, list.Pick(folder))", StringComparison.Ordinal), "a row of another folder opens nothing");
        (_, SessionLifecycle life) = K2P2Open(); life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter"));
        Equal(life.Question!.Lines[^1], K2FaultsKept(life), "a new solve says nothing of the open one");
    }
    private static string K2FaultsKept(SessionLifecycle life) => $"The open solve stays as it is. {life.Label(SessionLifecycle.Resume)} opens it again from {life.Open.Folder}.";

    // F11: a document whose file has a newer text carries the mark, and its tab's tip says so. No other trouble with its file does.
    private static void K2FaultsANewerFileMarksTheTab()
    {
        DocumentSet set = SessionServices.Documents(); HeldDocument held = new("a.6cs", DocumentKind.Script, "a.6cs", "text", "0", true) { Place = "changed" };
        set.Hold(held); Document doc = set.Documents.Single(one => one.Id == "a.6cs"); Check(doc.DiskChanged, "no mark"); Check(doc.Signature(null, false).Tip.Contains("its file changed on disk", StringComparison.Ordinal), "the tip does not say it");
        foreach (string? place in new[] { null, "folder", "file", "held" }) { set.Hold(held with { Place = place }); Check(!doc.DiskChanged, "a mark for " + (place ?? "nothing")); }
        Check(Repo("tools/looklab/app/Chrome/Ui/DocumentTabs.cs").Contains("if (document.DiskChanged)", StringComparison.Ordinal), "the tab does not show it");
    }
}
