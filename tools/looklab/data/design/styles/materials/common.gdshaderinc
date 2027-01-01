// What all materials of the styles share (docs/progress/1.0/k2-style-format.md): the place in the picture, one light from above left,
// outlines, a noise that is the same on every card, and light mixed as light. The baker (Ui/Style/Materials/Baker.cs) puts this text
// where a material says #include "common.gdshaderinc", and fills everything whose name begins with bake_.

uniform vec2 bake_size = vec2(64.0);            // the picture, in pixels
uniform vec4 bake_part = vec4(0.0);             // the part of it that is drawn now; nothing: all of it
uniform vec4 bake_edge = vec4(0.0);             // the edges of a nine-slice: left, top, right, bottom
uniform vec2 bake_tile = vec2(0.0);             // the middle of a nine-slice that is repeated, or nothing
uniform float bake_scale = 1.0;                 // text size times the display's scale: a length of a style is multiplied with it
uniform int bake_seed = 0;
uniform int bake_state = 0;
uniform vec3 bake_light = vec3(-0.45, -0.60, 0.66);   // to the light: above left, before the window

const int HOVER = 1, PRESSED = 2, CHOSEN = 4, FOCUS = 8, DISABLED = 16, WAITING = 32, WRONG = 64, LOCKED = 128, BUSY = 256;
bool state(int one) { return (bake_state & one) != 0; }

// The middle of the pixel, in pixels of the picture. Never ask UV or FRAGCOORD for a place: a picture is drawn in parts.
vec2 bake_at(vec2 uv) { vec4 part = bake_part.z > 0.0 ? bake_part : vec4(0.0, 0.0, bake_size); return floor(part.xy + uv * part.zw) + 0.5; }
// A length of the style in pixels of the picture.
float px(float length_of_style) { return length_of_style * bake_scale; }

// Colours are mixed as light and written as ink.
vec3 to_light(vec3 ink) { return mix(ink / 12.92, pow((ink + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), ink)); }
vec3 to_ink(vec3 light) { light = clamp(light, 0.0, 1.0); return mix(light * 12.92, 1.055 * pow(light, vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), light)); }

// ---- noise: whole numbers only, so that every card gives the same. `salt` tells two noises of one material apart.
uint noise_mix(uint v) { v ^= v >> 16u; v *= 0x7feb352du; v ^= v >> 15u; v *= 0x846ca68bu; v ^= v >> 16u; return v; }
float noise_cell(ivec2 cell, int salt) { return float(noise_mix(uint(cell.x) + noise_mix(uint(cell.y) + noise_mix(uint(bake_seed) * 131u + uint(salt)))) >> 8u) / 16777216.0; }
ivec2 noise_wrap(ivec2 cell, ivec2 period) { return ivec2(period.x > 0 ? ((cell.x % period.x) + period.x) % period.x : cell.x, period.y > 0 ? ((cell.y % period.y) + period.y) % period.y : cell.y); }
// From 0 to 1, one value for each pixel.
float noise_white(vec2 at, int salt) { return noise_cell(noise_wrap(ivec2(floor(at)), ivec2(bake_tile)), salt); }
// From 0 to 1, soft, with cells of `cell` pixels (two lengths: a noise drawn out, such as brushed metal). In a repeated middle it closes on itself.
float noise_soft(vec2 at, vec2 cell, int salt)
{
    ivec2 period = ivec2(0);
    if (bake_tile.x > 0.0) { period = max(ivec2(1), ivec2(round(bake_tile / cell))); cell = bake_tile / vec2(period); }
    vec2 place = at / cell, low = floor(place), f = place - low; f = f * f * f * (f * (f * 6.0 - 15.0) + 10.0); ivec2 i = ivec2(low);
    float a = noise_cell(noise_wrap(i, period), salt), b = noise_cell(noise_wrap(i + ivec2(1, 0), period), salt);
    float c = noise_cell(noise_wrap(i + ivec2(0, 1), period), salt), d = noise_cell(noise_wrap(i + ivec2(1, 1), period), salt);
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}
// Several soft noises on each other, each half as large and half as strong as the one before.
float noise_cloud(vec2 at, vec2 cell, int steps, int salt)
{
    float sum = 0.0, all = 0.0, part = 1.0;
    for (int i = 0; i < steps; i++) { sum += part * noise_soft(at, cell, salt + i * 17); all += part; part *= 0.5; cell *= 0.5; }
    return sum / max(all, 1e-6);
}
// Less than one step of a colour: a slow gradient shows no bands. Added last, to ink and not to light. Not where a middle is drawn out,
// since there each grain would be a streak.
float fine(vec2 at, int salt) { return bake_edge != vec4(0.0) && bake_tile.x <= 0.0 ? 0.0 : (noise_white(at, salt) + noise_white(at, salt + 1) - 1.0) / 255.0; }
vec3 grain_fine(vec3 ink, vec2 at) { return ink + fine(at, 9001); }

// ---- outlines: how far a place lies outside a box from (0, 0) to `size`; inside it is negative. kind: 0 round, 1 cut, 2 square.
float outline_box(vec2 at, vec2 size, float corner, int kind)
{
    vec2 middle = size * 0.5, q = abs(at - middle) - middle; corner = clamp(corner, 0.0, min(middle.x, middle.y));
    if (kind == 0) { q += corner; return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - corner; }
    float box = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0);
    return kind == 1 ? max(box, (q.x + q.y + corner) * 0.70710678) : box;
}
// The way out of it, one long.
vec2 outline_out(vec2 at, vec2 size, float corner, int kind)
{
    vec2 way = vec2(outline_box(at + vec2(0.5, 0.0), size, corner, kind) - outline_box(at - vec2(0.5, 0.0), size, corner, kind),
                    outline_box(at + vec2(0.0, 0.5), size, corner, kind) - outline_box(at - vec2(0.0, 0.5), size, corner, kind));
    return way / max(length(way), 1e-4);
}
// How much of the pixel the body covers.
float cover(float outside) { return clamp(0.5 - outside, 0.0, 1.0); }

// ---- the one light. `slope` is the surface's fall along x and y; flat ground gives 1, what turns to the light more, what turns away less.
float lit(vec2 slope) { vec3 up = normalize(vec3(slope, 1.0)); return max(dot(up, bake_light), 0.0) / bake_light.z; }
// Where the shadow of something `height` pixels high falls.
vec2 shade_shift(float height) { return -bake_light.xy / bake_light.z * height * 0.5; }
// The part of a soft edge that lies before x, for a softness of 1.
float soft_before(float x) { float t = 1.0 / (1.0 + 0.3275911 * abs(x) * 0.70710678), e = 1.0 - t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429)))) * exp(-x * x * 0.5); return 0.5 + 0.5 * sign(x) * e; }
// A box from (0, 0) to `size` seen out of focus, from 0 to 1. Round corners in the middle of their row; eight rows are enough for a shadow.
float soft_box(vec2 at, vec2 size, float corner, float soft)
{
    if (soft < 0.3) { return cover(outline_box(at, size, corner, 0)); }
    float sum = 0.0, all = 0.0, from = max(at.y - 3.0 * soft, 0.0), to = min(at.y + 3.0 * soft, size.y); corner = clamp(corner, 0.0, min(size.x, size.y) * 0.5);
    if (to <= from) { return 0.0; }
    for (int i = 0; i < 8; i++)
    {
        float y = mix(from, to, (float(i) + 0.5) / 8.0), deep = max(corner - min(y, size.y - y), 0.0), cut = corner - sqrt(max(corner * corner - deep * deep, 0.0));
        float away = (y - at.y) / soft, weight = exp(-0.5 * away * away); sum += weight * (soft_before((at.x - cut) / soft) - soft_before((at.x - size.x + cut) / soft)); all += weight;
    }
    return clamp(sum / max(all, 1e-6) * (soft_before((to - at.y) / soft) - soft_before((from - at.y) / soft)), 0.0, 1.0);
}
