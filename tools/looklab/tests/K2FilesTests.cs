using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;
using Magic600.Shell.Editor;

// K2 P4-30: opening and saving files as a person does. A row of files without a file asks the system's file dialog (FileChoice),
// a document has its file again after a restart, and one that has not says why. The rules are run against K2P3Host.cs; the host's
// own half is rust/c600-session/tests/recovery.rs. Program.cs registers this list once.
// What must never happen where a dialog stands at the close: the window goes over it at once, at the first close or at a later one; the
// window cannot be closed, because the dialog does not answer; a hidden window is asked in the dialog's place; a file that the solver
// chose meanwhile is not written, and nobody says so.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2FilesTests() => new Action[]
    {
        K2FilesARowWithoutAFileAsksForOne, K2FilesACancelDoesNothing, K2FilesOneDialogStands, K2FilesTheAnswerIsForWhatAskedForIt,
        K2FilesOnlyTheNamedFileIsWritten, K2FilesAnImportOpensItsLog, K2FilesADocumentKeepsItsFile, K2FilesAFolderThatIsGoneIsSaid,
        K2FilesAFileThatChangedOutsideStays, K2FilesAnotherWindowsTextStays, K2FilesAChoiceIsForWhatIsShown, K2FilesAFileThatIsNoTextIsNotChosen,
        K2FilesAChoiceStandsInItsPane, K2FilesTheImportSaysWhatIsTrue, K2FilesNoPathIsShownOrSent,
        K2FilesTheWindowHasOneDialog, K2FilesSavedMeansInItsFile, K2FilesTheWindowGoesAfterItsDialog, K2FilesADialogThatDoesNotAnswerKeepsNoWindow,
        K2FilesEveryWayOutWaitsForTheDialog, K2FilesTheIconIsTheOneDrawnForTheSize, K2FilesAFileChosenInTheCloseIsWrittenOrSaid,
        K2FilesD136AskNullSendsTypedNotOpened, K2FilesD137FailedProgramTextClearsAuthor,
        K2FilesD160OverlayChangeRefreshesImportingScript, K2FilesD164RecordExportFileAppearsDuringJob,
        K2FilesD165RecordEraseBackResetSecondExportAndButtons, K2FilesD171LockedFileDigestNotCachedForever,
        K2FilesD173VoidRepeatsAndWaitStandsLate, K2FilesX1ActivateHoldsForStandingTextOnly,
        K2FilesX2PaletteAllowsImeForAliasAndMacroName, K2FilesX3SaveAsTellsDuplicateScriptName,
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
        Sequence(host.Dialog.Kinds.Single().Endings, new[] { ".c600log", ".6cs", ".6nb" }, "what Open document offers");
        host.Picked(log); Equal((host.Set.Active.Name, host.Said.Contains("opened m.c600log")), ("m.c600log", true), "the file chosen is not shown"); host.Finish(1);
        host.Show("solves/a.6cs"); Equal(host.Picks(K2SaveAs), null); Equal((host.Dialog!.Ask, host.Dialog.Name, host.Dialog.Kinds.Single().Endings.Single()), (FileAsk.Save, "a.6cs", ".6cs"), "what Save as asks");
        host.Picked(K2P3Path("b.6cs")); Equal((host.Disk[K2P3Path("b.6cs")], host.Doc("solves/a.6cs").Path, host.Said[^1]), ("one", "solves/b.6cs", "saved b.6cs"), "Save as");
        Equal(host.Picks(K2Export), null); Equal((host.Dialog!.Ask, host.Dialog.Name, string.Join(" ", host.Dialog.Kinds.Select(kind => kind.Endings.Single()))), (FileAsk.Save, "session.c600log", ".c600log .c600.json"), "what Export asks");
        host.Picked(K2P3Path("old"), 1); Equal(host.Sent[^1], """file.log.export {"history":"session","format":"c600","destination":"solves/old.c600.json","notebooks":false}""", "the kind chosen gives the ending"); host.Finish(2);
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

    // K2 A-01, the two texts of a document whose file has another one (the host's half: rust/c600-session/tests/recovery.rs).
    //   1. A newer file is never written over before the solver could see its text here: no row does it, and no yes to a question.
    //   2. A choice writes no file, and a text that it leaves out goes from the tab only with the host's word that it was done.
    //   3. A choice never reaches another document, another text, another opening or another file than the ones shown.
    //   4. A file that changed again is shown again before it is chosen about.
    //   5. A file that is no text, or does not read, is said, and neither taken nor given up; the other documents are read all the same.
    // Why nothing was chosen, or null.
    private static string? K2Disk(K2P3Host host, string word)
    {
        int said = host.Said.Count;
        return host.Run(DiskChoice.Row, word, UserEvent.Click(DiskChoice.BarInput)) ?? (host.Said.Count > said && host.Said[^1].StartsWith("refused: ", StringComparison.Ordinal) ? host.Said[^1]["refused: ".Length..] : null);
    }
    private static K2P3Host K2Parted(string theirs = "theirs") { var host = K2Restart(K2Left(), disk => disk[K2P3Path("a.6cs")] = theirs); host.Show(K2Script(host).Id); return host; }

    // Never 1 and 2: both texts are here, the solver looks at each, and goes on with one.
    private static void K2FilesAFileThatChangedOutsideStays()
    {
        string at = K2P3Path("a.6cs"); var host = K2Parted(); Document script = K2Script(host);
        Equal((host.Tabs, script.Text, script.DiskText, script.Shown, host.Disk[at]), ("Session, a.6cs*", "one", "theirs", "one", "theirs"), "a file that changed between two starts");
        Equal(host.Set.Problems().Single().Text, "its file changed on disk · the text here is the session's · choose a version first", "what the document says"); Equal(DiskChoice.Line(script), "Changed on disk · showing the session's text", "what the bar says");
        Equal(host.Picks(K2Save), "its file changed on disk · choose a version first"); Equal((host.Asks(), host.Disk[at], host.Rows(K2Save)), (null, "theirs", 0), "a save before the choice");
        string before = host.Picture; Equal(K2Disk(host, "show"), null); Equal((script.Shown, host.Said[^1], DiskChoice.Line(script), DiskChoice.ShowLabel(script)), ("theirs", "showing the file on disk · a.6cs", "Changed on disk · showing the file on disk", "Show session's text"), "the other text");
        Equal(K2Disk(host, "show"), null); Equal((script.Shown, host.Said[^1], host.Picture), ("one", "showing the session's text · a.6cs", before), "a look changes something");
        Equal(K2Disk(host, "keep"), null); Equal((host.Disk[at], script.Text, script.DiskText, host.Tabs, host.Set.Problems().Count, host.Said[^1]), ("theirs", "one", null, "Session, a.6cs*", 0, "kept the session's text · a.6cs is not written until Save"), "the session's text");
        Equal(K2Disk(host, "file"), DiskChoice.LiveNotChanged, "a second choice"); Equal(host.Picks(K2Save), null); Equal((host.Disk[at], host.Tabs), ("one", "Session, a.6cs"), "the save after the choice");
        // The file's text: the editor has it, as another one than was typed there, and nothing is left to be saved.
        host = K2Parted(); script = K2Script(host); var box = new K2P3Box(host); K2Disk(host, "show"); Equal(K2Disk(host, "file"), null);
        Equal((host.Disk[at], script.Text, script.DiskText, box.Text, host.Tabs, host.Said[^1]), ("theirs", "theirs", null, "theirs", "Session, a.6cs", "took the file on disk · the session's text of a.6cs is dropped"), "the file's text");
        box.Type("theirs, and mine"); Equal(host.Picks(K2Save), null); Equal((host.Disk[at], host.Tabs), ("theirs, and mine", "Session, a.6cs"), "a save after the file was taken");
        // A choice stands over a restart, for that file and for no later one.
        foreach (var (word, text, tabs) in new[] { ("keep", "one", "Session, a.6cs*"), ("file", "theirs", "Session, a.6cs") })
        {
            host = K2Parted(); K2Disk(host, word); host = K2Restart(host); script = K2Script(host); Equal((script.Text, script.DiskText, host.Tabs, host.Disk[at]), (text, null, tabs, "theirs"), word + " and a restart");
            host = K2Restart(host, disk => disk[at] = "newest"); script = K2Script(host); Equal((script.Text, script.DiskText, host.Tabs, host.Disk[at]), (text, "newest", "Session, a.6cs*", "newest"), word + " and a file that changed after it");
        }
        // A log is checked again with the text that it has then.
        host = new K2P3Host(); host.Opened("m.c600log", "a good log"); host.Finish(1); host = K2Restart(host, disk => disk[K2P3Path("m.c600log")] = "a good log, longer"); Document log = host.Set.Documents[1]; host.Show(log.Id); Equal(K2Disk(host, "file"), null); host.Finish(host.Feed.Jobs.Live.Single().Job); Equal((log.Text, log.Binding), ("a good log, longer", "saved"), "a log");
        // A file that is not there any more has nothing to lose.
        host = K2Restart(K2Left(), disk => disk.Raw.Remove(at)); Equal((host.Tabs, host.Set.Problems().Single().Text), ("Session, a.6cs*", "its file does not open · the text here is the session's"), "a file that is gone"); host.Show(K2Script(host).Id); host.Picks(K2Save); Equal((host.Disk[at], host.Tabs, host.Asks()), ("one", "Session, a.6cs", null), "it is written again");
    }

    // Never 1 and 4, two windows: what the other one saved since is not written over, and what is typed here stays.
    private static void K2FilesAnotherWindowsTextStays()
    {
        string at = K2P3Path("a.6cs"); var host = K2Left(); var box = new K2P3Box(host); host.Show("solves/a.6cs"); box.Type("mine"); host.Disk[at] = "the other window's"; Document script = K2Script(host);
        host.Picks(K2Save); Equal((host.Disk[at], host.Asks(), host.Tabs, script.DiskText), ("the other window's", null, "Session, a.6cs*", "the other window's"), "a save wrote over another window's text, or does not show it");
        Check(host.Said.Any(said => said.EndsWith("`solves/a.6cs` changed on disk since this document read or saved it", StringComparison.Ordinal)), "the refused save says nothing");
        // A Save as onto the document's own file is the same save, and one onto another file leaves both.
        host.Picks(K2SaveAs); host.Picked(at); Equal((host.Disk[at], host.Asks(), script.Text), ("the other window's", null, "mine"), "Save as onto the document's own file");
        // What is typed before the choice is the session's text then.
        box.Type("mine, later"); Equal((script.Text, script.DiskText), ("mine, later", "the other window's"), "an edit loses the file's text");
        foreach (var (word, next) in new[] { ("file", "their next one"), ("keep", "their last one") })
        {
            host.Disk[at] = next; Equal(K2Disk(host, word), DiskChoice.Moved, word + " for a file that changed again"); Equal((host.Disk[at], script.Text, script.DiskText, box.Text), (next, "mine, later", next, "mine, later"), "the newer text is not shown");
        }
        Equal(K2Disk(host, "keep"), null, "the text that is shown"); host.Picks(K2Save); Equal((host.Disk[at], host.Tabs), ("mine, later", "Session, a.6cs"), "the save after the choice");
        box.Type("mine again"); host.Disk[at] = "theirs again"; host.Picks(K2Save); host.Picks(K2SaveAs); host.Picked(K2P3Path("b.6cs")); Equal((host.Disk[at], host.Disk[K2P3Path("b.6cs")], script.DiskText, host.Tabs), ("theirs again", "mine again", null, "Session, b.6cs"), "Save as to another file");
        // The folder was gone at the start: a Save as onto the file that the document had is no new file.
        host = K2Restart(K2Left(), disk => disk[at] = "theirs", K2P3Folder); host.Gone.Clear(); host.Show(K2Script(host).Id); host.Picks(K2SaveAs); host.Picked(at); Equal((host.Disk[at], host.Asks(), K2Script(host).DiskText, K2Script(host).Text), ("theirs", null, "theirs", "one"), "a file that is found again");
    }

    // Never 3 and 2: the choice goes to the document that its bar stands on, at the text shown, and an answer that does not read drops nothing.
    private static void K2FilesAChoiceIsForWhatIsShown()
    {
        string at = K2P3Path("a.6cs"), beside = K2P3Path("b.6cs");
        foreach (string word in new[] { "keep", "file" })
        {
            K2P3Host Two() { var made = K2Left(); made.Opened("b.6cs", "b"); made = K2Restart(made, disk => (disk[at], disk[beside]) = ("theirs", "b, theirs")); made.Show("solves/b.6cs"); return made; }
            var host = Two(); Equal(K2Disk(host, "solves/a.6cs:" + word), null); Document a = host.Doc("solves/a.6cs"), b = host.Doc("solves/b.6cs");
            Equal((a.DiskText, b.Text, b.DiskText, host.Set.Active.Id), (null, "b", "b, theirs", b.Id), word + " reached the document that was shown"); Equal(K2Disk(host, "solves/c.6cs:" + word), "no open document `solves/c.6cs`");
            // The session has another text of it, and another solve is open: nothing is chosen.
            host = Two(); a = host.Doc("solves/a.6cs"); host.Writes(a.Id, "a program's"); Equal(K2Disk(host, a.Id + ":" + word), DiskChoice.Moved); Equal((host.Doc(a.Id).Text, host.Doc(a.Id).DiskText, host.Disk[at]), ("a program's", "theirs", "theirs"), word + " for another text");
            host = Two(); host.Key("s2"); string texts = host.Texts; K2Disk(host, "solves/a.6cs:" + word); Equal((host.Texts.Contains("theirs", StringComparison.Ordinal), host.Disk[at]), (false, "theirs"), word + " for another solve"); Check(texts == "one|b", "the texts before: " + texts);
            // The answer is lost: the session is asked what it has.
            foreach (bool done in new[] { false, true })
            {
                host = Two(); if (done) host.Change("choose " + (word == "keep" ? "text" : "file") + " solves/a.6cs", answer => answer["sha256"] = new string('0', 64)); else host.Fail("choose " + (word == "keep" ? "text" : "file") + " solves/a.6cs");
                Check(K2Disk(host, "solves/a.6cs:" + word) != null, "a lost answer says nothing"); host.Services.Settle(); a = host.Doc("solves/a.6cs");
                Equal((a.Text, a.DiskText, host.Disk[at]), done ? (word == "keep" ? "one" : "theirs", null, "theirs") : ("one", "theirs", "theirs"), $"{word}, done: {done}");
            }
        }
        Equal(K2Disk(K2Parted(), "both"), DiskChoice.Words); Equal(K2Disk(K2Parted(), ""), DiskChoice.Words);
    }

    // Never 5.
    private static void K2FilesAFileThatIsNoTextIsNotChosen()
    {
        string at = K2P3Path("a.6cs"); var host = K2Left(); host.Opened("b.6cs", "b"); host = K2Restart(host, disk => disk.Raw[at] = new byte[] { 0xff, 0xfe }); Document script = host.Doc("solves/a.6cs"); host.Show(script.Id);
        const string none = "its file changed on disk and is no text · the text here is the session's · use Save as", shut = "its file changed on disk and does not open now · the text here is the session's · use Save as";
        foreach (string word in new[] { "show", "keep", "file" }) Equal(K2Disk(host, word), none);
        host.Picks(K2Save); host.Picks(K2SaveAs); host.Picked(at); Equal((host.Asks(), script.Text, script.DiskText, host.Disk.Raw[at].Length), (null, "one", null, 2), "a file that is no text"); Equal(host.Set.Problems().Single().Text, none);
        host.Picks(K2SaveAs); host.Picked(K2P3Path("c.6cs")); Equal((host.Disk[K2P3Path("c.6cs")], host.Disk.Raw[at].Length, host.Tabs), ("one", 2, "Session, c.6cs, b.6cs"), "Save as");
        // Another program holds the file: the documents are read, and the next look has its text.
        host = K2Left(); host.Opened("b.6cs", "b"); host.Show("solves/a.6cs"); host.Put("solves/a.6cs", "mine"); host.Disk[at] = "theirs"; host.Locked.Add(at); host.Picks(K2Save); script = host.Doc("solves/a.6cs");
        Equal((host.Tabs, script.Text, script.DiskText, host.Services.Unread), ("Session, a.6cs*, b.6cs", "mine", null, null), "a file that does not read keeps the documents away"); Equal(host.Set.Problems().Single().Text, shut); Equal(K2Disk(host, "file"), shut);
        host.Locked.Clear(); host.Show("solves/b.6cs"); host.Show(script.Id); host.Services.Settle(); Equal((script.DiskText, host.Disk[at]), ("theirs", "theirs"), "the next look");
    }

    // The bar stands on the document's own pane, also of a script that the editor shows else, and its press names that document.
    private static void K2FilesAChoiceStandsInItsPane()
    {
        string documents = Repo("renderer/shell/project/D02/ShellDocuments.cs");
        Check(documents.Contains("EditorPlace.PaneOf(document, !sampleOn && ShellAdapters.Editor.Here && document.DiskText == null)", StringComparison.Ordinal), "a script that waits for a choice has no pane with the bar");
        Check(documents.Contains("Run?.Invoke(DiskChoice.Row, Shown.TryGetValue(pane, out Document? of) ? of.Id + \":\" + word : word, UserEvent.Click(DiskChoice.BarInput))", StringComparison.Ordinal), "a press of the bar does not name its document");
        Check(documents.Contains("Shown.Where(one => !set.Documents.Contains(one.Value) || PaneOf(one.Value) != one.Key)", StringComparison.Ordinal), "the pane of a script stays with its old text after the choice");
        Equal(EditorPlace.PaneOf(K2Script(K2Parted()), false), "document:solves/a.6cs", "the pane of the script");
        // The words name no exit: the file may have changed while the solve was open.
        Document live = K2Script(K2Parted()); foreach (string words in new[] { DiskChoice.Line(live), DiskChoice.ShowLabel(live), DiskChoice.Keep(live).Label, DiskChoice.Keep(live).Tip, DiskChoice.Take(live).Tip, DiskChoice.Said("keep", live), DiskChoice.Said("file", live), live.Held!.PlaceNote! }) Check(!words.Contains("exit", StringComparison.Ordinal), "an exit that was none: " + words);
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
            ("the file changed", disk => disk[K2P3Path("m.c600log")] = "a good log of another", Array.Empty<string>(), "its file changed on disk: choose a version first"),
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
        // A question of the dialog's own over it may have taken the first request, so it gets one more in the middle of its time.
        host.Tick(FileChoice.Patience / 2 - 1); Equal(host.Closes, 1, "it is asked again at once");
        host.Tick(FileChoice.Patience / 2); Equal(host.Went, 0, "it goes too soon"); host.Tick(); Equal((host.Went, host.Closes), (1, 2), "after its time"); host.Tick(2 * FileChoice.Patience); Equal((host.Went, host.Closes), (1, 2), "twice");
        Check(host.Shuts(), "the close that follows waits once more"); Equal(host.Picks(K2SaveAs), FileChoice.Standing, "a second dialog over it");
        host.Picked(K2P3Path("b.6cs")); Check(host.Picture != before, "the file of the solver who stayed is lost"); Equal((host.Picks(K2Open), host.Dialogs, host.Shuts()), (null, 2, false), "the next dialog");
        host.Tick(FileChoice.Patience); host.Files.Drop(); host.File("c.6cs", "c"); before = host.Picture; host.Picked(K2P3Path("c.6cs")); Equal((host.Picture, host.Went, host.Closes), (before, 2, 4), "an answer after the window went");
        Equal((host.Picks(K2Open), host.Shuts(), host.Closes), (null, false, 5), "a window that came back");
        // The solver stayed, and the dialog still stands: the next close asks it anew, and does not go over it at once.
        host = K2Left(); host.Picks(K2Open); host.Shuts(); host.Tick(FileChoice.Patience); Check(host.Shuts(), "the close that waited waits again"); int closes = host.Closes; Check(!host.Shuts(), "a later close goes over the dialog"); Equal(host.Closes, closes + 1); host.Picked(null); host.Tick(2); Equal(host.Went, 2);
        // Its window may not be up yet when the close comes: it is asked as soon as it is, once.
        host = K2Left(); host.DialogUp = false; host.Picks(K2Open); host.Shuts(); host.Tick(2); Equal(host.Closes, 0); host.DialogUp = true; host.Tick(3); Equal((host.Closes, host.Went), (1, 0), "a dialog that comes up late");
    }

    // Never: a file that the solver chose while the window was closing is not written, and nobody says so. One that is there needs their
    // yes, which nobody asked for any more, since nothing else was unsaved.
    private static void K2FilesAFileChosenInTheCloseIsWrittenOrSaid()
    {
        foreach (bool shown in new[] { false, true })
        {
            var host = K2Left(); host.File("there.6cs", "theirs"); host.Picks(K2SaveAs); host.Shuts(); host.Picked(K2P3Path("there.6cs"));
            // The window's own question about the file may stand by now, or not yet.
            if (shown) Check(host.Asks() != null, "the file's question"); host.Tick(2); Equal(host.Went, 1);
            string asks = host.Leaves(); Check(asks.Contains("there.6cs` was not written: it is there already", StringComparison.Ordinal), "the close goes on without a word: " + asks);
            // The question of the close takes the place of the other one. Their yes ends both, and the file is as it was.
            Equal(host.Asks(), null); Equal(host.Decides(), "", "the solver is asked twice"); Equal(host.Disk[K2P3Path("there.6cs")], "theirs");
        }
        // One that they answered before is no matter of the close.
        foreach (bool yes in new[] { false, true }) { var host = K2Left(); host.File("there.6cs", "theirs"); host.Picks(K2SaveAs); host.Picked(K2P3Path("there.6cs")); Check(host.Asks() != null, "no question"); if (yes) host.Yes(); else host.No(); Equal(host.Leaves(), "", "a question that was answered"); }
        string adapter = File.ReadAllText(Path.Combine(Root, "renderer/shell/project/ShellAdapters.Services.cs")).Split("private void AskFile()")[1].Split("\n    }\n")[0]; Check(adapter.Contains("() => services.Left(file)", StringComparison.Ordinal), "a question that was left stands on");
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
        // A hidden window of the same kind is none that could answer.
        Check(Regex.IsMatch(dialogs, @"&& IsWindowVisible\(at\)\) there \|= PostMessageW\("), "a window that nobody sees counts as the dialog");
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

    // D-136 (source check: EditorPanel requires Godot + native editor/host libraries):
    // when Show runs with anew == false and _ask == null, it must send Typed, never Opened.
    private static void K2FilesD136AskNullSendsTypedNotOpened()
    {
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs");
        string show = K2P4Body(panel, "private void Show(ScriptView view)");
        Check(!show.Contains("else if (anew || _ask == null)", StringComparison.Ordinal), "Show sends Opened when _ask == null and anew is false");
        Check(panel.Contains("private void Sync(string route = Typed)", StringComparison.Ordinal), "Sync no longer defaults to Typed");
        K2P4InOrder(show, "Show routes anew vs _ask == null", "else if (anew)", "Sync(Opened);", "else if (_ask == null)", "Sync();");
    }

    // D-137 (source check: EditorPanel requires Godot + native host library):
    // a failed ProgramText call must not keep _ask's previous author and lineage.
    private static void K2FilesD137FailedProgramTextClearsAuthor()
    {
        string sync = K2P4Body(Repo("renderer/shell/project/Editor/EditorPanel.cs"), "private void Sync(string route = Typed)");
        Check(!sync.Contains("(_ask?.Author, _ask?.Lineage", StringComparison.Ordinal), "Sync keeps previous _ask author/lineage when ProgramText fails");
        K2P4InOrder(sync, "failed ProgramText falls back to unknown", "ProgramText(Context.HostHandle, digest, route", "else", "\"unknown\"", "Tell(_whose, ScriptField.Whose(author, lineage));", "_keep.Visible = false;");
    }

    // D-160 (source check: EditorPanel requires Godot):
    // changing an overlay copy refreshes an open script that imports modules.
    private static void K2FilesD160OverlayChangeRefreshesImportingScript()
    {
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs");
        Check(panel.Contains("ShellAdapters.Overlay.Session.Changed +=", StringComparison.Ordinal), "EditorPanel never listens for overlay module changes");
        Check(panel.Contains("ShellAdapters.Overlay.Session.Changed -=", StringComparison.Ordinal), "EditorPanel does not unsubscribe overlay changes on Dispose");
        Check(panel.Contains("ScriptImports.In(_ask.Text)", StringComparison.Ordinal), "overlay change does not scope dirtying to importing scripts");
    }

    // D-164 (real RecordModel): a file that appears while an export job runs asks to replace instead of dropping.
    private static void K2FilesD164RecordExportFileAppearsDuringJob()
    {
        var host = new K2RecHost();
        RecordFile file = host.Model.File()!;
        host.There = false;
        host.Job = 11;
        host.Model.Write(file, "f/a.json");
        Equal((host.Asked.Count, host.Said.Count), (0, 0), "job started");
        host.Solve.Did(SolveRecord.Export, "refused", 11);
        JsonNode receiptDoc = JsonNode.Parse(host.Solve.Since((ulong)host.Seen))!;
        JsonNode item = receiptDoc["receipts"]!.AsArray().Single()!;
        item["code"] = ServiceAnswers.Confirm;
        item["message"] = "file already exists";
        CommandReceipt receipt = CommandReceipt.Read(receiptDoc.ToJsonString())!.Single();
        host.Seen = receipt.Sequence;
        host.Model.Take(receipt);
        Equal(host.Asked.Count, 1, "file appearing during export job was not asked to replace");
        Equal(host.Asked[0], (file, "f/a.json"), "replace question target");
        Equal(host.Said.Count, 0, "replace question also printed failure");
    }

    // D-165 (real RecordModel + source check on Godot RecordView):
    // erase back after Save before Step, session.reset after Save before Step, two concurrent exports, and loose button rebuild.
    private static void K2FilesD165RecordEraseBackResetSecondExportAndButtons()
    {
        // 1) Erase back after Save before Step must keep the typed revert and send it to host.
        var host = new K2RecHost();
        host.Value["words"] = K2RecWords("Old");
        host.Solve.Did("layout.apply");
        host.Step();
        Equal(host.Model.Text, "Old");
        host.Model.Type("New");
        host.Model.Save();
        host.Model.Type("Old");
        Equal(host.Model.Unsaved.Count, 1, "erasing back to Stands after Sent dropped the edit");
        host.Step();
        Equal(host.Model.Text, "Old", "erased-back text was overwritten by host's intermediate value");
        int beforeSave = host.Sent.Count;
        host.Model.Save();
        Equal(host.Sent.Count, beforeSave + 1, "erased-back text was not sent to host");

        // 2) Reset draft: an already-sent draft on solve 0 must not stick as a Loose draft after session.reset to solve 31.
        host = new K2RecHost();
        host.Model.Type("First solve");
        host.Model.Save();
        host.Solve.Turn(row: "session.reset");
        host.Number = 31;
        host.Lay(false, "home", Array.Empty<object>());
        host.Step();
        Equal(host.Model.Place, new RecordPlace(31, null), "already-saved draft kept Place on earlier solve after reset");
        Equal(host.Model.Loose.Count, 0, "already-saved draft leaked into Loose after reset");

        // 3) Second export while first export job is still running must not drop the first export's completion notice.
        host = new K2RecHost();
        RecordFile first = host.Model.File()!;
        RecordFile second = host.Model.File()!;
        host.Job = 21;
        host.Model.Write(first, "f/first.json");
        host.Job = 22;
        host.Model.Write(second, "f/second.json");
        host.Solve.Did(SolveRecord.Export, "no_effect", 21);
        host.Take();
        host.Solve.Did(SolveRecord.Export, "no_effect", 22);
        host.Take();
        Sequence(host.Said, new[] { "Saved f/first.json (whole solve, without your words)", "Saved f/second.json (whole solve, without your words)" }, "first export notice was dropped by second export");

        // 4) Button rebuild (source check: RecordView requires Godot): loose buttons must not rebuild unconditionally in Refresh.
        string refresh = K2P4Body(Repo("tools/looklab/app/Chrome/Ui/RecordView.cs"), "public void Refresh()");
        Check(!Regex.IsMatch(refresh, @"\n\s*foreach \(Node old in loose\.GetChildren\(\)\)"), "RecordView.Refresh rebuilds loose buttons on every refresh");
    }

    // D-171 (real ResearchDesk + real locked file on disk):
    // a transient read failure on a locked file must not be cached as "" for the whole session, while a readable file without the field is cached.
    private static void K2FilesD171LockedFileDigestNotCachedForever()
    {
        using var dir = new TestFolder();
        string digest = new string('a', 64);
        string lockedFile = Path.Combine(dir.Path, "cert.json");
        string plainFile = Path.Combine(dir.Path, "plain.json");
        File.WriteAllText(lockedFile, $$"""{"digest":"{{digest}}"}""");
        File.WriteAllText(plainFile, """{"other":"x"}""");

        var window = new ResearchWindow().Open();
        window.Desk.Add(new[] { lockedFile, plainFile });
        window.Step();
        string lockedName = window.Desk.Files.Single(f => f.Shown == "cert.json").Name;
        string plainName = window.Desk.Files.Single(f => f.Shown == "plain.json").Name;

        using (new FileStream(lockedFile, FileMode.Open, FileAccess.ReadWrite, FileShare.None))
        {
            Equal(window.Desk.Digest(lockedName, "digest"), "", "locked file cannot read");
        }
        Equal(window.Desk.Digest(lockedName, "digest"), digest, "transient empty read of locked file was cached forever");

        Equal(window.Desk.Digest(plainName, "digest"), "", "readable file without field");
        File.WriteAllText(plainFile, $$"""{"digest":"{{digest}}"}""");
        Equal(window.Desk.Digest(plainName, "digest"), "", "readable empty digest was not cached");
    }

    // D-173 (real VoidOnce + source check on Godot EditorPanel):
    // void result sentence must not repeat for the same job, and "no longer waits" must not stand late behind _asks throttling.
    private static void K2FilesD173VoidRepeatsAndWaitStandsLate()
    {
        var voided = new VoidOnce();
        Check(voided.Take(7, 7), "first void result for job 7");
        Check(!voided.Take(7, 7), "same void result repeated for job 7");
        Check(voided.Take(8, 8), "next void result for job 8");
        Check(!voided.Take(8, 9), "mismatched job id");
        voided.Reset();
        Check(voided.Take(8, 8), "cleared void tracker accepts new session job");

        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs");
        string pump = K2P4Body(panel, "private void Pump()");
        string shown = K2P4Body(panel, "private void Shown(JsonElement run, JsonElement result)");
        string forget = K2P4Body(panel, "public void Forget()");
        Check(shown.Contains("_voided", StringComparison.Ordinal), "Shown does not deduplicate voided result jobs");
        Check(forget.Contains("_voided", StringComparison.Ordinal), "Forget does not reset voided result tracker");
        Check(!pump.Contains("if (_asks++ % (1 + Math.Min(_shown.Length / 100_000, 60)) != 0)", StringComparison.Ordinal), "Pump throttles ProgramResult even after wait ended or run ended");
    }

    // X-1 (real ActivatePress + source check on EditorPanel.Leaves):
    // a waiting Activate press holds only for the text that stood there; typing cancels it instead of activating newer text,
    // and leaving/closing the script tells the solver instead of ending in silence.
    private static void K2FilesX1ActivateHoldsForStandingTextOnly()
    {
        TextAsk one = K2EditorText("one"), two = K2EditorText("two");
        var press = new ActivatePress();
        Equal(press.Step(("s1", "1"), one, null, false), ActivateStep.Check, "initial check");
        Check(press.Waits, "press waits for check");
        ActivateStep afterEdit = press.Step(("s1", "1"), two, null, false);
        Check(afterEdit is not (ActivateStep.Check or ActivateStep.Switch or ActivateStep.Wait), "editing while Activate waits kept checking/activating newer text: " + afterEdit);
        Check(!press.Waits, "press kept waiting after text changed");
        press = new ActivatePress();
        Equal(press.Step(("s1", "1"), one, null, false), ActivateStep.Check);
        ActivateStep afterCleanEdit = press.Step(("s1", "1"), two, one, false);
        Check(afterCleanEdit is not (ActivateStep.Check or ActivateStep.Switch or ActivateStep.Wait), "editing after clean check activated/rechecked newer text: " + afterCleanEdit);
        Check(!press.Waits, "press kept waiting after edit over clean check");

        string leaves = K2P4Body(Repo("renderer/shell/project/Editor/EditorPanel.cs"), "private void Leaves()");
        Check(leaves.Contains("Tells?.Invoke(", StringComparison.Ordinal), "Leaves drops waiting Activate press in silence when switching/closing script");
    }

    // X-2 (real PaletteModel + source check on PlainField/CommandPalette UI):
    // own alias and macro name in CommandPalette allow Chinese IME while plain command words keep IME off.
    private static void K2FilesX2PaletteAllowsImeForAliasAndMacroName()
    {
        PaletteModel model = D03RunFixPalette(true);
        PaletteRow target = model.Find("save").First();
        model.Alias(target, "旋转");
        Check(model.Find("=旋转").Any(r => r.Id == target.Id), "palette search with = does not match Chinese alias");
        Check(PaletteModel.TakesOwnWords("=旋转", true, false), "alias entry must allow IME");
        Check(PaletteModel.TakesOwnWords("=旋转", false, false), "alias search with = must allow IME");
        Check(PaletteModel.TakesOwnWords("> macro.select 旋转", false, false), "macro name in palette must allow IME");
        Check(PaletteModel.TakesOwnWords("> recording.start 旋转", false, false), "recording name in palette must allow IME");
        Check(PaletteModel.TakesOwnWords("> operation.preview macro:旋转", false, false), "preview macro name must allow IME");
        Check(!PaletteModel.TakesOwnWords("", false, false), "empty query must keep IME off");
        Check(!PaletteModel.TakesOwnWords("save", false, false), "plain command word must keep IME off");
        Check(!PaletteModel.TakesOwnWords("> target.current.set p0412", false, false), "plain typed command must keep IME off");
        Check(!PaletteModel.TakesOwnWords("> operation.preview word[1]", false, false), "twist word preview must keep IME off");

        string plain = Repo("tools/looklab/app/Chrome/Ui/PlainField.cs");
        Check(!plain.Contains("public bool OwnWords { get; init; }", StringComparison.Ordinal), "PlainField.OwnWords is init-only so CommandPalette cannot switch IME for aliases/macro names");
        string palette = Repo("tools/looklab/app/Chrome/Ui/CommandPalette.cs");
        Check(palette.Contains(".OwnWords =", StringComparison.Ordinal), "CommandPalette never toggles PlainField.OwnWords for own aliases or macro names");
    }

    // X-3 (real SessionServices + DocumentSet):
    // saving a script under a file name that another open script already has tells the solver.
    private static void K2FilesX3SaveAsTellsDuplicateScriptName()
    {
        var host = new K2P3Host();
        host.Opened("tool.6cs", "module a requires [];");
        Equal(host.Run("file.document.new", "script"), null);
        string secondFolder = Path.Combine(K2P3Folder, "sub");
        Equal(host.Run("file.document.save_as", Path.Combine(secondFolder, "tool.6cs")), null);
        Check(host.Said[^1].StartsWith("saved tool.6cs", StringComparison.Ordinal), "save line: " + host.Said[^1]);
        Check(host.Said[^1].Contains("another open script", StringComparison.Ordinal), "Save As under a second open script's name did not tell the solver: " + host.Said[^1]);

        Equal(host.Run("file.document.new", "script"), null);
        Equal(host.Run("file.document.save_as", Path.Combine(secondFolder, "unique.6cs")), null);
        Equal(host.Said[^1], "saved unique.6cs", "unique Save As gave a false warning");
    }
}
