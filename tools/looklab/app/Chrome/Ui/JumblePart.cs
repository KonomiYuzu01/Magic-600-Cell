using System;
using System.Collections.Generic;
using Godot;

namespace Magic600.Chrome;

// What the parts of the Jumble room share (ADR-D01, revision 7, package P8). Each is one control that stands from the start, is filled while
// Jumble is on, and works nothing out while it is off the screen. All of them read the one table (JumbleTable).

// The looks that the style gives a part, in the forms that Godot draws with.
internal static class PartLooks
{
    private static readonly Dictionary<(string Face, bool Bold), Font> Faces = new();
    private static TokenSet? of;

    public static Color Ink(string part, string role) => ChromeBody.Engine(PartStyles.Now.Ink(part, role));
    public static Vector2 Point(string part, string name, Vector2 size) { PartPoint at = PartStyles.Now.Form(part).Point(name, new PartSize((int)size.X, (int)size.Y)); return new Vector2(at.X, at.Y); }

    // The style names a face of the design system; the theme that is on has the font for it.
    public static (Font Font, int Size) Type(TokenSet tokens, string part, TextRole role)
    {
        TextLook look = PartStyles.Now.Of(part).Type[role]; var key = (look.Face, look.Weight >= 600);
        if (!ReferenceEquals(of, tokens)) { Faces.Clear(); of = tokens; }
        if (!Faces.TryGetValue(key, out Font? font)) Faces[key] = font = ChromeTheme.Face(tokens, look.Face, key.Item2);
        return (font, Math.Max(1, (int)Math.Round(look.Size)));
    }

    public static Label Dress(Label label, TokenSet tokens, string part, TextRole role, string ink)
    {
        var (font, size) = Type(tokens, part, role);
        label.AddThemeFontOverride("font", font); label.AddThemeFontSizeOverride("font_size", size); label.AddThemeColorOverride("font_color", Ink(part, ink));
        return label;
    }

    public static Label Text(TokenSet tokens, string part, TextRole role, string ink, string text, string name = "")
    {
        var label = new Label { Text = text, VerticalAlignment = VerticalAlignment.Center };
        if (name.Length > 0) label.Name = name;
        return Dress(label, tokens, part, role, ink);
    }

    // A control of a part: an icon with its short name and a tip. It takes the keyboard with Tab.
    public static Button Tool(TokenSet tokens, string name, string icon, string word, string tip, Action pressed)
    {
        var button = new OwnedButton(name, "", tip); ChromeIcons.Named(button, icon, tokens, tokens.Px("icon.small"), icon, word);
        button.Pressed += () => { tokens.ButtonNames.Use(icon); pressed(); };
        return button;
    }

    public static float Wide((Font Font, int Size) type, string text) => type.Font.GetStringSize(text, HorizontalAlignment.Left, -1, type.Size).X;
    // The text's line box begins at `top`. A number that the part's edge would cut is not written.
    public static void Write(CanvasItem on, (Font Font, int Size) type, Vector2 top, string text, Color ink)
    {
        if (!NumberKeeper.Whole(on, type.Font, type.Size, text, top.X)) return;
        on.DrawString(type.Font, top + new Vector2(0, type.Font.GetAscent(type.Size)), text, HorizontalAlignment.Left, -1, type.Size, ink);
    }
    public static float High((Font Font, int Size) type) => type.Font.GetHeight(type.Size);
}

public abstract partial class JumblePart : Control, IPartControl
{
    protected JumbleHost Host { get; }
    protected JumbleTable Table { get; }
    protected TokenSet Look => tokens();
    private readonly Func<TokenSet> tokens;
    private bool due = true, posted, filled;

    protected JumblePart(string id, JumbleHost host, JumbleTable table, Func<TokenSet> tokens)
    {
        (Id, Host, Table, this.tokens) = (id, host, table, tokens);
        Name = "Part_" + id; FocusMode = FocusModeEnum.All; MouseFilter = MouseFilterEnum.Stop; ClipContents = true;
        filled = Filled; FocusEntered += QueueRedraw; FocusExited += QueueRedraw; Resized += Due;
        TreeEntered += () => { PartStyles.Changed += Due; host.Source.Changed += Follow; Follow(host.Source.State); Due(); };
        TreeExiting += () => { PartStyles.Changed -= Due; host.Source.Changed -= Follow; };
    }

    public string Id { get; }
    public string Title => Parts.Of(Id)!.Name;
    public Control Body => this;
    public bool Filled => Host.Source.State.Mode;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => Parts.UnitOf(Id) != null;
    public event Action? Changed;
    protected bool OnScreen { get; private set; }

    public void Shown(bool on)
    {
        if (on == OnScreen) return;
        OnScreen = on; Table.Shown(Id, on);
        if (on && due) Due();
    }

    private void Follow(JumbleState state) { if (filled == Filled) return; filled = Filled; Safe.Raise(Changed); }

    // Something that it shows is another one. It looks again once, at the end of the frame, and not while nobody sees it.
    protected void Due()
    {
        due = true;
        if (posted || !OnScreen || !IsInsideTree()) return;
        posted = true; Callable.From(Again).CallDeferred();
    }
    private void Again() { posted = false; if (!IsInstanceValid(this) || !due || !OnScreen) return; due = false; Refresh(); QueueRedraw(); }

    protected abstract void Refresh();
    // A model told something. A closed window hears nothing.
    protected void Hear() { if (IsInstanceValid(this)) Due(); }

    // Nothing is typed here that the solve must keep, and the part stands in no other window by itself.
    public virtual string? Settle() => null;
    public void Leave() => GetParent()?.RemoveChild(this);
    public bool Home() => IsInsideTree();

    protected void FocusRing() { if (HasFocus()) DrawStyleBox(GetThemeStylebox("focus", "Button"), new Rect2(Vector2.Zero, Size)); }
    protected static int? DigitOf(InputEventKey key) => key.Keycode is >= Key.Key0 and <= Key.Key9 ? (int)(key.Keycode - Key.Key0) : key.Keycode is >= Key.Kp0 and <= Key.Kp9 ? (int)(key.Keycode - Key.Kp0) : null;
}
