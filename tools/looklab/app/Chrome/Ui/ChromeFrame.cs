using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// A control that takes its own keys while it has focus (ADR-D02's cap map digits and the repair list's focused-list
// context): the chrome claims them, so no key both acts there and reaches the session.
public interface IOwnKeys { }

// A control that takes some keys while it has the focus and leaves every other one to the window. key: its name in the key map.
public interface IKeepsKeys { bool Keeps(string key); }
// K2 P7: a part's own list. It has the keyboard again after a rebuild of the window (PartKeep).
public interface IPartList : IKeepsKeys { }

public static class ChromeWidgets
{
    public static Label Text(string text, string variation = "", bool clip = false) =>
        clip ? Clipped(new Label(), text, variation) : new Label { Text = text, ThemeTypeVariation = variation, VerticalAlignment = VerticalAlignment.Center };

    // No text slot has a fixed width: a label that does not fit is shortened and keeps its full text on hover (ADR-D01.7).
    public static Label Clipped(Label label, string text, string variation)
    {
        label.Text = text; label.ThemeTypeVariation = variation; label.VerticalAlignment = VerticalAlignment.Center;
        label.ClipText = true; label.TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis; label.TooltipText = text; label.MouseFilter = Control.MouseFilterEnum.Pass; label.SizeFlagsHorizontal = Control.SizeFlags.ExpandFill;
        return label;
    }

    // A chip in a row that wraps: it takes the rest of its line, at least this width, and ends with "…" there. Its tooltip has the whole text.
    public static void Shorten(PanelContainer chip, int least)
    {
        Label words = chip.GetChild<Label>(0); words.ClipText = true; words.TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis;
        chip.CustomMinimumSize = new Vector2(least, 0); chip.SizeFlagsHorizontal = Control.SizeFlags.ExpandFill;
    }

    /// <summary>ADR-D03 A21 (ADR-D01.7; D03-P-13): the full text of a label or a button that is drawn shortened, or
    /// null: a control that is neither, a label that wraps, and one whose text fits the width it is drawn in.</summary>
    public static string? Shortened(Control? control)
    {
        if (control == null || !GodotObject.IsInstanceValid(control)) return null;
        switch (control)
        {
            case Label label when label.AutowrapMode == TextServer.AutowrapMode.Off && (label.ClipText || label.TextOverrunBehavior != TextServer.OverrunBehavior.NoTrimming):
                return FullText.Of(label.Text, TextWidth(label.GetThemeFont("font"), label.GetThemeFontSize("font_size"), label.Text),
                    label.Size.X - label.GetThemeStylebox("normal").GetMinimumSize().X);
            case Button button when button.ClipText || button.TextOverrunBehavior != TextServer.OverrunBehavior.NoTrimming:
                int most = button.GetThemeConstant("icon_max_width");
                float icon = button.Icon is { } drawn ? (most > 0 ? Math.Min(most, drawn.GetWidth()) : drawn.GetWidth()) + button.GetThemeConstant("h_separation") : 0;
                return FullText.Of(button.Text, TextWidth(button.GetThemeFont("font"), button.GetThemeFontSize("font_size"), button.Text),
                    button.Size.X - button.GetThemeStylebox("normal").GetMinimumSize().X - icon);
            default:
                return null;
        }
    }

    /// <summary>The width that a label's text needs on lines of its own.</summary>
    public static double Needed(Label label) => TextWidth(label.GetThemeFont("font"), label.GetThemeFontSize("font_size"), label.Text);

    private static float TextWidth(Font font, int size, string text) =>
        text.Split('\n').Max(line => font.GetStringSize(line, HorizontalAlignment.Left, -1, size).X);

    public static Button Tool(string text, string tooltip, bool toggle = false, string variation = "ToolButton") =>
        new() { Text = text, TooltipText = tooltip, ToggleMode = toggle, ThemeTypeVariation = variation, FocusMode = Control.FocusModeEnum.None };

    // The designed empty state of a view or panel (ADR-D01.6), drawn: its glyph dimmed, at most six words, and
    // the key that fills it as a key cap.
    public static Control Empty(string glyph, string words, string? key = null)
    {
        var centre = new CenterContainer { SizeFlagsVertical = Control.SizeFlags.ExpandFill, SizeFlagsHorizontal = Control.SizeFlags.ExpandFill };
        var column = new VBoxContainer { Name = "EmptyState" }; centre.AddChild(column);
        var mark = Text("", "DimLabel"); mark.HorizontalAlignment = HorizontalAlignment.Center; ChromeIcons.Apply(mark, glyph, ChromeIcons.EmptySize); column.AddChild(mark);
        var row = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.Center }; column.AddChild(row);
        row.AddChild(Text(words, "MicroLabel"));
        if (!string.IsNullOrEmpty(key)) row.AddChild(KeyCap(key));
        return centre;
    }

    // A key, drawn as a key cap.
    public static Control KeyCap(string key)
    {
        var cap = new PanelContainer { ThemeTypeVariation = "KeyCap", MouseFilter = Control.MouseFilterEnum.Ignore };
        cap.AddChild(Text(key, "KeyCapLabel"));
        return cap;
    }

    public static void Detach(Node? node) { if (node != null && GodotObject.IsInstanceValid(node)) node.GetParent()?.RemoveChild(node); }
}

// A panel of a side dock that can stand in a dock narrower than its contents' least width.
public interface INarrow { void Narrow(bool on); }

// One main view in its frame: the surface, the marks drawn over it by the host, and its own status line (ADR-D01.45).
public sealed partial class ViewFrame : PanelContainer
{
    public string ViewName { get; }
    public Control Slot { get; } = new() { ClipContents = true, SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill, MouseFilter = MouseFilterEnum.Pass };
    // The place of the opening and of what stands round it (ChromeFrame.RoundView).
    internal RoundPlace Place { get; }
    public HBoxContainer Marks { get; } = new() { MouseFilter = MouseFilterEnum.Ignore };
    // A view's readout rows: the footer's full width, above its name line, each row wrapping by whole readouts.
    public VBoxContainer Readouts { get; } = new() { Name = "Readouts", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    public Label Status { get; } = Named(ChromeWidgets.Text("", "DimLabel", true), "Status");
    // ADR-D03 C23 (ADR-D01.45; D03-F-02): the view's gestures, each an icon with its words, on a row of their own
    // under the status line. The row wraps by whole gestures, and it is not there while the view has no gesture.
    public HFlowContainer Gestures { get; } = new() { Name = "GestureRow", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private static Label Named(Label label, string name) { label.Name = name; return label; }
    // The footer's tools and readouts wrap onto a second line rather than widen the frame past the window.
    public HFlowContainer Tools { get; } = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsStretchRatio = 4, Alignment = FlowContainer.AlignmentMode.End };
    public bool Focused { get; private set; }
    // With labels off a mark is its glyph alone; its words stay in the tooltip.
    public bool ShowLabels { get; set; } = true;
    // An open view frame draws its border only: the host's picture lies beneath the window.
    public bool Open { get; set; }
    // K0: in a style with floor plans the view is its opening and nothing else, exactly as large as its seat; what the footer says is a part.
    private bool bare;
    public bool Bare
    {
        get => bare;
        set
        {
            if (bare == value) return;
            bare = value; footerBox.Visible = !value; CustomMinimumSize = new Vector2(value ? 0 : FrameFit.MinViewWidth, 0); Slot.CustomMinimumSize = new Vector2(0, value ? 0 : FrameFit.MinSlotHeight);
            if (value) AddThemeStyleboxOverride("panel", new StyleBoxEmpty()); else RemoveThemeStyleboxOverride("panel");
        }
    }
    private readonly TokenSet tokens;

    public ViewFrame(string name, TokenSet tokens)
    {
        this.tokens = tokens;
        ViewName = name; Name = name + "Frame"; ThemeTypeVariation = "ViewFrame";
        SizeFlagsHorizontal = SizeFlags.ExpandFill; SizeFlagsVertical = SizeFlags.ExpandFill;
        // D02-CU-05/06: the view keeps a visible opening and a least width; its footer scrolls inside it when the
        // window is too small for every readout, rather than widen or lengthen the frame.
        CustomMinimumSize = new Vector2(FrameFit.MinViewWidth, 0);
        Slot.CustomMinimumSize = new Vector2(0, FrameFit.MinSlotHeight);
        var column = new FitColumn { Name = "ViewColumn" }; AddChild(column);
        Place = new RoundPlace(Slot); column.Add(Place, main: true);
        var line = new PanelContainer { ThemeTypeVariation = "BarBottom", CustomMinimumSize = new Vector2(0, tokens.Px("status.height")) };
        var footer = new FitScroll(line, "FooterScroll", tokens.Px("status.height"));
        footerBox = footer;
        column.Add(footer, footer.NaturalHeight, lines: footer.LineEnds);
        var lines = new VBoxContainer(); lines.AddThemeConstantOverride("separation", 0); line.AddChild(lines);
        Readouts.AddThemeConstantOverride("separation", 0); lines.AddChild(Readouts);
        // ADR-D03 C6 (D03-G-03): the status line has the footer's whole width on a row of its own and wraps rather than
        // shortens (the art probe saw "nothing h..." beside the tools); its full line stays its tooltip.
        Status.ClipText = false; Status.TextOverrunBehavior = TextServer.OverrunBehavior.NoTrimming;
        Status.AutowrapMode = TextServer.AutowrapMode.WordSmart; Status.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        var statusRow = new MarginContainer { Name = "StatusRow" }; statusRow.AddThemeConstantOverride("margin_left", tokens.Px("space.2"));
        statusRow.AddChild(Status); lines.AddChild(statusRow);
        var gestureRow = new MarginContainer { Name = "GestureMargin", Visible = false }; gestureRow.AddThemeConstantOverride("margin_left", tokens.Px("space.2"));
        Gestures.AddThemeConstantOverride("h_separation", tokens.Px("space.3")); Gestures.AddThemeConstantOverride("v_separation", 0);
        gestureRow.AddChild(Gestures); lines.AddChild(gestureRow);
        var row = new HBoxContainer(); lines.AddChild(row);
        var pad = new Control { CustomMinimumSize = new Vector2(tokens.Px("space.2"), 0) }; row.AddChild(pad);
        row.AddChild(ChromeWidgets.Text(name, "AccentLabel")); row.AddChild(Tools); Tools.AddChild(more);
        more.Pressed += () => { if (!Unfolded.Remove(name)) Unfolded.Add(name); Fold(); };
        Readouts.ChildEnteredTree += part => { if (part is IFolds) { parts++; Fold(); } };
        Readouts.ChildExitingTree += part => { if (part is IFolds) { parts--; Fold(); } };
        Resized += Fold;
        Covered = 0; Marks.AddThemeConstantOverride("separation", tokens.Px("space.2"));
    }

    // How much of the slot's top edge the band of special states covers now: the marks, of which some take a press, stand below it.
    private int covered;
    public int Covered { get => covered; set { covered = value; Marks.Position = new Vector2(tokens.Px("space.3"), tokens.Px("space.3") + value); } }

    // K2: in a low view the lines of numbers are one line, and the picture and an open list have the rest. A press among the
    // view's tools, which wrap with it, shows every line until the next press; the views that a solver unfolded stay so when the frame is built anew.
    public HashSet<string> Unfolded { get; init; } = new();
    private readonly Button more = Numbers(ChromeWidgets.Tool("", ""));
    private static Button Numbers(Button button) { button.Name = "MoreNumbers"; button.Visible = false; return button; }
    private int parts;
    private void Fold()
    {
        bool low = FrameFit.Folds((int)Size.Y), fold = low && !Unfolded.Contains(ViewName);
        foreach (Node part in Readouts.GetChildren()) if (part is IFolds folds) folds.Fold(fold);
        if (more.Visible != (low && parts > 0)) more.Visible = low && parts > 0;
        if (Gestures.Visible == (fold && parts > 0)) Gestures.Visible = !(fold && parts > 0);
        (more.Text, more.TooltipText) = fold ? ("more", "Show every line of " + ViewName + ": its numbers and what the mouse does") : ("less", "Fold the lines of " + ViewName + " to one");
    }

    // What the view shows: its picture, or what has a picture of the core in it.
    public Control? Content { get; private set; }
    public void SetContent(Control content)
    {
        ChromeWidgets.Detach(content); ChromeWidgets.Detach(Marks); Content = content;
        Slot.AddChild(content); content.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        Slot.AddChild(Marks);
    }

    // Hovered element, then set and effective values; the full line stays on hover of the line itself. The gestures
    // are written as "what the hand does: what it does" and shown on their own row (C23).
    public void SetStatus(string? hovered, IReadOnlyList<string> gestures, string? values) => SetStatus(hovered, ViewGestures.Of(gestures), values);

    public void SetStatus(string? hovered, IReadOnlyList<ViewGesture> gestures, string? values)
    {
        bool same = status.Gestures.SequenceEqual(gestures);
        status = (hovered, gestures, values);
        if (!same) ShowGestures();
        RefreshStatus();
    }

    // C23: the row's gestures, from the first, under the line's cap; each is the icon of what the hand does and the
    // gesture's words. Without a drawing the words stand alone, since they name the gesture already. Every gesture,
    // the ones the cap leaves out too, is in the row's tooltip.
    private void ShowGestures()
    {
        foreach (Node chip in Gestures.GetChildren()) { Gestures.RemoveChild(chip); chip.QueueFree(); }
        int kept = ViewGestures.Kept(status.Gestures);
        foreach (ViewGesture gesture in status.Gestures.Take(kept))
        {
            var chip = new HBoxContainer { MouseFilter = MouseFilterEnum.Ignore }; chip.AddThemeConstantOverride("separation", tokens.Px("space.1"));
            if (ChromeIcons.Drawn(gesture.Icon)) { Label icon = ChromeWidgets.Text("", "DimLabel"); ChromeIcons.Apply(icon, gesture.Icon, tokens.Px("icon.small")); chip.AddChild(icon); }
            Label words = ChromeWidgets.Text(gesture.Words, "DimLabel"); words.SetMeta("gesture", gesture.Icon); chip.AddChild(words);
            Gestures.AddChild(chip);
        }
        Gestures.TooltipText = ViewGestures.Line(status.Gestures);
        if (Gestures.GetParent() is Control row) row.Visible = kept > 0;
    }

    /// <summary>What the host last set: its word for the view, the view's gestures and its values.</summary>
    public (string? Host, IReadOnlyList<ViewGesture> Gestures, string? Values) StatusSet => status;

    /// <summary>The gestures the row shows now, as (icon, words), in order.</summary>
    public IReadOnlyList<ViewGesture> GesturesShown => Gestures.GetChildren().OfType<HBoxContainer>()
        .Select(chip => chip.GetChildren().OfType<Label>().Last()).Select(words => new ViewGesture(words.GetMeta("gesture").AsString(), words.Text)).ToArray();

    // ADR-D03 C5 (D03-F-02 part): the element under the pointer, named for the status line's head when the host gives
    // the view no word of its own; the line is composed again when it changes.
    public Func<string?>? Hovered { get; set; }
    private (string? Host, IReadOnlyList<ViewGesture> Gestures, string? Values) status = (null, Array.Empty<ViewGesture>(), null);

    public void RefreshStatus()
    {
        string? head = StatusLine.Hovered(status.Host, Hovered?.Invoke());
        // ADR-D03.19: the present pick layer is named after the hovered element. C23: the gestures have their own row.
        IReadOnlyList<string> named = pickLayer == null ? Array.Empty<string>() : new[] { pickLayer };
        Status.Text = FullText.Line(keyNote, fullText, StatusLine.Compose(head, named, status.Values));
        Status.TooltipText = FullText.Line(keyNote, fullText, StatusLine.Compose(head, named, status.Values, 4096));
    }

    // ADR-D03.19 (C12): the pick layer's mark in the slot pick.layer, and the layer named on the status line. A change
    // of the layer replaces the slot's mark in place, once; with the same layer shown nothing changes. After the host
    // cleared the marks, the mark is added again. The status line names the layer where the host asks for it: the
    // shell does. Look Lab's own host shows the mark alone, as it did, so its screens keep their words (the A5
    // sweep's word limits).
    public void ShowPickLayer(FocusLayers layers, bool named = false)
    {
        ViewMark mark = PickLayer.Mark(layers);
        int at = added.FindIndex(shown => IsInstanceValid(shown.Chip) && shown.Chip.HasMeta("slot") && shown.Chip.GetMeta("slot").AsString() == PickLayer.Slot);
        if (at < 0) AddMark(mark.Glyph, mark.Words, mark.Colour, mark.Tooltip).SetMeta("slot", PickLayer.Slot);
        else if (added[at].Mark != mark)
        {
            ReplaceMarks(added[at].Mark.Glyph, mark);
            added.First(shown => shown.Mark == mark).Chip.SetMeta("slot", PickLayer.Slot);
        }
        string? words = named ? PickLayer.Status(layers) : null;
        if (pickLayer != words) { pickLayer = words; RefreshStatus(); }
    }
    // K2 P2: the view shows no pick layer any more (the session changed to the jumbled puzzle, which draws none).
    public void DropPickLayer()
    {
        int at = added.FindIndex(shown => IsInstanceValid(shown.Chip) && shown.Chip.HasMeta("slot") && shown.Chip.GetMeta("slot").AsString() == PickLayer.Slot);
        if (at >= 0) ReplaceMarks(added[at].Mark.Glyph, null);
        if (pickLayer != null) { pickLayer = null; RefreshStatus(); }
    }
    public string? PickLayerWords => pickLayer;
    private string? pickLayer;

    // ADR-D03 A10 (ADR-D03.43): the notice of the key last routed to this view takes the status line's place until the
    // frame's notice clears; null shows the status line again.
    public string? KeyNote { get => keyNote; set { if (keyNote == value) return; keyNote = value; RefreshStatus(); } }
    private string? keyNote;

    // ADR-D03 A21 (ADR-D01.7; D03-P-13): the full text of the shortened label under the pointer takes the status
    // line's place while the pointer is on it; a key's notice comes first. Null shows the status line again.
    public string? FullLabel { get => fullText; set { if (fullText == value) return; fullText = value; RefreshStatus(); } }
    private string? fullText;

    // ADR-D03 D6 (ADR-D03.36): the footer's rectangle on screen: where the command bar opens, in the status line's place.
    public Rect2 FooterRect => footerBox.GetGlobalRect();
    private readonly Control footerBox;

    // ADR-D03 C24 (ADR-D01.41; D03-C-04): a mark that takes a click. The frame says which glyphs' marks do (none
    // until a host asks, ChromeFrame.PressMarks) and hears the press. Such a mark stops the pointer, so a click on it
    // is not the view's; it shows the pointing hand, and it has a name a window script finds it by.
    public Func<string, bool>? Presses { get; set; }
    public event Action<ViewMark>? MarkPressed;
    public static string MarkName(string view, string glyph) => view + "Mark_" + glyph.Replace('.', '_');

    private void Wire(PanelContainer chip, ViewMark mark)
    {
        if (Presses?.Invoke(mark.Glyph) != true) return;
        chip.Name = MarkName(ViewName, mark.Glyph);
        chip.MouseFilter = MouseFilterEnum.Stop; chip.MouseDefaultCursorShape = CursorShape.PointingHand;
        chip.GuiInput += input =>
        {
            if (input is not InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) return;
            chip.AcceptEvent(); Safe.Raise(MarkPressed, mark);
        };
    }

    // A mark on the view frame: a state role in its colour with its cue as a glyph and a word, never colour alone.
    public Control AddMark(string glyph, string text, string colourToken, string tooltip)
    {
        PanelContainer chip = MarkChip(tokens, ShowLabels, new ViewMark(glyph, text, colourToken, tooltip));
        Wire(chip, new ViewMark(glyph, text, colourToken, tooltip));
        Marks.AddChild(chip);
        added.Add((chip, new ViewMark(glyph, text, colourToken, tooltip)));
        Safe.Raise(MarksChanged);
        return chip;
    }

    // The one mark control: a view frame's marks and a free pane's head (ADR-D03 C4) draw a mark with it.
    public static PanelContainer MarkChip(TokenSet tokens, bool labels, ViewMark mark)
    {
        var chip = new PanelContainer { ThemeTypeVariation = "ViewMark", TooltipText = mark.Tooltip, MouseFilter = MouseFilterEnum.Pass }; if (mark.Colour == "state.preview") ControlStates.Tell(chip, PartStates.Waiting);
        var row = new HBoxContainer(); chip.AddChild(row);
        Label glyph = ChromeWidgets.Text(mark.Glyph, "MicroLabel"); ChromeIcons.Apply(glyph, mark.Glyph, tokens.Px("icon.small")); glyph.AddThemeColorOverride("font_color", tokens.C(mark.Colour)); row.AddChild(glyph);
        if (labels) row.AddChild(ChromeWidgets.Text(mark.Words, "MicroLabel")); else chip.TooltipText = mark.Words + ": " + mark.Tooltip;
        return chip;
    }

    public void ClearMarks()
    {
        foreach (Node child in Marks.GetChildren()) { Marks.RemoveChild(child); child.QueueFree(); }
        added.Clear();
        Safe.Raise(MarksChanged);
    }

    // ADR-D03 C7: replaces the first mark with this glyph by the given mark at the same place (or removes it), and
    // drops any further mark with the glyph; answers whether the frame showed one.
    public bool ReplaceMarks(string glyph, ViewMark? with)
    {
        int at = added.FindIndex(shown => shown.Mark.Glyph == glyph && IsInstanceValid(shown.Chip));
        if (at < 0) return false;
        int place = added[at].Chip.GetIndex();
        foreach (var (chip, _) in added.Where(shown => shown.Mark.Glyph == glyph && IsInstanceValid(shown.Chip)).ToArray())
        {
            Marks.RemoveChild(chip); chip.QueueFree();
        }
        added.RemoveAll(shown => shown.Mark.Glyph == glyph);
        if (with != null)
        {
            PanelContainer chip = MarkChip(tokens, ShowLabels, with);
            Wire(chip, with);
            Marks.AddChild(chip); Marks.MoveChild(chip, Math.Min(place, Marks.GetChildCount() - 1));
            added.Insert(Math.Min(at, added.Count), (chip, with));
        }
        Safe.Raise(MarksChanged);
        return true;
    }

    // ADR-D03 C4: the marks this frame shows now, each with its chip (whose "slot" meta the host may set after adding).
    private readonly List<(Control Chip, ViewMark Mark)> added = new();
    public IReadOnlyList<(Control Chip, ViewMark Mark)> Shown => added;
    // Raised when a mark is added or the marks are cleared.
    public event Action? MarksChanged;

    // The visible focus indicator: the keys go to the view that was chosen, and it has the thick frame (ADR-D01.19, Q2.2).
    public void SetFocused(bool on) { Focused = on; ThemeTypeVariation = (Open ? "ViewFrameOpen" : "ViewFrame") + (on ? "Focus" : ""); (ring ??= PaneRing.Over(this, tokens)).On = on; }
    private PaneRing? ring; private bool outside;
    // The style draws the ring beside the view and not in it.
    public bool RingedOutside { get => outside; set { if (outside == value) return; outside = value; ring?.QueueRedraw(); } }
}

// The fixed frame (ADR-D01.36): top bar, three docks that each show one panel at a time, and a centre pane group
// around the locked Global and Local pair. Look Lab and the product shell fill it with their own views and panels.
public sealed partial class ChromeFrame : Control
{
    private sealed record DockPanel(DockSide Side, string Id, string Title, string Glyph, PanelStateBox Content, bool Draws);
    private sealed record Pane(string Id, string Title, Control Content, ViewBinding? Binding, Func<IEnumerable<Rect2>>? Openings, Func<bool>? Filled = null);

    public FrameModel Model { get; } = new();
    public TokenSet Tokens { get; private set; }
    public WorkspaceSet Workspaces { get; private set; }
    // The layouts that the frame was made with: the program's own, whatever the solver's file adds to them later.
    private readonly WorkspaceSet shipped;
    public string Workspace { get; private set; }
    public HBoxContainer BarTools { get; } = new();
    public Label Health { get; } = ChromeWidgets.Text("", "DimLabel");
    public ViewFrame Global { get; private set; } = null!;
    public ViewFrame Local { get; private set; } = null!;
    // ADR-D03 C24: the glyphs of the main views' marks that take a click (none until a host names one), and the
    // press: the view's name and the mark.
    public ISet<string> PressMarks { get; } = new HashSet<string>(StringComparer.Ordinal);
    public event Action<string, ViewMark>? MarkPressed;
    public Label Notice { get; private set; } = null!;
    public event Action? Rebuilt;
    public event Action<string>? WorkspaceSelected;
    private readonly List<DockPanel> dockPanels = new();
    private readonly Dictionary<string, Pane> panes = new(StringComparer.Ordinal);
    private Control? globalContent, localContent;
    private Control? root;
    private bool dirty;
    private string baseline = "";
    private double noticeLeft;
    private string? message; private bool messageWarns;
    // In-window overlays (palette, shortcut sheet, radial menus) live above the frame and survive its rebuilds.
    public Control Overlays { get; } = new() { Name = "Overlays", MouseFilter = MouseFilterEnum.Ignore };
    // The state of each dock panel: empty, loading, error, stale or busy (ADR-D01.33).
    public PanelStates PanelStates { get; } = new();
    private MotionTable? motions;
    public MotionTable? Motions { get => motions; set { motions = value; if (IsInsideTree()) Dress(); } }
    private readonly Dictionary<DockSide, string?> openDocks = new();
    private bool lastKey;
    private Keymap? keys;
    public Keymap? Keys { get => keys; set { keys = value; newcomer = dirty = true; } }
    public ChromeOverlay? OpenOverlay => Overlays.GetChildren().OfType<ChromeOverlay>().LastOrDefault(o => o.IsOpen);
    private Vector2 Inside(Vector2 window) => GetCanvasTransform().AffineInverse() * window;
    // The commands that still act while an overlay is open; every other key waits until it is closed.
    public ISet<string> OverlayCommands { get; } = new HashSet<string>(StringComparer.Ordinal);
    private string Hint(string tooltip, string command, string? argument) =>
        (keys?.KeysFor(command, argument) ?? (Rooms.Older(command, argument) ? keys?.KeysFor(Rooms.Row, argument) : null)) is { Length: > 0 } bound ? $"{tooltip} ({bound})" : tooltip;
    public event Action<Binding>? KeyCommand;
    // A row the frame's own controls carry out through the host's registry (the layout reset: workspace.reset), so the
    // row's unavailable reason and echo apply; with no listener the frame carries it out itself.
    public event Action<string, string?>? RowCommand;
    public void RunRow(string row, string? argument = null) => Safe.Raise(RowCommand, row, argument);
    // Contexts the host adds in front of the view contexts, such as "preview" while a preview waits.
    public Func<IEnumerable<string>>? Contexts { get; set; }
    private Control? strip, topStrip;
    // Labels are off by default (ADR-D01.44): marks show icons, and every word stays in a tooltip. Q3.1: the switch in the bar is the
    // setting "Names of buttons": always, or what that was before.
    private bool labels; private string unlabelled = ButtonNames.Word(ButtonNameMode.UntilKnown);
    public bool Labels { get => labels; set { if (labels != value) Tokens.ButtonNames.SetMode(value ? ButtonNames.Word(ButtonNameMode.Always) : unlabelled); } }
    private void FollowNames()
    {
        if (!IsInstanceValid(this)) return;
        bool always = Tokens.ButtonNames.Mode == ButtonNameMode.Always; if (!always) unlabelled = ButtonNames.Word(Tokens.ButtonNames.Mode);
        if (labels != always) { labels = always; newcomer = dirty = true; NoteLayoutChange(); Safe.Raise(LabelsChanged); }
    }
    public event Action? LabelsChanged;
    private readonly Dictionary<string, (string Text, string Colour, string Tip)> badges = new(StringComparer.Ordinal);
    // A count on a dock panel's button, shown while the panel is collapsed too (ADR-D01.27).
    public void SetBadge(string panel, string? text, string colourToken = "text.dim", string tooltip = "")
    {
        bool had = badges.ContainsKey(panel);
        if (text == null ? !badges.Remove(panel) : had && badges[panel] == (text, colourToken, tooltip)) return;
        if (text != null) badges[panel] = (text, colourToken, tooltip);
        // A badge that only changes its words is written in place: a count that changes often (the error lamp's
        // Problems count) must not lay the frame out again, or each failure that the new layout causes feeds the next.
        if (text != null && had && !dirty)
        {
            var live = badgeLabels.Where(label => IsInstanceValid(label) && label.IsInsideTree() && label.GetMeta("badge").AsString() == panel).ToList();
            if (live.Count > 0)
            {
                foreach (Label label in live) { label.Text = text; label.AddThemeColorOverride("font_color", Tokens.C(colourToken)); label.TooltipText = tooltip; }
                return;
            }
        }
        dirty = true;
    }
    public string? Badge(string panel) => badges.TryGetValue(panel, out var badge) ? badge.Text : null;
    // The badge labels of the current build, so a badge's words change in place.
    private readonly List<Label> badgeLabels = new();
    private Label BadgeLabel(string panel)
    {
        (string text, string colour, string tip) = badges[panel];
        Label label = ChromeWidgets.Text(text, "MicroLabel"); label.AddThemeColorOverride("font_color", Tokens.C(colour)); label.TooltipText = tip; label.SetMeta("badge", panel);
        badgeLabels.Add(label);
        return label;
    }
    // One thin strip at the top edge of the views: the inspector's first tier (ADR-D01.22).
    private int alerts; private string alertTip = "";
    public int Alerts => alerts;
    public event Action? AlertPressed;
    // The error lamp of the top bar: how many failures the host has counted, and what the first one was.
    public void SetAlert(int count, string tooltip) { if (count == alerts && tooltip == alertTip) return; alerts = count; alertTip = tooltip; dirty = true; }
    public void SetTopStrip(Control control) { topStrip = control; dirty = true; }
    private Control? documentRow;
    public void SetDocumentRow(Control? control) { ChromeWidgets.Detach(documentRow); documentRow = control; dirty = true; }
    // One slim strip under the views and above the bottom dock: the commit bar (ADR-D01.11).
    public void SetStrip(Control control) { strip = control; dirty = true; }
    // One control on the shared edge of the locked pair: the relationship strip (ADR-D01.62). It adds no dock.
    public void SetSeam(Control? control)
    {
        if (control is RelationStrip) HelpTopics.Mark(control, "relationship-strip");
        seam = control; dirty = true;
    }
    private Control? seam;
    // One control along the head of the locked pair, over both views: the orbit rail (ADR-D01.64). It adds no dock.
    public void SetPairHead(Control? control) { pairHead = control; dirty = true; }
    private Control? pairHead;
    // Whether Global and Local sit side by side, so the seam runs down.
    public bool PairSideBySide => Model.PairArrangement == "side";
    // Replaces the content of a dock panel or of a pane, keeping its place.
    public void SetContent(string id, Control content)
    {
        content.SizeFlagsVertical = SizeFlags.ExpandFill; content.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        int at = dockPanels.FindIndex(p => p.Id == id); Control old;
        // K0: what a package brought is not put away for anything that is no part.
        if (brought.TryGetValue(id, out IPartControl? stands) && content != stands.Body && content != leaving.GetValueOrDefault(stands.Id)) throw new ArgumentException(stands.Id + " is a part of the window already");
        if (at >= 0) { old = dockPanels[at].Content; dockPanels[at] = dockPanels[at] with { Content = new PanelStateBox(id, content, PanelStates, () => Tokens) }; }
        else if (panes.TryGetValue(id, out Pane? pane)) { old = pane.Content; panes[id] = pane with { Content = content }; }
        else throw new ArgumentException("no panel or pane is named " + id);
        ChromeWidgets.Detach(old); old.QueueFree(); dirty = true;
    }

    public ChromeFrame(TokenSet tokens, WorkspaceSet workspaces)
    {
        Tokens = tokens; Workspaces = shipped = workspaces; Workspace = workspaces.Order[0]; tokens.ButtonNames.Changed += FollowNames; FollowNames();
        Name = "ChromeFrame";
        SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        Model.Changed += () =>
        {
            // Only a new refusal starts its clock. The model keeps the reason until the next accepted change.
            if (Model.Refusal != null) { noticeLeft = 6; message = null; ClearKeyNote(); }
            FollowDocks(); dirty = true; NoteLayoutChange();
        };
        States.Changed += () => { ShowStates(); LookAtKeys(); };
        Model.Pinned = id => Sizes.Pinned(Workspace, id); Model.Gone = pane => Parts.Gone.ContainsKey(pane) && !panes.ContainsKey(pane);
        // What the keys do changes when something opens over the frame and when it closes, by whatever way.
        Overlays.ChildEnteredTree += node => { if (node is ChromeOverlay lies) { lies.VisibilityChanged += LookAtKeys; lies.Clock = () => Plays; } };
        Overlays.ChildExitingTree += node => { if (node is ChromeOverlay lies) lies.VisibilityChanged -= LookAtKeys; };
        choice.Changed += ShowChoice;
        // ADR-D03.10: with two axes a change of a panel's activity shows on its tab at once; a frame that waits to be
        // laid out shows it then.
        PanelStates.Changed += () => { if (PanelStates.TwoAxes && !dirty && IsInstanceValid(this)) ShowActivity(); };
        Build();
        AddChild(Overlays); Overlays.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        AddChild(noticeCard); noticeTip.AddChild(noticeWhole); AddChild(noticeTip);
        AddChild(new NumberKeeper(), false, InternalMode.Back);
    }

    public void SetMainViews(Control global, Control local) { globalContent = global; localContent = local; Build(); }

    // `draws`: the panel holds a script's or the program's drawing, so it has more width than one of words (FrameFit.SidePanelOf).
    public void AddDockPanel(DockSide side, string id, string title, string glyph, Control content, bool draws = false)
    {
        Model.AddDockPanel(side, id);
        content.SizeFlagsVertical = SizeFlags.ExpandFill; content.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        dockPanels.Add(new DockPanel(side, id, title, glyph, new PanelStateBox(id, content, PanelStates, () => Tokens), draws)); dirty = true;
    }

    public IReadOnlyList<string> PaneIds => panes.Keys.ToArray();

    // A free view passes its source (ADR-D01.42), named on the binding chip in its head; a pane that is no view of a
    // state (the editor, Learn, the gallery) passes none.
    // `filled`: whether a pane that draws with the core has something to draw now.
    public void AddPane(string id, string title, Control content, ViewBinding? binding = null, Func<IEnumerable<Rect2>>? openings = null, Func<bool>? filled = null)
    {
        content.SizeFlagsVertical = SizeFlags.ExpandFill; content.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        panes[id] = new Pane(id, title, content, binding, openings, filled); paneTitles[id] = title; dirty = true;
        // P selects a phase without moving focus or emitting Toggled. Watch its drawn selection once on the
        // persistent column, so rebuilding the pane adds no handlers and a wheel scroll stays where it was left.
        if (id == "steps")
            foreach (Button head in content.FindChildren("Choose", "Button", true, false).OfType<Button>())
            {
                bool selected = head.ButtonPressed;
                head.Draw += () =>
                {
                    if (head.ButtonPressed == selected) return;
                    selected = head.ButtonPressed;
                    if (selected) InSight.Bring(head, head);
                };
            }
    }

    // The outside review's U-9, U-19 and T-19 (8 December 2026): a layout can name a pane the frame does not hold.
    // Its tab, its close button and its body name it in words and never by its id: the title it had while it was
    // held, else the id's own words.
    private readonly Dictionary<string, string> paneTitles = new(StringComparer.Ordinal);
    public const string PaneNotOpen = " is not open: close this tab, or open it again";
    public string PaneName(string id)
    {
        if (panes.TryGetValue(id, out Pane? pane)) return pane.Title;
        if (paneTitles.TryGetValue(id, out string? title)) return title;
        string words = id.Replace('.', ' ').Replace('_', ' ').Replace('-', ' ').Trim();
        return words.Length == 0 ? "Pane" : char.ToUpperInvariant(words[0]) + words.Substring(1);
    }

    public void RemovePane(string id)
    {
        if (!panes.Remove(id, out Pane? pane)) return;
        ChromeWidgets.Detach(pane.Content);
        if (Model.IsOpen(id)) Model.Itself(() => Model.Close(id));
        dirty = true;
    }

    internal IEnumerable<Rect2> FreeOpenings => panes.Values.Where(p => !shut.Contains(p.Id)).SelectMany(p => Shown(p, p.Openings?.Invoke() ?? Array.Empty<Rect2>()));

    // D02-CU-05/06: each shown pane's scroll, so the ground opens only where the pane is on screen.
    private readonly Dictionary<string, ScrollContainer> paneScrolls = new(StringComparer.Ordinal);

    private IEnumerable<Rect2> Shown(Pane pane, IEnumerable<Rect2> openings)
    {
        if (!paneScrolls.TryGetValue(pane.Id, out ScrollContainer? scroll) || !IsInstanceValid(scroll) || !scroll.IsVisibleInTree())
        {
            foreach (Rect2 open in openings) yield return open;
            yield break;
        }
        Rect2 shown = scroll.GetGlobalRect();
        var visible = new PaneRect((int)Math.Floor(shown.Position.X), (int)Math.Floor(shown.Position.Y), (int)Math.Floor(shown.Size.X), (int)Math.Floor(shown.Size.Y));
        foreach (Rect2 open in openings)
        {
            var rect = new PaneRect((int)Math.Round(open.Position.X), (int)Math.Round(open.Position.Y), (int)Math.Floor(open.Size.X), (int)Math.Floor(open.Size.Y));
            if (FrameFit.Clip(rect, visible) is { } clipped) yield return new Rect2(clipped.X, clipped.Y, clipped.Width, clipped.Height);
        }
    }

    public ViewBinding? BindingOf(string id) => panes.TryGetValue(id, out Pane? pane) ? pane.Binding : null;
    // A pane's content by the pane's id, whether or not the shown layout holds it. A pane outside the layout is out of
    // the scene tree, so a host that needs one asks here and does not search the tree (ADR-D03 E2: the Learn rows).
    public Control? PaneContent(string id) => panes.TryGetValue(id, out Pane? pane) ? pane.Content : null;

    // A free view's source changes (a preview becomes a history position, a log verifies): its chip follows.
    public void Bind(string id, ViewBinding? binding)
    {
        if (!panes.TryGetValue(id, out Pane? pane)) throw new ArgumentException("no pane is named " + id);
        if (pane.Binding == binding) return;
        panes[id] = pane with { Binding = binding }; dirty = true;
    }

    // A new token set. Sizes and faces need the frame rebuilt; a colour change only needs the theme, so a knob
    // can be dragged without the control under the pointer being replaced.
    public void ApplyTokens(TokenSet tokens, bool rebuild = true)
    {
        if (!ReferenceEquals(tokens.ButtonNames, Tokens.ButtonNames)) { Tokens.ButtonNames.Changed -= FollowNames; tokens.ButtonNames.Changed += FollowNames; }
        if (tokens.Density != Tokens.Density) NoteLayoutChange();
        Tokens = tokens; if (IsInsideTree()) Dress();
        FollowNames();
        if (rebuild) { Build(); return; }
        Themed(); Notice.AddThemeColorOverride("font_color", NoticeInk); SeatNotice();
        Safe.Raise(Recoloured);
    }
    public event Action? Recoloured;
    // A layout with other tokens, or in another style, just before Rebuilt. A part has its controls through a layout, so whoever only draws in the
    // tokens listens by OnLook and makes nothing anew for a room, a drawer or a tab. Who comes hears the next layout.
    public event Action? Redressed;
    public void OnLook(Action draw) { Redressed += draw; Recoloured += draw; newcomer = true; dirty = true; }
    public void OffLook(Action draw) { Redressed -= draw; Recoloured -= draw; }
    private bool newcomer;
    // A theme that is put tells every control of the window that it changed, and each measures its words again. So it is put for another look alone.
    private readonly MadeFor themed = new();
    private bool Themed()
    {
        IPartStyle? style = PartStyles.Stands ? PartStyles.Now : null;
        if (themed.Stays(Tokens, style)) return false;
        // With another theme each text is shaped again: what nobody sees leaves the window first, and comes back when it is asked for.
        EmptySeats();
        Theme = ChromeTheme.Build(Tokens); return true;
    }

    // ADR-D03 C19 (ADR-D03.4, .5): what a layout keeps, for a host that gives the frame a LayoutKeeps (the shell with
    // D02 on). Each layout then keeps its working arrangement while another is shown, only "Save as" writes the user's
    // store, only "Reset" restores a layout's own arrangement, and a session's layout takes effect once with one
    // notice. Without it a layout is its preset each time it is selected, as it always was.
    private LayoutKeeps? keeps;
    public LayoutKeeps? Keeps
    {
        get => keeps;
        set { if (keeps != null) keeps.Changed -= KeepsChanged; keeps = value; if (keeps != null) keeps.Changed += KeepsChanged; dirty = true; }
    }
    // The saved layouts changed, or the prepared one. A sheet shows the preview that is held and no other: whoever ends or
    // replaces it, its sheet closes.
    private void KeepsChanged()
    {
        dirty = true;
        if (PreviewSheet is { IsOpen: true } sheet && !ReferenceEquals(sheet.Preview, previews?.Current)) sheet.Close();
    }
    // Whether the frame stands in a layout yet (it is made with the first preset's name and no arrangement), and
    // whether the bar shows the name field of "Save as".
    private string typedName = ""; private int typedAt;
    private bool entered, naming;
    // The row the bar's Reset runs through the host's registry.
    public string ResetRow { get; set; } = "workspace.reset";

    // A layout is a preset or one the user saved; a saved layout never takes a preset's name or id.
    public bool HasWorkspace(string id) => OwnArrangement(id) != null;
    public string WorkspaceName(string id) => Workspaces.Names.TryGetValue(id, out string? name) ? Rooms.Called(id, name) : keeps?.Name(id) ?? id;
    public IEnumerable<string> PresetNames => new LayoutKeeps.TakenNames(shipped, Workspaces);
    // K2 gap package 8a: whether the layout in use has this pane of its own, wherever the solver has it now.
    public bool OwnHolds(string pane) => WorkspaceSet.Holds(OwnArrangement(Workspace), pane);
    private string? OwnArrangement(string id) => Workspaces.Stored.TryGetValue(id, out string? stored) ? stored : keeps?.Stored(id);

    // ADR-D03 C20 (ADR-D03.6): a layout that a program prepared, for a host that holds layout previews (the shell with
    // D02 on). It shows as a chip in the layout row; the chip opens the schematic with Apply and Dismiss; nothing of
    // the frame moves before Apply. Without it the bar has no chip.
    private LayoutPreviews? previews;
    public LayoutPreviews? Previews
    {
        get => previews;
        set
        {
            if (ReferenceEquals(previews, value)) return;
            // The frame lets go of the one it held, and that one listens to the frame model no more.
            if (previews != null) { previews.Changed -= KeepsChanged; previews.Rest = null; previews.Dispose(); }
            previews = value;
            if (previews != null) { previews.Changed += KeepsChanged; previews.Rest = LayoutRest; }
            dirty = true;
        }
    }
    // The parts of the layout that the frame model does not hold: a change of any makes a prepared layout stale.
    private string LayoutRest() => Workspace + "\n" + Tokens.Density + "\n" + (Labels ? "labels" : "");

    // ADR-D03 C21 (ADR-D03.8): a layout change the pointer did not make says what changed, for a host that gives the
    // frame a LayoutChanges (the shell with D02 on): one line in the layout row, and a one-time mark on each changed
    // cell (LayoutChangeLayer). The solver's own pointer step is not named. Without it the frame says nothing here.
    private LayoutChanges? changes;
    public LayoutChanges? Changes
    {
        get => changes;
        set
        {
            changes = value; dirty = true;
            if (changes == null) { changeMarks?.Show(Array.Empty<(string, Control)>()); return; }
            changes.Title = id => dockPanels.FirstOrDefault(panel => panel.Id == id) is { } panel ? panel.Title : PaneTitle(id);
            changes.Itself = () => Model.ByItself;
            changes.See(LayoutFacts());
        }
    }
    public const string LayoutLineName = "LayoutChangeLine";
    private Label? layoutLine;
    private LayoutChangeLayer? changeMarks;
    private IReadOnlyList<string>? marksShown;
    // The cells as the frame last made them, by the ids the layout's schematic gives them (LayoutChanges.CellId).
    private readonly Dictionary<string, Control> layoutCells = new(StringComparer.Ordinal);
    public LayoutChangeLayer? ChangeMarks => changeMarks;

    private LayoutFacts LayoutFacts() =>
        new(Workspace, WorkspaceName(Workspace), Model.Plain(), Model.PairArrangement, LayoutPreviews.Boxes(Model), Model.FocusMode, Model.PairMaximised, Tokens.Density, Labels, Model.Corner != null);

    // Who changes the layout is read at the change: a button that is down counts as the pointer acting.
    private void NoteLayoutChange() { changes?.Note(IsInsideTree() && Input.GetMouseButtonMask() != 0); previews?.Look(); }

    // The pointer makes the step that follows (a drop that ends a drag): it is not named.
    public void PointerActs() { if (changes != null) changes.Pointer = true; }

    // K2 C2: a pane that was dropped, or a divider that was let go, changed the arrangement; it is told once for each drag.
    public event Action? Dragged;
    private string? dragFrom;
    internal void DragBegins() => dragFrom = Model.Plain();
    internal void DragEnds() { string? from = dragFrom; dragFrom = null; if (from != null && Model.Plain() != from) Safe.Raise(Dragged); }
    private void TellDrag(SplitContainer split) { split.DragStarted += DragBegins; split.DragEnded += DragEnds; }

    public string? LayoutLine => changes?.Text;

    private void ShowLayoutMarks()
    {
        if (changes == null) return;
        marksShown = changes.Marked;
        if (marksShown.Count == 0 && changeMarks == null) return;
        if (changeMarks == null) { changeMarks = new LayoutChangeLayer(this); AddChild(changeMarks); MoveChild(changeMarks, Overlays.GetIndex()); }
        changeMarks.Show(marksShown.Where(layoutCells.ContainsKey).Select(cell => (cell, layoutCells[cell])).ToArray());
    }
    public LayoutPreviewSheet? PreviewSheet { get; private set; }
    public const string PreviewChip = "LayoutPreviewChip";
    // A pane's or a dock panel's shown name.
    public string LayoutTitle(string id) => dockPanels.FirstOrDefault(panel => panel.Id == id) is { } docked ? docked.Title : PaneTitle(id);

    // The chip's press: the schematic of the prepared layout, with what it would close and open.
    public bool OpenLayoutPreview()
    {
        if (previews?.Current is not { } preview) return false;
        if (PreviewSheet == null)
        {
            PreviewSheet = new LayoutPreviewSheet(() => Tokens); Overlays.AddChild(PreviewSheet);
            // Apply goes through the host's registry where it listens, so the row's reason and the layout history apply.
            PreviewSheet.Applied += shown =>
            {
                if (RowCommand != null) RowCommand(LayoutPreviews.ApplyRow, LayoutPreviews.Argument + shown.Id);
                else if (ApplyLayoutPreview(shown.Id) is { } reason) Say(reason, true);
            };
            PreviewSheet.Dismissed += _ => DismissLayoutPreview();
        }
        PreviewSheet.Changes = previews.Changes;
        PreviewSheet.Show(preview, previews.Boxes(preview.Value), previews.Closes(preview.Value), previews.Opens(preview.Value), previews.Stale ? LayoutPreviews.StaleReason(preview) : null, LayoutTitle);
        return true;
    }

    // Apply, the solver's action: the held value becomes the frame's arrangement. Why it did not, or null.
    public string? ApplyLayoutPreview(string? id = null)
    {
        if (previews == null) return LayoutPreviews.NoPreview;
        LayoutPreview? preview = previews.Current;
        if (previews.Apply(id) is { } reason) return reason;
        PreviewSheet?.Close(); Say(LayoutPreviews.AppliedLine(preview!));
        return null;
    }

    public bool DismissLayoutPreview()
    {
        if (previews?.Current is not { } preview || !previews.Dismiss()) return false;
        PreviewSheet?.Close(); Say(LayoutPreviews.DismissedLine(preview));
        return true;
    }

    // Applying a workspace is the solver's action; it changes the arrangement and nothing else (ADR-D01.38, ADR-D01.39).
    public bool SelectWorkspace(string id)
    {
        if (OwnArrangement(id) is not { } stored) return false;
        if (keeps != null)
        {
            // Selecting the layout in use changes nothing: its edits stay until Reset.
            if (entered && id == Workspace) { dirty = true; return true; }
            if (!keeps.Enter(Model, entered ? Workspace : null, baseline, id, WorkspaceName(id), stored, out baseline, out string? said)) return false;
            if (said != null) Say(said);
        }
        else
        {
            if (!Model.Apply(stored)) return false;
            baseline = Model.Arranged();
        }
        Workspace = id; entered = true; naming = false; furnished = null; dirty = true; previews?.Look(); Arrived(); SayMissing(id);
        Safe.Raise(WorkspaceSelected, id);
        return true;
    }

    // K0: an arrangement of the solver's names a panel or a pane that this window has no place for. It opens without it, says so, and keeps it.
    // The program's own arrangements are not spoken of.
    private void SayMissing(string id)
    {
        if (shipped.Stored.TryGetValue(id, out string? own) && FrameModel.Same(own, Model.Arranged())) return;
        IReadOnlyList<string> gone = Model.Missing.Concat(Model.Centre.Panes().Where(Model.Gone)).ToArray();
        if (Parts.GoneLine(WorkspaceName(id), gone) is { } line) Say(line, true);
    }

    // "Reset": a layout shows its own arrangement again, the preset or what "Save as" wrote. With no layout named it
    // is the one in use.
    public bool ResetWorkspace(string? id = null)
    {
        id ??= Workspace;
        bool sized = Sizes.Has(id); stands = null;
        if (sized) { Sizes.Forget(id); dirty = true; }
        if (keeps == null) return id == Workspace && SelectWorkspace(id) || sized;
        if (OwnArrangement(id) is not { } stored || !keeps.Reset(id == Workspace ? Model : null, id, stored)) return sized;
        if (id == Workspace) { baseline = Model.Arranged(); furnished = null; }
        naming = false; dirty = true;
        return true;
    }

    // K2 C2: the frame takes the layouts of the solver's overlay, while the window is made and after each change of them. A
    // layout whose own arrangement is another now shows that one; the others keep their edits, the one in use too.
    public void TakeWorkspaces(WorkspaceSet next, string? show = null)
    {
        (IReadOnlyList<string> changed, string shown) = LayoutPreviews.Taking(Model, Workspaces, next, Workspace, show);
        Workspaces = next; dirty = true;
        if (!entered) { Workspace = shown; return; }
        void Forget() { foreach (string id in changed) keeps?.Forget(id); }
        Forget();
        // Leaving a layout keeps the arrangement it had: one that is gone, or is another now, lets that go as well.
        if (shown != Workspace) { SelectWorkspace(shown); Forget(); }
        else if (changed.Contains(shown)) ResetWorkspace(shown);
    }

    public string? ResetReason(string? argument) => keeps?.ResetReason(argument, Workspace, Rearranged, HasWorkspace, WorkspaceName, Workspaces.Stored.ContainsKey, Model.Plain() != Model.Arranged());

    // "Save as": the arrangement in force becomes a named layout in the user's store, and the frame shows that layout.
    // The layout it leaves keeps its edits. Why the name was refused, or null.
    public string? SaveWorkspace(string? name)
    {
        if (keeps == null) return "this window keeps no layouts";
        if (LayoutKeeps.NameReason(name, PresetNames) is { } reason) return reason;
        bool over = keeps.IsSaved(name!);
        Workspace = keeps.SaveAs(Model, Workspace, baseline, name!); baseline = Model.Arranged(); entered = true; naming = false; furnished = null; dirty = true; previews?.Look();
        Safe.Raise(WorkspaceSelected, Workspace);
        Say(LayoutKeeps.SavedLine(WorkspaceName(Workspace), over));
        return null;
    }

    // ADR-D03 A20 (CR-D03-25): a layout file's layouts become saved layouts of the user's store, and the frame shows
    // the file's first layout at its own arrangement. The file is read whole first, as file.layout.check reads it:
    // one layout that fails refuses the file, and nothing is loaded. The layout the frame leaves keeps its edits.
    // Why the file was refused, or null.
    public string? LoadLayouts(string path, string text)
    {
        if (keeps == null) return "this window keeps no layouts";
        var (layouts, reason) = LayoutKeeps.Read(text, PresetNames);
        if (reason != null) return LayoutKeeps.Refused(path, reason);
        if (layouts.Count == 0) return LayoutKeeps.NoLayouts(path);
        int over = layouts.Count(layout => keeps.IsSaved(layout.Name));
        string first = keeps.Load(layouts)[0];
        // A file that wrote over the layout in use: that layout shows what the file holds.
        if (entered && string.Equals(first, Workspace, StringComparison.OrdinalIgnoreCase)) { Workspace = first; ResetWorkspace(first); }
        else SelectWorkspace(first);
        Say(LayoutKeeps.LoadedLine(path, layouts.Count, over, WorkspaceName(first)));
        return null;
    }

    // A workspace the solver has rearranged is marked on its tab, and one press brings it back as it was stored (ADR-D01.38).
    public bool WorkspaceModified => Model.Arranged() != baseline || furnished != null && !Model.IsOpen(furnished);
    // The widths of the side panels stand in no layout, but the way back to the stored one takes them along.
    private bool Rearranged => WorkspaceModified || Sizes.Has(Workspace);
    public void MarkBaseline() { baseline = Model.Arranged(); furnished = null; dirty = true; }
    // A pane that the window stands in every layout (the steps of a live solve): once it was open in the layout in use, that
    // layout without it is one that the solver rearranged. Reset brings it back.
    private string? furnished;
    public void Furnished(string pane) => furnished = pane;

    private static double Ratio(SplitContainer split)
    {
        var a = (Control)split.GetChild(0); var b = (Control)split.GetChild(1);
        double first = split.Vertical ? a.Size.Y : a.Size.X, second = split.Vertical ? b.Size.Y : b.Size.X;
        return first + second > 0 ? first / (first + second) : .5;
    }

    // Feedback in place (ADR-D01.24): one line above the views, never a dialog.
    public void Say(string text, bool warning = false)
    {
        ClearKeyNote();
        message = text; messageWarns = warning; noticeLeft = 6; Said++;
        Notice.Text = text; Notice.TooltipText = text; Notice.Visible = true;
        Notice.AddThemeColorOverride("font_color", NoticeInk);
        SeatNotice(); Safe.Raise(Spoke, text, warning);
    }
    // Each notice, for the Console's record.
    public event Action<string, bool>? Spoke;
    // The ink of what stands: the model's refusal and a warning have the one, a message has the other.
    private Color NoticeInk => Tokens.C(Model.Refusal is { } refusal && Notice.Text == refusal || messageWarns && Notice.Text == message ? "severity.warning" : "text.dim");

    // The outside review's U-12 and U-13 (8 December 2026): a notice stands for six seconds, but not past an act that
    // makes it false. The host withdraws it then: the Timer's refusal once the timer changes, a layout's line once
    // the layout history steps. Nothing is said in its place: the changed control is the feedback at its source
    // (ADR-D01.25). `which` limits it to the notices it names; true when a notice was withdrawn.
    public bool Unsay(Func<string, bool>? which = null)
    {
        if (message == null || which != null && !which(message)) return false;
        message = null; messageWarns = false; ClearKeyNote();
        noticeLeft = 0; Notice.Text = ""; Notice.TooltipText = ""; SeatNotice();
        return true;
    }

    // The outside review's T-11 (8 December 2026): a learning task is read in full. Try said it in the notice's one
    // line, which cut it mid-word ("... how m\u2026"). A task has a line of its own above the views: it wraps and is
    // never cut, and it stays until the host takes it away or the reader closes it. `notIn` names a layout that shows
    // the task itself (Learn's pane), where the line is left out.
    public const string TaskLineName = "FrameTask", TaskTextName = "FrameTaskText", TaskCloseName = "FrameTaskClose";
    public const string TaskCloseTip = "Close the task's line. Try shows it again";
    private string? task, taskNotIn;
    public string? Task => task;
    public void ShowTask(string? text, string? notIn = null)
    {
        text = string.IsNullOrWhiteSpace(text) ? null : text.Trim();
        if (text == task && notIn == taskNotIn) return;
        task = text; taskNotIn = notIn; dirty = true;
    }

    private Control TaskLine(string text)
    {
        var row = new HBoxContainer { Name = TaskLineName };
        row.AddChild(ChromeWidgets.Text("Task", "AccentLabel"));
        row.AddChild(new Label { Name = TaskTextName, Text = text, ThemeTypeVariation = "ContentLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart, SizeFlagsHorizontal = SizeFlags.ExpandFill });
        Button close = ChromeWidgets.Tool("Close", TaskCloseTip); close.Name = TaskCloseName; close.SizeFlagsVertical = SizeFlags.ShrinkBegin;
        close.Pressed += () => ShowTask(null);
        row.AddChild(close);
        return row;
    }

    // ADR-D03 A10 (ADR-D03.43): how often the frame has spoken, and its standing words, so a host can tell what a
    // row's handler said while a key ran it.
    public int Said { get; private set; }
    public string? Message => message;
    public bool MessageWarns => messageWarns;
    private ViewFrame? noted;
    private readonly ReadiedStop keyDraw = new();
    private bool keyEnded;

    // The next act can arrive before even one frame has shown the refusal.
    public void EndKeyNotice()
    {
        if (noted == null) return;
        keyEnded = true;
        if (keyDraw.Seen(Said, Engine.GetFramesDrawn())) Unsay();
    }

    // A key's notice: the line above the views, and the same line in the status line of the view the key was routed
    // to (the chosen view), until the notice clears.
    public void SayKey(string line, bool warning = false) => SayIn(RoutedView, line, warning);

    // ADR-D03 D6 (ADR-D03.37): the same for a line that was routed to a view by other means (the command bar's echo).
    public void SayIn(ViewFrame? view, string line, bool warning = false)
    {
        Say(line, warning);
        keyDraw.Readied(Said, Engine.GetFramesDrawn());
        if (view != null && IsInstanceValid(view)) { noted = view; view.KeyNote = line; }
    }

    // ADR-D03 D6 (ADR-D03.36): the view a key or the command bar is routed to: the one that was chosen last (Q2.2).
    public ViewFrame RoutedView => choice.Last == ViewChoice.Local ? Local : Global;

    // K2 P2 and the owner's answer Q2.2 of 31 December 2026: the keys go to the view that was chosen by a click or by a key, and that
    // view has the thick frame. The pointer passing over a view changes nothing. A frame whose host gives no choice of its own, as in
    // Look Lab, starts in Global and takes the choice from the clicks itself (ClickedBack).
    private ViewChoice choice = new(kept: true);
    private bool ownChoice = true;
    public ViewChoice Choice
    {
        get => choice;
        set { choice.Changed -= ShowChoice; (choice, ownChoice) = (value, false); value.Changed += ShowChoice; ShowChoice(); }
    }

    // A view is chosen: a text or a panel that had the keyboard lets go of it. A kept choice moves no focus.
    public void Choose(string view)
    {
        if (!choice.Kept && IsInsideTree()) GetViewport().GuiReleaseFocus();
        choice.Take(view);
    }

    private void ShowChoice()
    {
        foreach (ViewFrame view in new[] { Global, Local }) if (view != null && IsInstanceValid(view)) view.SetFocused(choice.Chosen == view.ViewName); RingLayers();
        LookAtKeys();
    }

    private void ClearKeyNote()
    {
        if (noted != null && IsInstanceValid(noted)) noted.KeyNote = null;
        noted = null; keyEnded = false;
    }

    // ADR-D03 A21 (ADR-D01.7; D03-P-13): while the pointer is on a label or a button of this frame that is drawn
    // shortened, the routed view's status line shows its full text. It goes when the pointer leaves, when the text
    // fits again, and when the routed view changes. The frame asks at each process step, with the control under the
    // pointer; a control that is not this frame's, or is not on screen, writes nothing.
    public string? FullTextShown { get; private set; }
    private ViewFrame? fullIn;

    public void ShowFullText(Control? under)
    {
        string? full = under != null && IsInstanceValid(under) && IsAncestorOf(under) && under.IsVisibleInTree() ? ChromeWidgets.Shortened(under) : null;
        // A notice on its card wraps and has not the pointer, so what it leaves out is not found above.
        if (OnCutNotice) full = FullText.OneLine(Notice.Text);
        ViewFrame? view = full == null ? null : RoutedView;
        if (full == FullTextShown && ReferenceEquals(view, fullIn)) return;
        if (fullIn != null && IsInstanceValid(fullIn)) fullIn.FullLabel = null;
        FullTextShown = full; fullIn = view;
        if (view != null) view.FullLabel = full;
    }

    // Keys route to what the host names (a preview, the editor), then to the chosen view, then to the global context (ADR-D01.19 as
    // Q2.2 changes it). A key typed into a text field never arrives here.
    public IReadOnlyList<string> KeyContexts() => Keymap.Chain(Contexts != null && OpenOverlay == null ? Contexts() : null, ViewChoice.Context(choice.Chosen));
    // K2 P2: the chosen view as the key map names it; and whether letters wait for one.
    public string KeyPlace => KeyMapModel.ChosenPlace(choice.Chosen, KeyContexts());
    public bool KeysWait => choice.Chosen == null;
    // A letter or a digit that no control took and that no view may have: the host says what to do first.
    public Action<string>? KeyWaits { get; set; }

    // ADR-D03.32 (D03-P-24): the binding a pending preview takes for a key ahead of whatever holds the focus, or null.
    // A key capture, an open overlay, a text field and a control that keeps this key have it first, and the key's row must be
    // one of the preview's; the host says which rows those are.
    public Binding? PreviewKey(string key, Func<string, bool> previewRow) =>
        KeyCapture == null && OpenOverlay == null && GetViewport()?.GuiGetFocusOwner() is not (LineEdit or TextEdit) && !ControlKeeps(key)
        && Keys?.Resolve(key, KeyContexts()) is { } binding && previewRow(binding.Command) ? binding : null;

    // While set, the next key goes to it instead of the keymap: the Scripts dock binds a key this way.
    public Action<string>? KeyCapture { get; set; }

    // K2 P4-09: the window lost the focus. The capture ends as Esc ends it, and binds nothing.
    public void EndCapture()
    {
        if (KeyCapture is not { } capture) return;
        KeyCapture = null; capture("Escape");
    }

    // Keys of the host itself, outside the command table: a lab uses them for its compare and tour keys.
    // Host keys that also work while an overlay is open (a tour key that closes the overlay itself).
    public ISet<string> HostKeysOverOverlays { get; } = new HashSet<string>(StringComparer.Ordinal);
    public IDictionary<string, Action> HostKeys { get; } = new Dictionary<string, Action>(StringComparer.Ordinal);

    // A host whose picture lies beneath a transparent window (the product shell on route B) opens the ground over
    // the Global view: every other region stays opaque chrome.
    public bool OpenGround { get; set; }
    public Rect2 Opening => OpenGround && Global != null && IsInstanceValid(Global) && Global.Slot.IsVisibleInTree() ? Global.Slot.GetGlobalRect() : default;
    // ADR-D02 B18c: a host that draws Local as well opens the top of Local's slot, at least a square of the slot's width capped
    // at 60% of its height and all that Local's content below it does not need (ViewPanes.OpeningHeight). While LocalOpeningShown is false (no cap named) the opening
    // collapses and Local's content, its empty sentence first, takes its place.
    public bool LocalDrawn { get; set; }
    private bool localOpeningShown;
    public bool LocalOpeningShown
    {
        get => localOpeningShown;
        set { if (value == localOpeningShown) return; localOpeningShown = value; if (localLayout != null && IsInstanceValid(localLayout)) localLayout.QueueSort(); }
    }
    // ADR-D01's view.local: while Local is hidden its opening stays closed whatever cap it frames (ViewPanes.LocalOpen).
    public LocalHide LocalHide { get; } = new();
    public bool LocalOpen => ViewPanes.LocalOpen(localOpeningShown, LocalHide.Hidden);
    // K2 P7: whether a turn is previewed in Local, whose opening then keeps its height.
    public Func<bool> LocalBusy { get; set; } = () => false;
    private LocalOpeningLayout? localLayout;
    // D02-CU-05: the height the pair's views would like in the centre column (FrameFit.PairShare of it).
    private Func<int> pairWant = () => 0;
    public Rect2 LocalOpening => plans != null ? OpenGround && LocalDrawn && LocalOpen && Local.Slot.IsVisibleInTree() ? Local.Slot.GetGlobalRect() : default : OpenGround && LocalDrawn && LocalOpen && localLayout != null && IsInstanceValid(localLayout) && localLayout.IsVisibleInTree()
        ? localLayout.Opening.GetGlobalRect() : default;
    // D02-CU-03: the drawn opening inside a view's slot, in window pixels: Local's while Local is drawn above its
    // controls (empty while that opening is closed); null when the slot is itself the view's picture (Global, and Look
    // Lab's own views). A drawing for the view belongs inside it (FrameFit.AnnotationArea).
    public Rect2? DrawnOpening(ViewFrame view) =>
        ReferenceEquals(view, Local) && localLayout != null && IsInstanceValid(localLayout) && view.Slot.IsAncestorOf(localLayout)
            ? LocalOpening : null;

    // A key the host keeps back in its present state (ADR-D02.42: a held seat's four keys). No keymap row runs on it
    // and the chrome does not claim it, so it stays the session's. Null holds nothing back.
    public Func<string, bool>? KeyHeldBack { get; set; }
    // ADR-D03 A14: while a text field holds the focus, a key that types runs no row, whether or not the field is
    // editing (a field that is focused and not editing leaves the key unhandled). Off by default; a host turns it on.
    public bool TextFocusKeepsKeys { get; set; }

    // Whether the focused control has this key before the window's order: Tab and Shift+Tab, which move the keyboard on, are every
    // control's, and a control may keep some more.
    public bool ControlKeeps(string key) => GetViewport()?.GuiGetFocusOwner() is { } owner && (key is "Tab" or "Shift+Tab" || owner is IKeepsKeys some && some.Keeps(key));

    // Whether the chrome takes this key. A host that also routes keys elsewhere asks first, so that no key does both.
    public bool Claims(string key, Func<Binding, bool>? can = null)
    {
        if (KeyCapture != null || OpenOverlay != null || HostKeys.ContainsKey(key)) return true;
        if (GetViewport()?.GuiGetFocusOwner() is LineEdit or TextEdit or IOwnKeys) return true;
        if (ControlKeeps(key)) return true;
        if (KeyHeldBack?.Invoke(key) == true) return false;
        return Keys?.Resolve(key, KeyContexts()) is { } binding ? can == null || can(binding) : SeatSteps.Words.ContainsKey(key) || HasSecond && SecondSteps.Words.ContainsKey(key);
    }

    public bool Press(string key)
    {
        if (KeyCapture is { } capture) { KeyCapture = null; capture(key); return true; }
        bool waits = OpenOverlay == null && KeysWait && InputRoutes.Single(key);
        if (!waits && (OpenOverlay == null || HostKeysOverOverlays.Contains(key)) && HostKeys.TryGetValue(key, out Action? host)) { Safe.Raise(host); return true; }
        ChromeOverlay? overlay = OpenOverlay;
        if (overlay != null && overlay.Key(key)) return true;
        if (KeyHeldBack?.Invoke(key) == true) return false;
        if (waits) { KeyWaits?.Invoke(key); return false; }
        if (Keys?.Resolve(key, KeyContexts()) is not { } binding) return overlay == null && (SeatKey(key) || SecondKey(key));
        if (overlay != null && !OverlayCommands.Contains(binding.Command)) return false;
        Safe.Raise(KeyCommand, binding);
        return true;
    }

    public override void _UnhandledKeyInput(InputEvent input)
    {
        if (input is not InputEventKey { Pressed: true, Echo: false } key || key.Keycode is Key.Shift or Key.Ctrl or Key.Alt or Key.Meta or Key.None) return;
        if (TextFocusKeepsKeys && KeyMapModel.TypesText(key.CtrlPressed, key.AltPressed, key.MetaPressed, key.Unicode)
            && GetViewport().GuiGetFocusOwner() is LineEdit or TextEdit) return;
        if (Press(Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode)))) GetViewport().SetInputAsHandled();
    }

    public void Invalidate() => dirty = true;
    // Whether the frame stands as it was last told to: its next picture shows the layout in use.
    public bool Built => !dirty;
    public void Flush() { if (dirty) { using var lap = Laps.In("Flush"); Build(); } }

    // The most of the window's width one side dock's panel takes (owner, 26 November 2026: the pair always fits).
    public const float DockShare = .16f;
    // Below these widths the right dock's panel, then the left's, folds to its rail.
    public const float RightDockBelow = 1600, LeftDockBelow = 1440;
    // Whether the side dock's panel folds to its rail at this window size: below its width, or when the window's room
    // leaves the panel less than its least width (the owner's item of 1 December 2026: FrameFit.SideDockFolds).
    public bool Folds(DockSide side) => side != DockSide.Bottom && Window.X > 0
        && FrameFit.SideDockFolds(Tokens.Px("dock.width"), Window.X, Window.Y, side == DockSide.Right ? RightDockBelow : LeftDockBelow);

    // A row whose result shows in a dock's panel opens that panel, over the fold where the window folds the dock to
    // its rail (B31: an explicit open). False when the panel shows already, so a caller lays out again only on a change.
    // The window opens it for the row, so it is no step of the solver's own (FrameModel.Itself). Focus mode, which shows the
    // two views alone, ends for it.
    public bool Reveal(DockSide side, string id)
    {
        if (plans != null) return ShowStored(id);
        bool folded = Folds(side) && !Sizes.Pinned(Workspace, id), opened = false; DockState dock = Model.Docks[side];
        if (!Model.FocusMode && dock.Open == id && (!folded || dock.Revealed == id) && !away.Contains(side)) return false;
        Stand(side, id);
        Model.Itself(() => { if (Model.FocusMode) Model.SetFocusMode(false); opened = Model.RevealDock(side, id, folded); });
        return opened;
    }

    public void RevealAndFocus(DockSide side, string id, Control target)
    {
        if (plans != null) { ShowStored(id); Flush(); if (IsInstanceValid(target) && target.IsVisibleInTree()) target.GrabFocus(); return; }
        // The window opens it for the row, as Reveal does.
        bool opened = false;
        Stand(side, id);
        Model.Itself(() => { if (Model.FocusMode) Model.SetFocusMode(false); opened = Model.RevealDock(side, id, Folds(side) && !Sizes.Pinned(Workspace, id)); });
        if (!opened) return;
        Callable.From(() =>
        {
            if (!IsInstanceValid(this) || Model.Docks[side].Open != id) return;
            Flush();
            if (!IsInstanceValid(target) || !target.IsVisibleInTree()) return;
            // The panel finds its height only in the next frames, and what is typed at once is typed in sight.
            target.GrabFocus(); InSight.Bring(target, target);
        }).CallDeferred();
    }

    private Vector2 builtFor;
    // The pointer as the window's own mouse events give it, in the frame's canvas, or none before the first event and
    // after the pointer leaves the window. The root viewport's mouse position is the system
    // cursor, which a scripted run's pointer steps never move.
    private Vector2? pointer;
    // The pointer in the frame's own coordinates: an overlay opens where the window's mouse events last put it.
    public Vector2 LocalPointer => pointer is { } at ? GetGlobalTransform().AffineInverse() * at : GetLocalMousePosition();

    public override void _Input(InputEvent input)
    {
        if (input is InputEventMouse mouse) { pointer = GetCanvasTransform().AffineInverse() * mouse.Position; if (input is InputEventMouseButton button) { lastKey = false; if (!button.Pressed) LookAtKeys(); else if (button.ButtonIndex is MouseButton.Left or MouseButton.Right) { BandByKey(false); ToolsByKey(false); ClickedBack(button); } } }
        else if (input is InputEventKey { Pressed: true } key)
        {
            lastKey = true; BandByKey(true); ToolsByKey(true);
            // F2 of run 1: the engine spends an Escape on a tooltip that is up. Gone before that, it leaves the key to what is open.
            if (key.Keycode == Key.Escape) TipWatch.Clear(this); if (key.Keycode == Key.Escape) LeftField();
        }
        if (input is InputEventKey { Echo: false } held && (held.Keycode is Key.Ctrl or Key.Alt or Key.Shift || KeyHeldBack?.Invoke(OS.GetKeycodeString(held.Keycode)) == true)) LookAtKeys();
        if (input is InputEventMouseButton) noticeRests = 0;
        if (input is InputEventMouseButton or InputEventKey or InputEventMouseMotion { ButtonMask: not 0 }) Quiet.Window.Act();
        if (changes == null) return;
        // C21: a button's press or release and a drag are the pointer acting, until the frame's next process step; a
        // key ends it. A control's own signal (a tab's press, a splitter's drag) comes after this, in the same event.
        if (input is InputEventMouseButton { ButtonIndex: MouseButton.Left or MouseButton.Right or MouseButton.Middle } || input is InputEventMouseMotion { ButtonMask: not 0 }) changes.Pointer = true;
        else if (input is InputEventKey { Pressed: true }) changes.Pointer = false;
    }

    public override void _Notification(int what)
    {
        if (what == NotificationWMMouseExit) pointer = null;
        else if (what == NotificationPredelete) FreeAside();
    }

    public override void _Process(double delta)
    {
        using var lap = Laps.In("the frame");
        // A new window size lays the frame out again, so the docks follow it.
        bool sized = GetViewportRect().Size != builtFor;
        if (GetViewportRect().Size != builtFor) { builtFor = GetViewportRect().Size; dirty = true; }
        // K0: while an edge of the window is dragged a floor plan keeps its arrangement, and takes the one that fits when it rests.
        if (sized && Places != null) settles = .25;
        else if (settles > 0 && (settles -= delta) <= 0) dirty = true;
        if (plans != null && (WantsThird() != (third != null) | LinesGrow())) dirty = true;
        // K0: a text in the middle of an input method is not taken out of the window for a layout; that one waits for its end.
        if (dirty && !PartKeep.Composing(GetViewport())) Flush(); else Quiet.Window.Picture();
        ShowFullText(pointer == null ? null : GetViewport().GuiGetHoveredControl());
        PointAtNotice(delta);
        if (pointer is { } at) TipWatch.Follow(GetViewport().GuiGetHoveredControl(), at);
        if (keyEnded) EndKeyNotice();
        else if (noticeLeft > 0 && (noticeLeft -= delta) <= 0) { SeatNotice(); Notice.Text = ""; Notice.TooltipText = ""; message = null; ClearKeyNote(); }
        if (changes == null) return;
        // C21: the pointer's act ends with the frame it came in; a mark and then the line clear by themselves.
        changes.Pointer = false; changes.Tick(delta);
        if (!ReferenceEquals(marksShown, changes.Marked)) ShowLayoutMarks();
        SayLayoutLine();
    }

    private Container Tight(Container container) { container.AddThemeConstantOverride("separation", 0); return container; }

    // The window's size, or zero before the frame is in the tree (a build from the constructor): then no dock folds and
    // the docks take their token sizes, and _Process builds again once the real size is known.
    private Vector2 Window => IsInsideTree() ? GetViewportRect().Size : Vector2.Zero;

    private void Build()
    {
        Laps.Step("PartKeep");
        // K0: what the parts would lose on their way out of the tree and back: the keyboard, a selection, their place in a scroll.
        var keep = new PartKeep(IsInsideTree() ? GetViewport() : null, Bodies(), this); bool stays = plans != null && seats != null; if (plans == null) LeaveSeats();
        dirty = false; builtFor = Window; badgeLabels.Clear(); dockTabs.Clear(); paneGroups.Clear(); layoutCells.Clear(); this.rails.Clear();
        // C21: what changed since the frame was last laid out, before the bar that says it is made.
        Laps.Step("changes.See"); changes?.See(LayoutFacts()); Laps.Step("detach");
        if (!stays) barFor.Goes(); barStays = barFor.Stays(BarFacts()) && topBar != null && IsInstanceValid(topBar) && barSlot != null && IsInstanceValid(barSlot);
        if (!barStays) { ChromeWidgets.Detach(BarTools); ChromeWidgets.Detach(Health); }
        if (!stays) { DetachParts(); FreeSpent(); }
        rings.Clear(); drawer = null;
        if (root != null && !stays) { RemoveChild(root); root.QueueFree(); }
        Laps.Step("theme"); bool redressed = Themed() | newcomer; newcomer = false; if (redressed) viewsFor.Goes(); Laps.Step("notice");
        // Feedback in place: the notice has the quiet slot of the top bar, or stands on a card below it, so it never moves the layout.
        Control? wasBar = topBar; ClearNotice();
        Notice = ChromeWidgets.Text(noticeLeft > 0 ? message ?? Model.Refusal ?? "" : "", "DimLabel", true); Notice.Name = "FrameNotice";
        Notice.AddThemeColorOverride("font_color", NoticeInk);
        Notice.HorizontalAlignment = HorizontalAlignment.Right;
        if (plans is { } set)
            try { Laps.Step("Planned"); using var lap = Laps.In(""); Planned(set, wasBar); }
            catch (Exception error)
            {
                // A style is never a reason for a window without its parts.
                // What stands in every bar outlives the one that the plan made, and the plain window takes it.
                PutPlansAway(error); ChromeWidgets.Detach(BarTools); ChromeWidgets.Detach(Health); LeaveSeats(); DetachParts(); FreeSpent();
                if (root != null) { RemoveChild(root); root.QueueFree(); root = null; }
            }
        if (plans == null) Laps.Step("Arranged");
        if (plans == null) Arranged();
        if (plans == null) PlainStands();
        Laps.Step("TellShown"); TellShown();
        if (PanelStates.TwoAxes) ShowActivity();
        if (redressed) { Laps.Step("Redressed"); Safe.Raise(Redressed); }
        Laps.Step("Rebuilt"); Safe.Raise(Rebuilt);
        Laps.Step("marks, notice"); ShowLayoutMarks();
        SeatNotice();
        Laps.Step("keep.Back"); keep.Back(this); CameHome(); Lead();
        Laps.Step("LookAtKeys"); LookAtKeys();
    }

    private void DetachParts()
    {
        foreach (DockPanel panel in dockPanels) ChromeWidgets.Detach(panel.Content);
        foreach (Pane pane in panes.Values) ChromeWidgets.Detach(pane.Content);
        ChromeWidgets.Detach(globalContent); ChromeWidgets.Detach(localContent); ChromeWidgets.Detach(strip); ChromeWidgets.Detach(topStrip); ChromeWidgets.Detach(seam); ChromeWidgets.Detach(pairHead);
        ChromeWidgets.Detach(documentRow); ChromeWidgets.Detach(KeyCaps); ChromeWidgets.Detach(band); ChromeWidgets.Detach(OnViews);
        foreach (string part in Framed) ChromeWidgets.Detach(Of(part, null));
    }

    // The window as the solver arranged it: today's docks, with the views and the panes between them. In the terms of the floor plans the left
    // dock is the seat `lookup`, the right one `aside`, the bottom one `under`, the pair is `views`, and a pane is a `page` or the `third` view.
    private void Arranged()
    {
        bool focus = Model.FocusMode;
        var window = new PanelContainer { ThemeTypeVariation = OpenGround ? "FrameOpen" : "FrameGround" }; root = window;
        AddChild(window); MoveChild(window, 0); window.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        if (OpenGround) window.AddChild(new GroundMask(this));
        var column = (VBoxContainer)Tight(new VBoxContainer()); window.AddChild(column); window.AddChild(PictureLayer());
        if (focus) BarBack();
        if (focus) noticeCard.AddChild(Notice); else
        {
            Control bar = TopBar(); column.AddChild(Of(Parts.Bar, bar)!);
            // The bar of a package has no slot for the notice, which then stands on its card.
            if (Of(Parts.Bar, null) != null) { Spend(bar); topBar = noticeSlot = null; }
        }
        var middle = (HBoxContainer)Tight(new HBoxContainer { SizeFlagsVertical = SizeFlags.ExpandFill }); column.AddChild(middle);
        // K2: what the side panels have is known before the panes beside them are made, which give way to a drawing. The rails stand
        // in the window first, so that their own width counts.
        // Q2.1: where the window has no room beside the views, a panel that is not pinned lies over them in a drawer and takes none.
        Vector2 size = Window; DockPanel? atLeft = focus ? null : OnScreen(DockSide.Left), atRight = focus ? null : OnScreen(DockSide.Right);
        bool overLeft = Drawn(DockSide.Left, atLeft), overRight = Drawn(DockSide.Right, atRight);
        FrameFit.SidePanel? left = overLeft ? null : Wanted(DockSide.Left, atLeft), right = overRight ? null : Wanted(DockSide.Right, atRight);
        HBoxContainer[] docks = focus ? Array.Empty<HBoxContainer>() : new[] { SideRail(DockSide.Left), SideRail(DockSide.Right) };
        foreach (HBoxContainer dock in docks) middle.AddChild(dock);
        // Tools that a package brought stand in the place of the two rails.
        if (docks.Length > 0 && Of(Parts.Tools, null) is { } instead) { foreach (HBoxContainer dock in docks) ((Control)dock.GetChild(0)).Visible = false; docks[0].AddChild(instead); docks[0].MoveChild(instead, 0); }
        NameRails(size, window.GetThemeStylebox("panel").GetMinimumSize().X, left, right);
        int rails = (int)Math.Ceiling(docks.Sum(dock => dock.GetCombinedMinimumSize().X) + window.GetThemeStylebox("panel").GetMinimumSize().X);
        int room = size.X > 0 ? FrameFit.SideRoom(size.X, rails, left, right) : int.MaxValue / 2;
        (int leftWidth, int rightWidth, paneLeast) = FrameFit.SidePanels(room, left, right, CentreLeast, Model.Asked);
        away.Clear(); if (left != null && leftWidth == 0) away.Add(DockSide.Left); if (right != null && rightWidth == 0) away.Add(DockSide.Right);
        // One that was asked for and has no room even alone is a drawer too; and of two drawers the one that was asked for last is there.
        if (Model.Asked is { } asked && away.Remove(asked)) { if (asked == DockSide.Left) overLeft = true; else overRight = true; }
        if (overLeft && overRight) { DockSide gone = Model.Asked == DockSide.Left ? DockSide.Right : DockSide.Left; (overLeft, overRight) = (gone == DockSide.Right, gone == DockSide.Left); away.Add(gone); Model.GiveWay(gone); dirty = true; }
        // A folded panel has no grip. Its space is available to the edge that remains.
        if (size.X > 0) room = FrameFit.SideRoom(size.X, rails, leftWidth == 0 ? null : left, rightWidth == 0 ? null : right);
        // D02-CU-05/06: the centre always fits the window. The strips above and below the pair scroll in their own
        // parts and give way first; the pair keeps the rest, at least its views' openings.
        var centre = new FitColumn { Name = "Centre", SizeFlagsHorizontal = SizeFlags.ExpandFill }; middle.AddChild(centre); if (!focus) middle.MoveChild(centre, 1);
        paneScrolls.Clear();
        int line = Tokens.Px("status.height");
        // T-11: the task's line is the centre's first part, so it is read before the strips and the views.
        if (task != null && Workspace != taskNotIn && !focus) { var part = new FitScroll(TaskLine(task), "TaskLineScroll", line); centre.Add(part, part.NaturalHeight); }
        if (topStrip != null && !focus) { var part = new FitScroll(topStrip, "TopStripScroll", line); centre.Add(part, part.NaturalHeight); }
        if (documentRow != null && !focus) { var part = new FitScroll(documentRow, "DocumentRowScroll", line); centre.Add(part, part.NaturalHeight); }
        bool localDrawn = OpenGround && LocalDrawn;
        Global = View("Global", globalContent); Local = View("Local", localDrawn ? LocalWrap(localContent) : localContent);
        WireViews(OpenGround, localDrawn);
        // The views would like PairShare of the centre's height: the strips, the rail and the bottom dock give way first.
        pairWant = () => (int)Math.Floor(centre.Size.Y * FrameFit.PairShare);
        if (Model.Corner != null && Of(Parts.Rail, pairHead) is { } railed) { var part = new FitScroll(railed, "PairHeadScroll", line); centre.Add(part, part.NaturalHeight); }
        Control pair = Model.OnlyPairShown ? PairControl() : Model.Corner is { } corner ? Cornered(corner.Work, corner.Views, corner.Under) : Node(Model.Seen);
        PlaceButton(Model.Corner != null, Model.Seen.IsSplit && !Model.OnlyPairShown);
        centre.Add(pair, pair is FitColumn fit ? fit.NaturalHeight : pairWant, main: true);
        if (OpenGround && panes.Values.Any(pane => pane.Openings != null && pane.Content.IsInsideTree()))
        {
            // A drawn free pane narrows the pair. Reserve room for both openings when the readouts wrap.
            var minimum = new Vector2(0, ViewPanes.MainSlotMinHeight);
            Global.Slot.CustomMinimumSize = minimum;
            if (localDrawn) Local.Slot.CustomMinimumSize = minimum;
        }
        if (Of(Parts.Commit, strip) is { } commit) { var part = new FitScroll(commit, "StripScroll", line); centre.Add(part, part.NaturalHeight); }
        if (!focus)
        {
            var (bottom, natural, lines) = BottomDock(); centre.Add(bottom, natural, lines: lines);
            SideDock(docks[0], DockSide.Left, atLeft, left, leftWidth, room - rightWidth);
            SideDock(docks[1], DockSide.Right, atRight, right, rightWidth, room - leftWidth);
            if (overLeft || overRight)
            {
                var over = new Control { Name = "Drawers", MouseFilter = MouseFilterEnum.Ignore }; window.AddChild(over);
                Drawer(over, middle, docks[overLeft ? 0 : 1], overLeft ? DockSide.Left : DockSide.Right, (overLeft ? atLeft : atRight)!, rails);
            }
        }
        AddBand(window, centre, line);
        if (window.GetNodeOrNull("Drawers") is { } drawers) window.MoveChild(drawers, -1);
        LaySheet(window, centre);
        if (Of(Parts.Keys, KeyCaps) is { } caps)
        {
            caps.SizeFlagsVertical = SizeFlags.Fill; column.AddChild(caps); (caps as KeyRowBar)?.Dress();
            // Where the window is too low for the least height of every part the row of key hints goes, so that no control is pushed out of it.
            void Room()
            {
                float high = caps.GetCombinedMinimumSize().Y, rest = window.GetCombinedMinimumSize().Y - (caps.Visible ? high : 0);
                if (Window.Y > 0 && caps.Visible != rest + high <= Window.Y + .5f) caps.Visible = !caps.Visible;
            }
            window.MinimumSizeChanged += Room; window.Resized += Room;
        }
    }

    // What the frame hears of the two main views, which it has just made, and what it says of them.
    private void WireViews(bool globalOpen, bool localDrawn, bool stand = false)
    {
        if (!stand) Global.MarksChanged += QueuePaneMarks;
        // C24: the main views are made again at every rebuild, so the frame keeps which marks take a click.
        if (!stand) foreach (ViewFrame view in new[] { Global, Local })
        {
            string name = view.ViewName;
            view.Presses = PressMarks.Contains; view.MarkPressed += mark => Safe.Raise(MarkPressed, name, mark);
        }
        layoutCells[LayoutPreviews.ViewKind + ":" + LayoutPreviews.Global] = Global; layoutCells[LayoutPreviews.ViewKind + ":" + LayoutPreviews.Local] = Local;
        Global.Hovered = Local.Hovered = () => HoverName?.Invoke(); PutRound();
        if (globalOpen && !stand) { Global.Open = true; Global.SetFocused(false); }
        if (localDrawn && !stand) { Local.Open = true; Local.SetFocused(false); }
        ShowChoice();
    }

    // ADR-D03.10: each dock panel's tab as the frame last made it (a rail button or a bottom tab), with its title. A
    // busy panel's tab carries the ring and Cancel (PanelTabs); with one axis the tabs are as they were.
    private readonly Dictionary<string, (Button Tab, string Title)> dockTabs = new(StringComparer.Ordinal);
    private void ShowActivity()
    {
        foreach ((string id, (Button tab, string title)) in dockTabs)
            if (IsInstanceValid(tab)) PanelTabs.Show(tab, id, title, PanelStates, () => Tokens);
    }
    public Button? DockTab(string id) => dockTabs.TryGetValue(id, out var found) && IsInstanceValid(found.Tab) ? found.Tab : null;

    public const string SaveAsButton = "WorkspaceSaveAs", SaveNameField = "WorkspaceSaveName", SessionSwitch = "WorkspaceSession";
    public static string SavedTab(string name) => "WorkspaceSaved_" + name.Replace(' ', '_');
    // The bar's "Save as": through the host's registry where it listens, so the row's reason and echo apply.
    public void SaveAs(string name)
    {
        if (RowCommand != null) RowCommand(LayoutKeeps.SaveRow, LayoutKeeps.SaveArgument + name);
        else if (SaveWorkspace(name) is { } reason) Say(reason, true);
    }

    // What the style on screen made of the bar. It is taken back before the next bar is made, so that what stands in every bar stands as `plain` has it.
    private IDisposable? barLaid; private IPartForm? barBy;
    private IPartForm? BarForm => PartStyles.Stands && !PartStyles.IsPlain(PartStyles.Now) && BarLays.By(PartStyles.Now, unlaid) is { } style ? style.Form(Parts.Bar) as IBarForm : null;

    // What the bar was made for: all that is said in it but the room whose tab is pressed. While that is the same the bar stands over a layout, with what the
    // style laid in it, and no text of it is shaped again.
    private readonly MadeFor barFor = new(); private bool barStays; private Control? barSlot; private Button[] barRooms = Array.Empty<Button>(); private Control? barTracks;
    private object?[] BarFacts()
    {
        var says = new List<string>(); void Says(params object?[] of) => says.Add(string.Join('\u001f', of)); bool modified = WorkspaceModified;
        foreach (string id in Workspaces.Order) if (shipped.InBar(id) || id == Workspace) Says("room", id, WorkspaceName(id), RoomTip(id, id == Workspace && modified), id == Workspace && modified);
        foreach (string id in keeps?.Saved ?? Array.Empty<string>()) if (keeps!.Filed(id, Workspaces) == null) Says("saved", id, WorkspaceName(id), id == Workspace && modified);
        Says("way back", modified || Sizes.Has(Workspace) ? WorkspaceName(Workspace) : null); if (keeps is { } kept) Says("keeps", modified, modified && naming, kept.HasSession, kept.LoadSession);
        if (previews?.Current is { } prepared) Says("prepared", LayoutPreviews.ChipText(prepared, previews.Stale), LayoutPreviews.ChipTip(prepared, previews.Stale), previews.Stale);
        Says("alerts", alerts, alertTip, Health.Text.Length > 0);
        return new object?[] { Tokens, PartStyles.Stands ? PartStyles.Now : null, BarForm, Window, Labels, string.Join('\n', says) };
    }
    private string RoomTip(string id, bool modified) => Hint((Rooms.Of(id) == null ? "Workspace: " : "Room: ") + WorkspaceName(id) + (modified ? " (rearranged)" : ""), "workspace.set", "layout:" + id);

    // The bar stands: the tab of this room is the pressed one, and the notice, which is made with each layout, has its slot.
    private void BarStands(Control bar)
    {
        topBar = bar; noticeSlot = barSlot; foreach (Node old in noticeSlot!.GetChildren()) { noticeSlot.RemoveChild(old); old.QueueFree(); } noticeSlot.AddChild(Notice);
        foreach (Button tab in barRooms) tab.SetPressedNoSignal(tab.GetMeta("workspace").AsString() == Workspace);
        if (menu != null && IsInstanceValid(menu)) { menu.Visible = SeatWays.Menu(Seating); ToolsByKey(lastKey); } SayLayoutLine();
    }
    // The style begins the rooms where the views do, and these may be elsewhere in this room: whoever follows the room that the bar has is asked again.
    private void BarSeated() { if (barStays && barLaid != null && barTracks is { } tracks && IsInstanceValid(tracks)) tracks.EmitSignal(Control.SignalName.Resized); }
    private void SayLayoutLine() { if (layoutLine != null && IsInstanceValid(layoutLine) && (LayoutLine ?? "") is var words && layoutLine.Text != words) { layoutLine.Text = words; layoutLine.TooltipText = words; layoutLine.Visible = words.Length > 0; } }

    // What the style laid in the bar is taken back wherever the bar goes: before the next bar, in Focus, when the seats are left and when the frame leaves the tree.
    private void BarBack() { if (barLaid is { } laid) { barLaid = null; Safe.Raise(laid.Dispose); } }

    private Control TopBar()
    {
        ChromeWidgets.Detach(BarTools); ChromeWidgets.Detach(Health);
        BarBack();
        var bar = new PanelContainer { Name = "TopBar", ThemeTypeVariation = "BarTop", CustomMinimumSize = new Vector2(0, Tokens.Px("bar.height")) };
        topBar = bar;
        // One line while it holds the whole bar, else two: the layouts, and below them the readouts and tools (BarFit). Only what is
        // too long for a line of its own scrolls in it, so that both tracks remain reachable with many saved layouts or a long history count.
        var tracks = (HFlowContainer)Tight(new HFlowContainer { Alignment = FlowContainer.AlignmentMode.End }); bar.AddChild(tracks);
        tracks.AddThemeConstantOverride("h_separation", 0); tracks.AddThemeConstantOverride("v_separation", 0);
        var clip = new ScrollContainer { Name = "TopBarClip", ThemeTypeVariation = "BarTrack", FollowFocus = true, SizeFlagsHorizontal = SizeFlags.ExpandFill, VerticalScrollMode = ScrollContainer.ScrollMode.Disabled };
        tracks.AddChild(clip);
        var row = new HBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; clip.AddChild(row);
        row.AddChild(new Control { CustomMinimumSize = new Vector2(Tokens.Px("space.3"), 0) });
        // First in the bar, so that no window is too small for it.
        if (Menu() is { } parts) row.AddChild(parts);
        row.AddChild(ChromeWidgets.Text("600", "AccentLabel"));
        row.AddChild(new VSeparator());
        foreach (string id in Workspaces.Order)
        {
            // A layout with no place in the bar has its tab while it is the one in use.
            if (!shipped.InBar(id) && id != Workspace) continue;
            bool modified = id == Workspace && WorkspaceModified;
            Button tab = ChromeWidgets.Tool(WorkspaceName(id) + (modified ? " •" : ""), RoomTip(id, modified), true, "TabButton");
            if (ChromeIcons.Drawn("workspace." + id)) ChromeIcons.NamedPlace(tab, "workspace." + id, Tokens, Tokens.Px("icon.medium"), id, WorkspaceName(id), modified ? " •" : "");
            tab.SetPressedNoSignal(id == Workspace); tab.SetMeta("workspace", id);
            tab.Pressed += () => { if (!Used(SelectWorkspace(id), id)) dirty = true; };
            row.AddChild(tab);
        }
        // C19: the layouts the user saved follow the presets, by their names.
        foreach (string id in keeps?.Saved ?? Array.Empty<string>())
        {
            // K2 C2: one that the solver's file has is among the layouts above.
            if (keeps!.Filed(id, Workspaces) != null) continue;
            bool modified = id == Workspace && WorkspaceModified; string name = WorkspaceName(id);
            Button tab = ChromeWidgets.Tool(name + (modified ? " •" : ""), "Saved layout: " + name + (modified ? " (rearranged)" : ""), true, "TabButton");
            tab.Name = SavedTab(name); tab.SetPressedNoSignal(id == Workspace); tab.SetMeta("workspace", id);
            tab.Pressed += () => { if (!SelectWorkspace(id)) dirty = true; };
            row.AddChild(tab);
        }
        if (Rearranged)
        {
            Button reset = ChromeWidgets.Tool("", "Back to " + WorkspaceName(Workspace) + " as it was stored"); reset.Name = "WorkspaceReset"; ChromeIcons.Apply(reset, ResetRow, Tokens, Tokens.Px("icon.small"));
            reset.Pressed += () => { if (RowCommand != null) RowCommand(ResetRow, null); else ResetWorkspace(); };
            row.AddChild(reset);
        }
        if (keeps is { } kept)
        {
            // "Save as" is offered on a rearranged layout: the name is typed in place, Enter saves and Escape lets go.
            if (WorkspaceModified && naming)
            {
                var field = new LineEdit { Name = SaveNameField, PlaceholderText = "Layout name", MaxLength = LayoutKeeps.NameLength, CustomMinimumSize = new Vector2(Tokens.Px("control.height") * 5, 0),
                    TooltipText = "Save this arrangement as a named layout: Enter saves it, Escape lets go" };
                // K0: the bar is made anew by a rebuild; what was typed is not.
                field.Text = typedName; field.CaretColumn = typedAt; field.TextChanged += text => typedName = text; field.TreeExiting += () => typedAt = field.CaretColumn;
                field.TextSubmitted += text => SaveAs(text);
                field.GuiInput += e => { if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { naming = false; dirty = true; field.AcceptEvent(); } };
                row.AddChild(field); field.CallDeferred(Control.MethodName.GrabFocus);
            }
            else if (WorkspaceModified)
            {
                Button save = ChromeWidgets.Tool("Save as", "Save this arrangement as a named layout; no edit is saved by itself"); save.Name = SaveAsButton;
                save.Pressed += () => { naming = true; (typedName, typedAt) = ("", 0); dirty = true; };
                row.AddChild(save);
            }
            if (kept.HasSession)
            {
                Button session = ChromeWidgets.Tool("Session layout", LayoutKeeps.Switch + ": " + (kept.LoadSession ? "on" : "off") + ". A layout first opens as the session left it", true); session.Name = SessionSwitch;
                session.SetPressedNoSignal(kept.LoadSession);
                session.Pressed += () =>
                {
                    string argument = LayoutKeeps.SessionArgument + (kept.LoadSession ? "off" : "on");
                    if (RowCommand != null) RowCommand(LayoutKeeps.SaveRow, argument); else Say(kept.SetLoadSession(!kept.LoadSession));
                    dirty = true;
                };
                row.AddChild(session);
            }
        }
        // C20: a layout a program prepared is a chip here; the chip opens its schematic.
        if (previews?.Current is { } prepared)
        {
            bool stale = previews.Stale;
            Button chip = ChromeWidgets.Tool(LayoutPreviews.ChipText(prepared, stale), LayoutPreviews.ChipTip(prepared, stale)); chip.Name = PreviewChip;
            chip.AddThemeColorOverride("font_color", Tokens.C(stale ? "state.stale" : "state.preview"));
            chip.SetMeta("stale", stale);
            chip.Pressed += () => OpenLayoutPreview();
            row.AddChild(chip);
        }
        // C21: the line of a layout change that the pointer did not make. It shares the bar's free room with the
        // notice and is shortened where it does not fit.
        layoutLine = ChromeWidgets.Text("", "DimLabel", true); (layoutLine.Name, layoutLine.Visible) = (LayoutLineName, false); row.AddChild(layoutLine); SayLayoutLine();
        // The slot has the same room with the notice in it and without.
        noticeSlot = new HBoxContainer { Name = NoticeCard.SlotName, CustomMinimumSize = new Vector2(1, 0), SizeFlagsHorizontal = SizeFlags.ExpandFill };
        noticeSlot.AddChild(Notice); noticeSlot.Resized += SeatNotice; row.AddChild(noticeSlot);
        (barSlot, barTracks, barRooms) = (noticeSlot, tracks, row.GetChildren().OfType<Button>().Where(tab => tab.HasMeta("workspace")).ToArray());
        if (alerts > 0)
        {
            // The error lamp: something failed while the window was open.
            Button lamp = ChromeWidgets.Tool(alerts.ToString(System.Globalization.CultureInfo.InvariantCulture), alertTip); lamp.Name = "ErrorLamp";
            ChromeIcons.Apply(lamp, "severity.error", Tokens.Px("icon.small")); ChromeIcons.Beside(lamp, alerts.ToString(System.Globalization.CultureInfo.InvariantCulture));
            lamp.AddThemeColorOverride("font_color", Tokens.C("severity.error")); lamp.Pressed += () => Safe.Raise(AlertPressed);
            row.AddChild(lamp);
        }
        Button words = ChromeWidgets.Tool("", Labels ? "The names of buttons are always shown: click to change it" : "Click to always show the names of buttons", true); words.Name = "LabelsToggle";
        ChromeIcons.Named(words, "labels", Tokens, Tokens.Px("icon.small"), "labels", "Names"); words.SetPressedNoSignal(Labels); words.Pressed += () => { Tokens.ButtonNames.Use("labels"); Labels = !Labels; }; row.AddChild(words);
        var tools = new HBoxContainer();
        var right = new ScrollContainer { Name = "TopBarTools", ThemeTypeVariation = "BarTrack", FollowFocus = true, VerticalScrollMode = ScrollContainer.ScrollMode.Disabled };
        tracks.AddChild(right); right.AddChild(tools);
        tools.AddChild(BarTools); if (Health.Text.Length > 0) { tools.AddChild(new VSeparator()); tools.AddChild(Health); }
        tools.AddChild(new Control { CustomMinimumSize = new Vector2(Tokens.Px("space.3"), 0) });
        void FitTools() => BarFit.Fit(this, bar, tracks, (clip, row), (right, tools));
        tracks.Resized += FitTools; tools.MinimumSizeChanged += FitTools; row.MinimumSizeChanged += FitTools;
        bar.TreeEntered += () => Resized += FitTools; bar.TreeExiting += () => Resized -= FitTools;
        NameGroup.On(tracks, null, null, row, tools);
        if ((barBy = BarForm) is IBarForm form) Safe.Raise(() => barLaid = form.Lay(new BarParts(this, bar, tracks, row, tools)));
        return bar;
    }

    // Q3.1: an act of the frame's own button was a use of it, where the act was carried out.
    private bool Used(bool done, params string[] places) { if (done) foreach (string place in places) Tokens.ButtonNames.Use(ChromeIcons.PlaceKey(place)); return done; }

    // Both rails have their names or neither: where that takes nothing from the side panels and the centre, and each rail fits the window.
    // What the centre needs in truth is known once it stands there, and then the names go again if they push the window's edge out.
    private readonly List<(Control Rail, NameGroup Names)> rails = new(); private bool railNames; private float railsNamed;
    private bool RailsFit() => railNames && root!.GetCombinedMinimumSize().X - rails.Sum(rail => rail.Rail.GetCombinedMinimumSize().X) + railsNamed <= Window.X + .5f;
    private void NameRails(Vector2 window, float edge, FrameFit.SidePanel? left, FrameFit.SidePanel? right)
    {
        railNames = false; if (window.X <= 0 || rails.Count == 0) return;
        float bare = rails.Sum(rail => rail.Rail.GetCombinedMinimumSize().X); Vector2[] named = rails.Select(rail => rail.Names.Named()).ToArray();
        ((int, int, int) Widths, int Left) With(float wide)
        {
            int room = FrameFit.SideRoom(window.X, (int)Math.Ceiling(wide + edge), left, right); var widths = FrameFit.SidePanels(room, left, right, CentreLeast, Model.Asked);
            return (widths, room - widths.Left - widths.Right - CentreLeast(widths.Pane));
        }
        var with = With(railsNamed = named.Sum(rail => rail.X));
        railNames = with.Left >= 0 && with.Widths == With(bare).Widths && named.All(rail => rail.Y <= window.Y - 2 * Tokens.Px("bar.height"));
        foreach (var rail in rails) { rail.Names.Now(); root!.MinimumSizeChanged += rail.Names.Queue; }
    }

    private Control PanelBody(DockPanel panel, bool named)
    {
        var body = (VBoxContainer)Tight(new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill });
        var head = new MarginContainer(); body.AddChild(head);
        var title = ChromeWidgets.Text(panel.Title.ToUpperInvariant(), "MicroLabel");
        if (panel.Content.Content is INarrow or ScriptPanelHost) title.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        head.AddChild(title); head.Visible = named; // a drawer's own head has the name
        body.AddChild(new HSeparator()); body.AddChild(panel.Content);
        return body;
    }

    private int paneLeast = FrameFit.FreePaneMinWidth;
    private int CentreLeast(int pane) => Model.CentreLeast(pane, PairLeast);
    // The pair's two views and, where they stand side by side, the strip between them with the bar that it scrolls by.
    private int PairLeast => Model.PairLeast + (seam == null || Model.PairArrangement != "side" ? 0
        : (int)Math.Ceiling(seam.GetCombinedMinimumSize().X + GetThemeStylebox("scroll", "VScrollBar").GetMinimumSize().X));

    // The sides whose open panel found no room in the frame as it was last built.
    private readonly HashSet<DockSide> away = new();

    // The width that the panel at a side would like beside the views; null while the dock is its rail alone.
    private FrameFit.SidePanel? Wanted(DockSide side, DockPanel? open)
    {
        if (open == null) return null;
        Vector2 window = Window; int token = Tokens.Px("dock.width");
        // A row of the window's own opened it: the dock is as wide as it was before.
        if (stands is { } kept && kept.Side == side && kept.Id == open.Id) return new FrameFit.SidePanel(kept.Width, kept.Width, kept.Width, false);
        // A side dock is at most DockShare of the window, so the pair keeps its room, and below the reference window it gives way first
        // (the owner's item of 1 December 2026: FrameFit.SideDockWidth). One that is pinned in a small window has a readable width.
        int rule = FrameFit.SideDockWidth(token, window.X, window.Y, DockShare);
        return FrameFit.SidePanelOf(rule, token, open.Draws || Folds(side), Sizes.Width(Workspace, open.Id));
    }

    private HBoxContainer SideRail(DockSide side)
    {
        var row = (HBoxContainer)Tight(new HBoxContainer { Name = side + "Dock" });
        var rail = new PanelContainer { ThemeTypeVariation = side == DockSide.Left ? "DockLeft" : "DockRight", CustomMinimumSize = new Vector2(Tokens.Px("rail.width"), 0) };
        var buttons = new VBoxContainer(); rail.AddChild(buttons);
        // A narrow window keeps the pair whole: the right dock's panel folds to its rail first, then the left's. The
        // open panel stays open in the model and returns when the window is wide enough. B31: an explicit open (a rail press,
        // a row that opens the panel) shows the panel over the fold. K2: the icon of a panel that is not on the screen is not lit.
        foreach (DockPanel panel in dockPanels.Where(p => p.Side == side))
        {
            Button button = ChromeWidgets.Tool(panel.Glyph, panel.Title, true); ChromeIcons.NamedPlace(button, panel.Glyph, Tokens, Tokens.Px("icon.medium"), "dock." + panel.Id, panel.Title);
            button.SetMeta("dock_panel", panel.Id);
            button.Name = "DockRail_" + panel.Id.Replace('.', '_'); // a script's click_control finds the rail button by name
            button.Pressed += () =>
            {
                stands = null;
                if (drawer is { } open && open.Id == panel.Id) { CloseDrawer(); Used(true, "dock." + panel.Id); }
                else Used(Model.PressRail(side, panel.Id, Folds(side) && !Sizes.Pinned(Workspace, panel.Id), away.Contains(side)), "dock." + panel.Id);
            };
            buttons.AddChild(button); dockTabs[panel.Id] = (button, panel.Title);
            if (badges.ContainsKey(panel.Id)) { Label badge = BadgeLabel(panel.Id); badge.MouseFilter = MouseFilterEnum.Ignore; button.AddChild(badge); badge.AnchorLeft = badge.AnchorRight = .5f; badge.OffsetLeft = Tokens.Px("rail.width") * .05f; }
        }
        rails.Add((rail, NameGroup.On(rail, null, RailsFit)));
        row.AddChild(rail);
        return row;
    }

    // The shown panel beside its rail: `width` is what it has, `most` what it and the centre have together.
    private void SideDock(HBoxContainer row, DockSide side, DockPanel? open, FrameFit.SidePanel? wanted, int width, int most)
    {
        if (width == 0 || open == null || wanted is not { Least: var least }) return;
        PanelContainer holder = SideBox(open, side, width, Folds(side) ? DrawerHead(open, side, over: false) : null);
        // At the right the panel stands before the rail.
        row.AddChild(holder); if (side == DockSide.Right) row.MoveChild(holder, 0);
        var grip = new DockGrip(side, () => (int)holder.CustomMinimumSize.X, wide =>
            holder.CustomMinimumSize = new Vector2(Math.Clamp(wide, least, Math.Max(width, most - CentreLeast(paneLeast))), 0), () => KeepWidth(side, open, holder));
        row.AddChild(grip); if (side == DockSide.Right) row.MoveChild(grip, 0);
    }

    // A side panel's box, beside its rail or in the drawer. A panel wider or taller than it scrolls in it; it never pushes the frame
    // past the window.
    private PanelContainer SideBox(DockPanel open, DockSide side, int width, Control? head)
    {
        dockTabs[open.Id].Tab.SetPressedNoSignal(true);
        var holder = new PanelContainer { ThemeTypeVariation = side == DockSide.Left ? "DockLeft" : "DockRight", CustomMinimumSize = new Vector2(width, 0) };
        var scroll = new ScrollContainer { Name = "DockScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Auto, VerticalScrollMode = ScrollContainer.ScrollMode.Auto, SizeFlagsVertical = SizeFlags.ExpandFill };
        Upright(scroll);
        Control panelBody = PanelBody(open, head == null); panelBody.SizeFlagsHorizontal = SizeFlags.ExpandFill; scroll.AddChild(panelBody);
        if (open.Content.Content is INarrow fits) fits.Narrow(width - 2 * FrameFit.RingWidth(Tokens.Px("focus.width")) < FrameFit.SideDockContentLeast(Tokens.Px("dock.width")));
        if (head != null) { var column = Tight(new VBoxContainer()); column.AddChild(head); column.AddChild(scroll); holder.AddChild(column); }
        else holder.AddChild(scroll);
        layoutCells[LayoutPreviews.DockKind + ":" + open.Id] = holder;
        return Ringed(holder);
    }

    // Without a vertical bar of its own a ScrollContainer turns the wheel sideways. In a narrow dock that happened as soon as
    // the list inside had reached its end, and the panel's buttons went out of sight. Shift and the wheel, or the bar, still do it.
    private static void Upright(ScrollContainer scroll) => scroll.GuiInput += input =>
    {
        if (input is InputEventMouseButton { ButtonIndex: MouseButton.WheelUp or MouseButton.WheelDown, ShiftPressed: false } && !scroll.GetVScrollBar().Visible) scroll.AcceptEvent();
    };

    // The bottom dock and its natural height. Its open panel takes at most a quarter of the window's height, and less
    // when the window is too low for the pair's openings (D02-CU-05): it gives way down to two status lines.
    private (Control Dock, Func<int> Natural, Func<IReadOnlyList<int>>? Lines) BottomDock()
    {
        DockState state = Model.Docks[DockSide.Bottom];
        var holder = new PanelContainer { Name = "BottomDock", ThemeTypeVariation = "DockBottom" };
        var column = (VBoxContainer)Tight(new VBoxContainer()); holder.AddChild(column);
        var tabs = new HBoxContainer { CustomMinimumSize = new Vector2(0, Tokens.Px("status.height")) }; column.AddChild(tabs);
        foreach (DockPanel panel in dockPanels.Where(p => p.Side == DockSide.Bottom))
        {
            Button tab = ChromeWidgets.Tool(panel.Title, panel.Title, true, "TabButton");
            tab.SetPressedNoSignal(state.Open == panel.Id); tab.SetMeta("dock_panel", panel.Id);
            tab.Name = "DockTab_" + panel.Id.Replace('.', '_'); // a script's click_control finds the tab by name
            tab.Pressed += () => Used(Model.ToggleDock(DockSide.Bottom, panel.Id), "dock." + panel.Id);
            ChromeIcons.NamedPlace(tab, panel.Glyph, Tokens, Tokens.Px("icon.small"), "dock." + panel.Id, panel.Title);
            tabs.AddChild(tab); dockTabs[panel.Id] = (tab, panel.Title);
            if (badges.ContainsKey(panel.Id)) { Label badge = BadgeLabel(panel.Id); badge.MouseFilter = MouseFilterEnum.Pass; tabs.AddChild(badge); }
        }
        if (dockPanels.FirstOrDefault(p => p.Side == DockSide.Bottom && p.Id == state.Open) is { } open)
        {
            // At most a quarter of the window's height, so the pair keeps its room in a low window.
            int bodyHeight = FrameFit.BottomDockBody(Tokens.Px("dock.height"), Window.Y);
            int bodyFloor = Math.Min(bodyHeight, 2 * Tokens.Px("status.height"));
            var body = new MarginContainer { CustomMinimumSize = new Vector2(0, bodyFloor), SizeFlagsVertical = SizeFlags.ExpandFill };
            var scroll = new ScrollContainer { Name = "DockScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Auto, VerticalScrollMode = ScrollContainer.ScrollMode.Auto };
            open.Content.SizeFlagsHorizontal = SizeFlags.ExpandFill; open.Content.SizeFlagsVertical = SizeFlags.ExpandFill; scroll.AddChild(open.Content);
            body.AddChild(scroll); column.AddChild(new HSeparator()); column.AddChild(body);
            layoutCells[LayoutPreviews.DockKind + ":" + open.Id] = holder;
            // The Console is created on entry. A feedback list already scrolls inside its tools, so only
            // that list gets a vertical bar. Reserve the track before measuring the rows beside it.
            FeedbackPanel? feedback = null;
            void Measure() => (holder.GetParent() as Container)?.QueueSort();
            scroll.Ready += () =>
            {
                Control content = open.Content.Content;
                feedback = content as FeedbackPanel ?? content.GetChildren().OfType<FeedbackPanel>().FirstOrDefault();
                Control rows = feedback?.List ?? content;
                if (feedback != null && rows.GetParent() is ScrollContainer list)
                {
                    scroll.VerticalScrollMode = ScrollContainer.ScrollMode.Disabled;
                    list.VerticalScrollMode = ScrollContainer.ScrollMode.Reserve;
                    list.CustomMinimumSize = new Vector2(0, Tokens.Px("row.height"));
                }
                else if (content is CapMapPanel) scroll.VerticalScrollMode = ScrollContainer.ScrollMode.Reserve;
                rows.MinimumSizeChanged += Measure;
                scroll.TreeExiting += () => { if (IsInstanceValid(rows)) rows.MinimumSizeChanged -= Measure; };
                Measure();
            };
            scroll.Resized += Measure;
            float Tabs() => holder.GetCombinedMinimumSize().Y - body.GetCombinedMinimumSize().Y;
            IReadOnlyList<int> Lines()
            {
                float fixedHeight = Tabs() + body.GetThemeConstant("margin_top") + body.GetThemeConstant("margin_bottom");
                if (scroll.GetHScrollBar().Visible) fixedHeight += scroll.GetHScrollBar().GetCombinedMinimumSize().Y;
                if (feedback is { Visible: true } panel && panel.List.GetParent() is ScrollContainer list)
                {
                    fixedHeight += open.Content.GetCombinedMinimumSize().Y - list.GetCombinedMinimumSize().Y;
                    return FitScroll.LineEnds(panel.List, fixedHeight, rows: true);
                }
                return FitScroll.LineEnds(open.Content, fixedHeight);
            }
            return (Ringed(holder), () => (int)Math.Ceiling(Tabs() + bodyHeight), Lines);
        }
        return (Ringed(holder), () => (int)Math.Ceiling(holder.GetCombinedMinimumSize().Y), null);
    }

    // B18c: Local's opening on top and its content in a scroll below, so an open section never covers the opening.
    private Control LocalWrap(Control? content)
    {
        var layout = localLayout = new LocalOpeningLayout(this, content) { Name = "LocalDrawn" };
        var scroll = new ScrollContainer { Name = "LocalScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
        layout.AddChild(layout.Place); layout.AddChild(scroll);
        if (content != null) { content.SizeFlagsHorizontal = SizeFlags.ExpandFill; scroll.AddChild(content); }
        return layout;
    }

    private readonly HashSet<string> unfoldedNumbers = new(StringComparer.Ordinal);
    private ViewFrame View(string name, Control? content)
    {
        var view = new ViewFrame(name, Tokens) { ShowLabels = Labels, Unfolded = unfoldedNumbers };
        if (content != null) view.SetContent(content); else view.Slot.AddChild(ChromeWidgets.Empty("pane.close", "No view attached"));
        return view;
    }

    // The locked pair: both views, always, side by side or stacked.
    private Control PairControl()
    {
        bool side = Model.PairArrangement == "side";
        SplitContainer split = side ? new HSplitContainer() : new VSplitContainer();
        split.Name = "MainPair"; split.SizeFlagsVertical = SizeFlags.ExpandFill; split.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        Global.SizeFlagsStretchRatio = (float)Model.PairRatio; Local.SizeFlagsStretchRatio = (float)(1 - Model.PairRatio);
        split.AddChild(Global);
        if (seam != null)
        {
            BoxContainer edge = (BoxContainer)Tight(side ? new HBoxContainer() : new VBoxContainer()); edge.Name = "PairSeam";
            edge.SizeFlagsHorizontal = SizeFlags.ExpandFill; edge.SizeFlagsVertical = SizeFlags.ExpandFill; edge.SizeFlagsStretchRatio = (float)(1 - Model.PairRatio);
            (seam as IPairSeam)?.Arrange(side);
            // Side by side, the seam's column scrolls when the window is lower than its readouts.
            if (side)
            {
                var seamScroll = new ScrollContainer { Name = "SeamScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, VerticalScrollMode = ScrollContainer.ScrollMode.Auto };
                seam.SizeFlagsVertical = SizeFlags.ExpandFill; seamScroll.AddChild(seam); edge.AddChild(seamScroll);
            }
            // Stacked, it gives way to Local's picture: it is as long as the pair is wide, or a column, and would push the window's edge out.
            else
            {
                var column = new FitColumn { Name = "SeamColumn", SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill }; edge.AddChild(column);
                var seamScroll = new FitScroll(seam, "SeamScroll", Tokens.Px("status.height")); column.Add(seamScroll, seamScroll.NaturalHeight);
                column.Add(Local, () => (int)Math.Floor(column.Size.Y * (1 - FrameFit.PairShare)), main: true);
            }
            if (side) edge.AddChild(Local);
            split.AddChild(edge);
        }
        else split.AddChild(Local);
        split.DragEnded += () => { if (!Model.SetPairArrangement(Model.PairArrangement, Math.Clamp(Ratio(split), .2, .8))) dirty = true; };
        TellDrag(split);
        PairTools(side, true);
        if (Of(Parts.Rail, pairHead) is not { } over) return split;
        // The head over the pair (the rail) scrolls in its part and gives way before the views' openings do.
        var body = new FitColumn { Name = "PairBody", SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill };
        var head = new FitScroll(over, "PairHeadScroll", Tokens.Px("status.height"));
        body.Add(head, head.NaturalHeight); body.Add(split, pairWant, main: true);
        return body;
    }

    // What the pair does as one, among the tools of Local. The picture in the corner has one arrangement.
    private void PairTools(bool side, bool arranges)
    {
        int icon = Tokens.Px("icon.small");
        if (arranges)
        {
            Button arrange = ChromeWidgets.Tool("", side ? "Stack Global over Local" : "Put Global and Local side by side"); ChromeIcons.NamedPlace(arrange, side ? "pair.stacked" : "pair.side", Tokens, icon, side ? "stacked" : "side", "");
            arrange.Pressed += () => Used(Model.SetPairArrangement(side ? "stacked" : "side", Model.PairRatio), "side", "stacked");
            Local.Tools.AddChild(arrange);
        }
        Button maximise = ChromeWidgets.Tool("", Hint(Model.PairMaximised ? "Restore the other panes" : "Maximise the pair", "workspace.set", "layout:maximise"), true); ChromeIcons.NamedPlace(maximise, Model.PairMaximised ? "pair.restore" : "pair.maximise", Tokens, icon, Model.PairMaximised ? "restore" : "maximise", "");
        maximise.SetPressedNoSignal(Model.PairMaximised); maximise.Pressed += () => Used(Model.SetPairMaximised(!Model.PairMaximised), "maximise", "restore");
        Button focus = ChromeWidgets.Tool("", Hint(Model.FocusMode ? "Leave focus mode" : "Focus mode: only the pair", "workspace.set", "layout:focus"), true); ChromeIcons.Apply(focus, "workspace.set", Tokens, icon, "focus");
        focus.SetPressedNoSignal(Model.FocusMode); focus.Pressed += () => Used(Model.SetFocusMode(!Model.FocusMode), "focus");
        Local.Tools.AddChild(maximise); Local.Tools.AddChild(focus);
    }

    // A room that is not made for the pair (ADR-D01.36): its work fills the window, and the two views are one live picture beside it, with the
    // panes of their own side under them.
    private Control Cornered(PaneNode work, PaneNode views, IReadOnlyList<PaneNode> under)
    {
        var row = new HBoxContainer { Name = "RoomWork", SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill }; row.AddThemeConstantOverride("separation", FrameFit.Divider);
        Control fills = Node(work); fills.SizeFlagsStretchRatio = 1 - FrameFit.CornerShare; row.AddChild(fills);
        var column = new FitColumn { Name = "PairCorner", SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsStretchRatio = FrameFit.CornerShare }; row.AddChild(column);
        var picture = (VBoxContainer)Tight(new VBoxContainer { Name = "MainPair", SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill });
        foreach (ViewFrame view in new[] { Global, Local }) { view.SizeFlagsStretchRatio = 1; view.Slot.CustomMinimumSize = new Vector2(0, FrameFit.CornerSlot); picture.AddChild(view); }
        PairTools(false, false); paneGroups.Add((picture, views)); column.Add(picture, main: true);
        foreach (PaneNode group in under) column.Add(Node(group), () => (int)(column.Size.Y * FrameFit.UnderShare / under.Count));
        return row;
    }

    // One press on the picture in the corner brings the views back to their full size, and one on the large pair gives the room to its work
    // again. The button lies on the upper right of Global's opening, as its marks lie on the upper left, and its press is none on the view.
    public const string PairPlaceButton = "PairPlace";
    private void PlaceButton(bool small, bool beside)
    {
        if (!small && (!beside || Rooms.Of(Workspace) is null or Room.Solve)) return;
        Button move = ChromeWidgets.Tool("", small ? "Bring the main views back to their full size" : "Put the main views in the corner, beside this room's work"); move.Name = PairPlaceButton;
        ChromeIcons.NamedPlace(move, small ? "pair.maximise" : "pair.restore", Tokens, Tokens.Px("icon.small"), small ? "pair.large" : "pair.corner", small ? "Full size" : "Corner");
        move.Pressed += () => Used(Model.SetPairPlace(small ? "main" : "corner"), "pair.large", "pair.corner");
        Global.Slot.AddChild(move); move.SetAnchorsAndOffsetsPreset(LayoutPreset.TopRight, LayoutPresetMode.Minsize, Tokens.Px("space.2")); move.GrowHorizontal = GrowDirection.Begin;
    }

    private Control Node(PaneNode node)
    {
        node = node.Seen(Model.Gone) ?? node;
        if (node.IsSplit)
        {
            SplitContainer split = node.Horizontal ? new HSplitContainer() : new VSplitContainer();
            split.SizeFlagsVertical = SizeFlags.ExpandFill; split.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            Control a = Node(node.A!), b = Node(node.B!);
            a.SizeFlagsStretchRatio = (float)node.Ratio; b.SizeFlagsStretchRatio = (float)(1 - node.Ratio);
            split.AddChild(a); split.AddChild(b);
            split.DragEnded += () => Model.Resize(node, Ratio(split));
            TellDrag(split);
            return split;
        }
        if (node.Tabs.Contains(FrameModel.Pair)) { Control pair = PairControl(); paneGroups.Add((pair, node)); return pair; }
        // D02-CU-05/06: a free pane beside the pair (a peer pane, a preview) has a least width and scrolls its contents
        // inside it, so its contents never widen the frame past the window; its tab row clips.
        var group = (VBoxContainer)Tight(new VBoxContainer { SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill, CustomMinimumSize = new Vector2(paneLeast, 0) });
        var head = new PanelContainer { ThemeTypeVariation = "BarTop", CustomMinimumSize = new Vector2(0, Tokens.Px("status.height")) }; group.AddChild(head);
        var tabClip = new ScrollContainer { Name = "PaneTabsClip", HorizontalScrollMode = ScrollContainer.ScrollMode.ShowNever, VerticalScrollMode = ScrollContainer.ScrollMode.Disabled };
        var paneHead = new HBoxContainer(); head.AddChild(paneHead);
        tabClip.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        paneHead.AddChild(tabClip);
        var tabs = new HBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; tabClip.AddChild(tabs);
        string active = node.Tabs[Math.Clamp(node.Active, 0, node.Tabs.Count - 1)]; string[] there = node.Tabs.Where(id => !Model.Gone(id)).ToArray(); if (there.Length > 0 && !there.Contains(active)) active = there[0];
        foreach (string id in there.Length > 0 ? there : node.Tabs.ToArray())
        {
            Button tab = ChromeWidgets.Tool(PaneName(id), PaneName(id), true, "TabButton");
            tab.SetPressedNoSignal(id == active); tab.SetMeta("pane", id);
            tab.Pressed += () => Model.Activate(id);
            tabs.AddChild(tab);
            if (PaneDrags) PaneDrag.Follow(tab, id);
        }
        var rest = new Control { SizeFlagsHorizontal = SizeFlags.ExpandFill }; tabs.AddChild(rest);
        // ADR-D03.3: a tab, and the empty part of the head for the shown pane, start a pane drag.
        paneGroups.Add((group, node));
        layoutCells[LayoutPreviews.PaneKind + ":" + string.Join("+", node.Tabs)] = group;
        if (PaneDrags) PaneDrag.Follow(rest, active);
        // ADR-D03 C4 (ADR-D01.39, .51; D03-F-13, D03-S-16, D03-F-20): the pane's head is its only frame, so it carries
        // the frame-wide marks beside its binding chip.
        if (PaneMarksShown)
        {
            var paneMarks = new HBoxContainer { Name = "PaneMarks", MouseFilter = MouseFilterEnum.Ignore };
            paneMarks.SetMeta("pane", active);
            tabs.AddChild(paneMarks); paneMarkRows.Add(paneMarks); FillPaneMarks(paneMarks);
        }
        // ADR-D01.42: the shown free view names its source beside the close button.
        if (panes.TryGetValue(active, out Pane? bound) && bound.Binding is { } binding) tabs.AddChild(new BindingChip(active, binding));
        Button close = ChromeWidgets.Tool("", "Close " + PaneName(active)); ChromeIcons.Apply(close, "view.close", Tokens, Tokens.Px("icon.small")); close.Pressed += () => { if (Model.Close(active)) Tokens.ButtonNames.Use("view.close"); }; paneHead.AddChild(close);
        var body = new PanelContainer { SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill, ClipContents = true };
        group.AddChild(body);
        if (OpenGround && panes.TryGetValue(active, out Pane? drawn) && drawn.Openings != null) body.ThemeTypeVariation = "FrameOpen";
        ScrollContainer scroll = active == "steps" ? new StepsScroll() : new ScrollContainer();
        scroll.Name = "PaneScroll";
        if (!panes.ContainsKey(active)) Astray(active);
        Control content = panes.TryGetValue(active, out Pane? pane) ? pane.Content : ChromeWidgets.Empty("pane.close", PaneName(active) + PaneNotOpen);
        content.SizeFlagsHorizontal = SizeFlags.ExpandFill; content.SizeFlagsVertical = SizeFlags.ExpandFill;
        if (scroll is StepsScroll)
        {
            // One scroll for the whole column, including Cleanup, Preview and Undo. Reserve its track before
            // wrapped rows measure their height, even in a window that only just needs a bar.
            content.SizeFlagsVertical = SizeFlags.ShrinkBegin;
            scroll.VerticalScrollMode = ScrollContainer.ScrollMode.Reserve;
            scroll.FollowFocus = true;
            scroll.FocusMode = FocusModeEnum.All;
            scroll.GuiInput += input =>
            {
                if (!scroll.HasFocus() || input is not InputEventKey { Pressed: true, CtrlPressed: false, AltPressed: false, MetaPressed: false } key) return;
                var bar = scroll.GetVScrollBar();
                int page = Math.Max(1, (int)bar.Page - Tokens.Px("status.height"));
                switch (key.Keycode)
                {
                    case Key.Home: scroll.ScrollVertical = 0; break;
                    case Key.End: scroll.ScrollVertical = (int)Math.Ceiling(bar.MaxValue); break;
                    case Key.Pageup: scroll.ScrollVertical -= page; break;
                    case Key.Pagedown: scroll.ScrollVertical += page; break;
                    default: return;
                }
                scroll.AcceptEvent();
            };
        }
        scroll.AddChild(content); body.AddChild(scroll); Ringed(body);
        if (pane != null) paneScrolls[active] = scroll;
        return group;
    }

    // ADR-D03.3: a pane or tab drag draws its drop zones (PaneDragLayer). Off by default: a host turns it on (the
    // product shell with --d02 only) and the frame is built again; with it off a tab only shows its pane, as before.
    public bool PaneDrags
    {
        get => paneDrags;
        set { if (value != paneDrags) { paneDrags = value; dirty = true; } }
    }
    private bool paneDrags;
    private PaneDragLayer? paneDrag;
    public PaneDragLayer PaneDrag
    {
        get { if (paneDrag == null) { paneDrag = new PaneDragLayer(this); AddChild(paneDrag); } return paneDrag; }
    }
    // The centre's groups as the frame last made them: the pair, and each group of free panes.
    private readonly List<(Control Area, PaneNode Group)> paneGroups = new();
    // Where a dragged pane can drop: each group on screen, by the pane a drop there is made on. That is the group's
    // shown pane, or another of its tabs where the shown one is the pane dragged, so a tab can leave its own group.
    public IEnumerable<(Control Area, string Target)> PaneTargets(string dragged)
    {
        foreach ((Control over, PaneNode group) in paneGroups)
        {
            if (!IsInstanceValid(over) || !over.IsVisibleInTree() || group.Tabs.Count == 0) continue;
            string shown = group.Tabs[Math.Clamp(group.Active, 0, group.Tabs.Count - 1)];
            yield return (over, shown != dragged ? shown : group.Tabs.FirstOrDefault(tab => tab != dragged) ?? shown);
        }
    }
    // A pane's name as the frame's lines say it.
    public string PaneTitle(string id) => id == FrameModel.Pair ? "the views" : panes.TryGetValue(id, out Pane? pane) ? pane.Title : id;

    // ADR-D03 C5: the name of the element under the pointer in either main view (the host's pick), or null.
    public Func<string?>? HoverName { get; set; }

    // The hovered element changed: both main views compose their status lines again.
    public void RefreshHover()
    {
        foreach (ViewFrame? view in new[] { Global, Local })
            if (view != null && IsInstanceValid(view)) view.RefreshStatus();
    }

    // ADR-D03 C4: the marks of the whole frame (the Explore state, the practice copy and non-standard colours), as
    // Global's frame shows them, which every free and preview pane's head repeats with the same mark control and words.
    public static readonly IReadOnlyList<string> PaneMarkSlots = new[] { ColourMark.Slot };
    private readonly List<HBoxContainer> paneMarkRows = new();
    private bool paneMarksQueued, paneMarksShown;

    // Off by default: a host turns the pane heads' marks on (the product shell with --d02 only), and the frame is built
    // again with them; with it off no pane head carries a mark, as before ADR-D03.
    public bool PaneMarksShown
    {
        get => paneMarksShown;
        set { if (value != paneMarksShown) { paneMarksShown = value; dirty = true; } }
    }

    // The host sets a mark's slot after adding it, so the heads are filled once the frame's marks have settled.
    private void QueuePaneMarks()
    {
        if (paneMarksQueued) return;
        paneMarksQueued = true;
        Callable.From(() =>
        {
            paneMarksQueued = false;
            paneMarkRows.RemoveAll(row => !IsInstanceValid(row) || row.IsQueuedForDeletion());
            foreach (HBoxContainer row in paneMarkRows) FillPaneMarks(row);
        }).CallDeferred();
    }

    // The frame-wide marks Global shows now, in its order.
    public IReadOnlyList<ViewMark> PaneMarks() => Global == null || !IsInstanceValid(Global) ? Array.Empty<ViewMark>()
        : Global.Shown.Where(shown => IsInstanceValid(shown.Chip) && !shown.Chip.IsQueuedForDeletion() && shown.Chip.HasMeta("slot")
            && PaneMarkSlots.Contains(shown.Chip.GetMeta("slot").AsString())).Select(shown => shown.Mark).ToArray();

    private void FillPaneMarks(HBoxContainer row)
    {
        foreach (Node child in row.GetChildren()) { row.RemoveChild(child); child.QueueFree(); }
        foreach (ViewMark mark in PaneMarks())
        {
            PanelContainer chip = ViewFrame.MarkChip(Tokens, Labels, mark);
            chip.Name = "PaneMark"; chip.SetMeta("words", mark.Words);
            row.AddChild(chip);
        }
    }

    public override void _EnterTree() { GetViewport().GuiFocusChanged += FocusMoved; PartStyles.Changed += StyleChanged; Dress(); StyleChanged(); }
    private void FocusMoved(Control _) => LookAtKeys();

    public override void _ExitTree()
    {
        GetViewport().GuiFocusChanged -= FocusMoved; PartStyles.Changed -= StyleChanged; below.Take(null); above.Take(null); if (safeLook) PartStyles.Guard(null);
        // The bar is made and laid anew when the frame comes back.
        BarBack(); barFor.Goes(); dirty = true;
        // Contents belong to their host; release them before the frame is freed.
        foreach (DockPanel panel in dockPanels) ChromeWidgets.Detach(panel.Content);
        foreach (Pane pane in panes.Values) ChromeWidgets.Detach(pane.Content);
        ChromeWidgets.Detach(globalContent); ChromeWidgets.Detach(localContent);
        ChromeWidgets.Detach(documentRow);
    }
}

// The ground of a frame over a transparent window: the window colour everywhere but the opening.
internal sealed partial class GroundMask : Control
{
    private readonly ChromeFrame frame; private Rect2 last, lastLocal;
    private Rect2[] free = Array.Empty<Rect2>(); private IReadOnlyList<PaneRect> beside = Array.Empty<PaneRect>();
    public GroundMask(ChromeFrame frame) { this.frame = frame; Name = "GroundMask"; MouseFilter = MouseFilterEnum.Ignore; }

    public override void _Process(double delta)
    {
        Rect2 now = frame.Opening, local = frame.LocalOpening;
        Rect2[] openings = frame.FreeOpenings.ToArray();
        if (now != last || local != lastLocal || !free.SequenceEqual(openings) || !ReferenceEquals(beside, frame.BesideViews))
        {
            last = now; lastLocal = local; free = openings; beside = frame.BesideViews; QueueRedraw();
            frame.OpeningsAt(free.Where(open => open.HasArea()).Select(open => At(open)).ToArray());
        }
    }

    private PaneRect At(Rect2 open) { Vector2 at = open.Position - GlobalPosition; return new PaneRect((int)Math.Round(at.X), (int)Math.Round(at.Y), (int)Math.Floor(open.Size.X), (int)Math.Floor(open.Size.Y)); }

    // B18c: the ground with both openings cut out, Global's and Local's (ViewPanes.Ground).
    public override void _Draw()
    {
        Color ground = frame.Tokens.C("window.background");
        var all = new PaneRect(0, 0, (int)Math.Ceiling(Size.X), (int)Math.Ceiling(Size.Y));
        var holes = new List<PaneRect>();
        void Cut(Rect2 open)
        {
            if (open.HasArea()) holes.Add(At(open));
        }
        foreach (Rect2 open in new[] { last, lastLocal }) Cut(open);
        foreach (Rect2 open in free) Cut(open);
        foreach (PaneRect piece in ViewPanes.Ground(all, holes)) DrawRect(new Rect2(piece.X, piece.Y, piece.Width, piece.Height), ground);
        // K0: what of an opening lies outside the outline that the style gives its view.
        foreach (PaneRect piece in beside) DrawRect(new Rect2(piece.X, piece.Y, piece.Width, piece.Height), ground);
    }
}

// B18c: Local's slot with the host's drawing on top (the opening) and Local's content below it.
internal sealed partial class LocalOpeningLayout : Container
{
    private readonly ChromeFrame frame;
    public Control Opening { get; } = new() { Name = "LocalOpening", MouseFilter = MouseFilterEnum.Pass };
    public RoundPlace Place { get; }
    // K2 P7: what stands below the opening. The opening has all that this does not need, so it is laid out again when that changes.
    private readonly Control? content;
    public LocalOpeningLayout(ChromeFrame frame, Control? content)
    {
        this.frame = frame; this.content = content; MouseFilter = MouseFilterEnum.Pass; Place = new RoundPlace(Opening);
        // It is made anew with the frame, so it hears of the hidden Local only while it stands.
        TreeEntered += () => frame.LocalHide.Changed += QueueSort; TreeExiting += () => frame.LocalHide.Changed -= QueueSort;
        if (content == null) return;
        void Again() { if (IsInstanceValid(this)) QueueSort(); }
        TreeEntered += () => { content.MinimumSizeChanged += Again; Again(); };
        TreeExiting += () => { if (IsInstanceValid(content)) content.MinimumSizeChanged -= Again; };
    }

    public override void _Notification(int what)
    {
        if (what != NotificationSortChildren || GetChildCount() < 2) return;
        int need = content != null && IsInstanceValid(content) && content.Visible ? (int)Math.Ceiling(content.GetCombinedMinimumSize().Y) : 0;
        int wanted = ViewPanes.OpeningHeight((int)Size.X, (int)Size.Y, frame.LocalOpen, need), height = steady.Next(wanted, (int)Size.Y, Held);
        FitChildInRect(GetChild<Control>(0), new Rect2(0, 0, Size.X, height));
        // Where nothing is drawn, the panel begins below the band of special states.
        int below = Math.Max(height, frame.Local.Covered);
        FitChildInRect(GetChild<Control>(1), new Rect2(0, below, Size.X, Math.Max(0, Size.Y - below)));
    }

    private readonly ViewPanes.SteadyHeight steady = new();
    private bool Held => Input.GetMouseButtonMask() != 0 || frame.LocalBusy();

    public override void _Process(double delta)
    {
        if (steady.Waits && !Held) QueueSort();
    }
}

// Home, End and the page keys belong to the focused Steps pane even when Local has a raw view.
internal sealed partial class StepsScroll : ScrollContainer, IOwnKeys { }

// D02-CU-05/06: a column that always fits its height (FrameFit.Heights). Each child is a part with a natural height
// (by default its own minimum) and a floor (its own minimum); the main child takes what is left, at least its floor.
// The column asks its parent only for the floors, so what its parts hold never lengthens the frame past the window.
internal sealed partial class FitColumn : Container
{
    private readonly Dictionary<Control, Func<int>> naturals = new();
    private readonly Dictionary<Control, Func<IReadOnlyList<int>>> ends = new();
    private Control? main;

    // `lines`: where the part's lines end, for one that gives way by whole lines.
    public void Add(Control child, Func<int>? natural = null, bool main = false, Func<IReadOnlyList<int>>? lines = null)
    {
        AddChild(child);
        if (natural != null) naturals[child] = natural;
        if (lines != null) ends[child] = lines;
        if (main) this.main = child;
    }

    public bool IsMain(Control part) => part == main;

    private List<Control> Parts() => GetChildren().OfType<Control>().Where(c => c.Visible && !c.IsSetAsTopLevel()).ToList();

    // What the parts would like together: each part's natural height, at least its floor.
    public int NaturalHeight() => Parts().Sum(part =>
    {
        int floor = (int)Math.Ceiling(part.GetCombinedMinimumSize().Y);
        return naturals.TryGetValue(part, out Func<int>? natural) ? Math.Max(floor, natural()) : floor;
    });

    public override Vector2 _GetMinimumSize()
    {
        float width = 0, height = 0;
        foreach (Control part in Parts())
        {
            Vector2 min = part.GetCombinedMinimumSize();
            width = Math.Max(width, min.X); height += min.Y;
        }
        return new Vector2(width, height);
    }

    public override void _Notification(int what)
    {
        if (what != NotificationSortChildren) return;
        List<Control> parts = Parts();
        var sizes = parts.Select(part =>
        {
            int floor = (int)Math.Ceiling(part.GetCombinedMinimumSize().Y);
            return new FrameFit.Part(naturals.TryGetValue(part, out Func<int>? natural) ? Math.Max(floor, natural()) : floor, floor, ends.GetValueOrDefault(part)?.Invoke());
        }).ToList();
        int[] heights = FrameFit.Heights(sizes, main == null ? -1 : parts.IndexOf(main), (int)Math.Floor(Size.Y));
        float y = 0;
        for (int i = 0; i < parts.Count; i++)
        {
            FitChildInRect(parts[i], new Rect2(0, y, Size.X, heights[i]));
            y += heights[i];
        }
    }
}

// D02-CU-05/06: a part of the frame that scrolls inside its room instead of widening or lengthening the frame. Its
// natural height is its content's least height (with a horizontal bar's when the content is wider than the part);
// its floor is one line, or the content's height when that is less.
internal sealed partial class FitScroll : ScrollContainer
{
    private readonly Control content;
    private readonly int floor;
    private int natural = -1;

    public FitScroll(Control content, string name, int floor)
    {
        Name = name; this.content = content; this.floor = floor;
        HorizontalScrollMode = ScrollMode.Auto; VerticalScrollMode = ScrollMode.Auto;
        content.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        AddChild(content);
        Settle();
    }

    public int NaturalHeight()
    {
        Vector2 min = content.GetCombinedMinimumSize();
        int bar = Size.X > 0 && min.X > Size.X + .5f ? (int)Math.Ceiling(GetHScrollBar().GetCombinedMinimumSize().Y) : 0;
        return (int)Math.Ceiling(min.Y) + bar;
    }

    // The heights at which the part ends below a whole line of its content.
    public IReadOnlyList<int> LineEnds() => LineEnds(content, NaturalHeight() - (int)Math.Ceiling(content.GetCombinedMinimumSize().Y));

    internal static IReadOnlyList<int> LineEnds(Control content, float top, bool rows = false) =>
        Ends(content, top, rows).Select(end => (int)Math.Ceiling(end)).ToArray();

    private static IEnumerable<float> Ends(Control part, float top, bool rows = false)
    {
        float high = part.GetCombinedMinimumSize().Y;
        // The map shares its row with a column of text. A line can end inside that row.
        if (part is HBoxContainer && part.GetNodeOrNull<VBoxContainer>("CapMapSide") is { } side)
            foreach (float end in Ends(side, top)) yield return end;
        if (part is VBoxContainer or PanelContainer or MarginContainer)
        {
            top += part switch { PanelContainer => part.GetThemeStylebox("panel").GetMargin(Side.Top), MarginContainer => part.GetThemeConstant("margin_top"), _ => 0 };
            foreach (Control child in part.GetChildren().OfType<Control>().Where(child => child.Visible))
            {
                if (rows) yield return top + child.GetCombinedMinimumSize().Y;
                else foreach (float end in Ends(child, top)) yield return end;
                if (part is VBoxContainer) top += child.GetCombinedMinimumSize().Y + part.GetThemeConstant("separation");
            }
            yield break;
        }
        int lines = Math.Max(1, part switch { HFlowContainer flow => flow.GetLineCount(), Label label => label.GetLineCount(), _ => 1 });
        int between = part is HFlowContainer ? part.GetThemeConstant("v_separation") : 0;
        for (int line = 1; line <= lines; line++) yield return top + (high + between) * line / lines - between;
    }

    // The content's height changed: the floor follows it, and the column lays its parts out again.
    private void Settle()
    {
        int now = NaturalHeight();
        if (now == natural) return;
        natural = now;
        CustomMinimumSize = new Vector2(0, Math.Min(floor, now));
        if (GetParent() is Container column) column.QueueSort();
    }

    public override void _Notification(int what)
    {
        if (what == NotificationSortChildren) Settle();
    }
}
