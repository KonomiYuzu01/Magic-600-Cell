using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

/// <summary>
/// The panel of the solver's own views (K2 V1): what the drawing is and what is missing from it, the drawing, what its inks
/// mean, and the mark in focus. <see cref="OwnView"/> has the rules; this class draws them and hands it the pointer and the
/// keys. Every control has the keyboard: Tab goes through the buttons and into the drawing. The frame around it and the mark say
/// that a program drew it and whose (ADR-D01.4 item 4): the host's word of the author makes them, and no program has a say in them.
/// </summary>
internal sealed partial class ShellOwnView : PanelContainer, INarrow
{
    private const string PanKeys = "Arrows: the next mark. Shift+arrows: mark on the way. Space: mark. Ctrl+arrows: move. Plus, Minus, 0: zoom, whole. Escape: back. F12: the line that drew it.\n"
        + "Click: the mark, again for the one behind it; a script that waits gets it, and by Enter the one in focus. Ctrl+click: mark. Shift+drag: mark a box. Wheel: zoom. Middle drag: move.";
    private readonly OwnView _view;
    private readonly Func<TokenSet> _tokens;
    private readonly Label _title = ChromeWidgets.Text("", "CodeLabel", clip: true), _mark = ChromeWidgets.Text("", "MicroLabel");
    // The numbers that change with a press have a line of their own, always there: one that came and went would change the
    // drawing's size, and with it the numbers.
    private readonly Label _counts = ChromeWidgets.Text(" ", "MicroLabel", clip: true);
    private readonly VBoxContainer _words = new() { Name = "OwnViewWords" };
    private readonly HFlowContainer _legend = new() { Name = "OwnViewLegend" };
    // Beside the chips and not among them: a line that wraps has no width of its own in a flow.
    private readonly VBoxContainer _notes = new() { Name = "OwnViewNotes" };
    private readonly VBoxContainer _details = new() { Name = "OwnViewDetails" };
    private readonly OwnedButton _stop = new("OwnViewStop", "Stop", "Stop the run, or the wait for a click"), _share = new("OwnViewShare", OwnView.ShareWord, ""), _again = new("OwnViewAgain", "Run again", ""),
        _with = new("OwnViewWith", "Run with marked rows", ""), _clear = new("OwnViewClear", "Clear marks", "Unmark every row"),
        _source = new("OwnViewSource", "Open script", "The line that drew the mark in focus, or where the program begins (F12 in the drawing)"),
        _fit = new("OwnViewFit", "Fit", "Show the whole drawing"), _marks = new("OwnViewMarks", "Hide marks", "Hide or show marks on the puzzle");
    private readonly Func<bool>? _marksHidden;
    private readonly Sheet _sheet;
    private string _told = "";

    public ShellOwnView(OwnView view, Func<TokenSet> tokens, Action<bool> run, Action stop, Action share, Action source, Action? toggleMarks = null, Func<bool>? marksHidden = null)
    {
        (_view, _tokens, _marksHidden, Name) = (view, tokens, marksHidden, "OwnView");
        _sheet = new Sheet(view, tokens, () => Callable.From(Tell).CallDeferred(), source) { TooltipText = PanKeys };
        var buttons = new HFlowContainer { Name = "OwnViewButtons" };
        void Add(OwnedButton button, Action pressed) { button.Pressed += pressed; buttons.AddChild(button); }
        Add(_stop, stop); Add(_share, share); Add(_again, () => run(false)); Add(_with, () => run(true));
        Add(_clear, () => { _view.Unmark(); _sheet.QueueRedraw(); }); Add(_fit, () => { _view.Fit(); _sheet.QueueRedraw(); });
        Add(_source, source);
        if (toggleMarks != null) Add(_marks, toggleMarks);
        var head = new HBoxContainer { Name = "OwnViewHead" }; head.AddChild(_mark); head.AddChild(_title);
        (_mark.MouseFilter, _title.SizeFlagsHorizontal) = (MouseFilterEnum.Pass, SizeFlags.ExpandFill);
        var all = new VBoxContainer { Name = "OwnViewColumn" }; AddChild(all);
        // A-28: a table that is wider than the panel scrolls sideways.
        var across = new ScrollContainer { Name = "OwnViewAcross", VerticalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsVertical = SizeFlags.ExpandFill };
        across.AddChild(_sheet);
        var row = Line("", "text");
        row.Visible = false;
        _sheet.GuiInput += input =>
        {
            if (input is not InputEventMouseMotion mouse) return;
            row.Text = _sheet.ClippedRow(mouse.Position);
            row.Visible = row.Text.Length > 0;
        };
        _sheet.MouseExited += () => row.Visible = false;
        foreach (Control part in new Control[] { head, buttons, _words, across, row, _counts, _legend, _notes, _details }) all.AddChild(part);
        Draw += () => { if (_view.Drawing?.By is { } by) ScriptFrames.Pattern(this, by, _tokens()); };
        Refresh();
    }

    // Keep the heading and controls at the dock's left edge. Only the table pans sideways.
    public void Narrow(bool on)
    {
        // It wraps or it is clipped: a label that does both is one pixel high (U-8).
        (_title.AutowrapMode, _title.ClipText, _title.TextOverrunBehavior) = on
            ? (TextServer.AutowrapMode.WordSmart, false, TextServer.OverrunBehavior.NoTrimming)
            : (TextServer.AutowrapMode.Off, true, TextServer.OverrunBehavior.TrimEllipsis);
        _with.Text = on ? "Run marked" : "Run with marked rows";
    }

    /// <summary>What the host says of the mark in focus.</summary>
    public IReadOnlyList<string> Details
    {
        set { Clear(_details); foreach (string line in value) _details.AddChild(Line(line, "text")); }
    }

    /// <summary>The drawing, the run or the colours are others.</summary>
    public void Refresh()
    {
        _title.Text = _view.Drawing?.Name ?? "Own view"; _title.TooltipText = _title.Text;
        // Without a drawing the panel is the window's own, with the frame's room and neither border nor mark.
        if (_view.Drawing?.By is { } by)
        {
            ScriptFrames.Apply(this, by); _mark.TooltipText = ScriptFrames.Tip(by, _view.Drawing!.Name);
            ChromeIcons.Apply(_mark, "script.mark", _tokens().Px("icon.small")); _mark.AddThemeColorOverride("font_color", _tokens().C("script.frame"));
        }
        else { ThemeTypeVariation = ScriptMarks.Frame(AuthorClass.BuiltIn); RemoveMeta("author"); }
        _mark.Visible = _view.Drawing != null;
        Clear(_legend); Clear(_notes);
        if (_view.Drawing is { } drawing)
        {
            foreach ((string ink, string words) in drawing.Legend) _legend.AddChild(SessionWidgets.Chip("■ " + words, _tokens().C(ink)));
            foreach (string note in drawing.Notes) _notes.AddChild(Line(note, "text.dim"));
        }
        _told = ""; Tell(); _sheet.Take();
    }

    // Says what is so now: after another drawing or run, and after each picture, which every press and key makes anew.
    private void Tell()
    {
        IReadOnlyList<OwnView.Said> says = _view.Says(); string all = string.Join("\n", says) + _view.NoInput + _view.Busy + _view.Again + _view.Stops + _view.CanShare;
        if (all == _told) return;
        _told = all; Clear(_words);
        _counts.Text = _counts.TooltipText = string.Join(" ", says.Where(one => one.Kind == "count").Select(one => one.Text)) is { Length: > 0 } counts ? counts : " ";
        foreach (OwnView.Said one in says.Where(one => one.Kind != "count"))
        {
            Label line = Line(one.Text, one.Kind switch { "error" => "severity.error", "cut" => "severity.warning", "stale" => "state.stale", "busy" or "asks" => "state.pending", _ => "text.dim" });
            line.TooltipText = one.More ?? ""; line.MouseFilter = MouseFilterEnum.Pass; _words.AddChild(line);
        }
        _share.Disabled = !_view.CanShare; _share.TooltipText = _view.CanShare ? "One press: as many again. Stop ends the run" : "No run stands still at a limit";
        _stop.Disabled = !_view.Stops && _view.Asks == null; _again.Disabled = _view.Again == null;
        _again.TooltipText = _view.Again is { } row ? "Run " + OwnView.Name(row) + " once more, with its last inputs" : _view.Asks != null ? "A script waits for a click" : "No program that draws is there to run again";
        _with.Disabled = _view.Again == null || _view.NoInput != null; _with.TooltipText = _view.NoInput is { } no ? "Not now: " + no : "Give the program the marked rows, in the order of the marks";
        _clear.Disabled = _view.Marked.Count == 0; _fit.Disabled = _source.Disabled = _view.Drawing == null;
        bool puzzle = _view.Drawing is { Puzzle: true } && _marksHidden != null;
        _marks.Visible = puzzle;
        if (puzzle) _marks.Text = _marksHidden!() ? "Show marks" : "Hide marks";
    }

    private Label Line(string text, string token)
    {
        Label line = ChromeWidgets.Text(text, "MicroLabel"); line.AutowrapMode = TextServer.AutowrapMode.WordSmart; line.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        if (token != "text") line.AddThemeColorOverride("font_color", _tokens().C(token));
        return line;
    }

    private static void Clear(Node of)
    {
        foreach (Node child in of.GetChildren()) { of.RemoveChild(child); child.QueueFree(); }
    }

    // The drawing itself, in one canvas item: the filled marks are one multimesh, the edges and the outlines one call each.
    private sealed partial class Sheet : Control, IOwnKeys
    {
        private readonly OwnView view;
        private readonly Func<TokenSet> tokens;
        private readonly Action drawn, source;
        private readonly MultiMesh boxes = new() { TransformFormat = MultiMesh.TransformFormatEnum.Transform2D, UseColors = true, Mesh = new QuadMesh { Size = Vector2.One } };
        private readonly List<int> outlines = new();
        private float[] squares = Array.Empty<float>(), ends = Array.Empty<float>();
        private (float, float, float)[] inks = Array.Empty<(float, float, float)>();

        public Sheet(OwnView view, Func<TokenSet> tokens, Action drawn, Action source)
        {
            (this.view, this.tokens, this.drawn, this.source, Name) = (view, tokens, drawn, source, "OwnViewSheet");
            (FocusMode, MouseFilter, ClipContents) = (FocusModeEnum.All, MouseFilterEnum.Stop, true);
            SizeFlagsVertical = SizeFlagsHorizontal = SizeFlags.ExpandFill;
        }

        public override Vector2 _GetMinimumSize() => new(Math.Max(160, (float)Needs().Sum()), 160);

        // A cell that is not drawn whole says all of it.
        public override string _GetTooltip(Vector2 at) => ClippedRow(at) is { Length: > 0 } text ? text : TooltipText;

        internal string ClippedRow(Vector2 at)
        {
            if (view.Drawing is not { Table: true } table) return "";
            Font font = GetThemeFont("font", "MicroLabel"); int size = GetThemeFontSize("font_size", "MicroLabel"), column = 0; float x = 4; double[] wide = Widths(font, size);
            while (column < wide.Length && at.X >= x + wide[column]) x += (float)wide[column++];
            (int first, int last) = view.TableRows; int row = Enumerable.Range(first, Math.Max(0, last - first + 1)).FirstOrDefault(i => view.BoxOf(i) is { } box && at.Y >= box.Top && at.Y < box.Bottom, -1);
            if (at.Y >= view.RowHeight && row < 0 || column >= wide.Length) return "";
            string whole = at.Y < view.RowHeight ? table.Columns[column] : column < table.Cells[row].Length ? table.Cells[row][column] ?? "none" : "";
            if (NumberKeeper.Words(this, font, size, whole, x, (float)wide[column] - 8) == whole) return "";
            return at.Y < view.RowHeight ? whole : string.Join(" · ", table.Columns.Zip(table.Cells[row], (name, value) => name + " " + (value ?? "none")));
        }

        // Another drawing or other colours: room for its marks, and its inks.
        public void Take()
        {
            int marks = view.Drawing?.Marks.Count ?? 0;
            if (squares.Length != marks * OwnView.Stride) { squares = new float[marks * OwnView.Stride]; boxes.InstanceCount = marks; }
            ends = new float[4 * (view.Drawing?.Edges.Count ?? 0)];
            inks = (view.Drawing?.Inks ?? Array.Empty<string>()).Select(ink => { Color c = tokens().C(ink); return (c.R, c.G, c.B); }).ToArray();
            UpdateMinimumSize(); QueueRedraw();
        }

        public override void _Draw()
        {
            TokenSet t = tokens(); Font font = GetThemeFont("font", "MicroLabel"); int size = GetThemeFontSize("font_size", "MicroLabel");
            view.RowHeight = Math.Ceiling(font.GetHeight(size)) + 4; view.Resize(Size.X, Size.Y);
            int count = view.Picture(squares, inks, outlines), lines = view.Lines(ends);
            if (lines > 0) DrawMultiline(Enumerable.Range(0, 2 * lines).Select(i => new Vector2(ends[2 * i], ends[2 * i + 1])).ToArray(), t.C("border.strong"));
            if (count > 0) { boxes.Buffer = squares; boxes.VisibleInstanceCount = count; DrawMultimesh(boxes, null); }
            if (view.Drawing is { Table: true } table) Rows(table, t, font, size); else Outline(outlines, t.C("text.dim"), 1);
            if (view.Marked.Count > 0)
            {
                var rows = view.Marked.ToHashSet();
                Outline(Enumerable.Range(0, view.Drawing!.Marks.Count).Where(i => rows.Contains(view.Drawing.Marks[i].Row)), t.C("state.selected"), 2);
            }
            if (view.Focus >= 0) Outline(new[] { view.Focus }, t.C("accent.strong"), t.Px("focus.width"));
            if (view.Band is { } band) DrawRect(new Rect2((float)band.X, (float)band.Y, (float)(band.ToX - band.X), (float)(band.ToY - band.Y)).Abs(), t.C("accent.base"), false);
            if (HasFocus()) DrawRect(new Rect2(Vector2.Zero, Size), t.C("accent.base"), false, t.Px("focus.width"));
            drawn();
        }

        private void Outline(IEnumerable<int> marks, Color colour, float width)
        {
            var points = new List<Vector2>();
            foreach (int mark in marks)
            {
                if (view.BoxOf(mark) is not { } box) continue;
                Vector2 a = new((float)box.Left, (float)box.Top), c = new((float)box.Right, (float)box.Bottom), b = new(c.X, a.Y), d = new(a.X, c.Y);
                points.AddRange(new[] { a, b, b, c, c, d, d, a });
            }
            if (points.Count > 0) DrawMultiline(points.ToArray(), colour, width);
        }

        private OwnDrawing? measured;
        // The longest number of each column, and its longest cell.
        private (string Number, string Cell)[] digits = Array.Empty<(string, string)>();
        // A cell of words takes at most this much of a table's width.
        private const float MostWords = 240;

        // What each column of a table needs: its heading and its numbers whole, and its words up to a limit.
        private double[] Needs()
        {
            if (view.Drawing is not { Table: true } table) return Array.Empty<double>();
            Font font = GetThemeFont("font", "MicroLabel"); int size = GetThemeFontSize("font_size", "MicroLabel");
            float Wide(string words) => font.GetStringSize(words, HorizontalAlignment.Left, -1, size).X + 8;
            if (!ReferenceEquals(measured, table)) (measured, digits) = (table, table.Digits().Select((length, i) => (new string('0', length), table.Cells.Select(row => i < row.Length ? row[i] ?? "none" : "").MaxBy(cell => cell.Length) ?? "")).ToArray());
            return table.Columns.Zip(digits, (name, column) => (double)Math.Max(Wide(name), Math.Max(Wide(column.Number), Math.Min(MostWords, Wide(column.Cell))))).ToArray();
        }

        private double[] Widths(Font font, int size) => WholeNumbers.Columns(Needs(), Size.X, font.GetStringSize(WholeNumbers.More, HorizontalAlignment.Left, -1, size).X + 8);

        // The columns have what they need, and the panel scrolls sideways over them. A longer cell is shortened, never inside a number or a word; its whole text is its tooltip, and in the details of its row.
        private void Rows(OwnDrawing table, TokenSet t, Font font, int size)
        {
            float high = (float)view.RowHeight; double[] wide = Widths(font, size);
            void Row(IEnumerable<string?> cells, float top, Color colour)
            {
                int at = 0; float x = 4;
                foreach (string? cell in cells)
                {
                    if (at == wide.Length) break;
                    float room = (float)wide[at++];
                    string shown = NumberKeeper.Words(this, font, size, cell ?? "none", x, room - 8);
                    if (shown.Trim() == WholeNumbers.More) shown = "↔";
                    DrawString(font, new Vector2(x, top + 2 + font.GetAscent(size)), shown, HorizontalAlignment.Left, -1, size, colour); x += room;
                }
            }
            (int first, int last) = view.TableRows;
            for (int i = first; i <= last; i++)
                if (view.BoxOf(i) is { } box)
                {
                    bool hollow = table.Marks[i].Hollow;
                    if (hollow) DrawLine(new Vector2(1, (float)box.Top + 2), new Vector2(1, (float)box.Bottom - 2), t.C("text.dim"), 2);
                    Row(table.Cells[i], (float)box.Top, t.C(hollow ? "text.dim" : "text.primary"));
                }
            // The head is last, over the row that is half behind it.
            DrawRect(new Rect2(0, 0, Size.X, high), t.C("panel.background")); Row(table.Columns, 0, t.C("text.dim"));
            DrawLine(new Vector2(0, high), new Vector2(Size.X, high), t.C("border.strong"));
        }

        public override void _GuiInput(InputEvent input)
        {
            bool done = true;
            switch (input)
            {
                case InputEventKey { Pressed: true, Echo: false, Keycode: Key.F12, AltPressed: false, CtrlPressed: false, ShiftPressed: false } when view.Drawing != null: source(); break;
                case InputEventKey { Pressed: true, AltPressed: false, MetaPressed: false } key: done = view.Key(NameOf(key), key.ShiftPressed, key.CtrlPressed); break;
                case InputEventMouseButton { Pressed: true } press:
                    (double x, double y) = (press.Position.X, press.Position.Y);
                    double turn = press.ButtonIndex switch { MouseButton.WheelUp => 1, MouseButton.WheelDown => -1, _ => 0 };
                    // Shift and the wheel go sideways, which is the container's.
                    if (turn != 0 && press.ShiftPressed && view.Drawing is { Table: true }) done = false;
                    else if (turn != 0 && view.Drawing is { Table: true }) view.Move(0, 3 * turn * view.RowHeight);
                    else if (turn != 0) view.Zoom(turn, x, y);
                    else if (press.ButtonIndex == MouseButton.Left && press.ShiftPressed) { GrabFocus(); view.DragBand(x, y); }
                    else if (press.ButtonIndex == MouseButton.Left) { GrabFocus(); view.Press(x, y, press.CtrlPressed); }
                    else done = press.ButtonIndex == MouseButton.Middle;
                    break;
                case InputEventMouseButton { Pressed: false, ButtonIndex: MouseButton.Left } when view.Band != null: view.EndBand(); break;
                case InputEventMouseMotion motion when view.Band != null && motion.ButtonMask.HasFlag(MouseButtonMask.Left): view.DragBand(motion.Position.X, motion.Position.Y); break;
                case InputEventMouseMotion motion when motion.ButtonMask.HasFlag(MouseButtonMask.Middle): view.Move(motion.Relative.X, motion.Relative.Y); break;
                // A box whose release went elsewhere marks nothing.
                case InputEventMouseMotion when view.Band != null: view.Key("Escape", false, false); break;
                default: done = false; break;
            }
            if (!done) return;
            QueueRedraw(); AcceptEvent();
        }

        // The key's name as OwnView.Key has it: a digit and the signs by what they write, on any keyboard and on the number pad.
        private static string NameOf(InputEventKey key) => key.Keycode switch
        {
            Key.Plus or Key.Equal or Key.KpAdd => "Plus", Key.Minus or Key.KpSubtract => "Minus", Key.Key0 or Key.Kp0 => "0", _ => key.Keycode.ToString(),
        };

        public override void _Notification(int what)
        {
            if (what == NotificationResized || what == NotificationFocusEnter || what == NotificationFocusExit || what == NotificationThemeChanged) QueueRedraw();
            if (what == NotificationWMWindowFocusOut && view.Band != null) { view.Key("Escape", false, false); QueueRedraw(); }
        }
    }
}
