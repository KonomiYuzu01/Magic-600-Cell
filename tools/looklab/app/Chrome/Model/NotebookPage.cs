using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 P7 (ADR-D01.57, .58, .59): a notebook as the window has it: its cells, the chosen one, and for each cell the caret, the selection
// and the scroll place. The file is the reader's (INotebookReader, renderer/bridge/editor/src/notebook.rs): every edit is made there, and this
// class does to its own list what the reader says that changed. So nothing here parses or writes a .6nb, and what a later version put into one
// stays where it is. Which cells run is CellRuns' to know. The column of results (Notebook.cs) is the older form.

/// <summary>Why a notebook does not read, or why an edit of it was not made: the cell from 1, or null for the whole, and the line from 1.</summary>
public sealed record NotebookProblem(int? Cell, int Line, string Why)
{
    public static NotebookProblem Read(string json)
    {
        using JsonDocument told = JsonDocument.Parse(json);
        JsonElement cell = told.RootElement.GetProperty("cell");
        return new NotebookProblem(cell.ValueKind == JsonValueKind.Number ? cell.GetInt32() : null, told.RootElement.GetProperty("line").GetInt32(), told.RootElement.GetProperty("why").GetString()!);
    }

    /// <summary>What the page says in the place of its cells (P7.15).</summary>
    public string Unread => Cell is { } cell ? FormattableString.Invariant($"This notebook cannot be read: cell {cell}, line {Line}.") : FormattableString.Invariant($"This notebook cannot be read: line {Line}.");
}

/// <summary>What the reader says to an opening or an edit: its answer, or why there is none.</summary>
public sealed record NotebookAnswer(string? Says, NotebookProblem? Refused);

/// <summary>One open notebook behind the editor library's m6e_notebook functions. It also opens for a file that does not read, and then
/// says why, has no text and takes no edit.</summary>
public interface INotebookReader : IDisposable
{
    NotebookAnswer Opened { get; }
    /// <summary>Makes one edit, whole or not at all.</summary>
    NotebookAnswer Edit(string edit);
    /// <summary>The file as it is now, or null for one that did not read.</summary>
    string? Text { get; }
}

public enum PageCellKind { Text, Script, Picture, Other }

/// <summary>What a run of a cell gave, as the file keeps it.</summary>
public sealed record PageResult(string Text, string Value, long Step, string State, string Source, string Run);

/// <summary>A cell. KindWord is the file's word for its kind, which this program does not know where Kind is Other. Edit: the number of its text in
/// this page; another one is another text, also where the letters are the same again.</summary>
public sealed record PageCell(string Id, PageCellKind Kind, string KindWord)
{
    public string Text { get; init; } = "";
    public string Module { get; init; } = "";
    public string Digest { get; init; } = "";
    public PageResult? Result { get; init; }
    public string Name { get; init; } = "";
    public string Sha256 { get; init; } = "";
    public long Bytes { get; init; }
    public string Caption { get; init; } = "";
    public long Edit { get; init; }
    public bool HasText => Kind is PageCellKind.Text or PageCellKind.Script;
}

/// <summary>Where the solver is in a cell's text, in UTF-16: the caret, the other end of the selection, and the line on top.</summary>
public readonly record struct CellPlace(int Caret, int Anchor, double Scroll);

public sealed class NotebookPage : IDisposable
{
    public const string Closed = "the notebook is closed";
    private static readonly JsonSerializerOptions Plain = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private readonly INotebookReader reader;
    private readonly List<PageCell> cells = new();
    private readonly Dictionary<string, CellPlace> places = new(StringComparer.Ordinal);
    // What was typed and not taken, because the notebook has no room for it: the page shows it, and it is not in the file.
    private readonly Dictionary<string, string> held = new(StringComparer.Ordinal);
    private long edits;
    // The cell in which the solver is typing: what is typed until they leave it is one step of the way back.
    private string? stay;
    private bool closed;

    public NotebookPage(INotebookReader reader, ICellHost host, RerunSetting rerun, CellSitting? sitting = null)
    {
        this.reader = reader;
        Runs = new CellRuns(this, host, rerun, sitting ?? CellSitting.Window);
        Problem = reader.Opened.Refused;
        if (reader.Opened.Says is not { } says) return;
        using JsonDocument answer = JsonDocument.Parse(says);
        Title = answer.RootElement.GetProperty("title").GetString()!;
        foreach (JsonElement cell in answer.RootElement.GetProperty("cells").EnumerateArray()) cells.Add(Read(cell) with { Edit = ++edits });
    }

    /// <summary>Why the file does not read, or null. Such a page has no cells, takes no edit and has no text, so nothing is saved over the file.</summary>
    public NotebookProblem? Problem { get; }
    public string Title { get; private set; } = "";
    public IReadOnlyList<PageCell> Cells => cells;
    public CellRuns Runs { get; }
    /// <summary>The chosen cell, and whether the keys are inside it.</summary>
    public string? Chosen { get; private set; }
    public bool Inside { get; private set; }
    /// <summary>The steps of the way back, and forth again.</summary>
    public int Back { get; private set; }
    public int Again { get; private set; }
    /// <summary>It grows with each change of the file: an edit, or a new result. Nothing that dims makes it grow.</summary>
    public long Revision { get; private set; }
    /// <summary>The file as it is now, or null where there is none to save.</summary>
    public string? Text => Problem != null || closed ? null : reader.Text;
    /// <summary>The cells whose typed text is not in the file. While there is one, the notebook is not saved whole.</summary>
    public IReadOnlyList<string> Held => cells.Where(cell => held.ContainsKey(cell.Id)).Select(cell => cell.Id).ToArray();
    internal bool Holds(string id) => held.ContainsKey(id);
    public event Action? Changed;

    public PageCell? Find(string? id) => cells.Find(cell => cell.Id == id);
    /// <summary>The text that the cell shows: what was typed, also where the notebook had no room for it.</summary>
    public string Shown(string id) => held.GetValueOrDefault(id) ?? Find(id)?.Text ?? "";

    // ----- the chosen cell, and the places in the texts -----

    public void Choose(string? id, bool inside = false)
    {
        PageCell? cell = Find(id);
        if (cell?.Id != stay || !inside) stay = null;
        (Chosen, Inside) = (cell?.Id, inside && cell is { HasText: true });
        Changed?.Invoke();
    }

    /// <summary>The arrows: to the cell so many places on, and no further than the ends.</summary>
    public void Go(int by)
    {
        if (cells.Count == 0) return;
        int at = cells.FindIndex(cell => cell.Id == Chosen);
        Choose(cells[at < 0 ? by < 0 ? cells.Count - 1 : 0 : Math.Clamp(at + by, 0, cells.Count - 1)].Id);
    }

    /// <summary>Where the solver was in this cell. A place that the text has no more is the nearest one, and never the middle of a character.</summary>
    public CellPlace Place(string id)
    {
        string text = Shown(id);
        CellPlace place = places.GetValueOrDefault(id);
        return place with { Caret = Bound(text, place.Caret), Anchor = Bound(text, place.Anchor) };
    }
    public void Put(string id, CellPlace place) { if (Find(id) != null) places[id] = place; }

    private static int Bound(string text, int at)
    {
        at = Math.Clamp(at, 0, text.Length);
        return Splits(text, at) ? at - 1 : at;
    }
    private static bool Splits(string text, int at) => at > 0 && at < text.Length && char.IsHighSurrogate(text[at - 1]) && char.IsLowSurrogate(text[at]);

    /// <summary>What makes the one text of the other: the place in the one, and what stands there then. It never cuts a character of two units.</summary>
    public static (int Start, int End, string Text) Difference(string had, string has)
    {
        int start = 0, tail = 0, most = Math.Min(had.Length, has.Length);
        while (start < most && had[start] == has[start]) start++;
        if (Splits(had, start) || Splits(has, start)) start--;
        while (tail < most - start && had[^(tail + 1)] == has[^(tail + 1)]) tail++;
        if (Splits(had, had.Length - tail) || Splits(has, has.Length - tail)) tail--;
        return (start, had.Length - tail, has[start..(has.Length - tail)]);
    }

    // Half a character alone has no place in a file: it becomes the sign for one that is not known.
    internal static string Whole(string text)
    {
        char[]? whole = null;
        for (int i = 0; i < text.Length; i++)
        {
            if (!char.IsSurrogate(text[i])) continue;
            if (char.IsHighSurrogate(text[i]) && i + 1 < text.Length && char.IsLowSurrogate(text[i + 1])) { i++; continue; }
            (whole ??= text.ToCharArray())[i] = '\uFFFD';
        }
        return whole == null ? text : new string(whole);
    }

    // ----- the edits -----

    /// <summary>The cell has this text now, by the solver's own hand, at this time in seconds. Null, or why the notebook does not take it: the page then
    /// keeps it and shows it, and tries the whole of it again with the next one. back: the text field took a step back or forth, which starts no run.</summary>
    public NotebookProblem? Type(string id, string text, double at, bool back = false)
    {
        if (Problem != null) return Problem;
        // Nobody saves what a closed page would hold.
        if (closed) return new NotebookProblem(null, 1, Closed);
        if (Find(id) is not { HasText: true } cell) return Gone();
        text = Whole(text);
        bool again = held.ContainsKey(id);
        if (text == cell.Text && !again) return null;
        NotebookProblem? why = null;
        if (text != cell.Text)
        {
            (int start, int end, string put) = Difference(cell.Text, text);
            why = Make(new { @do = "text", cell = id, start, end, text = put, joins = stay == id });
            if (why == null) stay = id;
        }
        if (why != null) held[id] = text; else held.Remove(id);
        if (back) Runs.Changed(id); else Runs.Typed(id, at);
        Changed?.Invoke();
        return why;
    }

    public NotebookProblem? Name(string title) => Made(new { @do = "title", title = Whole(title) });
    /// <summary>A new text or script at this place, which is then the chosen one.</summary>
    public NotebookProblem? Insert(int at, PageCellKind kind, string text = "", string module = "")
    {
        object edit = kind switch
        {
            PageCellKind.Text => new { @do = "insert", at, kind = "text", text = Whole(text) },
            PageCellKind.Script => new { @do = "insert", at, kind = "script", module = Whole(module), text = Whole(text) },
            _ => throw new ArgumentOutOfRangeException(nameof(kind)),
        };
        return Made(edit);
    }
    /// <summary>A new picture at this place, whose file the host has (m6h_picture_add).</summary>
    public NotebookProblem? InsertPicture(int at, string name, string sha256, long bytes, string caption = "") =>
        Made(new { @do = "insert", at, kind = "picture", name, sha256, bytes, caption = Whole(caption) });
    public NotebookProblem? Remove(string id) => Made(new { @do = "remove", cell = id });
    public NotebookProblem? Move(string id, int to) => Made(new { @do = "move", cell = id, to });
    public NotebookProblem? Become(string id, PageCellKind kind, string module = "") => kind switch
    {
        PageCellKind.Text => Made(new { @do = "kind", cell = id, to = "text" }),
        PageCellKind.Script => Made(new { @do = "kind", cell = id, to = "script", module = Whole(module) }),
        _ => throw new ArgumentOutOfRangeException(nameof(kind)),
    };
    public NotebookProblem? NameModule(string id, string module) => Made(new { @do = "module", cell = id, module = Whole(module) });
    public NotebookProblem? Caption(string id, string caption) => Made(new { @do = "caption", cell = id, caption = Whole(caption) });
    /// <summary>The notebook's own way back. While a cell shows text that is not in the file, a step would change the file behind it unseen: it is refused
    /// then, and the answer names the cell.</summary>
    public NotebookProblem? StepBack() => Hidden() ?? Made(new { @do = "back" });
    public NotebookProblem? StepAgain() => Hidden() ?? Made(new { @do = "again" });
    private NotebookProblem? Hidden() => cells.FindIndex(cell => held.ContainsKey(cell.Id)) is >= 0 and var at ? new NotebookProblem(at + 1, 1, CellRuns.NoRoom) : null;
    // What a run gave. It is no step of the way back, and the notebook is unsaved with it.
    internal NotebookProblem? Give(string id, PageResult result) => Make(new
    {
        @do = "result", cell = id, result = new { text = Whole(result.Text), value = result.Value, step = result.Step, state = result.State, source = result.Source, run = result.Run },
    });

    private static NotebookProblem Gone() => new(null, 1, "the cell is not there any more");

    private NotebookProblem? Made(object edit)
    {
        NotebookProblem? why = Make(edit);
        if (why == null) stay = null;
        Changed?.Invoke();
        return why;
    }

    private NotebookProblem? Make(object edit)
    {
        if (Problem != null) return Problem;
        if (closed) return new NotebookProblem(null, 1, Closed);
        NotebookAnswer told = reader.Edit(JsonSerializer.Serialize(edit, Plain));
        if (told.Says is not { } says) return told.Refused ?? throw new InvalidOperationException("the reader said nothing");
        using JsonDocument answer = JsonDocument.Parse(says);
        (Back, Again) = (answer.RootElement.GetProperty("back").GetInt32(), answer.RootElement.GetProperty("again").GetInt32());
        foreach (JsonElement change in answer.RootElement.GetProperty("changed").EnumerateArray()) Take(change);
        Revision++;
        return null;
    }

    private void Take(JsonElement change)
    {
        string? what = change.GetProperty("do").GetString();
        switch (what)
        {
            case "title": Title = change.GetProperty("title").GetString()!; break;
            case "insert":
                PageCell made = Read(change.GetProperty("cell")) with { Edit = ++edits };
                cells.Insert(change.GetProperty("at").GetInt32(), made);
                (Chosen, Inside) = (made.Id, false);
                break;
            case "cell":
                int at = change.GetProperty("at").GetInt32();
                PageCell had = cells[at], now = Read(change.GetProperty("cell"));
                bool same = had.Text == now.Text && had.Kind == now.Kind;
                cells[at] = now with { Edit = same ? had.Edit : ++edits };
                // Another module name is an edit too: a cell that waits does not run under it unasked. What is on its way is still of this text.
                if (!same || had.Module != now.Module) Runs.Changed(now.Id);
                break;
            case "remove":
                int from = cells.FindIndex(cell => cell.Id == change.GetProperty("cell").GetString());
                string gone = cells[from].Id;
                cells.RemoveAt(from);
                if (Chosen == gone) (Chosen, Inside) = (cells.Count == 0 ? null : cells[Math.Min(from, cells.Count - 1)].Id, false);
                Runs.Changed(gone);
                break;
            case "move":
                int place = cells.FindIndex(cell => cell.Id == change.GetProperty("cell").GetString());
                PageCell moved = cells[place];
                cells.RemoveAt(place);
                cells.Insert(change.GetProperty("to").GetInt32(), moved);
                break;
            default: throw new FormatException("the reader changed something that this page does not know: " + what);
        }
    }

    private static PageCell Read(JsonElement of)
    {
        string Of(string name) => of.GetProperty(name).GetString()!;
        string word = Of("kind");
        var cell = new PageCell(Of("id"), of.GetProperty("known").GetBoolean() ? word switch { "text" => PageCellKind.Text, "script" => PageCellKind.Script, "picture" => PageCellKind.Picture, _ => PageCellKind.Other } : PageCellKind.Other, word);
        return cell.Kind switch
        {
            PageCellKind.Text => cell with { Text = Of("text") },
            PageCellKind.Script => cell with { Text = Of("text"), Module = Of("module"), Digest = Of("digest"), Result = Result(of.GetProperty("result")) },
            PageCellKind.Picture => cell with { Name = Of("name"), Sha256 = Of("sha256"), Bytes = of.GetProperty("bytes").GetInt64(), Caption = Of("caption") },
            _ => cell,
        };
    }

    private static PageResult? Result(JsonElement of)
    {
        string Of(string name) => of.GetProperty(name).GetString()!;
        return of.ValueKind == JsonValueKind.Null ? null : new PageResult(Of("text"), Of("value"), of.GetProperty("step").GetInt64(), Of("state"), Of("source"), Of("run"));
    }

    internal void Tell() => Changed?.Invoke();

    /// <summary>The notebook closes: its runs end, and none that ends later gives it anything.</summary>
    public void Dispose()
    {
        if (closed) return;
        Runs.Close();
        closed = true;
        reader.Dispose();
    }
}
