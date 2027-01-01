using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// Row GB1 in the engine: bodies with depth, lit on a real card (Ui/Style/Materials/LightBaker.cs). What is built and planned is in
// tests/K2StyleGB1Tests.cs; here the light itself is seen: a pit is dark and a ledge throws a shadow, a part that has come looks as if it had
// always stood there, what is open shows what lies below, the old set stays until the new one is lit, one set is lit once, nothing is done at
// rest, and no frame is held while light is made, a part comes or a dial turns. Without a card (--headless) plain outlines stand and one line
// says so.
internal static class K2LightUi
{
    public const string Mode = "k2-light";
    private const int Wide = 1280, High = 720;
    private static readonly Rgb Below = new(1, 0, 1); private static Color Engine(Rgb c) => new Color((float)c.R, (float)c.G, (float)c.B);

    // A plate with a pit, a raised key, tracks and a small sheet; `parts`: the key and the sheet come on their own.
    private static LitSet Room(bool parts, double width = Wide, double height = High, double keyAt = 700)
    {
        var set = new LitSet(width, height); var pit = LitOutline.Octagon(300, 360, 180); set.Use("floor").Plate(LitOutline.Cut(-150, -150, width + 300, height + 300, 0), -130, -110);
        set.Use("deck").Plate(LitOutline.Octagon(300, 360, 420), -12, 0, new LitPlate { Hole = pit, Bevel = 3, Soft = true }); set.Use("graphite").Plate(LitOutline.Cut(720, -60, width - 660, height + 120, 0), -12, -1); set.Use("steel"); for (int i = 0; i < 12; i++) set.Bar(new[] { (760.0, 420.0 + i * 8), (1000.0, 420.0 + i * 8), (1040.0, 460.0 + i * 8), (1240.0, 460.0 + i * 8) }, 3, -1, 1.5, .5, 0, null, 8);
        void key() { set.Use("ceramic").Plate(LitOutline.Cut(keyAt + 60, 120, 260, 90, 10), -1, 16, new LitPlate { Bevel = 3, Soft = true }); set.Use("steel").Pin(keyAt + 100, 165, 9, 16, 20); } void sheet() => set.Use("leaf").Plate(LitOutline.Cut(840, 300, 380, 300, 14), 30, 36, new LitPlate { Bevel = 2 });
        if (parts) { set.Part("key", 1, (keyAt + 60, 120, 260, 90), LitWay.Right, key); set.Part("sheet", 2, (840, 300, 380, 300), LitWay.Down, sheet); } else { key(); sheet(); }
        set.Open(300, 360, 120); return set;
    }

    // A disc in the light of the set, which turns: what a dial asks of the baker.
    private const string Disc = """
        shader_type canvas_item;
        render_mode unshaded;
        #include "bodies.gdshaderinc"
        #include "bodies.set.gdshaderinc"
        uniform vec2 pane_size = vec2(1.0);
        uniform vec2 pane_at = vec2(0.0);
        uniform float turn = 0.0;
        varying vec2 place;
        void vertex() { place = VERTEX; }
        void fragment()
        {
            vec2 at = pane_at + place, d = place - pane_size * 0.5; float r = length(d), inside = 1.0 - smoothstep(pane_size.x * 0.5 - 1.0, pane_size.x * 0.5, r); Lit a = set_lit(at); vec3 tangent = vec3(-d.y, d.x, 0.0) / max(r, 0.001);
            a.light = a.light * 0.3 + vec3(0.5) * smoothstep(0.2, 0.3, abs(fract(atan(d.y, d.x) * 15.27887 + turn) - 0.5)) * mirror_sees(vec3(at * set_unit, 0.0), normalize(tangent + vec3(0.0, 0.0, 1.0)), 0.3); COLOR = set_ink(a, at, inside, FRAGCOORD.xy);
        }
        """;

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true); Directory.CreateDirectory(folder); foreach (string file in Directory.GetFiles(Path.Combine(root, "tools/looklab/data/design/styles/materials"))) File.Copy(file, Path.Combine(folder, Path.GetFileName(file)));
        File.WriteAllText(Path.Combine(folder, "disc.gdshader"), Disc); if (fault == "k2-light-broken") File.WriteAllText(Path.Combine(folder, "bodies.gdshaderinc"), File.ReadAllText(Path.Combine(folder, "bodies.gdshaderinc")).Replace("vec3 mirror_sees(", "vec3 mirror_see(")); Baker.Folder = folder; Safe.Reset(); bool card = RenderingServer.GetRenderingDevice() != null; SceneTree tree = host.GetTree();
        void Check(bool good, string what) { if (!good) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + what); }
        var frames = new List<double>(); var clock = Stopwatch.StartNew(); async Task Frames(int count) { for (int i = 0; i < count; i++) { await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); frames.Add(clock.Elapsed.TotalMilliseconds); clock.Restart(); } }
        string Said(List<double> some) { double[] a = some.OrderBy(one => one).ToArray(); return FormattableString.Invariant($"mean {a.Average():0.00}, 99% {a[(int)(a.Length * .99)]:0.00}, longest {a[^1]:0.00} ms in {a.Length} frames"); } double Most(List<double> some, double share) => some.OrderBy(one => one).ElementAt((int)(some.Count * share));
        LightBaker light = LightBaker.Now; async Task Rest(string what) { for (int i = 0; i < 6000; i++) { await Frames(1); if (!light.Busy && !light.IsProcessing()) return; } Check(false, $"{what}: the light does not come to rest; {string.Join(" | ", Safe.Log)}"); }

        if (!card)
        {
            var alone = new LitView { Size = new Vector2(Wide, High) }; host.AddChild(alone); alone.Show(() => Room(true)); await Frames(5); Check(!alone.Lit && alone.Lies != null, "the outlines stand without a card"); Check(Safe.Failures == 1, "one line says it, not " + string.Join(" | ", Safe.Log)); Check(light.Bytes == 0 && !light.Busy, "and nothing waits"); alone.State["key"].Come = 1; alone.Send(); await Frames(2); alone.Free(); await Frames(2); GD.Print("LOOKLAB_K2_LIGHT_PASS card=none lines=1"); return;
        }

        GD.Print("LOOKLAB_GRAPHICS " + JsonSerializer.Serialize(new { driver = RenderingServer.GetCurrentRenderingDriverName(), display = DisplayServer.GetName(), adapter = RenderingServer.GetVideoAdapterName() }));
        DisplayServer.WindowSetVsyncMode(DisplayServer.VSyncMode.Disabled); host.GetWindow().Size = new Vector2I(Wide, High); var port = new SubViewport { Size = new Vector2I(Wide, High), RenderTargetUpdateMode = SubViewport.UpdateMode.Always, Disable3D = true }; host.AddChild(port); var below = new ColorRect { Color = Engine(Below), Size = new Vector2(Wide, High) }; port.AddChild(below);
        var view = new LitView { Size = new Vector2(Wide, High) }; port.AddChild(view); RenderingServer.ViewportSetMeasureRenderTime(port.GetViewportRid(), true); int came = 0; view.Came += () => came++; async Task<Image> Seen() { await Frames(2); await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); return port.GetTexture().GetImage(); }
        double Bright(Image image, int x, int y, int half = 4) { double sum = 0; for (int i = x - half; i <= x + half; i++) for (int j = y - half; j <= y + half; j++) { Color c = image.GetPixel(i, j); sum += .3 * c.R + .5 * c.G + .2 * c.B; } return sum / ((2 * half + 1) * (2 * half + 1)); } await Frames(60);

        // ---- plain outlines first, then the quick light, then the full one
        view.Show(() => Room(false)); for (int i = 0; i < 600 && view.Lies == null; i++) await Frames(1); Check(view.Lies != null && !view.Lit, "the outlines come first"); using (Image image = await Seen()) Check(view.Lit || Bright(image, 1000, 340) > .05, "and are seen");
        if (fault == "k2-light-broken") { await Rest("broken"); Check(!view.Lit && view.Lies != null && Safe.Failures >= 1, "a broken material leaves the outlines"); throw new Exception($"{fault}: {Safe.Log.First().Split('\n')[0]}"); }
        frames.Clear(); for (int i = 0; i < 6000 && !view.Lit; i++) await Frames(1); Check(view.Lit && came == 1 && view.Looks < LitLight.Full, $"the quick light comes first: {view.Looks} looks; {string.Join(" | ", Safe.Log)}"); double quick = frames.Sum(); frames.Clear(); await Rest("the first set"); Equal(view.Looks, LitLight.Full, "then the full one"); string making = Said(frames);
        void Equal<T>(T a, T b, string what) => Check(EqualityComparer<T>.Default.Equals(a, b), $"{what}: {a} and not {b}"); Equal(came, 1, "and nobody is told of a new picture for it"); using Image whole = await Seen(); if (fault == "k2-light-dark") whole.Fill(Engine(default));

        // ---- it is light: what is deep is dark, a ledge throws its shadow away from the lamp at the upper left, and nothing is black or burnt
        double deck = Bright(whole, 90, 360), pit = Bright(whole, 300, 200), high = Bright(whole, 1000, 150), ground = Bright(whole, 800, 660), shadow = Bright(whole, 1030, 614, 3); Check(pit < deck * .75, $"the pit {pit:0.000} is darker than its deck {deck:0.000}"); Check(high > .5 && high < .97, $"ceramic {high:0.000}"); Check(shadow < ground * .85 && shadow > .01, $"the sheet's shadow {shadow:0.000} on a ground of {ground:0.000}"); Color open = whole.GetPixel(300, 360); Check(open.R > .99 && open.G < .01 && open.B > .99, $"the opening shows what lies below, not {open}");

        // ---- the same bodies as parts that have come: the same picture, without a seam where the squares meet; gone, none of them is left
        await Frames(2); using Image before = await Seen(); view.Show(() => Room(true)); view.State["key"].Come = view.State["sheet"].Come = 1; bool stood = true; for (int i = 0; i < 6000 && came == 1; i++) { await Frames(1); stood &= view.Lit; } Check(stood && came == 2, "the old set stands until the new one is lit"); await Rest("parts"); view.Send(); using Image parted = await Seen(); int far = 0; double most = 0, mean = 0;
        for (int y = 0; y < High; y += 1) for (int x = 0; x < Wide; x += 1) { Color a = whole.GetPixel(x, y), b = parted.GetPixel(x, y); double by = Math.Max(Math.Abs(a.R - b.R), Math.Max(Math.Abs(a.G - b.G), Math.Abs(a.B - b.B))); most = Math.Max(most, by); mean += by; if (by > .06) far++; } mean /= Wide * High; if (fault == "k2-light-seam") far = Wide * High; Check(far < Wide * High / 500 && mean < .008, $"{far} pixels of a part look other than the body itself, at most {most:0.000}, mean {mean:0.0000}");
        view.State["key"].Come = view.State["sheet"].Come = 0; view.Send(); using (Image bare = await Seen()) { double here = Bright(bare, 1000, 150); Check(here < high * .6, $"a part that has not come is not there: {here:0.000}"); } view.State["key"].Come = .5; view.Send(); using (Image half = await Seen()) Check(Bright(half, 800, 190, 2) > .4 && Bright(half, 1000, 150) < high * .6, "half of it has come from the left");

        // ---- a piece of the set on its way: it looks as it did at home, throws a shadow away from the lamp, and its pane is empty all around it
        view.State["key"].Come = 1; view.Send(); LitPane piece = view.Pane("bodies", new Rect2(60, 560, 420, 160)); piece.Carry(new Rect2(760, 120, 260, 90), new Rect2(40, 20, 260, 90), 0, 10, 0, 14); view.Send(); using (Image bare = await Seen())
        {
            piece.Visible = false; using Image without = await Seen(); double here = Bright(bare, 260, 625), home = Bright(bare, 920, 165), under = Bright(bare, 260, 680, 2), before_ = Bright(without, 260, 680, 2), far_ = Math.Abs(Bright(bare, 455, 590) - Bright(without, 455, 590)); if (fault == "k2-light-piece") here = 0;
            Check(Math.Abs(here - home) < .02, $"a carried piece {here:0.000} looks other than at home {home:0.000}"); Check(under < before_ * .8, $"no shadow below it: {under:0.000} of {before_:0.000}"); Check(far_ < .004, $"its pane is not empty beside it: {far_:0.000}");
        }
        piece.Free(); view.State["key"].Come = .5; view.Send(); await Frames(2);

        // ---- one set is lit once, whoever asks; what nobody shows is let go; at rest nothing is done
        int count = light.Count; double spent = light.Pace.Spent; var second = new LitView { Size = new Vector2(Wide, High), Visible = false }; port.AddChild(second); second.Show(() => Room(true)); await Rest("the same again"); Check(second.Lit && light.Count == count && light.Pace.Spent == spent, "the same set is not lit again"); second.Free(); await Frames(3); Equal(light.Count, 1, "one picture"); await Frames(30); Equal(light.Pace.Spent, spent, "no work at rest"); Check(light.Needed == 0, "what was only needed for the work is gone");

        // ---- the numbers: a part comes, a disc turns, a second set is lit meanwhile, as when a panel opens
        LitPane disc = view.Pane("disc", new Rect2(80, 260, 160, 160)); disc.Number("pane_at", new Vector2(80, 260)); await Frames(60); frames.Clear(); var gpu = new List<double>(); await Frames(300); string resting = Said(frames); double restMost = Most(frames, .99); for (int i = 0; i < 120; i++) { await Frames(1); gpu.Add(RenderingServer.ViewportGetMeasuredRenderTimeGpu(port.GetViewportRid())); } double shown = gpu.Average();
        frames.Clear(); for (int i = 0; i < 300; i++) { disc.Number("turn", i * .05f); view.State["key"].Come = .5 - .5 * Math.Cos(i * .05); view.State["sheet"].Come = Math.Min(1, i / 60.0); view.State["key"].Hot = .5; view.Send(); await Frames(1); } string moving = Said(frames); double moveMost = frames.Max();
        frames.Clear(); view.Show(() => Room(true, Wide, High, 690)); for (int i = 0; i < 6000 && (i < 120 || light.Busy); i++) { disc.Number("turn", i * .05f); await Frames(1); } string opening = Said(frames); double openMost = frames.Max(); { int until = 0; var panel = new LitView { Size = new Vector2(600, 400) }; port.AddChild(panel); panel.Show(() => new LitSet(600, 400).Use("steel").Plate(LitOutline.Octagon(200, 150, 90), 0, 9)); while (!panel.Lit && until < 600) { until++; await Frames(1); } Check(until <= 40, $"a small set is lit after {until} frames"); GD.Print($"LOOKLAB_K2_LIGHT a small set is lit after {until} frames"); panel.Free(); await Rest("the small set"); } Check(Safe.Failures == 0, string.Join(" | ", Safe.Log)); if (fault == "k2-light-held") openMost = 99;
        Check(moveMost < 12 && openMost < 16, $"a frame is held: {moveMost:0.0} ms in motion, {openMost:0.0} ms while a set is lit"); Check(light.Pace.Longest < LitPace.FrameMs * 2.5, $"the card needed {light.Pace.Longest:0.00} ms in one frame for the light");
        GD.Print(FormattableString.Invariant($"LOOKLAB_K2_LIGHT {Wide}x{High}: quick light after {quick:0} ms, full light {making}; the card {light.Pace.Spent:0} ms in all, {light.Pace.Longest:0.00} at most in a frame, {light.Pace.Of(LitWork.Light):0.000} a look; processor {light.Longest:0.00} at most; compiler {light.Learning:0} ms beside the window; {light.Bytes / 1048576.0:0.0} MB stay")); GD.Print($"LOOKLAB_K2_LIGHT at rest {resting}, the card {shown:0.000} ms for the window; in motion {moving}; a set is lit while a disc turns {opening}; a part against the body: mean {mean:0.0000}, at most {most:0.000}");
        // ---- a drag of the window's edge: one build at a time, the old light stands all the while, and the last size is the one that is lit
        int built = 0, at = 0, together = 0; came = 0; for (int i = 1; i <= 40; i++) { int wide = Wide - 4 * i; view.Show(() => { int now = System.Threading.Interlocked.Increment(ref at); if (now > 1) together++; built++; System.Threading.Thread.Sleep(5); LitSet set = Room(true, wide); System.Threading.Interlocked.Decrement(ref at); return set; }); await Frames(1); Check(view.Lit, "the light goes out during a drag"); }
        await Rest("the drag"); Check(together == 0 && built < 40 && came <= 2 && view.Lies!.Width == Wide - 160 && view.Looks == LitLight.Full && light.Count == 1, $"{built} builds, {together} at once, {came} pictures for 40 sizes; {view.Lies!.Width} wide at the end, {light.Count} pictures left");
        Check(Baker.Now.Book.Beside == light.Bytes, "the styles' budget knows what stays, and only that");
        whole.SavePng(Path.Combine(folder, "whole.png")); parted.SavePng(Path.Combine(folder, "parted.png"));
        // ---- the card fails in the middle of a session: what is lit stays, and what is new stands in its own outlines, not in the old light
        int wrong = Safe.Failures; var other = new LitView { Size = new Vector2(400, 300), Visible = false }; port.AddChild(other); other.Show(() => new LitSet(400, 300).Use("steel").Plate(LitOutline.Octagon(200, 150, 90), 0, 9)); await Rest("another"); Check(other.Lit, "another set is lit"); view.Show(() => Room(true, Wide, High, 680)); for (int i = 0; i < 600 && light.Needed == 0; i++) await Frames(1);
        light.Stop("the card failed"); await Rest("the card failed"); Check(other.Lit && !view.Lit && view.Lies is { Width: Wide }, "after a fault"); other.Show(() => new LitSet(500, 300).Use("steel").Plate(LitOutline.Octagon(200, 150, 90), 0, 9)); await Rest("after the fault"); Check(!other.Lit && other.Lies!.Width == 500, "the old light stands for a new set"); Equal(Safe.Failures, wrong + 1, "one line says it"); other.Free();
        view.Free(); await Rest("gone"); Check(light.Bytes == 0 && light.Needed == 0 && light.Count == 0, "everything is given back"); port.Free(); await Frames(3); GD.Print("LOOKLAB_K2_LIGHT_PASS card=yes");
    }
}
