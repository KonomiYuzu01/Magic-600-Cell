shader_type canvas_item;
render_mode blend_disabled, unshaded;
#include "common.gdshaderinc"
// What tells the states of a control apart without colour (ControlForms.cs, ControlMark): a line along its edge, whole or broken, a bar at each
// side, and signs at the upper right. It lies over the control's body and is clear everywhere else. Lengths are in pixels at text size 1.

uniform float line = 0.0;                       // how thick, and how far within the edge
uniform float gap = 0.0;
uniform float dash = 0.0;                       // 0: whole. Broken into pieces of this length, with as much between them
uniform vec4 line_ink = vec4(0.0, 0.0, 0.0, 1.0);
uniform vec4 sides = vec4(0.0);                 // the bars: left, top, right, bottom
uniform vec4 left_ink = vec4(0.0, 0.0, 0.0, 1.0);
uniform vec4 top_ink = vec4(0.0, 0.0, 0.0, 1.0);
uniform vec4 right_ink = vec4(0.0, 0.0, 0.0, 1.0);
uniform vec4 bottom_ink = vec4(0.0, 0.0, 0.0, 1.0);
uniform int signs = 0;                          // 1 waits: a ring. 2 is locked: a full square. 4 works: three points
uniform vec4 sign_ink = vec4(0.0, 0.0, 0.0, 1.0);
uniform float corner = 2.0;
uniform int corner_kind = 0;                    // 0 round, 1 cut, 2 square

// One ink over another, both with their cover.
vec4 over(vec4 low, vec3 ink, float much) { float all = much + low.a * (1.0 - much); return vec4(all > 0.0 ? (ink * much + low.rgb * low.a * (1.0 - much)) / all : ink, all); }

void fragment()
{
    vec2 at = bake_at(UV), size = bake_size; float outside = outline_box(at, size, px(corner), corner_kind), body = cover(outside); vec4 sum = vec4(line_ink.rgb, 0.0);
    if (line > 0.0)
    {
        float thick = max(px(line), 1.0), into = -outside - px(gap), much = clamp(into + 0.5, 0.0, 1.0) * clamp(thick - into + 0.5, 0.0, 1.0);
        if (dash > 0.0) { vec2 way = min(at, size - at); float along = way.y < way.x ? at.x : at.y; much *= step(fract(along / (2.0 * px(dash))), 0.5); }
        sum = over(sum, line_ink.rgb, much * line_ink.a * body);
    }
    vec4 wide = vec4(px(sides.x), px(sides.y), px(sides.z), px(sides.w)); wide = mix(vec4(0.0), max(wide, 1.0), step(0.001, sides));
    sum = over(sum, left_ink.rgb, clamp(wide.x - at.x + 0.5, 0.0, 1.0) * left_ink.a * body); sum = over(sum, right_ink.rgb, clamp(wide.z - (size.x - at.x) + 0.5, 0.0, 1.0) * right_ink.a * body);
    sum = over(sum, top_ink.rgb, clamp(wide.y - at.y + 0.5, 0.0, 1.0) * top_ink.a * body); sum = over(sum, bottom_ink.rgb, clamp(wide.w - (size.y - at.y) + 0.5, 0.0, 1.0) * bottom_ink.a * body);
    vec2 sign_at = vec2(size.x - wide.z - px(7.0), min(px(7.0), size.y * 0.5));
    for (int i = 0; i < 3; i++)
    {
        if ((signs & (1 << i)) == 0) { continue; }
        vec2 way = at - sign_at; float far = length(way), much;
        if (i == 0) { much = clamp(px(3.0) - far + 0.5, 0.0, 1.0) * clamp(far - px(1.5) + 0.5, 0.0, 1.0); }
        else if (i == 1) { much = cover(max(abs(way.x), abs(way.y)) - px(2.5)); }
        else { float x = abs(way.x); much = cover(min(length(vec2(x - px(3.0), way.y)), far) - px(1.1)); }
        sum = over(sum, sign_ink.rgb, much * sign_ink.a * body); sign_at.x -= px(9.0);
    }
    COLOR = sum;
}
