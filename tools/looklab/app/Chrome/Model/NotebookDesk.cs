using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2 P7 (ADR-D01.57 to .59): what the part `notebook` does for a key and a press, and what it says. The page has the cells (NotebookPage), its runs know what
// stands under them (CellRuns), and the control only draws (Ui/NotebookView.cs). A key does one thing with the chosen cell. Nothing here chooses or writes a
// macro, and a run starts only by the solver's press or by their own edit, as CellRuns has it.

/// <summary>What the runs of this window say of a cell beside its result: words while it runs or waits for the solver, and how many more shares it asks for.</summary>
public sealed record CellAsks(string Words, string? More = null);

/// <summary>What the desk asks of the window.</summary>
public interface INotebookWindow
{
    /// <summary>The notebook in hand, or null while a script or nothing is.</summary>
    NotebookPage? Page { get; }
    /// <summary>A script file is in hand: the one cell of its page.</summary>
    bool Script { get; }
    /// <summary>Why the page takes no edit now, or null.</summary>
    string? Stops { get; }
    /// <summary>Why nothing runs from where the notebook stands, or null.</summary>
    string? NoRun { get; }
    CellAsks? Asks(string cell);
    /// <summary>Asks for a picture's file, for the place in the notebook.</summary>
    void Picture(int at);
    /// <summary>A notebook with the script in hand as its cell.</summary>
    void AsNotebook();
    void Say(string words, bool warns = false);
    /// <summary>The solver began a script with this text: it is theirs, and the host is told so before the field shows it.</summary>
    void Made(string text) { }
}

public enum NoteInk { Plain, Dim, Stale, Pending, Invalid }

/// <summary>A line under a cell.</summary>
public sealed record NoteLine(string Text, NoteInk Ink = NoteInk.Plain);

public sealed partial class NotebookDesk(INotebookWindow window)
{
    public const string OneCell = "A script has one cell.", AsNotebook = "Save as notebook", Empty = "No cells yet. T begins a text, S a script, P a picture.", NoPicture = "A picture stays a picture.", OtherKind = "This cell is of a later version. It stays as it is.",
        NothingBack = "There is no step back.", NothingAgain = "There is no step forward.", NoneHasIt = "No cell has this.", MissingPicture = "missing", Foreign = "Open this cell as a script of its own to run it.";
    /// <summary>The keys that the part keeps while a cell is chosen and the keys are not inside it.</summary>
    public static readonly IReadOnlyList<string> Keys = Array.AsReadOnly(new[] { "Up", "Down", "Home", "End", "PageUp", "PageDown", "Enter", "Kp Enter", "Escape", "A", "B", "T", "S", "P", "Insert", "Delete", "F2", "Slash", "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z",
        "Ctrl+Enter", "Ctrl+Kp Enter", "Shift+F5", "Alt+Up", "Alt+Down" });
    /// <summary>The keys that are the notebook's also inside a cell.</summary>
    public static readonly IReadOnlyList<string> Inside = Array.AsReadOnly(new[] { "Escape", "Ctrl+Enter", "Ctrl+Kp Enter", "Shift+F5" });
    private const int Jump = 8;

    /// <summary>What is being named: the title, a script cell's module or a picture's caption, by the cell, or "" for the title. Null while nothing is.</summary>
    public string? Naming { get; private set; }
    public string NamingText { get; private set; } = "";
    /// <summary>The search stands.</summary>
    public bool Searching { get; private set; }
    public string Search { get; private set; } = "";
    /// <summary>The cell that Delete was pressed on stands no more; this says it once, with the way back.</summary>
    public event Action? Changed;

    private NotebookPage? Page => window.Page is { Problem: null } page ? page : null;
    private int At => Page is { } page ? Index(page, page.Chosen) : -1;
    private static int Index(NotebookPage page, string? id) { for (int i = 0; i < page.Cells.Count; i++) if (page.Cells[i].Id == id) return i; return -1; }
    private void Tell() => Changed?.Invoke();

    /// <summary>Another notebook is in hand.</summary>
    public void Forget() { (Naming, NamingText, Searching, Search) = (null, "", false, ""); Tell(); }

    // ----- the keys -----

    /// <summary>One key with a cell chosen. Whether it was the notebook's: it then goes nowhere else, also where nothing could be done.</summary>
    public bool Key(string key)
    {
        if (Page is not { } page)
        {
            if (!window.Script) return false;
            if (key is "A" or "B" or "Insert") { Add(0, PageCellKind.Script); return true; }
            return false;
        }
        if (page.Inside && !Inside.Contains(key)) return false;
        switch (key)
        {
            case "Up": page.Go(-1); break;
            case "Down": page.Go(1); break;
            case "PageUp": page.Go(-Jump); break;
            case "PageDown": page.Go(Jump); break;
            case "Home": page.Go(-page.Cells.Count); break;
            case "End": page.Go(page.Cells.Count); break;
            case "Enter" or "Kp Enter": Into(page.Chosen); break;
            case "Escape":
                if (page.Inside) page.Choose(page.Chosen);
                else if (page.Runs.Now != null || page.Runs.Waiting.Count > 0) page.Runs.Stop();
                else return false;
                break;
            case "A": Add(Math.Max(0, At), PageCellKind.Script); break;
            case "B" or "Insert": Add(At + 1, PageCellKind.Script); break;
            case "T": Become(PageCellKind.Text); break;
            case "S": Become(PageCellKind.Script); break;
            case "P": Picture(); break;
            case "Delete": Remove(page.Chosen); break;
            case "F2": Name(page.Find(page.Chosen) is { Kind: PageCellKind.Script or PageCellKind.Picture } cell ? cell.Id : ""); break;
            case "Slash": Searching = true; Tell(); break;
            case "Ctrl+Z": Says(page.StepBack(), NothingBack, page.Back == 0); break;
            case "Ctrl+Y" or "Ctrl+Shift+Z": Says(page.StepAgain(), NothingAgain, page.Again == 0); break;
            case "Ctrl+Enter" or "Ctrl+Kp Enter": Run(page.Chosen); break;
            case "Shift+F5": RunFrom(page.Chosen); break;
            case "Alt+Up": Move(page.Chosen, At - 1); break;
            case "Alt+Down": Move(page.Chosen, At + 1); break;
            default: return false;
        }
        Tell();
        return true;
    }

    // What the page refused, in a sentence with the cell where it is.
    private bool Says(NotebookProblem? why, string? none = null, bool nothing = false)
    {
        if (why == null) return true;
        window.Say(nothing && none != null ? none : (why.Cell is { } cell ? string.Create(CultureInfo.InvariantCulture, $"Cell {cell}: {why.Why}") : Upper(why.Why)), true);
        return false;
    }
    private static string Upper(string words) => words.Length == 0 ? words : char.ToUpperInvariant(words[0]) + words[1..] + (words[^1] == '.' ? "" : ".");
    // Whether the page takes an edit now.
    private bool Takes(out NotebookPage page)
    {
        page = Page!;
        if (Page == null) return false;
        if (window.Stops is not { } why) return true;
        window.Say(Upper(why), true);
        return false;
    }

    // ----- the cells -----

    public void Choose(string? id) { Page?.Choose(id); Tell(); }
    public void Into(string? id)
    {
        if (Page is not { } page || page.Find(id) is not { } cell) return;
        page.Choose(cell.Id, cell.HasText);
        if (cell.Kind == PageCellKind.Picture) Name(cell.Id);
        Tell();
    }
    public void Out() { if (Page is { Inside: true } page) { page.Choose(page.Chosen); Tell(); } }

    /// <summary>A new cell at this place, with the keys in it. A script file has one cell, and says what can be done instead.</summary>
    public void Add(int at, PageCellKind kind)
    {
        if (window.Script) { window.Say(OneCell, true); return; }
        if (!Takes(out var page)) return;
        if (kind == PageCellKind.Picture) { window.Picture(at); return; }
        string module = kind == PageCellKind.Script ? Fresh(page) : "";
        if (Says(page.Insert(Math.Clamp(at, 0, page.Cells.Count), kind, kind == PageCellKind.Script ? Begin(module) : "", module)))
        {
            string made = page.Chosen!; if (kind == PageCellKind.Script) window.Made(Begin(module));
            if (kind == PageCellKind.Script) page.Put(made, new CellPlace(page.Shown(made).Length, page.Shown(made).Length, 0));
            page.Choose(made, true);
        }
        Tell();
    }

    /// <summary>What a new script begins with: the two lines that every script needs, and nothing that does anything.</summary>
    public static string Begin(string module) => $"edition \"6cs-1\";\nmodule {module} requires [];\n\n";
    private static string Fresh(NotebookPage page)
    {
        var names = page.Cells.Where(cell => cell.Kind == PageCellKind.Script).Select(Module).ToHashSet(StringComparer.Ordinal);
        for (int n = 1; ; n++) if (string.Create(CultureInfo.InvariantCulture, $"cell_{n}") is var name && !names.Contains(name)) return name;
    }

    private void Become(PageCellKind kind)
    {
        if (!Takes(out var page)) return;
        if (page.Find(page.Chosen) is not { } cell) { Add(page.Cells.Count, kind); return; }
        if (cell.Kind == kind) return;
        if (cell.Kind is PageCellKind.Picture or PageCellKind.Other) { window.Say(cell.Kind == PageCellKind.Picture ? NoPicture : OtherKind, true); return; }
        string module = kind == PageCellKind.Script ? Named(cell.Text) ?? Fresh(page) : "", had = page.Shown(cell.Id);
        // A new script that holds no more than its two lines is a new text, and the other way round.
        bool blank = kind == PageCellKind.Script ? had.Trim().Length == 0 : had == Begin(Module(cell));
        if (Says(page.Become(cell.Id, kind, module)) && blank) Says(page.Type(cell.Id, kind == PageCellKind.Script ? Begin(module) : "", 0, true));
    }

    private void Picture()
    {
        if (!Takes(out var page)) return;
        window.Picture(page.Cells.Count == 0 ? 0 : At + 1);
    }

    public void Remove(string? id) { if (id != null && Takes(out var page)) Says(page.Remove(id)); Tell(); }
    public void Move(string? id, int to)
    {
        if (id == null || !Takes(out var page) || to < 0 || to >= page.Cells.Count || Index(page, id) == to) return;
        Says(page.Move(id, to)); Tell();
    }

    // ----- names -----

    /// <summary>Opens the field for the name of a cell, or for the title.</summary>
    public void Name(string cell)
    {
        if (!Takes(out var page)) return;
        (Naming, NamingText) = (cell, page.Find(cell) is not { } of ? page.Title : of.Kind == PageCellKind.Picture ? of.Caption : Module(of)); Tell();
    }

    public void LeaveName() { Naming = null; Tell(); }

    public void Named(string cell, string name)
    {
        if (Naming != cell || !Takes(out var page)) return;
        name = name.Trim();
        if (page.Find(cell) is not { } of) { if (Says(page.Name(name))) Naming = null; }
        else if (of.Kind == PageCellKind.Picture) { if (Says(page.Caption(cell, name))) Naming = null; }
        else if (!ModuleName().IsMatch(name)) window.Say("A module's name has small letters, digits and _, and begins with a letter.", true);
        else
        {
            // The name is in the script's own line too: both are the same name.
            string text = page.Shown(cell);
            Match line = ModuleLine().Match(text);
            if (Says(page.NameModule(cell, name)) && (!line.Success || Says(page.Type(cell, text[..line.Groups[1].Index] + name + text[(line.Groups[1].Index + line.Groups[1].Length)..], 0, true)))) Naming = null;
        }
        Tell();
    }

    [GeneratedRegex(@"^[ \t]*module[ \t]+([A-Za-z_][A-Za-z0-9_.]*)", RegexOptions.Multiline | RegexOptions.CultureInvariant)] private static partial Regex ModuleLine();
    [GeneratedRegex(@"^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$", RegexOptions.CultureInvariant)] private static partial Regex ModuleName();
    private static string? Named(string text) => ModuleLine().Match(text) is { Success: true } line ? line.Groups[1].Value : null;
    /// <summary>The name of a script cell: the one that its own text says, else the file's.</summary>
    public static string Module(PageCell cell) => Named(cell.Text) ?? cell.Module;

    // ----- the search -----

    public void Seek(string words) { Search = words; Find(0, true); }
    /// <summary>The next cell, or the one before, that has the words.</summary>
    public void Find(int by, bool stay = false)
    {
        if (Page is { } page && Search.Length > 0 && page.Cells.Count > 0)
        {
            int n = page.Cells.Count, from = Math.Max(0, At), step = by < 0 ? -1 : 1;
            for (int i = stay ? 0 : 1; i <= n; i++)
            {
                PageCell cell = page.Cells[((from + step * i) % n + n) % n];
                if (!(Head(cell) + "\n" + page.Shown(cell.Id) + "\n" + cell.Result?.Text).Contains(Search, StringComparison.OrdinalIgnoreCase)) continue;
                page.Choose(cell.Id); Tell(); return;
            }
            window.Say(NoneHasIt, true);
        }
        Tell();
    }
    public void LeaveSearch() { (Searching, Search) = (false, ""); Tell(); }

    // ----- runs -----

    public void Run(string? id)
    {
        if (Page is not { } page || id == null) return;
        if ((window.NoRun ?? page.Runs.Run(id)) is { } why) window.Say("Nothing ran: " + RowWords.Plain(why), true);
        Tell();
    }
    public void RunFrom(string? id)
    {
        if (Page is not { } page || id == null) return;
        if ((window.NoRun ?? page.Runs.RunFrom(id)) is { } why) window.Say("Nothing ran: " + RowWords.Plain(why), true);
        Tell();
    }
    public void Pause() { if (Page is { } page) { page.Runs.Paused = !page.Runs.Paused; Tell(); } }

    // ----- the words -----

    /// <summary>The line over a cell.</summary>
    public static string Head(PageCell cell) => cell.Kind switch { PageCellKind.Script => Module(cell), PageCellKind.Picture => cell.Name, PageCellKind.Other => cell.KindWord, _ => "" };

    /// <summary>What stands under a script: its result with the step where it was made, and why it is an older one. The words of a run come before it.</summary>
    public IReadOnlyList<NoteLine> Under(PageCell cell)
    {
        var lines = new List<NoteLine>();
        if (Page is not { } page || cell.Kind != PageCellKind.Script) return lines;
        CellNow now = page.Runs.Of(cell.Id);
        CellAsks? asks = window.Asks(cell.Id);
        if (now.Runs) lines.Add(new(asks?.Words ?? "running", NoteInk.Pending));
        else if (now.Waits) lines.Add(new(CellNow.Waiting, NoteInk.Pending));
        if (now.Why is { } why) lines.Add(new(RowWords.Plain(why) is { Length: > 0 } words ? Upper(words) : "The run gave no result.", NoteInk.Invalid));
        if (page.Held.Contains(cell.Id)) lines.Add(new("This text is not in the notebook: it has no room for it.", NoteInk.Invalid));
        if (cell.Result is not { } result) return lines;
        lines.Add(new(result.Text, now.Dim ? NoteInk.Stale : NoteInk.Plain));
        lines.Add(new($"at step {Step(result.Step)}{(Older(now.Old) is { } older ? " \u00b7 " + older : "")}", NoteInk.Dim));
        return lines;
    }
    public static string Step(long step) => step.ToString("N0", CultureInfo.InvariantCulture);
    /// <summary>Which of the two made a result an older one: the text, or the solve. An import counts as the text.</summary>
    public static string? Older(CellOld old) => old == CellOld.None ? null : old.HasFlag(CellOld.Text) ? "the text changed since" : old.HasFlag(CellOld.Turn) ? "before the last turn" : old.HasFlag(CellOld.Import) ? "an import changed since" : "the solve changed since";
}
