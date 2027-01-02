using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

// The one way by which the window puts a style on (GRAPHITE.3, the program's side). The host makes it with its resolver and calls
//   on.Put("graphite", appearance.Resolve());     when a style is chosen: by the start variable now, and later by the pictures in the settings
//   on.Follow(appearance.Resolve());              at each change of theme, contrast, text size, density, knobs and motion, after the frame has the tokens
// A style that cannot be used is said once, and what was on stays on. `plain` follows the tokens of the frame (ChromeFrame.Dress), so nothing is put for it here.
public sealed class StyleOn
{
    public const string Variable = "M600_STYLE";
    private readonly StyleResolver styles; private readonly Action<string> say; private readonly HashSet<string> said = new(StringComparer.Ordinal);
    private TokenSet? tokens;

    public StyleOn(StyleResolver styles, Action<string> say) { this.styles = styles; this.say = say; }

    // The style that is on.
    public string Id { get; private set; } = PlainStyle.Id;

    public bool Put(string id, TokenSet tokens)
    {
        if (id != PlainStyle.Id && styles.Why(id) is { } why) { if (said.Add(id)) say($"The style {id} cannot be used, and {Id} stays: {why}"); return false; }
        Id = id; this.tokens = tokens; PartStyles.Put(styles.Look(id, tokens)); return true;
    }

    public void Follow(TokenSet tokens)
    {
        if (Id == PlainStyle.Id || ReferenceEquals(tokens, this.tokens)) return;
        this.tokens = tokens; PartStyles.Put(styles.Look(Id, tokens));
    }

    // What the start asks for: a style, or why there is none. A unit of a solver run has the window that it is scored in.
    public static (string? Id, string? Why) Asked(string? style, string? unit)
    {
        style = style?.Trim(); if (string.IsNullOrEmpty(style)) return (null, null);
        return string.IsNullOrEmpty(unit) ? (style, null) : (null, $"{Variable} is not for a unit of a solver run, and {PlainStyle.Id} stays");
    }
}
