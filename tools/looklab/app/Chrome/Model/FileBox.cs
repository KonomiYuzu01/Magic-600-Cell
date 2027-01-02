using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Magic600.Chrome;

// K2 P7 (ADR-D01.79, Q8.1, Q8.4): the box of a solve's files, on five shelves. Which files have a place there, on which shelf and with which pin, are
// records of the solve (file.box.set), and every open document stands there too. Nothing here reads a file: what the disk has is asked for once, when the
// box is opened, and a file that is gone stays until the solver takes it out. Taking one out never touches it on the disk.

/// <summary>A picture of a notebook in the box: the cell that has it, its file's name and its size.</summary>
public sealed record BoxPicture(string Cell, string Name, long Bytes);

/// <summary>A file with a place in the box, as the session lists it. Kind is null for one that this build does not know. Document: the open document
/// that has it. There: whether the last look at the disk found it, or null where none has looked.</summary>
public sealed record BoxFile(string File, string? Shelf, bool Pinned)
{
    public DocumentKind? Kind { get; init; }
    public string? Document { get; init; }
    public bool? There { get; init; }
    public IReadOnlyList<BoxPicture> Pictures { get; init; } = Array.Empty<BoxPicture>();
}

/// <summary>What the box asks of the window.</summary>
public interface IBoxHost
{
    /// <summary>The files of the box, and the open documents, as the session has them.</summary>
    IReadOnlyList<BoxFile> Files { get; }
    IReadOnlyList<Document> Open { get; }
    /// <summary>The opening of the solve, or null while none is open.</summary>
    string? Opening { get; }
    /// <summary>Asks for a look at the disk.</summary>
    void Look();
    /// <summary>Runs a row for a press here. Why it did not do it, in the session's words, or null.</summary>
    string? Run(string row, string args, UserEvent by);
    /// <summary>Runs a row of the documents as the window does, with its dialogs and its words.</summary>
    void Document(string row, string? argument, UserEvent by);
    /// <summary>Opens the notebook and goes to the cell of a picture.</summary>
    void ToCell(string file, string cell);
    void Say(string words, bool warns = false);
}

/// <summary>One thing that stands in the box: a file, an open document without one, or a picture of a notebook.</summary>
public sealed record BoxEntry(string Key, string Name, string Shelf, DocumentKind? Kind, string Names, bool Pinned, bool InBox, string? Word, string? File, string? Document, BoxPicture? Picture = null, string Of = "");

public sealed class FileBox(IBoxHost host)
{
    public const string Row = "file.box.set", Notes = "notes", Tools = "tools", Results = "results", Trials = "trials", Pictures = "pictures";
    public const string Changed = "changed on the disk", Missing = "missing", NotSaved = "not saved", Kept = "kept in the program", SaveFirst = "Save it first.", StaysOnDisk = "The file stays on the disk.",
        UnknownKind = "unknown kind", PicturesStay = "A picture stands with its notebook.", NotInBox = "It stands here while it is open.", TakeOutWord = "Take out of the box", Empty = "No files yet. Insert makes one.",
        NoneFound = "No file has this in its name.";
    public const string OpenAct = "open", PinAct = "pin", NewAct = "new", TakeAct = "take";
    private const string OpenRow = "file.document.open", NewRow = "file.document.new", SaveAsRow = "file.document.save_as";
    public static readonly IReadOnlyList<(string Id, string Name)> Shelves = Array.AsReadOnly(new[] { (Notes, "Plans and notes"), (Tools, "Tools"), (Results, "Results"), (Trials, "Trials"), (Pictures, "Pictures") });
    private static readonly JsonSerializerOptions Plain = new() { DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull };

    private string search = "", opening = "";
    // The opening that the disk was looked at for, and the entry that Delete was pressed on.
    private string? looked, asks;

    public event Action? Told;
    public string Search { get => search; set { if (search == value) return; search = value; asks = null; Told?.Invoke(); } }
    /// <summary>The solve whose files these are.</summary>
    public string? Of => host.Opening;
    /// <summary>The entry whose taking out waits for Enter.</summary>
    public string? Asks => asks;

    /// <summary>How a request names a document: by its file where it has one, else by its id, since a document that was saved under another name keeps the old one as its id.</summary>
    public static string Names(string? file, string? document) => file ?? document ?? throw new ArgumentException("neither a file nor a document");
    public static string NameOf(string file) => file[(file.LastIndexOf('/') + 1)..];
    private static string ShelfOf(DocumentKind? kind) => kind switch { DocumentKind.Script => Tools, DocumentKind.Log => Results, _ => Notes };
    private static string Known(string? shelf, DocumentKind? kind) => Shelves.Any(one => one.Id == shelf) ? shelf! : ShelfOf(kind);

    /// <summary>The box is in sight, or the solve is another one: the disk is looked at once for each opening, and not more often.</summary>
    public void Shown()
    {
        if (host.Opening is not { } now) { looked = null; return; }
        if (opening != now) (opening, asks, search) = (now, null, "");
        if (looked == now) return;
        looked = now;
        host.Look();
    }

    /// <summary>The session's list changed.</summary>
    public void Take()
    {
        if (asks != null && !Entries().Any(one => one.Key == asks)) asks = null;
        Told?.Invoke();
    }

    public IReadOnlyList<BoxEntry> Entries()
    {
        var open = host.Open.Where(one => one.Kind != DocumentKind.Session).ToArray();
        var entries = new List<BoxEntry>();
        var placed = new HashSet<string>(StringComparer.Ordinal);
        foreach (BoxFile file in host.Files)
        {
            Document? document = open.FirstOrDefault(one => one.Path == file.File) ?? (file.Document is { } id ? open.FirstOrDefault(one => one.Id == id && one.Path == null) : null);
            if (document != null) placed.Add(document.Id);
            entries.Add(new BoxEntry("file/" + file.File, NameOf(file.File), Known(file.Shelf, file.Kind), file.Kind, file.File, file.Pinned, true, Word(document, file), file.File, document?.Id));
            entries.AddRange(file.Pictures.Select(one => new BoxEntry($"picture/{file.File}/{one.Cell}", one.Name, Pictures, null, file.File, false, true, null, file.File, document?.Id, one, NameOf(file.File))));
        }
        // What is open and has no place: one that was never saved, and one that the solver took out.
        entries.AddRange(open.Where(one => !placed.Contains(one.Id)).Select(one => new BoxEntry("open/" + one.Id, one.Name, ShelfOf(one.Kind), one.Kind, Names(one.Path, one.Id), false, false, Word(one, null), one.Path, one.Id)));
        return entries;
    }

    // At most one word, the one that the solver has most to do about.
    private static string? Word(Document? document, BoxFile? file) => document is { Path: null } ? Kept : document?.DiskChanged == true || document?.Held?.Place == HeldDocument.Changed ? Changed
        : file?.There == false ? Missing : document?.Dirty == true ? NotSaved : file is { Kind: null } ? UnknownKind : null;

    public BoxEntry? Entry(string? key) => key == null ? null : Entries().FirstOrDefault(one => one.Key == key);

    public static string ShelfKey(string shelf) => "shelf/" + shelf;
    /// <summary>The shelf that a row of the list stands on, or null.</summary>
    public string? ShelfAt(string? key) => key == null ? null : key.StartsWith("shelf/", StringComparison.Ordinal) ? key["shelf/".Length..] : Entry(key)?.Shelf;

    /// <summary>The rows of the list: each shelf with its sign, and below it its files, a pinned one first.</summary>
    public IReadOnlyList<PartLine> Rows()
    {
        var rows = new List<PartLine>();
        IReadOnlyList<BoxEntry> all = Entries();
        BoxEntry[] found = all.Where(one => search.Length == 0 || one.Name.Contains(search, StringComparison.OrdinalIgnoreCase)).ToArray();
        foreach (var (shelf, name) in Shelves)
        {
            BoxEntry[] there = found.Where(one => one.Shelf == shelf).OrderByDescending(one => one.Pinned).ThenBy(one => one.Name, StringComparer.OrdinalIgnoreCase).ThenBy(one => one.Key, StringComparer.Ordinal).ToArray();
            if (search.Length > 0 && there.Length == 0) continue;
            rows.Add(new PartLine(ShelfKey(shelf), [new("", Ink(shelf), Icon: Sign(shelf)), new(name, Type: TextRole.Heading)], Stop: true, Of: shelf));
            foreach (BoxEntry one in there)
            {
                var cells = new List<PartCell> { new(one.Name, one.Word == Missing ? PartCell.Dim : PartCell.Plain) };
                if (one.Picture == null) cells.Add(new("", one.Pinned ? PartCell.Press : PartCell.Off, Icon: "palette.pin", Act: PinAct, Tip: one.Pinned ? "Is a tab. Press to take the pin out (Space)" : "Keep it as a tab (Space)", End: true));
                rows.Add(new PartLine(one.Key, cells, 1, true, Act: OpenAct, Tip: one.Picture != null ? $"{one.Name}, in {one.Of}" : one.Names, Of: one));
                string? second = asks == one.Key ? $"{TakeOutWord}? {StaysOnDisk} Enter, or Escape" : one.Picture != null ? "in " + one.Of : one.Word;
                if (second != null) rows.Add(new PartLine(one.Key + "/word", [new(second, one.Word is Changed or Missing || asks == one.Key ? PartCell.Warning : PartCell.Dim, TextRole.Hint)], 2, Wraps: asks == one.Key, Of: one));
            }
        }
        if (all.Count == 0) rows.Add(new PartLine("none", [new(Empty, PartCell.Dim, TextRole.Hint)], Wraps: true));
        else if (rows.Count == 0) rows.Add(new PartLine("none", [new(NoneFound, PartCell.Dim, TextRole.Hint)], Wraps: true));
        return rows;
    }

    // The style has six kinds of things, and each shelf takes the one that is nearest to it.
    private static string Ink(string shelf) => shelf switch { Notes => "kind.library", Tools => "kind.script", Results => "kind.history", Trials => "kind.preview", _ => "kind.look" };
    public static string Sign(string shelf) => shelf switch { Notes => "workspace.reference", Tools => "library.tool", Results => "console.result", Trials => "glyph.preview", _ => "workspace.gallery" };

    // ----- the solver's presses -----

    public void Open(string? key, UserEvent by)
    {
        if (asks != null && asks == key) { TakeOut(key, by); return; }
        if (Entry(key) is not { } one) return;
        if (one.Picture is { } picture) { host.ToCell(one.File!, picture.Cell); return; }
        if (one is { Kind: null, InBox: true }) { host.Say($"{one.Name}: {UnknownKind}", true); return; }
        host.Document(OpenRow, one.Names, by);
    }

    /// <summary>The pin: a pinned file is a tab as long as the solver wants. One that is refused stays as it was, and the sentence says why.</summary>
    public void Pin(string? key, UserEvent by)
    {
        if (Entry(key) is not { Picture: null } one) return;
        if (one.File == null) { host.Say(SaveFirst, true); return; }
        Set(new { document = one.Names, pinned = !one.Pinned }, by);
    }

    public void Move(string? key, string shelf, UserEvent by)
    {
        if (Entry(key) is not { } one || one.Shelf == shelf) return;
        if (one.Picture != null || shelf == Pictures) { host.Say(PicturesStay, true); return; }
        if (one.File == null) { host.Say(SaveFirst, true); return; }
        Set(new { document = one.Names, shelf }, by);
    }

    /// <summary>To the shelf before or after its own. The shelf of the pictures is none of them.</summary>
    public void Move(string? key, int by, UserEvent asked)
    {
        if (Entry(key) is not { } one) return;
        string[] shelves = Shelves.Where(shelf => shelf.Id != Pictures).Select(shelf => shelf.Id).ToArray();
        int at = one.Picture != null ? 0 : Math.Clamp(Array.IndexOf(shelves, one.Shelf) + by, 0, shelves.Length - 1);
        Move(key, shelves[at], asked);
    }

    /// <summary>Delete: the question, which Enter answers.</summary>
    public void Ask(string? key)
    {
        if (Entry(key) is not { } one) return;
        if (one.Picture != null) { host.Say(PicturesStay, true); return; }
        if (!one.InBox) { host.Say(one.File == null ? SaveFirst : NotInBox, true); return; }
        asks = one.Key;
        Told?.Invoke();
    }

    public bool Leave() { if (asks == null) return false; asks = null; Told?.Invoke(); return true; }

    public void TakeOut(string? key, UserEvent by)
    {
        BoxEntry? one = Entry(key);
        asks = null;
        if (one is { Picture: null, InBox: true } && Set(new { document = one.Names, shelf = "" }, by)) host.Say($"{one.Name} is out of the box. {StaysOnDisk}");
        else Told?.Invoke();
    }

    /// <summary>A new file of the shelf that the row stands on: a script among the tools, a notebook elsewhere.</summary>
    public void New(string? key, UserEvent by) => host.Document(NewRow, ShelfAt(key) == Tools ? "script" : "notebook", by);

    public void Note(UserEvent by) => host.Document(NewRow, DocumentSet.NoteWord, by);

    /// <summary>The file dialog with the name marked. A closed file is opened first, since a save is of an open document.</summary>
    public void SaveAs(string? key, UserEvent by)
    {
        if (Entry(key) is not { Picture: null } one || one is { Kind: null }) return;
        if (one.Document == null) { host.Document(OpenRow, one.Names, by); one = Entry(key) ?? one; }
        if (one.Document is { } id) host.Document(SaveAsRow, id + ":", by);
    }

    private bool Set(object args, UserEvent by)
    {
        string? why = host.Run(Row, JsonSerializer.Serialize(args, Plain), by);
        if (why != null) host.Say(why, true);
        Told?.Invoke();
        return why == null;
    }
}
