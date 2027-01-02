using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using LookLab.App.Live;
using Magic600.Chrome;
using Magic600.Shell;

// K2 P7, the window's half without the window: the documents and the box (FileBox.cs, SessionServices.cs, ServiceAnswers.cs), the open notebooks
// (NotebookField.cs), and what the page of cells says and does for a key (NotebookDesk.cs).
internal static partial class Program
{
    static partial void AdrP7WindowTests(List<(string Name, Action Run)> tests) => tests.AddRange(new Action[]
    {
        AdrP7WAnUnknownKindLeavesTheOthers, AdrP7WTheRowsKnowANotebook, AdrP7WTheBoxLooksOnce, AdrP7WTheBoxSaysOneWord, AdrP7WTheBoxesPresses,
        AdrP7WAnOpenNotebookIsTheSessions, AdrP7WANoteBeginsWithAText, AdrP7WNoTypedTextOfANotebookIsLost, AdrP7WAnotherTextOfTheSessionKeepsThePlace,
        AdrP7WTheKeysOfTheCells, AdrP7WAScriptHasOneCell, AdrP7WTheNames, AdrP7WTheWordsUnderACell,
    }.Select(test => (test.Method.Name, test)));

    // ----- documents (P7.1, P7.2) -----

    private static void AdrP7WAnUnknownKindLeavesTheOthers()
    {
        var host = new K2P3Host(); host.Opened("a.6cs", "one"); host.Opened("b.6cs", "two"); host.Strange["solves/a.6cs"] = "atlas"; host.Services.Look();
        Equal(host.Tabs, "Session, b.6cs", "a kind of a later version took the whole list with it");
        Check(host.Said.Any(line => line.Contains("solves/a.6cs", StringComparison.Ordinal) && line.Contains("does not know", StringComparison.Ordinal)), "nobody says which one is not shown: " + string.Join(" | ", host.Said));
        host.Strange["solves/a.6cs"] = "notebook"; host.Services.Look(); Equal((host.Tabs, host.Doc("solves/a.6cs").Kind), ("Session, b.6cs, a.6cs", DocumentKind.Notebook), "a notebook in the list");
    }

    private static void AdrP7WTheRowsKnowANotebook()
    {
        var host = new K2P3Host(); Equal(host.Run("file.document.new", "notebook"), null); Equal((host.Sent[^1], host.Set.Active.Kind, host.Set.Active.Name), ("""file.document.new {"kind":"notebook"}""", DocumentKind.Notebook, "Untitled notebook 1"), "a new notebook");
        Equal(host.Services.Note, null, "a notebook is no note"); host.Run("file.document.new", "note"); Equal((host.Sent[^1], host.Services.Note?.Id), ("""file.document.new {"kind":"notebook"}""", "untitled-2"), "a new note");
        host.Put("untitled-2", "nb"); host.Picks("file.document.save_as"); Equal(host.Dialog!.Kinds[0].Endings[0], ".6nb", "the dialog asks for another kind"); host.Picked(K2P3Path("plan.6nb"));
        Equal(host.Sent[^1], """file.document.save_as {"document":"untitled-2","destination":"solves/plan.6nb"}"""); host.Run("file.document.save", null); Equal(host.Said[^1], "saved plan.6nb");
        host.Picks("file.document.open"); Check(host.Dialog!.Kinds[0].Endings.Contains(".6nb"), "the dialog hides the notebooks");
        // A close names one that no file has, with what can be done for it.
        host.Put("untitled-1", "typed"); host.NoLog = null; Equal(host.Services.Unsaved.Select(one => one.Id).Single(), "untitled-1");
    }

    // ----- the box (P7.3 to P7.9) -----

    private sealed class P7Box(K2P3Host host) : IBoxHost
    {
        public readonly List<string> Rows = new(), Said = new(); public int Looks;
        public IReadOnlyList<BoxFile> Files => host.Services.Box;
        public IReadOnlyList<Document> Open => host.Set.Documents;
        public string? Opening => host.Services.Opening;
        public void Look() { Looks++; host.Services.LookAtBox(); }
        public string? Run(string row, string args, UserEvent by) => row == FileBox.Row ? host.Services.SetBox(args, by) : throw new Exception(row);
        public void Document(string row, string? argument, UserEvent by) { Rows.Add($"{row} {argument}"); if (row != "file.document.save_as") host.Services.Run(row, argument, by); }
        public void ToCell(string file, string cell) => Rows.Add($"cell {file} {cell}");
        public void Say(string words, bool warns) => Said.Add(words);
    }
    private static string P7Words(FileBox box) => string.Join(" | ", box.Rows().Select(row => row.Words.Trim()));

    private static void AdrP7WTheBoxLooksOnce()
    {
        var host = new K2P3Host(); var window = new P7Box(host); var box = new FileBox(window); host.Opened("a.6cs", "one"); host.Box["solves/a.6cs"] = ("trials", false);
        Equal((host.Looked, window.Looks), (0, 0), "a box that nobody opened looks at the disk"); box.Shown(); box.Shown(); Equal(host.Looked, 1, "the looks");
        // What a look found comes while it goes on beside the window, and after it nothing is asked any more.
        host.Seen["solves/a.6cs"] = false; for (int n = 0; n < 15; n++) host.Services.Settle(); Check(P7Words(box).Contains("missing", StringComparison.Ordinal), "what the look found: " + P7Words(box));
        host.Looks = false; for (int n = 0; n < 15; n++) host.Services.Settle(); int asked = host.Count("documents"); for (int n = 0; n < 40; n++) host.Services.Settle(); Equal(host.Count("documents"), asked, "the list is read with nothing new");
        host.Box.Clear(); host.Switch("s2"); box.Take(); Equal(box.Entries().Count, 0, "files of the solve before"); box.Shown(); Equal(host.Looked, 2, "another solve has a box of its own");
    }

    private static void AdrP7WTheBoxSaysOneWord()
    {
        var host = new K2P3Host(); var box = new FileBox(new P7Box(host)); string? Word(string name) => box.Entries().Single(one => one.Name == name).Word;
        host.Opened("a.6cs", "one"); host.Box["solves/a.6cs"] = ("tools", true); host.Box["solves/gone.6nb"] = ("notes", false); host.Box["solves/late.6zz"] = ("results", false); host.Seen["solves/gone.6nb"] = false; host.Run("file.document.new", "notebook");
        Equal((Word("a.6cs"), Word("gone.6nb"), Word("Untitled notebook 1"), Word("late.6zz")), (null, FileBox.Missing, FileBox.Kept, FileBox.UnknownKind), "the words");
        host.Put("solves/a.6cs", "two"); Equal(Word("a.6cs"), FileBox.NotSaved); Check(box.Entries().Count(one => one.Name == "a.6cs") == 1, "an open file stands twice");
        Equal(string.Join(",", box.Rows().Where(row => row.Key.StartsWith("shelf/", StringComparison.Ordinal)).Select(row => row.Words.Trim())), "Plans and notes,Tools,Results,Trials,Pictures", "the shelves");
        Check(box.Rows().GroupBy(row => row.Of is BoxEntry one ? one.Key : row.Key).All(rows => rows.Count() <= 2), "a file has more than one word"); box.Search = "GONE"; Equal(string.Join(",", box.Rows().Where(row => row.Act != null).Select(row => row.Words.Trim())), "gone.6nb", "the search");
    }

    private static void AdrP7WTheBoxesPresses()
    {
        var host = new K2P3Host(); var window = new P7Box(host); var box = new FileBox(window); UserEvent by = UserEvent.Click("box"); host.Opened("a.6cs", "one"); host.Box["solves/a.6cs"] = ("tools", false); host.Services.Look(); string key = "file/solves/a.6cs";
        box.Pin(key, by); Equal(host.Sent[^1], """file.box.set {"document":"solves/a.6cs","pinned":true}"""); Check(box.Entry(key)!.Pinned && host.Doc("solves/a.6cs").Pinned, "the pin is no tab");
        box.Move(key, 1, by); Equal((host.Sent[^1], box.Entry(key)!.Shelf), ("""file.box.set {"document":"solves/a.6cs","shelf":"results"}""", "results")); box.Move(key, 9, by); Equal(box.Entry(key)!.Shelf, "trials", "past the last shelf that takes a file"); int sent = host.Sent.Count;
        box.Move(key, FileBox.Pictures, by); Equal((window.Said[^1], host.Sent.Count), (FileBox.PicturesStay, sent), "a script among the pictures");
        // Delete asks, Escape leaves, Enter takes it out, and the file stays.
        box.Ask(key); Equal(box.Asks, key); Check(box.Leave() && box.Asks == null && host.Sent.Count == sent, "leaving the question did something"); box.Ask(key); box.Open(key, by);
        Equal((host.Sent[^1], window.Said[^1]), ("""file.box.set {"document":"solves/a.6cs","shelf":""}""", "a.6cs is out of the box. The file stays on the disk.")); Check(host.Disk.ContainsKey(K2P3Path("a.6cs")) && box.Entry("open/solves/a.6cs") is { InBox: false }, "the file or its tab is gone");
        host.Run("file.document.new", "notebook"); box.Pin("open/untitled-1", by); Equal(window.Said[^1], FileBox.SaveFirst); Check(!host.Doc("untitled-1").Pinned, "a pin that was refused stands");
        box.New(FileBox.ShelfKey(FileBox.Tools), by); Equal(window.Rows[^1], "file.document.new script"); box.New(FileBox.ShelfKey(FileBox.Trials), by); Equal(window.Rows[^1], "file.document.new notebook");
        // A picture stands by its notebook and cell, and does not move.
        host.Box["solves/n.6nb"] = ("notes", false); host.Pictured["solves/n.6nb"] = [new { cell = "c3", name = "ring.png", bytes = 10 }]; host.Services.Look(); string picture = "picture/solves/n.6nb/c3"; box.Open(picture, by); Equal(window.Rows[^1], "cell solves/n.6nb c3");
        sent = host.Sent.Count; box.Move(picture, 1, by); box.Ask(picture); box.Pin(picture, by); Equal((host.Sent.Count, box.Asks, box.Entry(picture)!.Shelf), (sent, null, "pictures"), "a picture was moved");
        // A closed file is opened before it gets another name.
        host.File("n.6nb", "{}"); box.SaveAs("file/solves/n.6nb", by); Equal((window.Rows[^2], window.Rows[^1]), ("file.document.open solves/n.6nb", "file.document.save_as solves/n.6nb:"));
        host.Refuses = "the store is busy"; box.Move("file/solves/n.6nb", 1, by); Check(window.Said[^1].Contains("busy", StringComparison.Ordinal) && box.Entry("file/solves/n.6nb")!.Shelf == "notes", "a refused move: " + window.Said[^1]);
    }

    // ----- the open notebooks (P7.13, P7.15, P7.24) -----

    private static (K2P3Host Host, K2P3Box Box, NotebookField Field) P7Desk(params string[] scripts)
    {
        var host = new K2P3Host(); host.Services.Notebooks.Reader = P7Reader.Of; var box = new K2P3Box(host); host.Opened("n.6nb", P7File(scripts)); host.Opened("a.6cs", "alone"); host.Show("solves/n.6nb");
        return (host, box, host.Services.Notebooks);
    }
    private static string P7File(params string[] scripts) { var (page, reader, _, _) = P7Open(scripts); string text = reader.Text!; page.Dispose(); return text; }
    private static string P7Kept(K2P3Host host, string id, string cell) => P7Cells(host.Docs[id].Text).Single(one => one.Id == cell).Text;
    private static IReadOnlyList<PageCell> P7Cells(string file) { using var page = new NotebookPage(P7Reader.Of(file), new P7Host(), new RerunSetting()); return page.Cells.ToArray(); }

    private static void AdrP7WAnOpenNotebookIsTheSessions()
    {
        var (host, box, field) = P7Desk("fn a", "fn b"); NotebookPage page = field.Now!.Page; Equal((page.Title, page.Cells.Count, field.Missing), ("Ring", 3, null)); int calls = host.Count("edit"); for (int n = 0; n < 5; n++) host.Services.Settle(); Equal(host.Count("edit"), calls, "a notebook that nobody edited goes to the session");
        // The code field has the script in hand, and its text goes into the notebook and with that to the session.
        page.Choose("s0", true); host.Services.Settle(); Equal((box.Text, box.Editable), ("fn a", true), "the cell in the field"); box.Type("fn a1"); host.Services.Settle(); Equal((P7Kept(host, "solves/n.6nb", "s0"), P7Kept(host, "solves/n.6nb", "s1"), host.Set.Active.Dirty), ("fn a1", "fn b", true));
        int others = box.Others; page.Choose("s1", true); host.Services.Settle(); Equal((box.Text, box.Others), ("fn b", others + 1), "the next cell is a text of its own"); box.Type("fn b2"); page.Choose("s0", true); host.Services.Settle(); Equal((box.Text, P7Kept(host, "solves/n.6nb", "s1")), ("fn a1", "fn b2"), "a letter typed just before another cell was chosen");
        // The notebook's own way back comes into the field too.
        page.StepBack(); page.StepBack(); host.Services.Settle(); Equal(box.Text, "fn a", "the way back"); Equal(P7Kept(host, "solves/n.6nb", "s0"), "fn a");
        // Another document, and back: the same page, at the same cell. The script has its own text.
        box.Type("fn a3"); host.Show("solves/a.6cs"); Equal((box.Text, field.Now == null), ("alone", true)); box.Type("alone2"); host.Show("solves/n.6nb"); Equal((ReferenceEquals(field.Now!.Page, page), page.Chosen, box.Text, host.Doc("solves/a.6cs").Text), (true, "s0", "fn a3", "alone2"));
        host.Run("file.document.save", null); Equal((host.Said[^1], host.Set.Active.Dirty), ("saved n.6nb", false)); host.Run("file.document.close", null); Equal((field.All.Count(), page.Text), (0, null), "a closed notebook has a page");
        // A damaged file says where, and takes nothing.
        host.Opened("bad.6nb", "{not"); Equal(field.Now!.Page.Problem!.Unread, "This notebook cannot be read: cell 4, line 12."); host.Services.Settle(); Equal(host.Docs["solves/bad.6nb"].Text, "{not");
    }

    private static void AdrP7WANoteBeginsWithAText()
    {
        var (host, _, field) = P7Desk("fn a"); host.Run("file.document.new", "note"); NotebookPage page = field.Now!.Page; Equal((page.Cells.Single().Kind, page.Inside, host.Services.Note), (PageCellKind.Text, true, null)); host.Services.Settle(); Equal(P7Cells(host.Docs["untitled-1"].Text).Count, 1);
        host.Run("file.document.new", "notebook"); Equal(field.Now!.Page.Cells.Count, 0, "a notebook begins empty");
    }

    private static void AdrP7WNoTypedTextOfANotebookIsLost()
    {
        // While the session is away the text waits, and the question of a close has it.
        var (host, box, field) = P7Desk("fn a"); NotebookPage page = field.Now!.Page; page.Choose("s0", true); host.Services.Settle(); host.Act = "a mix"; box.Type("fn away"); host.Services.Settle(); Equal(host.Services.Unsent.Why != null, true, "the test needs a text that waits"); page.Type("t", "a longer note", 1); host.Services.Settle();
        host.Act = null; for (int n = 0; n < 3; n++) host.Services.Settle(); Equal((P7Kept(host, "solves/n.6nb", "s0"), P7Kept(host, "solves/n.6nb", "t")), ("fn away", "a longer note"), "what was typed meanwhile");
        // A refusal: the page keeps it, takes nothing more, and a row on the document waits for the solver's choice.
        host.NoEdit = "the store is full"; box.Type("fn refused"); host.Services.Settle(); host.NoEdit = null; Check(field.Now!.Stops && page.Shown("s0") == "fn refused", "the refused text is not shown"); Check(host.Services.Reason("file.document.save", null)!.Contains("the session does not have", StringComparison.Ordinal), "a save of another text than is shown"); Check(!box.Editable, "the field goes on");
        Parting parting = host.Services.Leave(UserEvent.Click("close"), Array.Empty<Loss>()); Loss loss = parting.Losses.Single(one => one.Copies); Check(loss.Of.Contains("fn refused", StringComparison.Ordinal), "the question does not have the text");
        string copied = ""; Check(field.Copy(loss.Of, text => copied = text) && copied == loss.Of, "the copy"); Equal(field.Kept.Count, 0); field.Take(field.Now!); host.Services.Settle(); Equal((field.Now!.Stops, box.Text, box.Editable), (false, "fn away", true), "the session's text");
        // Two cells that the notebook has no room for.
        ((P7Reader)P7ReaderOf(field)).Room = 8; field.Now!.Page.Choose("s0", true); host.Services.Settle(); box.Type("fn with no room"); host.Services.Settle(); Equal((box.Text, field.Kept.Single().Text), ("fn with no room", "fn with no room")); Check(host.Services.Reason("file.document.save", null)!.Contains("no room", StringComparison.Ordinal), "a save leaves the text out unsaid");
    }
    private static INotebookReader P7ReaderOf(NotebookField field) => (INotebookReader)typeof(NotebookPage).GetField("reader", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance)!.GetValue(field.Now!.Page)!;

    private static void AdrP7WAnotherTextOfTheSessionKeepsThePlace()
    {
        var (host, box, field) = P7Desk("fn a", "fn b"); NotebookPage page = field.Now!.Page; page.Put("s1", new CellPlace(3, 1, 2)); page.Choose("s1", true); page.Runs.Paused = true; host.Put("solves/n.6nb", P7File("fn a", "fn b of a program")); host.Services.Settle(); NotebookPage now = field.Now!.Page;
        Check(!ReferenceEquals(now, page) && page.Text == null, "the page of the text before goes on"); Equal((now.Chosen, now.Inside, now.Place("s1"), box.Text, now.Runs.Paused), ("s1", true, new CellPlace(3, 1, 2), "fn b of a program", true));
        // A solve that is left takes its notebooks along.
        host.Switch("s2"); Equal((field.All.Count(), field.Now == null), (0, true), "a notebook of the solve before");
    }

    // ----- the keys and the words of the page (P7.17 to P7.23, P7.27) -----

    private sealed class P7Window : INotebookWindow
    {
        public NotebookPage? Page { get; set; } public bool Script { get; set; } public string? Stops { get; set; } public string? NoRun { get; set; } public CellAsks? Word;
        public readonly List<string> Said = new(); public readonly List<int> Pictures = new(); public int Made;
        public CellAsks? Asks(string cell) => Word; public void Picture(int at) => Pictures.Add(at); public void AsNotebook() => Made++; public void Say(string words, bool warns) => Said.Add(words);
    }
    private static string P7Ids(NotebookPage page) => string.Join(",", page.Cells.Select(cell => cell.Id));

    private static void AdrP7WTheKeysOfTheCells()
    {
        var (page, _, host, _) = P7Open("fn a", "fn b"); using var open = page; var window = new P7Window { Page = page }; var desk = new NotebookDesk(window); void Key(string key) => Check(desk.Key(key), key + " went on to the window");
        Key("Down"); Equal(page.Chosen, "t"); Key("Down"); Key("Enter"); Equal((page.Chosen, page.Inside), ("s0", true)); foreach (string key in new[] { "Up", "A", "Delete", "T", "Ctrl+Z" }) Check(!desk.Key(key), key + " was taken from the text"); Key("Escape"); Equal(page.Inside, false);
        Key("Alt+Down"); Equal(P7Ids(page), "t,s1,s0"); Key("Alt+Down"); Equal(P7Ids(page), "t,s1,s0", "past the end"); Key("Ctrl+Z"); Equal(P7Ids(page), "t,s0,s1"); Key("Ctrl+Y"); Equal(P7Ids(page), "t,s1,s0"); Key("Ctrl+Z");
        page.Choose("s0"); Key("Delete"); Equal((P7Ids(page), page.Chosen), ("t,s1", "s1")); Key("Ctrl+Z"); Equal(P7Ids(page), "t,s0,s1", "what was removed comes back"); page.Choose("s0");
        Key("B"); Equal((page.Cells[2].Kind, page.Inside, page.Shown(page.Chosen!)), (PageCellKind.Script, true, NotebookDesk.Begin("cell_1"))); Key("Escape"); Key("T"); Equal((page.Cells[2].Kind, page.Cells[2].Text), (PageCellKind.Text, ""), "an untouched script becomes an empty text"); Key("S"); Equal(page.Cells[2].Text, NotebookDesk.Begin("cell_1"));
        page.Choose("t"); Key("A"); Equal(page.Cells[0].Module, "cell_2", "two cells of one name"); Key("Escape"); Key("P"); Equal(window.Pictures.Single(), 1);
        // A run by the key, and Escape ends it. Without one the key is the window's.
        page.Choose("s0"); Key("Ctrl+Enter"); Equal(host.Starts[^1].Cell, "s0"); Key("Escape"); Equal(host.Stops.Count, 1); page.Runs.Ended(P7End(host.Starts[^1])); Check(!desk.Key("Escape"), "Escape does nothing here"); Key("Shift+F5"); Equal(host.Starts[^1].Cell, "s0"); Check(page.Runs.Waiting.Count > 0, "run from here runs one"); page.Runs.Stop();
        window.NoRun = "only in the main window"; int starts = host.Starts.Count; Key("Ctrl+Enter"); Equal((host.Starts.Count, window.Said[^1]), (starts, "Nothing ran: only in the main window"));
        // While the session has another text, no key changes the page.
        window.Stops = "the session does not have what was typed"; string ids = P7Ids(page); foreach (string key in new[] { "A", "B", "Insert", "T", "Delete", "Alt+Down", "F2", "P" }) Key(key); Equal((P7Ids(page), desk.Naming, window.Pictures.Count), (ids, null, 1)); window.Stops = null;
        foreach (string key in new[] { "Left", "1", "Ctrl+S", "Space", "F5" }) Check(!desk.Key(key), key + " is not the notebook's");
        desk.Key("Slash"); Check(desk.Searching, "the search"); desk.Seek("FN B"); Equal(page.Chosen, "s1"); desk.Find(1); Equal(page.Chosen, "s1", "the only one"); desk.Seek("nowhere"); Equal(window.Said[^1], NotebookDesk.NoneHasIt);
    }

    private static void AdrP7WAScriptHasOneCell()
    {
        var window = new P7Window { Script = true }; var desk = new NotebookDesk(window); Check(desk.Key("B") && window.Said[^1] == "A script has one cell.", "a second cell in a script"); Check(!desk.Key("Delete") && !desk.Key("Enter"), "the script's own keys");
    }

    private static void AdrP7WTheNames()
    {
        var (page, _, _, _) = P7Open("edition \"6cs-1\";\nmodule ring requires [];\nfn a", "fn b"); using var open = page; var window = new P7Window { Page = page }; var desk = new NotebookDesk(window);
        page.Choose("t"); desk.Key("F2"); Equal((desk.Naming, desk.NamingText), ("", "Ring")); desk.Named("", " Outer ring "); Equal((page.Title, desk.Naming), ("Outer ring", null));
        page.Choose("s0"); desk.Key("F2"); Equal(desk.NamingText, "ring"); desk.Named("s0", "9 rings"); Equal(desk.Naming, "s0", "a name that no module can have"); desk.Named("s0", "mine.outer"); Equal((page.Cells[1].Module, page.Cells[1].Text.Split('\n')[1], desk.Naming), ("mine.outer", "module mine.outer requires [];", null));
        desk.Name("s1"); desk.LeaveName(); Equal(page.Cells[2].Module, "m1", "a name that was left");
    }

    private static void AdrP7WTheWordsUnderACell()
    {
        var (page, _, host, _) = P7Open("fn a"); using var open = page; var window = new P7Window { Page = page }; var desk = new NotebookDesk(window); string Under() => string.Join(" | ", desk.Under(page.Cells[1]).Select(line => $"{line.Text}:{line.Ink}"));
        Equal(Under(), ""); page.Runs.Turned(P7At(1204)); page.Runs.Run("s0"); Equal(Under(), "running:Pending"); window.Word = new("waits for your click"); Equal(Under(), "waits for your click:Pending"); page.Runs.Ended(P7End(host.Starts[^1])); window.Word = null; Equal(Under(), "14:Plain | at step 1,204:Dim");
        page.Runs.Turned(P7At(1205)); Equal(Under(), "14:Stale | at step 1,204 \u00b7 before the last turn:Dim"); page.Type("s0", "fn a1", 0); Equal(Under(), "14:Stale | at step 1,204 \u00b7 the text changed since:Dim");
        // A run that fails leaves the old one, and says why over it.
        page.Runs.Run("s0"); page.Runs.Ended(new CellEnd(host.Starts[^1].Id, "", 0, "", null, "line 1 is no command")); Equal(Under(), "Line 1 is no command.:Invalid | 14:Stale | at step 1,204 \u00b7 the text changed since:Dim");
    }
}
