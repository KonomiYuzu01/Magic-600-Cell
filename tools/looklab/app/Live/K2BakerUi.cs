using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// Row S2 in the engine: the baker on a real card. What its book decides is in tests/K2StyleS2Tests.cs; here it is seen: the same picture
// twice, nothing empty or black in any frame, the edges of a nine-slice pixel by pixel, the faults, no work at rest, and the numbers that
// section 7 of the format asks for. Without a card (--headless) everything stands in flat ink and one line says so.
internal static class K2BakerUi
{
    public const string Mode = "k2-baker";
    // As heavy as a style's ground may well be: a body with its rim, four clouds of noise of five steps, and a grain.
    private const string Sample = """
        shader_type canvas_item;
        render_mode blend_disabled, unshaded;
        #include "common.gdshaderinc"
        uniform vec4 tone = vec4(0.35, 0.37, 0.4, 1.0);
        void fragment()
        {
            vec2 at = bake_at(UV); float outside = outline_box(at, bake_size, px(6.0), 0), sum = 0.0;
            for (int i = 0; i < 4; i++) { sum += noise_cloud(at, vec2(px(40.0), px(3.0 + float(i) * 4.0)), 5, i * 100) - 0.5; }
            vec3 body = to_light(tone.rgb) * lit(outline_out(at, bake_size, px(6.0), 0) * (1.0 - smoothstep(0.0, px(3.0), -outside))) * (1.0 + sum * 0.15);
            COLOR = vec4(grain_fine(to_ink(body), at), 1.0);
        }
        """;
    private static readonly Rgb Ink = new(.35, .37, .4), Below = new(1, 0, 1);
    private static Color Engine(Rgb c) => new Color((float)c.R, (float)c.G, (float)c.B);

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true); Directory.CreateDirectory(folder);
        foreach (string file in Directory.GetFiles(Path.Combine(root, "tools/looklab/data/design/styles/materials"))) File.Copy(file, Path.Combine(folder, Path.GetFileName(file)));
        File.WriteAllText(Path.Combine(folder, "sample.gdshader"), Sample); File.WriteAllText(Path.Combine(folder, "broken.gdshader"), Sample.Replace("to_ink(body)", "nothing(body)"));
        for (int i = 0; i < 4; i++) File.WriteAllText(Path.Combine(folder, $"sample{i}.gdshader"), Sample.Replace("sum * 0.15", "sum * 0.1" + i));
        Baker.Folder = folder; Safe.Reset(); bool card = RenderingServer.GetRenderingDevice() != null; SceneTree tree = host.GetTree();
        var ground = new ColorRect { Color = Engine(Below) }; host.AddChild(ground);
        void Check(bool good, string what) { if (!good) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + what); }
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest(string what) { for (int i = 0; i < 2000; i++) { await Frames(1); if (!Baker.Now.IsProcessing()) return; } Check(false, what + ": the baker does not come to rest"); }

        // Two pictures of one part: each has its own ear for the part's signals, and the one that goes leaves the other its own.
        {
            var two = new K2BakerTwo { Size = new Vector2(64, 64) }; host.AddChild(two); int ears() => two.GetSignalConnectionList(CanvasItem.SignalName.VisibilityChanged).Count;
            Check(ears() == 2, $"two pictures of one part have {ears()} ears"); two.Under.Dispose(); Check(ears() == 1, $"the picture that stays has {ears()} ears"); two.Free(); await Frames(2);
        }

        if (!card)
        {
            var alone = new K2BakerPart { Wish = new BakeWish("sample", 200, 100) { Flat = Ink }, Size = new Vector2(200, 100) }; host.AddChild(alone); var key = new Button { Text = "key" }; key.AddThemeStyleboxOverride("normal", new BakedBox((w, h) => BakeForms.Edge(w, h, 4, 2, Ink, PartStates.Rest, 1))); host.AddChild(key);
            await Frames(3); await Rest("without a card"); Check(alone.Drawn > 0 && alone.Ground.Shown == null, "a picture without a card"); Check(Safe.Failures == 1, "one line says it, not " + string.Join(" | ", Safe.Log));
            GD.Print("LOOKLAB_K2_BAKER_PASS card=none lines=1"); return;
        }

        GD.Print("LOOKLAB_GRAPHICS " + JsonSerializer.Serialize(new { driver = RenderingServer.GetCurrentRenderingDriverName(), display = DisplayServer.GetName(), adapter = RenderingServer.GetVideoAdapterName() }));
        DisplayServer.WindowSetVsyncMode(DisplayServer.VSyncMode.Disabled); host.GetWindow().Size = new Vector2I(1280, 720); ground.Size = new Vector2(1280, 720); await Frames(30);
        async Task<Image> Seen() { await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); return tree.Root.GetTexture().GetImage(); }
        byte[] Bytes(Baked one) { using Image image = RenderingServer.Texture2DGet(one.Texture); return image.GetData(); }
        BakeBook book = Baker.Now.Book; int checks = 0;

        // ---- nothing empty and nothing black, from the first frame on, over ten sizes and states. The ground below is magenta.
        var part = new K2BakerPart { Position = new Vector2(20, 20), Wish = new BakeWish("sample", 600, 300) { Flat = Ink }, Size = new Vector2(600, 300) }; host.AddChild(part); int looked = 0, flat = 0, stood = 0; var film = new System.Text.StringBuilder();
        for (int step = 0; step < 10; step++)
        {
            if (step > 0) { part.Wish = (new BakeWish("sample", 600 + step * 13, 300 + step * 7) { Flat = Ink, State = step % 2 == 1 ? PartStates.Pressed : PartStates.Rest }); part.QueueRedraw(); }
            // Reading the window back in every frame takes the card's clock from the baker, so the first picture is laid at the careful pace.
            for (int i = 0; i < (step == 0 ? 40 : 8); i++)
            {
                using Image image = await Seen(); looked++; double most = 0;
                foreach (var (x, y) in new[] { (30, 30), (320, 170), (610, 310), (200, 300) })
                {
                    Color at = image.GetPixel(x, y); double far = Math.Max(Math.Abs(at.R - Ink.R), Math.Max(Math.Abs(at.G - Ink.G), Math.Abs(at.B - Ink.B))); if (fault == "k2-baker-empty" && i == 0) far = 1;
                    Check(far < .2, $"frame {i} of step {step} shows {at} at {x},{y}"); most = Math.Max(most, far);
                }
                if (most < .003) flat++; else stood++; film.Append(most < .003 ? '-' : 'o');
            }
            film.Append(' ');
        }
        GD.Print($"LOOKLAB_K2_BAKER ten sizes, frame by frame (- flat ink, o a picture): {film}");
        Check(flat > 0 && flat < 30 && stood > 70, $"the picture was seen in {stood} of {looked} frames only: {part.Ground.State}, {book.Baked} baked, {book.Pace.Ns("sample")} ns a pixel, {book.Pace.Open} open; {string.Join(" | ", Safe.Log)}"); await Rest("sizes"); Check(book.Count == 1, $"{book.Count} pictures after ten sizes"); checks++;

        // ---- the same input gives the same picture, cut in another way: the first picture of a material is cut, a later one is not.
        var digests = new List<string>();
        foreach (string shader in new[] { "sample0", "edge", "shade" })
        {
            var one = new Baked(); BakeWish wish = shader == "sample0" ? new BakeWish(shader, 903, 611) { Seed = 5 } : shader == "edge" ? BakeForms.Edge(333, 222, 8, 3, Ink, PartStates.Rest, 1.5).Wish.With("grain", 1) with { Nine = null } : BakeForms.Shade(333, 222, 12, 6, new Rgb(0, 0, 0), .5, 1.5).Wish with { Nine = null };
            one.Ask(wish); await Rest(shader); byte[] first = Bytes(one); int baked = book.Baked; one.Ask(null); await Rest(shader); Check(one.Shown == null, "let go"); one.Ask(wish); await Rest(shader); byte[] second = Bytes(one);
            if (fault == "k2-baker-other") second[first.Length / 2] ^= 1;
            Check(book.Baked == baked + 1 && first.Length == one.Shown!.Width * one.Shown.Height * 4, shader + ": not baked again"); int other = first.Zip(second).Count(pair => pair.First != pair.Second); Check(other == 0, $"{shader}: {other} bytes of {first.Length} differ"); digests.Add(Convert.ToHexString(SHA256.HashData(first))[..12]); one.Dispose(); checks++;
        }

        Check(book.Pace.Ns("sample0") is < 50, $"the card's clock is not heard: {book.Pace.Ns("sample0")} ns a pixel");

        // ---- a nine-slice: the corners and edges of every size are the picture's own pixels, at text size 1 and 1.5.
        part.Visible = false; int corners = 0;
        foreach (double scale in new[] { 1, 1.5 })
        {
            BakeForm Key(double w, double h) => BakeForms.Edge(w, h, 6, 3, Ink, PartStates.Rest, scale);
            var box = new BakedBox(Key); var panels = new List<Panel>(); foreach (var (x, y, w, h) in new[] { (20, 20, 80, 40), (120, 20, 300, 40), (20, 80, 500, 300), (540, 20, 13, 30), (560, 20, 41, 300) }) { var panel = new Panel { Position = new Vector2(x, y), Size = new Vector2(w, h) }; panel.AddThemeStyleboxOverride("panel", box); host.AddChild(panel); panels.Add(panel); }
            await Frames(2); await Rest("nine-slices"); await Frames(2); using Image window = await Seen(); int drawn = book.Baked;
            foreach (Panel panel in panels)
            {
                using var one = new Baked(); one.Ask(Key(panel.Size.X, panel.Size.Y).Wish); Check(one.Shown != null, "the box's own picture is there"); BakePicture picture = one.Shown!; using Image image = RenderingServer.Texture2DGet(one.Texture); int w = (int)panel.Size.X, h = (int)panel.Size.Y; BakeEdges e = picture.Edges;
                int left = e.Left + e.Right == 0 ? w : e.Left, top = e.Top + e.Bottom == 0 ? h : e.Top;
                for (int y = 0; y < h; y++) for (int x = 0; x < w; x++)
                {
                    bool nearLeft = x < left, nearRight = x >= w - e.Right, nearTop = y < top, nearBottom = y >= h - e.Bottom; if (!(nearLeft || nearRight) || !(nearTop || nearBottom)) continue;
                    Color own = image.GetPixel(nearLeft ? x : picture.Width - (w - x), nearTop ? y : picture.Height - (h - y)), seen = window.GetPixel((int)panel.Position.X + x, (int)panel.Position.Y + y), want = Engine(Below).Lerp(own with { A = 1 }, own.A);
                    Check(Math.Abs(want.R - seen.R) < .012 && Math.Abs(want.G - seen.G) < .012 && Math.Abs(want.B - seen.B) < .012, $"{w} x {h} at {scale}: {x},{y} is {seen} and not {want}"); corners++;
                }
            }
            Check(book.Baked == drawn, "nothing was baked to look at it"); foreach (Panel panel in panels) panel.Free(); box.Dispose(); await Rest("boxes gone"); checks++;
        }

        // ---- for the eye: keys that stand up, lie flat and are sunk, on a dark and a light ground, at text size 1 and 1.5. In the scratch folder.
        // Their boxes are dropped and not disposed of: the collector brings their pictures back with the next wish.
        int kept = book.Count; var show = new Control(); host.AddChild(show); Keys(show); await Frames(2); await Rest("for the eye"); await Frames(2); using (Image image = await Seen()) image.SavePng(Path.Combine(folder, "keys.png"));
        Check(book.Count > kept + 10, "the keys have pictures"); show.Free(); await Frames(2); GC.Collect(); GC.WaitForPendingFinalizers(); GC.Collect(); part.Wish = null; part.Ground.Ask(new BakeWish("sample0", 64, 64)); await Rest("dropped boxes"); part.Ground.Ask(null); await Rest("dropped boxes"); Check(book.Count <= kept, $"{book.Count} pictures after the boxes were dropped, {kept} before"); checks++;

        // ---- a picture that is there while its own part is being drawn: the part is drawn once more, since what it asks for in its own _Draw is lost.
        {
            var two = new K2BakerTwo { Position = new Vector2(700, 20), Size = new Vector2(200, 100) }; host.AddChild(two); await Frames(1); int asked = 1; while (two.Under.Shown == null) { two.QueueRedraw(); await Frames(1); Check(++asked < 200, "the large picture never stands"); }
            await Rest("two pictures"); await Frames(3); Check(asked > 2, "the large picture was there at once, and this check saw nothing"); Check(two.Whole, $"a part that was drawn {two.Drawn} times still shows flat ink, and its picture stands"); two.Free(); await Frames(2); await Rest("two pictures gone"); checks++;
        }

        // ---- a box keeps the picture of all common sizes, however many small places it has been drawn in, and one without room is drawn again later.
        {
            BakeForm Key(double w, double h) => BakeForms.Edge(w, h, 6, 3, Ink, PartStates.Rest, 1); var box = new BakedBox(Key); var panels = new List<Panel>();
            void Lie(float x, float y, float w, float h) { var panel = new Panel { Position = new Vector2(x, y), Size = new Vector2(w, h) }; panel.AddThemeStyleboxOverride("panel", box); host.AddChild(panel); panels.Add(panel); }
            Lie(20, 500, 200, 60); await Frames(2); await Rest("a common key"); int before = book.Baked; BakePicture common; using (var one = new Baked()) { one.Ask(Key(200, 60).Wish); common = one.Shown!; }
            for (int i = 0; i < 40; i++) Lie(20 + i % 20 * 30, 580 + i / 20 * 30, 5 + i % 8, 6 + i / 8); await Frames(2); await Rest("small keys"); Check(book.Baked > before + 20, $"the small keys have {book.Baked - before} pictures of their own"); Check(book.Pictures.Contains(common), "the picture of all common sizes is gone while a key shows it");
            foreach (Panel panel in panels) panel.Free(); panels.Clear(); box.Dispose(); await Frames(2); await Rest("keys gone");
            long budget = book.Budget; var room = new Baked(); room.Ask(new BakeWish("edge", 512, 512)); await Rest("the room"); book.Budget = book.Bytes + 1024; box = new BakedBox(Key); Lie(20, 500, 200, 60); await Frames(4);
            Color bare; using (Image image = await Seen()) bare = image.GetPixel(21, 530); room.Dispose(); book.Budget = budget; await Frames(4); await Rest("room again"); await Frames(3); Color late; using (Image image = await Seen()) late = image.GetPixel(21, 530);
            Check(Math.Abs(bare.R - Ink.R) < .01 && late.R > bare.R + .02, $"a box that found no room shows {late} after {bare}"); foreach (Panel panel in panels) panel.Free(); box.Dispose(); await Frames(2); await Rest("late key gone"); checks++;
        }

        // ---- a material that does not compile and one that is not there: flat ink and one line each, and the next picture is baked.
        part.Visible = true; int lines = Safe.Failures; part.Wish = new BakeWish("broken", 600, 300) { Flat = Ink }; part.QueueRedraw(); await Rest("broken"); part.Wish = new BakeWish("missing", 600, 300) { Flat = Ink }; part.QueueRedraw(); await Rest("missing"); part.Wish = new BakeWish("broken", 610, 300) { Flat = Ink }; part.QueueRedraw(); await Rest("broken again");
        await Frames(2); using (Image image = await Seen()) { Color at = image.GetPixel(300, 150); Check(part.Ground.Shown == null && Math.Abs(at.R - Ink.R) < .004 && Math.Abs(at.B - Ink.B) < .004, $"a material that fails shows {at}"); } Check(Safe.Failures == lines + 2, "two lines, not " + string.Join(" | ", Safe.Log)); part.Wish = null; part.QueueRedraw(); await Rest("nothing"); checks++;

        // ---- the numbers. Each is from the wish to the frame in which the picture stands, at a free frame rate.
        var clock = Stopwatch.StartNew(); double Ms() => clock.Elapsed.TotalMilliseconds; async Task<string> Time(string what, Func<bool> there)
        {
            double card0 = book.Pace.Spent, cpu0 = Baker.Now.Spent, learn0 = Baker.Now.Learning, from = Ms(), last = from, worst = 0; int frames = 0; while (!there()) { await Frames(1); frames++; double now = Ms(); worst = Math.Max(worst, now - last); last = now; Check(frames < 2000, what + " never stands"); }
            double until = Ms(); await Rest(what); return $"{what}: {frames} frames, {until - from:0.00} ms, card {book.Pace.Spent - card0:0.000} ms, processor {Baker.Now.Spent - cpu0:0.000} ms, compiler {Baker.Now.Learning - learn0:0.00} ms, longest frame {worst:0.00} ms";
        }
        double rest = 0; { double from = Ms(); await Frames(300); rest = (Ms() - from) / 300; } GD.Print($"LOOKLAB_K2_BAKER rest: {rest:0.000} ms a frame");
        using (var one = new Baked()) { one.Ask(new BakeWish("sample1", 900, 600)); GD.Print("LOOKLAB_K2_BAKER " + await Time("panel 900x600, new material", () => one.Shown != null)); one.Ask(new BakeWish("sample1", 900, 601)); GD.Print("LOOKLAB_K2_BAKER " + await Time("panel 900x600, known material", () => one.Shown!.Height == 601)); one.Ask(new BakeWish("sample1", 1920, 1080)); GD.Print("LOOKLAB_K2_BAKER " + await Time("window 1920x1080, known material", () => one.Shown!.Height == 1080)); }
        using (var one = new Baked()) using (var two = new Baked()) { one.Ask(BakeForms.Edge(120, 32, 4, 2, Ink, PartStates.Rest, 1).Wish); two.Ask(BakeForms.Shade(120, 32, 3, 4, default, .4, 1).Wish); GD.Print("LOOKLAB_K2_BAKER " + await Time("button with its shadow", () => one.Shown != null && two.Shown != null)); }
        await Frames(8); Baked[] small = Enumerable.Range(0, 60).Select(_ => new Baked()).ToArray(); double memory = RenderingServer.GetRenderingInfo(RenderingServer.RenderingInfo.TextureMemUsed); long counted = book.Bytes;
        for (int i = 0; i < 60; i++) small[i].Ask(new BakeWish("sample1", 96, 32) { Seed = i }); GD.Print("LOOKLAB_K2_BAKER " + await Time("60 pictures of 96x32", () => small.All(one => one.Shown != null)));
        // A window as a style fills it: its ground, two views' frames, eight panels, forty tiles and twenty keys in three states, each with a shadow.
        var all = new List<Baked>(); void Put(BakeWish wish) { var one = new Baked(); one.Ask(wish); all.Add(one); }
        Put(new BakeWish("sample2", 1920, 1080)); for (int i = 0; i < 2; i++) Put(new BakeWish("sample2", 900, 600) { Seed = i }); for (int i = 0; i < 8; i++) Put(new BakeWish("sample3", 400, 300) { Seed = i }); for (int i = 0; i < 40; i++) Put(new BakeWish("sample3", 96, 96) { Seed = i });
        for (int i = 0; i < 20; i++) { for (int s = 0; s < 3; s++) Put(BakeForms.Edge(200, 40, 2 + i * .25, 2, Ink, s == 2 ? PartStates.Pressed : PartStates.Rest, 1).Wish.With("rise", .5 + s * .01)); Put(BakeForms.Shade(200, 40, 2 + i * .25, 3, default, .4, 1).Wish); }
        GD.Print("LOOKLAB_K2_BAKER " + await Time("a whole window", () => all.All(one => one.Shown != null))); await Frames(6);
        GD.Print($"LOOKLAB_K2_BAKER memory: {book.Count} pictures, {(book.Bytes - counted) / 1048576.0:0.00} MB counted, {(RenderingServer.GetRenderingInfo(RenderingServer.RenderingInfo.TextureMemUsed) - memory) / 1048576.0:0.00} MB on the card, budget {book.Budget / 1048576.0:0} MB");
        { double from = Ms(), card0 = book.Pace.Spent, cpu0 = Baker.Now.Spent; await Frames(300); GD.Print($"LOOKLAB_K2_BAKER rest with the window: {(Ms() - from) / 300:0.000} ms a frame, baker awake={Baker.Now.IsProcessing()}, card {book.Pace.Spent - card0:0.000} ms, processor {Baker.Now.Spent - cpu0:0.000} ms"); Check(!Baker.Now.IsProcessing() && book.Pace.Spent == card0 && Baker.Now.Spent == cpu0, "work at rest"); }
        // A drag of an edge: another size in every frame.
        { double last = Ms(), worst = 0, sum = 0; int baked = book.Baked; for (int i = 0; i < 120; i++) { all[1].Ask(new BakeWish("sample2", 900 + i, 600)); await Frames(1); double now = Ms(); worst = Math.Max(worst, now - last); sum += now - last; last = now; } await Rest("drag"); GD.Print($"LOOKLAB_K2_BAKER drag of 900x600: 120 frames, {sum / 120:0.00} ms a frame, longest {worst:0.00} ms, {book.Baked - baked} pictures"); }
        foreach (Baked one in all.Concat(small)) one.Dispose(); part.QueueFree(); await Frames(2); await Rest("all gone"); await Frames(4); Check(book.Count == 0 && book.Bytes == Baker.Now.Own, $"{book.Count} pictures and {book.Bytes} bytes are left"); double end = RenderingServer.GetRenderingInfo(RenderingServer.RenderingInfo.TextureMemUsed); GD.Print($"LOOKLAB_K2_BAKER after all: {(end - memory) / 1048576.0:0.00} MB more than before"); Check(end - memory < 1048576, "the card keeps pictures that nobody uses"); checks++;
        GD.Print($"LOOKLAB_K2_BAKER_PASS card=real checks={checks} frames={looked} corners={corners} digests={string.Join(",", digests)}");
    }

    private static void Keys(Control show)
    {
        foreach (var (row, tone, back) in new[] { (0, new Rgb(.30, .32, .35), new Rgb(.13, .14, .16)), (1, new Rgb(.93, .90, .84), new Rgb(.84, .81, .74)) })
        {
            show.AddChild(new ColorRect { Color = Engine(back), Position = new Vector2(0, row * 360), Size = new Vector2(1280, 360) });
            for (int i = 0; i < 8; i++)
            {
                double scale = i < 4 ? 1 : 1.5, rise = new[] { 10, 4, 0, 4 }[i % 4], corner = new[] { 3, 12, 3, 8 }[i % 4]; PartStates state = i % 4 == 2 ? PartStates.Pressed : PartStates.Rest;
                BakeForm Under(double w, double h) => BakeForms.Shade(w, h, rise, corner, new Rgb(0, 0, 0), .45, scale);
                BakeForm Body(double w, double h) => BakeForms.Edge(w, h, corner, 2.5, tone, state, scale);
                BakeForm Cut(double w, double h) => Body(w, h) with { Wish = Body(w, h).Wish.With("corner_kind", 1).With("line", 1).With("grain", 1) with { Tiled = true } };
                var key = new Panel { Position = new Vector2(40 + i % 4 * 300, row * 360 + (i < 4 ? 40 : 190)), Size = new Vector2(200, 60) * (float)scale };
                key.AddThemeStyleboxOverride("panel", rise > 0 ? new BakedBox(Under, i % 4 == 3 ? Cut : Body) : new BakedBox(Body)); show.AddChild(key);
            }
        }
    }
}

// A part with two pictures. The large one takes several frames, and it is whole while the small one, another one each time, is being drawn.
internal sealed partial class K2BakerTwo : Control
{
    public readonly Baked Under, Over; public int Drawn; public bool Whole;
    public K2BakerTwo() { Under = new Baked(this); Over = new Baked(this); }
    public override void _Draw() { Drawn++; Whole = Under.Shown != null; Under.Draw(new BakeWish("sample", 4096, 3072) { Seed = 9 }); if (Drawn > 1 && !Whole) Over.Draw(new BakeWish("sample", 40 + Drawn, 20)); }
}

// A part that draws one picture.
internal sealed partial class K2BakerPart : Control
{
    public readonly Baked Ground; public BakeWish? Wish; public int Drawn;
    public K2BakerPart() { Ground = new Baked(this); }
    public override void _Draw() { Drawn++; if (Wish != null) Ground.Draw(Wish); else Ground.Ask(null); }
}
