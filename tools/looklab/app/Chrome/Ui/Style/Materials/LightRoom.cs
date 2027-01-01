using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using Godot;
using static Godot.RenderingDevice;

namespace Magic600.Chrome;

// The card's half of the light baker (LightBaker.cs): its own shaders and the room in which a set is lit. One look at a set is: the set as the
// large lamp sees it and as one place in the sky sees it, two pictures of depths; then, for each pixel, what its stuff gives back of both lamps,
// of what it mirrors, and of the thin lamps. All looks are added up. What the bodies are made of stands in styles/materials/bodies.gdshaderinc.

internal sealed class LitMachine
{
    // What one shader is given: which of the room's things lie at which place.
    public sealed class Tool { public Rid Shader, Pipeline; public int[] Needs = Array.Empty<int>(); }
    // The things, by their number in every shader.
    public const int Room = 0, Looks = 1, Deep = 2, Way = 3, More = 4, KeyMap = 5, SkyMap = 6, Sum = 7, SumHit = 8, SumGuide = 9, Shaded = 10, Bare = 11, Joined = 12, Raw = 13, Near = 14, Found = 15, Lies = 16;

    public Tool Bodies = new(), Order = new(), Map = new(), Light = new(), Shade = new(), Ground = new(), Half = new(), Level = new(), Join = new(), Seed = new(), Spread = new(), Find = new(), Lay = new(), LayHalf = new();
    public Rid Sampler; public string? Fault; public double Took; private readonly RenderingDevice card; private readonly List<Rid> made = new();

    private const string Head = """
        #version 450
        layout(push_constant, std430) uniform Now { vec4 within; ivec4 which; } now;   // where in the pixel, 1 / looks, step; look, lamp, layer
        """;
    private const string RoomText = """
        layout(set = 0, binding = 0, std140) uniform Room
        {
            vec4 eye; vec4 size; vec4 pool; vec4 rule; vec4 hit; vec4 strip[4]; vec4 strip_at[4]; vec4 guide[8]; vec4 one[32]; vec4 two[32];
        } room;
        const float NEAR = 1700.0, FAR = 2500.0;
        """;
    private const string LooksText = """
        struct Look { mat4 key_view; mat4 sky_view; vec4 key; vec4 sky; };
        layout(set = 0, binding = 1, std140) uniform Looks { Look at[96]; } looks;
        """;
    private const string Folded = """
        vec2 fold(vec3 a) { a /= abs(a.x) + abs(a.y) + abs(a.z); vec2 s = vec2(a.x < 0.0 ? -1.0 : 1.0, a.y < 0.0 ? -1.0 : 1.0); return a.z < 0.0 ? (1.0 - abs(a.yx)) * s : a.xy; }
        vec3 unfold(vec2 f) { vec3 a = vec3(f, 1.0 - abs(f.x) - abs(f.y)); if (a.z < 0.0) { a.xy = (1.0 - abs(f.yx)) * vec2(f.x < 0.0 ? -1.0 : 1.0, f.y < 0.0 ? -1.0 : 1.0); } return normalize(a); }
        """;
    private const string Whole = Head + "\nvoid main() { vec2 at = vec2(gl_VertexIndex == 1 ? 3.0 : -1.0, gl_VertexIndex == 2 ? 3.0 : -1.0); gl_Position = vec4(at, 0.0, 1.0); if (now.which.w < 0) { gl_Position.x = 9.0; } }";
    private const string BodiesVertex = Head + "\n" + RoomText + "\n" + Folded + """

        layout(location = 0) in vec3 place; layout(location = 1) in vec2 up; layout(location = 2) in vec2 brush; layout(location = 3) in float across; layout(location = 4) in vec2 rule; layout(location = 5) in uvec4 is_;
        layout(location = 0) out vec3 v_up; layout(location = 1) out vec3 v_brush; layout(location = 2) out vec2 v_line; layout(location = 3) flat out vec3 v_is;
        void main()
        {
            v_up = unfold(up); v_brush = unfold(brush); v_line = vec2(across, rule.y); v_is = vec3(float(is_.x), rule.x, float(is_.y));
            float d = room.eye.z - place.z; vec2 q = room.eye.xy * d + (place.xy - room.eye.xy) * room.eye.z; gl_Position = vec4(q / room.size.zw * 2.0 - d + now.within.xy * d, FAR * (d - NEAR) / (FAR - NEAR), d);
        }
        """;
    private const string BodiesPixel = Head + "\n" + Folded + """

        layout(location = 0) in vec3 v_up; layout(location = 1) in vec3 v_brush; layout(location = 2) in vec2 v_line; layout(location = 3) flat in vec3 v_is;
        layout(location = 0) out vec4 way; layout(location = 1) out vec2 more;
        void main() { way = vec4(fold(normalize(v_up)), fold(normalize(v_brush))) * 0.5 + 0.5; more = vec2(v_line.x, v_is.x + clamp(v_is.y, 0.0, 0.999) + now.within.w * 0.0); }
        """;
    private const string OrderPixel = Head + """

        layout(location = 0) in vec3 v_up; layout(location = 1) in vec3 v_brush; layout(location = 2) in vec2 v_line; layout(location = 3) flat in vec3 v_is;
        layout(location = 0) out vec2 part;
        void main() { part = vec2(v_is.z / 255.0, clamp(v_line.y, 0.0, 1.0) + now.within.w * 0.0); }
        """;
    private const string MapVertex = Head + "\n" + LooksText + """

        layout(location = 0) in vec3 place; layout(location = 1) in vec2 up; layout(location = 2) in vec2 brush; layout(location = 3) in float across; layout(location = 4) in vec2 rule; layout(location = 5) in uvec4 is_;
        void main() { gl_Position = (now.which.y == 0 ? looks.at[now.which.x].key_view : looks.at[now.which.x].sky_view) * vec4(place, 1.0); }
        """;
    // One look: what the light of this key and this sky gives, and the thin lamps, which are the same in every look.
    private static string LightPixel(string stuffs, bool shadeOnly) => Head + "\n" + RoomText + "\n" + LooksText + "\n" + Folded + "\n" + stuffs + """

        layout(set = 0, binding = 2) uniform sampler2D deep; layout(set = 0, binding = 3) uniform sampler2D ways; layout(set = 0, binding = 4) uniform sampler2D more; layout(set = 0, binding = 5) uniform sampler2D key_map; layout(set = 0, binding = 6) uniform sampler2D sky_map;
        layout(location = 0) out vec4 o_light;
        """ + (shadeOnly ? "" : "\nlayout(location = 1) out vec4 o_hit; layout(location = 2) out vec4 o_guide;\n") + """

        // A lamp as thin as a line.
        vec3 thin_lamp(vec3 at, vec3 up, vec3 eye, vec4 line, float depth, vec3 body, vec3 shine, float rough)
        {
            vec2 way = line.zw - line.xy; float whole = length(way); way /= whole; float along = dot(at.xy - line.xy, way); vec3 to = vec3(line.xy + way * clamp(along, 0.0, whole), depth) - at; float far = length(to) + 4.0; to /= far;
            float wide = (atan((whole - along) / far) + atan(along / far)) / 3.1416; return (body * max(dot(up, to), 0.0) + shine * pow(max(dot(up, normalize(to + eye)), 0.0), mix(120.0, 10.0, rough)) * mix(3.0, 0.8, rough)) * max(wide, 0.0) * 60.0 / far;
        }
        float reaches(sampler2D map, mat4 view, vec3 at, vec3 up, vec3 to)
        {
            vec4 q = view * vec4(at + up * 0.5 + to * 0.5, 1.0); vec2 uv = q.xy * 0.5 + 0.5; if (any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0)))) { return 1.0; }
            return texelFetch(map, min(ivec2(uv * vec2(textureSize(map, 0))), textureSize(map, 0) - 1), 0).r < q.z - 0.0004 ? 0.0 : 1.0;
        }
        void main()
        {
            ivec2 pixel = ivec2(gl_FragCoord.xy); vec2 is_ = texelFetch(more, pixel, 0).rg; if (is_.y < 0.0) { discard; }
            // the place, from its depth
            float d = FAR * NEAR / (FAR - texelFetch(deep, pixel, 0).r * (FAR - NEAR)); vec2 seen = (gl_FragCoord.xy / room.size.xy * 2.0 - now.within.xy) * 0.5 * room.size.zw; vec3 at = vec3((seen - room.eye.xy) * d / room.eye.z + room.eye.xy, room.eye.z - d);
            vec4 way = texelFetch(ways, pixel, 0) * 2.0 - 1.0; vec3 flat_up = unfold(way.xy), brush = unfold(way.zw), eye = normalize(room.eye.xyz - at); int m = int(is_.y); float pitch = fract(is_.y) * 64.0;
            Stuff s = stuff_at(room.one[m], room.two[m], at, flat_up, brush, is_.x, pitch); vec3 up = s.up, key = looks.at[now.which.x].key.xyz, sky = looks.at[now.which.x].sky.xyz; float to_eye = max(dot(up, eye), 0.02);
            float by_key = reaches(key_map, looks.at[now.which.x].key_view, at, flat_up, key), by_sky = reaches(sky_map, looks.at[now.which.x].sky_view, at, flat_up, sky), on_key = max(dot(up, key), 0.0), on_sky = max(dot(up, sky), 0.0);
            // less light comes down into a pit, and the large lamp is brightest in one place
            vec2 off = (at.xy - room.pool.xy) / room.pool.zw; float deep_ = mix(0.30, 1.0, smoothstep(-105.0, 4.0, at.z)), pool = (0.34 + 0.84 * exp(-dot(off, off))) * mix(0.62, 1.0, deep_);
            vec3 lit = vec3(1.08, 1.0, 0.91) * 3.0 * pool * on_key * by_key + vec3(0.80, 0.92, 1.12) * 1.05 * on_sky * by_sky * deep_ * (0.4 + 0.6 * pool), paint = s.body * (1.0 - s.metal);
            vec3 back = mix(vec3(0.045), s.body, s.metal), shine = back + (max(vec3(1.0 - s.rough), back) - back) * pow(1.0 - to_eye, 5.0); float open_ = mix(0.16, 1.0, by_sky);
            vec3 c = paint * lit * 0.5 + shine * mirror_sees(at, reflect(-eye, up), s.rough) * open_ * deep_ * (0.45 + 0.7 * pool) + s.own;
            c += shine * pow(max(dot(up, normalize(key + eye)), 0.0), mix(400.0, 12.0, s.rough)) * mix(5.0, 0.7, s.rough) * by_key * on_key * pool;
            if (s.ruled > 0.0) { c += s.ruled * grating(at.xy, at.y > room.hit.w ? room.rule.zw : room.rule.xy, normalize(brush.xyz).xy, pitch) * open_ * 0.9; }
            vec3 lamps = vec3(0.0); for (int i = 0; i < 4; i++) { if (room.strip_at[i].y > 0.0) { lamps += thin_lamp(at, up, eye, room.strip[i], room.strip_at[i].x, paint + back * 0.25, shine, s.rough) * room.strip_at[i].y; } }
            c += lamps * vec3(0.80, 0.90, 1.16) * (0.4 + 0.6 * by_sky);
        """ + (shadeOnly ? "\n    o_light = vec4(dot(c, vec3(0.3, 0.5, 0.2)), 0.0, 0.0, 1.0);\n}" : """

            o_light = vec4(c, 1.0);
            const vec3 cold = vec3(0.74, 0.80, 1.25); vec3 to = room.hit.xyz - at; float far = length(to); to /= far;
            vec3 hit = cold * (paint * max(dot(up, to), 0.0) + shine * pow(max(dot(up, normalize(to + eye)), 0.0), mix(220.0, 14.0, s.rough)) * mix(9.0, 1.2, s.rough) + back * 0.10) * 60000.0 / (far * far + 2400.0) * (1.0 + far / 330.0) * (0.3 + 0.7 * by_sky); o_hit = vec4(hit + s.cold, 1.0);
            vec3 g = vec3(0.0); for (int i = 0; i < 8; i++)
            {
                if (room.guide[i].w <= 0.0) { continue; }
                vec3 k = room.guide[i].xyz - at; float r = length(k); k /= r; g += cold * (paint * max(dot(up, k), 0.0) + shine * pow(max(dot(up, normalize(k + eye)), 0.0), mix(60.0, 12.0, s.rough)) * mix(1.0, 0.5, s.rough) + back * 0.06) * room.guide[i].w / (r * r + 1500.0);
            }
            o_guide = vec4(g * (0.3 + 0.7 * by_sky), 1.0);
        }
        """);
    // Light as the window reads it, in four bytes: the colour, and the root of what it is to be multiplied by. set_coded() of
    // bodies.set.gdshaderinc reads it.
    private const string Coded = """

        vec4 coded(vec3 c) { c = clamp(c, vec3(0.0), vec3(64.0)); float m = clamp(ceil(sqrt(max(c.r, max(c.g, c.b)) / 64.0) * 255.0), 1.0, 255.0) / 255.0; return vec4(c / (m * m * 64.0), m); }
        """;
    // The mean of all looks: what stands still in full size, with its brightness for the shadows of the parts, and the two small ones.
    private const string GroundPixel = Head + Coded + """

        layout(set = 0, binding = 7) uniform sampler2D sum; layout(location = 0) out vec4 light; layout(location = 1) out vec4 bare;
        void main() { vec3 c = texelFetch(sum, ivec2(gl_FragCoord.xy), 0).rgb * now.within.z; light = coded(c); bare = vec4(dot(c, vec3(0.3, 0.5, 0.2))); }
        """;
    private const string Small = """

        vec3 small(sampler2D from, ivec2 at) { at *= 2; ivec2 most = textureSize(from, 0) - 1; return (texelFetch(from, min(at, most), 0).rgb + texelFetch(from, min(at + ivec2(1, 0), most), 0).rgb + texelFetch(from, min(at + ivec2(0, 1), most), 0).rgb + texelFetch(from, min(at + ivec2(1, 1), most), 0).rgb) * 0.25 * now.within.z; }
        """;
    private const string HalfPixel = Head + Small + """

        layout(set = 0, binding = 8) uniform sampler2D sum_hit; layout(set = 0, binding = 9) uniform sampler2D sum_guide; layout(location = 0) out vec4 hit; layout(location = 1) out vec4 guide;
        void main() { ivec2 at = ivec2(gl_FragCoord.xy); hit = vec4(small(sum_hit, at), 1.0); guide = vec4(small(sum_guide, at), 1.0); }
        """;
    // How late in the work a place is laid: the plates first, then what lies higher; and what is cut into them, the deeper the later.
    private const string LevelPixel = Head + "\n" + RoomText + """

        layout(set = 0, binding = 2) uniform sampler2D deep; layout(location = 0) out float level;
        void main()
        {
            float raw = texelFetch(deep, ivec2(gl_FragCoord.xy), 0).r, z = raw >= 1.0 ? 0.0 : (room.eye.z - FAR * NEAR / (FAR - raw * (FAR - NEAR))) / room.eye.w + now.within.w * 0.0;
            level = z > -9.0 ? clamp((z + 9.0) / 34.0, 0.04, 1.0) : z > -11.5 ? 0.0 : clamp((-11.0 - z) / 120.0, 0.05, 0.9);
        }
        """;
    // A part's light, and how much of the ground is gone below it: covered, or in its shadow.
    private const string JoinPixel = Head + """

        layout(set = 0, binding = 7) uniform sampler2D sum; layout(set = 0, binding = 10) uniform sampler2D shaded; layout(set = 0, binding = 11) uniform sampler2D bare; layout(location = 0) out vec4 o;
        void main()
        {
            ivec2 at = ivec2(gl_FragCoord.xy); vec4 a = texelFetch(sum, at, 0) * now.within.z; float left = clamp((texelFetch(shaded, at, 0).r * now.within.z + 0.0004) / (texelFetch(bare, at, 0).r + 0.0004), 0.0, 1.0);
            o = vec4(a.rgb, 1.0 - (1.0 - clamp(a.a, 0.0, 1.0)) * mix(left, 1.0, smoothstep(0.975, 0.995, left)));
        }
        """;
    // Every place without a part takes the one next to it, so that a shadow comes and goes with what throws it.
    private const string SeedPixel = Head + """

        layout(set = 0, binding = 13) uniform sampler2D raw; layout(location = 0) out uvec2 near;
        void main() { near = texelFetch(raw, ivec2(gl_FragCoord.xy), 0).r > 0.001 ? uvec2(gl_FragCoord.xy) : uvec2(65535u + uint(now.which.w) * 0u); }
        """;
    private const string SpreadPixel = Head + """

        layout(set = 0, binding = 14) uniform usampler2D was; layout(location = 0) out uvec2 near;
        void main()
        {
            ivec2 at = ivec2(gl_FragCoord.xy), most = textureSize(was, 0) - 1; near = uvec2(65535u); float best = 1e12;
            for (int i = 0; i < 9; i++) { uvec2 a = texelFetch(was, clamp(at + now.which.w * (ivec2(i % 3, i / 3) - 1), ivec2(0), most), 0).rg; if (a.x == 65535u) { continue; } vec2 d = vec2(a) - vec2(at); if (dot(d, d) < best) { best = dot(d, d); near = a; } }
        }
        """;
    private const string FindWork = """
        #version 450
        layout(local_size_x = 8, local_size_y = 8) in; layout(set = 0, binding = 12) uniform sampler2D joined; layout(set = 0, binding = 14) uniform usampler2D near; layout(set = 0, binding = 15, std430) buffer Found { uint holds[]; } found;
        void main()
        {
            ivec2 at = ivec2(gl_GlobalInvocationID.xy), size = textureSize(joined, 0); if (at.x >= size.x || at.y >= size.y) { return; }
            if (texelFetch(joined, at, 0).a > 0.002 && texelFetch(near, at, 0).r != 65535u) { found.holds[(at.y / 64) * ((size.x + 63) / 64) + at.x / 64] = 1u; }
        }
        """;
    private static string LayVertex(int side) => Head + $$"""

        layout(set = 0, binding = 16, std430) readonly buffer Lies { ivec4 at[]; } lies; layout(location = 0) flat out ivec2 by;
        void main()
        {
            ivec4 a = lies.at[gl_InstanceIndex]; vec2 corner = vec2(gl_VertexIndex == 1 || gl_VertexIndex == 2 || gl_VertexIndex == 4 ? 1.0 : 0.0, gl_VertexIndex == 2 || gl_VertexIndex > 3 ? 1.0 : 0.0);
            ivec2 home = a.zw * ({{side}} + 2); by = a.xy * {{side}} - home - 1; gl_Position = vec4((vec2(home) + corner * float({{side}} + 2)) / vec2(now.which.xy) * 2.0 - 1.0, 0.0, 1.0);
        }
        """;
    private const string LayPixel = Head + Coded + """

        layout(set = 0, binding = 12) uniform sampler2D joined; layout(set = 0, binding = 13) uniform sampler2D raw; layout(set = 0, binding = 14) uniform usampler2D near; layout(location = 0) flat in ivec2 by;
        layout(location = 0) out vec4 light; layout(location = 1) out float cover; layout(location = 2) out vec4 part;
        void main()
        {
            ivec2 at = clamp(ivec2(gl_FragCoord.xy) + by, ivec2(0), textureSize(joined, 0) - 1); vec4 c = texelFetch(joined, at, 0); light = coded(c.rgb); cover = c.a + now.within.w * 0.0; uvec2 from = texelFetch(near, at, 0).rg;
            vec2 is_ = from.x == 65535u ? vec2(0.0) : texelFetch(raw, ivec2(from), 0).rg; float order = floor(is_.y * 65535.0 + 0.5), high = floor(order / 256.0); part = vec4(is_.x, high / 255.0, (order - high * 256.0) / 255.0, 0.0);
        }
        """;
    private const string LayHalfPixel = Head + Small + """

        layout(set = 0, binding = 8) uniform sampler2D sum_hit; layout(set = 0, binding = 9) uniform sampler2D sum_guide; layout(location = 0) flat in ivec2 by; layout(location = 0) out vec4 hit; layout(location = 1) out vec4 guide;
        void main() { ivec2 at = clamp(ivec2(gl_FragCoord.xy) + by, ivec2(0), textureSize(sum_hit, 0) / 2 - 1); hit = vec4(small(sum_hit, at), 1.0); guide = vec4(small(sum_guide, at), 1.0); }
        """;

    public const DataFormat Full = DataFormat.R32G32B32A32Sfloat, Short = DataFormat.R16G16B16A16Sfloat, Ways = DataFormat.R16G16B16A16Unorm, Lines = DataFormat.R32G32Sfloat, One = DataFormat.R32Sfloat, Depth = DataFormat.D32Sfloat, MapDepth = DataFormat.D16Unorm, Tone = DataFormat.R8G8B8A8Unorm, Share = DataFormat.R8Unorm, Parts = DataFormat.R16G16Unorm, Places = DataFormat.R16G16Uint;
    private static long corners;

    // Compiled beside the window; it takes a while the first time on a computer.
    public LitMachine(RenderingDevice card, Func<string, string?> file)
    {
        this.card = card; var time = Stopwatch.StartNew();
        try
        {
            string stuffs = file("bodies.gdshaderinc") ?? throw new InvalidOperationException("there is no bodies.gdshaderinc among the styles' materials"); const TextureUsageBits draw = TextureUsageBits.ColorAttachmentBit | TextureUsageBits.SamplingBit;
            foreach (DataFormat one in new[] { Full, Short, Ways, Lines, One, Tone, Share, Parts, Places }) if (!card.TextureIsFormatSupportedForUsage(one, draw)) throw new InvalidOperationException($"this card cannot draw on {one}: bodies stand as plain outlines");
            using var state = new RDSamplerState(); Sampler = Keep(card.SamplerCreate(state)); corners = Corners(card);
            Make(Bodies, BodiesVertex, BodiesPixel, new[] { Ways, Lines }, Depth, corners, false, Room); Make(Order, BodiesVertex, OrderPixel, new[] { Parts }, Depth, corners, false, Room);
            Make(Map, MapVertex, "#version 450\nvoid main() { }", Array.Empty<DataFormat>(), MapDepth, corners, false, Looks);
            Make(Light, Whole, LightPixel(stuffs, false), new[] { Full, Short, Short }, null, -1, true, Room, Looks, Deep, Way, More, KeyMap, SkyMap); Make(Shade, Whole, LightPixel(stuffs, true), new[] { One }, null, -1, true, Room, Looks, Deep, Way, More, KeyMap, SkyMap);
            Make(Ground, Whole, GroundPixel, new[] { Tone, One }, null, -1, false, Sum); Make(Half, Whole, HalfPixel, new[] { Short, Short }, null, -1, false, SumHit, SumGuide); Make(Level, Whole, LevelPixel, new[] { Share }, null, -1, false, Room, Deep);
            Make(Join, Whole, JoinPixel, new[] { Short }, null, -1, false, Sum, Shaded, Bare); Make(Seed, Whole, SeedPixel, new[] { Places }, null, -1, false, Raw); Make(Spread, Whole, SpreadPixel, new[] { Places }, null, -1, false, Near);
            Make(Lay, LayVertex(LitTiles.Side), LayPixel, new[] { Tone, Share, Tone }, null, -1, false, Joined, Raw, Near, Lies); Make(LayHalf, LayVertex(LitTiles.Side / 2), LayHalfPixel, new[] { Short, Short }, null, -1, false, SumHit, SumGuide, Lies);
            Find.Needs = new[] { Joined, Near, Found }; Find.Shader = Compile("Find", (ShaderStage.Compute, FindWork)); Find.Pipeline = Keep(card.ComputePipelineCreate(Find.Shader)); if (!Find.Pipeline.IsValid) throw new InvalidOperationException("the light baker's shader Find has no pipeline");
        }
        catch (Exception ex) { Fault = ex.Message; }
        Took = time.Elapsed.TotalMilliseconds;
    }

    private Rid Keep(Rid one) { if (one.IsValid) made.Add(one); return one; }
    private Rid Compile(string name, params (ShaderStage Stage, string Text)[] stages)
    {
        using var source = new RDShaderSource { Language = ShaderLanguage.Glsl }; foreach (var (stage, text) in stages) source.SetStageSource(stage, text);
        using RDShaderSpirV code = card.ShaderCompileSpirVFromSource(source); foreach (var (stage, _) in stages) if (code.GetStageCompileError(stage) is { Length: > 0 } no) throw new InvalidOperationException($"the light baker's shader {name} does not compile: {no.Split('\n').FirstOrDefault(line => line.Contains("ERROR")) ?? no}");
        Rid shader = Keep(card.ShaderCreateFromSpirV(code, "light " + name)); return shader.IsValid ? shader : throw new InvalidOperationException($"the card does not take the light baker's shader {name}");
    }

    private void Make(Tool tool, string vertex, string pixel, DataFormat[] colours, DataFormat? depth, long format, bool add, params int[] needs)
    {
        string name = GetType().GetFields().First(one => ReferenceEquals(one.GetValue(this), tool)).Name; tool.Needs = needs; tool.Shader = Compile(name, (ShaderStage.Vertex, vertex), (ShaderStage.Fragment, pixel));
        var attachments = new Godot.Collections.Array<RDAttachmentFormat>(); foreach (DataFormat one in colours) attachments.Add(new RDAttachmentFormat { Format = one, UsageFlags = (uint)(TextureUsageBits.ColorAttachmentBit | TextureUsageBits.SamplingBit | (one is Tone or Share ? TextureUsageBits.CanCopyFromBit | TextureUsageBits.CanUpdateBit : 0)) });
        if (depth is { } d) attachments.Add(new RDAttachmentFormat { Format = d, UsageFlags = (uint)(TextureUsageBits.DepthStencilAttachmentBit | TextureUsageBits.SamplingBit) });
        using var raster = new RDPipelineRasterizationState { CullMode = PolygonCullMode.Disabled }; using var many = new RDPipelineMultisampleState(); using var deep = new RDPipelineDepthStencilState { EnableDepthTest = depth != null, EnableDepthWrite = depth != null, DepthCompareOperator = CompareOperator.LessOrEqual }; using var blend = new RDPipelineColorBlendState();
        var each = new Godot.Collections.Array<RDPipelineColorBlendStateAttachment>(); foreach (DataFormat _ in colours) each.Add(new RDPipelineColorBlendStateAttachment { EnableBlend = add, SrcColorBlendFactor = BlendFactor.One, DstColorBlendFactor = BlendFactor.One, SrcAlphaBlendFactor = BlendFactor.One, DstAlphaBlendFactor = BlendFactor.One }); blend.Attachments = each;
        tool.Pipeline = Keep(card.RenderPipelineCreate(tool.Shader, card.FramebufferFormatCreate(attachments), format, RenderPrimitive.Triangles, raster, many, deep, blend)); if (!tool.Pipeline.IsValid) throw new InvalidOperationException($"the light baker's shader {name} has no pipeline");
    }

    // A corner's eight numbers and four names, as LitCorner lays them down.
    private static long Corners(RenderingDevice card)
    {
        var all = new Godot.Collections.Array<RDVertexAttribute>(); uint at = 0; foreach (var (format, bytes) in new[] { (DataFormat.R32G32B32Sfloat, 12u), (DataFormat.R16G16Snorm, 4u), (DataFormat.R16G16Snorm, 4u), (DataFormat.R32Sfloat, 4u), (DataFormat.R16G16Unorm, 4u), (DataFormat.R8G8B8A8Uint, 4u) }) { all.Add(new RDVertexAttribute { Location = (uint)all.Count, Offset = at, Format = format, Stride = LitCorner.Bytes }); at += bytes; }
        return card.VertexFormatCreate(all);
    }
    // The corners of one layer, which lie one after the other in one buffer. An empty layer has no array.
    public static Rid Corners(RenderingDevice card, Rid buffer, int first, int count) => count == 0 ? default : card.VertexArrayCreate((uint)count, corners, new Godot.Collections.Array<Rid>(Enumerable.Repeat(buffer, 6)), Enumerable.Repeat((long)first * LitCorner.Bytes, 6).ToArray());
    public void Free() { for (int i = made.Count - 1; i >= 0; i--) card.FreeRid(made[i]); made.Clear(); }
}

// Everything that a set of one size needs while it is lit. It goes when no set waits for light.
internal sealed class LitRoom
{
    private readonly RenderingDevice card; private readonly LitMachine with; private readonly List<Rid> made = new(); private readonly Rid[] things = new Rid[17]; private readonly Dictionary<(LitMachine.Tool, int), Rid> sets = new(); private readonly int width, height, side, layers;
    private Rid room, looks, found, sum, sumHit, sumGuide, shaded, bare, joined, raw, near0, near1; private readonly Rid[] deep = new Rid[2], way = new Rid[2], more = new Rid[2], maps = new Rid[2], bodies = new Rid[2], mapFrames = new Rid[2]; private Rid orderFrame, lightFrame, shadeFrame, joinFrame, near0Frame, near1Frame;
    private LitPicture? picture; private LitTiles? tiles; private bool asked; private int turn; private readonly byte[] told = new byte[32]; private Vector2 within;
    public long Bytes { get; private set; }
    public bool Found => tiles != null;
    public bool Fits(LitSet set) => set.Width == width && set.Height == height && set.Layers <= layers;

    public static (Rid, long) Texture(RenderingDevice card, int width, int height, DataFormat format, int bytes, byte[]? data = null)
    {
        bool depth = format is LitMachine.Depth or LitMachine.MapDepth; using var view = new RDTextureView(); using var how = new RDTextureFormat { Width = (uint)width, Height = (uint)height, Format = format, TextureType = TextureType.Type2D, UsageBits = TextureUsageBits.SamplingBit | (depth ? TextureUsageBits.DepthStencilAttachmentBit : data == null ? TextureUsageBits.ColorAttachmentBit : 0) | (format is LitMachine.Tone or LitMachine.Share ? TextureUsageBits.CanCopyFromBit | TextureUsageBits.CanUpdateBit : 0) };
        Rid one = data == null ? card.TextureCreate(how, view) : card.TextureCreate(how, view, new Godot.Collections.Array<byte[]> { data }); return one.IsValid ? (one, (long)width * height * bytes) : throw new InvalidOperationException($"the card gives no room for light of {width} x {height}");
    }

    public LitRoom(RenderingDevice card, LitMachine with, LitSet set)
    {
        this.card = card; this.with = with; width = set.Width; height = set.Height; layers = Math.Max(set.Layers, 0); side = Math.Clamp((Math.Max(width, height) * 8 / 5 + 255) / 256 * 256, 1024, 4096);
        // Two hundred megabytes take the processor many milliseconds, so they are asked for one by one: Make() does one step.
        void full(Action<Rid> put, DataFormat format, int bytes) => texture(put, format, bytes, width, height); void texture(Action<Rid> put, DataFormat format, int bytes, int w, int h) => steps.Enqueue(() => { var (one, size) = Texture(card, w, h, format, bytes); made.Add(one); Bytes += size; put(one); });
        void frame(Action<Rid> put, Func<Rid[]> on) => steps.Enqueue(() => { Rid one = card.FramebufferCreate(new Godot.Collections.Array<Rid>(on())); if (!one.IsValid) throw new InvalidOperationException("the card does not draw on the light baker's pictures"); put(one); });
        int kinds = layers > 0 ? 2 : 1; for (int k = 0; k < kinds; k++) { int i = k; full(one => deep[i] = one, LitMachine.Depth, 4); full(one => way[i] = one, LitMachine.Ways, 8); full(one => more[i] = one, LitMachine.Lines, 8); frame(one => bodies[i] = one, () => new[] { way[i], more[i], deep[i] }); }
        for (int k = 0; k < 2; k++) { int i = k; texture(one => maps[i] = one, LitMachine.MapDepth, 2, side, side); frame(one => mapFrames[i] = one, () => new[] { maps[i] }); }
        full(one => sum = one, LitMachine.Full, 16); full(one => sumHit = one, LitMachine.Short, 8); full(one => sumGuide = one, LitMachine.Short, 8); frame(one => lightFrame = one, () => new[] { sum, sumHit, sumGuide }); full(one => bare = one, LitMachine.One, 4);
        if (layers > 0)
        {
            full(one => shaded = one, LitMachine.One, 4); frame(one => shadeFrame = one, () => new[] { shaded }); full(one => joined = one, LitMachine.Short, 8); frame(one => joinFrame = one, () => new[] { joined }); full(one => raw = one, LitMachine.Parts, 4); frame(one => orderFrame = one, () => new[] { raw, deep[1] });
            full(one => near0 = one, LitMachine.Places, 4); full(one => near1 = one, LitMachine.Places, 4); frame(one => near0Frame = one, () => new[] { near0 }); frame(one => near1Frame = one, () => new[] { near1 });
            steps.Enqueue(() => { var (across, down) = LitTiles.Of(width, height); found = Keep(card.StorageBufferCreate((uint)(across * down * 4))); });
        }
        steps.Enqueue(() => { looks = Keep(card.UniformBufferCreate(160 * LitLight.Full, Looks(set))); room = Keep(card.UniformBufferCreate((5 + 2 * LitSet.MostStrips + LitSet.MostGuides + 2 * LitSet.MostStuffs) * 16)); });
    }

    // One step of its making; false: it is whole.
    private readonly Queue<Action> steps = new();
    public bool Make() { if (!steps.TryDequeue(out Action? step)) return false; step(); return true; }

    private Rid Keep(Rid one) { if (!one.IsValid) throw new InvalidOperationException("the card gives no room for the light baker's numbers"); made.Add(one); return one; }

    private static byte[] Bytes_(IEnumerable<double> numbers) => MemoryMarshal.AsBytes(numbers.Select(one => (float)one).ToArray().AsSpan()).ToArray();
    private static byte[] Looks(LitSet set)
    {
        var all = new List<double>(); for (int i = 1; i <= LitLight.Full; i++) { var (key, sky) = LitLight.Lamps(i); all.AddRange(LitLight.View(key, set).Select(one => (double)one)); all.AddRange(LitLight.View(sky, set).Select(one => (double)one)); all.AddRange(new[] { key.X, key.Y, key.Z, 0, sky.X, sky.Y, sky.Z, 0 }); }
        return Bytes_(all);
    }

    // The numbers of this set: eye, size, lamps, stuffs. Places of lamps lie where they are seen, at their depth.
    public void Begin(LitPicture one)
    {
        picture = one; tiles = null; asked = false; turn++; LitSet set = one.Set; LitLamps l = set.Lamps; double u = set.Unit, high = set.Height * u; var all = new List<double>(); void four(double a, double b, double c, double d) { all.Add(a); all.Add(b); all.Add(c); all.Add(d); }
        (double X, double Y) at(double x, double y, double z) { double s = LitSet.Eye.Z / (LitSet.Eye.Z - z * u); return (LitSet.Eye.X + (x * u - LitSet.Eye.X) / s, LitSet.Eye.Y + (y * u - LitSet.Eye.Y) / s); }
        four(LitSet.Eye.X, LitSet.Eye.Y, LitSet.Eye.Z, u); four(set.Width, set.Height, LitSet.Wide, high); four(l.Pool.X, l.Pool.Y, l.Pool.Wide, l.Pool.High); var rule = l.Rule ?? (352, 60, 760, high - 60); four(rule.X, rule.Y, rule.X2, rule.Y2);
        var hit = l.Hit ?? (set.Width / 2.0, set.Height / 2.0, 0); var hitAt = at(hit.X, hit.Y, hit.Depth); four(hitAt.X, hitAt.Y, hit.Depth * u, l.Split);
        for (int i = 0; i < LitSet.MostStrips; i++) { if (i >= l.Strips.Count) { four(0, 0, 1, 0); continue; } LitStrip s = l.Strips[i]; var a = at(s.X0, s.Y0, s.Depth); var b = at(s.X1, s.Y1, s.Depth); four(a.X, a.Y, b.X, b.Y); }
        for (int i = 0; i < LitSet.MostStrips; i++) { if (i >= l.Strips.Count) four(0, 0, 0, 0); else four(l.Strips[i].Depth * u, l.Strips[i].Strength, 0, 0); }
        for (int i = 0; i < LitSet.MostGuides; i++) { if (i >= l.Guides.Count) { four(0, 0, 0, 0); continue; } LitGuide g = l.Guides[i]; var a = at(g.X, g.Y, g.Depth); four(a.X, a.Y, g.Depth * u, g.Strength); }
        for (int i = 0; i < LitSet.MostStuffs; i++) { if (i >= set.Stuffs.Count) four(0, 0, 0, 0); else { LitStuff s = set.Stuffs[i]; four(s.R, s.G, s.B, s.Metal); } }
        for (int i = 0; i < LitSet.MostStuffs; i++) { if (i >= set.Stuffs.Count) four(1, 0, 0, 0); else { LitStuff s = set.Stuffs[i]; four(s.Rough, s.Brush, (int)s.Kind, s.Glow); } }
        byte[] bytes = Bytes_(all); card.BufferUpdate(room, 0, (uint)bytes.Length, bytes);
    }
    public void Forget() { picture = null; tiles = null; turn++; }

    // ---- drawing. Which things a tool sees changes only with the layer and with the turn of the two pictures of nearest places.
    private Rid Given(LitMachine.Tool tool, int kind, Rid near = default, Rid lies = default)
    {
        bool once = !lies.IsValid; if (once && sets.TryGetValue((tool, kind), out Rid known)) return known;
        var all = new Godot.Collections.Array<RDUniform>();
        foreach (int need in tool.Needs)
        {
            var one = new RDUniform { Binding = need, UniformType = need is LitMachine.Room or LitMachine.Looks ? UniformType.UniformBuffer : need is LitMachine.Found or LitMachine.Lies ? UniformType.StorageBuffer : UniformType.SamplerWithTexture }; if (one.UniformType == UniformType.SamplerWithTexture) one.AddId(with.Sampler);
            one.AddId(need switch { LitMachine.Room => room, LitMachine.Looks => looks, LitMachine.Deep => deep[kind], LitMachine.Way => way[kind], LitMachine.More => more[kind], LitMachine.KeyMap => maps[0], LitMachine.SkyMap => maps[1], LitMachine.Sum => sum, LitMachine.SumHit => sumHit, LitMachine.SumGuide => sumGuide, LitMachine.Shaded => shaded, LitMachine.Bare => bare, LitMachine.Joined => joined, LitMachine.Raw => raw, LitMachine.Near => near, LitMachine.Found => found, _ => lies }); all.Add(one);
        }
        Rid set = card.UniformSetCreate(all, tool.Shader, 0); if (!set.IsValid) throw new InvalidOperationException("the card does not take what the light baker gives it"); if (once) sets[(tool, kind)] = set; return set;
    }

    private static readonly Color[] Black = { new(0, 0, 0, 0), new(0, 0, 0, 0), new(0, 0, 0, 0) }, NoBody = { new(0, 0, 0, 0), new(0, -1, 0, 0) };
    private void Tell(long list, double looks = 1, int look = 0, int lamp = 0, int step = 0)
    {
        Span<float> f = MemoryMarshal.Cast<byte, float>(told.AsSpan()); Span<int> n = MemoryMarshal.Cast<byte, int>(told.AsSpan()); f[0] = within.X; f[1] = within.Y; f[2] = (float)(1 / looks); f[3] = 0; n[4] = look; n[5] = lamp; n[6] = 0; n[7] = step; card.DrawListSetPushConstant(list, told, 32);
    }
    private void Draw(Rid frame, LitMachine.Tool tool, Rid given, Color[]? clear = null, double looks = 1, int look = 0, int step = 0, Rid[]? arrays = null, int lamp = 0, bool depth = false, int copies = 0, (int, int) size = default)
    {
        long list = card.DrawListBegin(frame, (clear != null ? DrawFlags.ClearColorAll : DrawFlags.DefaultAll) | (depth ? DrawFlags.ClearDepth : 0), clear ?? System.Array.Empty<Color>(), 1, 0); card.DrawListBindRenderPipeline(list, tool.Pipeline); card.DrawListBindUniformSet(list, given, 0);
        if (copies > 0) { Tell(list, looks, size.Item1, size.Item2, step); card.DrawListDraw(list, false, (uint)copies, 6); }
        else if (arrays == null) { Tell(list, looks, look, lamp, step); card.DrawListDraw(list, false, 1, 3); }
        else { Tell(list, looks, look, lamp, step); foreach (Rid one in arrays) if (one.IsValid) { card.DrawListBindVertexArray(list, one); card.DrawListDraw(list, false, 1); } }
        card.DrawListEnd();
    }

    public void Do(LitStep step, int looks, LitPicture one, LightBaker baker)
    {
        Rid[] arrays = one.Corners!.Value.Arrays; int layer = step.Layer;
        switch (step.Work)
        {
            case LitWork.Bodies: { var (x, y) = LitLight.Within(step.Pass); Bodies(arrays, layer, new Vector2((float)(x * 2 / width), (float)(-y * 2 / height))); return; }
            case LitWork.Light:
                for (int i = 0; i < 2; i++) Draw(mapFrames[i], with.Map, Given(with.Map, 0), null, 1, step.Pass - 1, 0, layer == 0 ? new[] { arrays[0] } : new[] { arrays[0], arrays[layer] }, i, true);
                if (layer > 0) Draw(shadeFrame, with.Shade, Given(with.Shade, 0), step.Pass == 1 ? Black[..1] : null, 1, step.Pass - 1);
                Draw(lightFrame, with.Light, Given(with.Light, layer == 0 ? 0 : 1), step.Pass == 1 ? Black : null, 1, step.Pass - 1); return;
            case LitWork.Develop when layer == 0: Ground(arrays, looks, one, baker); return;
            case LitWork.Develop: Join(arrays, looks, layer); return;
            case LitWork.Lay: Lay(looks, layer, one, baker); return;
        }
    }

    private void Bodies(Rid[] arrays, int layer, Vector2 at)
    {
        within = at; Draw(bodies[0], with.Bodies, Given(with.Bodies, 0), NoBody, arrays: new[] { arrays[0] }, depth: true); if (layer > 0) Draw(bodies[1], with.Bodies, Given(with.Bodies, 0), NoBody, arrays: new[] { arrays[layer] }, depth: true);
    }

    private void Ground(Rid[] arrays, int looks, LitPicture one, LightBaker baker)
    {
        // Written over what stood there, if there is something.
        Rid kept(string name, int w, int h, DataFormat format, int bytes) => one.Pictures.TryGetValue(name, out var was) ? was.Card : one.Put(card, baker, name, w, h, format, bytes);
        Rid light = kept("ground_light", width, height, LitMachine.Tone, 4), hit = kept("ground_hit", width / 2, height / 2, LitMachine.Short, 8), guide = kept("ground_guide", width / 2, height / 2, LitMachine.Short, 8);
        Once(Frame(light, bare), with.Ground, 0, looks); Once(Frame(hit, guide), with.Half, 0, looks); if (one.Pictures.ContainsKey("ground_level")) return;
        Bodies(arrays, 0, Vector2.Zero); Once(Frame(kept("ground_level", width, height, LitMachine.Share, 1)), with.Level, 0, 1);
    }
    private void Once(Rid frame, LitMachine.Tool tool, int kind, int looks) { Draw(frame, tool, Given(tool, kind), Black[..tool_(tool)], looks); card.FreeRid(frame); int tool_(LitMachine.Tool t) => t == with.Ground || t == with.Half || t == with.LayHalf ? 2 : t == with.Lay ? 3 : 1; }
    private Rid Frame(params Rid[] on) => card.FramebufferCreate(new Godot.Collections.Array<Rid>(on));

    private void Join(Rid[] arrays, int looks, int layer)
    {
        Draw(joinFrame, with.Join, Given(with.Join, 0), Black[..1], looks); within = Vector2.Zero; Draw(orderFrame, with.Order, Given(with.Order, 0), Black[..1], arrays: new[] { arrays[layer] }, depth: true);
        Draw(near0Frame, with.Seed, Given(with.Seed, 0), Black[..1]); bool second = false; foreach (int far in new[] { 48, 24, 12, 6, 3, 2, 1 }) { Draw(second ? near0Frame : near1Frame, with.Spread, Given(with.Spread, second ? 1 : 0, second ? near1 : near0), Black[..1], step: far); second = !second; }
        // Seven steps end in the second picture.
        card.BufferClear(found, 0, (uint)(LitTiles.Of(width, height).Across * LitTiles.Of(width, height).Down * 4)); long list = card.ComputeListBegin(); card.ComputeListBindComputePipeline(list, with.Find.Pipeline); card.ComputeListBindUniformSet(list, Given(with.Find, 0, near1), 0); card.ComputeListDispatch(list, (uint)(width + 7) / 8, (uint)(height + 7) / 8, 1); card.ComputeListEnd();
        tiles = null; asked = true; int mine = ++turn; card.BufferGetDataAsync(found, Callable.From((byte[] holds) => { if (mine != turn || !asked) return; asked = false; var (across, _) = LitTiles.Of(width, height); tiles = new LitTiles(width, height, (x, y) => BitConverter.ToInt32(holds, 4 * (y * across + x)) != 0); }));
    }

    private void Lay(int looks, int layer, LitPicture one, LightBaker baker)
    {
        LitTiles keep = tiles!; tiles = null; string name(string what) => (layer == 1 ? "one_" : "two_") + what; int w = keep.Wide * (LitTiles.Side + 2), h = keep.High * (LitTiles.Side + 2), w2 = keep.Wide * (LitTiles.Side / 2 + 2), h2 = keep.High * (LitTiles.Side / 2 + 2);
        // The same squares as before: written over. Others: new pictures.
        bool same = one.Tiles[layer] is { } was && was.Page.AsSpan().SequenceEqual(keep.Page); Rid kept(string what, int wide, int high, DataFormat format, int bytes) => same ? one.Pictures[name(what)].Card : one.Put(card, baker, name(what), wide, high, format, bytes);
        Rid light = kept("light", w, h, LitMachine.Tone, 4), cover = kept("cover", w, h, LitMachine.Share, 1), part = kept("part", w, h, LitMachine.Tone, 4), hit = kept("hit", w2, h2, LitMachine.Short, 8), guide = kept("guide", w2, h2, LitMachine.Short, 8);
        if (!same) { one.Put(card, baker, name("page"), keep.Across, keep.Down, LitMachine.Tone, 4, keep.Page); one.Tiles[layer] = keep; foreach (LitHold user in one.Users) user.Tell(); }
        if (keep.Count == 0) return;
        int[] at = keep.At.SelectMany((tile, i) => new[] { tile.X, tile.Y, i % keep.Wide, i / keep.Wide }).ToArray(); byte[] bytes = MemoryMarshal.AsBytes(at.AsSpan()).ToArray(); Rid lies = card.StorageBufferCreate((uint)bytes.Length, bytes);
        foreach (var (frame, tool, size) in new[] { (Frame(light, cover, part), with.Lay, (w, h)), (Frame(hit, guide), with.LayHalf, (w2, h2)) }) { Rid given = Given(tool, 0, near1, lies); Draw(frame, tool, given, tool == with.Lay ? Black : Black[..2], looks, copies: keep.Count, size: size); card.FreeRid(given); card.FreeRid(frame); }
        card.FreeRid(lies);
    }

    public void Free() { turn++; foreach (Rid one in sets.Values) if (card.UniformSetIsValid(one)) card.FreeRid(one); sets.Clear(); for (int i = made.Count - 1; i >= 0; i--) card.FreeRid(made[i]); made.Clear(); }
}
