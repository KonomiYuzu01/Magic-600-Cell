using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using Magic600.Chrome;

// ADR-D03, track D (dumps, documents and editor inputs): its console tests. Program.cs registers this list once (build step A0); the track
// adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03DTests() => new (string, Action)[]
    {
        (nameof(D03DScreenWordsReadOnlyWhatIsShown), D03DScreenWordsReadOnlyWhatIsShown),
        (nameof(D03DBackslashInputExpandsOneName), D03DBackslashInputExpandsOneName),
        (nameof(D03DDocumentsRestoreWithTheDiskMark), D03DDocumentsRestoreWithTheDiskMark),
        (nameof(D03DDocumentProblemsGoToTheSharedTab), D03DDocumentProblemsGoToTheSharedTab),
        (nameof(D03DOpenRoutesToTheList), D03DOpenRoutesToTheList),
        (nameof(D03DLogTicksFollowR6), D03DLogTicksFollowR6),
        (nameof(D03DInlineOutputsCollapse), D03DInlineOutputsCollapse),
        (nameof(D03DRailOrbitsAndMacrosAreReferences), D03DRailOrbitsAndMacrosAreReferences),
        (nameof(D03DProblemsBuildOnlyRowsInView), D03DProblemsBuildOnlyRowsInView),
        (nameof(D03DCompletionFlashOncePerTask), D03DCompletionFlashOncePerTask),
        (nameof(D03DHelpCardKeepsItsWordBudget), D03DHelpCardKeepsItsWordBudget),
        (nameof(D03DStatusPatternsOnScreen), D03DStatusPatternsOnScreen),
        (nameof(D03DCaretShowsTheStateAfterItsLine), D03DCaretShowsTheStateAfterItsLine),
        (nameof(D03DAPickFillsSelectionFactsAndRevealsItsLine), D03DAPickFillsSelectionFactsAndRevealsItsLine),
        (nameof(D03DTheRailAndTheKeyMapAreDumpedAsDrawn), D03DTheRailAndTheKeyMapAreDumpedAsDrawn),
        (nameof(D03DTheEchoSinceTheLastDump), D03DTheEchoSinceTheLastDump),
        (nameof(D03D6TheBarEchoesItsCall), D03D6TheBarEchoesItsCall),
        (nameof(D03D7AStoppedJobOffersRerun), D03D7AStoppedJobOffersRerun),
        (nameof(D03D8TheDumpNamesEveryCell), D03D8TheDumpNamesEveryCell),
        (nameof(D03D9CompileIsCtrlBAndEveryDocumentRowHasAHandler), D03D9CompileIsCtrlBAndEveryDocumentRowHasAHandler),
        (nameof(D03D10AnImportIsConfirmedOnTheBarAndTakesOnlyTheLogsFacts), D03D10AnImportIsConfirmedOnTheBarAndTakesOnlyTheLogsFacts),
        (nameof(D03D11ALogsLayoutIsUsedOnAModelMatchAsOneLayoutStep), D03D11ALogsLayoutIsUsedOnAModelMatchAsOneLayoutStep),
        (nameof(D03D12TwoLogsCompareAtTheLevelNamed), D03D12TwoLogsCompareAtTheLevelNamed),
        (nameof(D03D13ACellIsADeclarationAndItsRegionAndAnEditRunsNothing), D03D13ACellIsADeclarationAndItsRegionAndAnEditRunsNothing),
        (nameof(D03D14ACheckedLogIsAViewOfItsSavedStateAndItsHistoryScrubs), D03D14ACheckedLogIsAViewOfItsSavedStateAndItsHistoryScrubs),
        (nameof(D03D15TheRailAndTheSetsNameTheirInstruments), D03D15TheRailAndTheSetsNameTheirInstruments),
        (nameof(D03D16BothVersionsAreKeptUntilTheSolverChooses), D03D16BothVersionsAreKeptUntilTheSolverChooses),
        (nameof(D03DAPathHasOneSpellingAndALogOneVersion), D03DAPathHasOneSpellingAndALogOneVersion),
        (nameof(D03D18ADragFromTheSelectedPieceCarriesItsReference), D03D18ADragFromTheSelectedPieceCarriesItsReference),
        (nameof(D03ReviewB2ACloseKeepsBothVersionsUntilTheSolverChooses), D03ReviewB2ACloseKeepsBothVersionsUntilTheSolverChooses),
        (nameof(D03ReviewB3ANewDocumentTakesAnIdNoOpenDocumentHas), D03ReviewB3ANewDocumentTakesAnIdNoOpenDocumentHas),
        (nameof(D03ReviewB5ADumpNamesADocumentWithoutItsFolder), D03ReviewB5ADumpNamesADocumentWithoutItsFolder),
    };

    // The outside review of 8 December 2026, B-5: a dump wrote each tab's id, and a saved document's id is its path,
    // which is on no screen. The dump's name of a document holds no folder.
    private static void D03ReviewB5ADumpNamesADocumentWithoutItsFolder()
    {
        // The sample's ids have no folder, so the window scripts' expectations read them as before.
        foreach (string id in new[] { "session", "untitled-3", "sweep.6cs", "mid.sample-log", "sweep.6cs#2" })
            Equal(DocumentSet.ScreenId(id), id, "the dump's name of " + id);
        foreach ((string id, string name) in new[] { ("C:/Users/someone/Documents/solves/sweep.6cs", "sweep.6cs"), ("/home/someone/solves/mid.sample-log", "mid.sample-log"),
            ("//server/share/logs/a.sample-log", "a.sample-log"), ("notes/plan.6cs", "plan.6cs"), ("C:x.6cs", "x.6cs"), ("other\\mid.sample-log#2", "mid.sample-log#2") })
        {
            string said = DocumentSet.ScreenId(id);
            Check(System.Text.RegularExpressions.Regex.IsMatch(said, "^" + System.Text.RegularExpressions.Regex.Escape(name) + "~[0-9a-f]{8}$"), "the dump's name of a document in a folder: " + said);
            Check(!said.Contains('/') && !said.Contains('\\') && !said.Contains(':') && !said.Contains("someone", StringComparison.Ordinal), "the dump's name holds a folder: " + said);
            Equal(DocumentSet.ScreenId(id), said, "the name is the same each time");
        }
        // Two files of one name in two folders stay two names.
        Check(DocumentSet.ScreenId("a/mid.sample-log") != DocumentSet.ScreenId("b/mid.sample-log"), "two files of one name read as one");
        // A document opened from a folder: its id is its path, and the dump's name of it is not.
        var store = new MemoryDocumentStore();
        store.Write("notes/plan.6cs", Encoding.UTF8.GetBytes("note\n"));
        DocumentSet set = DocumentTestSet(store);
        Document plan = set.Open("notes/plan.6cs") ?? throw new InvalidOperationException("the file did not open");
        Check(plan.Id == "notes/plan.6cs" && DocumentSet.ScreenId(plan.Id).StartsWith("plan.6cs~", StringComparison.Ordinal), "the opened document's name in a dump: " + DocumentSet.ScreenId(plan.Id));
    }

    // The outside review of 8 December 2026, B-3: an opened file's id is its path, and a file may be named as a new
    // tab's id would be. The new tab took the same id, and a command by id reached the first of the two.
    private static void D03ReviewB3ANewDocumentTakesAnIdNoOpenDocumentHas()
    {
        var store = new MemoryDocumentStore();
        DocumentSet set = DocumentTestSet(store);
        // The review's case: a document saved as untitled-1, closed and reopened (a file of that name opens as a
        // log); then a new script, saved as draft.6cs.
        Document saved = set.New(DocumentKind.Script);
        Equal(set.Edit(saved.Id, "the log's text"), null);
        Equal(set.SaveAs(saved.Id, "untitled-1"), null);
        Equal(set.Close(saved.Id, false), null);
        var reopened = new DocumentSet(store, new SampleDocumentCompiler(DocumentTestModel, Array.Empty<SolvingState>()));
        Document opened = reopened.Open("untitled-1") ?? throw new InvalidOperationException("the file did not open");
        Equal(opened.Id, "untitled-1");
        Document script = reopened.New(DocumentKind.Script);
        Check(script.Id != opened.Id && script.Id == "untitled-2" && script.Name == "Untitled script 2", "the new document took the opened file's id: " + script.Id);
        Equal(reopened.Edit(script.Id, "the script's text"), null);
        Check(script.Text == "the script's text" && opened.Text == "the log's text", "the edit reached the other document");
        Equal(reopened.SaveAs(script.Id, "draft.6cs"), null);
        Equal(Encoding.UTF8.GetString(store.Read("draft.6cs")!), "the script's text", "the text saved as draft.6cs");
        Equal(Encoding.UTF8.GetString(store.Read("untitled-1")!), "the log's text", "the log's file");
        Check(reopened.Documents.Select(d => d.Id).Distinct().Count() == reopened.Documents.Count, "two open documents share an id");
        // The other order: the new tab first, then a file of its id's name. The file takes a suffix, as a path reused
        // after Save as does.
        var other = new DocumentSet(store, new SampleDocumentCompiler(DocumentTestModel, Array.Empty<SolvingState>()));
        Document first = other.New(DocumentKind.Script);
        Document file = other.Open("untitled-1") ?? throw new InvalidOperationException("the file did not open");
        Check(first.Id == "untitled-1" && file.Id == "untitled-1#2" && file.Path == "untitled-1", "the opened file took the new document's id: " + file.Id);
    }

    // The outside review of 8 December 2026, B-2: a document that was clean at the exit and whose file changed since
    // holds both versions and is not dirty, so closing it dropped the contents at exit without a word.
    private static void D03ReviewB2ACloseKeepsBothVersionsUntilTheSolverChooses()
    {
        var (store, compiler, _) = D03DSample();
        var atExit = new DocumentSet(store, compiler);
        foreach (string path in SampleDocuments.OpenAtExit) atExit.Open(path);
        string inventory = atExit.ExitInventory();
        string exit = Encoding.UTF8.GetString(store.Read("sweep.6cs")!);
        store.Write("sweep.6cs", Encoding.UTF8.GetBytes("edition on disk"));
        DocumentSet set = DocumentSet.Restore(inventory, store, compiler);
        Document sweep = set.Documents.Single(d => d.Id == "sweep.6cs");
        Check(!sweep.Dirty && sweep.Text == exit && sweep.DiskText == "edition on disk", "the clean document did not come back clean with both versions");
        // The review's case: activate it and close it without choosing.
        set.Activate(sweep.Id);
        Equal(set.Unavailable("file.document.close", null), DiskChoice.ChooseFirst, "a close while both versions are kept");
        Equal(set.Close(sweep.Id, false), DiskChoice.ChooseFirst, "a close while both versions are kept");
        Check(set.Documents.Contains(sweep) && sweep.Text == exit && sweep.DiskText == "edition on disk", "the refused close changed the document");
        // After the choice it closes: here the contents at exit are kept, so it is unsaved until it is saved.
        set.Execute(DiskChoice.Row, DiskChoice.KeepWord);
        Check(sweep.DiskText == null && sweep.Text == exit && sweep.Dirty, "keeping the contents at exit did not leave them unsaved");
        Equal(set.Close(sweep.Id, false), "unsaved changes · save or discard before closing");
        Equal(set.Save(sweep.Id), null);
        Equal(set.Close(sweep.Id, false), null);
        Check(Encoding.UTF8.GetString(store.Read("sweep.6cs")!) == exit, "the kept version was not the one saved");
        // A discard by name closes it with both versions still held: that drops the contents at exit knowingly.
        store.Write("census.6cs", Encoding.UTF8.GetBytes("census on disk"));
        DocumentSet again = DocumentSet.Restore(inventory, store, compiler);
        Document census = again.Documents.Single(d => d.Id == "census.6cs");
        Check(census.DiskText == "census on disk" && again.Close(census.Id, false) == DiskChoice.ChooseFirst && again.Close(census.Id, true) == null && !again.Documents.Contains(census),
            "a discard did not close the document that holds both versions");
    }

    // D18 (ADR-D01.58; D03-E-07): a drag out of a view. The press carries a reference only on a sticker of the
    // selected piece, and the reference names the sticker under the pointer. An armed press that moves under three
    // pixels is still a click; the first move past them starts the drag, once; its release is the drop and no click.
    // Ctrl+left is the pan's, and a press that carries nothing is the camera's. The view's row names the gesture
    // with the drag's icon.
    private static void D03D18ADragFromTheSelectedPieceCarriesItsReference()
    {
        Equal(ViewDrag.Reference(7, 7, 41), "sticker(41)", "a sticker of the selected piece");
        Equal(ViewDrag.Reference(7, 7, 0), "sticker(0)", "sticker 0");
        Equal(ViewDrag.Reference(7, 8, 41), null, "a sticker of another piece");
        Equal(ViewDrag.Reference(null, 7, 41), null, "nothing selected");
        Equal(ViewDrag.Reference(7, null, null), null, "nothing under the pointer");
        Equal(ViewDrag.Reference(7, 7, null), null, "a piece with no sticker named");
        Equal(ViewDrag.Reference(7, 7, 259_799), "sticker(259799)", "the last slot's number has no separator");
        Equal(ViewDrag.Threshold, 3.0, "the camera's three pixels");

        var drag = new ViewDrag();
        Check(!drag.Holds && drag.Started == 0 && drag.Last == null, "a new model holds a press");
        // A press that carries nothing is the camera's: moves and the release are not this model's.
        Check(!drag.Press(null, false, 10, 10) && !drag.Holds, "a press with no reference armed the drag");
        Equal(drag.Move(90, 90), null, "a move after a press with no reference");
        Check(!drag.Release() && drag.Started == 0, "a camera drag's release ended a reference drag");
        // Ctrl+left is the pan's, on the selected piece as anywhere.
        Check(!drag.Press("sticker(41)", true, 10, 10) && !drag.Holds, "Ctrl+press armed the drag");
        // A click: under three pixels, the release ends no drag.
        Check(drag.Press("sticker(41)", false, 10, 10) && drag.Armed && !drag.Carrying && drag.Holds, "the press did not arm");
        Equal(drag.Move(12, 11), null, "a move of under three pixels");
        Check(drag.Armed && drag.Started == 0, "a move of under three pixels started the drag");
        Check(!drag.Release() && !drag.Holds && drag.Started == 0, "a click's release read as a drop");
        // A drag: the first move past three pixels answers the reference, once.
        Check(drag.Press("sticker(41)", false, 10, 10), "the second press did not arm");
        Equal(drag.Move(10, 12.9), null, "2.9 pixels");
        Equal(drag.Move(10, 13), "sticker(41)", "three pixels");
        Check(!drag.Armed && drag.Carrying && drag.Holds && drag.Started == 1 && drag.Last == "sticker(41)", "the drag did not start");
        Equal(drag.Move(400, 300), null, "a later move starts no second drag");
        Check(drag.Started == 1 && drag.Carrying, "a later move changed the drag");
        Check(drag.Release() && !drag.Holds && drag.Started == 1 && drag.Last == "sticker(41)", "the release is not the drop");
        Check(!drag.Release(), "a second release is a second drop");
        // A press while a drag waits for a release that never came (it fell outside the window) starts afresh.
        Check(drag.Press("sticker(5)", false, 0, 0) && drag.Move(3, 0) == "sticker(5)" && drag.Carrying, "the next drag did not start");
        Check(!drag.Press(null, false, 0, 0) && !drag.Holds && drag.Started == 2 && drag.Last == "sticker(5)", "a new press left the old drag in hand");

        // The view's row: the gesture is the drag's, by its act.
        ViewGesture named = ViewGestures.Of("selection drag: reference");
        Equal(named.Icon, ViewGestures.Drag, "the gesture's icon");
        Equal(named.Words, "selection drag: reference", "the gesture's words");
        string shell = Read("../../renderer/shell/project/D03/ViewLines.cs");
        Check(shell.Contains("\"click: select\", \"right click: menu\", \"selection drag: reference\" }", StringComparison.Ordinal), "the shell's view lines do not name the gesture");
        // The frame starts the drag with the reference as its data, as a source's drag carries it.
        string widgets = Read("app/Chrome/Ui/ScriptWidgets.cs");
        Check(widgets.Contains("from.ForceDrag(Variant.From(reference), carried);", StringComparison.Ordinal), "ScriptDrag.Carry does not start the drag with the reference");
    }

    // The read of block 6 (its minors 1, 3 and 4). A path has one spelling: outer spaces, a "./" before the name, a
    // backslash and a ".." that comes back name no other file. So a save as under any spelling of the document's
    // own path waits for the choice, and a save writes under the one spelling. A log that holds two versions is not
    // imported, compared or asked for its layout until the solver chooses one. A comparison is of two documents by
    // their ids, so two logs of one name and the same bytes are not taken for each other.
    private static void D03DAPathHasOneSpellingAndALogOneVersion()
    {
        foreach ((string spelled, string normal) in new[] { (" sweep.6cs ", "sweep.6cs"), ("./sweep.6cs", "sweep.6cs"), (".\\sweep.6cs", "sweep.6cs"), ("a/../sweep.6cs", "sweep.6cs"),
            ("a//b/./c.6cs", "a/b/c.6cs"), ("../up.6cs", "../up.6cs"), ("/root/x.6cs", "/root/x.6cs"), ("C:\\logs\\x.sample-log", "C:/logs/x.sample-log"), (".", ""), ("./", ""),
            // The read of block 7 (its minor 1): a root stays as spelled, and nothing climbs above it.
            ("\\\\server\\share\\a.log", "//server/share/a.log"), ("//server//share/./a.log", "//server/share/a.log"), ("C:\\logs\\..\\..\\x.6cs", "C:/x.6cs"),
            ("C:x.6cs", "C:x.6cs"), ("C:/", ""), ("/", ""), ("//", ""), ("/../x.6cs", "/x.6cs"), ("a/b/../../../x.6cs", "../x.6cs"),
            // The read of the second wave's first part (its later minors): a server and its share are the root, so
            // nothing climbs above the share, and three slashes are one slash and name no server.
            ("//server/share/../../x.log", "//server/share/x.log"), ("//server/share/a/../../../b.log", "//server/share/b.log"), ("//server/share/../..", ""),
            ("//server/share", ""), ("//server", ""), ("\\\\server\\share\\..\\up.log", "//server/share/up.log"), ("///x.log", "/x.log"), ("////a//b/../x.log", "/a/x.log"),
            ("a/../../b.6cs", "../b.6cs"), ("../../b.6cs", "../../b.6cs") })
            Equal(DocumentSet.NormalPath(spelled), normal, "the one spelling of " + spelled);

        var (store, compiler, demo) = D03DSample();
        DocumentSet set = DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, "sweep.6cs"), store, compiler);
        set.Activate("sweep.6cs");
        foreach (string spelled in new[] { "sweep.6cs", " sweep.6cs", "./sweep.6cs", ".\\SWEEP.6cs", "x/../sweep.6cs" })
            Equal(set.Unavailable("file.document.save_as", spelled), DiskChoice.ChooseFirst, "a save as under " + spelled);
        Equal(set.Unavailable("file.document.save_as", "./"), "give a path", "a save as with no name");
        Equal(set.Unavailable("file.document.save_as", " ./census.6cs"), "that path is already open", "a save as over an open document");
        Equal(set.Route(" ./census.6cs"), OpenRoute.Activate, "another spelling of an open document's path");
        int writes = store.Writes;
        Equal(set.Execute("file.document.save_as", " ./kept/../copy.6cs "), "saved copy.6cs");
        Check(set.Active.Path == "copy.6cs" && set.Active.Name == "copy.6cs" && store.Read("copy.6cs") != null && store.Read(" ./kept/../copy.6cs ") == null && store.Writes == writes + 1,
            "the save did not write under the one spelling");
        // A file is opened under the one spelling too: the document's path and identity are that spelling.
        store.Write("notes/plan.6cs", Encoding.UTF8.GetBytes("note\n"));
        Equal(set.Route(" .\\notes\\plan.6cs "), OpenRoute.Read, "another spelling of a file's path");
        Document plan = set.Open(" .\\notes\\plan.6cs ") ?? throw new InvalidOperationException("the file did not open under another spelling");
        Check(plan.Path == "notes/plan.6cs" && plan.Id == "notes/plan.6cs" && plan.Name == "plan.6cs" && set.Open("notes/./plan.6cs") == plan, "the opened document is not under the one spelling");

        // The read of block 7 (its minor 2): an inventory written under raw spellings restores under the one spelling,
        // its active document included, and two spellings of one path stay two documents with two identities.
        string raw = set.ExitInventory().Replace("\"notes/plan.6cs\"", "\".\\\\notes\\\\plan.6cs\"");
        Check(raw.Contains(".\\\\notes"), "the inventory was not respelled");
        DocumentSet old = DocumentSet.Restore(raw, store, compiler);
        Check(old.Active is { Id: "notes/plan.6cs", Path: "notes/plan.6cs", Name: "plan.6cs" } && old.Open("notes/plan.6cs") == old.Active, "a raw spelling did not restore under the one spelling");
        Equal(old.Documents.Count, set.Documents.Count, "the documents of a respelled inventory");
        string twice = raw.Replace("\"census.6cs\"", "\"notes/./plan.6cs\"");
        DocumentSet both = DocumentSet.Restore(twice, store, compiler);
        Check(both.Documents.Count(d => d.Path == "notes/plan.6cs") == 2 && both.Documents.Select(d => d.Id).Distinct().Count() == both.Documents.Count
            && both.Documents.Any(d => d.Id == "notes/plan.6cs#2"), "two spellings of one path did not restore as two documents");
        // A hand-edited inventory with one id twice (the same read): the two restore as two documents, and the active
        // id names the first of them, not the one that took a number.
        string same = raw.Replace("\"census.6cs\"", "\".\\\\notes\\\\plan.6cs\"");
        DocumentSet doubled = DocumentSet.Restore(same, store, compiler);
        Document[] pair = doubled.Documents.Where(d => d.Path == "notes/plan.6cs").ToArray();
        Check(pair.Length == 2 && pair.Select(d => d.Id).OrderBy(id => id, StringComparer.Ordinal).SequenceEqual(new[] { "notes/plan.6cs", "notes/plan.6cs#2" })
            && doubled.Active.Id == "notes/plan.6cs" && doubled.Documents.Select(d => d.Id).Distinct().Count() == doubled.Documents.Count,
            "an inventory with one id twice does not keep the first as the active document");

        // A log that holds two versions waits for the choice in all three of its rows.
        var (logs, checker, _) = D03DSample();
        DocumentSet two = DocumentSet.Restore(SampleDocuments.ExitInventory(logs, checker, SampleDocuments.MidLogPath), logs, checker);
        Document mid = two.Documents.Single(d => d.Id == SampleDocuments.MidLogPath), end = two.Documents.Single(d => d.Id == SampleDocuments.EndgameLogPath);
        Check(mid.DiskText != null && mid.Facts != null && end.DiskText == null && end.Facts != null, "the sample's changed log");
        Equal(LogImport.OnDisk, DiskChoice.ChooseFirst, "the import's reason");
        Equal(new LogImport().Reason(mid, null), DiskChoice.ChooseFirst, "the import of a log that holds two versions");
        Equal(LogLayout.Reason(mid, new FrameModel(), "document:" + mid.Id, null), DiskChoice.ChooseFirst, "the layout of a log that holds two versions");
        Equal(LogCompare.Reason(mid, end, DropZone.Right), DiskChoice.ChooseFirstOf(mid), "a comparison from a log that holds two versions");
        Equal(LogCompare.Reason(end, mid, DropZone.Right), DiskChoice.ChooseFirstOf(mid), "a comparison with a log that holds two versions");
        Equal(DiskChoice.ChooseFirstOf(mid), "mid.sample-log changed on disk since the exit · choose a version first");
        Check(LogCompare.Compare(mid, end) == null && LogCompare.Compare(end, mid) == null, "a log that holds two versions is compared");
        two.Activate(mid.Id);
        Equal(two.Execute(DiskChoice.Row, DiskChoice.KeepWord), "kept the contents at exit · mid.sample-log is not written until Save");
        Equal(new LogImport().Reason(mid, null), null, "the import after the choice");
        Equal(LogLayout.Reason(mid, new FrameModel(), "document:" + mid.Id, null), LogLayout.NoLayout, "the layout after the choice");
        Equal(LogCompare.Reason(mid, end, DropZone.Right), null, "a comparison after the choice");

        // A comparison names its two documents by their ids.
        LogComparison result = LogCompare.Compare(mid, end) ?? throw new InvalidOperationException("the two sample logs do not compare");
        Check(result.ShownId == mid.Id && result.OtherId == end.Id && result.Of(mid, end) && !result.Of(end, mid), "the result is not of its two documents");
        logs.Write("other/" + SampleDocuments.MidLogPath, Encoding.UTF8.GetBytes(mid.Text));
        Document twin = two.Open("other/" + SampleDocuments.MidLogPath) ?? throw new InvalidOperationException("the twin did not open");
        Check(twin.Id != mid.Id && twin.Name == mid.Name && twin.Digest == mid.Digest && twin.Facts != null, "the twin is not a second log of the same name and bytes");
        Check(!result.Of(twin, end) && LogCompare.Compare(twin, end) is { } other && other.Of(twin, end) && !other.Of(mid, end), "two logs of one name and the same bytes are taken for each other");
    }

    // D16 (ADR-D01.79, revision 6's R-3; D03-E-13): the restore at start and the choice between the two versions of a
    // document whose file changed on disk since the exit. A dirty document comes back dirty and an untitled one
    // untitled. A changed document holds both versions until the solver chooses with the one row. "show" flips the
    // version the pane shows and changes nothing else. "keep" keeps the contents at exit, unsaved against the file
    // as it is on disk. "file" takes the file's bytes, and a log is checked again. Until the choice a save does not
    // write over the file on disk, and an exit keeps both versions. Only Save writes a file.
    private static void D03D16BothVersionsAreKeptUntilTheSolverChooses()
    {
        var (store, compiler, _) = D03DSample();
        var atExit = new DocumentSet(store, compiler);
        foreach (string path in SampleDocuments.OpenAtExit) atExit.Open(path);
        Equal(atExit.Edit("sweep.6cs", "edition at exit"), null);
        Document untitled = atExit.New(DocumentKind.Script);
        Equal(atExit.Edit(untitled.Id, "# never saved"), null);
        string inventory = atExit.ExitInventory();
        // Since the exit two files changed on disk: the edited script's, and the mid log's, which now holds the
        // endgame log's bytes.
        string endgame = Encoding.UTF8.GetString(store.Read(SampleDocuments.EndgameLogPath)!);
        store.Write("sweep.6cs", Encoding.UTF8.GetBytes("edition on disk"));
        store.Write(SampleDocuments.MidLogPath, Encoding.UTF8.GetBytes(endgame));
        int writes = store.Writes;

        DocumentSet set = DocumentSet.Restore(inventory, store, compiler);
        Sequence(set.Documents.Select(d => d.Id), atExit.Documents.Select(d => d.Id), "the restored documents");
        Document sweep = set.Documents.Single(d => d.Id == "sweep.6cs"), mid = set.Documents.Single(d => d.Id == SampleDocuments.MidLogPath);
        Document never = set.Documents.Single(d => d.Id == untitled.Id);
        Check(sweep.Dirty && sweep.Text == "edition at exit" && sweep.DiskText == "edition on disk", "the dirty document did not come back dirty with both versions");
        Check(never.Dirty && never.Path == null && never.PathMark == "never saved" && never.Text == "# never saved" && never.DiskText == null,
            "the untitled document did not come back untitled");
        Check(!mid.Dirty && mid.Verified && mid.Facts!.Moves == 2 && mid.DiskText == endgame, "the clean log did not come back clean with both versions");
        Check(set.Documents.Where(d => d != sweep && d != mid).All(d => d.DiskText == null), "an unchanged file offers a choice");

        // The row is the set's. It is refused on a document that holds one version, and without one of its words.
        Check(DocumentSet.Handles(DiskChoice.Row) && DiskChoice.Row == "file.document.disk", "the set does not handle the row");
        foreach (string id in new[] { "census.6cs", untitled.Id, "session" })
        {
            set.Activate(id);
            foreach (string? word in new[] { null, DiskChoice.ShowWord, DiskChoice.KeepWord, DiskChoice.FileWord })
                Equal(set.Unavailable(DiskChoice.Row, word), DiskChoice.NotChanged, "the row on " + id);
            Equal(set.Execute(DiskChoice.Row, DiskChoice.KeepWord), DiskChoice.NotChanged, "the row ran on " + id);
        }
        set.Activate("sweep.6cs");
        foreach (string? word in new[] { null, "", "both", "discard", "Keep" })
            Equal(set.Unavailable(DiskChoice.Row, word), DiskChoice.Words, "the row with the word " + word);
        foreach (string word in new[] { DiskChoice.ShowWord, DiskChoice.KeepWord, DiskChoice.FileWord })
            Equal(set.Unavailable(DiskChoice.Row, word), null, "the row with " + word);

        // Until the choice, a save does not write over the file on disk. A save under another name is no such write.
        Equal(set.Unavailable("file.document.save", null), DiskChoice.ChooseFirst);
        Equal(set.Unavailable("file.document.save_as", "SWEEP.6cs"), DiskChoice.ChooseFirst);
        Equal(set.Unavailable("file.document.save_as", "sweep-kept.6cs"), null);
        Equal(set.Execute("file.document.save", null), DiskChoice.ChooseFirst);
        Equal(store.Writes, writes, "a refused save wrote a file");

        // show: the other version in the pane, and nothing else.
        Check(!sweep.ShowsDisk && sweep.Shown == "edition at exit" && DiskChoice.Line(sweep) == DiskChoice.Notice + " · " + DiskChoice.ShowsKept,
            "the pane does not begin on the contents at exit");
        Equal(DiskChoice.ShowLabel(sweep.ShowsDisk), "Show file on disk");
        string digest = sweep.Digest;
        string? saved = sweep.SavedDigest;
        Equal(set.Execute(DiskChoice.Row, DiskChoice.ShowWord), DiskChoice.ShowsFile + " · sweep.6cs");
        Check(sweep.ShowsDisk && sweep.Shown == "edition on disk" && DiskChoice.Line(sweep) == DiskChoice.Notice + " · " + DiskChoice.ShowsFile, "show does not show the file on disk");
        Check(sweep.Text == "edition at exit" && sweep.Digest == digest && sweep.SavedDigest == saved && sweep.DiskText == "edition on disk" && sweep.Dirty, "show changed the document");
        Equal(DiskChoice.ShowLabel(sweep.ShowsDisk), "Show exit contents");
        Equal(set.Execute(DiskChoice.Row, DiskChoice.ShowWord), DiskChoice.ShowsKept + " · sweep.6cs");
        Check(!sweep.ShowsDisk && sweep.Shown == "edition at exit", "a second show does not return to the contents at exit");
        // An exit before the choice keeps both versions, and the next start offers them again.
        Document again = DocumentSet.Restore(set.ExitInventory(), store, compiler).Documents.Single(d => d.Id == "sweep.6cs");
        Check(again.Text == "edition at exit" && again.DiskText == "edition on disk" && again.Dirty && !again.ShowsDisk, "an exit before the choice lost a version");

        // keep: the contents at exit stay, from the pane's other version too, unsaved against the file as it is on
        // disk. The file is written by Save alone.
        set.Execute(DiskChoice.Row, DiskChoice.ShowWord);
        Equal(set.Execute(DiskChoice.Row, DiskChoice.KeepWord), "kept the contents at exit · sweep.6cs is not written until Save");
        Check(sweep.Text == "edition at exit" && sweep.DiskText == null && !sweep.ShowsDisk && sweep.Shown == sweep.Text && sweep.Dirty, "keep did not keep the contents at exit");
        Equal(sweep.SavedDigest, new DocumentSet(store, compiler).Open("sweep.6cs")!.SavedDigest, "the kept document is not compared with the file on disk");
        Check(!sweep.Signature(null, false).Tip.Contains("changed on disk", StringComparison.Ordinal), "the tab still says the file changed");
        Equal(set.Unavailable(DiskChoice.Row, DiskChoice.KeepWord), DiskChoice.NotChanged, "a second choice");
        Check(store.Writes == writes && Encoding.UTF8.GetString(store.Read("sweep.6cs")!) == "edition on disk", "the choice wrote a file");
        Equal(set.Execute("file.document.save", null), "saved sweep.6cs");
        Check(store.Writes == writes + 1 && Encoding.UTF8.GetString(store.Read("sweep.6cs")!) == "edition at exit" && !sweep.Dirty, "Save did not write the kept contents");
        // A start after the choice offers nothing for that document: its file did not change since.
        Check(DocumentSet.Restore(set.ExitInventory(), store, compiler).Documents.Single(d => d.Id == "sweep.6cs") is { DiskText: null, Dirty: false }, "a chosen document offers the choice again");

        // file: the document takes the file's bytes and the contents at exit are dropped; a log is checked again.
        set.Activate(SampleDocuments.MidLogPath);
        Equal(set.Execute(DiskChoice.Row, DiskChoice.FileWord), "took the file on disk · the contents at exit of mid.sample-log are dropped");
        Check(mid.Text == endgame && mid.DiskText == null && !mid.Dirty && !mid.ShowsDisk && mid.Shown == endgame, "file did not take the file's bytes");
        Check(mid.Verified && mid.Facts!.Moves == 3, "the log that took the file's bytes was not checked again");
        Equal(store.Writes, writes + 1, "taking the file's bytes wrote a file");
        Equal(set.Unavailable(DiskChoice.Row, DiskChoice.FileWord), DiskChoice.NotChanged, "a second choice on the log");
        Check(set.Documents.All(d => d.DiskText == null), "a choice is still open");
    }

    // D15 (ADR-D03.23; ADR-D01.77; D03-C-15 (part), D03-S-12): the instruments the canvas places on the rail, on the
    // Library's set rows and on the kinds of the focus-layer editor. Every orbit's orientation group has its
    // orientation glyph. The three set kinds have the three set-kind glyphs, and a focus layer's kind is a set's
    // kind. A value with no placeholder has no role and never a default. The rail's dump names the instrument a
    // cell draws only where the rail draws the instruments.
    private static void D03D15TheRailAndTheSetsNameTheirInstruments()
    {
        var demo = new SolvingDemo(Atlas);
        string[] orientation = InstrumentPlaceholders.Values(InstrumentRoles.OrientationGroup).Select(value => InstrumentRoles.OrientationGroup + "." + value).ToArray();
        string[] sets = InstrumentPlaceholders.Values(InstrumentRoles.SetKindGroup).Select(value => InstrumentRoles.SetKindGroup + "." + value).ToArray();
        Equal(orientation.Length, 5, "the orientation glyphs"); Equal(sets.Length, 3, "the set-kind glyphs");

        // Every orbit's group has one of the five glyphs, the one named after it, and the atlas uses all five.
        foreach (OrbitFacts orbit in Atlas.Orbits)
        {
            string? role = InstrumentRoles.Orientation(orbit.Orientation);
            Check(role == InstrumentRoles.OrientationGroup + "." + orbit.Orientation.ToLowerInvariant() && orientation.Contains(role)
                && InstrumentPlaceholders.Resolve(role!) is { Form: PlaceholderForm.Glyph, Instrument: "orientation-glyphs" }, OrbitAtlas.Name(orbit.Id) + "'s group " + orbit.Orientation + " has no orientation glyph");
        }
        Sequence(Atlas.Orbits.Select(orbit => InstrumentRoles.Orientation(orbit.Orientation)!).Distinct().OrderBy(role => Array.IndexOf(orientation, role)), orientation, "the atlas uses the five glyphs");
        foreach (string? none in new[] { null, "", "S5", "attained", "query" })
            Check(InstrumentRoles.Orientation(none) == null, "a group with no placeholder has the role " + InstrumentRoles.Orientation(none));

        // The set kinds: the Library's three set kinds and no other kind; a focus layer's three kinds, in the same order.
        Sequence(new[] { LibraryKind.QuerySet, LibraryKind.PieceSet, LibraryKind.PositionSet }.Select(kind => InstrumentRoles.SetKind(kind)!), sets, "the Library's set kinds");
        foreach (LibraryKind kind in Enum.GetValues<LibraryKind>().Where(kind => kind is not (LibraryKind.QuerySet or LibraryKind.PieceSet or LibraryKind.PositionSet)))
            Check(InstrumentRoles.SetKind(kind) == null, kind + " has a set-kind glyph");
        Sequence(Enum.GetValues<FilterKind>().Select(kind => InstrumentRoles.SetKind(kind)!), sets, "a focus layer's kinds");
        Check(LibraryModel.Sample.Where(record => InstrumentRoles.SetKind(record.Kind) != null).Select(record => record.Kind)
            .SequenceEqual(new[] { LibraryKind.QuerySet, LibraryKind.PieceSet, LibraryKind.PositionSet }), "the sample Library has one set of each kind");

        // A mark's words: the value's word, then the letter the placeholder draws.
        Equal(InstrumentRoles.Words(sets[0], LibraryModel.Word(LibraryKind.QuerySet)), "Query set (placeholder glyph Q)", "a set row's mark");
        Equal(InstrumentRoles.Words(sets[2], PieceFilterModel.Word(FilterKind.WatchedPositions)), "watched positions (placeholder glyph O)", "a kind's mark");
        Equal(InstrumentRoles.Words("set.kind.none", "a word"), "a word", "a role with no placeholder says the word alone");

        // The rail's dump: no instrument unless the rail draws them, and then each cell's own.
        var cells = OrbitRailModel.Cells(demo.State, false);
        Check(ScreenWords.Rail(cells, false).All(cell => !cell.ContainsKey("glyph")) && ScreenWords.Rail(cells, true).All(cell => !cell.ContainsKey("glyph")), "a rail that draws its own glyphs names an instrument");
        foreach (bool undefined in new[] { false, true })
        {
            var drawn = ScreenWords.Rail(cells, undefined, true);
            Equal(drawn.Count, 35, "every cell");
            for (int i = 0; i < cells.Count; i++)
            {
                Equal((string?)drawn[i]["glyph"], InstrumentRoles.Orientation(cells[i].Group), "the instrument of " + cells[i].Id);
                Equal(drawn[i].Count, ScreenWords.Rail(cells, undefined)[i].Count + 1, "the instrument is the one field added to " + cells[i].Id);
            }
        }
    }

    // D14 (ADR-D01.82; ADR-D01.42; D03-E-16; D03-C-06): a checked log is a free view of its saved state. Only a log
    // whose check passed on the bytes it has now has the view and the chip "saved". The view opens at the saved
    // state and says it in words, with an unknown orbit never counted as solved. Its history scrubs as a preview,
    // entry by entry, between the log's start and the saved state. The view reads the log and changes nothing.
    private static void D03D14ACheckedLogIsAViewOfItsSavedStateAndItsHistoryScrubs()
    {
        var (store, compiler, demo) = D03DSample();
        SolvingState mid = demo.States[0], end = demo.States[1];
        void Put(string name, SolvingState state, params string[] moves) =>
            store.Write(name + SampleDocuments.LogExtension, Encoding.UTF8.GetBytes(SampleDocuments.LogText(DocumentTestModel, state, moves, "00:10:00")));
        Put("three", end, "C01 R01", "C02 R02", "C03 R03");
        Put("none", mid);
        Put("midway", mid, "C01 R01", "C02 R02");
        var set = new DocumentSet(store, compiler);
        Document Open(string path) => set.Open(path) ?? throw new Exception(path + " did not open");
        Document Log(string name) => Open(name + SampleDocuments.LogExtension);
        Document three = Log("three"), none = Log("none"), midway = Log("midway"), bad = Open(SampleDocuments.BadLogPath), script = Open("census.6cs"), session = set.Documents[0];
        string active = set.Active.Id, texts = string.Join("|", set.Documents.Select(d => d.Id + ":" + d.Digest));
        int revision = end.Revision;

        // Who has a view: a checked log, and nothing else. The chip is the binding's, and it reads "saved".
        Check(LogView.Of(session) == null && LogView.Of(script) == null, "the session or a script has a log's view");
        Check(bad.Facts == null && LogView.Of(bad) == null && ViewBinding.Of(bad.Binding) == null, "a log whose check failed opens bound to a saved state");
        LogView view = LogView.Of(three) ?? throw new Exception("a checked log has no view");
        Check(ViewBinding.Of(three.Binding) == ViewBinding.Saved && ViewBinding.Saved.Words == "saved", "a checked log's chip is not saved");

        // It opens at the saved state, which is the last position of the log's own entries.
        Check(view.Entries.SequenceEqual(new[] { "C01 R01", "C02 R02", "C03 R03" }) && view.Count == 3 && view.Position == 3 && view.AtSaved, "the view does not open at the saved state");
        Equal(view.PositionWords, "Saved state \u00b7 after entry 3 of 3", "the saved state's position");
        IReadOnlyList<string> saved = view.Lines;
        Equal(saved[0], view.PositionWords, "the first line");
        Equal(saved[1], "3 moves, 00:10:00", "the log's facts");
        int exact = end.Atlas.Orbits.Count(o => end.Residuals[o.Id].ExactlySolved), unknown = end.Atlas.Orbits.Count(o => !end.Residuals[o.Id].Known);
        Equal(saved[2], $"Orbits: {exact} of {end.Atlas.Orbits.Count} exactly solved" + (unknown > 0 ? $", {unknown} unknown" : ""), "the orbits' line");
        Equal(saved[^1], LogView.NotDrawn, "the last line at the saved state");
        Equal(saved.Count, 4 + end.Atlas.Orbits.Count - exact, "one line for each orbit that is not exactly solved");
        // Each other orbit is named in orbit-id order with its residual classes.
        string[] orbits = saved.Skip(3).Take(saved.Count - 4).ToArray();
        Check(orbits.SequenceEqual(end.Atlas.Orbits.Where(o => !end.Residuals[o.Id].ExactlySolved).Select(o => LogView.OrbitWords(o, end.Residuals[o.Id])!)), "the orbits' lines are not in orbit-id order");
        Check(orbits.All(line => line.StartsWith("O", StringComparison.Ordinal) && line.Contains(": ", StringComparison.Ordinal) && !line.EndsWith(": ", StringComparison.Ordinal)), "an orbit's line says nothing: " + string.Join(" | ", orbits));

        // Unknown is never solved: the mid state's unknown orbit is counted and named as unknown.
        LogView other = LogView.Of(midway)!;
        OrbitFacts lost = mid.Atlas.Orbits.First(o => !mid.Residuals[o.Id].Known);
        Check(other.Lines.Contains(OrbitAtlas.Name(lost.Id) + ": unknown") && other.Lines[2].EndsWith(", 1 unknown", StringComparison.Ordinal), "an unknown orbit is not said: " + other.Lines[2]);
        Equal(LogView.OrbitWords(lost, new OrbitResidual { NotHome = 0, WrongBuffer = 0, Orientation = 0, UnknownFrames = 0 }), null, "an exactly solved orbit has a line");
        Equal(LogView.OrbitWords(lost, new OrbitResidual { NotHome = 8, WrongBuffer = 0, Orientation = 2, UnknownFrames = 0 }), OrbitAtlas.Name(lost.Id) + ": 8 not home, 2 misoriented", "an orbit's residual classes");
        Equal(LogView.OrbitWords(lost, new OrbitResidual { NotHome = 0, WrongBuffer = 0, Orientation = 0 }), OrbitAtlas.Name(lost.Id) + ": unknown", "an orbit with one unknown class");

        // The scrub: entry by entry, from the saved state back to the log's start, as a preview.
        int changes = 0; view.Changed += () => changes++;
        Check(view.Step(-1) && view.Position == 2 && !view.AtSaved && changes == 1, "Back did not step one entry");
        Equal(view.PositionWords, "Preview \u00b7 after entry 2 of 3", "a preview's position");
        Check(view.Lines.SequenceEqual(new[] { view.PositionWords, "Entry 2: C02 R02", LogView.NoReplay }), "a preview's lines: " + string.Join(" | ", view.Lines));
        Check(view.Set(0) && view.Position == 0 && changes == 2, "the scrub did not go to the start");
        Check(view.Lines.SequenceEqual(new[] { "Preview \u00b7 before entry 1 of 3", "The log's start, before C01 R01", LogView.NoReplay }), "the start's lines: " + string.Join(" | ", view.Lines));
        Check(!view.Step(-1) && view.Position == 0 && changes == 2, "the scrub left the log's history at its start");
        Check(view.Set(99) && view.Position == 3 && view.AtSaved && changes == 3 && !view.Step(1) && changes == 3, "the scrub left the log's history at its end");
        Check(view.Lines.SequenceEqual(saved), "the saved state reads differently after a scrub");
        // A log with no entries has the saved state alone.
        LogView empty = LogView.Of(none)!;
        Check(empty.Count == 0 && empty.AtSaved && !empty.Step(-1) && !empty.Step(1), "a log with no entries scrubs");
        Equal(empty.PositionWords, "Saved state \u00b7 the log has no entries", "the position of a log with no entries");

        // The view reads the log: the documents, the active document and the sample states are as they were.
        Check(set.Active.Id == active && texts == string.Join("|", set.Documents.Select(d => d.Id + ":" + d.Digest)) && end.Revision == revision, "the view changed a document or a state");
        // The view is of the log at the bytes it has: other bytes are another log, and a failed check has no view.
        Check(view.Shows(three) && !view.Shows(midway) && !view.Shows(script), "the view is of another document");
        Equal(set.Edit(three.Id, three.Text + " "), null, "editing the checked log");
        Document edited = set.Documents.Single(d => d.Id == three.Id);
        Check(!view.Shows(edited), "the view still shows a log whose bytes changed");
    }

    // D13 (ADR-D03.38; ADR-D01.59; T4-Q2 (1); D03-E-08): the notebook column's cells. A cell is a declaration and a
    // region of one module, in the module's order; only an entry point's cell runs. An edit replaces the cell's
    // region and no other line, and is refused where the cell is no longer the module's. While a cell is typed in the
    // cells are held, so no typed line leaves its cell. An edit is not a run: the only word that asks for one is
    // Run's, and a result of a run before the edit says that its cell was edited since.
    private static void D03D13ACellIsADeclarationAndItsRegionAndAnEditRunsNothing()
    {
        string source = Sample("census") + "\ntype Tally { rings(Nat); none(); }\n\n# A helper no key runs.\nfn half(n: Nat) -> Nat effects [] {\n    let fn_like = n;\n    return fn_like / 2;\n}\n";
        var module = new ScriptProgram("census", "census.6cs", source);
        static string Regions(IEnumerable<NotebookCell> cells) => string.Join(" ", cells.Select(c => c.Name + ":" + c.First + "-" + c.Head + "-" + c.Last));
        IReadOnlyList<NotebookCell> cells = Notebook.Cells(module);
        Equal(Regions(cells), "orbits:4-6-10 fibres:12-13-17 Tally:19-19-19 half:21-22-25", "each declaration's region");
        Equal(string.Join("; ", cells.Select(c => c.Kind)), "read; read; type, no run; fn, no run", "what each cell's head says");
        Equal(string.Join(" ", cells.Select(c => c.Entry?.Command ?? "-")), "script.census.orbits script.census.fibres - -", "only an entry point's cell runs");
        NotebookCell orbits = cells[0], fibres = cells[1], tally = cells[2];
        Check(orbits.Text.StartsWith("# Counts the elements", StringComparison.Ordinal) && orbits.Text.EndsWith("\n}", StringComparison.Ordinal), "a cell's text is not its comment lines and its declaration");
        string[] lines = source.Split('\n');
        Equal(string.Join("\n", cells.Select(c => c.Text)), string.Join("\n", Enumerable.Range(0, lines.Length).Where(i => cells.Any(c => i + 1 >= c.First && i + 1 <= c.Last)).Select(i => lines[i])), "the cells' texts are the module's lines");
        Check(cells[0].First > 2, "the edition line or the module's own comment is in a cell");
        // Under the first cell every line that is not blank is in exactly one cell.
        Check(Enumerable.Range(cells[0].First, lines.Length - cells[0].First + 1).All(n => lines[n - 1].Trim().Length == 0 || cells.Count(c => n >= c.First && n <= c.Last) == 1), "a line under the first cell is in no cell or in two");

        // An edit replaces the cell's region and nothing else.
        string text = fibres.Text.Replace("return count(rings);", "let found = count(rings);\n    return found;");
        string edited = Notebook.Edit(source, fibres, text) ?? throw new Exception("the edit was refused");
        IReadOnlyList<NotebookCell> after = Notebook.Cells(module with { Source = edited });
        Equal(Regions(after), "orbits:4-6-10 fibres:12-13-18 Tally:20-20-20 half:22-23-26", "the regions after the edit");
        Equal(after[1].Text, text, "the edited cell's text");
        Check(after[0].Text == orbits.Text && after[2].Text == tally.Text && after[3].Text == cells[3].Text, "an edit of one cell changed another");
        Equal(string.Join("\n", edited.Split('\n').Take(fibres.First - 1)), string.Join("\n", lines.Take(fibres.First - 1)), "the lines above the cell");
        Equal(string.Join("\n", edited.Split('\n').Skip(after[1].Last)), string.Join("\n", lines.Skip(fibres.Last)), "the lines under the cell");
        Equal(Notebook.Edit(edited, fibres, text), null, "an edit of a cell that is no longer the module's");
        Equal(Notebook.Edit(source, fibres, fibres.Text), source, "an edit to the same text");
        // The cells held through the edit are the cells the module splits into, where the edit kept its declaration.
        IReadOnlyList<NotebookCell> held = Notebook.Held(cells, 1, text);
        Check(held.SequenceEqual(after), "the held cells are not the module's: " + Regions(held));

        // While a cell is typed in, its text is what was typed, whatever the module would split into: a line break
        // at its end, a half-typed declaration and a brace not yet closed all stay in the cell. Each next edit is
        // made on the held cell, and the module is the lines above, the typed text and the lines under.
        string typed = fibres.Text.Replace("\n}", "") + "\n\ntype Half";
        string typing = Notebook.Edit(source, fibres, typed) ?? throw new Exception("the typed edit was refused");
        held = Notebook.Held(cells, 1, typed);
        Equal(Regions(held), "orbits:4-6-10 fibres:12-13-18 Tally:20-20-20 half:22-23-26", "the held regions while typing");
        Check(held[1].Text == typed && held[1].Entry == fibres.Entry && held[2].Text == tally.Text && held[3].Text == cells[3].Text, "the held cells do not keep what was typed");
        string more = typed + " { one(); }\n}";
        string next = Notebook.Edit(typing, held[1], more) ?? throw new Exception("an edit of the held cell was refused");
        Equal(next, string.Join("\n", lines.Take(fibres.First - 1).Concat(more.Split('\n')).Concat(lines.Skip(fibres.Last))), "the module after two typed edits");
        // Left, the module is split again: the declaration typed into the cell is a cell of its own, and every typed
        // line is still in a cell.
        IReadOnlyList<NotebookCell> left = Notebook.Cells(module with { Source = next });
        Equal(string.Join(" ", left.Select(c => c.Name)), "orbits fibres Half Tally half", "the cells after the cell is left");
        Equal(left[1].Text + "\n\n" + left[2].Text, more, "a typed line left the notebook");
        Equal(string.Join(" ", Notebook.Cells(module with { Source = Notebook.Edit(source, tally, "")! }).Select(c => c.Name)), "orbits fibres half", "an emptied cell");

        // The widget's words name a cell by its place: Run's is the only one that asks for a run, an edit carries the
        // cell's whole text, and leaving a cell is said.
        Equal(Notebook.Read(Notebook.RunWord(1)), (Notebook.RunVerb, 1, (string?)null), "Run's word");
        Equal(Notebook.Read(Notebook.EditWord(1, text)), (Notebook.EditVerb, 1, (string?)text), "an edit's word");
        Equal(Notebook.Read(Notebook.LeaveWord(3)), (Notebook.LeaveVerb, 3, (string?)null), "the word of a cell that is left");
        Equal(Notebook.Read("run fibres"), ("", -1, (string?)null), "a word that names no place");
        Check(new[] { Notebook.RunVerb, Notebook.EditVerb, Notebook.LeaveVerb }.Distinct().Count() == 3, "two of the widget's words read alike");

        // A result of a run before an edit stays and says so; the text alone tells, and no run is asked for.
        var runs = new NotebookRuns();
        Check(!runs.EditedSince(fibres), "a cell that never ran reads as edited");
        runs.Ran(fibres); runs.Ran(tally);
        Check(!runs.EditedSince(fibres) && !runs.EditedSince(tally), "a cell reads as edited at its run");
        Check(runs.EditedSince(after[1]) && !runs.EditedSince(after[0]), "the edit is not told on the edited cell alone");
        Check(!runs.EditedSince(Notebook.Cells(module)[1]), "a cell typed back to its text at the run still reads as edited");
        Check(!runs.EditedSince(fibres with { Text = fibres.Text + "\n\n" }), "a line break at a cell's end reads as an edit of its declaration");
        runs.Ran(after[1]); Check(!runs.EditedSince(after[1]), "a run after the edit still reads as edited");
        runs.Clear(); Check(!runs.EditedSince(after[1]), "a cleared run is remembered");
        Equal(Notebook.Note(false, null), null, "no note");
        Equal(Notebook.Note(true, null), Notebook.EditedSince, "the note of an edit");
        Equal(Notebook.Note(true, "commit 3"), Notebook.EditedSince + " \u00b7 " + Notebook.Before + "commit 3", "the note of an edit and a state change");
        Equal(Notebook.ResultWords(new NotebookShown(fibres, "Ctrl+1", null, "12", null)), "= 12", "a result");
        Equal(Notebook.ResultWords(new NotebookShown(fibres, null, null, "12", Notebook.EditedSince)), "= 12 \u00b7 edited since this run", "a result of a run before an edit");
        Equal(Notebook.ResultWords(new NotebookShown(fibres, null, "pending", null, null)), "", "a cell with no result");
    }

    // D11 (ADR-D03.41; T4-Q8 (1); CR-D03-9): "Use this log's layout", the draft row file.log.layout. It is offered
    // only on a log that passes model_match at the bytes it has now, whatever the rest of its check says. The layout
    // is one whole value through the frame's own validator, and it is one named step of the layout history; the pane
    // the log is read in stays. The log's view and preferences are never read.
    private static void D03D11ALogsLayoutIsUsedOnAModelMatchAsOneLayoutStep()
    {
        var demo = new SolvingDemo(Atlas);
        var compiler = new SampleDocumentCompiler(DocumentTestModel, demo.States);
        FrameModel Desk() { var desk = new FrameModel(); foreach (DockSide side in desk.Docks.Keys) desk.AddDockPanel(side, "panel." + side); return desk; }
        FrameModel frame = Desk(), logs = Desk();
        Check(logs.SetPairArrangement("stacked", .3) && logs.Store() != frame.Store(), "the log's layout is the frame's");
        string carried = logs.Store();
        string[] moves = { "C01 R01", "C02 R02" };
        MemoryDocumentStore store = SampleDocuments.Store(DocumentTestModel, demo.States, new Dictionary<string, string> { ["census.6cs"] = "edition sample" }, carried);
        void Put(string path, string text) => store.Write(path, Encoding.UTF8.GetBytes(text));
        string good = SampleDocuments.LogText(DocumentTestModel, demo.States[0], moves, "00:12:34", carried);
        Equal(Encoding.UTF8.GetString(store.Read(SampleDocuments.LayoutLogPath)!), good, "the sample log that carries a layout");
        // The same log with a wrong final hash, with a layout the validator refuses, and with a view and preferences.
        string hash = good.Substring(good.IndexOf("\"hash\":\"", StringComparison.Ordinal) + 8, 64);
        Put("wrong-hash" + SampleDocuments.LogExtension, good.Replace(hash, new string('0', 64)));
        Put("no-views" + SampleDocuments.LogExtension, SampleDocuments.LogText(DocumentTestModel, demo.States[0], moves, "00:12:34", carried.Replace("\"pair\"]", "\"editor\"]")));
        Put("carried" + SampleDocuments.LogExtension, good.Substring(0, good.Length - 1) + ",\"view\":{\"projection\":\"other\"},\"preferences\":{\"density\":\"compact\",\"labels\":false}}");
        var set = new DocumentSet(store, compiler);
        Document Open(string path) => set.Open(path) ?? throw new Exception(path + " did not open");
        static string Pane(Document document) => "document:" + document.Id;

        // Where the row is offered.
        Equal(LogLayout.Reason(set.Active, frame, null, null), LogLayout.NeedsLog, "the row on the Session tab");
        Document script = Open("census.6cs"); Equal(LogLayout.Reason(script, frame, Pane(script), null), LogLayout.NeedsLog, "the row on a script");
        Document plain = Open(SampleDocuments.MidLogPath);
        Check(plain.Passes(LogLayout.Gate) && LogLayout.Of(plain) == null, "the plain sample log carries a layout"); Equal(LogLayout.Reason(plain, frame, Pane(plain), null), LogLayout.NoLayout, "the row on a log with no layout");
        Document other = Open(SampleDocuments.OtherModelLogPath);
        Check(!other.Passes(LogLayout.Gate) && LogLayout.Of(other) == carried, "the other model's log passes model_match or carries no layout");
        Equal(LogLayout.Reason(other, frame, Pane(other), null), "the log does not pass model_match: model identity does not match", "the row on another model's log");
        Document log = Open(SampleDocuments.LayoutLogPath);
        Check(log.Verified && log.Passes(LogLayout.Gate) && LogLayout.Of(log) == carried, "the sample log's layout is not read");
        Equal(LogLayout.Reason(log, frame, Pane(log), null), null, "the row on a log that passes model_match");
        Equal(LogLayout.Reason(log, frame, Pane(log), "stacked"), LogLayout.NoArgument, "the row with an argument");
        // model_match alone: a log whose final hash fails is no checked log, and still lends its layout.
        Document wrong = Open("wrong-hash" + SampleDocuments.LogExtension);
        Check(!wrong.Verified && wrong.Passes(LogLayout.Gate) && !wrong.Passes("final_hash"), "the wrong-hash log's gates");
        Equal(LogLayout.Reason(wrong, frame, Pane(wrong), null), null, "the row on a log that fails only its final hash");
        Equal(new LogImport().Reason(wrong, null), "the file check did not pass: final hash does not match", "the import on the same log");
        // One validator: a layout the frame's own check refuses is refused whole, and nothing moves.
        Document broken = Open("no-views" + SampleDocuments.LogExtension); string before = frame.Store();
        Equal(LogLayout.Reason(broken, frame, Pane(broken), null), "the stored arrangement leaves out the Global and Local views", "the row on a log whose layout is refused");
        Check(frame.Store() == before && frame.Refusal == null, "a refused layout moved the frame");

        // The row runs: the log's pane is open, as a host shows it, and the layout history is tracked.
        Check(frame.Drop(Pane(log), FrameModel.Pair, DropZone.Right), "the log's pane did not open");
        var history = new LayoutHistory(); var tracker = new LayoutTracker(id => id, () => { }, history);
        tracker.Track(() => new[] { "look", "solve", frame.Store(), "off", "keys" }, parts => frame.Apply(parts[2]));
        before = frame.Store(); int steps = history.Steps.Count; bool applied = false;
        Equal(LogLayout.Reason(log, frame, Pane(log), null), null, "the row with the log's pane open");
        tracker.Run(LogLayout.StepName(log), () => applied = LogLayout.Apply(frame, LogLayout.Of(log)!, Pane(log)));
        Check(applied && frame.PairArrangement == "stacked" && Math.Abs(frame.PairRatio - .3) < 1e-9, "the log's layout is not the frame's");
        Check(frame.IsOpen(Pane(log)) && PaneMoves.Describe(frame.Centre) == "[pair | " + Pane(log) + "]", "the log's pane did not stay at the right of the views: " + PaneMoves.Describe(frame.Centre));
        Check(history.Steps.Count == steps + 1 && history.Steps[history.Cursor].Name == "Layout of with-layout.sample-log", "the layout is not one step named after the log");
        Equal(LogLayout.Reason(log, frame, Pane(log), null), LayoutPreviews.Same, "the row when the layout is in force");
        Equal(tracker.Execute("layout.undo", null), null, "layout.undo"); Check(frame.Store() == before, "layout.undo did not take the log's layout back");
        Equal(LogLayout.Reason(log, frame, Pane(log), null), null, "the row after layout.undo");
        // A maximised pair is no part of a stored layout: the log's layout ends it, so the row is offered.
        Check(LogLayout.Apply(frame, LogLayout.Of(log)!, Pane(log)) && frame.SetPairMaximised(true), "the pair is not maximised");
        Equal(LogLayout.Reason(log, frame, Pane(log), null), null, "the row with the pair maximised over the same layout");

        // The log's view and preferences are never read: a log that carries all three gives its layout alone.
        Document all = Open("carried" + SampleDocuments.LogExtension);
        Check(all.Text.Contains("\"view\"") && all.Text.Contains("\"preferences\"") && LogLayout.Of(all) == carried, "the log that carries a view and preferences gives more than its layout");
        // The gate is of the bytes the log has now: a changed log is not checked until it is compiled again.
        Check(frame.SetPairMaximised(false) && frame.Apply(before), "the frame did not go back"); Equal(LogLayout.Reason(all, frame, Pane(all), null), null, "the row on the log that carries all three");
        Equal(set.Edit(all.Id, all.Text + " "), null, "editing the log");
        Equal(LogLayout.Reason(all, frame, Pane(all), null), "the log does not pass model_match: not compiled yet", "the row on a log changed since its check");
        Equal(LogLayout.UsedLine(log), "Using the layout of with-layout.sample-log; the view and the preferences are as they were", "what the row says");

        // The sample logs' layout: the first layout's own with the two main views the other way; a legal arrangement.
        WorkspaceSet presets = WorkspaceSet.Parse(Read("data/design/workspaces.json"));
        string sample = LogLayout.Sample(presets) ?? throw new Exception("the sample logs have no layout");
        FrameModel own = Desk(), lent = Desk();
        Check(own.Apply(presets.Stored[presets.Order[0]]) && lent.Apply(sample), "the sample layout is refused");
        Check(own.PairArrangement == "side" && lent.PairArrangement == "stacked" && Math.Abs(own.PairRatio - lent.PairRatio) < 1e-9 && PaneMoves.Describe(own.Centre) == PaneMoves.Describe(lent.Centre), "the sample layout is not the first layout with the views stacked");
        // A store that is given no layout holds the sample logs it always held.
        Check(D03DSample().Store.Read(SampleDocuments.LayoutLogPath) == null && D03DSample().Store.Read(SampleDocuments.OtherModelLogPath) == null, "a store with no layout holds the layout logs");
        // The draft row: a workspace row with no key, as the other layout rows.
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Check(!registry.Commands.ContainsKey(LogLayout.Row), "the frozen table has the row");
        registry.AddRows(Read("data/design/command-rows-d03.json"));
        Check(registry.Commands[LogLayout.Row] is { Label: "Use this log's layout", Kind: "workspace" }, "the draft row is not a workspace row named as the ADR names it");
    }

    // D12 (ADR-D03.42; ADR-D01.83; T4-Q5 (1); D03-E-21; CR-D03-19): comparing two logs. Two checked logs are laid
    // side by side by a drop at an edge of the pane of the log shown. The result names its two levels, the saved
    // state and the history, and reads "equal" or "different" at each; where the saved states differ it gives each
    // orbit's differing slots, and it gives the last entry the two logs share. An orbit that is unknown in either
    // saved state is never read as equal. The comparison reads the two logs and changes nothing.
    private static void D03D12TwoLogsCompareAtTheLevelNamed()
    {
        var (store, compiler, demo) = D03DSample();
        SolvingState mid = demo.States[0], end = demo.States[1];
        void Put(string name, SolvingState state, params string[] moves) =>
            store.Write(name + SampleDocuments.LogExtension, Encoding.UTF8.GetBytes(SampleDocuments.LogText(DocumentTestModel, state, moves, "00:10:00")));
        Put("twin", end, "C01 R01", "C02 R02", "C03 R03");
        Put("route", end, "C01 R01", "C09 R09");
        Put("apart", end, "C07 R07");
        Put("mid-twin", mid, "C01 R01", "C02 R02");
        var set = new DocumentSet(store, compiler);
        Document Open(string path) => set.Open(path) ?? throw new Exception(path + " did not open");
        Document Log(string name) => Open(name + SampleDocuments.LogExtension);
        Document midLog = Log("mid"), endLog = Log("endgame"), bad = Log("bad-hash"), twin = Log("twin"), route = Log("route"), apart = Log("apart"), midTwin = Log("mid-twin");
        Document script = Open("census.6cs"), session = set.Documents[0];
        Check(midLog.Facts != null && endLog.Facts != null && twin.Facts != null && bad.Facts == null, "the sample logs are not checked as the sample says");
        int index = demo.Index, revision = end.Revision; string[] digests = set.Documents.Select(document => document.Digest).ToArray();

        // Who is compared: two checked logs, and never a log with itself.
        Equal(LogCompare.Reason(session, endLog, DropZone.Right), LogCompare.NeedsLog, "a comparison from the Session tab");
        Equal(LogCompare.Reason(script, endLog, DropZone.Right), LogCompare.NeedsLog, "a comparison from a script");
        Equal(LogCompare.Reason(midLog, null, DropZone.Right), LogCompare.NeedsOther, "a comparison with no other log");
        Equal(LogCompare.Reason(midLog, script, DropZone.Right), LogCompare.NeedsOther, "a comparison with a script");
        Equal(LogCompare.Reason(midLog, midLog, DropZone.Right), LogCompare.Itself, "a log compared with itself");
        Equal(LogCompare.Reason(midLog, bad, DropZone.Right), "a comparison needs two checked logs: bad-hash.sample-log is not checked: final hash does not match", "a comparison with a log whose check failed");
        Equal(LogCompare.Reason(bad, midLog, DropZone.Left), "a comparison needs two checked logs: bad-hash.sample-log is not checked: final hash does not match", "a comparison from a log whose check failed");
        Check(LogCompare.Compare(midLog, bad) == null && LogCompare.Compare(bad, midLog) == null, "a log whose check failed was compared");
        foreach (DropZone edge in new[] { DropZone.Left, DropZone.Right, DropZone.Top, DropZone.Bottom })
            Equal(LogCompare.Reason(midLog, endLog, edge), null, "two checked logs at the " + edge + " edge");
        Equal(LogCompare.Reason(midLog, endLog, DropZone.Tab), LogCompare.AtAnEdge, "two logs as tabs of one pane");
        // A tab dragged over the panes: only the pane of the log shown takes it, at an edge; who is compared is said first.
        Equal(LogCompare.DropReason(midLog, endLog, true, DropZone.Left), null, "the drop at an edge of the log shown");
        Equal(LogCompare.DropReason(midLog, endLog, true, DropZone.Tab), LogCompare.AtAnEdge, "the drop in the middle of the log shown");
        Equal(LogCompare.DropReason(midLog, endLog, false, DropZone.Left), LogCompare.OnTheLog, "the drop on another pane");
        Equal(LogCompare.DropReason(midLog, endLog, false, DropZone.Tab), LogCompare.OnTheLog, "the drop in the middle of another pane");
        Equal(LogCompare.DropReason(session, endLog, false, DropZone.Left), LogCompare.NeedsLog, "the drop with no log shown");
        Equal(LogCompare.DropReason(midLog, midLog, true, DropZone.Left), LogCompare.Itself, "the shown log's own tab dropped on its pane");
        Check(LogCompare.DropReason(midLog, bad, true, DropZone.Tab)!.StartsWith(LogCompare.NotChecked, StringComparison.Ordinal), "an unchecked log's drop does not say so first");

        // The row's argument: the other log's name, and an edge before a colon.
        Equal(LogCompare.Read("endgame.sample-log"), (DropZone.Right, (string?)"endgame.sample-log"), "a name alone");
        Equal(LogCompare.Read("left:endgame.sample-log"), (DropZone.Left, (string?)"endgame.sample-log"), "an edge and a name");
        Equal(LogCompare.Read(" up : endgame.sample-log "), (DropZone.Top, (string?)"endgame.sample-log"), "an edge and a name with spaces");
        Equal(LogCompare.Read("down:x"), (DropZone.Bottom, (string?)"x"), "the bottom edge");
        Equal(LogCompare.Read("right:x"), (DropZone.Right, (string?)"x"), "the right edge");
        Equal(LogCompare.Read(null), (DropZone.Right, (string?)null), "no argument");
        Equal(LogCompare.Read("left:"), (DropZone.Left, (string?)null), "an edge with no name");
        Equal(LogCompare.Read("nowhere:x"), (DropZone.Right, (string?)"nowhere:x"), "a colon after a word that is no edge");
        foreach ((string word, DropZone zone, _) in PaneMoves.Edges) Equal(LogCompare.Read(LogCompare.EdgeWord(zone) + ":x").Zone, zone, "the edge word " + word);

        // Equal at both levels: two logs of one saved state with one history.
        LogComparison same = LogCompare.Compare(endLog, twin)!;
        Check(same.StatesEqual && same.HistoriesEqual && same.Orbits.Count == 0 && same.Shared == 3 && same.LastShared == "C03 R03", "two logs of one state and one history do not read equal");
        Sequence(same.Lines, new[] { "endgame.sample-log and twin.sample-log", "Saved state: equal", "History: equal, 3 entries" });
        Equal(same.Said, "Compared endgame.sample-log and twin.sample-log: saved state equal, history equal", "what the frame says of two equal logs");
        // Equal at the saved state, differ at the history: another route to the same state. The last shared entry is named.
        LogComparison routes = LogCompare.Compare(endLog, route)!;
        Check(routes.StatesEqual && !routes.HistoriesEqual && routes.Shared == 1, "two routes to one state");
        Sequence(routes.Lines, new[]
        {
            "endgame.sample-log and route.sample-log", "Saved state: equal", "History: different; the last shared entry is 1, C01 R01",
            "endgame.sample-log: 3 entries; route.sample-log: 2 entries",
        });
        Equal(routes.Said, "Compared endgame.sample-log and route.sample-log: saved state equal, history different", "what the frame says of two routes");
        LogComparison none = LogCompare.Compare(endLog, apart)!;
        Check(none.Shared == 0 && none.LastShared == null, "two logs that share no entry");
        Equal(none.HistoryLine, "History: different; the logs share no entry", "the history of two logs that share no entry");
        Equal(none.EntriesLine, "endgame.sample-log: 3 entries; apart.sample-log: 1 entry", "the lengths of two histories");

        // Differ at the saved state: each orbit's differing slots, in orbit-id and slot-id order, against a scan of every slot.
        LogComparison apartStates = LogCompare.Compare(midLog, endLog)!;
        Check(!apartStates.StatesEqual && apartStates.StatesDiffer && !apartStates.HistoriesEqual && apartStates.Shared == 2 && apartStates.LastShared == "C02 R02", "the mid log and the endgame log");
        var scanned = new List<(int Orbit, int[] Slots)>(); var unknown = new List<int>();
        foreach (OrbitFacts orbit in Atlas.Orbits)
        {
            if (!mid.Residuals[orbit.Id].Known || !end.Residuals[orbit.Id].Known) { unknown.Add(orbit.Id); continue; }
            IReadOnlyDictionary<int, int> a = mid.Displaced(orbit.Id), b = end.Displaced(orbit.Id);
            int[] slots = Enumerable.Range(0, orbit.Pieces).Where(slot => (a.TryGetValue(slot, out int x) ? x : slot) != (b.TryGetValue(slot, out int y) ? y : slot)).ToArray();
            if (slots.Length > 0) scanned.Add((orbit.Id, slots));
        }
        Check(scanned.Count > 1 && unknown.Count == 1, "the sample states do not differ in several orbits with one unknown: " + scanned.Count + ", " + unknown.Count);
        Sequence(apartStates.Differing.Select(orbit => orbit.Orbit), scanned.Select(orbit => orbit.Orbit));
        foreach ((OrbitDifference found, (int Orbit, int[] Slots) wanted) in apartStates.Differing.Zip(scanned)) Sequence(found.Slots, wanted.Slots);
        Sequence(apartStates.Orbits.Select(orbit => orbit.Orbit), apartStates.Orbits.Select(orbit => orbit.Orbit).OrderBy(orbit => orbit));
        Sequence(apartStates.Orbits.Where(orbit => orbit.Unknown).Select(orbit => orbit.Orbit), unknown);
        int total = scanned.Sum(orbit => orbit.Slots.Length);
        Equal(apartStates.StateLine, FormattableString.Invariant($"Saved state: different in {scanned.Count} orbits, {total} slots; 1 orbit unknown"), "the saved-state level of two logs that differ");
        Equal(apartStates.HistoryLine, "History: different; the last shared entry is 2, C02 R02", "the history level of the mid and the endgame log");
        Equal(apartStates.EntriesLine, "mid.sample-log: 2 entries; endgame.sample-log: 3 entries", "the two histories' lengths");
        Equal(apartStates.Said, "Compared mid.sample-log and endgame.sample-log: saved state different, history different", "what the frame says of two logs that differ");
        Sequence(apartStates.Lines, new[] { apartStates.Title, apartStates.StateLine, apartStates.HistoryLine, apartStates.EntriesLine! }.Concat(apartStates.Orbits.Select(orbit => orbit.Words)));
        Equal(apartStates.Lines.Count, 4 + scanned.Count + 1, "one line for each orbit that differs or is unknown");
        // An orbit's line: its name, the count, the first slots and the rest counted.
        Equal(new OrbitDifference(3, new[] { 5 }).Words, "O03: 1 slot: 5", "an orbit with one differing slot");
        Equal(new OrbitDifference(3, new[] { 1, 2, 3, 4, 5, 6 }).Words, "O03: 6 slots: 1, 2, 3, 4, 5, 6", "an orbit whose slots all fit");
        Equal(new OrbitDifference(12, new[] { 1, 2, 3, 4, 5, 6, 7, 8 }).Words, "O12: 8 slots: 1, 2, 3, 4, 5, 6 and 2 more", "an orbit with more slots than a line names");
        Equal(new OrbitDifference(20, Array.Empty<int>(), true).Words, "O20: unknown, not compared", "an unknown orbit");

        // Unknown is never equal: two logs of one saved state with an unknown orbit read "not known" there.
        LogComparison unknowns = LogCompare.Compare(midLog, midTwin)!;
        Check(!unknowns.StatesEqual && !unknowns.StatesDiffer && unknowns.UnknownOrbits == 1 && unknowns.HistoriesEqual, "an unknown orbit was read as equal or as differing");
        Sequence(unknowns.Lines, new[]
        {
            "mid.sample-log and mid-twin.sample-log", "Saved state: not known; 1 orbit unknown", "History: equal, 2 entries", OrbitAtlas.Name(unknown[0]) + ": unknown, not compared",
        });
        Equal(unknowns.Said, "Compared mid.sample-log and mid-twin.sample-log: saved state not known, history equal", "what the frame says where an orbit is unknown");

        // The drop the shell makes: the other log's pane at the edge named of the pane of the log shown.
        static string Pane(Document document) => "document:" + document.Id;
        foreach ((string word, string wanted) in new[]
        {
            ("right", "[pair | [document:mid.sample-log | document:endgame.sample-log]]"), ("left", "[pair | [document:endgame.sample-log | document:mid.sample-log]]"),
            ("up", "[pair | [document:endgame.sample-log / document:mid.sample-log]]"), ("down", "[pair | [document:mid.sample-log / document:endgame.sample-log]]"),
        })
        {
            var frame = new FrameModel(); Check(frame.Drop(Pane(midLog), FrameModel.Pair, DropZone.Right), "the shown log's pane did not open");
            DropZone zone = LogCompare.Read(word + ":" + endLog.Name).Zone;
            Check(LogCompare.Lay(frame, Pane(endLog), Pane(midLog), zone), "the compared log's pane did not open: " + frame.Refusal);
            Equal(PaneMoves.Describe(frame.Centre), wanted, "the two logs side by side, " + word);
            // The two logs take equal shares, and the views keep theirs.
            Check(frame.Centre.IsSplit && Math.Abs(frame.Centre.Ratio - .6) < 1e-9 && frame.Centre.B!.IsSplit && Math.Abs(frame.Centre.B.Ratio - .5) < 1e-9, "the two logs do not take equal shares, " + word);
            // The same lay again changes nothing: the row refuses it by that.
            FrameModel probe = LayoutPreviews.CopyOf(frame); string stored = frame.Store();
            Check(LogCompare.Lay(probe, Pane(endLog), Pane(midLog), zone) && probe.Store() == stored, "the same lay again changes the arrangement, " + word);
        }
        Equal(LogCompare.StepName(midLog, endLog), "Compare mid.sample-log with endgame.sample-log", "the layout step's name");

        // The result is of the two logs at the bytes they have: a change of either ends it.
        Check(apartStates.Of(midLog, endLog) && !apartStates.Of(endLog, midLog) && !apartStates.Of(midLog, twin), "the result is not of its two logs");
        Equal(set.Edit(twin.Id, twin.Text + " "), null, "editing the checked log");
        Check(!same.Of(endLog, twin) && LogCompare.Compare(endLog, twin) == null, "a log changed since its check is still compared");
        Equal(LogCompare.Reason(endLog, twin, DropZone.Right), "a comparison needs two checked logs: twin.sample-log is not checked: not compiled yet", "a comparison with a log changed since its check");

        // It reads: the session's state, the saved states and every other document are as they were.
        Check(demo.Index == index && end.Revision == revision, "a comparison changed the session");
        Sequence(set.Documents.Where(document => document != twin).Select(document => document.Digest), digests.Where((_, at) => set.Documents[at] != twin));

        // The draft row: a workspace row with no key.
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Check(!registry.Commands.ContainsKey(LogCompare.Row), "the frozen table has the row");
        registry.AddRows(Read("data/design/command-rows-d03.json"));
        Check(registry.Commands[LogCompare.Row] is { Label: "Compare with log", Kind: "workspace" }, "the draft row is not a workspace row");
    }

    // D9 (ADR-D03.39, .44; T4-Q3 (1); D03-E-12): Compile is Ctrl+B, in the D03 key overlay. The keymap has no context
    // of a document, so the key is bound at global: it reaches the editor and every document tab through the chain,
    // and on the Session tab the row says why nothing compiles. The chord is free in the defaults, the key sets and
    // the seat keys. Every document row of the frozen table has a handler, so a host offers each in every mode.
    private static void D03D9CompileIsCtrlBAndEveryDocumentRowHasAHandler()
    {
        CommandRegistry registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        string[] table = registry.Commands.Keys.Where(id => id.StartsWith("file.document.", StringComparison.Ordinal)).OrderBy(id => id, StringComparer.Ordinal).ToArray();
        Sequence(table, new[] { "file.document.close", "file.document.compile", "file.document.new", "file.document.open", "file.document.save", "file.document.save_as" }, "the table's document rows");
        Check(table.All(DocumentSet.Handles), "a document row of the table has no handler");
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" }) registry.AddRows(Read(rows));
        Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, defaults);
        const string compile = "file.document.compile", chord = "Ctrl+B";
        foreach (string? view in new string?[] { null, "global-view", "local-view" })
            foreach (string? mode in new string?[] { null, "editor", "preview" })
                Equal(keys.Resolve(chord, Keymap.Chain(mode == null ? null : new[] { mode }, view, null))?.Command, compile, chord + " in " + (mode ?? "no mode") + " on " + (view ?? "no view"));
        Sequence(keys.Bindings.Where(binding => binding.Command == compile).Select(binding => binding.Key + " " + binding.Context).ToArray(), new[] { "Ctrl+B global" }, "the compile row's keys");
        Equal(keys.KeysFor(compile, null), chord, "the key the palette shows on the row");
        Check(defaults.Bindings.All(binding => binding.Key != chord && binding.Command != compile), "the default keys bind the chord or the row");
        foreach (string file in System.IO.Directory.GetFiles(System.IO.Path.Combine(Root, "tools/looklab/data/design/keymaps"), "*.json"))
            Check(Keymap.Parse(System.IO.File.ReadAllText(file), registry, defaults).Bindings.All(binding => binding.Key != chord), System.IO.Path.GetFileName(file) + " binds the chord");
        SeatKeys seats = SeatKeys.Read(Read("data/design/keymap.json")) ?? throw new Exception("keymap.json has no seat keys");
        Check(seats.Retained.All(key => key.Key != chord) && seats.Held.All(seat => seat.Key != chord), "a seat key is the chord");
        // The row on the documents: the Session tab says why nothing compiles, and a script compiles. The key's notice
        // carries what the row said.
        var (store, compiler, _) = D03DSample();
        DocumentSet set = DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, "census.6cs"), store, compiler);
        string label = registry.Commands[compile].Label;
        Check(set.Activate("session"), "the Session tab is not activated");
        Equal(set.Unavailable(compile, null), "the session records live", "the compile row on the Session tab");
        Equal(KeyNotice.Line(chord, label, null, label + ": the session records live"), "Ctrl+B \u00b7 Compile document \u00b7 the session records live", "the key's notice on the Session tab");
        Check(set.Activate("census.6cs"), "the script is not activated");
        Equal(set.Unavailable(compile, null), null, "the compile row on a script");
        string said = set.Execute(compile, null);
        Check(set.Active.Lamp != CompileLamp.NotCompiled && said == set.Active.Lamp.Word(), "the compile row did not compile the script: " + said);
        Equal(KeyNotice.Line(chord, label, null, "compiled clean"), "Ctrl+B \u00b7 Compile document \u00b7 compiled clean", "the key's notice after a compile");
        // Outside sample mode the shell refuses each row with one reason; the palette shows it, and a key's notice
        // would cut it to the words it has left.
        const string waiting = "the document services are not in this build yet";
        Check(Read("../../renderer/shell/project/D02/ShellDocuments.cs").Contains("private const string Waiting = \"" + waiting + "\";", StringComparison.Ordinal), "the shell's reason outside sample mode changed");
    }

    // D10 (ADR-D03.40, .41; ADR-D01.82; T4-Q4 (1); D03-E-17): the import of a checked log, on sample data. The file
    // check gate: the document shown is a log whose check passed on the bytes it has now, and whose file did not
    // change on disk since. The confirm gate: the row asks, and only the press of the bar's Confirm imports; showing
    // another document, a change of the log and Cancel close the question. The import takes the log's facts only, so
    // the layout, the view and the preferences stay as they were, whatever the log carries.
    private static void D03D10AnImportIsConfirmedOnTheBarAndTakesOnlyTheLogsFacts()
    {
        var (store, compiler, demo) = D03DSample();
        // A log that carries a layout, a view and preferences of its own, as a real log may: the import reads none.
        var frame = new FrameModel(); frame.Drop("editor", FrameModel.Pair, DropZone.Right);
        var logs = new FrameModel(); Check(logs.SetPairArrangement("stacked", .3) && logs.Store() != frame.Store(), "the log's layout is the frame's");
        string carried = SampleDocuments.LogText(DocumentTestModel, demo.States[1], new[] { "C01 R01", "C02 R02", "C03 R03" }, "01:23:45");
        carried = carried.Substring(0, carried.Length - 1) + ",\"layout\":" + logs.Store() + ",\"view\":{\"projection\":\"other\"},\"preferences\":{\"density\":\"compact\",\"labels\":false}}";
        const string path = "carried" + SampleDocuments.LogExtension;
        store.Write(path, Encoding.UTF8.GetBytes(carried));
        DocumentSet set = DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, "census.6cs"), store, compiler);
        var gate = new LogImport(); int asked = 0; gate.Asked += () => asked++;

        // The file check gate.
        Equal(gate.Reason(set.Active, null), LogImport.NeedsLog, "the import on the Session tab");
        Check(set.Activate("census.6cs"), "the script is not shown"); Equal(gate.Reason(set.Active, null), LogImport.NeedsLog, "the import on a script");
        Check(set.Activate(SampleDocuments.BadLogPath), "the failed log is not shown");
        Equal(gate.Reason(set.Active, null), "the file check did not pass: final hash does not match", "the import on a log whose check failed");
        Document log = set.Open(path) ?? throw new Exception("the carried log did not open");
        Check(log.Facts is { Moves: 3, Time: "01:23:45" } && ReferenceEquals(log.Facts.Saved, demo.States[1]), "the carried log is not verified");
        Equal(gate.Reason(log, null), null, "the import on a checked log");
        Equal(gate.Reason(log, "confirm"), LogImport.NotAsked, "Confirm before the question"); Equal(gate.Reason(log, "cancel"), LogImport.NotAsked, "Cancel before the question");
        Equal(gate.Reason(log, "now"), LogImport.Words, "another word");

        // The confirm gate: the question, and what closes it.
        Equal(gate.Ask(log), "Import carried.sample-log? Confirm on the log's pane", "what asking says");
        Check(gate.Asking == log.Id && gate.AskingOf(log) && asked == 1, "the question is not open on the log");
        Equal(gate.Reason(log, null), LogImport.AskedAlready, "asking twice"); Equal(gate.Reason(log, " confirm "), null, "Confirm on the question"); Equal(gate.Reason(log, "cancel"), null, "Cancel on the question");
        // Only the bar's press confirms: no event, a palette row and a key import nothing, and the question stays.
        SolvingState before = demo.State; UserEvent bar = UserEvent.Click(LogImport.BarInput);
        Check(LogImport.IsBarPress(bar) && !LogImport.IsBarPress(UserEvent.Key(LogImport.BarInput)), "the bar's press is not a click named by the bar");
        foreach (UserEvent? other in new[] { null, UserEvent.Click("command palette"), UserEvent.Key("Enter") })
            Check(gate.Confirm(log, other) == null && gate.AskingOf(log) && ReferenceEquals(demo.State, before), "an import was confirmed by " + (other?.Input ?? "no user event"));
        Document mid = set.Documents.Single(d => d.Id == SampleDocuments.MidLogPath);
        Equal(gate.Reason(mid, "confirm"), LogImport.NotAsked, "Confirm on another log than the one asked about");
        gate.Shown(log); Check(gate.AskingOf(log) && asked == 1, "showing the asked log closed its question");
        gate.Shown(mid); Check(gate.Asking == null && asked == 2 && gate.Confirm(log, bar) == null, "showing another document did not close the question");
        gate.Ask(log); Check(gate.Close() && gate.Asking == null && !gate.Close() && asked == 4, "Cancel did not close the question once");
        // A change of the log: the question was of other bytes, and the file check no longer stands.
        gate.Ask(mid); Equal(set.Edit(mid.Id, mid.Text + " "), null, "editing the log");
        Check(!gate.AskingOf(mid) && gate.Confirm(mid, bar) == null, "a changed log is still asked about");
        gate.Shown(mid); Check(gate.Asking == null, "showing the changed log did not close its question");
        Equal(gate.Reason(mid, null), "the file check did not pass: not compiled yet", "the import on a log changed since its check");

        // Confirm on the bar: the host gets the log's facts, and on sample data the session shows the log's saved state.
        string layout = frame.Store();
        gate.Ask(log);
        LogFacts facts = gate.Confirm(log, bar) ?? throw new Exception("the bar's press did not confirm");
        Check(gate.Asking == null && facts == log.Facts, "Confirm left the question open or gave other facts");
        Check(!ReferenceEquals(demo.State, demo.States[1]) && LogImport.Sample(demo, facts) && ReferenceEquals(demo.State, demo.States[1]), "the session does not show the log's saved state");
        // What an import takes of a log is its facts: no layout, no view and no preferences, so none is applied.
        Sequence(typeof(LogFacts).GetProperties().Select(p => p.Name).OrderBy(n => n, StringComparer.Ordinal).ToArray(), new[] { "ModelIdentity", "Moves", "Saved", "Time" }, "what an import takes of a log");
        Check(frame.Store() == layout && frame.PairArrangement != "stacked", "the import changed the frame's layout");
        Equal(LogImport.ImportedLine(log, facts), "Imported carried.sample-log: 3 moves \u00b7 01:23:45; the layout, the view and the preferences are as they were", "what the import says");
        Equal(LogImport.CancelledLine(log), "Import cancelled: carried.sample-log", "what Cancel says");

        // A log whose file changed on disk since the exit: its check was of the kept version, not of the file.
        var (changedStore, changedCompiler, _) = D03DSample();
        DocumentSet changed = DocumentSet.Restore(SampleDocuments.ExitInventory(changedStore, changedCompiler, SampleDocuments.MidLogPath), changedStore, changedCompiler);
        Document disk = changed.Documents.Single(d => d.Id == SampleDocuments.MidLogPath);
        Check(disk.DiskText != null && disk.Facts != null, "the kept version of the changed log is not verified");
        Equal(new LogImport().Reason(disk, null), LogImport.OnDisk, "the import on a log changed on disk");
    }

    // D-F4: the echo rows logged since a reader's last read, its typed lines, results and errors left out; past the
    // console's cap only the lines still kept are given; the count goes on.
    private static void D03DTheEchoSinceTheLastDump()
    {
        var feedback = new FeedbackModel();
        feedback.Log(ConsoleRows.Write(ConsoleKind.Typed, "census.count()"));
        long seen = feedback.Logged;
        feedback.Log("operation.undo();");
        feedback.Log(ConsoleRows.Write(ConsoleKind.Result, "35"));
        feedback.Log("orbit.switch(\"O05\");");
        var (lines, now) = feedback.EchoedSince(seen);
        Sequence(lines, new[] { "operation.undo();", "orbit.switch(\"O05\");" }, "the echoes since the last read");
        Equal(now, 4L, "the count");
        Equal(feedback.EchoedSince(now).Lines.Count, 0, "nothing new");
        for (int i = 0; i < FeedbackModel.ConsoleKept + 10; i++) feedback.Log("step " + i + "();");
        var (late, total) = feedback.EchoedSince(now);
        Equal(late.Count, FeedbackModel.ConsoleKept, "past the cap, the lines still kept");
        Equal(late[^1], "step " + (FeedbackModel.ConsoleKept + 9) + "();", "the newest last");
        Equal(total, 4L + FeedbackModel.ConsoleKept + 10, "the count goes on past the cap");
    }

    // D-F1, D-F2: the rail's 35 cells in its draw order with their level or track word and their marks; the key map's
    // caps with their key, legend, drawn label (place or disclosure word added as the board draws them) and state.
    private static void D03DTheRailAndTheKeyMapAreDumpedAsDrawn()
    {
        var demo = new SolvingDemo(Atlas);
        foreach (bool byId in new[] { false, true })
        {
            var cells = OrbitRailModel.Cells(demo.State, byId);
            var rail = ScreenWords.Rail(cells, false);
            Equal(rail.Count, 35, "every cell");
            Sequence(rail.Select(c => (string)c["id"]!), cells.Select(c => c.Id), "the draw order");
            for (int i = 0; i < cells.Count; i++)
            {
                RailCell cell = cells[i]; var drawn = rail[i];
                Check(cell.Level is double level ? (double)drawn["level"]! == Math.Round(level, 3) && !drawn.ContainsKey("track")
                    : (string)drawn["track"]! == "unknown" && !drawn.ContainsKey("level"), "the level or track of " + cell.Id);
                Check((bool)drawn["solved"]! == cell.Solved && (bool)drawn["next"]! == cell.Next && (bool)drawn["working"]! == cell.Working, "the marks of " + cell.Id);
                Equal((string?)drawn["lock"], cell.Lock == OrbitLock.None ? null : Protections.Words(cell.Protection), "the lock of " + cell.Id);
            }
        }
        Check(ScreenWords.Rail(OrbitRailModel.Cells(demo.State, false), true).All(c => (string)c["track"]! == "undefined"), "an undefined rail");
        Check(ScreenWords.Rail(OrbitRailModel.Cells(demo.State, false), false).Any(c => c.ContainsKey("track")), "the mid-solve sample has an unknown orbit");

        string context = KeyMapModel.Where.Keys.First();
        var caps = ScreenWords.KeyCaps(new[]
        {
            new[] { new KeyCap("J", "J", 1, KeyCapState.Bound, false, "Twist", null), new KeyCap("K", "K", 1, KeyCapState.Unbound, false, null, null) },
            new[] { new KeyCap("L", "L", 1, KeyCapState.OutOfContext, false, "Undo", context), new KeyCap("M", "M", 1, KeyCapState.Disclosed, false, "Mark", null) { Changed = true } },
        });
        Equal(caps.Count, 4, "every cap");
        Sequence(caps.Select(c => (string?)c["label"]), new[] { "Twist", null, "Undo (" + KeyMapModel.Where[context] + ")", KeyDisclosure.Word + " · Mark" }, "the drawn labels");
        Sequence(caps.Select(c => (string)c["state"]!), new[] { "bound", "unbound", "out_of_context", "disclosed" }, "the states");
        Sequence(caps.Select(c => (int)c["row"]!), new[] { 0, 0, 1, 1 }, "the rows");
        Check((bool)caps[3]["changed"]! && !(bool)caps[0]["changed"]!, "the change mark");
    }

    // D4 (D03-E-02 part, D03-P-30 part): a pick's cell and sticker fill the Selection facts in PieceInspection.Line's
    // words; a fact set again keeps its place; a rail cell's entry sits under the orbit's name; the cells an output marks
    // name it, so a pick there reveals its line; no pick, or a cell no output marks, names none.
    private static void D03DAPickFillsSelectionFactsAndRevealsItsLine()
    {
        var piece = new PieceInspection(4021, 17, 117, false, null);
        Equal(PickFacts.Of(piece), ("cell 117", "sticker 17"), "a pick on the lattice");
        Check(piece.Line.Contains("cell 117", StringComparison.Ordinal) && piece.Line.Contains("sticker 17", StringComparison.Ordinal), "the words are not the piece line's");
        Equal(PickFacts.Of(piece with { Cell = null }), ("off lattice", "sticker 17"), "a pick off the lattice");
        Equal(PickFacts.Of(null), null, "no pick");

        var model = new InspectorModel();
        model.AddFact(PickFacts.Cells, "Cells", "1"); model.AddFact(PickFacts.Slots, "Sticker slots", "433"); model.AddFact("selection.source", "Chosen by", "the current twist");
        int changes = 0; model.Changed += () => changes++;
        model.SetFact(PickFacts.Cells, "Cells", "cell 117");
        Sequence(model.Fields.Select(f => f.Id), new[] { PickFacts.Cells, PickFacts.Slots, "selection.source" }, "a fact set again moved");
        Equal(model[PickFacts.Cells].Display, "cell 117", "the fact's words");
        Equal(model["selection.source"].Display, "the current twist", "Chosen by keeps its words");
        model.SetFact(PickFacts.Orbit, "O05", "O05 · trivial · 120 pieces");
        Check(model[PickFacts.Orbit].Label == "O05" && model[PickFacts.Orbit].IsFact, "the orbit's entry");
        model.RemoveFact(PickFacts.Orbit); model.RemoveFact(PickFacts.Orbit);
        Check(model.Fields.All(f => f.Id != PickFacts.Orbit) && changes == 3, "the fact was not removed once");

        var outputs = new OutputCells();
        outputs.Mark("script.mounts.annotate_ring", new[] { 117 });
        Equal(outputs.At(117), "script.mounts.annotate_ring", "the output that marks the cell");
        Equal(outputs.At(118), null, "a cell no output marks"); Equal(outputs.At(null), null, "off the lattice or no pick");
        outputs.Mark("script.mounts.annotate_ring", new[] { 118 });
        Check(outputs.At(117) == null && outputs.At(118) == "script.mounts.annotate_ring", "a mark again keeps its old cells");
        outputs.Clear("script.mounts.annotate_ring");
        Equal(outputs.At(118), null, "a cleared output still marks");
    }

    // D4 (D03-E-01): the sample caret states give one demo state for each line of their script; the caret's line names
    // the state after it, another program none; a file that names an unknown state is refused.
    private static void D03DCaretShowsTheStateAfterItsLine()
    {
        var demo = new SolvingDemo(Atlas);
        var known = demo.States.Select(s => s.Id).ToHashSet();
        CaretStates caret = CaretStates.Parse(Read("data/samples/caret-states.json"), known);
        int lines = Read("data/samples/" + caret.Program).Split('\n').Length - (Read("data/samples/" + caret.Program).EndsWith('\n') ? 1 : 0);
        Equal(caret.States.Count, lines, "one state for each line of " + caret.Program);
        Check(caret.States.Distinct().Count() > 1, "the caret states never change");
        for (int line = 1; line <= lines; line++)
        {
            string? state = caret.StateAt(caret.Program, line);
            Check(state != null && known.Contains(state) && demo.Show(state) && demo.State.Id == state, $"line {line} names no demo state");
        }
        Equal(caret.StateAt(caret.Program, lines + 5), caret.States[^1], "a line past the end");
        Equal(caret.StateAt(caret.Program, 0), null, "no line");
        Equal(caret.StateAt("census.6cs", 1), null, "another program");
        Refuse(() => CaretStates.Parse("{\"format\": \"magic600-caret-states/1\", \"program\": \"sweep.6cs\", \"states\": [\"solved\"]}", known), "sweep.6cs");
        Refuse(() => CaretStates.Parse("{\"format\": \"other/1\", \"program\": \"sweep.6cs\", \"states\": [\"mid\"]}", known), "caret-states");
    }

    // D5 (D03-E-07): a rail orbit and a Library macro drag into the editor as typed references.
    private static void D03DRailOrbitsAndMacrosAreReferences()
    {
        Equal(SixCsService.Reference("orbit", OrbitAtlas.Name(5)), $"orbit(\"{OrbitAtlas.Name(5)}\")", "an orbit");
        Equal(SixCsService.Reference("macro", "Three-cycle on roles(Target 1, A 2, B 3)"), "macro(\"Three-cycle on roles(Target 1, A 2, B 3)\")", "a macro");
        Equal(SixCsService.Reference("macro", "say \"hi\" \\ there"), "macro(\"say \\\"hi\\\" \\\\ there\")", "a macro name's quotes and backslashes");
        // D18: a sticker is a kind beside the cell's; a kind the service does not know is refused.
        Equal(SixCsService.Reference("sticker", "41"), "sticker(41)", "a sticker");
        Refuse(() => SixCsService.Reference("piece", "1"), "piece");
    }

    // D5 (D03-P-41, ADR-D01.33): a long Problems list builds only the rows in view, and the room above and below keeps
    // the list's full height; a short one builds every row.
    private static void D03DProblemsBuildOnlyRowsInView()
    {
        Equal(FeedbackWindow.Of(FeedbackWindow.Built, 20, 400, 100), (0, FeedbackWindow.Built, 0.0, 0.0), "a short list");
        Equal(FeedbackWindow.Of(0, 20, 0, 100), (0, 0, 0.0, 0.0), "an empty list");
        // Find Last Error in a long list scrolls to its row; a short list builds every row and needs no scroll.
        var ids = Enumerable.Range(1, 500).ToList();
        Equal(FeedbackWindow.Offset(ids, 401, 20), 8000, "the found row's place");
        Equal(FeedbackWindow.Offset(ids, 9999, 20), null, "a row the list does not hold");
        Equal(FeedbackWindow.Offset(ids.Take(FeedbackWindow.Built).ToList(), 3, 20), null, "a short list");
        foreach (double offset in new[] { 0.0, 20 * 500.0, 20 * 9990.0 })
        {
            var (first, count, above, below) = FeedbackWindow.Of(10_000, 20, offset, 200);
            Check(count < 30, $"{count} rows built for a view of 10 at {offset}");
            Equal(above + count * 20 + below, 10_000 * 20.0, "the list keeps its height");
            Check(first * 20 <= offset && (first + count) * 20 >= Math.Min(offset + 200, 10_000 * 20), $"the rows in view at {offset} are not built");
        }
    }

    // D5 (D03-P-35, ADR-D01.27): a long task's end is one status flash, with its state and name, and progress is none.
    private static void D03DCompletionFlashOncePerTask()
    {
        var feedback = new FeedbackModel(); var flashes = new List<string>();
        feedback.Ended += task => flashes.Add(TaskFlash.Words(task));
        TaskItem census = feedback.Start("orbit census (sample)", "tasks", true), other = feedback.Start("render", "tasks", false);
        Check(feedback.Progress(census.Id, .5) && flashes.Count == 0, "progress flashed");
        Check(feedback.Finish(census.Id, true) && !feedback.Finish(census.Id, true) && !feedback.Cancel(census.Id), "an ended task ended again");
        Check(feedback.Cancel(other.Id), "the cancel did not end the task");
        Sequence(flashes, new[] { "Task ok: orbit census (sample)", "Task cancelled: render" }, "the flashes");
    }

    // D5 (D03-L-01, R4): the F1 card's words stay within its budget for every glossary term and every command, the
    // title, the figure's line and basis and the Learn link counted; Learn's page within its own.
    private static void D03DHelpCardKeepsItsWordBudget()
    {
        HelpCatalog help = D02HelpGlossary(out CommandRegistry commands);
        var topics = help.Levels.SelectMany(level => level.Terms).Concat(commands.Order.Select(id => help.Resolve(id)!).Where(t => t != null)).ToList();
        Check(topics.Count > 50, "too few topics to check");
        var learn = new LearnModel(help);
        foreach (HelpTopic topic in topics)
        {
            HelpCardModel card = help.Card(topic);
            int words = HelpText.Words(topic.Title) + HelpText.Words(card.Reading.Body) + HelpText.Words(card.Reading.FigureLine)
                + HelpText.Words(card.Reading.Figure?.Basis ?? "") + HelpText.Words(HelpCardModel.LearnLabel);
            Check(words <= HelpCatalog.CardWords, $"the card of {topic.Id} has {words} words");
            if (topic.Kind != HelpTopicKind.Term) continue;
            Check(learn.Select(topic.Id), "Learn lacks " + topic.Id);
            HelpReading page = learn.Selected!;
            int pageWords = HelpText.Words(topic.Title) + HelpText.Words(page.Body) + HelpText.Words(page.FigureLine)
                + HelpText.Words(page.Figure?.Basis ?? "") + HelpText.Words(learn.LevelName);
            Check(pageWords <= HelpCatalog.LearnWords, $"Learn's page of {topic.Id} has {pageWords} words");
        }
    }

    private static (MemoryDocumentStore Store, SampleDocumentCompiler Compiler, SolvingDemo Demo) D03DSample()
    {
        var demo = new SolvingDemo(Atlas);
        MemoryDocumentStore store = SampleDocuments.Store(DocumentTestModel, demo.States,
            new Dictionary<string, string> { ["census.6cs"] = "edition sample", ["sweep.6cs"] = "edition sample\n}" });
        return (store, new SampleDocumentCompiler(DocumentTestModel, demo.States), demo);
    }

    // D3 (D03-E-13, rev6 R-3): the restore at start, on the sample store: the documents open at the sample's exit come
    // back in their order with their contents at exit; the file changed since keeps both versions and says so.
    private static void D03DDocumentsRestoreWithTheDiskMark()
    {
        var (store, compiler, _) = D03DSample();
        byte[] before = store.Read("sweep.6cs")!;
        DocumentSet set = DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, "sweep.6cs"), store, compiler);
        Sequence(set.Documents.Select(d => d.Id), new[] { "session" }.Concat(SampleDocuments.OpenAtExit), "the restored documents");
        Equal(set.Active.Id, "session", "the active document at exit");
        Document sweep = set.Documents.Single(d => d.Id == "sweep.6cs");
        Check(!sweep.Dirty && sweep.Text == Encoding.UTF8.GetString(before), "the contents at exit are not kept");
        Equal(sweep.DiskText, Encoding.UTF8.GetString(store.Read("sweep.6cs")!), "the file on disk is not kept beside them");
        Check(sweep.Signature(null, false).Tip.EndsWith(" · changed on disk since; both versions kept", StringComparison.Ordinal), "the tab does not say so");
        Check(set.Documents.Where(d => d.Id != "sweep.6cs").All(d => d.DiskText == null && !d.Dirty), "an unchanged file is marked");
        Document mid = set.Documents.Single(d => d.Id == SampleDocuments.MidLogPath);
        Check(mid.Verified && set.Documents.Single(d => d.Id == SampleDocuments.BadLogPath).ReadOnly, "the restored logs did not compile");
        Equal(set.Documents.Single(d => d.Id == "census.6cs").Lamp, CompileLamp.NotCompiled, "a restored script is compiled");
        // Nothing is written to a document's file until the solver saves.
        int writes = store.Writes;
        DocumentSet.Restore(set.ExitInventory(), store, compiler);
        Equal(store.Writes, writes, "the restore wrote a file");
    }

    // D3 (D03-E-15): the compile problems go to the shared Problems tab under their document, a script's with its line.
    private static void D03DDocumentProblemsGoToTheSharedTab()
    {
        var (store, compiler, _) = D03DSample();
        DocumentSet set = DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, "census.6cs"), store, compiler);
        DocumentFeedback bad = set.Feedback().Single();
        Equal(bad, new DocumentFeedback(SampleDocuments.BadLogPath, 0, "final hash does not match"), "the failed log's gate");
        set.Activate("sweep.6cs");
        Equal(set.Execute("file.document.compile", null), "compiled with problems");
        DocumentFeedback script = set.Feedback().Single(row => row.Source == "sweep.6cs");
        Check(script.Line == 2 && script.Text.Contains("closes nothing", StringComparison.Ordinal) && !script.Text.StartsWith("line ", StringComparison.Ordinal),
            $"the script's problem reads {script}");
        Equal(set.Feedback().Count, set.Problems().Count, "one row for each problem");
        var shared = new FeedbackModel();
        foreach (DocumentFeedback row in set.Feedback()) shared.Report(Severity.Error, row.Text, row.Source, row.Line);
        Check(shared.Problems.Any(p => p.Source == "sweep.6cs" && p.Line == 2) && shared.Count(Severity.Error) == 2, "the shared tab lacks a row");
    }

    // D3 (D03-E-20): file.document.open with an argument: an open document by path, id or name is activated (so one
    // in the overflow list is reached from the palette); a file is read; a search that matches open documents opens
    // the list; anything else is missing.
    private static void D03DOpenRoutesToTheList()
    {
        var (store, compiler, _) = D03DSample();
        DocumentSet set = DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, "census.6cs"), store, compiler);
        Document untitled = set.New(DocumentKind.Script);
        Equal(set.Route("census.6cs"), OpenRoute.Activate);
        Equal(set.Route(untitled.Id), OpenRoute.Activate);
        Equal(set.Route("Untitled script 1"), OpenRoute.Activate);
        Equal(set.Route("sample-log"), OpenRoute.List);
        Equal(set.Route("nothing open"), OpenRoute.Missing);
        Equal(set.Route(" "), OpenRoute.Missing);
        set.Activate("session");
        Equal(set.Execute("file.document.open", "Untitled script 1"), "opened Untitled script 1");
        Equal(set.Active, untitled, "the named document is not active");
        store.Write("extra.6cs", Encoding.UTF8.GetBytes("edition sample"));
        Equal(set.Route("extra.6cs"), OpenRoute.Read);
        Equal(set.Execute("file.document.open", "nothing open"), "file missing · nothing open");
        Check(set.Search("sample-log").Count == 3, "the list's search");
    }

    // D3 (D03-E-18, rev6): a log's signature is 35 ticks in the rail's order, each the orbit's residual level as the
    // rail computes it, so a longer tick means more is left; a solved orbit shows the solved mark and no length.
    private static void D03DLogTicksFollowR6()
    {
        var (store, compiler, demo) = D03DSample();
        DocumentSet set = DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, "census.6cs"), store, compiler);
        foreach (string path in new[] { SampleDocuments.MidLogPath, SampleDocuments.EndgameLogPath })
        {
            Document log = set.Documents.Single(d => d.Id == path);
            SolvingState saved = log.Compile!.Facts!.Saved;
            foreach (bool byId in new[] { false, true })
            {
                IReadOnlyList<RailCell> ticks = log.Signature(demo.States[2], byId).Ticks!;
                Equal(ticks.Count, 35, "35 ticks");
                Sequence(ticks, OrbitRailModel.Cells(saved, byId), "the ticks are not the rail of the saved state");
                Sequence(ticks.Select(t => t.Orbit), OrbitRailModel.Order(saved.Atlas, byId), "the rail's order");
                foreach (RailCell tick in ticks)
                {
                    OrbitResidual r = saved.Residuals[tick.Orbit];
                    Equal(tick.Solved, r.ExactlySolved, "the solved mark of " + tick.Id);
                    Equal(tick.Level, r.Level(saved.Atlas.Orbits[tick.Orbit].Pieces), "the level of " + tick.Id);
                    if (tick.Solved) Check(tick.Level is null or 0, "a solved orbit draws a length");
                    if (tick.Level is double level && r.NotHome is int left) Check(level == Math.Clamp(left / (double)saved.Atlas.Orbits[tick.Orbit].Pieces, 0, 1), "a longer tick is not more left");
                }
            }
        }
        Check(set.Documents.Single(d => d.Id == SampleDocuments.BadLogPath).Signature(null, false).Ticks == null, "a failed log shows ticks");
    }

    // D3 (D03-E-03): an inline output collapses and expands, and stays collapsed when its result is computed again.
    private static void D03DInlineOutputsCollapse()
    {
        var store = new ResultStore();
        var entry = new ScriptEntry("census", "count", ScriptKind.Read, 3);
        store.Set(entry, "35 orbits");
        Check(store.Toggle("script.census.count") && store.Of("script.census.count")!.Collapsed, "the output did not collapse");
        store.Set(entry, "36 orbits");
        Check(store.Of("script.census.count") is { Collapsed: true, Text: "36 orbits" }, "a new result expanded the output");
        Check(store.Toggle("script.census.count") && !store.Of("script.census.count")!.Collapsed, "the output did not expand");
        Check(!store.Toggle("no.such"), "a missing output toggled");
    }

    // D2 (D03-E-04): the one expansion the editor, the command bar, the = fields and the palette's typed line share.
    private static void D03DBackslashInputExpandsOneName()
    {
        SymbolEdit? edit = SymbolInput.Expand("x \\alp", 6);
        Check(edit != null, "a name before the caret expands");
        Equal(edit!.Start, 2, "the edit starts at the backslash"); Equal(edit.End, 6, "the edit ends at the caret");
        Equal(edit.Apply("x \\alp"), "x α", "the backslash and the name become the symbol"); Equal(edit.Caret, 3, "the caret after the symbol");
        // The candidates in SixCsService's order: \in offers ∈ first and ⁻¹ (\inv) second.
        Equal(SymbolInput.Expand("\\in", 3)!.Symbol, "∈", "the first candidate");
        Equal(SymbolInput.Expand("\\in", 3, 1)!.Symbol, "⁻¹", "the second candidate");
        Equal(SymbolInput.Expand("\\in", 3, 2), null, "no third candidate");
        Equal(SymbolInput.Expand("\\in", 3, -1), null, "no candidate before the first");
        // Only the name just before the caret: text after it stays, and a caret past the end is clamped.
        Equal(SymbolInput.Expand("a \\to b", 5)!.Apply("a \\to b"), "a → b", "the text after the caret stays");
        Equal(SymbolInput.Expand("\\pi", 99)!.Apply("\\pi"), "π", "a caret past the end");
        Equal(SymbolInput.Expand("\\pi x", 5), null, "a name not before the caret");
        Equal(SymbolInput.Expand("\\zz", 3), null, "a name with no symbol");
        Equal(SymbolInput.Expand("alpha", 5), null, "no backslash");
        Equal(SymbolInput.Expand("", 0), null, "an empty field");
        Equal(SymbolInput.Expand(null!, 0), null, "no text");
        // A one-line field (no key): a complete name becomes its symbol when the next character is typed.
        Equal(SymbolInput.Complete("a \\to ", 6), new SymbolEdit(2, 5, "→"), "a space after \\to");
        Equal(SymbolInput.Complete("a \\to ", 6)!.Apply("a \\to "), "a → ", "the space stays");
        Equal(SymbolInput.Complete("\\in(", 4)!.Symbol, "∈", "an exact name, not the first longer one");
        Equal(SymbolInput.Complete("\\inv)", 5)!.Symbol, "⁻¹", "the longer name");
        Equal(SymbolInput.Complete("\\inv", 4), null, "a letter continues the name");
        Equal(SymbolInput.Complete("\\al ", 4), null, "no symbol has that exact name");
        Equal(SymbolInput.Complete("\\ ", 2), null, "a lone backslash");
        Equal(SymbolInput.Complete("x ", 2), null, "no backslash");
        Equal(SymbolInput.Complete(null!, 3), null, "no text");
        // The editor's candidates are the same list, so its Tab takes the symbol a field makes for an exact name.
        foreach (string name in SixCsService.Symbols.Keys)
            Equal(SymbolInput.Expand("\\" + name, name.Length + 1)!.Symbol, SixCsService.SymbolCandidates(name)[0].Symbol, "the editor's first candidate for " + name);
    }

    // CS M6 (section 0.3): the status patterns on screen, each with its role, its shape word and its views, read from
    // a dump line's status_patterns object; a pattern fed but not drawn, or nothing sent, lists nothing.
    private static void D03DStatusPatternsOnScreen()
    {
        var line = System.Text.Json.Nodes.JsonNode.Parse("""
            {"sent": true, "statuses": {
              "protected": {"global": 0, "local": 0, "pattern": {"shape": "hatch"}},
              "conflict": {"global": 3, "local": 1, "pattern": {"shape": "cross_hatch"}},
              "preview": {"global": 0, "local": 4, "pattern": {"shape": "dashed_edge"}},
              "stale": {"global": 2, "local": 0}}}
            """);
        var shown = ScreenWords.Statuses(line);
        Sequence(shown.Select(s => s.Role), new[] { "conflict", "preview" }, "the patterns on screen");
        Sequence(shown[0].Views, new[] { "Global", "Local" }, "the conflict pattern's views");
        Sequence(shown[1].Views, new[] { "Local" }, "the preview pattern's views");
        Equal(shown[0].Shape, "cross_hatch", "the shape word");
        line!["sent"] = false;
        Equal(ScreenWords.Statuses(line).Count, 0, "nothing sent");
        Equal(ScreenWords.Statuses(null).Count, 0, "no status object");
        // The roles and shape words are the design file's own.
        var file = System.Text.Json.Nodes.JsonNode.Parse(Read("data/design/status-patterns.json"))!["patterns"]!.AsObject();
        Check(file.All(p => p.Value!["shape"]!.GetValue<string>() is { Length: > 0 }) && file["conflict"]!["shape"]!.GetValue<string>() == "cross_hatch",
            "the status words are not status-patterns.json's");
    }

    // D1 (D03-T-08): the rules by which the screen's text reads tooltips, rows in view and the editor's lines.
    private static void D03DScreenWordsReadOnlyWhatIsShown()
    {
        Equal(ScreenWords.Tip("", " Commit is off: no preview "), "Commit is off: no preview", "a glyph button's tooltip");
        Equal(ScreenWords.Tip("List", "List"), null, "a tooltip that repeats the text");
        Equal(ScreenWords.Tip("List", "  "), null, "a blank tooltip");
        Equal(ScreenWords.Range(3, 9, 200), (3, 9), "rows in view");
        Equal(ScreenWords.Range(-1, -1, 5), (0, 0), "a list whose first row is not found");
        Equal(ScreenWords.Range(4, 2, 5), (4, 4), "a last row above the first");
        Equal(ScreenWords.Range(0, 9, 3), (0, 2), "a view taller than its rows");
        Check(ScreenWords.Range(0, 0, 0).To < ScreenWords.Range(0, 0, 0).From, "an empty list reads no row");
        Check(ScreenWords.InView(-5, 20, 100) && ScreenWords.InView(90, 20, 100), "a row cut by an edge is in view");
        Check(!ScreenWords.InView(-20, 20, 100) && !ScreenWords.InView(100, 20, 100), "a row past an edge is not in view");
        Equal(ScreenWords.Join(new[] { " cap 17 ", "", null, "kept" }), "cap 17  kept", "a row's cells");
        // GetNextVisibleLineOffsetFrom counts from its first line, itself included, to the first line not hidden.
        var hidden = new HashSet<int> { 2, 3 };
        int Offset(int from, int amount) { int n = 0; for (int i = from; i < 10; i++) { n++; if (!hidden.Contains(i)) break; } return n; }
        var shown = new List<int>();
        for (int line = 0; line <= 6; line += ScreenWords.Step(line, 10, Offset)) shown.Add(line);
        Sequence(shown, new[] { 0, 1, 4, 5, 6 }, "folded lines are left out");
        Equal(ScreenWords.Step(9, 10, (_, _) => throw new Exception("not asked past the end")), 1, "the last line");
        Equal(ScreenWords.Text(new[] { "", "  let a = 1;  ", "", "show(a);", " " }), "  let a = 1;\n\nshow(a);", "the editor's lines");
        Equal(ScreenWords.Text(new[] { " ", "" }), "", "an empty editor");
    }

    // D6 (ADR-D03.36, .37; T4-Q1 (1), T4-Q7 (1); run finding: a command run in the command bar echoed nothing): the bar's
    // call is echoed, with what its handler said, in the form the console writes and the palette and the bar read back.
    // The bar opens in the routed view's status line without dimming; Enter opens it from a view context and F4 stays.
    private static void D03D6TheBarEchoesItsCall()
    {
        CommandRegistry registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" })
            registry.AddRows(Read(rows));
        // The echo is the console's own form, and it reads back to the call it was written from.
        Equal(CallLine.Echo("buffer.assign", "B:p3599"), "buffer.assign(\"B:p3599\");", "a call with an argument");
        Equal(CallLine.Echo("orbit.switch", null), "orbit.switch();", "a call with none");
        foreach ((string command, string? argument) in new (string, string?)[] { ("buffer.assign", "B:p3599"), ("orbit.switch", null), ("target.current.set", "p0412"), ("work.layout.set", "layout:analyse") })
            Equal(CallLine.Read(CallLine.Echo(command, argument), registry), new TypedCall(command, argument), "the echo of " + command + " does not read back");
        // A quote or a backslash in an argument is escaped as the language's strings escape it, and reads back.
        Equal(CallLine.Echo("macro.filter", "say \"hi\""), "macro.filter(\"say \\\"hi\\\"\");", "the echo of a quote");
        foreach (string odd in new[] { "say \"hi\"", "\"", "a\\b", "ends with \\", "\\\"", "C:\\dir\\file.6cs", "a, b", "x\\\\\"y" })
            Equal(CallLine.Read(CallLine.Echo("macro.filter", odd), registry), new TypedCall("macro.filter", odd), "the echo does not read back: " + odd);
        // A typed quoted word keeps a backslash that escapes nothing, so a path typed in quotes is read as typed.
        Equal(CallLine.Read("macro.filter(\"C:\\dir\\file.6cs\")", registry), new TypedCall("macro.filter", "C:\\dir\\file.6cs"), "a typed path");
        // What the bar's line reads: the echoed form, separate quoted arguments, and bare words.
        foreach (string line in new[] { "buffer.assign(\"B:p3599\");", "buffer.assign(\"B\", \"p3599\")", "buffer.assign B p3599", "> buffer.assign B:p3599" })
            Equal(CallLine.Read(line, registry), new TypedCall("buffer.assign", "B:p3599"), "the bar does not read: " + line);
        Equal(CallLine.Read("no.such.row 1", registry), null, "an unknown word is read as a call");
        // The echo's line: the call, then what the handler said without the label it repeats; a silent call shows alone.
        string label = registry.Commands["buffer.assign"].Label;
        Equal(KeyNotice.Echo("buffer.assign(\"B:p3599\");", label, "Buffer B p0012 \u2192 p3599; Wanted changed"), "buffer.assign(\"B:p3599\"); \u00b7 Buffer B p0012 \u2192 p3599; Wanted changed", "a call with its result");
        Equal(KeyNotice.Echo("buffer.assign(\"C\");", label, label + ": it needs the role A or B"), "buffer.assign(\"C\"); \u00b7 it needs the role A or B", "a refusal without its label");
        Equal(KeyNotice.Echo("orbit.switch();", "Switch orbit", null), "orbit.switch();", "a silent call");
        Equal(KeyNotice.Echo("orbit.switch();", "Switch orbit", "Switch orbit"), "orbit.switch();", "a call that said only its label");
        Equal(KeyNotice.Echo("nonsense words", null, "unknown word `nonsense`"), "nonsense words \u00b7 unknown word `nonsense`", "a line the bar could not read");
        // Enter opens the bar from the two view contexts, in the D03 key overlay; the default keys bind no Enter alone.
        Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, defaults);
        foreach (string context in new[] { "global-view", "local-view" })
        {
            Equal(keys.Resolve("Enter", new[] { context, Keymap.Global })?.Command, "script.bar", "Enter in " + context);
            Equal(defaults.Resolve("Enter", new[] { context, Keymap.Global }), null, "the default keys bind Enter in " + context);
        }
        Equal(keys.Resolve("Enter", new[] { Keymap.Global }), null, "Enter opens the bar outside a view");
        Equal(keys.Bindings.Count(b => b.Command == "script.bar"), 2, "the bar's bindings");
        Check(Read("app/Live/SampleMount.cs").Contains("frame.HostKeys[\"F4\"] = () => run(\"script.bar\", null);", StringComparison.Ordinal), "F4 no longer opens the bar");
        // The bar's place and its three moments, and the overlay that can open in a place of the frame.
        string bar = Read("app/Chrome/Ui/ScriptWidgets.cs"), overlay = Read("app/Chrome/Ui/CommandPalette.cs"), scripts = Read("app/Live/LabScripts.cs");
        foreach (string needs in new[] { "public Func<Rect2?>? Place { get; set; }", "Safe.Raise(Entering, line); Safe.Raise(Entered, line); Safe.Raise(Ran, line);",
            "Input.FocusExited += () => { if (Docked) Close(); };", "Dock(place is { } on ? new Rect2(on.Position - GlobalPosition, on.Size) : (Rect2?)null);" })
            Check(bar.Contains(needs, StringComparison.Ordinal), "the command bar lacks: " + needs);
        foreach (string needs in new[] { "protected void Dock(Rect2? at)", "ground.Visible = at == null; MouseFilter = at == null ? MouseFilterEnum.Stop : MouseFilterEnum.Ignore;", "Panel.GrowVertical = GrowDirection.Begin;" })
            Check(overlay.Contains(needs, StringComparison.Ordinal), "the overlay lacks: " + needs);
        Check(scripts.Contains("else if (CallLine.Read(line, registry) is { } typed) run(typed.Command, typed.Argument);", StringComparison.Ordinal), "a typed line does not read a call");
    }

    // D7 (ADR-D03.54; T5-Q10 (1); run finding: a stopped job could not be run again): a stopped job whose origin has a
    // host offers Rerun once. Running it again starts a new job through that host; the stopped one stays as it ended.
    // A job that finished, failed or still runs offers none, and nothing runs again by itself.
    private static void D03D7AStoppedJobOffersRerun()
    {
        var feedback = new FeedbackModel(); var again = new List<string>();
        TaskItem census = feedback.Start("orbit census (sample)", "tasks", true), done = feedback.Start("render", "tasks", false), failed = feedback.Start("probe", "tasks", false);
        TaskItem script = feedback.Start("census.count", "script", true);
        Check(feedback.Finish(done.Id, true) && feedback.Finish(failed.Id, false) && feedback.Cancel(census.Id) && feedback.Cancel(script.Id), "the jobs did not end");
        TaskItem Now(TaskItem task) => feedback.Tasks.Single(t => t.Id == task.Id);
        // No host yet: nothing offers Rerun, and asking changes nothing.
        Check(feedback.Tasks.All(t => !feedback.CanRerun(t)) && !feedback.Rerun(census.Id), "a job with no host offers Rerun");
        feedback.Reruns["tasks"] = task => { again.Add(task.Name); feedback.Start(task.Name, task.Origin, task.ReadsState); };
        Check(feedback.CanRerun(Now(census)), "the stopped job offers no Rerun");
        Check(!feedback.CanRerun(Now(done)) && !feedback.CanRerun(Now(failed)), "a job that finished or failed offers Rerun");
        Check(!feedback.CanRerun(Now(script)) && !feedback.Rerun(script.Id), "a stopped job of an origin with no host offers Rerun");
        Equal(again.Count, 0, "a job ran again by itself");
        int changes = 0; feedback.Changed += () => changes++;
        Check(feedback.Rerun(census.Id), "Rerun refused");
        Sequence(again, new[] { "orbit census (sample)" }, "the host's rerun");
        Check(changes >= 1, "the list was not told");
        // The stopped job stays as it ended, and a new one runs.
        Equal(Now(census).State, TaskState.Cancelled, "the stopped job");
        TaskItem fresh = feedback.Tasks.Last();
        Equal((fresh.Name, fresh.State, fresh.Id != census.Id), ("orbit census (sample)", TaskState.Running, true), "the new job");
        // Once: the same row does not offer it twice; the new job offers it when it is stopped in turn.
        Check(!feedback.CanRerun(Now(census)) && !feedback.Rerun(census.Id) && again.Count == 1, "Rerun offered twice for one stop");
        Check(!feedback.CanRerun(fresh), "a running job offers Rerun");
        Check(feedback.Cancel(fresh.Id) && feedback.CanRerun(Now(fresh)), "the new job, stopped, offers no Rerun");
        Check(!feedback.Rerun(-1), "an unknown job ran again");
        // The Tasks row draws the offer from the model, in its word; the shell names the hosts with D02 on.
        string panel = Read("app/Chrome/Ui/InspectorPanels.cs");
        Check(panel.Contains("if (Model.CanRerun(task))", StringComparison.Ordinal) && panel.Contains("() => Model.Rerun(task.Id), FeedbackModel.RerunWord);", StringComparison.Ordinal), "the Tasks row does not offer Rerun");
        Equal(FeedbackModel.RerunWord, "Rerun", "the word");
        Check(Read("app/Live/LabScripts.cs").Contains("public void Rerun(TaskItem task)", StringComparison.Ordinal), "the scripts host cannot run a stopped run again");
    }

    // D8 (run findings: the rail's screen text named only the locked cells, so a click by text had no name to take for
    // an open one; a missing sample file wrote its whole path to the error lamp): the rail's lines name all 35 cells,
    // each beginning with its id; the lamp's line shows a file by its name, and a line with no path is unchanged.
    private static void D03D8TheDumpNamesEveryCell()
    {
        var demo = new SolvingDemo(Atlas);
        foreach (string id in new[] { "mid", "endgame", "fresh" })
        {
            Check(demo.Show(id), "no demo state " + id);
            foreach (bool byId in new[] { false, true })
            {
                IReadOnlyList<RailCell> cells = OrbitRailModel.Cells(demo.State, byId);
                string[] every = OrbitRailModel.Lines(cells, true).ToArray(), locks = OrbitRailModel.Lines(cells, false).ToArray();
                Equal(every.Length, OrbitAtlas.Count, $"{id}: the rail's lines");
                // Each line begins with the name a click by text takes, in the rail's order, and each name is said once.
                Sequence(every.Select(line => line.Split(' ')[0]), cells.Select(cell => cell.Id), $"{id}: the names");
                Equal(every.Distinct().Count(), OrbitAtlas.Count, $"{id}: a line said twice");
                for (int i = 0; i < cells.Count; i++)
                    Equal(every[i], cells[i].Id + " lock: " + (cells[i].Protection == ProtectionKinds.None ? "none" : Protections.Words(cells[i].Protection)), $"{id}: cell {cells[i].Id}");
                // Without the host's word only the locks are spelled, as before.
                Sequence(locks, every.Where(line => !line.EndsWith(" lock: none", StringComparison.Ordinal)), $"{id}: the locks alone");
                Equal(locks.Length, cells.Count(cell => cell.Protection != ProtectionKinds.None), $"{id}: the locked cells");
            }
        }
        Check(demo.Show("mid") && OrbitRailModel.Lines(OrbitRailModel.Cells(demo.State, false), false).Any(), "the mid-solve sample locks nothing");
        Check(Read("app/Chrome/Ui/OrbitRail.cs").Contains("OrbitRailModel.Lines(rail.Cells(), rail.NamesAll)", StringComparison.Ordinal), "the rail's screen text is not the model's lines");

        // The lamp's line: the first line of the failure, with each absolute path cut to its last name.
        (string Failure, string Shown)[] failures =
        {
            ("first\nsecond", "first"),
            ("InvalidOperationException: a panel could not repaint\n   at X.Y() in C:\\src\\x.cs:line 4", "InvalidOperationException: a panel could not repaint"),
            ("FileNotFoundException: Could not find file 'C:\\Users\\some one\\work\\sample-root\\session.json'.\n   at System.IO", "FileNotFoundException: Could not find file 'session.json'."),
            ("Failed to open file 'C:/Users/someone/AppData/Roaming/app/sample root/atlas.json'.", "Failed to open file 'atlas.json'."),
            ("could not read /home/someone/work/sample-root/session.json: No such file or directory", "could not read session.json: No such file or directory"),
            ("\\\\server\\share\\some folder\\my file.6cs is missing", "my file.6cs is missing"),
            ("the folder C:\\Users\\someone\\work\\ has no sample", "the folder work has no sample"),
            ("at x.cs:line 12 in C:\\src\\app\\x.cs:line 12", "at x.cs:line 12 in x.cs:line 12"),
            ("file:///C:/Users/someone/x.json", "file:///x.json"),
        };
        foreach ((string failure, string shown) in failures)
        {
            Equal(ErrorLog.Line(failure, true), shown, "the lamp's line");
            Equal(ErrorLog.Line(failure, false), ErrorLog.Line(failure), "a host that did not ask");
            Check(!ErrorLog.Line(failure, true).Contains("someone", StringComparison.Ordinal) && !ErrorLog.Line(failure, true).Contains("some one", StringComparison.Ordinal), "a folder's name shows: " + ErrorLog.Line(failure, true));
        }
        // A line with no absolute path is shown as written: a project path, a URL, a ratio, a source place.
        foreach (string plain in new[] { "res://sample-root/session.json did not load", "see https://example.org/a/b for the passed/failed count", "Net \u00b7 failed: 3 / 5 / 7 cells",
            "unknown word `swep`; did you mean `sweep`?", "Residual: O13 \u00b7 5 of 60 not exact", "core/io/file_access.cpp:123 - the file did not open", "Ctrl+/ has no binding", "ratio 1/2 and/or 3" })
            Equal(ErrorLog.Line(plain, true), plain, "a line with no path");
        // The log keeps the whole text: only the shown line is cut.
        var log = new ErrorLog(); log.Add(failures[2].Failure);
        Equal(log.All[0], failures[2].Failure, "the log's text");
    }
}
