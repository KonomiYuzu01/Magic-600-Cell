shader_type canvas_item;
render_mode blend_disabled, unshaded;
#include "common.gdshaderinc"
// The soft shadow that a body throws on what lies below it (shade.soft). It is a picture larger than the body by shade_out on each side;
// BakeForms.Shade works that out. Draw it first, then the body on it. Two shadows lie on each other: a narrow one where the body
// stands, and a wide one that falls to the lower right.

uniform vec4 shade_ink = vec4(0.0, 0.0, 0.0, 1.0);
uniform float shade_strength = 0.4;
uniform vec4 shade_out = vec4(0.0);             // left, top, right, bottom, in pixels of the picture
uniform float height = 6.0;                     // of the body over the ground, in pixels at text size 1
uniform float corner = 2.0;
uniform float hollow = 0.0;                     // 1: nothing below the body, for one that is seen through

void fragment()
{
    vec2 at = bake_at(UV) - shade_out.xy, body = bake_size - shade_out.xy - shade_out.zw; float high = px(height), round_by = px(corner);
    float wide = soft_box(at - shade_shift(high), body, round_by, high * 0.5), close = soft_box(at - shade_shift(high * 0.25), body, round_by, high * 0.12 + 0.5);
    float dark = 1.0 - (1.0 - wide * 0.7) * (1.0 - close * 0.5); dark *= shade_strength * shade_ink.a * (1.0 - hollow * cover(outline_box(at, body, round_by, 0)));
    // The cover has its grain too, since a wide shadow is a slow gradient.
    dark += dark > 0.004 ? fine(at, 1) : 0.0;
    COLOR = vec4(shade_ink.rgb, clamp(dark, 0.0, 1.0));
}
