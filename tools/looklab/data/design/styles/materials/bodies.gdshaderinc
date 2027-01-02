// What the bodies of graphite-bold are made of and how light comes back from them (docs/progress/1.0/k2-style-format.md, row GB1). This text
// is read twice: by the light baker (Ui/Style/Materials/LightBaker.cs), which puts it into the card's own language, and by the live shaders
// that show a lit set. So it uses only what both languages have: no uniform, no texture, no #define, every number with its point.
// Lengths are units of light: the window is 1200 of them wide, whatever its pixels, so lamps, shadows and grain are the same in every window.

// ---- grain
float grain_cell(vec2 at) { vec3 q = fract(at.xyx * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float grain_soft(vec2 at)
{
    vec2 low = floor(at), f = at - low; f = f * f * (3.0 - 2.0 * f);
    return mix(mix(grain_cell(low), grain_cell(low + vec2(1.0, 0.0)), f.x), mix(grain_cell(low + vec2(0.0, 1.0)), grain_cell(low + vec2(1.0, 1.0)), f.x), f.y);
}

// ---- the stuffs: what a lit place needs to know of its body
struct Stuff
{
    vec3 body;      // its colour, as light
    float metal;    // 0 for ceramic and paint, 1 for bare metal
    float rough;
    vec3 up;        // the surface, with its grain
    vec3 own;       // light of its own
    vec3 cold;      // light of its own that only the exposure brings out
    float ruled;    // how much of it is finely ruled lines
};

// Rolled or turned metal: streaks along the brush. across: the place across it; along: the place along it; deep: how deep the brush went.
void stuff_brushed(inout Stuff s, vec3 brush, float across, float along, float deep)
{
    float a = grain_soft(vec2(across * 1.9, along * 0.010)) + 0.6 * grain_soft(vec2(across * 4.7, along * 0.024 + 7.0));
    s.up = normalize(s.up + cross(s.up, brush) * (a - 0.8) * deep); s.body *= 0.94 + 0.1 * a;
}

// Fired ceramic: hardly a grain, and a slight wave in its glaze.
void stuff_ceramic(inout Stuff s, vec3 at)
{
    s.body *= 0.95 + 0.08 * grain_soft(at.xy * 2.7 + at.z);
    s.up = normalize(s.up + 0.012 * vec3(grain_soft(at.xy * 0.11) - 0.5, grain_soft(at.xy * 0.11 + 9.0) - 0.5, 0.0));
}

// A layer that is still to be worked: polished, its sites only marked, every tenth of them brighter. count: tens of pieces along it.
void stuff_marked(inout Stuff s, float count, float pitch)
{
    if (pitch <= 0.0) { return; }
    float mark = 1.0 - smoothstep(0.3, 0.55, fract(count) * pitch), tenth = step(fract(count / 10.0), 0.099);
    s.body = s.body * (1.0 - 0.62 * mark) + 0.10 * mark * tenth; s.ruled = 0.30;
}

// Worked ground: ten fins to a block.
void stuff_fins(inout Stuff s, float count)
{
    float w = fract(count * 10.0); s.body *= 0.62 + 0.5 * smoothstep(0.12, 0.3, w) * (1.0 - smoothstep(0.8, 0.95, w)); s.ruled = 1.0;
}

// one: colour and metal; two: roughness, depth of the brush, kind, own light. kind: 0 plain, 1 marked, 2 fins, 3 ceramic, 4 glows, 5 glows cold.
Stuff stuff_at(vec4 one, vec4 two, vec3 at, vec3 up, vec3 brush, float across, float pitch)
{
    Stuff s; s.body = one.rgb; s.metal = one.a; s.rough = two.x; s.up = up; s.own = vec3(0.0); s.cold = vec3(0.0); s.ruled = 0.0; int kind = int(two.z + 0.5);
    if (two.y > 0.0) { stuff_brushed(s, brush, across, dot(at, brush), two.y); }
    if (kind == 1 && up.z > 0.9) { stuff_marked(s, across, pitch); }
    if (kind == 2 && up.z > 0.9) { stuff_fins(s, across); }
    if (kind == 3) { stuff_ceramic(s, at); }
    if (kind >= 4) { s.own = one.rgb * two.w; }
    if (kind == 5) { s.cold = one.rgb * 3.0; }
    return s;
}

// ---- what a mirror sees: one wide lamp high in front, thin ones beside it, a long one above, one at the left, and the dark between them
float lamp_card(vec2 at, vec2 middle, vec2 half_size, float soft)
{
    vec2 far = abs(at - middle), a = 1.0 - smoothstep(half_size - soft, half_size + soft, far); return a.x * a.y;
}
vec3 mirror_sees(vec3 at, vec3 way, float rough)
{
    vec3 sum = mix(vec3(0.014, 0.016, 0.019), vec3(0.085, 0.092, 0.102), smoothstep(-0.6, 0.7, -way.y));
    if (way.z > 0.02)
    {
        float k = (2600.0 - at.z) / way.z, soft = 90.0 + rough * k * 0.55; vec2 q = at.xy + way.xy * k, d = vec2(q.x + q.y * 0.55, q.y - q.x * 0.55) * 0.876;
        sum += vec3(0.95, 0.98, 1.03) * (0.85 * lamp_card(d, vec2(760.0, 820.0), vec2(330.0, 900.0), soft) + 0.50 * lamp_card(d, vec2(1560.0, 700.0), vec2(70.0, 900.0), soft)
            + 0.36 * lamp_card(d, vec2(1950.0, 300.0), vec2(150.0, 700.0), soft) + 0.30 * lamp_card(d, vec2(-160.0, 1000.0), vec2(120.0, 700.0), soft));
    }
    if (way.y < -0.02)
    {
        float k = (-1500.0 - at.y) / way.y, soft = 60.0 + rough * k * 0.9; vec2 q = at.xz + way.xz * k;
        sum += vec3(0.93, 0.97, 1.05) * (2.4 * lamp_card(q, vec2(300.0, 700.0), vec2(700.0, 420.0), soft) + 1.5 * lamp_card(q, vec2(1300.0, 300.0), vec2(300.0, 160.0), soft));
    }
    if (way.x < -0.05)
    {
        float k = (-1400.0 - at.x) / way.x, soft = 60.0 + rough * k * 0.8; vec2 q = at.zy + way.zy * k;
        sum += vec3(0.86, 0.94, 1.08) * 0.9 * lamp_card(q, vec2(600.0, 100.0), vec2(400.0, 700.0), soft);
    }
    return sum;
}

// ---- finely ruled lines: only where eye, lamp and lines agree does a colour come back
vec3 line_hue(float nm)
{
    float t = (nm - 400.0) / 300.0; if (t < 0.0 || t > 1.0) { return vec3(0.0); }
    vec3 k = (vec3(t) - vec3(0.74, 0.47, 0.17)) / vec3(0.16, 0.15, 0.12); float red = (t - 0.04) / 0.07; return exp(-k * k) + vec3(0.22, 0.0, 0.0) * exp(-red * red);
}
// lamp: the place straight under it; across: the way across the lines; pitch: from line to line.
vec3 grating(vec2 at, vec2 lamp, vec2 across, float pitch)
{
    vec2 h = (at - lamp) * 0.00105, k = vec2(dot(h, across), dot(h, vec2(-across.y, across.x))); float off = k.y - 0.5 * k.x * k.x, wide = mix(2300.0, 3300.0, clamp(pitch / 9.0, 0.0, 1.0)); vec3 sum = vec3(0.0);
    for (int m = 1; m < 4; m++) { sum += line_hue(abs(k.x) * wide / float(m)) * mix(0.5, 1.0, 1.0 / float(m)); }
    sum *= exp(-off * off / 0.008); return mix(vec3(dot(sum, vec3(0.33))), sum, 0.85);
}

// ---- light to ink: a soft shoulder, and black stays black
vec3 film(vec3 light)
{
    light *= 1.05; light = (light * (2.51 * light + 0.03)) / (light * (2.43 * light + 0.59) + 0.14); return pow(clamp(light, 0.0, 1.0), vec3(1.0 / 2.2));
}
// How far a place lies from the middle of eight even sides.
float eight_sides(vec2 from_middle) { vec2 d = abs(from_middle); return max(max(d.x, d.y), (d.x + d.y) * 0.70711); }
