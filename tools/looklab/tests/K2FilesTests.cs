using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 P4-30: opening and saving files as a person does. A row of files without a file asks the system's file dialog (FileChoice),
// a document has its file again after a restart, and one that has not says why. The rules are run against K2P3Host.cs; the host's
// own half is rust/c600-session/tests/recovery.rs. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2FilesTests() => new Action[]
    {
        K2FilesARowWithoutAFileAsksForOne, K2FilesACancelDoesNothing, K2FilesOneDialogStands, K2FilesTheAnswerIsForWhatAskedForIt,
        K2FilesOnlyTheNamedFileIsWritten, K2FilesAnImportOpensItsLog, K2FilesADocumentKeepsItsFile, K2FilesAFolderThatIsGoneIsSaid,
        K2FilesAFileThatChangedOutsideStays, K2FilesAnotherWindowsTextStays, K2FilesTheImportSaysWhatIsTrue, K2FilesNoPathIsShownOrSent,
        K2FilesTheWindowHasOneDialog, K2FilesSavedMeansInItsFile, K2FilesTheWindowGoesAfterItsDialog, K2FilesADialogThatDoesNotAnswerKeepsNoWindow,
        K2FilesEveryWayOutWaitsForTheDialog, K2FilesTheIconIsTheOneDrawnForTheSize,
    }.Select(run => (run.Method.Name, run));

    // Windows asks for a size by the screen's scale (100 %: 16 and 32; 125 %: 20 and 40), and each was drawn for itself.
    private static void K2FilesTheIconIsTheOneDrawnForTheSize()
    {
        byte[] file = File.ReadAllBytes(Path.Combine(Root, "renderer/shell/project/icon/magic600.ico"));
        int Width(int size)
        {
            byte[] picture = file[IconFile.For(file, size)!.Value];
            bool png = picture[0] == 0x89;
            return png ? (picture[18] << 8) | picture[19] : BitConverter.ToInt32(picture, 4);
        }
        foreach ((int asked, int given) in new[] { (16, 16), (20, 20), (28, 32), (32, 32), (40, 40), (48, 48), (60, 64), (96, 128), (256, 256), (400, 256) }) Equal(Width(asked), given);
        Check(IconFile.For([], 32) == null && IconFile.For(file.AsSpan(0, 40), 32) == null && IconFile.For(new byte[64], 32) == null, "a file that is no icon file, or a cut one, gives no picture");
    }

    private const string K2Open = "file.document.open", K2SaveAs = "file.document.save_as", K2Save = "file.document.save", K2Export = "file.log.export", K2Import = "file.log.import";

    // The program ends as it is and starts again, with the files as they are then (files) and without the folders that are gone.
    private static K2P3Host K2Restart(K2P3Host before, Action<K2P3Disk>? files = null, params string[] gone) => new(log: before.Texted, places: before.Places(), gone: gone, files: disk =>
    {
        foreach (var (path, bytes) in before.Disk.Raw) disk.Raw[path] = bytes;
        files?.Invoke(disk);
    });
    // A script of a file, at that text of it, was left open.
    private static K2P3Host K2Left(string text = "one") { var host = new K2P3Host(); host.Opened("a.6cs", text); return host; }
    private static Document K2Script(K2P3Host host) => host.Set.Documents.Single(document => document.Kind == DocumentKind.Script);

    // Wanted 1: the four rows are available without a file, and the dialog asks for it. A typed one works as before.
    private static void K2FilesARowWithoutAFileAsksForOne()
    {
        var host = K2Left(); string log = host.File("m.c600log", "a good log");
        foreach (string row in new[] { K2Open, K2SaveAs, K2Export, K2Import }) Equal(host.Services.Reason(row, null), null, row + " is unavailable in the search");
        Equal(host.Picks(K2Open), null); Equal((host.Dialog!.Ask, host.Dialog.Title, host.Dialog.Name), (FileAsk.Open, K2P3Registry.Value.Commands[K2Open].Label, null), "what Open document asks");
        Sequence(host.Dialog.Kinds.Single().Endings, new[] { ".c600log", ".6cs" }, "what Open document offers");
        host.Picked(log); Equal((host.Set.Active.Name, host.Said.Contains("opened m.c600log")), ("m.c600log", true), "the file chosen is not shown"); host.Finish(1);
        host.Show("solves/a.6cs"); Equal(host.Picks(K2SaveAs), null); Equal((host.Dialog!.Ask, host.Dialog.Name, host.Dialog.Kinds.Single().Endings.Single()), (FileAsk.Save, "a.6cs", ".6cs"), "what Save as asks");
        host.Picked(K2P3Path("b.6cs")); Equal((host.Disk[K2P3Path("b.6cs")], host.Doc("solves/a.6cs").Path, host.Said[^1]), ("one", "solves/b.6cs", "saved b.6cs"), "Save as");
        Equal(host.Picks(K2Export), null); Equal((host.Dialog!.Ask, host.Dialog.Name, string.Join(" ", host.Dialog.Kinds.Select(kind => kind.Endings.Single()))), (FileAsk.Save, "session.c600log", ".c600log .c600.json"), "what Export asks");
        host.Picked(K2P3Path("old"), 1); Equal(host.Sent[^1], """file.log.export {"history":"session","format":"c600","destination":"solves/old.c600.json"}""", "the kind chosen gives the ending"); host.Finish(2);
        host.Run("file.document.new", "script"); host.Picks(K2SaveAs); Equal(host.Dialog!.Name, "Untitled script 1.6cs", "the name of a script that has no file"); host.Picked(null);
        host.Show("session"); host.Picks(K2SaveAs); Equal((host.Dialog!.Name, host.Dialog.Kinds.Single().Endings.Single()), ("session.c600log", ".c600log"), "the session's own log"); host.Picked(null);
        // Save as from the question about leaving names its document, whatever is shown.
        Equal(host.Picks(K2SaveAs, "untitled-1:"), null); host.Picked(K2P3Path("left.6cs")); Equal((host.Doc("untitled-1").Path, host.Set.Active.Id), ("solves/left.6cs", "session"), "a document that the row names");
        // A typed file asks nothing, and a program that names none gets a reason and no dialog.
        int dialogs = host.Dialogs; Equal(host.Picks(K2Open, "solves/m.c600log"), null); Equal((host.Dialogs, host.Set.Active.Name), (dialogs, "m.c600log"), "a typed file");
        host.Services.Run(K2Open, null, null); Equal((host.Dialogs, host.Said[^1]), (dialogs, "refused: give a path"), "a program's row");
        // The next dialog starts where the last file was, and that folder is kept.
        string? kept = null; Action<IReadOnlyList<string>, int>? take = null; var starts = new List<string?>();
        var choice = new FileChoice((_, folder, answer) => { starts.Add(folder); take = answer; return null; }, K2P3Other, folder => kept = folder); var ask = new FileQuestion(FileAsk.Open, "Open");
        choice.Ask(ask, _ => { }); take!(new[] { K2P3Path("a.6cs") }, 0); Equal(kept, K2P3Folder, "the folder is not kept"); choice.Ask(ask, _ => { }); Sequence(starts, new string?[] { K2P3Other, K2P3Folder }, "where the dialogs start");
    }

    // Never 1: a dialog that was cancelled reads, writes, closes and says nothing.
    private static void K2FilesACancelDoesNothing()
    {
        var host = K2Left(); host.Put("solves/a.6cs", "typed"); string before = host.Picture; int said = host.Said.Count, sent = host.Sent.Count;
        foreach (string row in new[] { K2Open, K2SaveAs, K2Export, K2Import }) { Equal(host.Picks(row), null, row); host.Picked(null); Equal((host.Picture, host.Said.Count, host.Sent.Count, host.Asks()), (before, said, sent, null), row + " cancelled"); }
    }

    // Never 4: the window goes on while a dialog stands, and no second one opens over it. An answer counts once.
    private static void K2FilesOneDialogStands()
    {
        var host = K2Left(); host.File("b.6cs", "b"); host.Picks(K2Open);
        foreach (string row in new[] { K2Open, K2SaveAs, K2Export, K2Import }) Equal((host.Picks(row), host.Dialogs), (FileChoice.Standing, 1), row + " over a dialog");
        Equal(host.Run("file.document.new", "script"), null, "the window stands still"); Equal(host.Set.Active.Id, "untitled-1");
        host.Picked(K2P3Path("b.6cs")); int sent = host.Sent.Count; host.Picked(K2P3Path("a.6cs")); Equal((host.Set.Active.Name, host.Sent.Count), ("b.6cs", sent), "one dialog answered twice");
        Equal((host.Picks(K2Open), host.Dialogs), (null, 2), "no dialog opens after the first one"); host.Picked(null); Equal((host.Picks(K2Open), host.Dialogs), (null, 3), "no dialog opens after a cancel");
        // One that does not open leaves no dialog standing.
        bool there = false; var choice = new FileChoice((_, _, _) => there ? null : FileChoice.NoDialog); var ask = new FileQuestion(FileAsk.Open, "Open"); Equal(choice.Ask(ask, _ => { }), FileChoice.NoDialog); there = true; Equal(choice.Ask(ask, _ => { }), null, "after one that did not open");
    }

    // Never 3: the answer is for the solve and the document that asked, whatever is shown by then.
    private static void K2FilesTheAnswerIsForWhatAskedForIt()
    {
        string other = K2P3Path("new.6cs"); K2P3Host Asked(string row) { var made = K2Left(); made.File("b.6cs", "b"); made.File("m.c600log", "a good log"); made.Picks(row); return made; }
        // Another document came into view, and the solver typed on: the one that asked is saved, at its text of now.
        var host = Asked(K2SaveAs); host.Run(K2Open, "solves/b.6cs"); host.Put("solves/a.6cs", "typed on"); host.Picked(other);
        Equal((host.Disk[other], host.Doc("solves/a.6cs").Path, host.Doc("solves/b.6cs").Path), ("typed on", "solves/new.6cs", "solves/b.6cs"), "another document got the answer");
        // Another solve is open, or the same one was opened again.
        foreach (string row in new[] { K2Open, K2SaveAs, K2Export, K2Import }) foreach (string solve in new[] { "s2", "s1" })
        {
            host = Asked(row); host.Switch(solve); string picture = host.Picture; host.Picked(row is K2Open ? K2P3Path("b.6cs") : row is K2Import ? K2P3Path("m.c600log") : row is K2Export ? K2P3Path("x.c600log") : other);
            Equal((host.Picture, host.Said[^1]), (picture, "refused: " + SessionServices.OtherNow), row + " answered in " + solve);
        }
        // The document was closed meanwhile, or closed and opened again.
        foreach (bool again in new[] { false, true })
        {
            host = Asked(K2SaveAs); host.Run("file.document.close", "solves/a.6cs"); if (again) host.Run(K2Open, "solves/a.6cs"); int sent = host.Sent.Count; host.Picked(other);
            Equal((host.Disk.ContainsKey(other), host.Sent.Count, host.Said[^1]), (false, sent, "refused: " + SessionServices.OtherNow), "a closed document, opened again: " + again);
        }
    }

    // Never 6 and never 1: the file that is written has the name that the solver chose, and one that is there stays until they say so.
    private static void K2FilesOnlyTheNamedFileIsWritten()
    {
        var host = K2Left(); string there = host.File("there.6cs", "there"); host.Picks(K2SaveAs); host.Picked(K2P3Path("there"));
        Equal((host.Asks(), host.Disk[there], host.Disk.ContainsKey(K2P3Path("there"))), ("solves/there.6cs", "there", false), "the ending that the program added leads to a file that is there");
        host.No(); Equal(host.Disk[there], "there"); host.Picks(K2SaveAs); host.Picked(there); Equal((host.Asks(), host.Disk[there]), ("solves/there.6cs", "there"), "a file that is there"); host.Yes(); Equal(host.Disk[there], "one", "the solver's yes");
        var save = new FileQuestion(FileAsk.Save, "Save", null, new FileKind("Logs", ".c600log"), new FileKind("Old logs", ".c600.json"));
        foreach (var (typed, kind, name) in new[] { ("a", 0, "a.c600log"), ("a", 1, "a.c600.json"), ("a.C600LOG", 1, "a.C600LOG"), ("a.txt", 0, "a.txt.c600log"), ("a", 9, "a.c600.json"), ("a", -1, "a.c600log") }) Equal(save.Named(typed, kind), name, typed + " as kind " + kind);
        Equal(new FileQuestion(FileAsk.Open, "Open", null, new FileKind("Logs", ".c600log")).Named("a.txt", 0), "a.txt", "a file to read gets another name");
    }

    // Wanted 1: without a log shown the import asks for one, opens it and goes on with that one. The solver confirms as ever.
    private static void K2FilesAnImportOpensItsLog()
    {
        var host = K2Left(); string log = host.File("m.c600log", "a good log"); host.Picks(K2Import); Sequence(host.Dialog!.Kinds.Single().Endings, new[] { ".c600log" }, "what the import offers"); host.Picked(log);
        Equal((host.Set.Active.Name, host.Sent[^1]), ("m.c600log", """file.log.check {"file":"solves/m.c600log"}"""), "the log is not opened and checked"); host.Finish(1);
        Check(host.Services.Question.AskingOf(host.Set.Active) && host.Rows(K2Import) == 0, "the bar does not ask, or nobody asked the solver");
        // With a log shown the row is about that one, and a file that is no log is said.
        int dialogs = host.Dialogs; Equal(host.Picks(K2Import), null); Equal(host.Dialogs, dialogs, "a dialog although a log is shown");
        host = K2Left(); host.Picks(K2Import); host.Picked(K2P3Path("gone.c600log")); Check(host.Said[^1].EndsWith("`gone.c600log` does not read: not found", StringComparison.Ordinal) && host.Rows("file.log.check") == 0, "a file that does not open: " + host.Said[^1]);
    }

    // Wanted 2 and 3: after a restart a document has its file, a save needs no name, and opening that file goes to its tab.
    private static void K2FilesADocumentKeepsItsFile()
    {
        var host = K2Restart(K2Left()); Equal((host.Tabs, K2Script(host).Path, host.Picks(K2Save, "solves/a.6cs")), ("Session, a.6cs", "solves/a.6cs", null), "a saved document"); Equal(host.Said[^1], "saved a.6cs");
        Equal(host.Picks(K2Open), null); host.Picked(K2P3Path("a.6cs")); Equal((host.Tabs, host.Set.Active.Id), ("Session, a.6cs", "solves/a.6cs"), "the same file has a second tab");
        host.Writes("solves/a.6cs", "typed"); host = K2Restart(host); Equal((host.Tabs, K2Script(host).Text, host.Disk[K2P3Path("a.6cs")]), ("Session, a.6cs*", "typed", "one"), "an unsaved document");
        host.Show("solves/a.6cs"); Equal(host.Picks(K2Save), null); Equal((host.Disk[K2P3Path("a.6cs")], host.Tabs), ("typed", "Session, a.6cs"), "a save after the restart");
        // Another folder of the same name takes its own.
        string far = host.File("a.6cs", "far", K2P3Other); Equal(host.Run(K2Open, far), null); Equal(host.Set.Documents.Count(document => document.Name == "a.6cs"), 2, "two files of one name");
        host = K2Restart(host); Equal(string.Join(",", host.Set.Documents.Where(document => document.Name == "a.6cs").Select(document => document.Text).Order()), "far,typed", "two files of one name after a restart");
        host.Run(K2Open, far); Equal((host.Set.Active.Text, host.Set.Documents.Count), ("far", 3), "the one of the other folder");
    }

    // Wanted 2, never 1 and wanted 4: a folder that is gone is said in the document's words, its text stays, and "saved" stands nowhere.
    private static void K2FilesAFolderThatIsGoneIsSaid()
    {
        var host = K2Restart(K2Left(), null, K2P3Folder); Document script = K2Script(host);
        Equal((host.Tabs, script.Text, script.Dirty), ("Session, a.6cs*", "one", true), "the text or the name went, or it says saved");
        host.Show(script.Id); Equal(host.Picks(K2Save), "its folder does not open · use Save as");
        Equal(host.Set.Problems().Single().Text, "its folder does not open · the text here is the session's · open the file again or use Save as", "what the document says");
        Check(script.Signature(null, false).Tip.Contains("its folder does not open: " + K2P3Path("a.6cs"), StringComparison.Ordinal), "the tab does not say where: " + script.Signature(null, false).Tip);
        // It does not close as if it were saved, and it is there after another restart.
        Check(host.Picks("file.document.close") != null || host.Set.Documents.Contains(script), "it closed without a word"); host = K2Restart(host, null, K2P3Folder); Equal((host.Tabs, K2Script(host).Text), ("Session, a.6cs*", "one"), "a second start");
        // The folder is back: opening the file goes to the tab.
        host.Gone.Clear(); Equal(host.Run(K2Open, K2P3Path("a.6cs")), null); Equal((host.Tabs, host.Set.Problems().Count), ("Session, a.6cs", 0), "the file that is back");
        // Save as gives it a file elsewhere.
        host = K2Restart(K2Left(), null, K2P3Folder); host.Show(K2Script(host).Id); host.Picks(K2SaveAs); Equal(host.Dialog!.Name, "a.6cs"); string far = Path.Combine(K2P3Other, "a.6cs"); host.Picked(far); Equal((host.Disk[far], host.Tabs), ("one", "Session, a.6cs"), "Save as");
    }

    // Never 1: a file that another program wrote stays until the solver says that it goes, and the text here stays too.
    private static void K2FilesAFileThatChangedOutsideStays()
    {
        string at = K2P3Path("a.6cs"); var host = K2Restart(K2Left(), disk => disk[at] = "theirs"); Document script = K2Script(host); host.Show(script.Id);
        Equal((host.Tabs, script.Text, host.Disk[at]), ("Session, a.6cs*", "one", "theirs"), "a file that changed between two starts");
        Equal(host.Set.Problems().Single().Text, "its file changed on disk · the text here is the session's · Save asks before it replaces the file", "what the document says");
        Equal(host.Picks(K2Save), null); Replacing? asked = null; Equal((host.Asks(), host.Disk[at]), ("solves/a.6cs", "theirs"), "a save wrote over it"); asked = host.Asked; Equal(asked!.Words, "solves/a.6cs changed on disk since this document read or saved it.");
        host.No(); Equal((host.Disk[at], K2Script(host).Text, host.Tabs), ("theirs", "one", "Session, a.6cs*"), "the solver's no");
        host.Picks(K2Save); host.Asks(); host.Yes(); Equal((host.Disk[at], host.Tabs, host.Set.Problems().Count), ("one", "Session, a.6cs", 0), "the solver's yes");
        // A file that is not there any more has nothing to lose.
        host = K2Restart(K2Left(), disk => disk.Raw.Remove(at)); Equal((host.Tabs, host.Set.Problems().Single().Text.Split(" · ")[0]), ("Session, a.6cs*", "its file does not open"), "a file that is gone"); host.Show(K2Script(host).Id); host.Picks(K2Save); Equal((host.Disk[at], host.Tabs, host.Asks()), ("one", "Session, a.6cs", null), "it is written again");
    }

    // Never 1, two windows: what the other one saved since is not written over, and what is typed here stays.
    private static void K2FilesAnotherWindowsTextStays()
    {
        string at = K2P3Path("a.6cs"); var host = K2Left(); var box = new K2P3Box(host); host.Show("solves/a.6cs"); box.Type("mine"); host.Disk[at] = "the other window's";
        host.Picks(K2Save); Equal((host.Disk[at], host.Asks(), host.Tabs), ("the other window's", "solves/a.6cs", "Session, a.6cs*"), "a save wrote over another window's text");
        // The yes is for the text that the solver saw then.
        box.Type("mine, later"); host.Yes(); Equal((host.Disk[at], K2Script(host).Text), ("the other window's", "mine, later"), "a yes for an earlier text");
        host.Picks(K2SaveAs); host.Picked(at); Equal((host.Disk[at], host.Asks()), ("the other window's", "solves/a.6cs"), "Save as onto the document's own file"); host.Yes(); Equal((host.Disk[at], host.Tabs), ("mine, later", "Session, a.6cs"), "the yes for it");
    }

    // Wanted 4: the import says why the log is in no file.
    private static void K2FilesTheImportSaysWhatIsTrue()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "log"); Equal(host.Picks(K2Import), "it was never saved: save it first");
        host = new K2P3Host(); host.Opened("m.c600log", "a good log"); host.Finish(1); var before = host;
        foreach (var (what, files, gone, why) in new (string, Action<K2P3Disk>?, string[], string?)[]
        {
            ("nothing changed", null, Array.Empty<string>(), null),
            ("the folder is gone", null, new[] { K2P3Folder }, "its folder does not open: open the file again or use Save as"),
            ("the file changed", disk => disk[K2P3Path("m.c600log")] = "a good log of another", Array.Empty<string>(), "its file changed on disk: save it first"),
            ("the file is gone", disk => disk.Raw.Remove(K2P3Path("m.c600log")), Array.Empty<string>(), "its file does not open: save it first"),
        })
        {
            host = K2Restart(before, files, gone); host.Show(host.Set.Documents.Single(document => document.Kind == DocumentKind.Log).Id); Equal(host.Services.Reason(K2Import, null), why, what);
        }
        host = K2Restart(before); host.Show("solves/m.c600log"); host.Put("solves/m.c600log", "a good log, longer"); Equal(host.Services.Reason(K2Import, null), LogImport.SaveFirst, "a changed text");
    }

    // Wanted 4: a checked log has the word "saved" on its tab only while its file has the text.
    private static void K2FilesSavedMeansInItsFile()
    {
        var host = new K2P3Host(); host.Opened("m.c600log", "a good log"); host.Finish(1); Equal(host.Set.Active.Binding, "saved", "a checked log in its file"); var before = host;
        ulong Checked() { host.Show(host.Set.Documents.Single(document => document.Kind == DocumentKind.Log).Id); Equal(host.Run("file.document.compile", null), null); ulong job = host.Feed.Jobs.Live.Single().Job; host.Finish(job); Check(host.Set.Active.Verified, "the check did not pass"); return job; }
        host.Put("solves/m.c600log", "a good log, longer"); Checked(); Equal(host.Set.Active.Binding, null, "a text that is not in the file"); host.Run(K2Save, null); Equal(host.Set.Active.Binding, "saved", "after the save");
        host = K2Restart(before, null, K2P3Folder); Checked(); Equal(host.Set.Active.Binding, null, "a folder that is gone"); host.Gone.Clear(); host.Run(K2Open, K2P3Path("m.c600log")); Checked(); Equal(host.Set.Active.Binding, "saved", "the folder is back");
        host = K2Restart(before, disk => disk[K2P3Path("m.c600log")] = "theirs"); Checked(); Equal(host.Set.Active.Binding, null, "a file that changed");
    }

    // Never 2: a whole path goes to the host's own opening of a folder and into the tab's tip, and nowhere else.
    private static void K2FilesNoPathIsShownOrSent()
    {
        var host = K2Restart(K2Left(), null, K2P3Folder); host.Show(K2Script(host).Id); host.Picks(K2Save); host.File("b.6cs", "b", K2P3Other); host.Picks(K2Open); host.Picked(Path.Combine(K2P3Other, "b.6cs")); host.Picks(K2SaveAs, "solves/a.6cs"); host.Services.Reason(K2Import, null);
        string all = string.Join("\n", host.Said.Concat(host.Sent).Concat(host.Set.Problems().Select(problem => problem.Text)).Concat(host.Set.Documents.Select(document => document.Name + document.Path + document.Text)).Concat(host.Calls.Where(call => !call.StartsWith("folder ", StringComparison.Ordinal))));
        Check(!all.Contains("k2p3", StringComparison.OrdinalIgnoreCase) && !Regex.IsMatch(all, @"[A-Za-z]:[\\/]"), "a path of this machine is said or sent: " + all);
        // A path of Windows' own long form is shown as a person writes it.
        Equal(host.Set.Documents.Count(document => document.Held?.Where?.StartsWith(@"\\?\", StringComparison.Ordinal) == true), 0);
    }

    // A close with a dialog open: the dialog is asked to close, once, and the close goes on once, after the answer and the end of the
    // dialog's thread. The cancel changes nothing and says nothing.
    private static void K2FilesTheWindowGoesAfterItsDialog()
    {
        var host = K2Left(); Check(host.Shuts(), "a close without a dialog waits"); host.Tick(); Equal((host.Closes, host.Went), (0, 0), "a close without a dialog");
        host.Put("solves/a.6cs", "typed"); host.Picks(K2SaveAs); string before = host.Picture; int said = host.Said.Count;
        Check(!host.Shuts(), "the window goes while the dialog stands"); host.Tick(5); Equal((host.Closes, host.Went), (1, 0), "a dialog that was asked to close");
        Check(!host.Shuts(), "a second press goes at once"); Equal((host.Closes, host.Picks(K2Open), host.Dialogs), (1, FileChoice.Standing, 1), "a second press, and a row meanwhile");
        host.Picked(null); host.Tick(); Equal(host.Went, 0, "it goes on while the dialog's thread ends"); host.Tick(); Equal(host.Went, 1, "it waits on after the answer"); host.Tick(2 * FileChoice.Patience); Equal((host.Closes, host.Went), (1, 1), "twice");
        Equal((host.Picture, host.Said.Count, host.Asks()), (before, said, null), "the cancelled dialog changed or said something"); Check(host.Shuts(), "the close that follows waits"); Equal(host.Leaves(), "", "the ordinary close");
        // A file that the solver had chosen just before is theirs still.
        host = K2Left(); host.Picks(K2SaveAs); host.Shuts(); host.Picked(K2P3Path("b.6cs")); Equal((host.Disk[K2P3Path("b.6cs")], host.Went), ("one", 0), "the file chosen"); host.Tick(2); Equal(host.Went, 1, "after a file");
        // The solver stayed after all: the next dialog and the next close are like the first ones.
        host.Picks(K2Open); Check(!host.Shuts(), "the next close"); Equal((host.Dialogs, host.Closes), (2, 2), "the next dialog"); host.Picked(null); host.Tick(2); Equal(host.Went, 2, "the next answer");
    }

    // One that does not answer in time does not keep the window. What it answers later is the solver's who stayed, and for nobody once
    // the window goes.
    private static void K2FilesADialogThatDoesNotAnswerKeepsNoWindow()
    {
        var host = K2Left(); host.File("b.6cs", "b"); host.Picks(K2Open); string before = host.Picture; Check(!host.Shuts(), "it goes at once");
        host.Tick(FileChoice.Patience - 1); Equal(host.Went, 0, "it goes too soon"); host.Tick(); Equal((host.Went, host.Closes), (1, 1), "after its time"); host.Tick(2 * FileChoice.Patience); Equal((host.Went, host.Closes), (1, 1), "twice");
        Check(host.Shuts(), "the close that follows waits once more"); Equal(host.Picks(K2SaveAs), FileChoice.Standing, "a second dialog over it");
        host.Picked(K2P3Path("b.6cs")); Check(host.Picture != before, "the file of the solver who stayed is lost"); Equal((host.Picks(K2Open), host.Dialogs, host.Shuts()), (null, 2, false), "the next dialog");
        host.Tick(FileChoice.Patience); host.Files.Drop(); host.File("c.6cs", "c"); before = host.Picture; host.Picked(K2P3Path("c.6cs")); Equal((host.Picture, host.Went, host.Closes), (before, 2, 2), "an answer after the window went");
        Equal((host.Picks(K2Open), host.Shuts(), host.Closes), (null, false, 3), "a window that came back");
        // Its window may not be up yet when the close comes: it is asked as soon as it is, once.
        host = K2Left(); host.DialogUp = false; host.Picks(K2Open); host.Shuts(); host.Tick(2); Equal(host.Closes, 0); host.DialogUp = true; host.Tick(3); Equal((host.Closes, host.Went), (1, 0), "a dialog that comes up late");
    }

    // In the window's source: the one way out lets the dialog go after the keys on their way, which may open one, and before the session
    // writes itself. Nothing waits for the dialog's thread, and no answer reaches the host that the close has.
    private static void K2FilesEveryWayOutWaitsForTheDialog()
    {
        string At(string file) => File.ReadAllText(Path.Combine(Root, "renderer/shell/project", file)); static string Part(string of, string from) => of.Split(from)[1].Split("\n    }\n")[0];
        string close = Part(At("Shell.cs"), "private void BeginClose()"), dialogs = At("FileDialogs.cs"); int at = -1;
        foreach (string step in new[] { "EndKeys(durable);", "if (!FileDialogs.Leaves(BeginClose))", "return;", "if (!ShellAdapters.Services.Leaves(BeginClose))", "_closeBegun = true;", "FileDialogs.Files.Drop();", "GetTree().Quit(" })
        {
            int next = close.IndexOf(step, at + 1, StringComparison.Ordinal); Check(next > at, step + " is not in its place"); at = next;
        }
        Check(Part(At("ShellAdapters.Lifecycle.cs"), "private static void Leave(AdapterSeat seat)").Contains("NotificationWMCloseRequest"), "the row that exits goes another way");
        Check(dialogs.Contains("PostMessageW(") && !Regex.IsMatch(dialogs, "SendMessage|Sleep|WaitFor"), "the frame waits for the dialog");
    }

    // Never 4 and never 5, in the window's source: one chooser, the engine's native dialog on its own thread, no dialog node of the
    // window's, and an answer that a later host does not get.
    private static void K2FilesTheWindowHasOneDialog()
    {
        string shell = Path.Combine(Root, "renderer/shell/project"); string At(string file) => File.ReadAllText(Path.Combine(shell, file)); string dialogs = At("FileDialogs.cs"), adapter = At("ShellAdapters.Services.cs"), research = At("ResearchLive.cs");
        var others = Directory.GetFiles(shell, "*.cs", SearchOption.AllDirectories).Where(file => !Regex.IsMatch(file, @"[\\/](obj|bin|\.godot)[\\/]") && Regex.IsMatch(File.ReadAllText(file), @"new FileDialog\b|FileDialogShow|UseNativeDialog")).Select(Path.GetFileName);
        Equal(string.Join(",", others), "FileDialogs.cs", "who opens a dialog"); Check(dialogs.Contains("DisplayServer.FileDialogShow(") && dialogs.Contains("FileChoice Files { get; } = new(Show"), "the chooser");
        Check(adapter.Contains("FileDialogs.Ask(seat, command, question") && adapter.Contains("ReferenceEquals(_services, services)"), "the documents' rows"); Check(research.Contains("FileDialogs.Ask(") && research.Contains("ReferenceEquals(Desk.Model, opening)"), "the research's rows");
        Check(!Regex.IsMatch(dialogs, @"GD\.|Log\b|PushError|PushWarning|e\.Message"), "the chooser writes a log or an exception's words");
    }
}
