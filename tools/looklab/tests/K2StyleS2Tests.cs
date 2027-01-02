using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2's art round, row S2: the baker's book (Chrome/Model/Style/BakeBook.cs). What must never happen comes first: a picture baked twice, a
// picture on screen that goes, an empty place, a frame that is held, a fault that stops the window. The graphics card's half is
// app/Live/K2BakerUi.cs. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleS2Tests() => new Action[]
    {
        S2OnePictureForAllWhoAskTheSame, S2AnotherSizeOrStateFreesTheOldOne, S2TheOldPictureStandsUntilTheNewOne, S2AWishGivenUpIsNeverLaid, S2TheBudgetHolds,
        S2WhatIsOnScreenNeverGoes, S2WhatWasLetGoComesBack, S2NoFrameIsHeld, S2EveryPixelIsLaidOnce, S2WhoIsSeenComesFirst, S2NineSlicesKeepTheirEdges, S2EveryInputTellsPicturesApart,
        S2AMaterialThatCannotBeAPictureIsRefused, S2TheSharedPiecesRead, S2AFaultGivesTheFlatInkAndOneLine, S2APartThatFailsStopsNobody, S2AtRestThereIsNoWork, S2ABoxHasItsPlaceAtOnce, S2MaterialsAreReadAhead, S2RoomIsMadeInTheMiddleOfWork,
        S2BakedOnRedrawsVisibleBeforeSweep, S2BakedBoxRedrawsOnlyUsersAndKeepsSeen,
    }.Select(run => (run.Method.Name, run));

    // A press without a graphics card: it writes down what it is asked, and each material has a cost of its own.
    private sealed class S2Press : IBakePress
    {
        public readonly List<string> Calls = new(); public readonly List<BakePiece> Laid = new(); public readonly HashSet<BakePicture> Open = new();
        public readonly Dictionary<string, double> Ns = new(); public readonly HashSet<string> Broken = new();
        // The card's time of each go, and how many parts the processor manages in one frame.
        public readonly Queue<(int Turn, double? Ms)> Clock = new(); public double Ms; public int Turn, MostPieces = int.MaxValue, Pieces; public bool NoClock, Lost;
        private double go; private bool begun; private readonly Dictionary<BakePicture, int[,]> counted = new();
        public long Own { get; set; }
        public string? Gone => Lost ? "no graphics device" : null;
        public string? Learn(string shader) { Calls.Add("learn " + shader); return Broken.Contains(shader) ? shader + " does not compile" : null; }
        public string? Make(BakePicture picture) { Calls.Add("make"); Check(Open.Add(picture), "made twice"); counted[picture] = new int[picture.Width, picture.Height]; return null; }
        public void Begin() { Check(!begun, "begun twice"); begun = true; go = 0; }
        public bool Lay(in BakePiece piece)
        {
            Check(begun, "drawn outside a go"); if (Pieces >= MostPieces) return false;
            Check(Open.Contains(piece.Picture), "a part of a picture without a place"); Check(piece.X % BakeBook.Step == 0 && piece.Y % BakeBook.Step == 0, "a part off the grid, which changes what a shader sees between two pixels"); Check(piece.Width <= BakeBook.Tile && piece.Height <= BakeBook.Tile, "a part larger than the press");
            int[,] count = counted[piece.Picture]; for (int x = piece.X; x < piece.X + piece.Width; x++) for (int y = piece.Y; y < piece.Y + piece.Height; y++) count[x, y]++;
            Pieces++; Laid.Add(piece); go += piece.Pixels * Ns.GetValueOrDefault(piece.Picture.Wish.Shader, 1) / 1e6; return true;
        }
        public void End() { Check(begun, "ended twice"); begun = false; Ms += go; Clock.Enqueue((Turn, NoClock ? null : go)); }
        public void Whole(BakePicture picture) { Check(Whole1(picture), "a pixel is missing or was laid twice"); Calls.Add("whole"); }
        public void Free(BakePicture picture) { Calls.Add("free"); Check(Open.Remove(picture), "freed without a place"); }
        public bool Whole1(BakePicture picture) => counted[picture].Cast<int>().All(count => count == 1);
    }

    private sealed class S2Room
    {
        public readonly S2Press Press = new(); public readonly BakeBook Book; public readonly List<string> Told = new(); public readonly List<double> Frames = new();
        public S2Room(long budget = BakeBook.Full) { Book = new BakeBook(Press, Told.Add) { Budget = budget }; }
        // One frame of the window, as Baker.cs runs it: the card's times come two frames later.
        public void Frame()
        {
            Press.Turn++; Press.Ms = 0; Press.Pieces = 0; while (Press.Clock.TryPeek(out var one) && one.Turn <= Press.Turn - 2) Book.Timed(Press.Clock.Dequeue().Ms);
            // A second call in the same frame gets no second share.
            Book.Lay(Press.Turn); Book.Lay(Press.Turn); Frames.Add(Press.Ms);
            Check(Book.Bytes <= Book.Budget && Book.Bytes == Press.Open.Sum(open => open.Bytes), $"{Book.Bytes} bytes with a budget of {Book.Budget}");
        }
        public void Rest(int most = 400) { int from = Press.Turn; while (Book.Busy) { Frame(); Check(Press.Turn - from <= most, $"no rest after {most} frames"); } }
        public BakeHold Hold(BakeWish? wish = null, Func<bool>? seen = null) { BakeHold hold = Book.Hold(seen); if (wish != null) hold.Ask(wish); return hold; }
    }

    private static BakeWish S2Wish(string shader = "slab", int width = 200, int height = 120) => new(shader, width, height) { Flat = new Rgb(.2, .3, .4) };

    private static void S2OnePictureForAllWhoAskTheSame()
    {
        var room = new S2Room(); BakeHold a = room.Hold(S2Wish().With("radius", 4).With("ink", 1, .5, 0, 1)), b = room.Hold(S2Wish().With("ink", 1, .5, 0, 1).With("radius", 4));
        room.Rest(); Check(a.Shown != null && ReferenceEquals(a.Shown, b.Shown) && room.Book.Baked == 1, "two who ask the same have one picture");
        BakeHold c = room.Hold(S2Wish().With("radius", 4).With("ink", 1, .5, 0, 1)); Check(c.Shown != null && !room.Book.Busy, "a third has it at once");
        c.Ask(S2Wish().With("radius", 4).With("ink", 1, .5, 0, 1)); room.Rest(); Equal(room.Book.Baked, 1, "asking again bakes nothing");
        a.Dispose(); b.Dispose(); Equal(room.Book.Count, 1, "the last user keeps it"); Check(c.Shown != null, "and sees it");
        c.Dispose(); c.Dispose(); Equal(room.Book.Count, 0); Equal(room.Book.Bytes, 0L); Equal(room.Press.Open.Count, 0, "nothing is left on the card");
    }

    private static void S2AnotherSizeOrStateFreesTheOldOne()
    {
        var room = new S2Room(); BakeHold a = room.Hold(S2Wish()), b = room.Hold(S2Wish()); room.Rest(); BakePicture first = a.Shown!;
        a.Ask(S2Wish(width: 300)); room.Rest(); Check(room.Press.Open.Contains(first) && ReferenceEquals(b.Shown, first), "the old size stays while another uses it"); Equal(room.Book.Count, 2);
        b.Ask(S2Wish() with { State = PartStates.Pressed }); Check(room.Press.Open.Contains(first), "it stands in until the pressed one is there");
        room.Rest(); Check(!room.Press.Open.Contains(first), "its last user has gone, so it is freed"); Equal(room.Book.Count, 2); Equal(room.Book.Baked, 3);
        b.Ask(S2Wish(width: 300)); Check(ReferenceEquals(a.Shown, b.Shown), "a picture that stands is there at once"); Equal(room.Book.Count, 1);
        a.Ask(null); b.Ask(S2Wish(width: 0)); Equal(room.Book.Count, 0, "a part without a size has no picture");
    }

    private static void S2TheOldPictureStandsUntilTheNewOne()
    {
        var room = new S2Room(); room.Press.Ns["slab"] = 20; BakeHold a = room.Hold(); int told = 0; a.Changed += () => told++;
        Check(a.Shown == null, "nothing yet: the flat ink stands"); a.Ask(S2Wish(width: 900, height: 600)); room.Rest(); BakePicture old = a.Shown!; Check(told == 1 && room.Press.Whole1(old), "whole when it is shown");
        a.Ask(S2Wish(width: 1000, height: 600));
        int frames = 0; while (a.Shown is not { Width: 1000 }) { Check(ReferenceEquals(a.Shown, old) && room.Press.Open.Contains(old), "the old one stands while the new one is laid"); room.Frame(); frames++; } Check(frames > 2, "that took several frames"); room.Rest();
        Check(a.Shown is { Width: 1000 } && room.Press.Whole1(a.Shown) && told == 2 && !room.Press.Open.Contains(old), "then the new one, and the part is told once");
        // Two changes at once: the picture that stands goes on standing, not the one that never was there.
        BakePicture now = a.Shown!; a.Ask(S2Wish(width: 1100, height: 600)); room.Frame(); a.Ask(S2Wish(width: 1200, height: 600)); Check(ReferenceEquals(a.Shown, now), "over two changes too");
        a.Ask(S2Wish(width: 1000, height: 600)); int baked = room.Book.Baked; room.Rest(); Check(ReferenceEquals(a.Shown, now) && room.Book.Baked == baked, "back to what stands: nothing to do"); Equal(room.Book.Count, 1);
    }

    private static void S2AWishGivenUpIsNeverLaid()
    {
        var room = new S2Room(); BakeHold a = room.Hold(S2Wish()); room.Rest(); int laid = room.Press.Laid.Count;
        for (int width = 201; width < 260; width++) a.Ask(S2Wish(width: width));
        Equal(room.Book.Count, 2, "a drag leaves one old and one new"); room.Rest(); Equal(room.Press.Laid.Skip(laid).Select(one => one.Picture).Distinct().Count(), 1, "only the last size is laid"); Equal(room.Book.Count, 1);
        a.Ask(S2Wish(width: 900, height: 900)); room.Frame(); room.Frame(); a.Dispose(); room.Rest(); Equal(room.Press.Open.Count, 0, "a picture given up while it is laid is gone too");
    }

    private static readonly long S2Big = BakeBook.BytesOf(1024, 1024);

    private static void S2TheBudgetHolds()
    {
        // Room for three large pictures. Four parts, of which one is hidden after the other.
        var room = new S2Room(3 * S2Big); var hidden = new HashSet<int>(); var parts = new List<BakeHold>();
        for (int i = 0; i < 3; i++) { int me = i; parts.Add(room.Hold(S2Wish(width: 1024, height: 1024) with { Seed = i }, () => !hidden.Contains(me))); room.Rest(); }
        parts[0].Touch(); hidden.UnionWith(new[] { 0, 1 }); BakePicture one = parts[1].Shown!;
        parts.Add(room.Hold(S2Wish(width: 1024, height: 1024) with { Seed = 3 })); room.Rest();
        Check(parts[3].Shown != null && parts[1].Shown == null && !room.Press.Open.Contains(one), "of the hidden ones the one that was not drawn for longest goes first"); Check(parts[0].Shown != null && parts[2].Shown != null, "and no more than is needed");
        Equal(room.Told.Count, 0, "that is no fault");
        // A hidden part that wishes drives nobody out.
        BakeHold late = room.Hold(S2Wish(width: 1024, height: 1024) with { Seed = 4 }, () => false); room.Rest(); Check(late.Shown == null && parts[0].Shown != null, "a hidden part waits for room");
    }

    private static void S2WhatIsOnScreenNeverGoes()
    {
        var room = new S2Room(3 * S2Big); BakeHold[] parts = Enumerable.Range(0, 3).Select(i => room.Hold(S2Wish(width: 1024, height: 1024) with { Seed = i })).ToArray(); room.Rest();
        BakePicture[] shown = parts.Select(part => part.Shown!).ToArray(); BakeHold more = room.Hold(S2Wish(width: 1024, height: 1024) with { Seed = 9 }); room.Rest();
        Check(more.Shown == null && parts.Select(part => part.Shown!).SequenceEqual(shown) && shown.All(room.Press.Open.Contains), "what is on screen stays, the new one keeps its flat ink"); Equal(room.Told.Count, 1, "and the developer is told once");
        BakeHold small = room.Hold(S2Wish(width: 64, height: 64)); for (int i = 0; i < 30; i++) room.Frame(); Equal(room.Told.Count, 1, "not in every frame");
        // A new size of a picture that fills the budget: the old one stands only for the new one, so it makes room and the flat ink stands between them.
        parts[0].Ask(S2Wish(width: 1000, height: 1024)); more.Dispose(); room.Rest(); Check(parts[0].Shown is { Width: 1000 } && !room.Press.Open.Contains(shown[0]), "a new size finds its way through a full budget");
        Check(shown.Skip(1).All(room.Press.Open.Contains), "and costs nobody else a picture"); small.Dispose();
        // The waiting one gets its room as soon as somebody leaves.
        BakeHold wait = room.Hold(S2Wish(width: 1024, height: 1024) with { Seed = 10 }); room.Rest(); Check(wait.Shown == null, "full again"); parts[2].Dispose(); room.Rest(); Check(wait.Shown != null, "room came free");
    }

    private static void S2WhatWasLetGoComesBack()
    {
        var room = new S2Room(2 * S2Big); bool seen = true; BakeHold a = room.Hold(S2Wish(width: 1024, height: 1024), () => seen), b = room.Hold(S2Wish(width: 1024, height: 1024) with { Seed = 1 }); room.Rest();
        seen = false; BakeHold c = room.Hold(S2Wish(width: 1024, height: 1024) with { Seed = 2 }); room.Rest(); Check(a.Shown == null && c.Shown != null, "the hidden one made room");
        seen = true; c.Dispose(); a.Touch(); Check(room.Book.Busy, "it is drawn again, so it is wished again"); room.Rest(); Check(a.Shown != null && b.Shown != null, "and is back");
    }

    private static void S2NoFrameIsHeld()
    {
        // From a picture that costs next to nothing to one of two hundred looks at the noise for each pixel.
        foreach (double ns in new[] { .05, 1, 8, 40, 200, 500 })
        {
            var room = new S2Room(); room.Press.Ns["slab"] = ns; BakeHold a = room.Hold(S2Wish(width: 900, height: 600)); room.Rest(3000); Check(a.Shown != null && room.Press.Whole1(a.Shown), "whole at " + ns);
            double worst = room.Frames.Max(); Check(worst <= BakePace.FrameMs * 1.25, $"{ns} ns a pixel: a frame of {worst:0.00} ms");
            // Once its cost is known, the time of a frame is used.
            if (ns >= 8) { a.Ask(S2Wish(width: 901, height: 600)); int from = room.Frames.Count; room.Rest(3000); double mean = room.Frames.Skip(from).Where(ms => ms > 0).SkipLast(1).DefaultIfEmpty(BakePace.FrameMs).Average(); Check(mean > BakePace.FrameMs * .4, $"{ns} ns a pixel: only {mean:0.00} ms of a frame are used"); }
        }
        // A new and heavy material beside known light ones, and a cost that rises.
        var both = new S2Room(); both.Press.Ns["light"] = 1; both.Press.Ns["heavy"] = 400; BakeHold light = both.Hold(S2Wish("light", 900, 600)); both.Rest();
        light.Ask(S2Wish("light", 901, 600)); BakeHold heavy = both.Hold(S2Wish("heavy", 300, 300)); both.Rest(3000); Check(light.Shown != null && heavy.Shown != null, "both are there"); Check(both.Frames.Max() <= BakePace.FrameMs * 1.25, $"a frame of {both.Frames.Max():0.00} ms");
        // Never two new materials in one frame: each takes a compiler's time.
        var many = new S2Room(); for (int i = 0; i < 6; i++) many.Hold(S2Wish("m" + i, 40, 40)); int learnt = 0;
        while (many.Book.Busy) { many.Frame(); int all = many.Press.Calls.Count(call => call.StartsWith("learn ", StringComparison.Ordinal)); Check(all - learnt <= 1, "two materials were read in one frame"); learnt = all; }
        Equal(learnt, 6, "each is read once");
        // Without a clock of the card it goes on with careful steps.
        var blind = new S2Room(); blind.Press.NoClock = true; BakeHold slow = blind.Hold(S2Wish(width: 900, height: 600)); blind.Rest(200); Check(slow.Shown != null, "no clock, and it ends");
        // Many small ones: the processor has its share too, and nothing is lost when the press says that the frame is full.
        var small = new S2Room(); small.Press.MostPieces = 7; BakeHold[] sixty = Enumerable.Range(0, 60).Select(i => small.Hold(S2Wish(width: 96, height: 32) with { Seed = i })).ToArray(); small.Rest(); Check(sixty.All(one => one.Shown != null && small.Press.Whole1(one.Shown)), "sixty in steps of seven");
        // A material whose first part was cheaper than the rest: once the card has said so, a frame keeps to its share again.
        var late = new S2Room(); late.Press.Ns["slab"] = 1; BakeHold cheap = late.Hold(S2Wish(width: 64, height: 64)); late.Rest(); late.Press.Ns["slab"] = 10; BakeHold first = late.Hold(S2Wish(width: 1024, height: 1024)); late.Rest(); int spoken = late.Frames.Count;
        BakeHold second = late.Hold(S2Wish(width: 1000, height: 1024)); late.Rest(); Check(second.Shown != null && late.Frames.Skip(spoken).Max() <= BakePace.FrameMs * 1.01, $"a frame of {late.Frames.Skip(spoken).Max():0.00} ms after the card has spoken");
    }

    private static void S2EveryPixelIsLaidOnce()
    {
        foreach (var (width, height) in new[] { (1, 1), (7, 5), (256, 8), (257, 9), (900, 600), (1920, 1080), (1025, 1025), (3000, 20), (20, 3000) })
            foreach (double ns in new[] { .1, 30, 300 })
            {
                var room = new S2Room(); room.Press.Ns["slab"] = ns; BakeHold a = room.Hold(S2Wish(width: width, height: height)), b = room.Hold(S2Wish(width: height, height: width) with { Seed = 1 }); room.Rest(9000);
                Check(room.Press.Whole1(a.Shown!) && room.Press.Whole1(b.Shown!), $"{width} x {height} at {ns}: a pixel is missing or was laid twice");
            }
    }

    private static void S2WhoIsSeenComesFirst()
    {
        var room = new S2Room(); room.Press.Ns["slab"] = 50; BakeHold hidden = room.Hold(S2Wish(width: 400, height: 400), () => false), seen = room.Hold(S2Wish(width: 400, height: 400) with { Seed = 1 });
        while (seen.Shown == null) { Check(hidden.Shown == null, "the hidden part was served first"); room.Frame(); } room.Rest(); Check(hidden.Shown != null, "then the hidden one, so that it is ready when it opens");
    }

    private static void S2NineSlicesKeepTheirEdges()
    {
        BakeWish key(int width, int height, double scale = 1) => S2Wish("edge", width, height) with { Nine = new BakeEdges(6, 7, 8, 9), Scale = scale };
        var room = new S2Room(); BakeHold[] all = new[] { (80, 30), (300, 30), (1200, 700), (31, 33) }.Select(size => room.Hold(key(size.Item1, size.Item2))).ToArray(); room.Rest();
        Equal(room.Book.Baked, 1, "one picture for every size of a key"); BakePicture one = all[0].Shown!; Equal(one.Edges, new BakeEdges(6, 7, 8, 9)); Check(one.Width == 6 + 8 + BakeWish.Middle && one.Height == 7 + 9 + BakeWish.Middle, "edges and a middle that can be drawn out");
        BakeHold large = room.Hold(key(80, 30, 1.5)); room.Rest(); Equal(large.Shown!.Edges, new BakeEdges(9, 11, 12, 14), "at text size 1.5 the edges are half as wide again, in whole pixels"); Equal(room.Book.Count, 2);
        // A place that is smaller than its two edges has a picture of its own: nothing is squeezed.
        BakeHold tiny = room.Hold(key(12, 30)); room.Rest(); Check(tiny.Shown!.Width == 12 && tiny.Shown.Height == one.Height, "as narrow as its place"); Equal(tiny.Shown.Edges, new BakeEdges(0, 7, 0, 9), "nothing is drawn out across it");
        Equal(new BakeWish("edge", 20.2, 9.99).Width, 21, "a broken size is rounded up"); Equal(new BakeWish("edge", 20.00001, 10).Width, 20, "but not for the dust of a float");
        // A grain that repeats: the middle is as long as the tile.
        BakePicture tiled = room.Hold(key(300, 200) with { Tiled = true }).Now!; Equal(tiled.Width, 6 + 8 + BakeWish.Tile); Check(tiled.Key != one.Key, "it is another picture");
    }

    private static void S2EveryInputTellsPicturesApart()
    {
        BakeWish basis = S2Wish().With("radius", 4).With("marks", 1, 2, 3, 4, 5); var table = new BakeTable(2, 1, new float[] { 1, 2, 3, 4, 5, 6, 7, 8 });
        BakeWish[] others =
        {
            S2Wish("other").With("radius", 4).With("marks", 1, 2, 3, 4, 5), S2Wish(width: 201).With("radius", 4).With("marks", 1, 2, 3, 4, 5), S2Wish(height: 121).With("radius", 4).With("marks", 1, 2, 3, 4, 5), basis with { State = PartStates.Hover },
            basis with { State = PartStates.Hover | PartStates.Focus }, basis with { Scale = 1.5 }, basis with { Seed = 1 }, basis.With("radius", 4.000001), basis.With("marks", 1, 2, 3, 45), basis.With("more", 0), basis.With("marks", 12, 3, 4, 5), basis.With("ways", table),
            basis.With("ways", new BakeTable(1, 2, new float[] { 1, 2, 3, 4, 5, 6, 7, 8 })), basis.With("ways", new BakeTable(2, 1, new float[] { 1, 2, 3, 4, 5, 6, 7, 9 })), basis with { Nine = new BakeEdges(1, 1, 1, 1) },
        };
        string[] keys = others.Prepend(basis).Select(wish => wish.Key()).ToArray(); Equal(keys.Distinct().Count(), keys.Length, "every input has its say");
        Equal(basis.With("ways", new BakeTable(2, 1, new float[] { 1, 2, 3, 4, 5, 6, 7, 8 })).Key(), basis.With("ways", table).Key(), "a table is known by what it holds"); Equal((basis with { Flat = new Rgb(1, 1, 1) }).Key(), basis.Key(), "the flat ink is not in the picture");
        Check(basis.Numbers["radius"][0] == 4, "With changes nothing that stands");
        CultureInfo before = CultureInfo.CurrentCulture; try { CultureInfo.CurrentCulture = new CultureInfo("de-DE"); Equal(basis.With("radius", 4.5).Key(), S2Wish().With("marks", 1, 2, 3, 4, 5).With("radius", 4.5).Key()); Check(basis.With("radius", 4.5).Key().Contains("4.5", StringComparison.Ordinal), "the same key in every country"); } finally { CultureInfo.CurrentCulture = before; }
    }

    private const string S2Good = "shader_type canvas_item;\nrender_mode unshaded, blend_disabled;\n#include \"common.gdshaderinc\"\nvoid fragment() { COLOR = vec4(bake_at(UV), 0.0, 1.0); }\n";

    private static void S2AMaterialThatCannotBeAPictureIsRefused()
    {
        string? file(string name) => name switch { "common.gdshaderinc" => "uniform vec2 bake_size;\nvec2 bake_at(vec2 uv) { return floor(uv * bake_size) + 0.5; }\n", "round.gdshaderinc" => "#include \"round.gdshaderinc\"\n", "good.gdshader" => S2Good, _ => null };
        string card = BakeText.ForCard(BakeText.Read("good", file)); Check(card.Contains("shader_type texture_blit;", StringComparison.Ordinal) && card.Contains("void blit()", StringComparison.Ordinal) && card.Contains("COLOR0 = ", StringComparison.Ordinal) && !card.Contains("#", StringComparison.Ordinal) && !card.Contains("unshaded", StringComparison.Ordinal) && !card.Contains("fragment", StringComparison.Ordinal), "on a picture it runs as the card's own kind");
        string code = BakeText.Read("good", file); Check(code.Contains("uniform vec2 bake_size;", StringComparison.Ordinal) && !code.Contains("#include", StringComparison.Ordinal), "the included text stands in it");
        void no(string text, string names) { try { BakeText.Read("x", name => name == "x.gdshader" ? text : file(name)); } catch (FormatException ex) { Check(ex.Message.Contains(names, StringComparison.Ordinal) && ex.Message.Contains('x'), $"'{ex.Message}' does not say '{names}'"); return; } throw new Exception("not refused: " + names); }
        no(S2Good.Replace("0.0, 1.0", "TIME, 1.0"), "TIME"); no(S2Good.Replace("bake_at(UV)", "FRAGCOORD.xy"), "FRAGCOORD"); no(S2Good.Replace("bake_at(UV)", "SCREEN_UV"), "SCREEN_UV"); no(S2Good.Replace(", blend_disabled", ""), "blend_disabled");
        no(S2Good.Replace("canvas_item", "spatial"), "canvas_item"); no(S2Good + "void vertex() { }\n", "vertex()"); no(S2Good.Replace("void fragment", "void other"), "fragment()"); no(S2Good + "#define FAR 2\n", "#define"); no(S2Good.Replace("#include \"common.gdshaderinc\"\n", ""), "common.gdshaderinc"); no(S2Good.Replace("common", "nowhere"), "nowhere"); no(S2Good.Replace("void fragment", "#include \"round.gdshaderinc\"\nvoid fragment"), "round");
        BakeText.Read("x", name => name == "x.gdshader" ? S2Good + "// TIME and SCREEN_UV in a remark\n/* FRAGCOORD\n */\n" : file(name));
        try { BakeText.Read("gone", file); throw new Exception("a missing file was read"); } catch (FormatException ex) { Check(ex.Message.Contains("gone", StringComparison.Ordinal), ex.Message); }
        foreach (string odd in new[] { "../secret", "a/b", "", "C:x" }) try { BakeText.Read(odd, _ => S2Good); throw new Exception("read " + odd); } catch (FormatException) { }
    }

    private static string S2Materials => FileAt("data/design/styles/materials");

    private static void S2TheSharedPiecesRead()
    {
        string? file(string name) => File.Exists(Path.Combine(S2Materials, name)) ? File.ReadAllText(Path.Combine(S2Materials, name)) : null;
        foreach (string name in new[] { "shade", "edge" })
        {
            string code = BakeText.Read(name, file); Check(!Regex.IsMatch(code, @"\b(sin|cos)\s*\([^;]*(12\.9898|78\.233)"), "a noise out of a sine differs from card to card");
            Check(code.Contains("bake_light", StringComparison.Ordinal), name + " takes the one light");
        }
        // The light stands above left, and the edges that the two helpers give are as wide as what their shaders draw.
        Match light = Regex.Match(file("common.gdshaderinc")!, @"uniform vec3 bake_light = vec3\((-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\);"); Check(light.Success, "the light has its first value");
        double at(int i) => double.Parse(light.Groups[i].Value, CultureInfo.InvariantCulture); Check(at(1) < 0 && at(2) < 0 && at(3) > 0, "above left, before the window"); Near(at(1), BakeForms.Light.X); Near(at(2), BakeForms.Light.Y); Near(at(3), BakeForms.Light.Z);
        BakeForm shade = BakeForms.Shade(200, 100, 12, 6, new Rgb(0, 0, 0), .4, 1.5); Check(shade.Out.Left > 0 && shade.Out.Right > shade.Out.Left && shade.Out.Bottom > shade.Out.Top, "a shadow falls to the lower right");
        Equal(shade.Wish.Width, 200 + shade.Out.Left + shade.Out.Right); BakeEdges nine = shade.Wish.Nine!.Value.At(1.5); Check(nine.Left >= shade.Out.Left + 9 && nine.Bottom >= shade.Out.Bottom + 9, "its corner lies in its edge"); Check(shade.Wish.FlatCover == 0, "until it is there nothing stands in its place, which is no black box");
        BakeForm edge = BakeForms.Edge(200, 100, 3, 8, new Rgb(.5, .5, .5), PartStates.Rest, 1); Check(edge.Out == default && edge.Wish.Flat == new Rgb(.5, .5, .5), "an edge lies within its place and has the flat ink of its body");
    }

    private static void S2AFaultGivesTheFlatInkAndOneLine()
    {
        // A material that does not compile, in three parts and two sizes.
        var room = new S2Room(); room.Press.Broken.Add("bad"); BakeHold[] bad = { room.Hold(S2Wish("bad")), room.Hold(S2Wish("bad")), room.Hold(S2Wish("bad", 300)) }; BakeHold good = room.Hold(S2Wish()); room.Rest();
        Check(bad.All(one => one.Shown == null) && good.Shown != null, "the flat ink stands, and the others have their pictures"); Sequence(room.Told, new[] { "bad does not compile" }); Equal(room.Press.Calls.Count(call => call == "learn bad"), 1, "it is read once");
        // A good state whose next state fails: the flat ink, not the look of the other state.
        good.Ask(S2Wish("bad")); room.Rest(); Check(good.Shown == null && room.Press.Open.Count == 0, "a wrong state is not shown");
        // The device goes in the middle of the work, and comes back.
        var lost = new S2Room(); lost.Press.Ns["slab"] = 50; BakeHold a = lost.Hold(S2Wish(width: 900, height: 600)), b = lost.Hold(S2Wish(width: 500, height: 600)); lost.Frame(); lost.Frame(); lost.Press.Lost = true; lost.Rest();
        Check(a.Shown == null && b.Shown == null, "no picture"); Sequence(lost.Told, new[] { "no graphics device" }); lost.Press.Lost = false; a.Ask(S2Wish(width: 901, height: 600)); lost.Rest(); Check(a.Shown != null, "the next wish is served");
        // Too large for any card.
        BakeHold huge = lost.Hold(S2Wish(width: 100000, height: 20)); lost.Rest(); Check(huge.Shown == null && lost.Told.Count == 2, "one line for a size that no card has");
    }

    private static void S2APartThatFailsStopsNobody()
    {
        var room = new S2Room(); Safe.Reset(); BakeHold a = room.Hold(S2Wish()), b = room.Hold(S2Wish()), c = room.Hold(S2Wish(), () => throw new Exception("gone")); bool told = false; a.Changed += () => throw new Exception("a part fails"); b.Changed += () => told = true;
        // One that asks for the next picture while it is told, as a part does that draws at once.
        b.Changed += () => b.Ask(S2Wish(width: 222)); room.Rest(); Check(told && b.Shown is { Width: 222 } && a.Shown != null && c.Shown != null, "everybody else has the picture"); Check(Safe.Failures >= 1, "the fault is in the log"); Safe.Reset();
    }

    private static void S2AtRestThereIsNoWork()
    {
        var room = new S2Room(); int woke = 0; room.Book.Woke += () => woke++; BakeHold a = room.Hold(S2Wish()); Check(room.Book.Busy && woke > 0, "a wish wakes the press"); room.Rest(); Check(!room.Book.Busy, "then it rests");
        int calls = room.Press.Calls.Count, before = woke; for (int i = 0; i < 100; i++) { a.Touch(); a.Ask(S2Wish()); } Check(room.Press.Calls.Count == calls && woke == before && !room.Book.Busy, "a part that is drawn again with the same wish wakes nobody");
        // A full budget is no work either: the press sleeps until somebody leaves.
        var full = new S2Room(S2Big); BakeHold b = full.Hold(S2Wish(width: 1024, height: 1024)); full.Rest(); BakeHold c = full.Hold(S2Wish(width: 1000, height: 1000)); full.Rest(); Check(!full.Book.Busy && c.Shown == null, "it sleeps"); b.Dispose(); Check(full.Book.Busy, "and wakes"); full.Rest(); Check(c.Shown != null, "to lay it");
    }

    private static void S2ABoxHasItsPlaceAtOnce()
    {
        var room = new S2Room(); BakeWish key = S2Wish("edge", 80, 30) with { Nine = new BakeEdges(4, 4, 4, 4) }; BakeHold a = room.Hold(), b = room.Hold(); int told = 0; a.Changed += () => told++;
        BakePicture? place = a.Place(key); Check(place != null && room.Press.Open.Contains(place) && a.Shown == null, "it has its place, and is not there yet"); Check(ReferenceEquals(b.Place(key), place) && room.Press.Calls.Count(call => call == "make") == 1, "one place for two boxes");
        room.Rest(); Check(ReferenceEquals(a.Shown, place) && room.Book.Baked == 1 && room.Press.Whole1(place!), "the same place has the picture"); a.Dispose(); b.Dispose(); Equal(room.Press.Open.Count, 0, "and goes with the last box"); Equal(room.Book.Bytes, 0L);
        // A material that fails leaves the place as it is, which is the flat ink: whoever draws it is not told and must not draw a hole.
        room.Press.Broken.Add("bad"); BakeHold c = room.Hold(); BakePicture bad = c.Place(S2Wish("bad", 40, 20))!; room.Rest(); Check(bad.Stage == BakeStage.Failed && room.Press.Open.Contains(bad) && ReferenceEquals(c.Place(S2Wish("bad", 40, 20)), bad), "the place stays"); c.Dispose(); Equal(room.Press.Open.Count, 0);
        // Without a card, or without room, there is no place, and the box draws the flat ink itself.
        room.Press.Lost = true; BakeHold d = room.Hold(); Check(d.Place(key) == null, "no card, no place"); room.Rest(); var full = new S2Room(S2Big); full.Hold(S2Wish(width: 1024, height: 1024)); full.Rest(); BakeHold e = full.Hold(); Check(e.Place(key) == null, "no room, no place"); full.Rest();
    }

    private static void S2MaterialsAreReadAhead()
    {
        var room = new S2Room(); BakeHold first = room.Hold(S2Wish("now")); room.Press.Broken.Add("bad"); room.Book.Warm(new[] { "one", "two", "bad" }); room.Rest(); Equal(room.Press.Calls.First(call => call.StartsWith("learn ", StringComparison.Ordinal)), "learn now", "what is wished comes first");
        Check(room.Book.Pace.Knows("one") && room.Book.Pace.Knows("two") && room.Book.Count == 1 && first.Shown != null, "they are known, and nothing of them is left"); int learnt = room.Press.Calls.Count; room.Book.Warm(new[] { "one", "bad" }); Check(!room.Book.Busy && room.Press.Calls.Count == learnt, "once is enough");
        BakeHold then = room.Hold(S2Wish("one", 300, 300)); room.Frame(); Check(then.Shown != null, "its first picture is there in the frame of the wish"); room.Rest();
    }

    private static void S2RoomIsMadeInTheMiddleOfWork()
    {
        // A hidden picture that is half drawn goes for one on screen, in the very frame in which its next part was due.
        var room = new S2Room(S2Big); room.Press.Ns["slow"] = 10; room.Book.Warm(new[] { "slow", "slab" }); room.Rest(); bool seen = false; BakeHold hidden = room.Hold(S2Wish("slow", 1024, 1024), () => seen); room.Frame(); room.Frame();
        Equal(hidden.Now!.Stage, BakeStage.Laying); BakeHold shown = room.Hold(S2Wish(width: 1024, height: 1024)); room.Frame(); Check(shown.Shown != null && hidden.Now == null, "the one on screen is there"); room.Rest();
        seen = true; shown.Dispose(); hidden.Touch(); room.Rest(); Check(hidden.Shown != null && room.Press.Whole1(hidden.Shown), "and the other one comes back whole"); hidden.Dispose(); Equal(room.Press.Open.Count, 0);
        // A part that hears that its old picture went wishes another size at once: the one that made room is then nobody's, and is not kept.
        var full = new S2Room(S2Big); BakeHold part = full.Hold(S2Wish(width: 1024, height: 1024)); full.Rest(); int told = 0; part.Changed += () => { if (told++ == 0) part.Ask(S2Wish(width: 1000, height: 1024)); };
        part.Ask(S2Wish(width: 1016, height: 1024)); full.Rest(); Check(part.Shown is { Width: 1000 } && full.Book.Count == 1 && full.Press.Open.Count == 1, $"{full.Book.Count} pictures in the book, {full.Press.Open.Count} on the card"); part.Dispose(); Equal(full.Press.Open.Count, 0, "nothing is left on the card");
    }

    private static void S2BakedOnRedrawsVisibleBeforeSweep()
    {
        // BakedOn depends on Godot, so verify Sweep asks visible stale controls to redraw before calling Ask(null).
        string text = Repo("tools/looklab/app/Chrome/Ui/Style/Materials/BakedOn.cs");
        string sweep = GB1Method(text, "private static void Sweep()");
        int visible = sweep.IndexOf("IsVisibleInTree()", StringComparison.Ordinal), redraw = sweep.IndexOf("on.QueueRedraw();", StringComparison.Ordinal), askNull = sweep.IndexOf(".Ask(null);", StringComparison.Ordinal);
        Check(visible >= 0 && redraw > visible && askNull > redraw, "Sweep must check IsVisibleInTree() and call QueueRedraw() before calling Ask(null)");
        Check(sweep.Contains("continue;", StringComparison.Ordinal) && sweep.Contains("again", StringComparison.Ordinal), "Sweep must skip Ask(null) on the redraw pass and schedule a follow-up sweep");
        string changed = GB1Method(text, "private static void Changed()");
        Check(changed.Contains("turn++;", StringComparison.Ordinal), "Changed must advance a monotonic turn so same-frame draws before the change are swept");
    }

    private static void S2BakedBoxRedrawsOnlyUsersAndKeepsSeen()
    {
        // BakedBox depends on Godot, so verify Tell never emits theme-wide Changed and Place never evicts seen small sizes.
        string text = Repo("tools/looklab/app/Chrome/Ui/Style/Materials/Baker.cs");
        string box = text[text.IndexOf("public sealed partial class BakedBox", StringComparison.Ordinal)..];
        string tell = GB1Method(box, "private void Tell()");
        Check(!tell.Contains("EmitChanged()", StringComparison.Ordinal), "BakedBox.Tell must not call EmitChanged() and re-apply the whole window theme");
        Check(tell.Contains("item.QueueRedraw();", StringComparison.Ordinal), "BakedBox.Tell must still redraw items that drew it");
        string show = GB1Method(box, "public bool Show(");
        Check(show.Contains("Place(wish, on)", StringComparison.Ordinal), "BakedBox.Show must pass the drawing CanvasItem to Place");
        Check(!box.Contains("unnamed", StringComparison.Ordinal), "BakedBox must not track unnamed callers to trigger EmitChanged()");
        string place = GB1Method(box, "private BakeHold Place(");
        Check(place.Contains("!common.Contains(one.Key) && !Seen(one)", StringComparison.Ordinal), "BakedBox.Place must only evict non-common entries that are not seen");
        string seen = GB1Method(box, "private static bool Seen(");
        Check(seen.Contains("IsInstanceValid(", StringComparison.Ordinal) && seen.Contains("IsVisibleInTree()", StringComparison.Ordinal), "BakedBox.Seen must check validity and visibility of drawing items");
    }
}
