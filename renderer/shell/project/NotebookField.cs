using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2 P7: the open notebooks of the session as the window edits them. Each that was shown has one <see cref="NotebookPage"/> for as long as its document
/// is open. The session owns every text: what a page's edits come to goes to it once a frame, by the way of every other text
/// (<see cref="SessionServices.Unsent"/>), against the text that the page was made of. A change that the session refused stays in the page, which then takes
/// no edit until the solver copied it or took the session's. Another text of the session, of a program or of the file, makes the page anew at the
/// same cell.
/// </summary>
internal sealed class NotebookField(SessionServices services)
{
    public const string NoReader = "the notebook's reader is not in this window", CopyLabel = ScriptField.CopyLabel, TakeLabel = ScriptField.TakeLabel;

    /// <summary>One open notebook. Of: the document at the text that the page has.</summary>
    internal sealed class Sheet(HeldDocument of, NotebookPage page)
    {
        public HeldDocument Of { get; internal set; } = of;
        public NotebookPage Page { get; internal set; } = page;
        // The page at its last Revision that was given or read, and the change that the session refused.
        internal long Told = page.Revision;
        internal (string Text, string Why, bool Copied)? Refused;
        internal string Name = "";
        internal bool Dropped;

        /// <summary>Whether the solver has to choose between the page's text and the session's.</summary>
        public bool Stops => Refused != null;
        public string? Why => Refused is { } no ? $"the session does not have what was typed in {Name}: {no.Why}" + (no.Copied ? " · copied · take the session's text" : " · copy it or take the session's text") : null;
    }

    private readonly Dictionary<string, Sheet> _open = new(StringComparer.Ordinal);

    /// <summary>Opens the reader of a notebook's text. Null in a window without the editor's library.</summary>
    public Func<string, INotebookReader>? Reader { get; set; }
    /// <summary>Who runs the cells of a page.</summary>
    public ICellHost Host { get; set; } = new Nobody();
    public Func<double> Clock { get; init; } = () => Environment.TickCount64 / 1000.0;
    /// <summary>The next change of the code field is a step of its own way back.</summary>
    public bool StepsBack { get; set; }
    /// <summary>Another page is in hand, or the one in hand changed.</summary>
    public event Action? Changed;
    /// <summary>The solver edited a notebook.</summary>
    public event Action? Edited;
    /// <summary>A page is there, or goes.</summary>
    public event Action<Sheet>? Made;

    private sealed class Nobody : ICellHost
    {
        public string? Start(CellRun run) => "cells do not run in this window";
        public void Stop(CellRun run) { }
    }

    public IEnumerable<Sheet> All => _open.Values;

    /// <summary>The notebook that the window shows, or null while a script, a log or the session is.</summary>
    public Sheet? Now { get; private set; }

    /// <summary>Why the notebook that is shown has no page, or null.</summary>
    public string? Missing { get; private set; }

    private static string Key(HeldDocument of) => $"{of.Opening}\n{of.Id}\n{of.Number}";

    // ----- the cell in hand, as the code field has it -----

    private const char Of = '\n';

    /// <summary>The script cell that the code field shows, as a document that only the field knows, or null.</summary>
    public HeldDocument? Hand => Now is { } sheet && sheet.Page.Find(sheet.Page.Chosen) is { Kind: PageCellKind.Script } cell
        ? new HeldDocument(sheet.Of.Id + Of + cell.Id, DocumentKind.Script, null, sheet.Page.Shown(cell.Id), cell.Digest, false)
            { Opening = sheet.Of.Opening, Number = sheet.Of.Number, Edit = cell.Edit, Unreadable = sheet.Why }
        : null;

    public static bool IsCell(HeldDocument? of) => of?.Id.Contains(Of, StringComparison.Ordinal) == true;
    public static bool IsCell(string? script) => script?.Contains(Of, StringComparison.Ordinal) == true;

    /// <summary>The code field has this text of the cell now.</summary>
    public void Type(HeldDocument cell, string text)
    {
        var (back, at) = (StepsBack, cell.Id.LastIndexOf(Of));
        StepsBack = false;
        if (_open.Values.FirstOrDefault(sheet => sheet.Of.Opening == cell.Opening && sheet.Of.Number == cell.Number && sheet.Of.Id == cell.Id[..at]) is not { Stops: false } sheet) return;
        sheet.Page.Type(cell.Id[(at + 1)..], text, Clock(), back);
    }

    // ----- the way to the session -----

    /// <summary>Gives the session what was edited since the last frame.</summary>
    public void Read()
    {
        foreach (var sheet in _open.Values.ToArray()) Give(sheet);
    }

    private void Give(Sheet sheet)
    {
        if (sheet.Stops || sheet.Told == sheet.Page.Revision || sheet.Page.Text is not { } text) return;
        sheet.Told = sheet.Page.Revision;
        if (text == sheet.Of.Text && services.Unsent.Of(sheet) == null) return;
        services.Unsent.Give(sheet, sheet.Name, text, words => Goes(sheet, words));
        Safe.Raise(Edited);
    }

    private string? Goes(Sheet sheet, string text)
    {
        var (made, why, busy) = services.Edit(sheet.Of, text);
        if (busy) return why;
        if (made != null) { sheet.Of = made; return null; }
        sheet.Refused = (text, why!, false);
        Changed?.Invoke();
        return null;
    }

    /// <summary>Shows what the session has now: pages of closed documents go, and one whose document has another text is made anew.</summary>
    public void Bind()
    {
        Read();
        var held = services.Set.Documents.Where(document => document.Kind == DocumentKind.Notebook).Select(document => (document, of: document.Held!)).Where(one => one.of != null).ToArray();
        foreach (var (key, sheet) in _open.Where(one => !held.Any(document => Key(document.of) == one.Key)).ToArray())
        {
            // A text that is nowhere else stays until the solver has a copy of it, or until its solve is left.
            if (sheet.Refused is { Copied: false } && sheet.Of.Opening == services.Opening) continue;
            _open.Remove(key);
            Drop(sheet);
        }
        foreach (var (document, of) in held)
        {
            if (!_open.TryGetValue(Key(of), out var sheet)) continue;
            sheet.Name = document.Name;
            Follow(sheet, of);
        }
        var active = services.Set.Active is { Kind: DocumentKind.Notebook, Held: { } shown } ? shown : null;
        var (was, missing) = (Now, Missing);
        (Now, Missing) = active == null ? (null, null) : Open(active, services.Set.Active.Name);
        if (!ReferenceEquals(was, Now) || missing != Missing) Changed?.Invoke();
    }

    private void Follow(Sheet sheet, HeldDocument of)
    {
        if (services.Unsent.Of(sheet) != null) return;
        if (sheet.Refused is { } refused)
        {
            // The session has it after all, and only its answer did not read.
            if (of.Text != refused.Text) return;
            sheet.Refused = null;
        }
        bool same = of.Text == sheet.Of.Text && of.Digest == sheet.Of.Digest;
        sheet.Of = of;
        if (!same) Anew(sheet);
    }

    private (Sheet? Sheet, string? Missing) Open(HeldDocument of, string name)
    {
        if (_open.TryGetValue(Key(of), out var sheet)) return (sheet, null);
        if (of.Unreadable is { } not) return (null, not);
        if (Reader is not { } reader) return (null, NoReader);
        if (of.Text is not { } text) return (null, services.Unread ?? "its text is not read yet");
        sheet = new Sheet(of, new NotebookPage(reader(text), Host, RerunSetting.Window)) { Name = name };
        _open[Key(of)] = sheet;
        Wire(sheet);
        // A note begins with a text to write in.
        if (services.Note?.Is(of) == true)
        {
            services.Note = null;
            if (sheet.Page is { Problem: null, Cells.Count: 0 } page && page.Insert(0, PageCellKind.Text) == null) page.Choose(page.Chosen, true);
        }
        Made?.Invoke(sheet);
        return (sheet, null);
    }

    private void Wire(Sheet sheet)
    {
        NotebookPage page = sheet.Page;
        page.Changed += () => { if (ReferenceEquals(sheet.Page, page) && ReferenceEquals(Now, sheet)) Changed?.Invoke(); };
    }

    // The solver is at the same cell and the same places after it, as far as the other text has them.
    private void Anew(Sheet sheet)
    {
        if (Reader is not { } reader) return;
        NotebookPage was = sheet.Page, now = new(reader(sheet.Of.Text ?? ""), Host, RerunSetting.Window);
        foreach (PageCell cell in now.Cells) if (was.Find(cell.Id) != null) now.Put(cell.Id, was.Place(cell.Id));
        int at = was.Cells.ToList().FindIndex(cell => cell.Id == was.Chosen);
        now.Choose(now.Find(was.Chosen)?.Id ?? (at < 0 || now.Cells.Count == 0 ? null : now.Cells[Math.Min(at, now.Cells.Count - 1)].Id), was.Inside);
        now.Runs.Paused = was.Runs.Paused;
        (sheet.Page, sheet.Told) = (now, now.Revision);
        was.Dispose();
        Wire(sheet);
        Made?.Invoke(sheet);
        Changed?.Invoke();
    }

    private void Drop(Sheet sheet)
    {
        sheet.Dropped = true;
        services.Unsent.Let(sheet);
        sheet.Page.Dispose();
        Made?.Invoke(sheet);
    }

    // ----- what is only here -----

    /// <summary>What no session has: a refused text, one that waits, and the cells for which a notebook has no room.</summary>
    public IReadOnlyList<(string Name, string Text)> Kept => _open.Values.SelectMany(sheet =>
        (sheet.Refused is { } no ? no.Copied ? [] : new[] { (sheet.Name, no.Text) } : services.Unsent.Of(sheet) is { } waits ? new[] { (waits.Name, waits.Words) } : [])
        .Concat(sheet.Page.Held.Select(cell => ($"{sheet.Name}, cell {sheet.Page.Cells.ToList().FindIndex(one => one.Id == cell) + 1}", sheet.Page.Shown(cell))))).ToArray();

    /// <summary>Why a row on this document would act on another text than the solver sees, or null.</summary>
    public string? Held(Document of) => of.Held is { } held && _open.GetValueOrDefault(Key(held)) is { } sheet ? sheet.Why ?? (services.Unsent.Of(sheet) != null ? services.Unsent.Why : Roomless(sheet)) : null;
    private static string? Roomless(Sheet sheet) => sheet.Page.Held.Count == 0 ? null
        : $"cell {sheet.Page.Cells.ToList().FindIndex(one => one.Id == sheet.Page.Held[0]) + 1} of {sheet.Name} has text for which the notebook has no room";

    /// <summary>The same for whatever is open: why a step that leaves them all waits.</summary>
    public string? Held() { Read(); return _open.Values.Select(sheet => sheet.Refused is { Copied: false } ? sheet.Why : null).FirstOrDefault(why => why != null) ?? Coming?.Invoke(); }

    /// <summary>The solver copies a text that is only here. False where it is none of a notebook.</summary>
    public bool Copy(string text, Action<string> clipboard)
    {
        if (!Kept.Any(one => one.Text == text)) return false;
        clipboard(text);
        foreach (var sheet in _open.Values.Where(sheet => sheet.Refused is { } no && no.Text == text)) sheet.Refused = sheet.Refused!.Value with { Copied = true };
        Changed?.Invoke();
        return true;
    }

    /// <summary>The solver gives the page's refused text up for the session's.</summary>
    public void Take(Sheet sheet)
    {
        if (sheet.Refused == null) return;
        sheet.Refused = null;
        if (services.Set.Documents.FirstOrDefault(document => document.Held is { } held && Key(held) == Key(sheet.Of))?.Held is { } now) { sheet.Of = now; Anew(sheet); }
    }

    // ----- a new picture -----

    /// <summary>Why a picture is not in its notebook yet, or null (<see cref="NotebookPictures.Waits"/>).</summary>
    public Func<string?>? Coming { get; set; }

    /// <summary>Whether text of this page is still on its way to the session.</summary>
    public bool Waits(Sheet sheet) => services.Unsent.Of(sheet) != null;

    /// <summary>The host put a picture's cell into the notebook's text. The page does the same as a step of its own, and its text goes over the host's. The
    /// new cell, or null where the page is made anew of the session's text.</summary>
    public string? Landed(Sheet sheet, string edited, int at, string name, string sha256, long bytes)
    {
        if (!sheet.Stops && !sheet.Dropped && services.Unsent.Of(sheet) == null && ServiceAnswers.Edited(edited)?.Made is { Unreadable: null } made && made.Is(sheet.Of))
        {
            sheet.Of = sheet.Of.At(made, null);
            if (sheet.Page.InsertPicture(Math.Clamp(at, 0, sheet.Page.Cells.Count), name, sha256, bytes) == null)
            {
                string cell = sheet.Page.Chosen!;
                Give(sheet);
                return cell;
            }
        }
        services.Look();
        Bind();
        return null;
    }

    /// <summary>Once a frame: the cells whose time has come, and what was edited.</summary>
    public void Step()
    {
        foreach (var sheet in _open.Values.ToArray()) sheet.Page.Runs.Tick(Clock());
        Read();
    }

    /// <summary>The solve stands elsewhere.</summary>
    public void Turned(SolveNow? to) { foreach (var sheet in _open.Values.ToArray()) sheet.Page.Runs.Turned(to); }

    /// <summary>The window ends, and the reader's library with it.</summary>
    public void Close()
    {
        foreach (var sheet in _open.Values.ToArray()) Drop(sheet);
        _open.Clear();
        (Now, Missing, Reader) = (null, null, null);
        Changed?.Invoke();
    }
}
