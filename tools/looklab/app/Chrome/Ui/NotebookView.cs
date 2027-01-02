using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

/// <summary>The one live editor of the scripts, as the page takes it in: its control, the field in it, whether it stands in a cell of a notebook or alone, and
/// whether Escape is its own now. Inks: the colours of a script that is only drawn.</summary>
public sealed record LiveEditor(Control Body, CodeEdit Code, Action<bool> InCell, Func<bool> KeepsEscape, ScriptInks Inks);

/// <summary>A picture of a cell as far as it is here. Why: what stands in its place.</summary>
public sealed record CellPicture(Texture2D? Picture, string? Why);

/// <summary>What the page of cells asks of the window beside the desk's own.</summary>
public interface INotebookSeat : INotebookWindow
{
    /// <summary>Why there is no page to show, or null.</summary>
    string? Missing { get; }
    /// <summary>Anything is in hand: a notebook or a script.</summary>
    bool Any { get; }
    /// <summary>The name of what is in hand.</summary>
    string Name { get; }
    bool Refused { get; }
    double Clock { get; }
    void Copy();
    void Take();
    void New(string kind);
    CellPicture Look(PageCell cell);
    /// <summary>A press on a cell's run that stands at its limit: one more share of it.</summary>
    void More(string cell);
    /// <summary>The cell's text becomes a script file of its own.</summary>
    void Alone(string cell);
}

// K2 P7 (ADR-D01.57 to .59): the part `notebook`. The cells stand from top to bottom. The chosen script has the live editor of the window with its lookup, its
// controls and its marks, and the chosen text has one field while the keys are in it; every other cell is drawn, and only those in sight. So a thousand
// cells have two fields. A script file is a page of one cell: the live editor alone, as it stands today. NotebookDesk has every act and every word.
public sealed partial class NotebookView : VBoxContainer, IPartControl
{
    private readonly NotebookDesk desk; private readonly INotebookSeat seat; private readonly Func<TokenSet> tokens; private readonly LiveEditor? live;
    private readonly HFlowContainer head = new() { Name = "NotebookHead" }, stop = new() { Name = "NotebookStops", Visible = false }; private readonly Label title = ChromeWidgets.Text("", "AccentLabel", true), says = ChromeWidgets.Text("");
    private readonly PageField name = new("NotebookName", "Name", "", "The name: Enter takes it, Esc leaves it", 256, true) { Visible = false }, find = new("NotebookFind", "", "words in a cell", "Goes to the next cell that has the words (Enter), Esc leaves", 256) { Visible = false };
    private readonly ScrollContainer scroll = new() { Name = "NotebookScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly VBoxContainer alone = new() { Name = "ScriptAlone", SizeFlagsVertical = SizeFlags.ExpandFill }; private readonly Cells cells;
    private Button run = null!, from = null!, pause = null!, text = null!, script = null!, picture = null!, convert = null!, fresh = null!;
    private bool on, due = true; private string? naming; private string told = "";

    public NotebookView(NotebookDesk desk, INotebookSeat seat, Func<TokenSet> tokens, LiveEditor? live)
    {
        (this.desk, this.seat, this.tokens, this.live, Name) = (desk, seat, tokens, live, "Notebook"); (SizeFlagsVertical, SizeFlagsHorizontal) = (SizeFlags.ExpandFill, SizeFlags.ExpandFill);
        AddChild(head); AddChild(stop); AddChild(name); AddChild(find); AddChild(scroll); AddChild(alone); scroll.AddChild(cells = new Cells(this));
        says.AutowrapMode = TextServer.AutowrapMode.WordSmart; says.SizeFlagsHorizontal = SizeFlags.ExpandFill; stop.AddChild(says);
        Button Stops(string id, string word, string tip, Action press) { var button = new OwnedButton(id, word, tip); button.Pressed += press; stop.AddChild(button); return button; }
        Stops("NotebookCopy", "Copy", "Copies the notebook as it stands here", seat.Copy); Stops("NotebookTake", "Take the session's text", "Gives up what stands here for what the session has", seat.Take);
        name.Entered += words => { if (desk.Naming is { } of) desk.Named(of, words); }; name.Left += desk.LeaveName;
        PlainField.Search(find.Field); find.Field.TextChanged += desk.Seek; find.Entered += _ => desk.Find(1); find.Left += () => { desk.LeaveSearch(); Keys(); };
        if (live != null) { ChromeWidgets.Detach(live.Body); alone.AddChild(live.Body); live.Code.GuiInput += InCode; live.Code.FocusEntered += Entered; live.Code.CaretChanged += Followed; }
        desk.Changed += Tell; PartStyles.Changed += Dress; Dress();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) { desk.Changed -= Tell; PartStyles.Changed -= Dress; } }

    public Control Body => this;
    public string Id => Parts.Notebook;
    public string Title => seat.Any ? seat.Name : "Notebook";
    public bool Filled => true;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => true;
    public event Action? Changed;
    public void Leave() { }
    public bool Home() => true;
    public void Shown(bool now) { on = now; if (on && due) Refresh(); }
    public bool On => on;
    // What was typed goes to the page, an unfinished letter of an input method with it.
    public string? Settle()
    {
        if (live is { } one && one.Code.HasImeText()) one.Code.ApplyIme();
        cells.Settle(); return null;
    }

    private void Tell() { due = true; if (on && IsInstanceValid(this)) Refresh(); }
    public void Again() => Tell();

    public void Dress()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens(); AddThemeConstantOverride("separation", PartStyles.Stands ? PartStyles.Now.Of(Parts.Notebook).Gap : t.Px("space.1"));
        ChromeWidgets.Detach(title); SessionWidgets.Clear(head);
        title.Name = "NotebookTitle"; title.SizeFlagsHorizontal = SizeFlags.ExpandFill; title.CustomMinimumSize = new Vector2(72, 0); head.AddChild(title);
        Button Made(string id, string icon, string word, string tip, Action press, bool toggle = false)
        {
            var button = new OwnedButton(id, icon.Length == 0 ? word : "", tip, toggle); if (icon.Length > 0) ChromeIcons.Named(button, icon, t, t.Px("icon.small"), icon, word);
            button.Pressed += () => { if (icon.Length > 0) t.ButtonNames.Use(icon); press(); }; head.AddChild(button); return button;
        }
        run = Made("NotebookRun", "console.result", "Run", "Runs this cell. It commits nothing (Ctrl+Enter)", () => desk.Run(seat.Page?.Chosen));
        from = Made("NotebookRunFrom", "glyph.preview", "Run from here", "Runs this script and every one below it, one after the other (Shift+F5)", () => desk.RunFrom(seat.Page?.Chosen));
        pause = Made("NotebookPause", "", "Pause", "No cell of this notebook runs again by itself after an edit, for as long as it is open", desk.Pause, true);
        text = Made("NotebookText", "workspace.reference", "Text", "A new text below this cell", () => desk.Add(Next, PageCellKind.Text));
        script = Made("NotebookScript", "library.tool", "Script", "A new script below this cell (B)", () => desk.Add(Next, PageCellKind.Script));
        picture = Made("NotebookPicture", "workspace.gallery", "Picture", "A picture from a file, below this cell (P)", () => desk.Add(Next, PageCellKind.Picture));
        convert = Made("NotebookConvert", "", NotebookDesk.AsNotebook, "A new notebook with this script as its cell. The script's file stays as it is", seat.AsNotebook);
        fresh = Made("NotebookNew", "command.bar", "New notebook", "A new, empty notebook", () => seat.New("notebook"));
        due = true; if (on) Refresh();
    }
    private int Next => seat.Page is { } page ? page.Cells.ToList().FindIndex(cell => cell.Id == page.Chosen) is >= 0 and var at ? at + 1 : page.Cells.Count : 0;

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        due = false; NotebookPage? page = seat.Page; bool book = page is { Problem: null };
        title.Text = title.TooltipText = book && page!.Title.Length > 0 ? page.Title : seat.Any ? seat.Name : "Notebook";
        PageCell? chosen = page?.Find(page.Chosen);
        foreach (Button one in new[] { run, from }) { one.Visible = book; one.Disabled = chosen is not { Kind: PageCellKind.Script }; }
        foreach (Button one in new[] { pause, text, script, picture }) one.Visible = book;
        pause.SetPressedNoSignal(book && page!.Runs.Paused); convert.Visible = seat.Script; fresh.Visible = !seat.Any;
        stop.Visible = seat.Refused; says.Text = seat.Refused ? seat.Stops ?? "" : "";
        bool pages = page != null || seat.Missing != null; (scroll.Visible, alone.Visible) = (pages, !pages);
        if (!pages && live != null && live.Body.GetParent() != alone) { Keeps(live.Body, alone); live.InCell(false); }
        (find.Visible, name.Visible) = (book && desk.Searching, book && desk.Naming != null);
        if (find.Visible && !find.Field.HasFocus() && find.Text != desk.Search) find.Text = desk.Search;
        if (naming != desk.Naming) { naming = desk.Naming; if (naming != null) { name.Text = desk.NamingText; name.Label = naming == "" ? "Title" : page?.Find(naming)?.Kind == PageCellKind.Picture ? "Caption" : "Module"; Takes(name.Field, true); } else if (on) Keys(); }
        if (find.Visible && !sought) Takes(find.Field, true); sought = find.Visible;
        cells.Refresh();
        string now = Title; if (told != now) { told = now; Safe.Raise(Changed); }
    }
    private bool sought;

    private static void Takes(LineEdit field, bool all) => Callable.From(() => { if (!IsInstanceValid(field) || !field.IsVisibleInTree()) return; field.GrabFocus(); field.Edit(); if (all) field.SelectAll(); }).CallDeferred();
    /// <summary>The keys go to the cells, or into the one that they are in.</summary>
    public void Keys() => cells.Keys();
    /// <summary>The place in the notebook for what is dropped here, or null where the part is not.</summary>
    public int? PlaceUnder(Vector2 at) => IsVisibleInTree() && GetGlobalRect().HasPoint(at) && seat.Page is { Problem: null } ? cells.PlaceOf(at.Y - cells.GlobalPosition.Y) : null;

    // A control changes its parent, and its field keeps the keys.
    private static void Keeps(Control held, Control to)
    {
        Control? focus = held.IsInsideTree() ? held.GetViewport().GuiGetFocusOwner() : null; if (focus != null && focus != held && !held.IsAncestorOf(focus)) focus = null;
        held.GetParent()?.RemoveChild(held); to.AddChild(held); if (focus != null && focus.IsInsideTree()) focus.GrabFocus();
    }

    // ----- the live editor -----

    private bool InHand => live != null && live.Body.GetParent() == cells;
    private void InCode(InputEvent e)
    {
        if (e is not InputEventKey { Pressed: true } key || !InHand) return;
        string pressed = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
        if (pressed == "Escape" ? live!.KeepsEscape() : pressed != "Shift+F5") return;
        live!.Code.AcceptEvent(); if (!key.Echo) desk.Key(pressed);
        if (pressed == "Escape") Keys();
    }
    private void Entered() { if (InHand && seat.Page is { Inside: false, Chosen: { } id }) desk.Into(id); }
    private void Followed() { if (InHand && live!.Code.HasFocus()) cells.Follow(live.Code, live.Code.GetCaretDrawPos(), live.Code.GetLineHeight()); }

    // ----- the cells -----

    private sealed partial class Cells : Control, IPartList
    {
        private const int Edge = 8, Most = 360, ResultLines = 12, DragFrom = 6;
        private sealed class Laid { public PageCell Cell = null!; public float Top, High, Head, Text, TextHigh, Under; public IReadOnlyList<NoteLine> Lines = []; public List<(NoteLine Line, float High)> Rows = new(); public int Hidden; }
        private readonly NotebookView of; private readonly TextEdit words; private readonly List<Laid> laid = new(); private readonly PopupMenu menu = new() { Name = "CellMenu" }; private readonly List<Action> acts = new();
        // The shaped texts, by cell, with what they were shaped for.
        private readonly Dictionary<string, (long Edit, string Text, float Wide, int Size, TextParagraph Shaped)> shaped = new(StringComparer.Ordinal);
        private readonly HashSet<string> whole = new(StringComparer.Ordinal);
        private string? writes; private bool puts, inside; private float width = -1; private string? hovered; private int gap = -1; private (string Cell, Vector2 From, bool Goes, int To)? drag; private NotebookPage? shownPage; private string? wasChosen;

        public Cells(NotebookView of)
        {
            this.of = of; Name = "NotebookCells"; FocusMode = FocusModeEnum.All; SizeFlagsHorizontal = SizeFlags.ExpandFill; ClipContents = false;
            words = new TextEdit { Name = "CellText", WrapMode = TextEdit.LineWrappingMode.Boundary, ScrollFitContentHeight = true, Visible = false, ContextMenuEnabled = true };
            AddChild(words); AddChild(menu); menu.IndexPressed += index => { if (index >= 0 && index < acts.Count) acts[(int)index](); };
            words.TextChanged += Typed; words.GuiInput += InWords; words.CaretChanged += () => { Place(); if (words.HasFocus()) Follow(words, words.GetCaretDrawPos(), words.GetLineHeight()); };
            words.MinimumSizeChanged += Later; if (of.live is { } live) live.Body.MinimumSizeChanged += Later;
            MouseExited += () => { (hovered, gap) = (null, -1); QueueRedraw(); }; FocusEntered += () => { if (Page is { } page) { if (page.Inside) page.Choose(page.Chosen); else if (page.Chosen == null && page.Cells.Count > 0) page.Choose(page.Cells[0].Id); } QueueRedraw(); }; FocusExited += QueueRedraw;
            of.scroll.GetVScrollBar().ValueChanged += _ => QueueRedraw(); of.scroll.Resized += QueueRedraw; Resized += () => { if (Mathf.Abs(Size.X - width) > .5f) Refresh(); };
        }

        private NotebookPage? Page => of.seat.Page is { Problem: null } page ? page : null;
        private static Metrics Look => PartStyles.Now.Of(Parts.Notebook);
        private Color Ink(string role) => PartDress.Ink(Parts.Notebook, role);
        private (Font Font, int Size) Face(TextRole role) => PartDress.Face(Parts.Notebook, role, of.tokens());
        private (Font Font, int Size) Code => of.live is { } live ? (live.Code.GetThemeFont("font"), live.Code.GetThemeFontSize("font_size")) : Face(TextRole.Value);
        private int Gap => Look.Gap; private int Inset => Math.Max(Look.Inset, Edge + 2 * Look.Gap); private int Between => Math.Max(14, 3 * Gap);
        private float Wide => Math.Max(40, Size.X - Inset - Math.Max(Look.Inset, Gap));
        private static string[] Lines(string text) => text.Split('\n');

        public bool Keeps(string key) => Page == null ? of.seat.Script && key is "A" or "B" or "Insert" : NotebookDesk.Keys.Contains(key) && (key != "Escape" || Page.Inside || Page.Runs.Now != null || Page.Runs.Waiting.Count > 0);

        // ----- what stands where -----

        private bool later;
        private void Later() { if (later || puts) return; later = true; Callable.From(() => { later = false; if (IsInstanceValid(this)) Lay(); }).CallDeferred(); }

        public void Refresh()
        {
            if (!PartStyles.Stands) return;
            NotebookPage? page = Page; bool fresh = !ReferenceEquals(page, shownPage); if (fresh) { shaped.Clear(); whole.Clear(); hovered = null; gap = -1; drag = null; }
            shownPage = page; PageCell? hand = page?.Find(page.Chosen);
            Live(hand is { Kind: PageCellKind.Script }); Words(page, hand is { Kind: PageCellKind.Text } && page!.Inside ? hand : null);
            Lay();
            bool enters = page?.Inside == true; if (enters != inside || enters && wasChosen != page!.Chosen) { inside = enters; if (enters) Enters(); else if (words.HasFocus() || of.live?.Code.HasFocus() == true) Keys(); }
            if (fresh && page is { Cells.Count: 0 } && (GetViewport().GuiGetFocusOwner() is not { } had || had is BaseButton)) Keys();
            if (wasChosen != page?.Chosen || fresh) { wasChosen = page?.Chosen; if (wasChosen is { } id) Callable.From(() => { if (IsInstanceValid(this)) Show(id); }).CallDeferred(); }
        }

        private void Live(bool script)
        {
            if (of.live is not { } live) return;
            if (script) { if (live.Body.GetParent() != this) { live.InCell(true); Keeps2(live.Body); } live.Body.Visible = true; }
            else if (live.Body.GetParent() == this) live.Body.Visible = false;
            else if (Page != null || of.seat.Missing != null) { live.InCell(true); Keeps2(live.Body); live.Body.Visible = false; }
        }
        private void Keeps2(Control body) => NotebookView.Keeps(body, this);

        private void Words(NotebookPage? page, PageCell? cell)
        {
            if (cell == null) { writes = null; words.Visible = false; return; }
            string text = page!.Shown(cell.Id); words.Editable = of.seat.Stops == null;
            if (writes == cell.Id && words.Visible && words.Text == text) return;
            bool other = writes != cell.Id; writes = cell.Id; words.Visible = true; puts = true;
            if (words.Text != text) { words.Text = text; words.ClearUndoHistory(); }
            CellPlace place = page.Place(cell.Id); Caret(words, text, place); puts = false;
            if (other) { PartDress.Wear2(words, Parts.Notebook, TextRole.Value, Ink(PartCell.Plain), of.tokens()); }
        }
        private static void Caret(TextEdit field, string text, CellPlace place)
        {
            var (line, column) = At(text, place.Caret); var (from, start) = At(text, place.Anchor);
            field.SetCaretLine(line, false); field.SetCaretColumn(column, false); if ((from, start) != (line, column)) field.Select(from, start, line, column); else field.Deselect();
        }
        // A place in UTF-16 as the line and the column of Godot's fields, whose columns count whole characters, and back.
        private static (int Line, int Column) At(string text, int at) { at = Math.Clamp(at, 0, text.Length); int start = at == 0 ? 0 : text.LastIndexOf('\n', at - 1) + 1; return (text.AsSpan(0, start).Count('\n'), text[start..at].EnumerateRunes().Count()); }
        private static int From(TextEdit field, int line, int column)
        {
            int at = 0; for (int i = 0; i < line; i++) at += field.GetLine(i).Length + 1;
            foreach (System.Text.Rune rune in field.GetLine(line).EnumerateRunes()) { if (column-- <= 0) break; at += rune.Utf16SequenceLength; }
            return at;
        }
        public static CellPlace PlaceOf(TextEdit field)
        {
            int caret = From(field, field.GetCaretLine(), field.GetCaretColumn()); if (!field.HasSelection()) return new CellPlace(caret, caret, field.ScrollVertical);
            int from = From(field, field.GetSelectionFromLine(), field.GetSelectionFromColumn()), to = From(field, field.GetSelectionToLine(), field.GetSelectionToColumn()); return new CellPlace(caret, caret == from ? to : from, field.ScrollVertical);
        }
        public static void PutIn(TextEdit field, CellPlace place) { Caret(field, field.Text, place); field.ScrollVertical = place.Scroll; }

        private void Place() { if (!puts && writes is { } id) Page?.Put(id, PlaceOf(words)); }
        private bool stepsBack;
        private void Typed() { if (puts || writes is not { } id || Page is not { } page) return; bool back = stepsBack; stepsBack = false; page.Type(id, words.Text, of.seat.Clock, back); Place(); }
        public void Settle() { if (words.Visible && words.HasImeText()) words.ApplyIme(); if (words.Visible && Page is { } page && writes is { } id && words.Text != page.Shown(id)) Typed(); }

        private void InWords(InputEvent e)
        {
            if (e.IsActionPressed("ui_undo") || e.IsActionPressed("ui_redo")) stepsBack = true;
            if (e is not InputEventKey { Pressed: true } key) return;
            string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
            if (name != "Escape") return;
            words.AcceptEvent(); of.desk.Out(); Keys();
        }

        public void Keys() => Callable.From(() => { if (!IsInstanceValid(this) || !IsVisibleInTree()) return; if (Page is { Inside: true }) Enters(); else GrabFocus(); }).CallDeferred();
        // The code field takes no keys until it shows the new cell, a picture or two later, so they are offered to it again until then.
        private void Enters(int again = 20) => Callable.From(() =>
        {
            if (!IsInstanceValid(this) || Page is not { Inside: true } page || page.Find(page.Chosen) is not { } cell) return;
            TextEdit? field = cell.Kind == PageCellKind.Text ? words : of.live?.Code; if (field != null && field.IsVisibleInTree() && field.FocusMode != FocusModeEnum.None) { if (!field.HasFocus()) field.GrabFocus(); }
            else if (again > 0 && IsInsideTree()) GetTree().Connect(SceneTree.SignalName.ProcessFrame, Callable.From(() => Enters(again - 1)), (uint)ConnectFlags.OneShot);
        }).CallDeferred();

        // ----- the sizes -----

        private TextParagraph Shape(string key, long edit, string text, float wide, (Font Font, int Size) face)
        {
            if (shaped.TryGetValue(key, out var had) && (had.Edit, had.Wide, had.Size) == (edit, wide, face.Size) && had.Text == text) return had.Shaped;
            var made = new TextParagraph { Width = wide, BreakFlags = TextServer.LineBreakFlag.Mandatory | TextServer.LineBreakFlag.WordBound | TextServer.LineBreakFlag.Adaptive }; made.AddString(text.Length == 0 ? " " : text, face.Font, face.Size);
            shaped[key] = (edit, text, wide, face.Size, made); return made;
        }

        private void Lay()
        {
            if (!PartStyles.Stands || !IsInstanceValid(this)) return;
            width = Size.X; laid.Clear(); float top = Between, wide = Wide; NotebookPage? page = Page;
            var label = Face(TextRole.Label); var value = Face(TextRole.Value); var hint = Face(TextRole.Hint); var code = Code; float headHigh = Mathf.Ceil(label.Font.GetHeight(label.Size)) + Gap, codeHigh = Mathf.Ceil(code.Font.GetHeight(code.Size));
            foreach (PageCell cell in page?.Cells ?? [])
            {
                var at = new Laid { Cell = cell, Top = top }; bool chosen = cell.Id == page!.Chosen; string text = page.Shown(cell.Id);
                at.Head = cell.Kind == PageCellKind.Text ? 0 : headHigh; at.Text = top + at.Head + Gap;
                at.TextHigh = cell.Kind switch
                {
                    PageCellKind.Script => chosen && of.live is { } live ? live.Body.GetCombinedMinimumSize().Y : Lines(text).Length * codeHigh,
                    PageCellKind.Text => writes == cell.Id ? words.GetCombinedMinimumSize().Y : Shape(cell.Id, cell.Edit, text, wide, value).GetSize().Y,
                    PageCellKind.Picture => PictureSize(cell, wide).Y,
                    _ => value.Font.GetHeight(value.Size),
                };
                float under = 0; at.Under = at.Text + at.TextHigh + Gap; at.Lines = cell.Kind == PageCellKind.Picture && cell.Caption.Length > 0 ? [new NoteLine(cell.Caption, NoteInk.Dim)] : of.desk.Under(cell);
                for (int i = 0; i < at.Lines.Count; i++)
                {
                    NoteLine line = at.Lines[i]; string shows = line.Text; if (!whole.Contains(cell.Id) && Lines(shows) is { Length: > ResultLines } all) { at.Hidden = all.Length - ResultLines; shows = string.Join('\n', all.Take(ResultLines)); }
                    float high = Shape($"{cell.Id}/{i}", 0, shows, wide, line.Ink == NoteInk.Dim ? hint : value).GetSize().Y; at.Rows.Add((line with { Text = shows }, high)); under += high;
                }
                if (at.Hidden > 0) under += hint.Font.GetHeight(hint.Size);
                if (Presses(cell).Count > 0) under += label.Font.GetHeight(label.Size) + Gap;
                at.High = at.Head + Gap + at.TextHigh + Gap + under + Gap; top += Mathf.Ceil(at.High) + Between; laid.Add(at);
                if (chosen && cell.Kind == PageCellKind.Script && of.live is { } one) Put(one.Body, at, wide); if (writes == cell.Id) Put(words, at, wide);
            }
            foreach (string gone in shaped.Keys.Where(key => page?.Find(key.Split('/')[0]) == null).ToArray()) shaped.Remove(gone);
            if (!Mathf.IsEqualApprox(CustomMinimumSize.Y, top)) CustomMinimumSize = new Vector2(0, top); QueueRedraw();
        }
        private void Put(Control field, Laid at, float wide) { puts = true; Vector2 place = new(Inset, at.Text), size = new(wide, at.TextHigh); if (field.Position != place) field.Position = place; if (field.Size != size) field.Size = size; puts = false; }

        private Vector2 PictureSize(PageCell cell, float wide)
        {
            if (of.seat.Look(cell).Picture is not { } picture) return new Vector2(wide, Face(TextRole.Value) is var face ? face.Font.GetHeight(face.Size) : 0);
            Vector2 size = picture.GetSize(); float scale = Math.Min(1, Math.Min(wide / Math.Max(1, size.X), Most / Math.Max(1, size.Y))); return size * scale;
        }

        // What can be pressed under a cell: a run at its limit, its end, and the way out for a cell that may not run here.
        private List<(string Word, Action Act)> Presses(PageCell cell)
        {
            var made = new List<(string, Action)>(); if (Page is not { } page || cell.Kind != PageCellKind.Script) return made;
            if (of.seat.Asks(cell.Id) is { More: { } more }) made.Add((more, () => of.seat.More(cell.Id)));
            if (page.Runs.Now?.Cell == cell.Id) made.Add(("Stop", page.Runs.Stop));
            if (page.Runs.Of(cell.Id).Why == NotebookDesk.Foreign) made.Add(("Open as a script", () => of.seat.Alone(cell.Id)));
            return made;
        }

        // The cell comes into sight: whole where it fits, else its beginning.
        private void Show(string id)
        {
            if (laid.FirstOrDefault(one => one.Cell.Id == id) is not { } at) return; float high = of.scroll.Size.Y, now = of.scroll.ScrollVertical;
            if (at.Top < now || at.High > high) { if (at.Top < now || at.Top > now + high * .7f) of.scroll.ScrollVertical = (int)Math.Max(0, at.Top - Between); } else if (at.Top + at.High > now + high) of.scroll.ScrollVertical = (int)(at.Top + at.High - high + Gap);
        }
        // The line of the caret comes into sight.
        public void Follow(Control field, Vector2 caret, int line)
        {
            float y = (field.GetGlobalPosition() - GlobalPosition).Y + caret.Y, high = of.scroll.Size.Y, now = of.scroll.ScrollVertical;
            if (y - line < now) of.scroll.ScrollVertical = (int)Math.Max(0, y - 2 * line); else if (y + line > now + high) of.scroll.ScrollVertical = (int)(y + line - high);
        }

        // ----- the picture -----

        public override void _Draw()
        {
            if (!PartStyles.Stands) return;
            var hint = Face(TextRole.Hint); var value = Face(TextRole.Value); NotebookPage? page = Page;
            if (page == null || page.Cells.Count == 0)
            {
                string line = of.seat.Page?.Problem?.Unread ?? (page != null ? NotebookDesk.Empty : of.seat.Missing is { } missing ? RowWords.Plain(missing) ?? missing : "");
                if (line.Length > 0) DrawMultilineString(value.Font, new Vector2(Inset, Between + value.Font.GetAscent(value.Size)), NumberKeeper.Flow(value.Font, value.Size, line, Wide, 4), HorizontalAlignment.Left, Wide, value.Size, 4, Ink(of.seat.Page?.Problem != null ? PartCell.Warning : PartCell.Dim));
                if (HasFocus()) DrawRect(new Rect2(1, 1, Size.X - 2, Math.Max(Between * 2, 24)), Ink("accent.line"), false, 1);
                return;
            }
            float from = of.scroll.ScrollVertical, to = from + of.scroll.Size.Y;
            for (int i = 0; i < laid.Count; i++) { Laid at = laid[i]; if (at.Top + at.High >= from && at.Top <= to) Cell(at, i, from, to); }
            // The place for a new cell, where the pointer is between two.
            if (gap >= 0) Plus(gap);
            if (drag is { Goes: true } goes) DrawRect(new Rect2(Edge, Line(goes.To) - 1, Size.X - Edge, 2), Ink("accent.line"));
        }

        private float Line(int at) => (at < laid.Count ? laid[at].Top : laid[^1].Top + laid[^1].High + Between) - Between / 2f;
        private void Plus(int at)
        {
            float y = Line(at); DrawLine(new Vector2(Inset, y), new Vector2(Size.X - Inset, y), Ink(PartCell.Dim), 1); var face = Face(TextRole.Label); float wide = face.Font.GetStringSize("+", fontSize: face.Size).X, x = Mathf.Round(Size.X / 2);
            DrawRect(new Rect2(x - wide, y - Between / 2f, 3 * wide, Between), Ink("ground.read")); DrawRect(new Rect2(x - wide, y - Between / 2f, 3 * wide, Between), Ink(PartCell.Press), false, 1); DrawString(face.Font, new Vector2(x, y + face.Font.GetAscent(face.Size) / 2 - 1), "+", HorizontalAlignment.Left, -1, face.Size, Ink(PartCell.Press));
        }

        private void Cell(Laid at, int index, float from, float to)
        {
            NotebookPage page = Page!; PageCell cell = at.Cell; bool chosen = cell.Id == page.Chosen; var label = Face(TextRole.Label); float wide = Wide, x = Inset;
            // The edge says which cell is chosen, and where the keys are; by it a cell is moved.
            Color edge = Ink(chosen ? HasFocus() ? "accent.line" : "mark.selected" : hovered == cell.Id ? "mark.hovered" : PartCell.Off); DrawRect(new Rect2(2, at.Top, chosen ? 4 : 2, at.High), edge);
            if (chosen && HasFocus()) DrawRect(new Rect2(Edge, at.Top - 2, Size.X - Edge - 1, at.High + 4), Ink("accent.line"), false, 1);
            if (at.Head > 0)
            {
                float line = at.Top + label.Font.GetAscent(label.Size); string word = NotebookDesk.Head(cell), number = NotebookDesk.Step(index + 1); DrawString(label.Font, new Vector2(x, line), NumberKeeper.Words(this, label.Font, label.Size, word.Length > 0 ? word : cell.Kind == PageCellKind.Script ? "script" : "", x, wide), HorizontalAlignment.Left, -1, label.Size, Ink(PartCell.Dim));
                float right = label.Font.GetStringSize(number, fontSize: label.Size).X; DrawString(label.Font, new Vector2(x + wide - right, line), number, HorizontalAlignment.Left, -1, label.Size, Ink(PartCell.Off));
            }
            switch (cell.Kind)
            {
                case PageCellKind.Script when !(chosen && of.live != null): Script(page.Shown(cell.Id), x, at.Text, wide, from, to); break;
                case PageCellKind.Text when writes != cell.Id: Paragraph(Shape(cell.Id, cell.Edit, page.Shown(cell.Id), wide, Face(TextRole.Value)), new Vector2(x, at.Text), Ink(PartCell.Plain), from, to); break;
                case PageCellKind.Picture:
                    CellPicture look = of.seat.Look(cell); if (look.Picture is { } picture) DrawTextureRect(picture, new Rect2(new Vector2(x, at.Text), PictureSize(cell, wide)), false); else Words(look.Why ?? NotebookDesk.MissingPicture, x, at.Text, PartCell.Dim); break;
                case PageCellKind.Other: Words(NotebookDesk.OtherKind, x, at.Text, PartCell.Dim); break;
            }
            float y = at.Under;
            for (int i = 0; i < at.Rows.Count; i++)
            {
                var (row, high) = at.Rows[i]; Color ink = Ink(row.Ink switch { NoteInk.Stale => "state.stale", NoteInk.Pending => "state.pending", NoteInk.Invalid => "state.invalid", NoteInk.Dim => PartCell.Dim, _ => PartCell.Plain });
                Paragraph(Shape($"{cell.Id}/{i}", 0, row.Text, wide, Face(row.Ink == NoteInk.Dim ? TextRole.Hint : TextRole.Value)), new Vector2(x, y), ink, from, to); y += high;
            }
            if (at.Hidden > 0) { Words($"{NotebookDesk.Step(at.Hidden)} more lines: press to show them", x, y, PartCell.Press, TextRole.Hint); y += Face(TextRole.Hint) is var hint ? hint.Font.GetHeight(hint.Size) : 0; }
            foreach (var (word, _, box) in Pressed(at, y)) { DrawString(label.Font, new Vector2(box.Position.X, box.Position.Y + label.Font.GetAscent(label.Size)), word, HorizontalAlignment.Left, -1, label.Size, Ink(PartCell.Press)); DrawLine(new Vector2(box.Position.X, box.End.Y), box.End, Ink(PartCell.Press), 1); }
        }

        private List<(string Word, Action Act, Rect2 Box)> Pressed(Laid at, float? y = null)
        {
            var label = Face(TextRole.Label); float top = y ?? at.Under + at.Rows.Sum(row => row.High) + (at.Hidden > 0 && Face(TextRole.Hint) is var hint ? hint.Font.GetHeight(hint.Size) : 0), x = Inset; var made = new List<(string, Action, Rect2)>();
            foreach (var (word, act) in Presses(at.Cell)) { float wide = label.Font.GetStringSize(word, fontSize: label.Size).X; made.Add((word, act, new Rect2(x, top + Gap / 2f, wide, label.Font.GetHeight(label.Size)))); x += wide + 4 * Gap; }
            return made;
        }

        private void Words(string text, float x, float y, string ink, TextRole role = TextRole.Value) { var face = Face(role); DrawString(face.Font, new Vector2(x, y + face.Font.GetAscent(face.Size)), NumberKeeper.Words(this, face.Font, face.Size, text, x, Wide), HorizontalAlignment.Left, -1, face.Size, Ink(ink)); }

        private void Paragraph(TextParagraph text, Vector2 at, Color ink, float from, float to)
        {
            float y = at.Y; Rid item = GetCanvasItem();
            for (int i = 0; i < text.GetLineCount(); i++) { float high = text.GetLineSize(i).Y; if (y + high >= from && y <= to) text.DrawLine(item, new Vector2(at.X, y), i, ink); y += high; if (y > to) return; }
        }

        private void Script(string text, float x, float y, float wide, float from, float to)
        {
            var (font, size) = Code; float high = Mathf.Ceil(font.GetHeight(size)), ascent = font.GetAscent(size); TokenSet t = of.tokens(); Color plain = of.live?.Code.GetThemeColor("font_color") ?? Ink(PartCell.Plain); string[] lines = Lines(text);
            for (int i = Math.Max(0, (int)((from - y) / high)); i < lines.Length && y + i * high <= to; i++)
            {
                float at = x; string line = lines[i].Replace("\t", "    ", StringComparison.Ordinal);
                foreach (var (part, ink) in of.live?.Inks.Of(line) ?? [(line, ScriptInks.Plain)])
                {
                    float left = x + wide - at; if (left <= 0) break;
                    DrawString(font, new Vector2(at, y + i * high + ascent), NumberKeeper.Words(this, font, size, part, at, left), HorizontalAlignment.Left, left, size, ink == ScriptInks.Plain ? plain : t.C(ink), TextServer.JustificationFlag.None); at += font.GetStringSize(part, fontSize: size).X;
                }
            }
        }

        // ----- the pointer -----

        private Laid? Over(float y) => laid.FirstOrDefault(one => y >= one.Top && y < one.Top + one.High);
        public int PlaceOf(float y) { for (int i = 0; i < laid.Count; i++) if (y < laid[i].Top + laid[i].High / 2) return i; return Page?.Cells.Count ?? 0; }
        private int GapAt(float y) { if (Page == null) return -1; for (int i = 0; i <= laid.Count; i++) { if (laid.Count == 0) return -1; if (Math.Abs(y - Line(i)) <= Between / 2f) return i; } return -1; }

        public override string _GetTooltip(Vector2 at) => gap >= 0 ? "A new cell here" : at.X < Edge && Over(at.Y) != null ? "Drag to move this cell (Alt+Up, Alt+Down)" : Over(at.Y) is { Cell.Kind: PageCellKind.Picture } one ? one.Cell.Name : "";

        public override void _GuiInput(InputEvent @event)
        {
            switch (@event)
            {
                case InputEventMouseMotion move:
                    if (drag is { } held && (held.Goes || move.Position.DistanceTo(held.From) > DragFrom)) { int to = Enumerable.Range(0, laid.Count + 1).MinBy(i => Math.Abs(Line(i) - move.Position.Y)); drag = held with { Goes = true, To = to }; AcceptEvent(); QueueRedraw(); return; }
                    string? over = Over(move.Position.Y)?.Cell.Id; int between = over == null ? GapAt(move.Position.Y) : -1; if ((over, between) == (hovered, gap)) return; (hovered, gap) = (over, between); MouseDefaultCursorShape = between >= 0 ? CursorShape.PointingHand : CursorShape.Arrow; QueueRedraw(); return;
                case InputEventMouseButton { Pressed: true } press when press.ButtonIndex is MouseButton.Left or MouseButton.Right:
                    AcceptEvent(); Settle();
                    if (Over(press.Position.Y) is not { } at) { GrabFocus(); if (press.ButtonIndex == MouseButton.Left && GapAt(press.Position.Y) is >= 0 and var place) New(place, press.Position); return; }
                    Press(at, press); return;
                case InputEventMouseButton { Pressed: false, ButtonIndex: MouseButton.Left } when drag is { } ends:
                    AcceptEvent(); drag = null; if (ends.Goes && Page is { } page) { int had = laid.FindIndex(one => one.Cell.Id == ends.Cell); of.desk.Move(ends.Cell, ends.To > had ? ends.To - 1 : ends.To); } QueueRedraw(); return;
                case InputEventKey { Pressed: true, MetaPressed: false } key:
                    string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode)); if (!Keeps(name)) return;
                    AcceptEvent(); if (!key.Echo || name is "Up" or "Down" or "PageUp" or "PageDown") of.desk.Key(name); return;
            }
        }

        private void Press(Laid at, InputEventMouseButton press)
        {
            string id = at.Cell.Id; Vector2 where = press.Position; if (press.ButtonIndex == MouseButton.Right) { GrabFocus(); of.desk.Choose(id); Menu(at.Cell, where); return; }
            if (Pressed(at).FirstOrDefault(one => one.Box.Grow(3).HasPoint(where)) is { Act: { } act }) { act(); return; }
            if (at.Hidden > 0 && where.Y >= at.Under + at.Rows.Sum(row => row.High)) { whole.Add(id); Lay(); return; }
            bool again = Page?.Chosen == id || press.DoubleClick, text = where.Y >= at.Text && where.Y < at.Text + at.TextHigh && where.X >= Edge;
            if (where.X < Edge * 1.5f) { drag = (id, where, false, 0); of.desk.Choose(id); GrabFocus(); return; }
            if (again && text && at.Cell.HasText) { of.desk.Into(id); return; }
            of.desk.Choose(id); GrabFocus();
        }

        private void Open(Vector2 at) { Vector2 there = GetScreenTransform() * at; menu.Position = new Vector2I((int)there.X, (int)there.Y); menu.ResetSize(); menu.Popup(); }
        private void Add(string word, Action act, bool off = false) { menu.AddItem(word); acts.Add(act); if (off) menu.SetItemDisabled(menu.ItemCount - 1, true); }
        private void New(int at, Vector2 where)
        {
            menu.Clear(); acts.Clear(); Add("Text", () => of.desk.Add(at, PageCellKind.Text)); Add("Script", () => of.desk.Add(at, PageCellKind.Script)); Add("Picture\u2026", () => of.desk.Add(at, PageCellKind.Picture)); Open(where);
        }
        private void Menu(PageCell cell, Vector2 where)
        {
            menu.Clear(); acts.Clear(); string id = cell.Id; int at = laid.FindIndex(one => one.Cell.Id == id);
            if (cell.Kind == PageCellKind.Script) { Add("Run   Ctrl+Enter", () => of.desk.Run(id)); Add("Run from here   Shift+F5", () => of.desk.RunFrom(id)); Add("Name   F2", () => of.desk.Name(id)); Add("Open as a script of its own", () => of.seat.Alone(id)); }
            if (cell.Kind == PageCellKind.Picture) Add("Caption   F2", () => of.desk.Name(id));
            if (cell.HasText) Add(cell.Kind == PageCellKind.Script ? "Make it text   T" : "Make it a script   S", () => of.desk.Key(cell.Kind == PageCellKind.Script ? "T" : "S"));
            Add("Move up   Alt+Up", () => of.desk.Move(id, at - 1), at <= 0); Add("Move down   Alt+Down", () => of.desk.Move(id, at + 1), at >= laid.Count - 1); Add("Remove   Delete", () => of.desk.Remove(id)); Open(where);
        }
    }

    /// <summary>Where the caret of a field is, for the page to keep, and back.</summary>
    public static CellPlace PlaceOf(TextEdit field) => Cells.PlaceOf(field);
    public static void Put(TextEdit field, CellPlace place) => Cells.PutIn(field, place);
}
