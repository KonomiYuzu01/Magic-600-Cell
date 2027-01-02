using Godot;

namespace Magic600.Chrome;

// ADR-D01.77's arrows, orientation glyphs, set-kind glyphs and block marks, drawn as their neutral placeholders
// (InstrumentPlaceholders) the way a Grip frame mark draws its label: the value's letter in a plain square with its
// ticks under it, all in the value's own role colour. A value that has a sign of its own (InstrumentRoles.Sign) is drawn
// with it, in the same place. Nothing in ADR-D02 calls them; ADR-D03's canvas places them. Each call returns false and draws nothing for a role of another form or none.
public static class InstrumentGlyphs
{
    // An orientation glyph, a set-kind glyph or a block mark, centred at a point. `radius` is the square's half side
    // where the place is smaller than a grip mark (a rail cell, D15); without it the square is a grip mark's.
    public static bool Draw(CanvasItem on, Vector2 at, string role, TokenSet tokens, int? radius = null) =>
        InstrumentPlaceholders.Resolve(role) is { Form: PlaceholderForm.Glyph } glyph && (Sign(on, at, role, tokens, radius) || Square(on, at, glyph, tokens, radius));

    // As wide as the square.
    private static bool Sign(CanvasItem on, Vector2 at, string role, TokenSet tokens, int? radius)
    {
        int size = 2 * (radius ?? GripMarks.Radius(tokens)); return InstrumentRoles.Sign(role) is { } meaning && Signs.Draw(on, at - new Vector2(size, size) / 2, meaning, size, tokens.C(role));
    }

    // An arrow: its tail is the source and its head the destination; the square sits at the head.
    public static bool Arrow(CanvasItem on, Vector2 source, Vector2 destination, string role, TokenSet tokens)
    {
        if (InstrumentPlaceholders.Resolve(role) is not { Form: PlaceholderForm.Arrow } glyph) return false;
        on.DrawLine(source, destination, tokens.C(role), 1, true);
        return Square(on, destination, glyph, tokens);
    }

    // The state arrow (ADR-D03.24): the shaft from the tail to the head, dashed where the Wanted piece is derived from
    // the Target, and the arrow's square at the head unless the head carries a mark of its own.
    public static bool State(CanvasItem on, Vector2 tail, Vector2 head, bool derived, bool square, TokenSet tokens)
    {
        if (InstrumentPlaceholders.Resolve(StateArrow.Instrument) is not { Form: PlaceholderForm.Arrow } glyph) return false;
        if (derived) on.DrawDashedLine(tail, head, tokens.C(glyph.Role), 1, GripMarks.Radius(tokens));
        else on.DrawLine(tail, head, tokens.C(glyph.Role), 1, true);
        return !square || Square(on, head, glyph, tokens);
    }

    // ADR-D03.25's overlap mark. The design system has no slot for it yet (the slot is proposed), so it draws in the
    // state arrow's colour: a ring round the point, with a dot inside for "toward" (1) and a cross for "away" (-1).
    public static void Overlap(CanvasItem on, Vector2 at, int sign, TokenSet tokens)
    {
        float radius = GripMarks.Radius(tokens) + 3; Color colour = tokens.C(StateArrow.Instrument);
        on.DrawArc(at, radius, 0, Mathf.Tau, 32, colour, 1, true);
        if (sign > 0) on.DrawCircle(at, radius / 3, colour);
        if (sign < 0)
        {
            float reach = radius * .5f;
            on.DrawLine(at + new Vector2(-reach, -reach), at + new Vector2(reach, reach), colour, 1, true);
            on.DrawLine(at + new Vector2(-reach, reach), at + new Vector2(reach, -reach), colour, 1, true);
        }
    }

    // ADR-D03.25's outside mark, also a proposed slot: a short bar. With a direction it lies along the pane's edge,
    // just inside it, and a chevron points out across it; `outward` is that direction, a unit vector. With none it is
    // the bar alone, at the point.
    public static void Outside(CanvasItem on, Vector2 at, Vector2? outward, TokenSet tokens)
    {
        float half = GripMarks.Radius(tokens); Color colour = tokens.C(StateArrow.Instrument);
        if (outward is not { } way) { on.DrawLine(at - Vector2.Right * half, at + Vector2.Right * half, colour, 2); return; }
        Vector2 along = new(-way.Y, way.X), centre = at - way;
        on.DrawLine(centre - along * half, centre + along * half, colour, 2);
        Vector2 tip = centre - way * 2, back = tip - way * half;
        on.DrawLine(back - along * half * .6f, tip, colour, 1, true);
        on.DrawLine(back + along * half * .6f, tip, colour, 1, true);
    }

    // A block outline: a plain rectangle round the region, the square at its top-left corner.
    public static bool Outline(CanvasItem on, Rect2 region, string role, TokenSet tokens)
    {
        if (InstrumentPlaceholders.Resolve(role) is not { Form: PlaceholderForm.Outline } glyph) return false;
        on.DrawRect(region, tokens.C(role), false, 1);
        return Square(on, region.Position, glyph, tokens);
    }

    // A block's anchor in a view that does not outline it (ADR-D03.21): the outline's square alone, at a point. The
    // slot `block.anchor` that ADR-D03 proposes is not accepted, so the block's outline role draws it.
    public static bool Anchor(CanvasItem on, Vector2 at, string role, TokenSet tokens) =>
        InstrumentPlaceholders.Resolve(role) is { Form: PlaceholderForm.Outline } glyph && Square(on, at, glyph, tokens);

    private static bool Square(CanvasItem on, Vector2 at, PlaceholderGlyph glyph, TokenSet tokens, int? small = null)
    {
        int radius = small ?? GripMarks.Radius(tokens), size = radius + 2;
        Color colour = tokens.C(glyph.Role);
        Font font = ThemeDB.FallbackFont;
        on.DrawRect(new Rect2(at - new Vector2(radius, radius), new Vector2(radius * 2, radius * 2)), colour, false, 1);
        float width = font.GetStringSize(glyph.Letter, HorizontalAlignment.Left, -1, size).X;
        on.DrawString(font, at + new Vector2(-width / 2, (font.GetAscent(size) - font.GetDescent(size)) / 2),
            glyph.Letter, HorizontalAlignment.Left, -1, size, colour);
        float step = radius * 2f / (glyph.Ticks + 1);
        for (int k = 1; k <= glyph.Ticks; k++)
            on.DrawLine(new Vector2(at.X - radius + step * k, at.Y + radius + 1), new Vector2(at.X - radius + step * k, at.Y + radius + (small == null ? 4 : 3)), colour, 1);
        return true;
    }
}
