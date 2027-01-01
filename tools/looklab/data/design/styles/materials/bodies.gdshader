shader_type canvas_item;
render_mode unshaded;
#include "bodies.gdshaderinc"
#include "bodies.set.gdshaderinc"
// Bodies with depth, lit once by the light baker and shown as they stand now (set.still, set.moving and exposure.light of graphite-bold). Runs in
// the window: a whole set, or a piece of it at another place, with the shadow that it throws while it is up.

uniform vec2 pane_size = vec2(1.0);         // the place that is drawn, in pixels of the window
uniform vec4 piece_from = vec4(0.0);        // the piece of the set; nothing: all of it
uniform vec4 piece_to = vec4(0.0);          // where it lies within the pane
uniform vec4 piece_form = vec4(0.0);        // 0 corners cut by z, 1 a ring of eight sides with y as its inner share, 2 eight sides; w: how high it is up
varying vec2 place;

float piece_outside(vec2 d, vec2 half_size) { if (piece_form.x > 0.5) { return eight_sides(d) - half_size.x; } vec2 a = abs(d) - half_size; return max(max(a.x, a.y), (a.x + a.y + piece_form.z) * 0.70711); }

void vertex() { place = VERTEX; }

void fragment()
{
    if (piece_from.z <= 0.0) { vec2 at = place / pane_size * set_size; Lit a = set_lit(at); COLOR = set_ink(a, at, set_there(at, a, set_size.x / pane_size.x), FRAGCOORD.xy) * vec4(1.0, 1.0, 1.0, COLOR.a); }
    else
    {
        vec2 half_size = piece_to.zw * 0.5, d = place - piece_to.xy - half_size, at = piece_from.xy + (place - piece_to.xy) / piece_to.zw * piece_from.zw; float inside = 1.0 - smoothstep(-0.6, 0.6, piece_outside(d, half_size)), up = piece_form.w, dark = 0.0;
        if (up > 0.0) { dark = 0.62 * (1.0 - smoothstep(-up * 0.5, up * 0.9 + 2.0, piece_outside(d - vec2(0.62, 0.84) * up, half_size))); }
        if (piece_form.x == 1.0) { float ring = eight_sides(d) - half_size.x * piece_form.y; inside *= smoothstep(-0.6, 0.6, ring); dark *= smoothstep(-up, up * 0.4 + 0.001, ring); }
        Lit a = set_lit(clamp(at, vec2(0.0), set_size)); vec4 ink = set_ink(a, at, 1.0, FRAGCOORD.xy); float there = inside + (1.0 - inside) * dark; COLOR = vec4(ink.rgb * inside / max(there, 1e-4), there * COLOR.a);
    }
}
