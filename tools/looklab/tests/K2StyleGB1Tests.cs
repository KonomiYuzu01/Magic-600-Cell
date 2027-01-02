using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2's art round, row GB1: bodies with depth and their light (Chrome/Model/Style/LightSet.cs), and what the baker's book was repaired for. What
// must never happen comes first: a picture that waits for ever, a box that stays flat, a frame that is held, a hole in a body, a body that is
// seen beside its outline, a layer in another light than its ground. The graphics card's half is app/Live/K2LightUi.cs. Program.cs registers
// this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleGB1Tests() => new Action[]
    {
        GB1TheDearestMaterialIsLaidToo, GB1ABoxBakedLateIsTold, GB1TheLightSharesTheBudget, GB1NoFrameIsHeldByLight, GB1EveryLayerGetsTheSameLight, GB1ABodyIsSeenWhereItsOutlineLies, GB1ABodyHasNoHole, GB1EveryFaceHasItsWay,
        GB1AnOutlineOfAnyFormIsFilled, GB1TheLampsFillTheirPlace, GB1ALampSeesTheWholeSet, GB1AStateIsNumbersOnly, GB1TheSameSetIsLitOnce, GB1OnlySquaresThatHoldSomethingStay, GB1TooMuchIsSaid, GB1WithoutLightTheOutlinesStand, GB1ACornerHasItsSize, GB1TheLiveMaterialReads,
        GB1ABuildEndingWhenGoneQueuesNoJob, GB1TheLightHasItsOwnLimit, GB1PaneRedrawsWhenCleared, GB1CornerUploadCatchesAndWaits, GB1CloseWaitsForDeviceWork,
    }.Select(run => (run.Method.Name, run));

    private static void GB1TheDearestMaterialIsLaidToo()
    {
        // 64 x 8 pixels of it need 10 ms, five times the share of a frame: it takes its time, one such part in a frame, and is there in the end.
        var room = new S2Room(); room.Press.Ns["dear"] = 20000; room.Press.Ns["slab"] = 10; BakeHold dear = room.Hold(S2Wish("dear", 128, 64)); room.Frame(); room.Frame(); room.Frame(); int before = room.Press.Laid.Count; room.Frame(); Equal(room.Press.Laid.Count, before + 1, "one part in a frame"); Equal(room.Press.Laid[^1].Pixels, BakeBook.Least * BakeBook.Step, "and the least");
        // What is cheap beside it waits no longer than it must, and nothing else goes into a frame that is already full.
        BakeHold cheap = room.Hold(S2Wish("slab", 64, 64)); room.Rest(); Check(dear.Shown != null && cheap.Shown != null, "both are there"); Check(!room.Book.Busy, "and the press sleeps");
    }

    private static void GB1ABoxBakedLateIsTold()
    {
        var room = new S2Room(S2Big); BakeHold large = room.Hold(S2Wish(width: 1024, height: 1024)); room.Rest(); BakeHold box = room.Hold(); int late = 0; box.Late += () => late++; BakeWish key = S2Wish("edge", 80, 30);
        Check(box.Place(key) == null, "there is no room, so the box draws flat ink"); room.Rest(); Equal(late, 0, "nothing to tell yet"); large.Dispose(); room.Rest(); Equal(late, 1, "its picture is there now, so it draws again"); Check(box.Place(key) != null, "and finds it"); room.Rest(); Equal(late, 1, "once");
        // A box that had its place from the start hears nothing: that word would lay out the window again.
        BakeHold first = room.Hold(); first.Late += () => late++; Check(first.Place(S2Wish("edge", 90, 30)) != null, "a place at once"); room.Rest(); Equal(late, 1); Check(first.Shown != null, "and the picture in it");
        // Nor does one that has wished something else, or is gone.
        var other = new S2Room(S2Big); large = other.Hold(S2Wish(width: 1024, height: 1024)); other.Rest(); BakeHold gone = other.Hold(); gone.Late += () => late++; Check(gone.Place(key) == null, "no room"); gone.Dispose(); large.Dispose(); other.Rest(); Equal(late, 1);
    }

    private static void GB1TheLightSharesTheBudget()
    {
        var room = new S2Room(S2Big); room.Book.Beside = S2Big; BakeHold a = room.Hold(S2Wish(width: 256, height: 256)); for (int i = 0; i < 4; i++) { room.Press.Turn++; room.Book.Lay(room.Press.Turn); } Check(a.Shown == null && room.Book.Bytes == S2Big, "the light has all the room");
        int woke = 0; room.Book.Woke += () => woke++; room.Book.Beside = 0; Check(woke > 0 && room.Book.Busy, "room again: who waited is woken"); room.Rest(); Check(a.Shown != null, "and gets its picture"); room.Book.Beside = -5; Equal(room.Book.Beside, 0L);
    }

    private static void GB1NoFrameIsHeldByLight()
    {
        // A card four times slower than thought, and one whose clock is silent: as many steps as fit, at least one.
        foreach (double slow in new[] { .2, 1, 4 })
        {
            var pace = new LitPace(); var cost = new Dictionary<LitWork, double> { [LitWork.Bodies] = .15 * slow, [LitWork.Light] = .5 * slow, [LitWork.Develop] = .8 * slow, [LitWork.Lay] = .4 * slow }; var plan = new LitPlan(2); int frames = 0; double longest = 0;
            while (!plan.Done)
            {
                var did = new Dictionary<LitWork, int>(); double left = LitPace.FrameMs, took = 0; bool begun = false;
                while (!plan.Done && (!begun || pace.Of(plan.Now.Work) <= left)) { LitWork work = plan.Now.Work; begun = true; left -= pace.Of(work); took += cost[work]; did[work] = did.GetValueOrDefault(work) + 1; plan.Next(); }
                pace.Did(did); pace.Timed(took); if (++frames > 6) longest = Math.Max(longest, took); Check(frames < 2000, "it ends");
            }
            Check(longest <= Math.Max(LitPace.FrameMs, .8 * slow) * 1.15, $"a frame of {longest:0.00} ms on a card {slow} times as slow"); Equal(pace.Open, 0);
        }
        var silent = new LitPace(); silent.Did(new() { [LitWork.Light] = 2 }); silent.Timed(null); silent.Did(new() { [LitWork.Light] = 2 }); silent.Timed(double.NaN); Equal(silent.Of(LitWork.Light), .5); Equal(silent.Open, 0); silent.Timed(3); Equal(silent.Spent, 0.0, "a time of nothing counts for nothing");
    }

    private static void GB1EveryLayerGetsTheSameLight()
    {
        foreach (int layers in new[] { 0, 1, 2 })
        {
            var plan = new LitPlan(layers); var steps = new List<LitStep>(); double share = -1; int seen = -1; while (!plan.Done) { Check(plan.Share >= share, "the share never falls"); share = plan.Share; if (plan.Seen && seen < 0) seen = steps.Count; steps.Add(plan.Now); plan.Next(); }
            Equal(plan.Share, 1.0); Equal(steps.Count(one => one.Work == LitWork.Develop), 2 * (layers + 1)); Equal(steps.Count(one => one.Work == LitWork.Lay), 2 * layers, "what stands still is not cut into squares");
            for (int layer = 0; layer <= layers; layer++) Sequence(steps.Where(one => one.Work == LitWork.Light && one.Layer == layer).Select(one => one.Pass), Enumerable.Range(1, LitLight.First).Concat(Enumerable.Range(1, LitLight.Full)), $"layer {layer} sees each lamp once in each round");
            // The quick light of everything comes before the full light of anything.
            Check(steps.Take(seen).Where(one => one.Work == LitWork.Light).All(one => one.Pass <= LitLight.First) && steps.Take(seen).Select(one => one.Layer).Distinct().Count() == layers + 1, "the whole set is there early");
            // The bodies are drawn anew before every sixth look, at another place in the pixel, and never without need.
            int within = -1; for (int i = 0; i < steps.Count; i++) { LitStep one = steps[i]; if (one.Work == LitWork.Bodies) within = one.Pass; if (one.Work == LitWork.Light) Equal((one.Pass - 1) / LitLight.Group, within, "the look and its place in the pixel"); if (i > 0 && one.Work == LitWork.Bodies) Check(steps[i - 1].Work != LitWork.Bodies, "twice"); }
        }
    }

    private static LitSet GB1Set(double width = 1920, double height = 1080) => new(width, height);
    // Where the one eye sees a corner, in pixels of the set.
    private static (double X, double Y) GB1Seen(LitSet set, LitCorner a) { double s = LitSet.Eye.Z / (LitSet.Eye.Z - a.Z); return ((LitSet.Eye.X + (a.X - LitSet.Eye.X) * s) / set.Unit, (LitSet.Eye.Y + (a.Y - LitSet.Eye.Y) * s) / set.Unit); }
    private static double GB1Area(LitSet set, ReadOnlySpan<LitCorner> corners, Func<LitCorner, bool>? which = null)
    {
        double sum = 0; for (int i = 0; i < corners.Length; i += 3) { if (which != null && !(which(corners[i]) && which(corners[i + 1]) && which(corners[i + 2]))) continue; var (a, b, c) = (GB1Seen(set, corners[i]), GB1Seen(set, corners[i + 1]), GB1Seen(set, corners[i + 2])); sum += Math.Abs((b.X - a.X) * (c.Y - a.Y) - (b.Y - a.Y) * (c.X - a.X)) / 2; }
        return sum;
    }

    private static void GB1ABodyIsSeenWhereItsOutlineLies()
    {
        foreach (double deep in new[] { -120.0, -8, 0, 24 })
        {
            LitSet set = GB1Set().Plate(LitOutline.Cut(1500, 800, 200, 90, 8), deep - 6, deep, new LitPlate { Bevel = 2 }); var high = set.Corners(0).ToArray().Where(one => Math.Abs(one.Z / set.Unit - deep) < 1e-3).Select(one => GB1Seen(set, one)).ToArray();
            Near(high.Min(at => at.X), 1502, .01); Near(high.Max(at => at.X), 1698, .01); Near(high.Min(at => at.Y), 802, .01); Near(high.Max(at => at.Y), 888, .01);
            set = GB1Set().Bar(new[] { (100.0, 100.0), (300.0, 100.0), (360.0, 160.0) }, 4, deep - 3, deep); high = set.Corners(0).ToArray().Where(one => Math.Abs(one.Z / set.Unit - deep) < 1e-3).Select(one => GB1Seen(set, one)).ToArray(); Near(high.Min(at => at.X), 100, .01); Near(high.Min(at => at.Y), 98, .01);
        }
    }

    private static void GB1ABodyHasNoHole()
    {
        // The face and its front edge together are the outline, without a gap and nothing twice; a ring leaves its hole free.
        LitSet set = GB1Set().Plate(LitOutline.Octagon(600, 500, 100), -20, 0, new LitPlate { Bevel = 3 }); double whole = 8 * Math.Tan(Math.PI / 8) * 100 * 100; bool top(LitCorner one) => one.Z / set.Unit > -3.001; Near(GB1Area(set, set.Corners(0), top), whole, whole * .012);
        set = GB1Set().Plate(LitOutline.Octagon(600, 500, 100), -20, 0, new LitPlate { Bevel = 3, Hole = LitOutline.Octagon(600, 500, 60) }); double ring = whole * (1 - .36); Near(GB1Area(set, set.Corners(0), top), ring, ring * .02);
        set = GB1Set().Plate(LitOutline.Circle(600, 500, 40), 0, 6, new LitPlate { Bevel = 2, Soft = true, Smooth = true, Dome = 3, Turned = (600, 500) }); Near(set.Corners(0).ToArray().Max(one => one.Z) / set.Unit, 9, .01); Check(set.Corners(0).Length % 3 == 0, "whole triangles");
    }

    private static void GB1EveryFaceHasItsWay()
    {
        // The way that a corner says it looks is the one that its triangle has, or near it on a round edge; and never away from the eye on a face.
        LitSet set = GB1Set(); set.Use("steel").Plate(LitOutline.Cut(200, 200, 300, 120, 10, 0, 10, 0), -10, 4, new LitPlate { Bevel = 1.5 }); set.Plate(LitOutline.Circle(800, 400, 60), 0, 12, new LitPlate { Bevel = 4, Soft = true, Smooth = true, Dome = 2 }); set.Pin(1000, 300, 6, 0, 5); set.Bar(new[] { (100.0, 700.0), (400.0, 700.0), (460.0, 760.0) }, 6, 0, 3, 1); set.Slab(new[] { (700.0, 700.0), (900.0, 700.0), (900.0, 900.0), (800.0, 760.0), (700.0, 900.0) }, 0, 5); set.Plate(LitOutline.Octagon(1300, 500, 90), -30, -4, new LitPlate { Hole = LitOutline.Octagon(1300, 500, 50), Along = true });
        ReadOnlySpan<LitCorner> all = set.Corners(0); int looked = 0;
        for (int i = 0; i < all.Length; i += 3)
        {
            LitCorner a = all[i], b = all[i + 1], c = all[i + 2]; double ux = b.X - a.X, uy = b.Y - a.Y, uz = b.Z - a.Z, vx = c.X - a.X, vy = c.Y - a.Y, vz = c.Z - a.Z, nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx, long_ = Math.Sqrt(nx * nx + ny * ny + nz * nz); if (long_ < 1e-3) continue;
            foreach (LitCorner one in new[] { a, b, c }) { var (x, y, z) = LitCorner.Unfold(one.UpX, one.UpY); Check(Math.Abs(x * nx + y * ny + z * nz) / long_ > .93, $"corner {i}: it says {x:0.00} {y:0.00} {z:0.00}, its triangle {nx / long_:0.00} {ny / long_:0.00} {nz / long_:0.00}"); Check(z > -.001, "no body looks into the plate"); var brush = LitCorner.Unfold(one.BrushX, one.BrushY); Near(brush.X * brush.X + brush.Y * brush.Y + brush.Z * brush.Z, 1, 1e-6); } looked++;
        }
        Check(looked > 500, $"{looked} faces");
    }

    private static void GB1AnOutlineOfAnyFormIsFilled()
    {
        double area(LitPoint[] line) => Math.Abs(line.Select((a, i) => a.X * line[(i + 1) % line.Length].Y - a.Y * line[(i + 1) % line.Length].X).Sum()) / 2; double filled(LitPoint[] line) { List<int> ears = LitSet.Ears(line); double sum = 0; for (int i = 0; i < ears.Count; i += 3) { var (a, b, c) = (line[ears[i]], line[ears[i + 1]], line[ears[i + 2]]); double one = ((b.X - a.X) * (c.Y - a.Y) - (b.Y - a.Y) * (c.X - a.X)) / 2; Check(one > 0, "an ear that is turned over"); sum += one; } return sum; }
        foreach (LitPoint[] line in new[] { LitOutline.Of((0, 0), (10, 0), (10, 10), (0, 10)), LitOutline.Of((0, 0), (5, 0), (10, 0), (10, 4), (4, 4), (4, 10), (0, 10)), LitOutline.Of((0, 0), (20, 0), (20, 20), (15, 20), (15, 5), (5, 5), (5, 20), (0, 20)), LitOutline.Octagon(50, 50, 20), LitOutline.Cut(0, 0, 100, 40, 6), LitOutline.Of((0, 0), (10, 5), (20, 0), (15, 10), (20, 20), (10, 15), (0, 20), (5, 10)) }) Near(filled(line), area(line), 1e-6);
        try { LitSet.Ears(LitOutline.Of((0, 0), (0, 10), (10, 10), (10, 0))); throw new Exception("against the clock"); } catch (ArgumentException) { } try { LitSet.Ears(LitOutline.Of((0, 0), (10, 10), (10, 0), (0, 10))); throw new Exception("it crosses itself"); } catch (ArgumentException) { }
    }

    private static void GB1TheLampsFillTheirPlace()
    {
        var keys = new List<(double X, double Y, double Z)>(); var skies = new List<(double X, double Y, double Z)>(); for (int i = 1; i <= LitLight.Full; i++) { var (key, sky) = LitLight.Lamps(i); foreach (var one in new[] { key, sky }) Near(one.X * one.X + one.Y * one.Y + one.Z * one.Z, 1, 1e-9); keys.Add(key); skies.Add(sky); }
        // The large lamp stands upper left and is about seven degrees wide to each side; the sky is everywhere above, most where it is straight above.
        var middle = (X: keys.Average(one => one.X), Y: keys.Average(one => one.Y), Z: keys.Average(one => one.Z)); double long_ = Math.Sqrt(middle.X * middle.X + middle.Y * middle.Y + middle.Z * middle.Z); Check(middle.X < 0 && middle.Y < 0 && middle.Z > 0, "from the upper left"); double widest = keys.Max(one => Math.Acos((one.X * middle.X + one.Y * middle.Y + one.Z * middle.Z) / long_)) * 180 / Math.PI; Check(widest is > 5 and < 8, $"{widest:0.0} degrees"); Check(skies.Average(one => one.Z) is > .55 and < .7, "the sky is above");
        // The quick light has its lamps spread as well, and no lamp comes twice.
        Equal(keys.Distinct().Count(), LitLight.Full); Equal(skies.Distinct().Count(), LitLight.Full); Check(keys.Take(LitLight.First).Max(one => one.X) - keys.Take(LitLight.First).Min(one => one.X) > .06, "six lamps are not one");
        for (int i = 0; i < LitLight.Full / LitLight.Group; i++) { var (x, y) = LitLight.Within(i); Check(Math.Abs(x) <= .5 && Math.Abs(y) <= .5, "within the pixel"); }
    }

    private static void GB1ALampSeesTheWholeSet()
    {
        foreach (LitSet set in new[] { GB1Set(), GB1Set(600, 1100), GB1Set(2560, 1080) }) for (int i = 1; i <= LitLight.Full; i += 7) foreach (var lamp in new[] { LitLight.Lamps(i).Key, LitLight.Lamps(i).Sky })
        {
            float[] m = LitLight.View(lamp, set); double most = 0;
            foreach (double x in new[] { 0, LitSet.Wide }) foreach (double y in new[] { 0, set.Height * set.Unit }) foreach (double z in new[] { -140.0, 40 }) { double at(int row) => m[row] * x + m[4 + row] * y + m[8 + row] * z + m[12 + row]; Check(Math.Abs(at(0)) <= 1 && Math.Abs(at(1)) <= 1 && at(2) >= 0 && at(2) <= 1, $"a corner of {set.Width} x {set.Height} lies outside of lamp {i}"); most = Math.Max(most, Math.Abs(at(0))); Near(m[15], 1); }
            // Nearer to the lamp is less deep.
            double deep(double z) => m[2] * 600 + m[6] * 300 + m[10] * z + m[14]; Check(deep(20) < deep(-20) && most > .5, "the picture of depths is used well");
        }
    }

    private static void GB1AStateIsNumbersOnly()
    {
        LitSet set = GB1Set(); LitPart a = set.Part("a", 1, (10, 10, 100, 50), LitWay.Right, () => set.Use("steel").Plate(LitOutline.Cut(10, 10, 100, 50, 4), 0, 6)), b = set.Part("b", 2, (200, 10, 50, 100), LitWay.Up, () => set.Plate(LitOutline.Cut(200, 10, 50, 100, 4), 6, 12)); Equal(set.Layers, 2); Check(set.Corners(0).Length == 0 && set.Corners(1).Length > 0 && set.Corners(2).Length > 0, "each in its layer");
        var state = new LitState(); var come = new float[4 * LitSet.MostParts]; var glow = new float[4 * LitSet.MostParts]; come[2] = come[20] = 9; state["b"].Come = .4; state["b"].Lit = 2; state["b"].Hot = .5; state["nowhere"].Come = 1; string before = set.Digest(); state.Pack(set, come, glow);
        Sequence(come[..8], new[] { 0f, 0, 0, 0, .4f, (float)b.Front, 2, 1 }, "a part that nobody spoke of is not there"); Sequence(glow[4..8], new[] { .1f, .5f, 1, 0 }); Check(come[8..].All(one => one == 0) && set.Digest() == before, "no light is made for a state"); Check(!state.There("b") && !state.There("a"), "not there"); state["b"].Come = 1; Check(state.There("b"), "there");
        // The order in which a part is laid down runs from 0 to 1 on its way.
        ushort at(int layer, Func<LitCorner, double> by, bool last) => (last ? set.Corners(layer).ToArray().MaxBy(by) : set.Corners(layer).ToArray().MinBy(by)).Order; Check(at(1, one => one.X, false) < 3000 && at(1, one => one.X, true) > 62000, "to the right"); Check(at(2, one => one.Y, false) > 62000 && at(2, one => one.Y, true) < 3000, "up"); Near(a.Front, .05, 1e-9);
        LitPart c = set.Part("c", 1, (300, 300, 100, 100), LitWay.Out, () => { }, from: (300, 300)); Near(c.Order(400, 400), 1, 1e-9); Near(c.Order(300, 300), 0, 1e-9);
    }

    private static void GB1TheSameSetIsLitOnce()
    {
        LitSet make(double x = 100, string stuff = "steel", LitLamps? lamps = null, bool part = false, bool open = false) { var set = new LitSet(640, 360, lamps); void draw() => set.Use(stuff).Plate(LitOutline.Octagon(x, 100, 40), -4, 0); if (part) set.Part("p", 1, (50, 50, 100, 100), LitWay.Down, draw); else draw(); if (open) set.Open(300, 200, 50); return set; }
        string one = make().Digest(); Equal(make().Digest(), one, "the same is the same"); var others = new[] { make(101), make(stuff: "satin"), make(lamps: new LitLamps { Pool = (1, 2, 3, 4) }), make(lamps: new LitLamps { Guides = new[] { new LitGuide(1, 2, 3, 4) } }), make(lamps: new LitLamps { Hit = (1, 2, 3) }), make(part: true), make(open: true) }.Select(set => set.Digest()).Append(one).ToArray(); Equal(others.Distinct().Count(), others.Length, "whatever changes the picture changes its name");
    }

    private static void GB1OnlySquaresThatHoldSomethingStay()
    {
        var some = new HashSet<(int, int)> { (0, 0), (5, 2), (29, 16), (6, 2), (7, 7) }; var tiles = new LitTiles(1920, 1080, (x, y) => some.Contains((x, y))); Equal((tiles.Across, tiles.Down), (30, 17)); Equal(tiles.Count, 5); Check(tiles.At.ToHashSet().SetEquals(some), "each once"); var places = new HashSet<(int, int)>();
        for (int y = 0; y < tiles.Down; y++) for (int x = 0; x < tiles.Across; x++) { var lies = (tiles.Page[4 * (y * 30 + x)], tiles.Page[4 * (y * 30 + x) + 1]); if (!some.Contains((x, y))) { Equal(lies, ((byte)255, (byte)255)); continue; } Check(lies.Item1 < tiles.Wide && lies.Item2 < tiles.High && places.Add(lies), "a place of its own"); }
        for (int i = 0; i < tiles.Count; i++) { var (x, y) = tiles.At[i]; Equal(((int)tiles.Page[4 * (y * 30 + x)], (int)tiles.Page[4 * (y * 30 + x) + 1]), (i % tiles.Wide, i / tiles.Wide), "the order in which they are laid is the one that the page says"); }
        var none = new LitTiles(100, 100, (_, _) => false); Equal(none.Count, 0); Check(none.Wide == 1 && none.High == 1 && none.Page.All(one => one == 255), "an empty layer"); var all = new LitTiles(8192, 8192, (_, _) => true); Check(all.Wide <= 128 && all.High <= 128 && all.Count == 128 * 128, "the largest window fits into the page"); Check(tiles.Bytes < new LitTiles(1920, 1080, (_, _) => true).Bytes / 20, "an almost empty layer takes almost nothing");
    }

    private static void GB1TooMuchIsSaid()
    {
        void refused(Action draw, string what) { try { draw(); } catch (ArgumentException ex) { Check(ex.Message.Contains(what, StringComparison.Ordinal), ex.Message); return; } throw new Exception("taken: " + what); }
        refused(() => GB1Set(0, 10), "picture of 0"); refused(() => GB1Set(double.NaN, 10), "picture of NaN"); refused(() => GB1Set(9000, 10), "9000"); refused(() => GB1Set().Use("gold"), "gold"); refused(() => GB1Set().Part("a", 3, (0, 0, 1, 1), LitWay.Right, () => { }), "layer 1 or 2"); refused(() => GB1Set().Part("a", 1, (0, 0, 0, 1), LitWay.Right, () => { }), "no place");
        refused(() => { LitSet set = GB1Set(); for (int i = 0; i <= LitSet.MostParts; i++) set.Part("p" + i, 1, (0, 0, 1, 1), LitWay.Right, () => { }); }, "40 parts"); refused(() => { LitSet set = GB1Set(); set.Part("a", 1, (0, 0, 1, 1), LitWay.Right, () => { }); set.Part("a", 1, (0, 0, 1, 1), LitWay.Right, () => { }); }, "two parts a"); refused(() => { LitSet set = GB1Set(); set.Part("a", 1, (0, 0, 1, 1), LitWay.Right, () => set.Part("b", 1, (0, 0, 1, 1), LitWay.Right, () => { })); }, "in the part a");
        refused(() => { LitSet set = GB1Set(); for (int i = 0; i < 7; i++) set.Open(1, 1, 1); }, "6 openings"); refused(() => new LitSet(10, 10, new LitLamps { Guides = new LitGuide[9] }), "8 guide"); refused(() => GB1Set().Plate(LitOutline.Octagon(1, 1, 5), 0, 1, new LitPlate { Hole = LitOutline.Of((0, 0), (1, 0), (1, 1)) }), "as many points"); refused(() => GB1Set().Bar(new[] { (1.0, 1.0) }, 1, 0, 1), "two points"); refused(() => LitOutline.Of((0, 0), (1, 1)), "three points");
        // A part whose drawing failed does not hold the next one.
        LitSet left = GB1Set(); try { left.Part("a", 1, (0, 0, 1, 1), LitWay.Right, () => throw new InvalidOperationException()); } catch (InvalidOperationException) { } left.Part("b", 1, (0, 0, 1, 1), LitWay.Right, () => { });
    }

    private static void GB1WithoutLightTheOutlinesStand()
    {
        LitSet set = GB1Set(); set.Use("floor").Plate(LitOutline.Cut(0, 0, 100, 100, 0), -10, 0); set.Use("steel").Bar(new[] { (10.0, 10.0), (50.0, 10.0) }, 3, 0, 2); set.Part("a", 1, (10, 10, 20, 20), LitWay.Right, () => set.Use("ceramic").Plate(LitOutline.Octagon(20, 20, 10), 0, 8, new LitPlate { Hole = LitOutline.Octagon(20, 20, 5) }));
        Sequence(set.Flats.Select(one => (one.Depth, one.Layer, one.Part, one.Line, one.Hole != null)), new[] { (0.0, 0, 0, 0.0, false), (2.0, 0, 0, 3.0, false), (8.0, 1, 1, 0.0, true) }, "every body has its outline"); foreach (LitStuff one in LitStuff.Bold) Check(one.Flat.R is >= 0 and <= 1 && one.Flat.G is >= 0 and <= 1 && one.Flat.B is >= 0 and <= 1, one.Name);
        Check(LitStuff.Bold.Single(one => one.Name == "ceramic").Flat.R > LitStuff.Bold.Single(one => one.Name == "floor").Flat.R + .3, "light and dark stuffs are told apart"); Equal(LitStuff.Bold.Select(one => one.Name).Distinct().Count(), LitStuff.Bold.Count);
        // All of them are drawn in one go for what stands still and one for each part, whole and lowest first.
        var plain = set.Plain(); Sequence(plain.Select(one => one.Part), new[] { 0, 1 }, "a go for each part"); double area(LitPlain one) { double sum = 0; for (int i = 0; i < one.Triangles.Length; i += 3) { var (a, b, c) = (one.Corners[one.Triangles[i]], one.Corners[one.Triangles[i + 1]], one.Corners[one.Triangles[i + 2]]); sum += Math.Abs((b.X - a.X) * (double)(c.Y - a.Y) - (b.Y - a.Y) * (double)(c.X - a.X)) / 2; } return sum; }
        Near(area(plain[0]), 100 * 100 + 40 * 3, .01); Near(area(plain[1]), 8 * Math.Tan(Math.PI / 8) * (100 - 25), .01); Check(plain.All(one => one.Stuffs.Length == one.Corners.Length && one.Triangles.All(at => at < one.Corners.Length)), "each corner has its stuff"); Check(plain[0].Stuffs[plain[0].Triangles[0]] != plain[0].Stuffs[plain[0].Triangles[^1]], "the floor, then the track on it");
    }

    private static void GB1ACornerHasItsSize()
    {
        Equal(Marshal.SizeOf<LitCorner>(), LitCorner.Bytes); var random = new Random(600); for (int i = 0; i < 2000; i++)
        {
            double x = random.NextDouble() * 2 - 1, y = random.NextDouble() * 2 - 1, z = random.NextDouble() * 2 - 1, long_ = Math.Sqrt(x * x + y * y + z * z); if (long_ < .01) continue; var corner = new LitCorner((1, 2, 3), (x, y, z), (z, x, y), 5, 1, .5, 3, 4, 1); var up = LitCorner.Unfold(corner.UpX, corner.UpY); Check(Math.Abs(up.X - x / long_) < 1e-3 && Math.Abs(up.Y - y / long_) < 1e-3 && Math.Abs(up.Z - z / long_) < 1e-3, "a way is kept");
        }
    }

    private static void GB1TheLiveMaterialReads()
    {
        string? file(string name) => File.Exists(Path.Combine(S2Materials, name)) ? File.ReadAllText(Path.Combine(S2Materials, name)) : null; string text = BakeText.Live("bodies", file); Check(!text.Contains("#include", StringComparison.Ordinal) && text.Contains("set_ink", StringComparison.Ordinal), "it stands in one text");
        // The places that the shader has for parts, shifts and the rest are as many as the model lets through.
        int size(string name) => int.Parse(Regex.Match(text, $@"uniform vec4 {name}\[(\d+)\]").Groups[1].Value, System.Globalization.CultureInfo.InvariantCulture); Equal(size("part_come"), LitSet.MostParts); Equal(size("part_glow"), LitSet.MostParts); Equal(size("shift_box"), LitState.MostShifts); Equal(size("shift_by"), LitState.MostShifts); Equal(size("give_box"), LitState.MostGives); Equal(size("give_gone"), LitState.MostGives); Equal(size("open_at"), LitSet.MostOpenings);
        Refuse(() => BakeText.Live("none", file), "there is no material none"); Refuse(() => BakeText.Live("../bodies", file), "no name of a material"); Refuse(() => BakeText.Live("x", name => name == "x.gdshader" ? "shader_type spatial;" : null), "no canvas_item");
    }

    private static string GB1Method(string text, string header)
    {
        int start = text.IndexOf(header, StringComparison.Ordinal); Check(start >= 0, "missing " + header);
        int open = text.IndexOf('{', start), depth = 0;
        for (int i = open; i < text.Length; i++) { if (text[i] == '{') depth++; else if (text[i] == '}' && --depth == 0) return text[open..(i + 1)]; }
        throw new Exception("unclosed " + header);
    }

    private static void GB1ABuildEndingWhenGoneQueuesNoJob()
    {
        // LightBaker depends on Godot, so verify Start's completion and fault callbacks directly from source.
        string start = GB1Method(Repo("tools/looklab/app/Chrome/Ui/Style/Materials/LightBaker.cs"), "private void Start(LitHold hold)");
        int done = start.IndexOf("waiting--; hold.Building = false;", StringComparison.Ordinal); Check(done >= 0, "Start completion missing waiting--");
        string after = start[done..]; int gone = after.IndexOf("if (Gone != null)", StringComparison.Ordinal), turn = after.IndexOf("if (hold.Turn != turn)", StringComparison.Ordinal), addJob = after.IndexOf("jobs.Add(picture)", StringComparison.Ordinal);
        Check(gone > 0 && gone < turn && gone < addJob, "completion callback must check Gone != null before checking hold.Turn or queuing a job");
        string branch = GB1Method(after[gone..], "if (Gone != null)");
        Check(branch.Contains("hold.Lay(", StringComparison.Ordinal) && branch.Contains("hold.Tell();", StringComparison.Ordinal) && branch.Contains("return;", StringComparison.Ordinal) && !branch.Contains("jobs.Add", StringComparison.Ordinal) && !branch.Contains("Start(hold)", StringComparison.Ordinal), "Gone branch must lay, tell, and return without queuing or restarting");
        int caught = start.IndexOf("catch (Exception ex)", StringComparison.Ordinal); Check(caught >= 0, "Start missing catch callback");
        string catchBody = GB1Method(start[caught..], "came.Enqueue(() =>");
        int catchGone = catchBody.IndexOf("Gone != null", StringComparison.Ordinal), catchStart = catchBody.IndexOf("Start(hold);", StringComparison.Ordinal);
        Check(catchGone >= 0 && catchGone < catchStart, "catch callback must check Gone != null before restarting Start(hold)");
    }

    private sealed record GB1Pic(string Name, long Bytes, bool Seen, long Touched);

    private static void GB1TheLightHasItsOwnLimit()
    {
        // Cap sits inside the style's 96 MB budget (BakeBook.Full) with room left for BakeBook's pictures and graphite-bold's 67 MB.
        Check(LitBudget.Full > 67L << 20 && LitBudget.Full < BakeBook.Full, $"LitBudget.Full={LitBudget.Full}");
        var a = new GB1Pic("a", 30L << 20, false, 1); var b = new GB1Pic("b", 30L << 20, false, 2); var c = new GB1Pic("c", 20L << 20, true, 0); var d = new GB1Pic("d", 0, false, 0);
        // Under limit: nothing evicted.
        Equal(LitBudget.Evict(new[] { a, b }, one => one.Bytes, one => one.Seen, one => one.Touched).Count, 0, "under cap");
        // Over limit: oldest unseen picture goes first (never seen, never 0-byte, never keep); stops once total <= cap.
        Sequence(LitBudget.Evict(new[] { c, d, b, a }, one => one.Bytes, one => one.Seen, one => one.Touched).Select(one => one.Name), new[] { "a" }, "oldest unseen");
        Sequence(LitBudget.Evict(new[] { c, d, b, a }, one => one.Bytes, one => one.Seen, one => one.Touched, a).Select(one => one.Name), new[] { "b" }, "keep skipped");
        // Only seen pictures over cap: none evicted.
        var s1 = new GB1Pic("s1", 50L << 20, true, 1); var s2 = new GB1Pic("s2", 50L << 20, true, 2);
        Equal(LitBudget.Evict(new[] { s1, s2 }, one => one.Bytes, one => one.Seen, one => one.Touched).Count, 0, "seen never evicted");
        // LightBaker wires LitBudget.Evict into Count_, calls Count_(this) from Put, and passes IsVisibleInTree to LitHold.
        string light = Repo("tools/looklab/app/Chrome/Ui/Style/Materials/LightBaker.cs");
        string count = GB1Method(light, "internal void Count_(LitPicture? keep)");
        Check(count.Contains("LitBudget.Evict(", StringComparison.Ordinal) && count.Contains("Baker.Now.Book.Beside = Bytes;", StringComparison.Ordinal) && count.Contains("one.Free(this);", StringComparison.Ordinal) && count.Contains("user.Tell();", StringComparison.Ordinal), "Count_ must evict via LitBudget, free pictures, tell users, and update Beside");
        string put = GB1Method(light, "public Rid Put(");
        Check(put.Contains("baker.Count_(this);", StringComparison.Ordinal), "LitPicture.Put must enforce the cap");
        Check(light.Contains("IsVisibleInTree()", StringComparison.Ordinal) && light.Contains("baker.Seen(hold)", StringComparison.Ordinal), "LitView must report visibility to LightBaker");
    }

    private static void GB1PaneRedrawsWhenCleared()
    {
        // LitPane depends on Godot, so verify Fill(null) and LitPane._Draw directly from source.
        string light = Repo("tools/looklab/app/Chrome/Ui/Style/Materials/LightBaker.cs");
        string pane = light[light.IndexOf("public sealed partial class LitPane", StringComparison.Ordinal)..];
        string fill = GB1Method(pane, "internal void Fill(LitPicture? other)");
        int guard = fill.IndexOf("if (picture == null || material == null)", StringComparison.Ordinal); Check(guard >= 0, "Fill missing null guard");
        int end = fill.IndexOf("return;", guard, StringComparison.Ordinal); Check(end > guard, "Fill null guard missing return");
        Check(fill[guard..end].Contains("QueueRedraw();", StringComparison.Ordinal), "Fill(null) must call QueueRedraw() before returning so extra panes drop freed textures");
        string draw = GB1Method(pane, "public override void _Draw()");
        Check(draw.Contains("if (material == null || picture == null) return;", StringComparison.Ordinal), "LitPane._Draw must skip drawing when picture is null");
    }

    private static void GB1CornerUploadCatchesAndWaits()
    {
        // LitPicture.Load depends on Godot, so verify waiting tracking, buffer check, and exception handling directly from source.
        string light = Repo("tools/looklab/app/Chrome/Ui/Style/Materials/LightBaker.cs");
        string load = GB1Method(light, "public void Load(RenderingDevice card, LightBaker baker)");
        int task = load.IndexOf("Task.Run(", StringComparison.Ordinal); Check(task >= 0, "Load missing Task.Run");
        int wait = load.IndexOf("baker.Wait();", StringComparison.Ordinal); Check(wait >= 0 && wait < task, "Load must increment waiting before Task.Run");
        Check(load.Contains("try", StringComparison.Ordinal) && load.Contains("catch (Exception ex)", StringComparison.Ordinal), "Load must catch exceptions on its background thread");
        Check(load.Contains("!buffer.IsValid", StringComparison.Ordinal), "Load must check buffer.IsValid before installing corners");
        int caught = load.IndexOf("catch (Exception ex)", load.IndexOf("Task.Run(", StringComparison.Ordinal), StringComparison.Ordinal); Check(caught >= 0, "Load missing background catch");
        // Find the last catch block (the Task.Run catch).
        int lastCatch = load.LastIndexOf("catch (Exception ex)", StringComparison.Ordinal);
        string catchBody = GB1Method(load[lastCatch..], "baker.Later(() =>");
        Check(catchBody.Contains("baker.Done();", StringComparison.Ordinal), "Load catch must decrement waiting");
        Check(catchBody.Contains("baker.Stop(", StringComparison.Ordinal), "Load catch must stop the baker cleanly");
        int firstLater = load.IndexOf("baker.Later(() =>", task, StringComparison.Ordinal); Check(firstLater >= 0, "Load missing completion callback");
        string doneBody = GB1Method(load[firstLater..], "baker.Later(() =>");
        Check(doneBody.Contains("baker.Done();", StringComparison.Ordinal), "Load completion must decrement waiting");
        Check(doneBody.Contains("catch (Exception ex)", StringComparison.Ordinal) && doneBody.Contains("baker.Stop(", StringComparison.Ordinal), "Load completion must catch LitMachine.Corners errors and stop the baker");
        Check(catchBody.Contains("!baker.Closed", StringComparison.Ordinal), "Load catch must skip Stop when already closed");
        string waitMethod = GB1Method(light, "internal void Wait()");
        Check(waitMethod.Contains("waiting++;", StringComparison.Ordinal) && waitMethod.Contains("Rise();", StringComparison.Ordinal), "Wait must increment waiting and wake the baker");
        int doneAt = light.IndexOf("internal void Done()", StringComparison.Ordinal); Check(doneAt >= 0, "missing Done()");
        int doneEnd = light.IndexOfAny(new[] { ';', '}' }, doneAt); Check(doneEnd > doneAt && light[doneAt..(doneEnd + 1)].Contains("waiting--;", StringComparison.Ordinal), "Done must decrement waiting");
    }

    private static void GB1CloseWaitsForDeviceWork()
    {
        // LightBaker depends on Godot, so verify Close waits for making and all tracked background tasks and drains came.
        string light = Repo("tools/looklab/app/Chrome/Ui/Style/Materials/LightBaker.cs");
        string close = GB1Method(light, "private void Close()");
        int setClosed = close.IndexOf("closed = true;", StringComparison.Ordinal), sleep = close.IndexOf("Sleep();", StringComparison.Ordinal);
        int waitAll = close.IndexOf("Task.WaitAll(all, 10000)", StringComparison.Ordinal), leaves = close.IndexOf("if (!rests)", StringComparison.Ordinal);
        int freePics = close.IndexOf("one.Free(this);", StringComparison.Ordinal), drainCame = close.IndexOf("came.TryDequeue(", StringComparison.Ordinal);
        int freeRoom = close.IndexOf("room.Free();", StringComparison.Ordinal), freeMachine = close.IndexOf("machine.Free();", StringComparison.Ordinal), drainBin = close.IndexOf("bin.TryDequeue(", StringComparison.Ordinal);
        Check(setClosed > 0 && sleep > setClosed && waitAll > sleep && close.Contains("running.Append(making)", StringComparison.Ordinal), "Close must set closed and sleep first, then wait for making and all tracked tasks");
        Check(leaves > waitAll && freePics > leaves && drainCame > freePics && freeRoom > drainCame && freeMachine > drainCame && drainBin > freeMachine, "Close must free pictures, drain came, free room and machine, and drain bin in order");
        string start = GB1Method(light, "private void Start(LitHold hold)");
        Check(start.Contains("Track(Task.Run(", StringComparison.Ordinal), "Start must track its background build task");
        string load = GB1Method(light, "public void Load(RenderingDevice card, LightBaker baker)");
        Check(load.Contains("baker.Track(Task.Run(", StringComparison.Ordinal), "Load must track its corner upload task");
        Check(load.Contains("if (gone || baker.Closed)", StringComparison.Ordinal), "Load must skip VertexBufferCreate when already gone or closed");
        string process = GB1Method(light, "public override void _Process(double delta)");
        Check(process.Contains("running.RemoveAll(", StringComparison.Ordinal), "_Process must prune completed tasks from running");
        Check(light.Contains("volatile bool closed", StringComparison.Ordinal) && light.Contains("volatile bool gone", StringComparison.Ordinal), "closed and gone must be volatile for background threads");
    }
}
