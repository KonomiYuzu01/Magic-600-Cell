using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;
using Magic600.Shell;

// K2 P7, the window's half without the window: the documents and the box (FileBox.cs, SessionServices.cs, ServiceAnswers.cs), the open notebooks
// (NotebookField.cs), and what the page of cells says and does for a key (NotebookDesk.cs).
internal static partial class Program
{
    static partial void AdrP7WindowTests(List<(string Name, Action Run)> tests) => tests.AddRange(new Action[]
    {
        AdrP7WAnUnknownKindLeavesTheOthers, AdrP7WTheRowsKnowANotebook, AdrP7WTheBoxLooksOnce, AdrP7WTheBoxSaysOneWord, AdrP7WTheBoxesPresses,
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
}
