shader_type canvas_item;
render_mode blend_disabled, unshaded;
#include "common.gdshaderinc"
// The lit and the shaded side of an edge (edge.light): a body of one ink whose rim falls off. What stands up is light above left and dark
// below right; what is sunk, or pressed, the other way round, so that it is told apart without colour.

uniform vec4 tone = vec4(0.5, 0.5, 0.5, 1.0);   // the ink of the body
uniform float corner = 2.0;                     // in pixels at text size 1, as the two below
uniform float width = 1.5;                      // of the rim
uniform float line = 0.0;                       // of an outline in line_ink
uniform int corner_kind = 0;                    // 0 round, 1 cut, 2 square
uniform float rise = 0.6;                       // how steep the rim is; below 0 the body is sunk
uniform float grain = 0.0;                      // from 0 to 1
uniform vec4 line_ink = vec4(0.0, 0.0, 0.0, 1.0);

void fragment()
{
    vec2 at = bake_at(UV); float round_by = px(corner), rim = max(px(width), 1.0), outside = outline_box(at, bake_size, round_by, corner_kind);
    float steep = state(PRESSED) ? -0.7 * rise : rise, on_rim = 1.0 - smoothstep(0.0, rim, -outside);
    vec3 body = to_light(tone.rgb) * lit(outline_out(at, bake_size, round_by, corner_kind) * steep * on_rim);
    body *= 1.0 + grain * 0.5 * (noise_cloud(at, vec2(px(2.5)), 2, 3) - 0.5);
    vec3 ink = to_ink(body); float ring = line > 0.0 ? cover(-outside - max(px(line), 1.0)) * line_ink.a : 0.0;
    COLOR = vec4(grain_fine(mix(ink, line_ink.rgb, ring), at), tone.a * cover(outside));
}
