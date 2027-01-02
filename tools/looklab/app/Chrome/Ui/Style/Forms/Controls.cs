using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using Godot;

namespace Magic600.Chrome;

// The controls that the whole window shares, in the style that is in force (row S4 of docs/progress/1.0/k2-style-format.md). Its use, in six lines:
//   1. Whoever makes a resolver says once: Controls.Into(styles). From then on every form of the kind "nine" in a style's file is a ControlForm, whose file
//      says what ControlForms.cs describes. A form in code that a theme can lay under Godot's own controls is an IControlForm; give it a maker of its own.
//   2. Who shows a control does nothing. ChromeTheme.Build puts the forms into the theme, and a theme that stands follows each change of the style by itself.
//   3. What a control cannot know of itself its part says: ControlStates.Tell(field, PartStates.Wrong), and again with Rest when it is over.
//   4. Who draws an element by hand asks as for any part: PartStyles.Now.Form("el.switch") is IDrawnForm form, then form.Draw(this, look).
//   5. The button that starts the work of its part has ThemeTypeVariation = ControlSlots.MainButton, or MainTool where it was a ToolButton.
//   6. In `plain` none of this stands in the theme: its boxes are the flat ones of ChromeTheme, and no picture is baked.
public static class Controls
{
    public static void Into(StyleResolver styles) { ControlWear.Wake(); styles.Makers["nine"] = Make; GraphiteMounts.Into(styles); }
    public static IPartForm Make(string part, StyleForm form, StyleLook look) => new ControlForm(part, ControlRecipe.Read(part, form, look), (int)look.Size("inset"));
}

// A form that the theme can lay under a control of Godot's own: it draws one piece at the place that the control gives.
public interface IControlForm : IDrawnForm
{
    // `on` is the control, where it is known; cover says how much of the piece is seen.
    void Draw(Rid item, Rect2 at, ControlPiece piece, PartStates states, CanvasItem? on, float cover = 1);
    // Of a piece that has a size of its own: a grip, a switch, and how thick a line or the way of a slider is.
    PartSize SizeOf(ControlPiece piece);
    // The margins of the words, the same in every state, or null for those that the theme has.
    BakeEdges? Margins { get; }
    // The same of a small key.
    BakeEdges? SmallMargins => Margins;
    // The size of the words and whether they are heavy, the same in every state, or null for those that the theme has; and where the short name of a sign stands.
    int? Letters => null;
    bool Heavy => false;
    bool NamesBeside => false;
    // How wide the name at the left of a row is, where the style sets the row in one line.
    int? Beside => null;
    (double Apart, double Radius)? Holes => null;
    // Of a sheet: how dark what lies under it is, or null as in plain, and how far it comes down when it opens.
    double? Veil => null;
    bool TintsPart => false;
    int Falls => 0;
    // The ink of the words in these states, or null for `today`, the one that the theme has.
    Rgb? Words(PartStates states, Rgb today);
    // The body looks different with the focus, beside the line over it.
    bool FocusInBody { get; }
}

public sealed class ControlForm : IControlForm
{
    // Every form that holds pictures. They go a moment after the style that they belong to.
    private static readonly List<ControlForm> live = new();
    public static int Live => live.Count;

    private readonly string part; private readonly ControlRecipe recipe; private readonly int inset; private readonly Dictionary<(ControlPiece, PartStates), BakedBox> boxes = new(); private readonly HashSet<(ControlPiece, bool)> ahead = new();
    public ControlForm(string part, ControlRecipe recipe, int inset) { this.part = part; this.recipe = recipe; this.inset = inset; }

    public PartOutline Outline(PartSize size) => PartOutline.Box(size);
    public IReadOnlyList<PaneRect> Room(PartSize size)
    {
        BakeEdges at = recipe.Room ?? new BakeEdges(inset, inset, inset, inset); int across = Math.Min(at.Left, size.Width / 2), down = Math.Min(at.Top, size.Height / 2);
        return new[] { new PaneRect(across, down, Math.Max(0, size.Width - across - at.Right), Math.Max(0, size.Height - down - at.Bottom)) };
    }
    public PartPoint Point(string name, PartSize size) => new(size.Width / 2f, size.Height / 2f);
    public BakeEdges? Margins => recipe.Room;
    public BakeEdges? SmallMargins => recipe.Small;
    public int? Letters => recipe.Letters;
    public bool Heavy => recipe.Heavy;
    public bool NamesBeside => recipe.NamesBeside;
    public int? Beside => recipe.Beside;
    public (double Apart, double Radius)? Holes => recipe.Holes;
    public double? Veil => recipe.Veil;
    public bool TintsPart => recipe.TintsPart;
    public int Falls => recipe.Falls;
    public Rgb? Words(PartStates states, Rgb today) => recipe.Words(states, today);
    public PartSize SizeOf(ControlPiece piece) => recipe.SizeOf(piece);
    public bool FocusInBody => recipe.FocusInBody;

    // The whole element, for who draws it by hand. Many may stand on one canvas.
    public void Draw(CanvasItem on, in PartLook look)
    {
        Rid item = on.GetCanvasItem(); PartSize size = look.Size; PartStates states = look.States; double value = look.Values.Count > 0 ? look.Values[0] : 0; Rect2 at(ControlPiece piece) => recipe.Place(piece, size, value, states) is var r ? new Rect2(r.X, r.Y, r.Width, r.Height) : default;
        var all = new Rect2(0, 0, size.Width, size.Height); ControlPiece body = recipe.Element == "el.switch" ? ControlPiece.Plate : ControlPiece.Body; Draw(item, body == ControlPiece.Plate ? all : at(body), body, states, on);
        if (recipe.Element is "el.slider" or "el.progress") Draw(item, at(ControlPiece.Fill), ControlPiece.Fill, states, on);
        if (recipe.Element is "el.slider" or "el.scroll") Draw(item, at(ControlPiece.Grip), ControlPiece.Grip, states, on);
        if ((states & PartStates.Focus) != 0) Draw(item, all, ControlPiece.Ring, PartStates.Focus, on);
    }

    public void Draw(Rid item, Rect2 at, ControlPiece piece, PartStates states, CanvasItem? on, float cover = 1)
    {
        if (at.Size.X < 1 || at.Size.Y < 1) return;
        // The line of the focus goes around what is too thin to hold it.
        if (piece == ControlPiece.Ring) at = at.GrowIndividual(Thin(at.Size.X), Thin(at.Size.Y), Thin(at.Size.X), Thin(at.Size.Y));
        if (recipe.Element == "el.progress" && recipe.Holes is { } row && piece is ControlPiece.Body or ControlPiece.Fill) Row(item, at, piece, states, on, cover, row);
        One(item, at, piece, states, on, cover); Ahead(piece, on);
        // The bolt of a switch: at the right where it is on, at the left where it is off, and none where nobody knows.
        if (piece != ControlPiece.Plate || (states & PartStates.Waiting) != 0) return;
        bool right = (states & (PartStates.Chosen | PartStates.Locked)) != 0; PaneRect bolt = recipe.Place(ControlPiece.Grip, new PartSize((int)at.Size.X, (int)at.Size.Y), right ? 1 : 0);
        if (bolt.Width > 0 && bolt.Height > 0) One(item, new Rect2(at.Position + new Vector2(bolt.X, bolt.Y), bolt.Width, bolt.Height), ControlPiece.Grip, states, on, cover);
    }

    // One hole with nothing in it: dark, with the light on its lower edge.
    internal static void Hole(Rid item, Vector2 at, float radius, Color tone) { RenderingServer.CanvasItemAddCircle(item, at + new Vector2(.15f, .25f) * radius, radius, new Color(1, 1, 1, .26f), true); RenderingServer.CanvasItemAddCircle(item, at, radius, tone, true); }

    // The holes of a progress, each with the light on its lower edge, and the pins in those that are done.
    private void Row(Rid item, Rect2 at, ControlPiece piece, PartStates states, CanvasItem? on, float cover, (double Apart, double Radius) row)
    {
        bool pins = piece == ControlPiece.Fill; double whole = pins && on is Control all ? Math.Max(all.Size.X, at.Size.X) : at.Size.X; int count = pins ? recipe.Pins(at.Size.X, whole) : recipe.InRow(whole);
        Color ink(Rgb c) => new((float)c.R, (float)c.G, (float)c.B, cover); Color tone = ink(pins ? recipe.Tone(piece, states) : recipe.Ink("ground.field")), light = new(1, 1, 1, .26f * cover); float y = at.Position.Y + at.Size.Y / 2, radius = (float)row.Radius;
        // The sign of a state stands at the end of the row, where no hole is then.
        if (!pins && recipe.Mark(piece, states).Signs != 0) count = Math.Max(0, count - (int)Math.Ceiling(14 * recipe.Scale / row.Apart));
        for (int i = 0; i < count; i++)
        {
            var place = new Vector2(at.Position.X + (float)((i + .5) * row.Apart), y);
            if (!pins) RenderingServer.CanvasItemAddCircle(item, place + new Vector2(.35f, .6f) * (float)recipe.Scale, radius, light, true); RenderingServer.CanvasItemAddCircle(item, place, radius, tone, true);
        }
    }

    private float Thin(float size) => (float)Math.Ceiling(Math.Max(0, 10 * recipe.Scale - size) / 2);

    private void One(Rid item, Rect2 at, ControlPiece piece, PartStates states, CanvasItem? on, float cover)
    {
        if (!recipe.FocusInBody && piece != ControlPiece.Ring) states &= ~PartStates.Focus;
        if (!Box(piece, states).Show(item, at, on, cover)) Plainly(item, at, piece, states, cover);
    }

    private BakedBox Box(ControlPiece piece, PartStates states)
    {
        if (boxes.TryGetValue((piece, states), out BakedBox? had)) return had;
        if (boxes.Count == 0) live.Add(this);
        return boxes[(piece, states)] = new BakedBox(recipe.Layers(piece, states).ToArray());
    }

    // Every picture that the controls have shown stands. For a check; a control that waits shows flat ink and its words.
    public static bool Stand => live.All(one => one.boxes.Values.All(box => box.Stands));

    // What is under the pointer a moment later is baked as soon as the control is seen, so that nothing is baked while it moves.
    private void Ahead(ControlPiece piece, CanvasItem? on)
    {
        bool two = on is BaseButton { ToggleMode: true }; if (piece == ControlPiece.Ring || on is not (BaseButton or Godot.Range) || !ahead.Add((piece, two))) return;
        foreach (PartStates state in piece == ControlPiece.Fill ? Array.Empty<PartStates>() : two ? new[] { PartStates.Hover, PartStates.Chosen, PartStates.Chosen | PartStates.Hover, PartStates.Pressed, PartStates.Chosen | PartStates.Pressed } : new[] { PartStates.Hover, PartStates.Pressed }) Box(piece, state);
        if (piece == ControlPiece.Plate) { Box(ControlPiece.Grip, PartStates.Chosen); Box(ControlPiece.Grip, PartStates.Hover); Box(ControlPiece.Grip, PartStates.Chosen | PartStates.Hover); }
    }

    // A material that cannot be used, or no graphics card: the same body and the same marks, in flat ink with straight edges. No control goes, and no state is lost.
    private void Plainly(Rid item, Rect2 at, ControlPiece piece, PartStates states, float cover)
    {
        double scale = recipe.Scale; float px(double length) => length <= 0 ? 0 : (float)Math.Max(1, Math.Round(length * scale)); Color ink(Rgb c) => new((float)c.R, (float)c.G, (float)c.B, cover);
        void box(float x, float y, float w, float h, Color with) { if (w > 0 && h > 0) RenderingServer.CanvasItemAddRect(item, new Rect2(at.Position + new Vector2(x, y), w, h), with); }
        float wide = at.Size.X, high = at.Size.Y; ControlMark mark = recipe.Mark(piece, states); if (piece != ControlPiece.Ring) box(0, 0, wide, high, ink(recipe.Tone(piece, states)));
        float line = Math.Min(px(mark.Line), Math.Min(wide, high) / 2), gap = Math.Min(px(mark.Gap), Math.Max(0, Math.Min(wide, high) / 2 - line)), dash = px(mark.Dash); Color edge = ink(recipe.Ink(mark.Ink));
        if (line > 0)
        {
            void along(float length, Action<float, float> put) { if (dash <= 0) put(0, length); else for (float from = 0; from < length; from += 2 * dash) put(from, Math.Min(dash, length - from)); }
            along(wide - 2 * gap, (from, much) => { box(gap + from, gap, much, line, edge); box(gap + from, high - gap - line, much, line, edge); }); along(high - 2 * gap, (from, much) => { box(gap, gap + from, line, much, edge); box(wide - gap - line, gap + from, line, much, edge); });
        }
        box(0, 0, px(mark.Sides[0]), high, ink(recipe.Ink(mark.SideInks[0]))); box(0, 0, wide, px(mark.Sides[1]), ink(recipe.Ink(mark.SideInks[1]))); box(wide - px(mark.Sides[2]), 0, px(mark.Sides[2]), high, ink(recipe.Ink(mark.SideInks[2]))); box(0, high - px(mark.Sides[3]), wide, px(mark.Sides[3]), ink(recipe.Ink(mark.SideInks[3])));
        Color sign = ink(recipe.Ink(mark.SignInk)); float s = px(5), x = wide - px(mark.Sides[2]) - px(10), y = Math.Max(0, Math.Min(px(4.5), (high - s) / 2));
        if ((mark.Signs & 1) != 0) { box(x, y, s, px(1), sign); box(x, y + s - px(1), s, px(1), sign); box(x, y, px(1), s, sign); box(x + s - px(1), y, px(1), s, sign); x -= px(9); }
        if ((mark.Signs & 2) != 0) { box(x, y, s, s, sign); x -= px(9); }
        if ((mark.Signs & 4) != 0) for (int i = 0; i < 3; i++) box(x - px(1) + i * px(3), y + s / 2 - px(1), px(2), px(2), sign);
    }

    private void Release() { foreach (BakedBox box in boxes.Values) box.Dispose(); boxes.Clear(); ahead.Clear(); live.Remove(this); }

    // The forms of a style that is no longer on let their pictures go. One that is drawn once more after all makes them anew.
    internal static void Sweep() { foreach (ControlForm one in live.ToArray()) if (!PartStyles.Stands || !ReferenceEquals(PartStyles.Now.Form(one.part), one)) one.Release(); }
}

// What holds of a control when it is drawn. Godot's box says hover, pressed and disabled; the control itself says whether it is on, and its part what else.
public static class ControlStates
{
    private sealed class Ears { public bool Over, Hears; public PartStates Told; }
    private static readonly ConditionalWeakTable<CanvasItem, Ears> ears = new();

    // What a part says of its control: that what it holds is wrong, waits, is locked or works. It says all that holds; Rest takes everything back.
    public static void Tell(CanvasItem on, PartStates states) { Ears one = ears.GetOrCreateValue(on); if (one.Told == states) return; one.Told = states; on.QueueRedraw(); }
    public static PartStates Told(CanvasItem on) => ears.TryGetValue(on, out Ears? one) ? one.Told : PartStates.Rest;

    // Godot draws a field, a slider and a plate anew for a press or a focus, and not when the pointer comes. One that shows it listens for itself.
    private static bool Over(Control on)
    {
        Ears one = ears.GetOrCreateValue(on); if (one.Hears) return one.Over && on.IsVisibleInTree();
        one.Hears = true; void again() { if (PartStyles.Stands && !PartStyles.IsPlain(PartStyles.Now)) on.QueueRedraw(); }
        on.MouseEntered += () => { one.Over = true; again(); }; on.MouseExited += () => { one.Over = false; again(); }; on.GuiInput += e => { if (e is InputEventMouseButton) again(); };
        return one.Over = on.IsInsideTree() && on.GetViewport().GuiGetHoveredControl() == on;
    }

    // A plate that hears the pointer can be pressed; any other one shows no hover.
    private static bool Hears(Control on) => on.MouseFilter != Control.MouseFilterEnum.Ignore && (on.MouseDefaultCursorShape == Control.CursorShape.PointingHand || on.HasConnections(Control.SignalName.GuiInput) && (!ears.TryGetValue(on, out Ears? one) || !one.Hears) || ears.TryGetValue(on, out Ears? heard) && heard.Hears);

    internal static PartStates Of(CanvasItem? on, ControlSlot slot)
    {
        PartStates states = slot.States; if (on is not Control control) return states;
        switch (control)
        {
            case BaseButton button:
                bool opens = button is OptionButton or MenuButton;
                if (slot.Piece == ControlPiece.Plate)
                {
                    BaseButton.DrawMode mode = button.GetDrawMode(); if (mode is BaseButton.DrawMode.Hover or BaseButton.DrawMode.HoverPressed) states |= PartStates.Hover;
                    if (mode == BaseButton.DrawMode.Pressed && !button.ButtonPressed || mode == BaseButton.DrawMode.Normal && button.ButtonPressed) states |= PartStates.Pressed;
                }
                // A button that stays down is on, and only the moment in which it is held is a press. Godot has one box for both.
                else if (slot.Piece == ControlPiece.Body && button.ToggleMode && !opens && !button.Disabled)
                {
                    bool down = (states & PartStates.Pressed) != 0, stays = button.ButtonPressed; states &= ~PartStates.Pressed;
                    if (stays) states |= PartStates.Chosen;
                    if (down != stays) states |= PartStates.Pressed;
                }
                else if (slot.Piece == ControlPiece.Body && button.ToggleMode && !opens && button.ButtonPressed) states |= PartStates.Chosen;
                break;
            case LineEdit { Editable: true }: if (slot.Piece == ControlPiece.Body && Over(control)) states |= PartStates.Hover; break;
            case Slider slider:
                if (!slider.Editable) states |= PartStates.Disabled; else if (slot.Piece != ControlPiece.Ring) { states &= ~PartStates.Hover; if (Over(control)) states |= Input.IsMouseButtonPressed(MouseButton.Left) ? PartStates.Pressed | PartStates.Hover : PartStates.Hover; }
                break;
            case PanelContainer when slot.Type is "Row" or "RowSelected" or "Chip":
                if (Hears(control) && Over(control)) states |= Input.IsMouseButtonPressed(MouseButton.Left) ? PartStates.Pressed | PartStates.Hover : PartStates.Hover;
                break;
        }
        // The rows of a list are not the list: what is said of it holds for its body alone.
        if (slot.Piece != ControlPiece.Ring && !(slot.Element == "el.row" && slot.Type is "ItemList" or "Tree" or "PopupMenu")) states |= Told(control);
        return (states & PartStates.Disabled) != 0 ? states & ~(PartStates.Hover | PartStates.Pressed) : states;
    }

    // Whose form a box takes: that of its slot, and for a sheet that of the sheet's own kind, by who holds it.
    internal static string Element(CanvasItem? on, ControlSlot slot)
    {
        // A tool whose name begins at the left and takes a whole line is a row of a list, and no key.
        // So is a sign in a row: it lies bare on the row, and has a ground of its own only under the pointer, held or on. What has a word in a row stays a key.
        if (slot.Type == ControlSlots.SmallKey && on is Button { Text.Length: < 2 } sign && InRow(sign)) return "el.row";
        if (slot.Element == "el.button.sign") return on is Button { Alignment: HorizontalAlignment.Left } line && ((line.SizeFlagsHorizontal & Control.SizeFlags.Expand) != 0 || line.GetParent() is VBoxContainer) ? "el.row" : slot.Element;
        if (slot.Element != "el.sheet" || on is not Node node) return slot.Element;
        if (node.Name == NoticeCard.Name) return "el.notice";
        return node.GetParent() switch { CommandPalette => "el.finder", ContextMenuOverlay => "el.menu", ShortcutSheet => "el.shortcuts", ChromeOverlay sheet when sheet.GetType().Name.Contains("Question", StringComparison.Ordinal) => "el.question", _ => slot.Element };
    }

    // What a line of the console says of itself (FeedbackPanel).
    private const string ConsoleLine = "console";
    private static bool InRow(Node sign)
    {
        Node? at = sign.GetParent(); for (int i = 0; i < 3 && at != null; i++, at = at.GetParent()) if (at is PanelContainer plate) return plate.ThemeTypeVariation.ToString() is "Row" or "RowSelected"; else if (at.HasMeta(ConsoleLine)) return true;
        return false;
    }

    // The pages of captions and values. A list that scrolls and is none has no ground of its own.
    internal static bool IsForm(CanvasItem? on) => on is InspectorPanel;
}

// The box of the theme for one slot. It holds no picture and no look: it asks the style that is on each time that it is drawn.
public sealed partial class ControlBox : StyleBox
{
    // A copy of a box is the same box.
    [Export] public int Slot { get; set; } = -1;
    public ControlBox() { }
    internal ControlBox(int slot) { Slot = slot; }

    public override void _Draw(Rid toCanvasItem, Rect2 rect)
    {
        if (Slot < 0 || Slot >= ControlSlots.All.Count) return; using var lap = Laps.In("control box");
        ControlSlot slot = ControlSlots.All[Slot]; CanvasItem? on = GetCurrentItemDrawn();
        try
        {
            if (slot.Element == "el.form" && !ControlStates.IsForm(on)) return;
            if (!PartStyles.Stands || PartStyles.Now.Form(ControlStates.Element(on, slot)) is not IControlForm form) { ControlWear.Flat(slot)?.Draw(toCanvasItem, rect); return; }
            PartStates states = ControlStates.Of(on, slot); if (form.FocusInBody && on is Control { } control && control.HasFocus(true)) states |= PartStates.Focus;
            form.Draw(toCanvasItem, rect, slot.Piece, states, on);
            // Godot has no box for the focus of a slider, and a row that is chosen has it in the box itself.
            if (slot.Piece == ControlPiece.Body && on is Control { } whole && (on is Slider && whole.HasFocus(true) || (slot.States & PartStates.Focus) != 0))
                form.Draw(toCanvasItem, on is Slider ? new Rect2(Vector2.Zero, whole.Size) : rect, ControlPiece.Ring, PartStates.Focus, on);
        }
        catch (Exception error) { Safe.Report(error); ControlWear.Flat(slot)?.Draw(toCanvasItem, rect); }
    }

    public override Rect2 _GetDrawRect(Rect2 rect) => rect.Grow(24);
}

// The same for what Godot draws as a picture of its own: the grip of a slider, a switch.
public sealed partial class ControlSign : Texture2D
{
    [Export] public int Slot { get; set; } = -1;
    [Export] public Vector2I Own { get; set; } = Vector2I.One;
    private static readonly StyleBoxEmpty asks = new();
    public ControlSign() { }
    internal ControlSign(int slot, Vector2I own) { Slot = slot; Own = own; }
    public override int _GetWidth() => Own.X;
    public override int _GetHeight() => Own.Y;
    public override bool _HasAlpha() => true;
    public override void _Draw(Rid toCanvasItem, Vector2 pos, Color modulate, bool transpose) => Draw(toCanvasItem, new Rect2(pos, Own), modulate.A);
    public override void _DrawRect(Rid toCanvasItem, Rect2 rect, bool tile, Color modulate, bool transpose) => Draw(toCanvasItem, rect, modulate.A);

    private void Draw(Rid to, Rect2 rect, float cover)
    {
        if (Slot < 0 || Slot >= ControlSlots.All.Count || !PartStyles.Stands) return;
        ControlSlot slot = ControlSlots.All[Slot]; CanvasItem? on = asks.GetCurrentItemDrawn(); try { if (PartStyles.Now.Form(slot.Element) is IControlForm form) form.Draw(to, rect, slot.Piece, ControlStates.Of(on, slot), on, cover); } catch (Exception error) { Safe.Report(error); }
    }
}

// Puts the forms of the style that is on into a theme, and keeps every theme that stands in step with it.
internal static class ControlWear
{
    private enum Kind { Box, Sign, Ink, Letters }
    private sealed record Worn(WeakReference<Theme> Theme, TokenSet Tokens) { public IPartStyle? By; public HashSet<(Kind, string, string)> Added = new(); }
    private static readonly List<Worn> all = new(); private static bool waits, sweeps;
    // The boxes without a form, for one that a control has kept beyond the style that gave it.
    private static Dictionary<(string, string), StyleBox> flat = new();
    static ControlWear() => PartStyles.Changed += Changed;
    // Also before the first theme is made, the forms follow the style.
    public static void Wake() { }
    public static int Themes => all.Count(one => one.Theme.TryGetTarget(out _));

    private static bool Plain(IPartStyle? style) => style == null || PartStyles.IsPlain(style);

    public static Theme Made(TokenSet tokens)
    {
        IPartStyle? style = PartStyles.Stands ? PartStyles.Now : null; var (theme, added) = Make(style, tokens);
        all.RemoveAll(one => !one.Theme.TryGetTarget(out _)); all.Add(new Worn(new WeakReference<Theme>(theme), tokens) { By = style, Added = added }); return theme;
    }

    internal static StyleBox? Flat(ControlSlot slot) => flat.GetValueOrDefault((slot.Type, slot.Name));

    private static (Theme Theme, HashSet<(Kind, string, string)> Added) Make(IPartStyle? style, TokenSet tokens)
    {
        // A style stands in the tokens that it was made with, which may be those of another theme than the window's own.
        StyleLook? look = Plain(style) ? null : style as StyleLook; var theme = ChromeTheme.Flat(new ChromeTheme.Wear(look?.Tokens ?? tokens, look)); var added = new HashSet<(Kind, string, string)>(); if (Plain(style)) return (theme, added);
        var before = new Dictionary<(string, string), StyleBox>();
        for (int i = 0; i < ControlSlots.All.Count; i++)
        {
            ControlSlot slot = ControlSlots.All[i]; string based = theme.GetTypeVariationBase(slot.Type).ToString();
            StyleBox? was = theme.HasStylebox(slot.Name, slot.Type) ? theme.GetStylebox(slot.Name, slot.Type) : based.Length > 0 && theme.HasStylebox(slot.Name, based) ? before.GetValueOrDefault((based, slot.Name)) ?? theme.GetStylebox(slot.Name, based) : null; if (was != null) before[(slot.Type, slot.Name)] = was;
            if (style!.Form(slot.Element) is not IControlForm form) continue;
            if (slot.Sign)
            {
                PartSize own = form.SizeOf(slot.Piece); bool tall = slot.Type.StartsWith('V'); if (!theme.HasIcon(slot.Name, slot.Type)) added.Add((Kind.Sign, slot.Type, slot.Name)); theme.SetIcon(slot.Name, slot.Type, new ControlSign(i, tall ? new Vector2I(own.Height, own.Width) : new Vector2I(own.Width, own.Height))); continue;
            }
            var box = new ControlBox(i); if (!theme.HasStylebox(slot.Name, slot.Type)) added.Add((Kind.Box, slot.Type, slot.Name));
            // The margins are the same in every state: the words never move. What the style does not say is as the theme has it.
            BakeEdges? room = slot.Piece == ControlPiece.Body && slot.Element is not ("el.form" or "el.slider" or "el.scroll" or "el.line") && slot.Type is not ("ItemList" or "Tree") ? slot.Type == ControlSlots.SmallKey ? form.SmallMargins : form.Margins : null;
            PartSize thick = slot.Piece == ControlPiece.Body && slot.Element is "el.slider" or "el.line" ? form.SizeOf(slot.Piece) : default; if (thick.Height > 0) room = new BakeEdges(thick.Width / 2, thick.Height / 2, thick.Width - thick.Width / 2, thick.Height - thick.Height / 2);
            foreach ((Side side, int own) in new[] { (Side.Left, room?.Left ?? 0), (Side.Top, room?.Top ?? 0), (Side.Right, room?.Right ?? 0), (Side.Bottom, room?.Bottom ?? 0) }) box.SetContentMargin(side, room != null ? own : Math.Max(0, was?.GetMargin(side) ?? 0));
            theme.SetStylebox(slot.Name, slot.Type, box);
            // The words of a plate are those of the label in it, and the short name of a sign has letters of its own.
            bool plate = slot.Name == "panel"; if (slot is { Piece: ControlPiece.Body, Name: "normal" or "panel" } && form.Letters is { } letters)
                foreach (string type in form.NamesBeside ? new[] { slot.Type, slot.Type + IconMark.BesideType } : new[] { plate ? slot.Type + "Label" : slot.Type })
                {
                    // A theme with letters for all says that every type has its own: its lists say which do.
                    if (!theme.GetFontSizeList(type).Contains("font_size") || !theme.GetFontList(type).Contains("font")) added.Add((Kind.Letters, type, "font"));
                    theme.SetFont("font", type, ChromeTheme.Face(look!.Tokens, look.Type(plate ? TextRole.Number : TextRole.Value).Face, form.Heavy)); theme.SetFontSize("font_size", type, letters);
                    if (type.EndsWith(IconMark.BesideType, StringComparison.Ordinal)) theme.SetConstant(IconMark.BesideConstant, type, 1);
                }
            // The ground that a text draws under its words would lie over the box.
            if (slot.Element == "el.text" && slot.Piece == ControlPiece.Body) theme.SetColor("background_color", slot.Type, Colors.Transparent);
            if (slot.Piece == ControlPiece.Body && Inks(slot) is { } name && form.Words(slot.States, Today(theme, slot.Type, name)) is { } ink)
                // A button that has the keyboard has its words in a colour of their own, and no slot says that one: they are those at rest, on the same ground.
                foreach (string one in name == "font_color" && slot.Name == "normal" && !slot.Type.EndsWith("Edit", StringComparison.Ordinal) ? new[] { name, "font_focus_color" } : new[] { name })
                { if (!theme.HasColor(one, slot.Type)) added.Add((Kind.Ink, slot.Type, one)); theme.SetColor(one, slot.Type, new Color((float)ink.R, (float)ink.G, (float)ink.B)); }
        }
        flat = before; return (theme, added);
    }

    private static Rgb Today(Theme theme, string type, string name)
    {
        for (string at = type; at.Length > 0; at = theme.GetTypeVariationBase(at).ToString()) if (theme.HasColor(name, at)) return theme.GetColor(name, at) is var c ? new Rgb(c.R, c.G, c.B) : default;
        return name == "font_color" ? new Rgb(1, 1, 1) : Today(theme, type, "font_color");
    }

    private static string? Inks(ControlSlot slot) => slot.Type switch
    {
        "LineEdit" => slot.Name switch { "normal" => "font_color", "read_only" => "font_uneditable_color", _ => null }, "TextEdit" or "CodeEdit" => slot.Name switch { "normal" => "font_color", "read_only" => "font_readonly_color", _ => null },
        "ItemList" or "Tree" => slot.Name switch { "panel" => "font_color", "selected" => "font_selected_color", "hovered" => "font_hovered_color", "hovered_selected" => "font_hovered_selected_color", _ => null }, "PopupMenu" => slot.Name == "hover" ? "font_hover_color" : "font_color",
        _ => slot.Name switch { "normal" => "font_color", "hover" => "font_hover_color", "pressed" => "font_pressed_color", "hover_pressed" => "font_hover_pressed_color", "disabled" => "font_disabled_color", _ => null },
    };

    private static void Changed()
    {
        // A theme in plain follows its own tokens alone, and whoever changes those builds it anew.
        if (!waits && all.Any(one => !(Plain(one.By) && Plain(PartStyles.Now)))) { waits = true; Callable.From(Redress).CallDeferred(); }
        if (sweeps || ControlForm.Live == 0 || Engine.GetMainLoop() is not SceneTree tree) return;
        // What was drawn with the last style is drawn anew by then.
        sweeps = true; tree.CreateTimer(.1, true, false, true).Timeout += () => { sweeps = false; ControlForm.Sweep(); };
    }

    private static void Redress()
    {
        waits = false; if (!PartStyles.Stands) return;
        IPartStyle style = PartStyles.Now;
        foreach (Worn one in all.ToArray())
        {
            // A theme that only this program's own hand still holds stands on no control.
            if (!one.Theme.TryGetTarget(out Theme? theme) || theme.GetReferenceCount() <= 1) { all.Remove(one); continue; }
            if (ReferenceEquals(one.By, style) || Plain(one.By) && Plain(style)) continue;
            try
            {
                var (fresh, added) = Make(style, one.Tokens);
                // In one go, or in two where something of the last style has to go: each single change is told to every control of the window.
                if (one.Added.Any(gone => !added.Contains(gone))) theme.Clear();
                if (theme.DefaultFont != fresh.DefaultFont) theme.DefaultFont = fresh.DefaultFont; if (theme.DefaultFontSize != fresh.DefaultFontSize) theme.DefaultFontSize = fresh.DefaultFontSize;
                theme.MergeWith(fresh); one.By = style; one.Added = added;
            }
            catch (Exception error) { Safe.Report(error); }
        }
    }
}
