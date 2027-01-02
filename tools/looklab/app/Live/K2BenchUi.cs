using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The bench (row S3 of docs/progress/1.0/k2-style-format.md): every part of the window in each of its states and three sizes, in one style, beside its
// passed drawing. tools/looklab/bench.py starts it; BenchAsks (Chrome/Model/Style/Bench.cs) says what it can be asked. With `out` it writes a picture of every page, with
// `accepted` it says which pages are another picture than the last accepted ones, with `costs` it measures the frames at rest and while a part moves,
// with `frame` it compares Look Lab's whole window in plain as its file says it and as it is built in, with `show` it stays open. Without a card it builds every page and moves every part once, and says what fails.
internal static class K2BenchUi
{
    public const string Mode = "k2-bench";
    private static readonly string[] Both = { PlainStyle.Id, BenchTrial.Id };
    private const int Repeats = 5, LeastSteps = 12;

    private sealed record Step(int Size, PartStates State, double Value, double Since, double Grown);

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        BenchAsks asks = BenchAsks.Read(System.Environment.GetEnvironmentVariable("M600_BENCH") ?? ""); string design = Path.Combine(root, "tools/looklab/data/design"); SceneTree tree = host.GetTree(); bool card = RenderingServer.GetRenderingDevice() != null;
        void Check(bool good, string what) { if (!good) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + what); }
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        ChromeFonts.SetRoots(LabFrame.PackageFolders(root)); ChromeIcons.Use(IconSet.Load(Path.Combine(design, "icons.json")), design); DesignSystem system = DesignSystem.Load(Path.Combine(design, "system.json")); MotionTable motions = MotionTable.Parse(File.ReadAllText(Path.Combine(design, "motion.json")), system);
        ThemeFamily[] themes = Directory.GetFiles(Path.Combine(design, "themes"), "*.json").OrderBy(path => path, StringComparer.Ordinal).Select(path => ThemeFamily.Load(path, system)).ToArray();
        BenchParts parts = BenchParts.Read(File.ReadAllText(Path.Combine(root, "docs/progress/1.0/k2-style-parts.json"))); IReadOnlyList<BenchPart> some = parts.Some(asks.Parts); Safe.Reset(); Baker.Folder = Path.Combine(design, "styles", "materials");
        StyleResolver styles = BenchTrial.Styles(design, system, themes, motions, parts); ThemeFamily family = asks.Theme == null ? themes[0] : themes.FirstOrDefault(theme => theme.Id == asks.Theme) ?? throw new FormatException($"no theme is named {asks.Theme}");
        TokenSet tokens = null!;
        // The style as the program puts it on: everything asks PartStyles.Now.
        void Wear(string id, double text)
        {
            tokens = new TokenSet(system, family, system.Densities[0], text, null, null, false); if (id == BenchAsks.Built) { PartStyles.Put(new PlainStyle(tokens, motions)); return; }
            if (styles.Why(id) is { } why) throw new FormatException($"the style {id} cannot be used: {why}"); StyleLook look = styles.Look(id, tokens); PartStyles.Put(look); tokens = look.Tokens;
        }
        async Task Rest(string what) { await Frames(2); for (int i = 0; Baker.Now.IsProcessing(); i++) { Check(i < 2000, what + ": the baker does not come to rest"); await Frames(1); } await Frames(2); }

        // ---- the drawings. A style's stills are private and in no folder of the repository: whoever has them names their folder.
        var stills = new Dictionary<string, Texture2D?>(StringComparer.Ordinal);
        (BenchDrawing? Of, Texture2D? Picture) Drawing(string style, string part)
        {
            style = asks.Beside ?? style; if (asks.Drawings == null || parts.Drawing(style, part) is not { } of) return (null, null);
            if (!stills.TryGetValue(of.Sheet, out Texture2D? still)) stills[of.Sheet] = still = BenchParts.Files(parts.DrawingOf(style), of.Sheet).Select(name => Path.Combine(asks.Drawings, name)).FirstOrDefault(File.Exists) is { } path ? ImageTexture.CreateFromImage(Image.LoadFromFile(path)) : null;
            return (of, still);
        }
        IReadOnlyList<BenchSheet> Sheets(BenchPart part, double text, BenchDrawing? of, Texture2D? still) => BenchPage.Lay(part, text, still == null ? null : of?.At is { } at ? new PartSize(at.Width, at.Height) : new PartSize(still.GetWidth(), still.GetHeight()));

        // ---- the movement of a part: through all its states by the style's own times, then from its least size to the one that it wants. Each step is a frame of a 120 Hz screen.
        static int Count(int ms) => Math.Clamp((int)Math.Ceiling(ms * .12), LeastSteps, 120);
        List<Step> Steps(BenchPart part)
        {
            var all = new List<Step>(); IPartStyle style = PartStyles.Now;
            foreach (PartStates state in part.States.Append(PartStates.Rest)) { int count = Count(style.Move(state == PartStates.Pressed ? "control.press" : "control.hover").Ms); for (int i = 1; i <= count; i++) all.Add(new Step(1, state, (double)i / count, i / 120.0, 1)); }
            int grows = Count(style.Move("part.grow").Ms); for (int i = 1; i <= grows; i++) all.Add(new Step(0, PartStates.Rest, .4, 1, (double)i / grows)); return all;
        }
        static PartSize Grown(IReadOnlyList<PartSize> sizes, Step step) { PartSize to = sizes[Math.Min(1, sizes.Count - 1)]; return step.Size == 1 ? to : new PartSize((int)(sizes[0].Width + (to.Width - sizes[0].Width) * step.Grown), (int)(sizes[0].Height + (to.Height - sizes[0].Height) * step.Grown)); }

        if (asks.Plays != null)
        {
            styles = new StyleResolver(design, system, themes, motions) { Open = K2PlaysUi.Open(design) }; Controls.Into(styles); if (styles.Why(asks.Style) is { } why) throw new FormatException($"the style {asks.Style} cannot be used: {why}"); family = asks.Theme != null ? family : themes.First(theme => theme.Id == asks.Style.Split('-')[0] || asks.Style == PlainStyle.Id);
            await K2PlaysUi.Run(host, root, scratch, asks, styles.Look(asks.Style, new TokenSet(system, family, system.Densities[0], 1, null, null, false), true), card, Check); Check(Safe.Failures == 0 || !card, "the bench heard: " + string.Join(" | ", Safe.Log.Take(3))); GD.Print($"LOOKLAB_K2_BENCH_PASS plays style={asks.Style} card={(card ? "real" : "none")}"); return;
        }

        if (!card)
        {
            int pages = 0, cells = 0, moved = 0;
            foreach (string id in asks.Style == PlainStyle.Id ? Both : new[] { asks.Style }) foreach (double text in asks.Text)
            {
                Wear(id, text); var boxes = new BenchBoxes(tokens); host.AddChild(boxes); await Frames(1); Check(boxes.Count > 90, $"the theme has {boxes.Count} boxes only"); boxes.Free();
                foreach (BenchPart part in some)
                {
                    int states = 0; foreach (BenchSheet sheet in Sheets(part, text, null, null))
                    {
                        var board = new BenchBoard(part, tokens, text, sheet, null, null); host.AddChild(board); await Frames(1); pages++; cells += board.Cells.Count; states += board.Cells.Count;
                        foreach (BenchCell cell in board.Cells) Check(board.GetRect().Encloses(cell.GetRect()) && (!cell.DrawsItself || cell.Drawn > 0), $"{part.Id} in {id}: a cell stands at {cell.GetRect()} and was drawn {cell.Drawn} times"); board.Free();
                    }
                    Check(states == part.States.Count * part.Sizes(text).Count - (fault == "k2-bench-state" ? 1 : 0), $"{part.Id} in {id} shows {states} of its {part.States.Count} states in {part.Sizes(text).Count} sizes");
                    var one = new BenchCell(part, tokens, part.Sizes(text)[0], PartStates.Rest); host.AddChild(one); foreach (Step step in Steps(part).Where((_, i) => i % 6 == 0)) { one.Show(Grown(part.Sizes(text), step), step.State, step.Value, step.Since); moved++; } await Frames(1); one.Free();
                }
            }
            string[] said = Safe.Log.Where(line => !line.Contains("no graphics device", StringComparison.Ordinal)).ToArray(); Check(said.Length == 0, "the bench heard: " + string.Join(" | ", said.Take(3))); GD.Print($"LOOKLAB_K2_BENCH_PASS card=none parts={some.Count} pages={pages} cells={cells} steps={moved}"); return;
        }

        string name = $"{asks.Style}-{family.Id}"; GD.Print("LOOKLAB_GRAPHICS " + System.Text.Json.JsonSerializer.Serialize(new { driver = RenderingServer.GetCurrentRenderingDriverName(), display = DisplayServer.GetName(), adapter = RenderingServer.GetVideoAdapterName() }));
        if (asks.Show) { await Show(); return; }
        DisplayServer.WindowSetVsyncMode(DisplayServer.VSyncMode.Disabled); BakeBook book = Baker.Now.Book; long budget = book.Budget; var clock = Stopwatch.StartNew(); double Ms() => clock.Elapsed.TotalMilliseconds;

        if (asks.Out != null)
        {
            // A page has each picture of a part at once, which no window has.
            book.Budget = 1L << 30; int pages = 0, cells = 0, compared = 0; var other = new List<string>(); double from = Ms();
            async Task Write(Control page, string file)
            {
                var port = new SubViewport { Size = (Vector2I)page.Size, Disable3D = true, RenderTargetUpdateMode = SubViewport.UpdateMode.Always }; port.AddChild(page); host.AddChild(port); await Rest(file); await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw);
                using Image image = port.GetTexture().GetImage(); image.Convert(Image.Format.Rgba8); string path = Path.Combine(asks.Out!, name, file); Directory.CreateDirectory(Path.GetDirectoryName(path)!); image.SavePng(path); pages++;
                if (asks.Accepted != null)
                {
                    string before = Path.Combine(asks.Accepted, file); if (!File.Exists(before)) other.Add(file + " is new");
                    else { using Image old = Image.LoadFromFile(before); old.Convert(Image.Format.Rgba8); byte[] now = image.GetData(); if (fault == "k2-bench-other" && compared == 0) now[0] ^= 64; compared++; if (old.GetSize() != image.GetSize()) other.Add($"{file} was {old.GetSize()} and is {image.GetSize()}"); else if (BenchDifference.Of(old.GetData(), now, image.GetWidth()) is { Pixels: > 0 } differs) other.Add($"{file}: {differs.Pixels} pixels differ by up to {differs.Most}, in {differs.At}"); }
                }
                port.QueueFree(); await Frames(1);
            }
            foreach (double text in asks.Text)
            {
                Wear(asks.Style, text); string at = text.ToString(CultureInfo.InvariantCulture); if (asks.Parts.Count == 0) await Write(new BenchBoxes(tokens), $"text {at}/theme.boxes.png");
                foreach (BenchPart part in some) { var (of, still) = Drawing(asks.Style, part.Id); IReadOnlyList<BenchSheet> sheets = Sheets(part, text, of, still); for (int i = 0; i < sheets.Count; i++) { var board = new BenchBoard(part, tokens, text, sheets[i], still, of); cells += board.Cells.Count; await Write(board, $"text {at}/{part.Id}{(i == 0 ? "" : $" {i + 1}")}.png"); } }
            }
            book.Budget = budget; GD.Print($"LOOKLAB_K2_BENCH pictures of {name}: {pages} pages, {cells} cells, {(Ms() - from) / 1000:0.0} s{(asks.Accepted == null ? "" : $"; {compared} compared, {other.Count} other")}"); foreach (string line in other.Take(20)) GD.Print("LOOKLAB_K2_BENCH other: " + line); Check(other.Count == 0, $"{other.Count} pages are another picture than the accepted ones; first: {other.FirstOrDefault()}");
        }

        if (asks.Costs) await Costs();
        if (asks.Frame) await Whole();
        Check(Safe.Failures == 0, "the bench heard: " + string.Join(" | ", Safe.Log.Take(3))); GD.Print($"LOOKLAB_K2_BENCH_PASS card=real style={asks.Style} theme={family.Id} parts={some.Count}"); return;

        // ---- what it costs, in a window of 1920 x 1080 without the screen's own pace: a frame is as long as its work.
        async Task Costs()
        {
            Window window = host.GetWindow(); window.Size = new Vector2I(1920, 1080); Rid port = window.GetViewportRid(); RenderingServer.ViewportSetMeasureRenderTime(port, true); Wear(asks.Style, 1); var ground = new ColorRect { Color = ChromeBody.Engine(PartStyles.Now.Ink(Parts.Bar, "ground.body")), Size = window.Size }; host.AddChild(ground); await Frames(60);
            double Card() => RenderingServer.ViewportGetMeasuredRenderTimeGpu(port); double Processor() => RenderingServer.ViewportGetMeasuredRenderTimeCpu(port) + RenderingServer.GetFrameSetupTimeCpu();
            var slow = new List<string>();
            async Task<(double[] Wall, double Card, double CardMost, double Processor, double BakedEnd)> Film(int count, Action<int>? step) { var wall = new double[count]; var cards = new double[count]; var cpu = new double[count]; double last = Ms(), bakedSeen = book.Pace.Spent; for (int i = 0; i < count; i++) { int had = book.Baked, swept = GC.CollectionCount(0), deep = GC.CollectionCount(2); double paused = GC.GetTotalPauseDuration().TotalMilliseconds; step?.Invoke(i); double asked = Ms() - last; await Frames(1); double now = Ms(); wall[i] = now - last; last = now; double cardNow = Card(), bakedNow = book.Pace.Spent, bakeMs = Math.Max(0, bakedNow - bakedSeen); bakedSeen = bakedNow; if (wall[i] > BenchTimes.Frame) slow.Add(FormattableString.Invariant($"frame {i}: {wall[i]:0.0} ms, {asked:0.0} ms in the step, {book.Baked - had} pictures, {GC.CollectionCount(0) - swept} collections ({GC.CollectionCount(2) - deep} deep) that stopped it for {GC.GetTotalPauseDuration().TotalMilliseconds - paused:0.0} ms, card {cardNow:0.00} ms, baker {bakeMs:0.00} ms")); cards[i] = cardNow + bakeMs; cpu[i] = Processor(); } return (wall, BenchTimes.Middle(cards), cards.Max(), BenchTimes.Middle(cpu), bakedSeen); }
            var late = new List<string>(); var baked = new int[Repeats]; var longs = new int[Repeats]; long taken = 0; var empty = new BenchTimes(); double emptyCard = 0, emptyCpu = 0; async Task Empty() { var (wall, on, _, cpu, _) = await Film(400, null); empty.Add(wall); emptyCard = on; emptyCpu = cpu; }
            string F(double value) => value.ToString("0.000", CultureInfo.InvariantCulture); await Empty(); await Empty();
            var lines = new List<string> { "part\tcells\trest card us a cell\trest processor us a cell\tframes\tmedian ms\t99th percentile ms\tlongest ms\tover 8.3\tits own median longest ms\tits own over 8.3\tcard most ms\tfirst frame ms\tpictures" }; var moves = new BenchTimes(); var every = new List<(string Id, double Longest, double Own, int Over, int OwnOver)>(); double restMost = 0; string restOf = ""; int restRedrawn = 0; double card0 = book.Pace.Spent, cpu0 = Baker.Now.Spent, learn0 = Baker.Now.Learning; int baked0 = book.Baked; long most = 0;
            foreach (BenchPart part in some)
            {
                // At rest: the first sheet of its page, as far as the window shows it.
                var board = new BenchBoard(part, tokens, 1, BenchPage.Lay(part, 1)[0], null, null); host.AddChild(board); await Rest(part.Id); await Frames(3); int seen = board.Cells.Count(cell => cell.Position.Y < 1080), drawn = board.Cells.Sum(cell => cell.Drawn); most = Math.Max(most, book.Bytes);
                var (_, on, _, cpu, _) = await Film(30, null); restRedrawn += board.Cells.Sum(cell => cell.Drawn) - drawn; double each = Math.Max(0, on - emptyCard) * 1000 / seen, work = Math.Max(0, cpu - emptyCpu) * 1000 / seen; if (on - emptyCard > restMost) (restMost, restOf) = (on - emptyCard, part.Id); board.Free(); await Rest(part.Id);
                List<Step> steps = Steps(part); IReadOnlyList<PartSize> sizes = part.Sizes(1); var times = new BenchTimes(); double cardMost = 0; int pictures = book.Baked; var first = new List<double>();
                for (int run = 0; run < Repeats; run++)
                {
                    BenchCell? cell = null; slow.Clear(); int had = book.Baked; long took = GC.GetTotalAllocatedBytes(); var (wall, _, top, _, bakedEnd) = await Film(steps.Count, i => { if (i == 0) host.AddChild(cell = new BenchCell(part, tokens, Grown(sizes, steps[0]), PartStates.Rest) { Position = new Vector2(40, 40) }); cell!.Show(Grown(sizes, steps[i]), steps[i].State, steps[i].Value, steps[i].Since); });
                    times.Add(wall); moves.Add(wall); taken += GC.GetTotalAllocatedBytes() - took; baked[run] += book.Baked - had; longs[run] += slow.Count; late.AddRange(slow.Select(one => $"{part.Id}, run {run + 1}, {one}")); first.Add(wall[0]); cell!.Free(); await Rest(part.Id); cardMost = Math.Max(cardMost, Math.Max(top, Math.Max(0, book.Pace.Spent - bakedEnd)));
                }
                every.Add((part.Id, times.Longest, times.OwnLongest, times.Over, times.OwnOver)); lines.Add(string.Join('\t', part.Id, seen, F(each), F(work), times.Frames, F(times.Median), F(times.Late), F(times.Longest), times.Over, F(times.OwnLongest), times.OwnOver, F(cardMost), F(BenchTimes.Middle(first)), (book.Baked - pictures) / (double)Repeats));
            }
            // ---- all at once: as many parts as the window holds, each in its place, moving in the same frames. No act of a solver moves so much.
            var crowd = new List<(BenchPart Part, Vector2 At)>(); { float x = 8, y = 8, row = 0; foreach (BenchPart part in some.Where(part => part.Kind is "part" or "element" or "icon")) { PartSize size = part.Sizes(1)[Math.Min(1, part.Sizes(1).Count - 1)]; if (size.Width > 700 || size.Height > 340) size = part.Sizes(1)[0]; if (x + size.Width > 1912) { x = 8; y += row + 8; row = 0; } if (y + size.Height > 1072) continue; crowd.Add((part, new Vector2(x, y))); x += size.Width + 8; row = Math.Max(row, size.Height); } }
            var together = new BenchTimes(); double crowdRest = 0, crowdCard = 0, crowdCpu = 0; int shared = crowd.Count == 0 ? 0 : crowd.Min(one => Steps(one.Part).Count); double crowdWall = 0;
            for (int run = 0; run < Repeats && crowd.Count > 0; run++)
            {
                BenchCell[] cells = crowd.Select(one => { PartSize size = one.Part.Sizes(1)[Math.Min(1, one.Part.Sizes(1).Count - 1)]; if (size.Width > 700 || size.Height > 340) size = one.Part.Sizes(1)[0]; var cell = new BenchCell(one.Part, tokens, size, PartStates.Rest) { Position = one.At }; host.AddChild(cell); return cell; }).ToArray(); await Rest("all"); var (still, on, _, cpu, _) = await Film(60, null); crowdWall = BenchTimes.Middle(still); crowdRest = on - emptyCard; crowdCpu = cpu - emptyCpu; List<Step>[] steps = crowd.Select(one => Steps(one.Part)).ToArray();
                var (wall, _, top, _, bakedEnd) = await Film(shared, i => { for (int c = 0; c < cells.Length; c++) { Step step = steps[c][i]; cells[c].Show(new PartSize((int)cells[c].Size.X, (int)cells[c].Size.Y), step.State, step.Value, step.Since); } }); together.Add(wall); most = Math.Max(most, book.Bytes); foreach (BenchCell cell in cells) cell.Free(); await Rest("all gone"); crowdCard = Math.Max(crowdCard, Math.Max(top, Math.Max(0, book.Pace.Spent - bakedEnd)));
            }
            await Empty(); var worst = every.OrderByDescending(one => one.Own).First(); var heavy = every.Where(one => one.OwnOver > 0).Select(one => $"{one.Id} ({one.OwnOver})").ToArray();
            string[] report =
            {
                $"costs of {name} on {RenderingServer.GetVideoAdapterName()}, 1920x1080, screen {DisplayServer.ScreenGetRefreshRate():0} Hz; an empty window: median {F(empty.Median)} ms, 99th percentile {F(empty.Late)} ms, longest {F(empty.Longest)} ms, {empty.Over} of {empty.Frames} frames over {BenchTimes.Frame} ms, card {F(emptyCard)} ms",
                $"rest: {restRedrawn} cells drawn anew in {30 * some.Count} frames; the dearest page is {restOf} with {F(restMost)} ms on the card",
                $"one part moves: {moves.Frames} frames, median {F(moves.Median)} ms, 99th percentile {F(moves.Late)} ms, longest {F(moves.Longest)} ms, {moves.Over} over {BenchTimes.Frame} ms; of the movement itself (median of {Repeats} runs) the longest is {F(worst.Own)} ms (real longest {F(worst.Longest)} ms) ({worst.Id}), over {BenchTimes.Frame} ms: {(heavy.Length == 0 ? "none" : string.Join(", ", heavy))}",
                $"the {Repeats} runs: {string.Join(", ", longs)} frames over {BenchTimes.Frame} ms, {string.Join(", ", baked)} pictures; {taken / 1024.0 / Math.Max(1, moves.Frames):0.0} KB of memory taken a frame",
                $"{crowd.Count} parts at once: at rest {F(crowdWall)} ms a frame, card {F(crowdRest)} ms, processor {F(crowdCpu)} ms over the empty window; moving {together.Frames} frames, median {F(together.Median)} ms, 99th percentile {F(together.Late)} ms, longest {F(together.Longest)} ms, {together.Over} over {BenchTimes.Frame} ms, of the movement itself (median of {Repeats} runs) longest {F(together.OwnLongest)} ms (real longest {F(together.Longest)} ms) and {together.OwnOver} over; card at most {F(crowdCard)} ms",
                $"the baker: {book.Baked - baked0} pictures, card {F(book.Pace.Spent - card0)} ms, processor {F(Baker.Now.Spent - cpu0)} ms, compiler {F(Baker.Now.Learning - learn0)} ms, at most {most / 1048576.0:0.0} MB at a time",
            };
            foreach (string line in report) GD.Print("LOOKLAB_K2_BENCH " + line); if (asks.Out != null) { Directory.CreateDirectory(asks.Out); File.WriteAllLines(Path.Combine(asks.Out, $"costs-{name}.tsv"), lines); File.WriteAllLines(Path.Combine(asks.Out, $"costs-{name}.txt"), report.Concat(late)); }
            Check(restRedrawn == 0, $"{restRedrawn} cells were drawn anew at rest"); ground.Free(); RenderingServer.ViewportSetMeasureRenderTime(port, false);
        }

        // ---- the window of today, with each theme at each text size: the file of plain and the look that is built in give the same picture, pixel by pixel.
        async Task Whole()
        {
            host.GetWindow().Size = new Vector2I(1600, 900); string state = Path.Combine(scratch, Mode, "frame"); if (Directory.Exists(state)) Directory.Delete(state, true); Directory.CreateDirectory(state); var session = new LiveSession(root, state); host.AddChild(session); await Frames(90); ChromeFrame frame = session.Frame; Func<TokenSet, MotionTable?, IPartStyle> file = PartStyles.Plain; int same = 0; double made = 0;
            async Task<Image> Picture(Func<TokenSet, MotionTable?, IPartStyle> plain, TokenSet on)
            {
                PartStyles.Plain = plain; double from = Ms(); frame.ApplyTokens(on, true); made = Ms() - from; foreach (Node port in session.FindChildren("*", nameof(SubViewport), true, false)) ((SubViewport)port).RenderTargetUpdateMode = SubViewport.UpdateMode.Disabled; await Frames(40); await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); Image image = frame.GetViewport().GetTexture().GetImage(); image.Convert(Image.Format.Rgba8); return image;
            }
            try
            {
                foreach (ThemeFamily theme in themes) foreach (double text in asks.Text)
                {
                    var on = new TokenSet(system, theme, system.Densities[0], text, null, null, false); using Image first = await Picture(file, on); Check(PartStyles.Now is StyleLook { Name: PlainStyle.Id }, "the window does not read plain from its file"); double read = made; using Image built = await Picture((tokens, table) => new PlainStyle(tokens, table), on); Check(PartStyles.Now is PlainStyle, "the window does not take the built-in look"); double before = made; using Image again = await Picture(file, on);
                    byte[] now = first.GetData(); if (fault == "k2-bench-other") now[40] ^= 64; byte[] twice = again.GetData(), before2 = built.GetData(); BenchDifference own = BenchDifference.Of(now, twice, first.GetWidth()); Check(own.Pixels < 2000, $"the window does not stand still: {own.Pixels} pixels in {own.At}"); for (int i = 0; i < now.Length; i += 4) if (BitConverter.ToInt32(now, i) != BitConverter.ToInt32(twice, i)) for (int c = 0; c < 4; c++) before2[i + c] = now[i + c]; BenchDifference other = BenchDifference.Of(now, before2, first.GetWidth()); if (asks.Out != null) { Directory.CreateDirectory(asks.Out); first.SavePng(Path.Combine(asks.Out, $"window-{theme.Id}-{text.ToString(CultureInfo.InvariantCulture)}.png")); }
                    GD.Print(FormattableString.Invariant($"LOOKLAB_K2_BENCH window {theme.Id} at {text}: {other.Pixels} of {first.GetWidth() * first.GetHeight()} pixels differ between the file and the built-in look, beside the {own.Pixels} in {own.At.X},{own.At.Y} {own.At.Width}x{own.At.Height} that differ between two pictures of the same look; the theme is put on in {read:0.0} ms from the file, {before:0.0} ms built in")); Check(other.Pixels == 0, $"plain from its file is another picture in {other.At}"); same++;
                }
            }
            finally { PartStyles.Plain = file; session.QueueFree(); await Frames(3); }
            GD.Print($"LOOKLAB_K2_BENCH window: {same} pictures are the same");
        }

        // ---- for a person: left and right go from part to part, up and down from style to style, T changes the text size, M moves every cell, Escape ends.
        async Task Show()
        {
            Window window = host.GetWindow(); window.Size = new Vector2I(1920, 1080); var scroll = new ScrollContainer { Size = window.Size }; host.AddChild(scroll); var ids = styles.Ids.Append(BenchTrial.Id).ToList(); int style = Math.Max(0, ids.IndexOf(asks.Style)), at = 0, size = 0; BenchBoard? board = null; double moves = -1; bool other = true, ends = false; var held = new HashSet<Key>();
            bool Hit(Key key) { bool down = Input.IsKeyPressed(key); return down ? held.Add(key) : held.Remove(key) && false; }
            while (!ends)
            {
                if (other)
                {
                    other = false; moves = -1; board?.Free(); try { Wear(ids[style], asks.Text[size]); } catch (FormatException ex) { GD.Print("LOOKLAB_K2_BENCH " + ex.Message); Wear(PlainStyle.Id, asks.Text[size]); } var (of, still) = Drawing(ids[style], some[at].Id); stills.Clear();
                    board = new BenchBoard(some[at], tokens, asks.Text[size], Sheets(some[at], asks.Text[size], of, still)[0], still, of); scroll.AddChild(board);
                }
                await Frames(1); if (Hit(Key.Right)) { at = (at + 1) % some.Count; other = true; } if (Hit(Key.Left)) { at = (at + some.Count - 1) % some.Count; other = true; } if (Hit(Key.Down)) { style = (style + 1) % ids.Count; other = true; } if (Hit(Key.Up)) { style = (style + ids.Count - 1) % ids.Count; other = true; } if (Hit(Key.T)) { size = (size + 1) % asks.Text.Count; other = true; } if (Hit(Key.M)) moves = Ms0(); ends = Hit(Key.Escape);
                if (moves < 0 || board == null) continue;
                List<Step> steps = Steps(some[at]); int step = (int)((Ms0() - moves) * .12); foreach (BenchCell cell in board.Cells) { Step now = steps[Math.Min(step, steps.Count - 1)]; cell.Show(new PartSize((int)cell.Size.X, (int)cell.Size.Y), now.State, now.Value, now.Since); } if (step >= steps.Count) other = true;
            }
        }
        static double Ms0() => Time.GetTicksUsec() / 1000.0;
    }
}
