using System;
using System.Collections.Generic;
using Godot;

namespace Magic600.Chrome;

// Icons by meaning (ADR-D01.52). The design data gives each icon that the chrome uses its label; its drawing is that of the style that is on
// (Style/Icons/Signs.cs). An icon that nobody has drawn shows its label, and the log names it once.
public static class ChromeIcons
{
    public const string RowMeta = "row";
    private const string SizeMeta = "icon_size";
    // The size of the glyph of a drawn empty state; the frame sets it from the token set.
    public static int EmptySize { get; set; } = 48;
    public static IconSet? Set { get; private set; }
    public static RowFaces? Faces { get; set; }

    // design: the folder that holds styles/<id>/icons.json. Each is read when a style first asks for it.
    public static void Use(IconSet set, string design) { Set = set; Signs.Use(SignBook.In(design, Safe.Report)); }

    // Whether an icon of this name has a drawing.
    public static bool Drawn(string icon) => Set != null && Set.Icons.ContainsKey(icon) && Signs.Of(icon, 16) != null;

    // Text that is not an icon id is shown as it is.
    public static string Fallback(string icon) => Set != null && Set.Icons.TryGetValue(icon, out IconEntry? entry) ? entry.Label : icon;

    public static void Apply(Button button, string icon, int size) { IconMark.Drop(button); Put(button, icon, size); }
    private static void Put(Button button, string icon, int size)
    {
        bool drawn = Drawn(icon); button.SetMeta("icon", icon); button.RemoveThemeFontOverride("font");
        if (drawn) button.AddThemeFontSizeOverride("font_size", size); else button.RemoveThemeFontSizeOverride("font_size");
        (button.Icon, button.Text, button.IconAlignment, button.AccessibilityName) = (drawn ? new SignIcon(icon, size) : null, drawn ? "" : Fallback(icon), HorizontalAlignment.Center, drawn ? Fallback(icon) : "");
    }

    // Words in the place of the sign, which goes with its short name. The size of the letters stays.
    public static void Instead(Button button, string words) { IconMark.Drop(button); button.RemoveThemeFontOverride("font"); (button.Icon, button.Text, button.AccessibilityName) = (null, words, ""); }
    // Words to the right of the sign.
    public static void Beside(Button button, string words)
    {
        string sign = Fallback(button.GetMeta("icon", "").AsString()); bool drawn = button.Icon != null;
        (button.IconAlignment, button.Text, button.AccessibilityName) = (HorizontalAlignment.Left, drawn ? words : sign + " " + words, SignSays.Beside(drawn, sign, words));
    }
    // The button has no sign any more, and its letters are those of the theme.
    public static void Bare(Button button) { Instead(button, ""); button.RemoveThemeFontSizeOverride("font_size"); button.RemoveMeta("icon"); }

    // A label draws its sign itself, at its own place in the line and in the ink of its words.
    public static void Apply(Label label, string icon, int size)
    {
        bool drawn = Drawn(icon), had = label.HasMeta(SizeMeta); int was = label.GetMeta(SizeMeta, 0).AsInt32(); label.SetMeta("icon", icon); label.SetMeta(SizeMeta, drawn ? size : 0);
        if (!had) label.Draw += () => Paint(label);
        // The line has no letters, so the sign alone makes its height.
        if (drawn) label.AddThemeFontSizeOverride("font_size", 1); else label.RemoveThemeFontSizeOverride("font_size");
        if (label.CustomMinimumSize == new Vector2(was, was)) label.CustomMinimumSize = drawn ? new Vector2(size, size) : Vector2.Zero;
        (label.Text, label.AccessibilityName) = drawn ? ("", Fallback(icon)) : (Fallback(icon), ""); label.QueueRedraw();
    }

    private static void Paint(Label label)
    {
        int size = label.GetMeta(SizeMeta, 0).AsInt32(); if (size == 0) return;
        float free = label.Size.X - size, from = label.HorizontalAlignment switch { HorizontalAlignment.Center => free / 2, HorizontalAlignment.Right => free, _ => 0 };
        Signs.Draw(label, new Vector2(from, (label.Size.Y - size) / 2), label.GetMeta("icon").AsString(), size, label.GetThemeColor("font_color"), ControlStates.Told(label), label.HasThemeColorOverride("font_color"));
    }

    public static RowFace FaceOf(string row, TokenSet tokens, string? place = null) =>
        (Faces ?? RowFaces.Empty).Face(row, tokens.FaceStep, place);

    public static void Apply(Button button, string row, TokenSet tokens, int size, string? place = null, bool textSize = false)
    {
        RowFace face = FaceOf(row, tokens, place); RowFaces faces = Faces ?? RowFaces.Empty;
        if (face.Icon != null && faces.WordOf(row, place) is { } word) { Named(button, face.Icon, tokens, size, faces.KeyOf(row, place), word); }
        else if (face.Icon != null) Apply(button, face.Icon, size);
        else
        {
            Bare(button); if (textSize) button.AddThemeFontSizeOverride("font_size", size);
        }
        if (face.Text != null) Instead(button, face.Text);
        button.SetMeta(RowMeta, row);
    }

    // Q3.1: an icon with the short name that stands below it until its key is known (NameGroup). `suffix` goes with the name.
    public static void Named(Button button, string icon, TokenSet tokens, int size, string key, string word, string suffix = "")
    {
        // The older switch that writes every face's words beside its icon has them there already.
        if (tokens.FaceStep != FaceStep.Quiet) { Apply(button, icon, size); return; }
        IconMark? mark = IconMark.Of(button); bool shown = mark is { Shown: true };
        if (shown) mark!.Show(false);
        Put(button, icon, size); IconMark.Put(button, key, word + suffix, button.Icon as SignIcon, tokens); button.AccessibilityName = word;
        if (shown) mark!.Show(true);
    }

    // The same for a tab of the window: the row of the layouts has a face for each place, and a place without one its own title, if that is short.
    public static void NamedPlace(Button button, string icon, TokenSet tokens, int size, string place, string title, string suffix = "")
    {
        if (((Faces ?? RowFaces.Empty).WordOf("workspace.set", place) ?? (title.Length <= RowFaces.MaxShort ? title : null)) is { } word) Named(button, icon, tokens, size, PlaceKey(place), word, suffix);
        else Apply(button, icon, size);
    }
    public static string PlaceKey(string place) => "workspace.set@" + place;
}
