using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The signs of the style that is on, drawn on the screen (row S6 of docs/progress/1.0/k2-style-format.md). How a part uses it:
//   1. A button or a label gets its sign by what it means:   ChromeIcons.Apply(button, "history.undo", tokens.Px("icon.small"));
//   2. A part that draws itself does it in its _Draw:   Signs.Draw(this, at, "glyph.target", size, ink);   false: nobody has drawn that meaning, and the
//      part writes ChromeIcons.Fallback(meaning) in its place. `at` is the upper left corner, `size` the whole sign.
//   3. What works says so with ControlStates.Tell(control, PartStates.Busy), and its lamp goes round until it takes that back.
// A sign is pressed when it is asked for first and stands in the same frame. All signs are on one sheet, so a bar full of them is one picture for the card.
public static class Signs
{
    private static SignBook? book; private static readonly SignSheet sheet = new();
    private static readonly List<ImageTexture> pages = new(); private static readonly HashSet<int> old = new();
    private static readonly HashSet<ulong> working = new(); private static bool beats;
    static Signs() => sheet.Changed += page => { if (page >= pages.Count) pages.Add(ImageTexture.CreateFromImage(Picture(page))); else { if (old.Count == 0) RenderingServer.FramePreDraw += Renew; old.Add(page); } };

    public static void Use(SignBook signs) => book = signs;

    private static Image Picture(int page) => Image.CreateFromData(SignSheet.Page, SignSheet.Page, false, Image.Format.La8, sheet.Pages[page]);
    // Once in a frame, after all that is drawn in it, however many signs came to a page.
    private static void Renew() { RenderingServer.FramePreDraw -= Renew; foreach (int page in old) pages[page].Update(Picture(page)); old.Clear(); }

    private static StyleLook? Look => PartStyles.Stands ? PartStyles.Now as StyleLook : null;
    internal static SignDrawing? Of(string meaning, int size) => book?.Of(meaning, size, Look?.Styles);

    // ink: the colour of the words beside it. own: that colour means something, so no part of the sign takes that of its kind. dimmed: the ink is
    // already that of what is off.
    public static bool Draw(CanvasItem on, Vector2 at, string meaning, int size, Color ink, PartStates states = PartStates.Rest, bool own = false, bool dimmed = false) => Draw(on.GetCanvasItem(), on, at, meaning, size, ink, states, own, dimmed);
    internal static bool Draw(Rid to, CanvasItem? on, Vector2 at, string meaning, int size, Color ink, PartStates states, bool own, bool dimmed)
    {
        if (size <= 0 || Of(meaning, size) is not { } sign) return false;
        StyleLook? look = Look; TokenSet? tokens = look?.Tokens; bool still = tokens?.ReducedMotion ?? false;
        // In plain the box of a button says that it is on, as before the styles.
        if (!PartStyles.Stands || PartStyles.IsPlain(PartStyles.Now)) states &= ~PartStates.Chosen;
        Rgb role(string name) => PartStyles.Stands ? PartStyles.Now.Ink(Parts.Bar, name) : Of(ink);
        bool keyed = look?.Form("icon.command") is IControlForm { TintsPart: true };
        SignWear wear = SignWear.Of(sign.Kind, states, Of(ink), own || !PartStyles.Stands ? null : role, tokens?.HighContrast ?? false, still, Time.GetTicksMsec() / 1000.0, dimmed, size < SignBook.FullFrom, keyed, keyed && !own && sign.Shapes.Any(one => one.Ink == SignInk.Part));
        at = at.Round() + new Vector2(0, wear.Down); foreach (SignTone tone in wear.Tones) Lay(to, at, sign, size, wear.Cut, tone.Ink, new Color((float)tone.Colour.R, (float)tone.Colour.G, (float)tone.Colour.B, ink.A * (float)tone.Cover));
        if (wear.Lamp is { } lamp)
        {
            // The lamp of a command has the colour of its kind.
            var (x, y) = SignLamps.Place(size, wear.Cut.Lamp); Rgb light = own ? Of(ink) : sign.Kind is SignKind.None or SignKind.Sign or SignKind.Glyph ? role("state.lamp") : wear.Tones.First(tone => tone.Ink == SignInk.Part).Colour;
            Lamp(to, at + new Vector2(x, y), SignLamps.Size(size), lamp, new Color((float)light.R, (float)light.G, (float)light.B, ink.A));
        }
        if ((states & (PartStates.Busy | PartStates.Disabled)) == PartStates.Busy && !still && on != null) Beat(on);
        return true;
    }
    private static Rgb Of(Color ink) => new(ink.R, ink.G, ink.B);

    // A small light by itself: full, open, half or crossed. Its word is SignLamps.Word.
    public static void Lamp(CanvasItem on, Vector2 at, int size, SignLamp lamp, Color ink) => Lamp(on.GetCanvasItem(), at.Round(), size, lamp, ink);
    private static void Lamp(Rid to, Vector2 at, int size, SignLamp lamp, Color ink) => Lay(to, at, SignLamps.Of(lamp), size, default, SignInk.Ink, ink);

    private static void Lay(Rid to, Vector2 at, SignDrawing sign, int size, SignCut cut, SignInk ink, Color colour)
    {
        if (sheet.Of(sign, size, cut, ink) is not { } cell) return;
        // One that is larger than any on a sheet is the largest, drawn out.
        int pressed = Math.Min(size, SignPress.Most); float grown = size / (float)pressed, pad = (cell.Side - pressed) / 2f * grown;
        RenderingServer.CanvasItemAddTextureRectRegion(to, new Rect2(at - new Vector2(pad, pad), new Vector2(cell.Side, cell.Side) * grown), pages[cell.Page].GetRid(), new Rect2(cell.X, cell.Y, cell.Side, cell.Side), colour);
    }

    // Whoever was drawn while it works is drawn again for the next place of its lamp. What is not on the screen is not drawn, and with it this ends.
    private static void Beat(CanvasItem on)
    {
        working.Add(on.GetInstanceId()); if (beats || Engine.GetMainLoop() is not SceneTree tree) return;
        beats = true; tree.CreateTimer(SignWear.Step).Timeout += () => { beats = false; ulong[] all = working.ToArray(); working.Clear(); foreach (ulong one in all) if (GodotObject.InstanceFromId(one) is CanvasItem item) item.QueueRedraw(); };
    }

    // ----- what a control says of itself -----

    internal static PartStates StatesOf(BaseButton button)
    {
        PartStates told = ControlStates.Told(button); if (button.Disabled) return told | PartStates.Disabled;
        BaseButton.DrawMode mode = button.GetDrawMode(); bool down = mode is BaseButton.DrawMode.Pressed or BaseButton.DrawMode.HoverPressed, stays = button.ToggleMode && button.ButtonPressed;
        // A button that stays down is on, and only the moment in which it is held is a press.
        return told | (mode is BaseButton.DrawMode.Hover or BaseButton.DrawMode.HoverPressed ? PartStates.Hover : PartStates.Rest) | (stays ? PartStates.Chosen : PartStates.Rest) | (down != stays ? PartStates.Pressed : PartStates.Rest);
    }

    // The ink that the button's state gives a text, in a colour that its owner set.
    internal static Color InkOf(Button button) => button.GetThemeColor(button.GetDrawMode() switch
    {
        BaseButton.DrawMode.Disabled => "font_disabled_color", BaseButton.DrawMode.Pressed => "font_pressed_color", BaseButton.DrawMode.Hover => "font_hover_color",
        BaseButton.DrawMode.HoverPressed => "font_hover_pressed_color", _ => button.HasFocus(true) ? "font_focus_color" : "font_color",
    });

    internal static bool Draw(Rid to, Button button, Vector2 at, string meaning, int size) => Draw(to, button, at, meaning, size, InkOf(button), StatesOf(button), button.HasThemeColorOverride("font_color"), true);
}

// The sign of a button, which takes its place as Godot gives it to any picture. It holds no pixels: each time that the button is drawn it asks for
// the style that is on and for the button's own state.
public sealed partial class SignIcon : Texture2D
{
    // A copy of it is the same sign.
    [Export] public string Meaning { get; set; } = "";
    [Export] public int Own { get; set; }
    // It grows with its key, in any style but plain. Its place in the key's layout stays that of its own size, so that the key does not grow with it.
    [Export] public bool Fills { get; set; }
    private static readonly StyleBoxEmpty asks = new();
    public SignIcon() { }
    internal SignIcon(string meaning, int size) { Meaning = meaning; Own = size; }
    public override int _GetWidth() => Own;
    public override int _GetHeight() => Own;
    public override bool _HasAlpha() => true;
    public override void _Draw(Rid toCanvasItem, Vector2 pos, Color modulate, bool transpose) => Draw(toCanvasItem, pos, modulate);
    public override void _DrawRect(Rid toCanvasItem, Rect2 rect, bool tile, Color modulate, bool transpose) => Draw(toCanvasItem, rect.GetCenter() - new Vector2(Own, Own) / 2, modulate);

    private void Draw(Rid to, Vector2 at, Color modulate)
    {
        using var lap = Laps.In("sign");
        try { CanvasItem? on = asks.GetCurrentItemDrawn(); if (on is Button button) { int size = Fills && PartStyles.Stands && !PartStyles.IsPlain(PartStyles.Now) ? SignBook.InKey(Math.Min(button.Size.X, button.Size.Y), Own) : Own; Signs.Draw(to, button, at - new Vector2(size - Own, size - Own) / 2, Meaning, size); } else Signs.Draw(to, on, at, Meaning, Own, modulate, PartStates.Rest, true, false); }
        catch (Exception error) { Safe.Report(error); }
    }
}

// A small light that stands by itself, with its word for the reader of a screen.
public sealed partial class LampSign : Control
{
    private readonly Func<Color> ink; private SignLamp lamp;
    public SignLamp Lamp { get => lamp; set { lamp = value; AccessibilityName = SignLamps.Word(value); QueueRedraw(); } }
    public LampSign(SignLamp lamp, int size, Func<Color> ink) { this.ink = ink; MouseFilter = MouseFilterEnum.Ignore; CustomMinimumSize = new Vector2(size, size); SizeFlagsVertical = SizeFlags.ShrinkCenter; Lamp = lamp; }
    public override void _Notification(int what) { if (what == NotificationThemeChanged) QueueRedraw(); }
    public override void _Draw() => Signs.Lamp(this, (Size - CustomMinimumSize) / 2, (int)CustomMinimumSize.X, Lamp, ink());
}
