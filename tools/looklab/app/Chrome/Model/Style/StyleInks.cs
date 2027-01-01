using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// What an ink is made of: a step of a ramp, a colour, or a mix of two such (From, To). Means: the meaning that it was found under. Strong: it is the one for high contrast.
// Token: today's colour that it is, for which the user may have one of their own. Fault: why it is none.
internal sealed record InkAt(StyleInk Ink, string Means, bool Strong, string? Token, InkAt? From = null, InkAt? To = null, string? Fault = null);

// The inks of a style with those that it falls back to, in one theme, with or without high contrast. The check of a file and the drawing both ask it, and nobody else
// says where an ink comes from: what stands here without a Fault can be drawn.
internal sealed class StyleInks
{
    // What nobody may take for another thing: a preview, a lock, a conflict (a case of state.invalid) or an error, and the selection; and the classes of pieces among themselves.
    private static readonly string[] Things = { "state.preview", "mark.protected", "state.invalid", "severity.error", "mark.selected" }, Classes = { "class.1", "class.2", "class.3", "class.4", "class.5", "class.6", "class.overflow" };
    // An error has the colour of what is refused.
    private static readonly IReadOnlyList<(string A, string B)> Pairs = new[] { Things, Classes }.SelectMany(group => group.SelectMany((a, at) => group.Skip(at + 1).Select(b => (a, b)))).Where(pair => pair != ("state.invalid", "severity.error")).ToArray();

    private readonly IReadOnlyList<StyleFile> steps; private readonly StyleWords words; private readonly ThemeFamily theme; private readonly bool high, dark;
    // The meanings that take plain's ink, since the style's came too close to another one.
    private readonly HashSet<string> plains = new(StringComparer.Ordinal); private readonly List<string> close = new(), near = new();

    private StyleInks(IReadOnlyList<StyleFile> steps, StyleWords words, ThemeFamily theme, bool high) { this.steps = steps; this.words = words; this.theme = theme; this.high = high; dark = theme.Scheme == "dark"; }

    // steps: the style first, and `plain`, whose words these are, left out. For a part out of another style, that one's steps come before.
    public static StyleInks Made(IReadOnlyList<StyleFile> steps, StyleWords words, ThemeFamily theme, bool high)
    {
        var inks = new StyleInks(steps, words, theme, high); inks.Fault = inks.FirstFault();
        if (inks.Fault == null && steps.Count > 0) { inks.KeepApart(new StyleInks(Array.Empty<StyleFile>(), words, theme, high)); inks.Fault = inks.FirstFault(); }
        return inks;
    }

    // Why the files cannot be used together, or null.
    public string? Fault { get; private set; }
    // The pairs that were too close and are plain's now; and those that are close but no closer than in plain.
    public IReadOnlyList<string> Close => close;
    public IReadOnlyList<string> Near => near;

    // By a meaning or by one of today's names.
    public InkAt Of(string name) => Of(name, high, null);

    // within: the mix that this is an end of. An end is asked without high contrast, and is no mix itself; so the way ends after two steps, whatever the files say.
    private InkAt Of(string name, bool strong, string? within)
    {
        string token = words.Token(name)!, means = name; StyleToken today = words.Tokens[token]; Two<StyleInk>? most = null, ink = null;
        // Nobody draws with this meaning today: the style's own ink for it, or the plain ink that stands for it.
        bool own = words.Stands.ContainsKey(name) && today.Means != name; if (own) { most = strong ? Says(name, true) : null; ink = most ?? Says(name, false); own = ink != null; }
        if (!own) { means = today.Means; most = strong ? Says(means, true) ?? today.High : null; ink = most ?? Says(means, false) ?? today.Ink; }
        StyleInk found = ink!.Value.Of(dark); string? mine = own ? null : token;
        if (found is not StyleInk.Mix mix) return new InkAt(found, means, most != null, mine);
        if (within != null) return new InkAt(found, means, false, mine, Fault: $"{within} is a mix with {name}, which is a mix itself");
        InkAt from = Of(mix.From, false, means), to = Of(mix.To, false, means); return new InkAt(found, means, most != null, mine, from, to, from.Fault ?? to.Fault);
    }

    private Two<StyleInk>? Says(string means, bool strong)
    {
        if (!plains.Contains(means)) foreach (StyleFile step in steps) if ((strong ? step.High : step.Inks).TryGetValue(means, out Two<StyleInk> ink)) return ink;
        return null;
    }

    private string? FirstFault() => words.Stands.Keys.Concat(words.Tokens.Keys).Select(name => Of(name).Fault).FirstOrDefault(fault => fault != null);

    // The colour of an ink with the knobs that are on.
    public static Rgb Colour(InkAt at, ThemeFamily theme, IReadOnlyDictionary<string, double> knobs)
    {
        if (at.Fault != null) return TokenSet.MissingColour;
        switch (at.Ink)
        {
            case StyleInk.Ramp ramp: return theme.Step(ramp.Name, ramp.At, knobs).ToSrgb();
            case StyleInk.Mix mix:
                Rgb a = Colour(at.From!, theme, knobs), b = Colour(at.To!, theme, knobs); double t = Math.Clamp(knobs[mix.Knob] * mix.Scale, 0, 1);
                return new Rgb(a.R + (b.R - a.R) * t, a.G + (b.G - a.G) * t, a.B + (b.B - a.B) * t);
            // The ends of the scale, which high contrast is for, are no matter of taste.
            case StyleInk.Own { Colour: var own } when at.Strong: return own.ToSrgb();
            case StyleInk.Own { Colour: var own }:
                // The knobs move a colour of the style's own as ThemeFamily.Step moves a ramp; the hue of the accent is the accent's alone.
                double l = Math.Clamp(.5 + (own.L - .5) * knobs["contrast"] + knobs["tone"], 0, 1), hue = knobs["accentHue"];
                return new Oklch(knobs["blackLevel"] + (1 - knobs["blackLevel"]) * l, own.C, at.Means.StartsWith("accent.", StringComparison.Ordinal) && hue != theme.Knobs["accentHue"].Default ? hue : own.H).ToSrgb();
            default: throw new InvalidOperationException("an ink of no kind");
        }
    }

    // Two of a kind are too close where a sight has them nearer than the limit of the sticker palettes, which the check of the colour table has too (tools/design/colour_meanings.py), and nearer
    // than `plain` has them: today's green and red are one for some eyes, and a style is not worse for that. The closest pair goes first, and both take plain's ink. Measured with the
    // knobs as they are shipped, for it is the file that is judged and not the user's tuning.
    private void KeepApart(StyleInks plain)
    {
        bool Has(string name) => Says(name, false) != null || high && Says(name, true) != null;
        if (!Pairs.Any(pair => Has(pair.A) || Has(pair.B))) return;
        Dictionary<string, double> knobs = theme.Knobs.ToDictionary(knob => knob.Key, knob => knob.Value.Default, StringComparer.Ordinal);
        Dictionary<(string, string), Rgb> Seen(StyleInks inks) => Things.Concat(Classes).SelectMany(name => ColourMetric.Visions.Select(sight => (name, sight, Colour(inks.Of(name), theme, knobs)))).ToDictionary(one => (one.name, one.sight), one => ColourMetric.Simulate(one.Item3, one.sight));
        Dictionary<(string, string), Rgb> then = Seen(plain); string where = theme.Id + (high ? " with high contrast" : "");
        while (true)
        {
            Dictionary<(string, string), Rgb> now = Seen(this);
            var under = Pairs.Where(pair => Has(pair.A) || Has(pair.B)).SelectMany(pair => ColourMetric.Visions.Select(sight => (pair.A, pair.B, Sight: sight, Limit: sight == "normal" ? StickerPalette.Needed : StickerPalette.NeededSimulated,
                Far: ColourMetric.Distance(now[(pair.A, sight)], now[(pair.B, sight)]), Before: ColourMetric.Distance(then[(pair.A, sight)], then[(pair.B, sight)])))).Where(one => one.Far < one.Limit).OrderBy(one => one.Far / one.Limit).ToArray();
            string Said((string A, string B, string Sight, double Limit, double Far, double Before) one) => FormattableString.Invariant($"{one.A} and {one.B} too close in {where} ({one.Far:0.000} of {one.Limit} in {one.Sight} sight)");
            if (under.Where(one => one.Far < one.Before).ToArray() is not { Length: > 0 } worse) { near.AddRange(under.Select(one => Said(one) + ", as plain has them")); return; }
            close.Add(Said(worse[0]) + ", and takes both from plain"); plains.Add(worse[0].A); plains.Add(worse[0].B);
        }
    }
}
