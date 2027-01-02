using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2's art round, S5.15: the puzzle in a style. The colours of the stickers stand in data/design/palettes.json under `styles`, each palette under
// the name of its style; a style.json holds only such a name and how the filter leaves out (StylePuzzle), and no colour [D01.49].

/// <summary>How a piece looks that the filter leaves out: how much of it is left, how wide its line is, and how grey it is.</summary>
public sealed record LeftOut(double Strength, double Width, double Grey);

/// <summary>The block `puzzle` of a style.json. `LeftOut` has the ways `thin`, `outlined` and `gone` that the style says something of. `Grow` is the size of the
/// kept pieces while the filter's words are in hand: it is read, and nothing draws it yet, since the core has no size for each piece.</summary>
public sealed record StylePuzzle(string Palette, IReadOnlyDictionary<string, LeftOut> LeftOut, double Grow)
{
    public static readonly IReadOnlyList<string> Ways = Array.AsReadOnly(new[] { "thin", "outlined", "gone" });
}

/// <summary>The sticker palette of a style: its colours, the share of light that the darkest face keeps, its edge where the style's package says one (width
/// in pixels, and the share of light of the sticker's own colour), and the ground that it was drawn on.</summary>
public sealed record StylePalette(StickerPalette Stickers, double Darkest, (double Px, double Light)? Edge, Rgb Ground)
{
    // Under these no palette is used. Between them and what the offered palettes keep (StickerPalette.Needed) a pair is named and may stand.
    public const double Refused = .06, RefusedSimulated = .03;
    public string Id => Stickers.Id;

    /// <summary>The pairs of colours that are nearer than an offered palette allows, for each kind of sight, the nearest first.</summary>
    public IReadOnlyList<(Rgb A, Rgb B, string Sight, double Apart)> Near() => Pairs(StickerPalette.Needed, StickerPalette.NeededSimulated);
    private IReadOnlyList<(Rgb A, Rgb B, string Sight, double Apart)> Pairs(double normal, double simulated) =>
        ColourMetric.Visions.SelectMany(sight => Enumerable.Range(0, Stickers.Colours.Count).SelectMany(i => Enumerable.Range(i + 1, Stickers.Colours.Count - i - 1).Select(j => (A: Stickers.Colours[i], B: Stickers.Colours[j])))
            .Select(pair => (pair.A, pair.B, Sight: sight, Apart: ColourMetric.Distance(ColourMetric.Simulate(pair.A, sight), ColourMetric.Simulate(pair.B, sight)))))
            .Where(pair => pair.Apart < (pair.Sight == "normal" ? normal : simulated)).OrderBy(pair => pair.Apart).ToArray();
    /// <summary>Why it is not used, or null.</summary>
    public string? Why() => Pairs(Refused, RefusedSimulated) is { Count: > 0 } wrong ? string.Create(CultureInfo.InvariantCulture, $"{wrong[0].A.Hex} and {wrong[0].B.Hex} are {wrong[0].Apart:.000} apart ({wrong[0].Sight})") : null;

    // The palettes of the styles in the text of palettes.json.
    public static IReadOnlyList<StylePalette> Parse(string text)
    {
        using JsonDocument d = J.Parse(text); JsonElement root = J.Root(d, "magic600-design-palettes", "palettes", "styles"); var found = new List<StylePalette>();
        foreach (JsonElement one in root.GetProperty("styles").EnumerateArray())
        {
            J.Keys(one, "palette", "id", "name", "family", "colours", "darkest", "edge", "ground"); string id = J.Text(one, "id");
            Rgb[] colours = one.GetProperty("colours").EnumerateArray().Select(colour => Hex(id, colour)).ToArray(); if (colours.Length != 8) throw J.Error(id, "a style's palette has eight colours");
            double darkest = J.Number(one.GetProperty("darkest"), "darkest"); if (darkest is not (> 0 and <= 1)) throw J.Error(id, "darkest is a share of the light");
            (double, double)? edge = null;
            if (one.GetProperty("edge") is { ValueKind: not JsonValueKind.Null } says)
            {
                J.Keys(says, "edge", "px", "light"); edge = (J.Number(says.GetProperty("px"), "px"), J.Number(says.GetProperty("light"), "light"));
                if (edge is not ( > 0 and <= 4, > 0 and <= 1)) throw J.Error(id, "an edge is up to 4 pixels wide, and has a share of the light");
            }
            if (found.Any(had => had.Id == id)) throw J.Error(id, "stands twice");
            found.Add(new StylePalette(new StickerPalette(id, J.Text(one, "name"), J.Text(one, "family"), colours, new Dictionary<string, double>()), darkest, edge, Hex(id, one.GetProperty("ground"))));
        }
        return found;
    }
    private static Rgb Hex(string id, JsonElement value)
    {
        string text = value.ValueKind == JsonValueKind.String ? value.GetString()! : ""; if (!Regex.IsMatch(text, @"\A#[0-9a-f]{6}\z")) throw J.Error(id, "a colour is # and six figures");
        double At(int from) => int.Parse(text.AsSpan(from, 2), NumberStyles.HexNumber, CultureInfo.InvariantCulture) / 255.0; return new Rgb(At(1), At(3), At(5));
    }
}

/// <summary>Which colours the stickers have. The palette that the person chose goes before that of the style; where there is neither the core has its own, as
/// in `plain`. The colours of another style wait for the end of a move, so no frame of one has them.</summary>
public sealed class PuzzleColours
{
    private readonly IReadOnlyList<StylePalette> palettes; private readonly Action<string> report; private readonly HashSet<string> said = new(StringComparer.Ordinal);
    private StickerPalette? chosen, style; private bool waits;
    public PuzzleColours(IReadOnlyList<StylePalette> palettes, Action<string> report) { this.palettes = palettes; this.report = report; }

    /// <summary>The palette to draw with, or null for the core's own.</summary>
    public StickerPalette? Now => chosen ?? style;
    /// <summary>Whether the core has another one than `Now` and may be told of it at this step.</summary>
    public bool Due(bool sent, bool moving) => !sent && !(waits && moving);
    public void Sent() => waits = false;

    /// <summary>The person chose one, or none. True where the stickers have other colours now.</summary>
    public bool Choose(StickerPalette? palette) { StickerPalette? was = Now; chosen = palette; if (ReferenceEquals(was, Now)) return false; waits = false; return true; }
    /// <summary>Another style stands. One that names a palette which is not there, or whose colours are too near, leaves those of today, and that is said once.</summary>
    public bool Follow(IPartStyle now)
    {
        StickerPalette? was = Now; style = null;
        if ((now as StyleLook)?.Puzzle is { } puzzle)
        {
            StylePalette? found = palettes.FirstOrDefault(one => one.Id == puzzle.Palette); string? why = found == null ? "it is not there" : found.Why();
            if (why == null) style = found!.Stickers; else if (said.Add(puzzle.Palette)) report($"the style {now.Name}: the sticker palette {puzzle.Palette} is not used: {why}");
        }
        if (ReferenceEquals(was, Now)) return false;
        waits = true; return true;
    }
}
