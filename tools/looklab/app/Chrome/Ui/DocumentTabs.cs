using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D01.83: the live session and the open documents in the set's order.
public sealed partial class DocumentRow : PanelContainer
{
    // 35 short marks per tab (ADR-D01.84's look-cost): narrow enough that a row of log tabs reads as a shelf at 1280 wide.
    private const float TickStep = 6;
    private readonly DocumentSet documents;
    private readonly Func<TokenSet> tokens;
    private readonly Func<SolvingState?> live;
    private readonly Func<bool> byId;
    private readonly Control clip = new() { ClipContents = true, MouseFilter = MouseFilterEnum.Ignore };
    private readonly HBoxContainer tabs = new() { MouseFilter = MouseFilterEnum.Ignore };
    private readonly Button overflow = ChromeWidgets.Tool("More…", "More documents");
    private readonly PopupPanel popup = new() { Name = "DocumentOverflow" };
    private readonly LineEdit query = new() { PlaceholderText = "Search documents", ClearButtonEnabled = true };
    private readonly VBoxContainer matches = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly List<(Button Tab, float Width, Document Of)> buttons = new();
    // D3: opened from the palette (file.document.open with an argument), the list searches every open document.
    private bool every;

    /// <summary>The slot of a tab's mark for a file changed on disk since the exit (D3).</summary>
    public const string DiskSlot = "document.tab.disk";

    // K2 P7.5 and P7.48: in the program only a pinned file and the one in hand have a tab, and the live solve has none. Without it every document has one.
    public Func<Document, bool>? Shows { get; init; }

    private HashSet<Document> Tabbed => buttons.Where(item => item.Tab.Visible).Select(item => item.Of).ToHashSet();
    /// <summary>The open documents that have no tab in sight: the list has them.</summary>
    public int OverflowCount => documents.Documents.Count - Tabbed.Count;
    /// <summary>Whether the searchable list is open, and the documents it lists (D3).</summary>
    public bool ListOpen => popup.Visible;
    public IReadOnlyList<string> ListRows => matches.GetChildren().OfType<Button>().Select(button => button.Text).ToArray();
    public event Action<string>? Activated;
    // ADR-D03 D12: a host hears each tab the row makes (the shell lets a log's tab drag into a split). None by default.
    public Action<Button, Document>? TabMade { get; set; }

    public DocumentRow(DocumentSet documents, Func<TokenSet> tokens, Func<SolvingState?> live, Func<bool> byId)
    {
        this.documents = documents; this.tokens = tokens; this.live = live; this.byId = byId;
        Name = "DocumentRow"; ThemeTypeVariation = "BarTop";
        AddChild(clip); clip.AddChild(tabs); tabs.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        tabs.AddChild(overflow);
        overflow.SetMeta("slot", "document.overflow");
        overflow.Pressed += OpenOverflow;
        clip.Resized += Fit;

        AddChild(popup);
        var column = new VBoxContainer(); popup.AddChild(column);
        column.AddChild(query);
        var scroll = new ScrollContainer { SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
        column.AddChild(scroll); scroll.AddChild(matches);
        PlainField.Search(query);
        query.TextChanged += _ => FilterOverflow();
    }

    public override void _Ready() => Refresh();

    public DocumentSignature Signature(Document document) => document.Signature(live(), byId());

    public void Refresh()
    {
        foreach (var (tab, _, _) in buttons) { tabs.RemoveChild(tab); tab.QueueFree(); }
        buttons.Clear();
        foreach (Document document in documents.Documents) if (Shows?.Invoke(document) != false) buttons.Add(MakeTab(document));
        tabs.MoveChild(overflow, -1);
        clip.CustomMinimumSize = new Vector2(0, buttons.Select(item => item.Tab.CustomMinimumSize.Y).DefaultIfEmpty(tokens().Px("control.height")).Max());
        Fit();
    }

    private (Button, float, Document) MakeTab(Document document)
    {
        TokenSet t = tokens();
        DocumentSignature signature = Signature(document);
        bool active = document == documents.Active;
        string tip = Tooltip(document, signature);
        Button tab = ChromeWidgets.Tool("", tip, true, "TabButton");
        if (document.Kind == DocumentKind.Session) tab.Name = "SessionDocumentTab";
        tab.SetMeta("slot", "document.tab");
        tab.SetMeta("document", document.Id);
        tab.SetPressedNoSignal(active);
        tab.Pressed += () => Safe.Raise(Activated, document.Id);
        tabs.AddChild(tab);
        TabMade?.Invoke(tab, document);

        var column = new VBoxContainer { MouseFilter = MouseFilterEnum.Ignore };
        var head = new HBoxContainer { MouseFilter = MouseFilterEnum.Ignore };
        tab.AddChild(column); column.AddChild(head);
        column.AddThemeConstantOverride("separation", t.Px("space.1"));
        column.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        int pad = t.Px("space.3"), inset = t.Px("space.1");
        column.OffsetLeft = pad; column.OffsetRight = -pad;
        column.OffsetTop = inset; column.OffsetBottom = -inset;
        Label title = ChromeWidgets.Text(document.Name, "", true);
        title.MouseFilter = MouseFilterEnum.Ignore;
        title.AddThemeColorOverride("font_color", t.C(active ? "text" : "text.dim"));
        head.AddChild(title);
        if (document.Dirty) head.AddChild(Mark("•", "severity.warning", "document.tab.dirty"));
        if (document.Pinned)
        {
            Label pin = Mark("", "accent.strong", "document.tab.pin");
            ChromeIcons.Apply(pin, "palette.pin", t.Px("icon.small"));
            head.AddChild(pin);
        }
        if (signature.Recording) head.AddChild(Mark("◉", "lamp.attention", "document.tab.recording"));
        // D3 (rev6 R-3): a file changed on disk since the exit; the tab's tooltip says so.
        if (document.DiskChanged)
        {
            Label disk = Mark("", "severity.warning", DiskSlot);
            ChromeIcons.Apply(disk, "severity.warning", t.Px("icon.small"));
            head.AddChild(disk);
        }

        float signatureWidth = (signature.Ticks?.Count ?? 0) * TickStep;
        if (signature.Ticks != null || signature.Lamp != null)
        {
            var marks = new Control { CustomMinimumSize = new Vector2(0, 10), MouseFilter = MouseFilterEnum.Ignore };
            marks.SetMeta("slot", signature.Ticks != null ? "document.tab.signature" : "document.tab.lamp");
            column.AddChild(marks);
            marks.Draw += () =>
            {
                if (signature.Ticks is { } cells)
                {
                    float step = Math.Min(TickStep, marks.Size.X / cells.Count);
                    for (int i = 0; i < cells.Count; i++) DrawRailTick(marks, t, cells[i], i * step, step);
                }
                else if (signature.Lamp is { } lamp) DrawLamp(marks, t, lamp);
            };
            marks.Resized += marks.QueueRedraw;
        }

        float titleWidth = title.GetThemeFont("font").GetStringSize(document.Name, fontSize: title.GetThemeFontSize("font_size")).X;
        float width = Math.Max(signatureWidth, Math.Min(titleWidth, 160) + head.GetCombinedMinimumSize().X) + 2 * pad;
        tab.CustomMinimumSize = new Vector2(Mathf.Ceil(width), column.GetCombinedMinimumSize().Y + 2 * inset);
        return (tab, tab.CustomMinimumSize.X, document);
    }

    private Label Mark(string glyph, string colour, string slot)
    {
        Label mark = ChromeWidgets.Text(glyph, "MicroLabel");
        mark.MouseFilter = MouseFilterEnum.Ignore;
        mark.AddThemeColorOverride("font_color", tokens().C(colour));
        mark.SetMeta("slot", slot);
        return mark;
    }

    private string Tooltip(Document document, DocumentSignature signature)
    {
        string tip = document.Name + "\n" + signature.Tip;
        string? reason = document.Reason;
        if (reason == null && signature.Lamp == CompileLamp.Problems) reason = document.Compile?.Problems.FirstOrDefault();
        if (reason != null) tip += "\n" + reason;
        if (documents.OfCopy(document)) tip += "\n" + DocumentSet.CopyTip;
        if (document.Kind == DocumentKind.Session && documents.CopyNote is { } note) tip += "\n" + note;
        if (document.Dirty) tip += "\nUnsaved changes";
        if (document.Pinned) tip += "\nPinned";
        return tip;
    }

    private void Fit()
    {
        // The live solve alone needs no list: it is what the window shows while nothing else is in hand.
        bool lists() => OverflowCount > 0 && documents.Documents.Count > 1;
        if (buttons.Count == 0) { overflow.Visible = lists(); return; }
        float separation = tabs.GetThemeConstant("separation"), room = clip.Size.X - (buttons.Count < documents.Documents.Count ? overflow.GetCombinedMinimumSize().X + separation : 0);
        float?[] strip = DocumentSet.Strip(buttons.Select(item => item.Width).ToArray(), buttons.FindIndex(item => item.Of == documents.Active),
            room, separation, overflow.GetCombinedMinimumSize().X + separation);
        foreach (var ((tab, _, _), width) in buttons.Zip(strip))
        {
            tab.Visible = width != null;
            if (width is { } wide) tab.CustomMinimumSize = new Vector2(wide, tab.CustomMinimumSize.Y);
        }
        overflow.Visible = lists();
        if (popup.Visible)
        {
            if (overflow.Visible || every) FilterOverflow();
            else popup.Hide();
        }
    }

    private void OpenOverflow() => OpenList("", false);

    /// <summary>D3 (D03-E-20): the palette's route to the list: file.document.open with an argument that names no file
    /// opens the searchable list with that argument as its query, over every open document.</summary>
    public void ShowList(string search) => OpenList(search.Trim(), true);

    private void OpenList(string search, bool everyDocument)
    {
        every = everyDocument;
        query.Text = search;
        FilterOverflow();
        const int width = 280, height = 220;
        // Under the More… button, or under the row's end when every tab fits and the button is hidden.
        Vector2 end = (overflow.Visible ? overflow : (Control)this).GetGlobalRect().End;
        popup.Popup(new Rect2I(Math.Max(0, (int)end.X - width), (int)end.Y, width, height));
        query.GrabFocus(); query.CaretColumn = query.Text.Length;
    }

    private void FilterOverflow()
    {
        foreach (Node child in matches.GetChildren()) { matches.RemoveChild(child); child.QueueFree(); }
        if (documents.CopyNote is { } note) matches.AddChild(new Label { Name = "CopyNote", Text = note, ThemeTypeVariation = "DimLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart });
        HashSet<Document> tabbed = Tabbed;
        foreach (Document document in documents.Search(query.Text).Where(document => every || !tabbed.Contains(document)))
        {
            Button choice = ChromeWidgets.Tool(document.Name, Tooltip(document, Signature(document)), true, "TabButton");
            choice.SetPressedNoSignal(document == documents.Active);
            choice.ClipText = true;
            choice.Pressed += () => { popup.Hide(); Safe.Raise(Activated, document.Id); };
            matches.AddChild(choice);
        }
    }

    // The rail's residual track, hatch and solved mark, at the spacing of a signature tab.
    private static void DrawRailTick(CanvasItem on, TokenSet t, RailCell cell, float x, float step)
    {
        var track = new Rect2(x + 1, 3, Math.Max(0, step - 2), 4);
        if (cell.Solved)
        {
            Vector2 c = track.GetCenter();
            on.DrawPolyline(new[] { c + new Vector2(-3, 0), c + new Vector2(-1, 2.5f), c + new Vector2(3.5f, -3) }, t.C("rail.cell.solved"), 1.6f, true);
            return;
        }
        on.DrawRect(track, t.C("panel.border"), false, 1);
        if (cell.Level is { } level)
        {
            if (level > 0) on.DrawRect(new Rect2(track.Position, new Vector2(Math.Max(2, track.Size.X * (float)level), track.Size.Y)),
                t.C("rail.status." + (cell.Status == "permitted_residual" ? "permitted_residual" : "open")));
        }
        else for (float hx = track.Position.X; hx < track.End.X - 1; hx += 4)
            on.DrawLine(new Vector2(hx, track.End.Y), new Vector2(Math.Min(hx + 4, track.End.X), track.Position.Y), t.C("rail.status.unknown_frame"), 1);
    }

    // The same three shapes and roles as the top-bar readouts.
    private static void DrawLamp(CanvasItem on, TokenSet t, CompileLamp lamp)
    {
        Vector2 c = new(5, 5);
        const float r = 3;
        if (lamp == CompileLamp.NotCompiled) { on.DrawArc(c, r, 0, Mathf.Tau, 16, t.C("lamp.idle"), 1, true); return; }
        Color lit = t.C(lamp == CompileLamp.Clean ? "lamp.active" : "lamp.attention");
        on.DrawCircle(c, r * (lamp == CompileLamp.Clean ? 1 : .6f), lit);
        if (lamp == CompileLamp.Problems) on.DrawArc(c, r * 1.25f, 0, Mathf.Tau, 16, lit, 1, true);
    }
}

public sealed partial class DocumentBody : VBoxContainer
{
    // ADR-D03 D10 (ADR-D03.40): the import's confirm gate (ImportGateBar) is the body's first row, across the log's
    // pane. The host says when the import is asked (AskImport) and takes the answer (ImportAnswered: confirm or
    // cancel).
    private readonly ImportGateBar gate = new();
    // ADR-D03 D12 (ADR-D03.42): the result of comparing this log with the log shown beside it (LogCompareBox), the
    // body's second row. The host gives the result (Compare) and hears its Close (CompareClosed). A pane that is not
    // compared holds no block.
    private LogCompareBox? compare;
    // ADR-D03 D14 (ADR-D01.82): a checked log's view of its saved state, with the scrub over its history
    // (LogViewBox), a row above the log's details. The host gives the view (View). A pane whose log has no view
    // holds no block.
    private LogViewBox? view;
    // ADR-D03 D16 (ADR-D01.79, revision 6's R-3): the choice between the two versions of a document whose file
    // changed on disk since the exit (DiskChoiceBar), a row after the import's gate. It shows while the document
    // shown holds both versions, and the pane's text is then the version the document names (Document.Shown). The
    // host takes the word chosen (DiskChosen: show, keep or file).
    private readonly DiskChoiceBar disk = new();
    private readonly VBoxContainer details = new();
    // The outside review's U-3: the text wraps in the pane, so a log's one long line and a script's long lines are
    // read without a sideways scroll.
    private readonly TextEdit text = new() { Name = "DocumentText", Editable = false, SizeFlagsVertical = SizeFlags.ExpandFill, WrapMode = TextEdit.LineWrappingMode.Boundary };
    public event Action<string>? ImportAnswered;
    public bool ImportAsked => gate.Asked;
    public event Action? CompareClosed;
    public bool Compared => compare != null;
    public LogView? Viewing => view?.View;
    public event Action<string>? DiskChosen;
    public bool DiskOffered => disk.Offered;
    public string DiskLine => disk.Line;
    // The text the pane shows now.
    public string ShownText => text.Text;

    public DocumentBody()
    {
        Name = "DocumentBody";
        gate.Answered += word => Safe.Raise(ImportAnswered, word);
        AddChild(gate);
        disk.Chosen += word => Safe.Raise(DiskChosen, word);
        AddChild(disk);
        AddChild(details);
        AddChild(text);
    }

    public void AskImport(bool asked) => gate.Asked = asked;
    public void Compare(LogComparison? result)
    {
        if (result == null)
        {
            if (compare != null) { compare.Visible = false; compare.QueueFree(); compare = null; }
            return;
        }
        if (compare == null)
        {
            compare = new LogCompareBox();
            compare.Closed += () => Safe.Raise(CompareClosed);
            AddChild(compare); MoveChild(compare, gate.GetIndex() + 1);
        }
        compare.Show(result);
    }

    public void View(LogView? shown)
    {
        if (shown == null)
        {
            if (view != null) { view.Show(null); view.QueueFree(); view = null; }
            return;
        }
        if (view == null)
        {
            view = new LogViewBox();
            AddChild(view); MoveChild(view, details.GetIndex());
        }
        if (view.View != shown) view.Show(shown);
    }

    public void Show(Document document, IReadOnlyList<DocumentProblem> problems)
    {
        foreach (Node child in details.GetChildren()) { details.RemoveChild(child); child.QueueFree(); }
        var head = new HBoxContainer(); details.AddChild(head);
        head.AddChild(ChromeWidgets.Text(document.Kind.ToString(), "MicroLabel"));
        // A verified log's "saved" chip sits on the pane's head (ADR-D01.42), not in the body.
        if (document.ReadOnly) Line("read-only: " + document.Reason, "DimLabel");
        foreach (DocumentProblem problem in problems.Where(problem => problem.DocumentId == document.Id))
            Line(problem.Text, problem.Dimmed ? "DimLabel" : "");
        disk.Offer(document);
        if (text.Text != document.Shown) text.Text = document.Shown;
    }

    private void Line(string words, string variation)
    {
        Label label = ChromeWidgets.Text(words, variation);
        label.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        details.AddChild(label);
    }
}
