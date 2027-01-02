using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

// K2's art round, row S3: the bench (Chrome/Model/Style/Bench.cs). What must never happen comes first: a part or a state that is not shown and nobody
// says so, a cell that covers another one, a slow frame that is lost in a mean, a picture that changed unseen. The half that draws and measures is
// app/Live/K2BenchUi.cs. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleS3Tests() => new Action[]
    {
        S3EveryPartIsShownInEveryState, S3NoCellCoversAnother, S3TheDrawingStandsBeside, S3EveryPartHasADrawing, S3ASlowFrameIsSeen, S3OnePixelIsSeen, S3TheBenchReadsWhatItIsAsked, S3BothHostsReadPlainFromItsFile,
        S3TheBenchCardIncludesBakerAndNamesMedianLongest,
    }.Select(run => (run.Method.Name, run));

    private static readonly Lazy<BenchParts> S3Parts = new(() => BenchParts.Read(Repo("docs/progress/1.0/k2-style-parts.json")));

    private static void S3Refused<T>(Action run) where T : Exception { try { run(); } catch (T) { return; } throw new Exception("nothing was refused"); }

    private static void S3EveryPartIsShownInEveryState()
    {
        using JsonDocument file = JsonDocument.Parse(Repo("docs/progress/1.0/k2-style-parts.json")); int cells = 0;
        string[] ids = file.RootElement.GetProperty("parts").EnumerateArray().Select(part => part.GetProperty("id").GetString()!).ToArray(); Check(ids.Length == 137 && S3Parts.Value.All.Select(part => part.Id).SequenceEqual(ids), "the bench leaves parts out");
        foreach (BenchPart part in S3Parts.Value.All)
        {
            Check(part.States.Count > 0 && part.States.Concat(part.Never).OrderBy(one => one).SequenceEqual(BenchPart.Ten.OrderBy(one => one)), part.Id + " has a state that is neither shown nor named");
            foreach (double text in new[] { 1, 1.5 })
            {
                IReadOnlyList<PartSize> sizes = part.Sizes(text); BenchPlace[] shown = BenchPage.Lay(part, text).SelectMany(sheet => sheet.Cells).ToArray(); cells += shown.Length;
                Check(sizes.Count == 3 || sizes.Count == 2 && part.Wants.Width >= 1200 || part.Id == "stage", $"{part.Id} has {sizes.Count} sizes"); Check(shown.Length == sizes.Count * part.States.Count && shown.Select(one => (one.State, one.Size)).Distinct().Count() == shown.Length, $"{part.Id} shows {shown.Length} cells at {text}");
                foreach (BenchPlace one in shown) Check(one.At.Width == sizes[one.Size].Width && one.At.Height == sizes[one.Size].Height, part.Id + " has a cell of another size");
                PartSize plain = part.Sizes(1)[0]; Check(sizes[0].Width == (int)Math.Ceiling(plain.Width * text) && sizes[0].Height == (int)Math.Ceiling(plain.Height * text), part.Id + " does not grow with the text");
            }
        }
        Check(cells > 4000, $"{cells} cells");
    }

    private static void S3NoCellCoversAnother()
    {
        foreach (BenchPart part in S3Parts.Value.All) foreach (double text in new[] { 1, 1.5 }) foreach (PartSize? drawing in new PartSize?[] { null, new PartSize(1920, 1080), new PartSize(342, 834) })
        {
            IReadOnlyList<BenchSheet> sheets = BenchPage.Lay(part, text, drawing); Check(sheets.Count(sheet => sheet.Drawing != null) == (drawing == null ? 0 : 1) && (drawing == null || sheets[0].Drawing != null), part.Id + " has its drawing elsewhere");
            foreach (BenchSheet sheet in sheets)
            {
                Check(sheet.Width <= 16384 && sheet.Height <= 16384, $"{part.Id} at {text} has a sheet of {sheet.Width} x {sheet.Height}, which no card draws"); PaneRect[] all = sheet.Cells.Select(cell => cell.At with { Y = cell.At.Y - BenchPage.Word, Height = cell.At.Height + BenchPage.Word }).Concat(sheet.Drawing is { } at ? new[] { at } : Array.Empty<PaneRect>()).ToArray();
                for (int i = 0; i < all.Length; i++)
                {
                    PaneRect a = all[i]; Check(a.X >= 0 && a.Y >= BenchPage.Head && a.X + a.Width <= sheet.Width && a.Y + a.Height <= sheet.Height, $"{part.Id} at {text}: {a} leaves the sheet of {sheet.Width} x {sheet.Height}");
                    for (int j = 0; j < i; j++) Check(a.X >= all[j].X + all[j].Width || all[j].X >= a.X + a.Width || a.Y >= all[j].Y + all[j].Height || all[j].Y >= a.Y + a.Height, $"{part.Id} at {text}: {a} covers {all[j]}");
                }
            }
        }
    }

    private static void S3TheDrawingStandsBeside()
    {
        BenchDrawing of(string style, string part) => S3Parts.Value.Drawing(style, part)!;
        // Read off the plans by hand: the steps of graphite stand at the right in Solve, and a detail has the place of its part.
        Check(of("graphite", "steps") is { Sheet: "solve", At: { X: 1507, Y: 42, Width: 342, Height: 523 } }, "the steps: " + of("graphite", "steps")); Check(of("graphite", "steps.setup") == of("graphite", "steps"), "a detail of the steps"); Check(of("graphite", "gauges") is { Sheet: "jumble", At: { X: 384, Width: 1102 } }, "what stands beside its plan: " + of("graphite", "gauges"));
        Check(of("graphite", "further") is { Sheet: "solve", At.X: 1262 }, "the third view"); Check(of("graphite", "el.button") is { Sheet: "forms", At: null }, "a control is on the sheet of the controls"); Check(S3Parts.Value.Drawing(PlainStyle.Id, "steps") == null, "plain has no drawing");
        Check(BenchParts.Files("pz1", "forms").Contains("pz1-states-1920.png") && BenchParts.Files("g1", "solve").First() == "g1-solve.png", "the names of the stills");
    }

    private static void S3EveryPartHasADrawing()
    {
        foreach (string style in S3Parts.Value.Styles) foreach (BenchPart part in S3Parts.Value.All) { BenchDrawing? of = S3Parts.Value.Drawing(style, part.Id); Check(of != null && (of.At is not { } at || at.Width > 0 && at.Height > 0 && at.X >= 0 && at.Y >= 0 && at.X + at.Width <= 1920 && at.Y + at.Height <= 1080), $"{part.Id} in {style}: {of}"); }
        Equal(S3Parts.Value.Styles.Count, 6);
    }

    private static void S3ASlowFrameIsSeen()
    {
        double[] quiet = Enumerable.Repeat(1.0, 40).ToArray(); double[] with(int at, double ms) { double[] run = (double[])quiet.Clone(); run[at] = ms; return run; }
        // Another program took one frame of one run: it is told, and it is not the movement's.
        var noise = new BenchTimes(); for (int i = 0; i < 5; i++) noise.Add(i == 2 ? with(7, 30) : quiet); Equal(noise.Frames, 200); Equal(noise.Longest, 30.0); Equal(noise.Over, 1); Equal(noise.OwnLongest, 1.0); Equal(noise.OwnOver, 0); Equal(noise.Median, 1.0); Equal(noise.Late, 1.0);
        // The third frame is long in every run: a mean would hide it, and it is the movement's own.
        var own = new BenchTimes(); for (int i = 0; i < 5; i++) own.Add(with(3, 9 + i)); Equal(own.OwnLongest, 11.0); Equal(own.OwnOver, 1); Equal(own.Over, 5); Equal(own.Own[2], 1.0); Equal(own.Late, 11.0, "the 198th of 200 frames");
        var edge = new BenchTimes(); edge.Add(new[] { 8.3, 8.31 }); Equal(edge.Over, 1); var none = new BenchTimes(); Equal(none.Longest + none.OwnLongest + none.Median + none.Late, 0.0); Equal(BenchTimes.Middle(new[] { 4.0, 1, 3, 2 }), 2.5);
    }

    private static void S3OnePixelIsSeen()
    {
        byte[] one = new byte[7 * 5 * 4], other = (byte[])one.Clone(); Equal(BenchDifference.Of(one, other, 7).Pixels, 0); other[(3 * 7 + 5) * 4 + 2] = 1; Check(BenchDifference.Of(one, other, 7) is { Pixels: 1, Most: 1, At: { X: 5, Y: 3, Width: 1, Height: 1 } }, "one step of one colour"); other[(1 * 7 + 2) * 4] = 200;
        Check(BenchDifference.Of(one, other, 7) is { Pixels: 2, Most: 200, At: { X: 2, Y: 1, Width: 4, Height: 3 } }, "the place of both"); S3Refused<ArgumentException>(() => BenchDifference.Of(one, new byte[8], 7));
    }

    private static void S3TheBenchReadsWhatItIsAsked()
    {
        BenchAsks none = BenchAsks.Read(""); Check(none is { Style: PlainStyle.Id, Theme: null, Out: null, Costs: false, Frame: false, Show: false } && none.Parts.Count == 0 && none.Text.SequenceEqual(new[] { 1, 1.5 }), "what stands without a word");
        BenchAsks all = BenchAsks.Read(@"style=paper theme=paper parts=el.*,steps text=1.25 out=C:\a folder\x accepted=C:/b drawings=C:/c d beside=graphite costs=1 frame=1 show=1"); Check(all is { Style: "paper", Theme: "paper", Out: @"C:\a folder\x", Accepted: "C:/b", Drawings: "C:/c d", Beside: "graphite", Costs: true, Frame: true, Show: true } && all.Text.Single() == 1.25, all.ToString());
        IReadOnlyList<BenchPart> some = S3Parts.Value.Some(all.Parts); Check(some.Any(part => part.Id == "el.button") && some.Any(part => part.Id == "steps") && !some.Any(part => part.Id == "steps.setup"), "the parts by their names"); Equal(S3Parts.Value.Some(none.Parts).Count, 137);
        foreach (string wrong in new[] { "colour=red", "style=paper style=plain", "text=big", "text=9", "plain" }) S3Refused<FormatException>(() => BenchAsks.Read(wrong)); S3Refused<FormatException>(() => S3Parts.Value.Some(new[] { "stepz" }));
    }

    private static void S3BothHostsReadPlainFromItsFile()
    {
        foreach (string host in new[] { "renderer/shell/project/ShellChrome.cs", "tools/looklab/app/Live/LabFrame.cs" })
        {
            string text = Repo(host); int one = text.IndexOf("new StyleResolver(folder, design, themes, motions)", StringComparison.Ordinal), set = text.IndexOf("PartStyles.Plain = ", StringComparison.Ordinal), baker = text.IndexOf("Baker.Folder = ", StringComparison.Ordinal), frame = text.IndexOf("new ChromeFrame(", StringComparison.Ordinal);
            Check(one > 0 && one < set && set < frame && baker > 0 && baker < frame, host + " makes its frame before it knows the styles"); Check(text.IndexOf("new StyleResolver(", one + 1, StringComparison.Ordinal) < 0, host + " reads the styles twice");
        }
        // What the hosts set gives the look named plain, and one look for one set of tokens.
        Func<TokenSet, MotionTable?, IPartStyle> was = PartStyles.Plain;
        try { StyleResolver styles = S1Styles(); PartStyles.Plain = (tokens, _) => styles.Look(PlainStyle.Id, tokens); TokenSet on = SettingsLook().Resolve(); IPartStyle plain = PartStyles.Plain(on, null); Check(PartStyles.IsPlain(plain) && plain is StyleLook && ReferenceEquals(plain, PartStyles.Plain(on, null)), "plain is another look each time"); }
        finally { PartStyles.Plain = was; }
    }

    private static void S3TheBenchCardIncludesBakerAndNamesMedianLongest()
    {
        // Confirm BenchTimes.OwnLongest is the max of per-step medians, not the real longest across runs.
        var spiked = new BenchTimes();
        for (int i = 0; i < 5; i++) spiked.Add(i == 0 ? new[] { 1.0, 25.0 } : new[] { 1.0, 1.0 });
        Equal((spiked.OwnLongest, spiked.Longest), (1.0, 25.0), "OwnLongest vs Longest");
        // K2BenchUi depends on Godot, so verify its GPU measurement and report labels directly from source.
        string bench = Repo("tools/looklab/app/Live/K2BenchUi.cs");
        Check(bench.Contains("bakedNow = book.Pace.Spent, bakeMs = Math.Max(0, bakedNow - bakedSeen);", StringComparison.Ordinal) && bench.Contains("cards[i] = cardNow + bakeMs;", StringComparison.Ordinal), "Film must add baker GPU time to cards[i]");
        Check(bench.Contains("cardMost = Math.Max(cardMost, Math.Max(top, Math.Max(0, book.Pace.Spent - bakedEnd)));", StringComparison.Ordinal) && bench.Contains("crowdCard = Math.Max(crowdCard, Math.Max(top, Math.Max(0, book.Pace.Spent - bakedEnd)));", StringComparison.Ordinal), "cardMost and crowdCard must fold trailing baker GPU time after Rest");
        Check(!bench.Contains(@"\tits own longest ms\t", StringComparison.Ordinal) && bench.Contains(@"\tits own median longest ms\t", StringComparison.Ordinal), "TSV header must not call OwnLongest 'its own longest ms'");
        Check(bench.Contains("(real longest {F(worst.Longest)} ms)", StringComparison.Ordinal) && bench.Contains("(real longest {F(together.Longest)} ms)", StringComparison.Ordinal), "report must print the real longest beside the median of five runs");
    }
}
