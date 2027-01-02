shader_type canvas_item;
render_mode blend_disabled, unshaded;
#include "common.gdshaderinc"
// Everything of the style `graphite` that is one body: the block, a well in it, a key that stands in its slot, a sheet over it, a line cut into it, a
// row, a pin and a dot of light. One light from the upper left, and every thing is one outline drawn in order. Colours are mixed as ink, as the
// drawing that was passed mixes them. Lengths are pixels at text size 1.

uniform int kind = 0;                            // 0 block, 1 well, 2 key, 3 sheet, 4 cut line, 5 row, 6 pin, 7 nothing, 8 lamp
uniform vec4 tone = vec4(0.275, 0.282, 0.294, 1.0);
uniform float inset = 0.0;                       // from the edge of the picture to the body: what stands round it has its place there
uniform float corner = 5.0;
uniform float depth = 7.0;                       // of a well
uniform float height = 2.4;                      // of a key or a sheet over the block
uniform float rim = 1.0;                         // how much of a well's edge is seen
uniform float lift = 0.0;                        // added to the face; a row lies as white of this cover on its ground
uniform vec4 glow = vec4(0.0);                   // the light out of the gap round a key: its ink, and its strength at the key
uniform float reach = 4.0;                       // how far it goes until a third of it is left
uniform float bare = 0.0;                        // 1: at rest there is only the name, and the key comes when it is the chosen one
uniform vec4 edge_ink = vec4(0.447, 0.459, 0.471, 1.0);   // of whole edges, which high contrast has; it is this bright only there

const vec2 LIGHT = vec2(-0.571, -0.821);
// High contrast: no grain, no falling light, no halo, and every edge is a whole line.
bool calm() { return edge_ink.g > 0.6; }

vec4 over(vec4 low, vec3 ink, float much) { much = clamp(much, 0.0, 1.0); float all = much + low.a * (1.0 - much); return vec4(all > 0.0 ? (ink * much + low.rgb * low.a * (1.0 - much)) / all : ink, all); }
// A line of this width whose inner edge lies `from` outside the outline.
float band(float outside, float from, float wide) { return clamp(outside - from + 0.5, 0.0, 1.0) * clamp(from + wide - outside + 0.5, 0.0, 1.0); }

// The ground in one piece: light falls off to the lower right, and the grain is in it.
vec3 block(vec2 at)
{
    vec2 place = at / bake_size; float fall = smoothstep(-0.12, 1.4, 0.55 * place.x + 0.9 * place.y); vec3 ink = mix(tone.rgb + vec3(0.051, 0.055, 0.059), tone.rgb - 0.047, fall);
    return calm() ? tone.rgb : ink + (noise_white(at, 11) - 0.5) * 0.020 + (noise_soft(at, vec2(px(1.8)), 12) - 0.5) * 0.010;
}

vec4 well(vec2 at, vec2 size)
{
    float d = outline_box(at, size, px(corner), 0), deep = px(depth), way = dot(outline_out(at, size, px(corner), 0), LIGHT), far = max(-way, 0.0), near = max(way, 0.0);
    vec4 sum = vec4(0.0);
    // The light falls over the edge: a little is caught beside the lit side, and the ground before the dark side turns away from it.
    if (!calm()) { float falls = clamp(1.0 - (d - px(1.25)) / px(2.5), 0.0, 1.0) * step(0.0, d) * rim; sum = over(sum, vec3(0.0), falls * 0.20 * near); sum = over(sum, vec3(1.0), falls * 0.07 * far); }
    vec3 floor_ink = tone.rgb + (calm() ? 0.0 : 0.11 * far * exp(2.4 * min(d, 0.0) / deep)); sum = over(sum, floor_ink, tone.a * cover(d));
    // Its edge: the side that looks to the light is a fine bright line, and the other one is dark.
    float line = band(d, 0.0, max(px(1.25), 1.0)) * rim;
    return over(over(sum, vec3(0.048), line * (0.35 + 0.60 * near)), calm() ? edge_ink.rgb : vec3(0.70, 0.71, 0.73), line * (calm() ? 1.0 : 0.92 * smoothstep(0.0, 0.75, far)));
}

vec4 key(vec2 at, vec2 size)
{
    float round_by = px(corner), high = px(height), d = outline_box(at, size, round_by, 0), way = dot(outline_out(at, size, round_by, 0), LIGHT); vec4 sum = vec4(0.0);
    bool down = state(PRESSED), off = state(DISABLED), on = state(CHOSEN); bool sunk = down || on && bare < 0.5; float stands = sunk ? 0.35 : 1.0;
    if (bare > 0.5 && !on) { return vec4(vec3(0.97, 0.98, 1.0), (down ? 0.12 : state(HOVER) ? 0.07 : 0.0) * cover(d)); }
    if (glow.a > 0.0 && !off && !calm()) { sum = over(sum, glow.rgb, glow.a * exp(-max(d, 0.0) / px(reach)) * step(0.0, d)); }
    if (!off)
    {
        // Its shadow, then the slot that it stands in: dark, with a light edge where the far side of the slot looks to the light.
        float shade = smoothstep(2.0 * high * stands, -0.6 * high, outline_box(at - vec2(0.6, 0.85) * high * stands, size, round_by, 0)); sum = over(sum, vec3(0.0), 0.55 * shade * step(0.0, d) * (glow.a > 0.0 ? 0.4 : 1.0));
        sum = over(sum, vec3(0.78, 0.79, 0.81), band(d, px(1.4), px(1.0)) * 0.45 * smoothstep(0.0, 0.8, -way) * (glow.a > 0.0 ? 0.3 : 1.0));
    }
    sum = over(sum, vec3(0.045, 0.048, 0.052), band(d, 0.0, px(1.4)) * (off ? 0.55 : 1.0));
    if (off) { return over(sum, vec3(1.0), band(d, px(1.4), px(1.0)) * (0.09 + 0.13 * smoothstep(0.0, 0.8, -way))); }
    vec3 face = tone.rgb + lift + 0.030 * (0.5 - at.y / size.y); if (state(HOVER)) { face += sunk ? 0.035 : 0.05; }
    // Held down, it lies in the shadow of its slot.
    if (sunk) { face -= 0.10 * clamp(1.0 + d / px(3.0), 0.0, 1.0) * max(way, 0.0); }
    if (!calm()) { face += (noise_white(at, 21) - 0.5) * 0.012; }
    float edge = band(d, -max(px(1.15), 1.0), max(px(1.15), 1.0)), sits = sunk ? 0.14 : 1.0;
    face = mix(face, vec3(0.90, 0.91, 0.93), edge * 0.72 * sits * smoothstep(0.0, 0.8, way)); face = mix(face, vec3(0.09), edge * (sunk ? 0.20 : 0.65) * smoothstep(0.0, 0.8, -way)); if (calm()) { face = mix(face, edge_ink.rgb, edge); }
    sum = over(sum, face, tone.a * cover(d));
    return sum;
}

// A sheet over everything: it throws its shadow far to the lower right.
vec4 sheet(vec2 at, vec2 size)
{
    float round_by = px(corner), d = outline_box(at, size, round_by, 0), way = dot(outline_out(at, size, round_by, 0), LIGHT); float soft = px(3.7 * height);
    vec4 sum = vec4(0.0, 0.0, 0.0, 0.62 * soft_box(at - px(height) * vec2(1.0, 1.5), size, round_by, soft * 0.5) * (1.0 - cover(d))); sum.a += sum.a > 0.004 ? fine(at, 31) : 0.0;
    sum = over(sum, vec3(0.045, 0.048, 0.052), band(d, 0.0, max(px(1.0), 1.0)) * 0.8); vec3 face = tone.rgb; float edge = band(d, -max(px(1.1), 1.0), max(px(1.1), 1.0));
    face = mix(face, vec3(0.90, 0.91, 0.93), edge * (calm() ? 1.0 : 0.16 + 0.34 * max(way, 0.0))); if (!calm()) { face += (noise_white(at, 41) - 0.5) * 0.008; }
    return over(sum, face, tone.a * cover(d));
}

vec4 pin(vec2 at, vec2 size)
{
    vec2 out_of = at - size * 0.5; float round_by = min(size.x, size.y) * 0.5, d = outline_box(at, size, round_by, 0), way = dot(out_of / max(length(out_of), 0.001), LIGHT), q = clamp(1.0 + d / round_by, 0.0, 1.0);
    vec3 face = tone.rgb + lift + 0.07 * way * q; if (state(HOVER)) { face += 0.06; } if (state(PRESSED)) { face -= 0.06; } face = mix(face, way > 0.0 ? vec3(0.95) : vec3(0.18), smoothstep(0.66, 0.92, q) * abs(way) * 0.55);
    vec4 sum = over(vec4(0.0), vec3(0.0), 0.5 * smoothstep(px(2.0), -px(1.0), outline_box(at - vec2(0.6, 0.85) * px(1.0), size, round_by, 0)) * step(0.0, d)); sum = over(sum, vec3(0.045, 0.048, 0.052), band(d, 0.0, px(1.0)));
    return over(sum, face, tone.a * cover(d));
}

void fragment()
{
    vec2 at = bake_at(UV) - px(inset), size = bake_size - 2.0 * px(inset); vec4 sum = vec4(0.0);
    if (kind == 0) { sum = vec4(block(at), 1.0); }
    else if (kind == 1) { sum = well(at, size); }
    else if (kind == 2) { sum = key(at, size); }
    else if (kind == 3) { sum = sheet(at, size); }
    else if (kind == 4) { bool tall = size.y > size.x; float across = tall ? at.x / size.x : at.y / size.y; sum = across < 0.5 ? vec4(0.090, 0.094, 0.102, 0.62) : vec4(1.0, 1.0, 1.0, 0.13); if (state(HOVER) || state(PRESSED)) { sum = vec4(tone.rgb, state(PRESSED) ? 1.0 : 0.7); } if (calm()) { sum = tone; } }
    else if (kind == 5) { float d = outline_box(at, size, px(corner), 0), much = lift * (state(PRESSED) ? 2.1 : state(CHOSEN) ? 1.45 : state(HOVER) ? 1.0 : 0.0); sum = vec4(vec3(0.97, 0.98, 1.0), much * cover(d)); }
    else if (kind == 6) { sum = pin(at, size); }
    else if (kind == 8) { float q = length(at - size * 0.5) / px(corner); sum = over(vec4(tone.rgb, calm() ? 0.0 : 0.55 * pow(max(1.0 - q / 3.6, 0.0), 2.4)), mix(tone.rgb, vec3(1.0), 0.72 * exp(-2.4 * q * q)), cover((q - 1.0) * px(corner))); }
    COLOR = clamp(sum, 0.0, 1.0);
}
