// A lit set as it stands now (row GB1): what the light baker has laid down, put together from what stands still and two layers of parts, each as
// far as it has come. The light was made before; here are only the numbers of LitState. A live shader that draws on the set, such as a dial,
// includes bodies.gdshaderinc and then this, takes set_lit(), adds its own light and gives the sum to set_ink(). LightBaker.cs fills all of it.

uniform sampler2D ground_light : filter_nearest, repeat_disable;
uniform sampler2D ground_hit : filter_linear, repeat_disable;
uniform sampler2D ground_guide : filter_linear, repeat_disable;
uniform sampler2D ground_level : filter_nearest, repeat_disable;
// A layer: which square lies where, its light, how much of the ground it covers or shades, its light of the exposure and of the guide lights,
// and which part each place belongs to, with its turn in the order.
uniform sampler2D one_page : filter_nearest, repeat_disable;
uniform sampler2D one_light : filter_nearest, repeat_disable;
uniform sampler2D one_cover : filter_linear, repeat_disable;
uniform sampler2D one_hit : filter_linear, repeat_disable;
uniform sampler2D one_guide : filter_linear, repeat_disable;
uniform sampler2D one_part : filter_nearest, repeat_disable;
uniform sampler2D two_page : filter_nearest, repeat_disable;
uniform sampler2D two_light : filter_nearest, repeat_disable;
uniform sampler2D two_cover : filter_linear, repeat_disable;
uniform sampler2D two_hit : filter_linear, repeat_disable;
uniform sampler2D two_guide : filter_linear, repeat_disable;
uniform sampler2D two_part : filter_nearest, repeat_disable;

uniform int set_layers = 0;
uniform vec2 set_size = vec2(1.0);          // in pixels of the set
uniform float set_unit = 1.0;               // units of light in one pixel
uniform vec4 part_come[40];                 // how far it has come, its front, light of the exposure on it, share of its own light
uniform vec4 part_glow[40];                 // what glows behind the front: length, strength; light at the front
uniform float exposure = 0.0;
uniform float guide = 0.5;
uniform int shifts = 0;
uniform vec4 shift_box[4];
uniform vec4 shift_by[4];
uniform int gives = 0;
uniform vec4 give_box[8];
uniform vec4 give_gone[8];
uniform vec4 pit = vec4(0.0);               // x, y, radius
uniform vec2 scan = vec2(0.0);              // where from the middle, and how strong
uniform vec4 touched = vec4(0.0);
uniform float touch = 0.0;
uniform vec4 change = vec4(1.0, 0.0, 0.0, 0.0);   // how far, 1 from the right, 1 goes or 2 comes
uniform vec2 hold = vec2(0.0, 100000.0);
uniform int openings = 0;
uniform vec4 open_at[6];                    // x, y, radius, 0 for eight sides and 1 for round

const vec3 COLD = vec3(0.80, 0.86, 1.16);

struct Lit
{
    vec3 light;     // what the eye gets, before the film
    vec3 hit;       // what the exposure would add
    vec3 guide;
    float level;    // how late in the work the place is laid: 0 the ground
    float covered;  // how much of it a part covers
};

// Light lies in four bytes, as a colour and the root of its strength. Most places are drawn where they were lit, and one reading is enough;
// between two pixels the light is the mean of four.
vec3 set_coded(sampler2D from, ivec2 at) { vec4 a = texelFetch(from, at, 0); return a.rgb * (a.a * a.a * 64.0); }
vec3 set_read(sampler2D from, vec2 at)
{
    ivec2 most = textureSize(from, 0) - 1; vec2 low = floor(at - 0.498), part = at - 0.5 - low; ivec2 a = clamp(ivec2(low), ivec2(0), most); if (max(part.x, part.y) < 0.004) { return set_coded(from, a); }
    ivec2 b = min(a + 1, most); part = clamp(part, 0.0, 1.0); return mix(mix(set_coded(from, a), set_coded(from, ivec2(b.x, a.y)), part.x), mix(set_coded(from, ivec2(a.x, b.y)), set_coded(from, b), part.x), part.y);
}

// One layer. at: its place where it was lit, in pixels of the set.
void set_layer(sampler2D page, sampler2D light, sampler2D cover, sampler2D hit, sampler2D guides, sampler2D part, vec2 at, inout Lit a)
{
    ivec2 square = ivec2(floor(at / 64.0)); if (at.x < 0.0 || at.y < 0.0 || at.x >= set_size.x || at.y >= set_size.y) { return; }
    vec2 lies = round(texelFetch(page, square, 0).rg * 255.0); if (lies.x > 254.0) { return; }
    vec2 within = at - vec2(square) * 64.0, home = lies * 66.0 + 1.0 + within, whole = vec2(textureSize(light, 0));
    float k = textureLod(cover, home / whole, 0.0).r; if (k <= 0.0) { return; }
    vec3 is_ = texelFetch(part, ivec2(home), 0).rgb; int n = int(is_.x * 255.0 + 0.5) - 1; if (n < 0) { return; }
    float order = (is_.y * 65280.0 + is_.z * 255.0) / 65535.0;
    vec4 come = part_come[n], glow = part_glow[n]; if (come.x <= 0.0) { return; }
    float s = come.x * (1.0 + 2.0 * come.y) - come.y - order, on = 1.0, front = 0.0, tail = 0.0;
    if (come.x < 1.0) { on = smoothstep(-come.y, come.y, s); front = exp(-s * s / (come.y * come.y * 4.0)) * glow.z; }
    if (glow.y != 0.0) { tail = glow.y * exp(-max(s, 0.0) / max(glow.x, 1e-4)); }
    vec2 small = (lies * 34.0 + 1.0 + within * 0.5) / vec2(textureSize(hit, 0)); vec3 own = set_read(light, home) * on, e = vec3(0.0); k *= on;
    if (exposure != 0.0 || come.z != 0.0 || tail != 0.0 || front > 0.001 || change.z > 0.0) { e = textureLod(hit, small, 0.0).rgb * on; }
    own *= come.w * (1.0 + tail);
    a.light = a.light * (1.0 - k) + own + e * (come.z + tail * 0.25) + (e * 0.5 + own * 3.0) * COLD * front * (0.3 + 0.7 * on);
    a.hit = a.hit * (1.0 - k) + e; a.guide = a.guide * (1.0 - k) + textureLod(guides, small, 0.0).rgb * on; a.covered = max(a.covered, k);
}

vec3 set_bare(vec2 at) { vec2 d = (at / set_size - vec2(0.36, 0.2)) * vec2(1.3, 1.2); return vec3(0.0125, 0.0132, 0.0148) * (0.55 + 0.9 * exp(-dot(d, d) * 3.0)); }

// The set at a place, in its pixels.
Lit set_lit(vec2 at)
{
    Lit a; vec2 uv = at / set_size; a.light = set_read(ground_light, at); a.guide = textureLod(ground_guide, uv, 0.0).rgb; a.hit = vec3(0.0); a.covered = 0.0;
    if (exposure != 0.0 || change.z > 0.0) { a.hit = textureLod(ground_hit, uv, 0.0).rgb; }
    a.level = texelFetch(ground_level, ivec2(clamp(at, vec2(0.0), set_size - 1.0)), 0).r;
    vec2 by = vec2(0.0); for (int i = 0; i < shifts; i++) { vec4 b = shift_box[i]; if (at.x > b.x && at.y > b.y && at.x < b.x + b.z && at.y < b.y + b.w) { by = shift_by[i].xy; } }
    if (set_layers > 0) { set_layer(one_page, one_light, one_cover, one_hit, one_guide, one_part, at - by, a); }
    if (set_layers > 1) { set_layer(two_page, two_light, two_cover, two_hit, two_guide, two_part, at, a); }
    // what gives way is taken off again, the highest first
    float high = mix(a.level, 1.0, a.covered);
    for (int i = 0; i < gives; i++)
    {
        vec4 b = give_box[i]; if (at.x < b.x || at.y < b.y || at.x > b.x + b.z || at.y > b.y + b.w) { continue; }
        float k = give_gone[i].x - (at.x - b.x) / b.z * 0.7 - (1.0 - high) * 0.25, wide = 6.0 / b.z, off = smoothstep(0.0, wide, k); a.light = mix(a.light, set_bare(at) + a.light * 0.014, off);
        if (high > 0.0) { a.light += (a.light * 4.0 + 0.03) * COLD * exp(-k * k / (wide * wide)); } a.hit *= 1.0 - off; a.guide *= 1.0 - off;
    }
    // the light of the exposure goes down the rings, one after the other, to the one in the hand
    if (scan.y != 0.0 && pit.z > 0.0)
    {
        float ring = eight_sides(at - pit.xy); if (ring < pit.z + 2.0) { float strong = abs(scan.y), k = (ring - scan.x) * set_unit / 7.0 * sign(scan.y); a.light += (a.light * 5.0 + 0.035) * COLD * exp(-k * k) * strong + a.light * 0.9 * COLD * smoothstep(0.0, 1.0, k) * exp(-k * 0.10) * strong; }
    }
    // the thing under the pointer is lit; pressed, it lies in its own shade
    if (touch != 0.0 && at.x > touched.x && at.y > touched.y && at.x < touched.x + touched.z && at.y < touched.y + touched.w) { a.light = touch > 0.0 ? a.light * (1.0 + 0.9 * touch) + vec3(0.010, 0.0105, 0.012) * touch : a.light * (1.0 + 0.45 * touch); }
    a.light += a.hit * exposure + a.guide * guide; return a;
}

// How much of the window is there: nothing in an opening, unless a part lies over it. one: a pixel of the window, in pixels of the set.
float set_there(vec2 at, Lit a, float one)
{
    float there = 1.0; for (int i = 0; i < openings; i++) { vec4 o = open_at[i]; vec2 d = at - o.xy; there = min(there, smoothstep(-0.5 * one, 0.5 * one, (o.w > 0.5 ? length(d) : eight_sides(d)) - o.z)); }
    return max(there, a.covered);
}

// From light to ink. Two sets change by one line of light that goes over the window; what it has passed is the ground of the next set, on which
// that one is laid, layer by layer. pixel: FRAGCOORD, for less than one step of a colour.
vec4 set_ink(Lit a, vec2 at, float there, vec2 pixel)
{
    vec3 c = a.light;
    if (change.z > 0.0)
    {
        bool held = at.y < hold.x || at.y > hold.y, comes = change.z > 1.5; float t = change.y > 0.5 ? 1.0 - at.x / set_size.x : at.x / set_size.x, past = change.x - t * 0.60, laid = 1.0, line = 0.0; if (comes ? past < 0.0 : past >= 0.0) { there = 0.0; }
        if (held) { laid = 1.0; }
        else if (comes) { float k = past - 0.05 - a.level * 0.33; if (a.level > 0.0) { laid = smoothstep(0.0, 0.008, k); line = exp(-k * k / 0.00006) * 0.5; } }
        else if (a.level > 0.0) { laid = smoothstep(a.level * 0.10, a.level * 0.10 + 0.006, -past); }
        vec3 bare = set_bare(at); float px = past * set_size.x / 0.60, front = exp(-px * px / 30.0) + 0.22 * exp(-abs(px) / 46.0); c = mix(bare + c * 0.06, c, laid) + (c * 3.0 + 0.02) * COLD * line; c += (c * 5.0 + 0.045) * COLD * front * (held ? 0.35 : 1.0) + a.hit * front * 0.5;
    }
    float dim = 1.0 - 0.26 * pow(length((at / set_size - vec2(0.47, 0.48)) * vec2(1.05, 0.95)), 2.2); return vec4(film(c * dim * 1.12) + (grain_cell(pixel) - 0.5) / 255.0, there);
}
