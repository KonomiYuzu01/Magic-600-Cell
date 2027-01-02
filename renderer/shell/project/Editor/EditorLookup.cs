using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.Editor;

/// <summary>Q9.4: editor header bar (title, Editor menu with wrapping switch, and inline Find/Replace bar) inside upper.</summary>
internal sealed partial class EditorHeader : VBoxContainer
{
    public BarRow Row { get; }

    public EditorHeader(MenuButton menu, EditorFindBar find)
    {
        var row = Row = new BarRow();
        row.Grows(new Label { Text = "Macro (.6cs)" });
        row.AddChild(menu);
        AddChild(row); AddChild(find);
    }
}

/// <summary>Q9.4: F1 reference popup beside the cursor; never covers the caret line, focuses search at once, supports
/// Up/Down while typing, Enter/click single-undo gap insertion, and Esc returning the cursor where it stood. Enter takes the
/// row that the arrows or the focus came to last. It belongs to the text that it was opened over and closes when that changes.
/// Enter and Escape come through <see cref="EditorRunKey"/>.</summary>
internal sealed partial class EditorLookupPopup : PanelContainer
{
    private readonly PlainField _search = new() { Name = "LookupSearch", PlaceholderText = "Search reads, operations, records, inks, statements", FocusMode = FocusModeEnum.All, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly Label _count = new() { ThemeTypeVariation = "MicroLabel" };
    private readonly ScrollContainer _scroll = new() { SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
    private readonly VBoxContainer _list = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly Button _close = new() { Name = "LookupClose", Text = "Close", TooltipText = "Close the reference (Esc)", FocusMode = FocusModeEnum.All };
    private readonly List<PanelContainer> _rowBoxes = new();
    private IReadOnlyList<(string Label, string Kind)> _fits = Array.Empty<(string, string)>();
    private (int Start, int End)? _replace;
    private IReadOnlyList<RefEntry> _shown = Array.Empty<RefEntry>();
    private int _selected, _caretLine, _caretCol;
    private bool _glsl;
    private string _text = string.Empty;
    private CodeEdit? _code;
    private Action<RefEntry, (int Start, int End)?>? _pick;
    private Action<string>? _say;

    public EditorLookupPopup()
    {
        Name = "EditorLookup"; ThemeTypeVariation = "OverlayBox"; Visible = false;
        var col = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill };
        var head = new HBoxContainer(); head.AddChild(_search); head.AddChild(_count); head.AddChild(_close);
        col.AddChild(head); col.AddChild(_scroll); _scroll.AddChild(_list); AddChild(col);
        _search.TextChanged += _ => Rebuild(); _search.GuiInput += OnKey; _close.Pressed += () => Close(true);
    }

    public void Open(CodeEdit code, Control overlay, Action<RefEntry, (int Start, int End)?> pick, Action<string> say, bool glsl = false)
    {
        (_code, _pick, _say, _caretLine, _caretCol) = (code, pick, say, code.GetCaretLine(), code.GetCaretColumn());
        (_text, _fits, _replace, _glsl) = (code.Text, Array.Empty<(string, string)>(), null, glsl || ScriptReference.IsGlslStage(code.Text));
        _search.PlaceholderText = _glsl ? "Search GLSL names" : "Search reads, operations, records, inks, statements";
        Rect2I raw = code.GetRectAtLineColumn(_caretLine, _caretCol);
        Vector2 origin = code.GlobalPosition - overlay.GlobalPosition, area = overlay.Size;
        var caret = new BoxRect(Math.Max(0f, origin.X + Math.Max(0, raw.Position.X)), Math.Max(0f, origin.Y + Math.Max(0, raw.Position.Y)), Math.Max(8f, raw.Size.X), Math.Max(18f, raw.Size.Y > 0 ? raw.Size.Y : code.GetLineHeight()));
        BoxRect place = LookupPlace.Place(caret, Math.Min(480f, Math.Max(220f, area.X)), Math.Min(280f, Math.Max(120f, area.Y * 0.55f)), Math.Max(120f, area.X), Math.Max(120f, area.Y));
        (Position, Size, _search.Text, _selected, Visible) = (new Vector2(place.X, place.Y), new Vector2(place.Width, place.Height), string.Empty, 0, true);
        Rebuild(); _search.GrabFocus();
    }

    public void SetFits(IReadOnlyList<(string Label, string Kind)> fits, (int Start, int End)? replace) { (_fits, _replace) = (fits, replace); if (Visible) Rebuild(); }

    /// <summary>The field says that its text changed: what fitted at the caret, and the word to complete, were of the text before.</summary>
    public void TextChanged() { if (Visible && _code?.Text != _text) Close(false); }

    /// <summary>What Enter does here: it takes the selected row, but on the Close button it is that button's.</summary>
    public Action? Enter => _close.HasFocus() ? null : () => Choose(_selected);

    public void Close(bool restoreCaret)
    {
        if (!Visible) return;
        Visible = false;
        if (!restoreCaret || _code == null || !GodotObject.IsInstanceValid(_code)) return;
        _code.SetCaretLine(Math.Clamp(_caretLine, 0, Math.Max(0, _code.GetLineCount() - 1))); _code.SetCaretColumn(_caretCol); _code.GrabFocus();
    }

    private void Rebuild()
    {
        _shown = ScriptReference.List(_fits, _search.Text, _glsl); _selected = _shown.Count == 0 ? -1 : Math.Clamp(_selected, 0, _shown.Count - 1);
        _count.Text = $"{_shown.Count}";
        foreach (Node child in _list.GetChildren()) { _list.RemoveChild(child); child.QueueFree(); }
        _rowBoxes.Clear();
        if (_shown.Count == 0) { _list.AddChild(new Label { Text = "No matching entry.", ThemeTypeVariation = "MicroLabel" }); return; }
        for (int i = 0; i < _shown.Count; i++)
        {
            RefEntry entry = _shown[i]; int index = i;
            var box = new PanelContainer { ThemeTypeVariation = i == _selected ? "RowSelected" : "Row", SizeFlagsHorizontal = SizeFlags.ExpandFill };
            string text = $"[{ScriptReference.KindLabel(entry.Kind)}] {entry.Name} — {entry.Summary}\n{entry.Form}" + (entry.Fields is { } f ? $"\nfields: {f}" : "");
            var btn = new Button { Text = text, Alignment = HorizontalAlignment.Left, AutowrapMode = TextServer.AutowrapMode.WordSmart, ThemeTypeVariation = "ToolButton", FocusMode = FocusModeEnum.All, SizeFlagsHorizontal = SizeFlags.ExpandFill };
            btn.Pressed += () => Choose(index); btn.GuiInput += OnKey; btn.FocusEntered += () => Select(index);
            box.AddChild(btn); _list.AddChild(box); _rowBoxes.Add(box);
        }
    }

    private void Move(int delta)
    {
        if (_shown.Count == 0) return;
        Select((_selected + delta + _shown.Count) % _shown.Count);
        // From a row that has the focus the arrows take it along; from the search they leave it there.
        if (!_search.HasFocus() && !_close.HasFocus()) _rowBoxes[_selected].GetChild<Button>(0).GrabFocus();
    }

    private void Select(int index)
    {
        _selected = index;
        for (int i = 0; i < _rowBoxes.Count; i++) _rowBoxes[i].ThemeTypeVariation = i == _selected ? "RowSelected" : "Row";
        if (_selected >= 0 && _selected < _rowBoxes.Count) _scroll.EnsureControlVisible(_rowBoxes[_selected]);
    }

    private void Choose(int index)
    {
        if (index < 0 || index >= _shown.Count) { _say?.Invoke("nothing matches"); return; }
        if (_code == null || _code.Text != _text) { Close(false); _say?.Invoke("the text changed; press F1 again"); return; }
        // The word to complete is the one at the place that was asked about.
        bool there = (_code.GetCaretLine(), _code.GetCaretColumn()) == (_caretLine, _caretCol);
        RefEntry entry = _shown[index]; Close(false); _pick?.Invoke(entry, there && entry.Kind == RefKind.Fits ? _replace : null);
    }

    private void OnKey(InputEvent @event)
    {
        if (@event is InputEventKey { Pressed: true, Keycode: Key.Up or Key.Down } key) { Move(key.Keycode == Key.Up ? -1 : 1); GetViewport().SetInputAsHandled(); }
    }

    public static void InsertForm(CodeEdit code, string template, (int Start, int End)? replace)
    {
        InsertPlan plan = LookupInsert.Parse(template);
        code.BeginComplexOperation();
        int startLine = code.GetCaretLine(), startCol = code.GetCaretColumn();
        if (replace is { } r && r.End > r.Start)
        {
            var (sl, sc) = LookupInsert.LineCol(code.Text, r.Start); var (el, ec) = LookupInsert.LineCol(code.Text, r.End);
            code.Select(sl, sc, el, ec); (startLine, startCol) = (sl, sc);
        }
        else if (code.HasSelection()) (startLine, startCol) = (code.GetSelectionFromLine(), code.GetSelectionFromColumn());
        code.InsertTextAtCaret(plan.Text);
        if (plan.GapLength > 0)
        {
            var (gl1, gc1) = LookupInsert.LineCol(plan.Text, plan.GapStart); var (gl2, gc2) = LookupInsert.LineCol(plan.Text, plan.GapStart + plan.GapLength);
            code.Select(startLine + gl1, gl1 == 0 ? startCol + gc1 : gc1, startLine + gl2, gl2 == 0 ? startCol + gc2 : gc2);
        }
        code.EndComplexOperation(); code.GrabFocus();
    }

    public static void ReplaceWord(CodeEdit code, int line, int from, int to, string replacement)
    {
        code.BeginComplexOperation(); code.Select(line, from, line, to); code.InsertTextAtCaret(replacement); code.EndComplexOperation();
        code.GrabFocus();
    }
}

/// <summary>Q9.4: inline Find and Replace bar (Ctrl+F / Ctrl+H) with next/previous navigation, match counts, and single-undo Replace all.
/// Both fields take the solver's own words, as comments and texts are in any language. Escape comes through <see cref="EditorRunKey"/>.</summary>
internal sealed partial class EditorFindBar : PanelContainer
{
    private readonly PlainField _find = new() { Name = "FindInput", PlaceholderText = "Find", OwnWords = true, FocusMode = FocusModeEnum.All, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly PlainField _replace = new() { Name = "ReplaceInput", PlaceholderText = "Replace", OwnWords = true, FocusMode = FocusModeEnum.All, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly Label _count = new() { Name = "FindCount", ThemeTypeVariation = "MicroLabel" };
    private readonly BarRow _replaceRow = new() { Visible = false };
    private readonly Button _one, _all;
    private CodeEdit? _code;
    private Action<string>? _say;

    public EditorFindBar()
    {
        Name = "EditorFindBar"; ThemeTypeVariation = "Row"; Visible = false;
        var col = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
        // The pane is narrower than the bar in a small window: the buttons then stand below the field.
        var top = new BarRow(); var field = new HBoxContainer(); field.AddChild(_find); field.AddChild(_count); top.Grows(field);
        top.AddChild(Tool("Prev", () => Step(false), "Previous match (Shift+Enter)"));
        top.AddChild(Tool("Next", () => Step(true), "Next match (Enter)"));
        top.AddChild(Tool("Close", () => Close(true), "Close find bar (Esc)"));
        col.AddChild(top);
        _one = Tool("Replace", ReplaceOne, "Replace current match");
        _all = Tool("Replace all", ReplaceAll, "Replace every match in this file as one undo step");
        _replaceRow.Grows(_replace); _replaceRow.AddChild(_one); _replaceRow.AddChild(_all);
        col.AddChild(_replaceRow); AddChild(col);
        _find.TextChanged += _ => Refresh(true); _find.GuiInput += e => OnKey(e, false); _replace.GuiInput += e => OnKey(e, true);
    }

    private static Button Tool(string text, Action act, string tip) { var b = new Button { Text = text, TooltipText = tip, FocusMode = FocusModeEnum.All }; b.Pressed += act; return b; }

    public void Open(CodeEdit code, bool withReplace, Action<string> say)
    {
        (_code, _say) = (code, say);
        if (code.HasSelection() && code.GetSelectionFromLine() == code.GetSelectionToLine()) _find.Text = code.GetSelectedText();
        (Visible, _replaceRow.Visible, _one.Disabled, _all.Disabled) = (true, withReplace, !code.Editable, !code.Editable);
        Refresh(false);
        LineEdit target = withReplace && _find.Text.Length > 0 ? _replace : _find; target.GrabFocus(); target.SelectAll();
    }

    public void Close(bool focusCode) { if (!Visible) return; Visible = false; if (focusCode && _code != null && GodotObject.IsInstanceValid(_code)) _code.GrabFocus(); }

    /// <summary>The selection, or the caret, in scalars of the whole text. After a find the caret stands at the match's end.</summary>
    private (int Start, int End) At()
    {
        CodeEdit code = _code!;
        int Signs(int line) => code.GetLine(line).EnumerateRunes().Count();
        int Of(int line, int column) => Enumerable.Range(0, line).Sum(one => Signs(one) + 1) + Math.Min(column, Signs(line));
        int caret = Of(code.GetCaretLine(), code.GetCaretColumn());
        return code.HasSelection() ? (Of(code.GetSelectionFromLine(), code.GetSelectionFromColumn()), Of(code.GetSelectionToLine(), code.GetSelectionToColumn())) : (caret, caret);
    }

    private void Refresh(bool jump)
    {
        if (_code == null) return;
        var matches = EditorSearch.FindAll(_code.Text, _find.Text); int idx = EditorSearch.NextIndex(matches, At().Start, true);
        _count.Text = EditorSearch.MatchCount(idx, matches.Count, _find.Text); if (jump && idx >= 0) SelectMatch(matches[idx]);
    }

    private void Step(bool forward)
    {
        if (_code == null) return;
        var matches = EditorSearch.FindAll(_code.Text, _find.Text);
        if (matches.Count == 0) { _count.Text = EditorSearch.MatchCount(-1, 0, _find.Text); _say?.Invoke("no match"); return; }
        int idx = EditorSearch.Step(matches, At(), forward);
        SelectMatch(matches[idx]); _count.Text = EditorSearch.MatchCount(idx, matches.Count, _find.Text);
    }

    private void SelectMatch(TextMatch m) { if (_code == null) return; _code.SetCaretLine(m.Line); _code.SetCaretColumn(m.Column); _code.Select(m.Line, m.Column, m.EndLine, m.EndColumn); _code.CenterViewportToCaret(); }

    private void ReplaceOne()
    {
        if (_code == null || !_code.Editable) { _say?.Invoke("cannot replace: text is read-only"); return; }
        if (_find.Text.Length == 0) { _say?.Invoke("nothing to replace"); return; }
        if (_code.HasSelection() && _code.GetSelectedText() == _find.Text) { _code.BeginComplexOperation(); _code.InsertTextAtCaret(_replace.Text); _code.EndComplexOperation(); }
        Step(true);
    }

    private void ReplaceAll()
    {
        if (_code == null || !_code.Editable) { _say?.Invoke("cannot replace: text is read-only"); return; }
        var matches = EditorSearch.FindAll(_code.Text, _find.Text);
        if (matches.Count == 0) { string none = EditorSearch.ReplacedCount(0); _count.Text = none; _say?.Invoke(none); return; }
        _code.BeginComplexOperation();
        for (int i = matches.Count - 1; i >= 0; i--) { TextMatch m = matches[i]; _code.Select(m.Line, m.Column, m.EndLine, m.EndColumn); _code.InsertTextAtCaret(_replace.Text); }
        _code.EndComplexOperation();
        string said = EditorSearch.ReplacedCount(matches.Count); _count.Text = said; _say?.Invoke(said);
    }

    private void OnKey(InputEvent @event, bool inReplace)
    {
        if (@event is not InputEventKey { Pressed: true } key) return;
        if (key.Keycode is Key.Enter or Key.KpEnter) { if (inReplace) ReplaceOne(); else Step(!key.ShiftPressed); GetViewport().SetInputAsHandled(); }
        else if (!inReplace && key.Keycode == Key.F3) { Step(!key.ShiftPressed); GetViewport().SetInputAsHandled(); }
        else if (key is { Keycode: Key.H, CtrlPressed: true } && _code != null) { Open(_code, true, _say!); GetViewport().SetInputAsHandled(); }
        else if (key is { Keycode: Key.F, CtrlPressed: true } && _code != null) { Open(_code, false, _say!); GetViewport().SetInputAsHandled(); }
    }
}
