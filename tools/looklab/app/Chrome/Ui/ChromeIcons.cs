using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using Godot;

namespace Magic600.Chrome;

// Icons by meaning (ADR-D01.52): the design data maps each icon the chrome uses to a glyph of the installed
// placeholder icon font and to a short text that stands in when the font is not installed.
public static class ChromeIcons
{
    public const string RowMeta = "row";
    // The size of the glyph of a drawn empty state; the frame sets it from the token set.
    public static int EmptySize { get; set; } = 48;
    public static IconSet? Set { get; private set; }
    public static RowFaces? Faces { get; set; }
    public static bool Installed => font != null;
    private static FontFile? font;
    private static readonly Dictionary<string, int> Codepoints = new(StringComparer.Ordinal);

    public static void Use(IconSet set)
    {
        Set = set; font = null; Codepoints.Clear();
        if (ChromeFonts.Find(set.Font) is not { } fontPath || ChromeFonts.Find(set.Codepoints) is not { } table) return;
        try
        {
            using JsonDocument d = JsonDocument.Parse(File.ReadAllText(table));
            foreach (JsonProperty p in d.RootElement.EnumerateObject()) if (p.Value.TryGetInt32(out int code)) Codepoints[p.Name] = code;
        }
        catch (Exception ex) when (ex is JsonException or IOException or InvalidOperationException) { Codepoints.Clear(); return; }
        var loaded = new FontFile();
        if (loaded.LoadDynamicFont(fontPath) == Error.Ok) { loaded.Antialiasing = TextServer.FontAntialiasing.Gray; font = loaded; }
    }

    // The glyph of an icon, or null when the icon, its glyph or the font is missing.
    public static string? Glyph(string icon) =>
        font != null && Set != null && Set.Icons.TryGetValue(icon, out IconEntry? entry) && Codepoints.TryGetValue(entry.Glyph, out int code) ? char.ConvertFromUtf32(code) : null;

    // Text that is not an icon id is shown as it is.
    public static string Fallback(string icon) => Set != null && Set.Icons.TryGetValue(icon, out IconEntry? entry) ? entry.Fallback : icon;

    private static string Dress(Control control, string icon, int size)
    {
        if (Glyph(icon) is not { } glyph) { control.RemoveThemeFontOverride("font"); control.RemoveThemeFontSizeOverride("font_size"); return Fallback(icon); }
        control.AddThemeFontOverride("font", font!); control.AddThemeFontSizeOverride("font_size", size);
        return glyph;
    }

    public static void Apply(Button button, string icon, int size) { IconMark.Drop(button); Put(button, icon, size); }
    private static void Put(Button button, string icon, int size) { button.Text = Dress(button, icon, size); button.SetMeta("icon", icon); }
    public static void Apply(Label label, string icon, int size) { label.Text = Dress(label, icon, size); label.SetMeta("icon", icon); }

    public static RowFace FaceOf(string row, TokenSet tokens, string? place = null) =>
        (Faces ?? RowFaces.Empty).Face(row, tokens.FaceStep, place);

    public static void Apply(Button button, string row, TokenSet tokens, int size, string? place = null, bool textSize = false)
    {
        RowFace face = FaceOf(row, tokens, place); RowFaces faces = Faces ?? RowFaces.Empty;
        if (face.Icon != null && faces.WordOf(row, place) is { } word) { Named(button, face.Icon, tokens, size, faces.KeyOf(row, place), word); }
        else if (face.Icon != null) Apply(button, face.Icon, size);
        else
        {
            IconMark.Drop(button); button.RemoveThemeFontOverride("font");
            if (textSize) button.AddThemeFontSizeOverride("font_size", size);
            else button.RemoveThemeFontSizeOverride("font_size");
            button.RemoveMeta("icon");
        }
        if (face.Text != null) { button.Text = face.Text; if (face.Icon != null) button.RemoveThemeFontOverride("font"); }
        button.SetMeta(RowMeta, row);
    }

    // Q3.1: an icon with the short name that stands below it until its key is known (NameGroup). `suffix` goes with the name.
    public static void Named(Button button, string icon, TokenSet tokens, int size, string key, string word, string suffix = "")
    {
        // The older switch that writes every face's words beside its icon has them there already.
        if (tokens.FaceStep != FaceStep.Quiet) { Apply(button, icon, size); return; }
        IconMark? mark = IconMark.Of(button); bool shown = mark is { Shown: true };
        if (shown) mark!.Show(false);
        Put(button, icon, size); string? glyph = Glyph(icon);
        IconMark.Put(button, key, word + suffix, glyph, glyph == null ? null : font, size, tokens);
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
