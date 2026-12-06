using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

// ADR-D03, track C (canvas and views): its console tests. Program.cs registers this list once (build step A0); the track
// adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03CTests() => new (string, Action)[]
    {
        ("D03CAnchorPlacesFollowTheStrip", D03CAnchorPlacesFollowTheStrip),
        ("D03CHopfChartReadsTheRingFile", D03CHopfChartReadsTheRingFile),
        ("D03CHopfChartPlacesCellsOnTheirRings", D03CHopfChartPlacesCellsOnTheirRings),
        ("D03CAnchorsInEveryGlobalChart", D03CAnchorsInEveryGlobalChart),
    };

    // C1 (D03-C-18, D03-C-02): the dump's anchors are the strip's anchors as the view's own projection places them, in
    // name order, each with the slot its position stands for; a view that draws nothing, or no projection, lists none;
    // listing them changes nothing.
    private static void D03CAnchorPlacesFollowTheStrip()
    {
        var demo = new SolvingDemo(Atlas);
        SolvingState state = demo.State;
        var project = CoreModel.Projector(() => CoreView.Default(1.5));
        var (target, a, b, wanted) = (state.Target, state.BufferA, state.BufferB, state.WantedAt);
        var listed = CoreModel.AnchorPlaces(state, project);
        var drawn = StripAnchors.Of(state, project);
        Check(drawn.Count > 0, "the sample strip draws no anchor in the default view");
        Equal(string.Join(",", listed.Select(anchor => anchor.Name)), string.Join(",", drawn.Keys.OrderBy(k => k, StringComparer.Ordinal)), "the listed anchors");
        foreach (var anchor in listed)
        {
            var (x, y, onPiece) = drawn[anchor.Name];
            Check(anchor.X == x && anchor.Y == y && anchor.OnPiece == onPiece, $"{anchor.Name}: listed at {anchor.X}, {anchor.Y}, drawn at {x}, {y}");
            Check(anchor.X is >= 0 and <= 1 && anchor.Y is >= 0 and <= 1, $"{anchor.Name} is off the view");
            int? position = anchor.Name switch
            {
                "target" => state.Target, "buffer_a" => state.BufferA, "buffer_b" => state.BufferB, "wanted" => state.WantedAt,
                "next" => state.Next is { } next ? state.Where(next.Piece) : null, _ => null,
            };
            Check(position != null, $"{anchor.Name} has no position");
            Equal(anchor.Slot, CoreModel.Slot(state.Orbit, position!.Value), anchor.Name + "'s slot");
            Check(anchor.Slot is >= 0 and < CorePlaces.Slots, $"{anchor.Name} names slot {anchor.Slot}");
        }
        if (state.Target is int t && project(state.Orbit, t) != null)
            Check(listed.Any(anchor => anchor.Name == "target"), "the Target's anchor is drawn but not listed");
        Check(CoreModel.AnchorPlaces(state, null).Count == 0, "anchors are listed with no projection");
        Check(CoreModel.AnchorPlaces(state, CoreModel.Projector(() => null)).Count == 0, "anchors are listed for a view that is not drawn");
        Check(CoreModel.AnchorPlaces(state, CoreModel.Projector(() => new CoreView(CoreView.Identity, .76, .82, 1.18, 400, 1))).Count == 0,
            "anchors are listed off the pane");
        Check(state == demo.State && state.Target == target && state.BufferA == a && state.BufferB == b && state.WantedAt == wanted,
            "listing the anchors changed the strip");
    }

    private static HopfChart? hopfChart;
    private static HopfChart Hopf => hopfChart ??= HopfChart.Load(Path.Combine(Root, "tools/looklab/fixtures/hopf-rings.json"));
    private static readonly double[] Still = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };

    // C2 (D03-C-12): the chart reads each cell's ring and half-step from the ring file the shell sends as Global's
    // layout, every ring holds 30 cells, and a file of another shape is refused by name.
    private static void D03CHopfChartReadsTheRingFile()
    {
        using var file = JsonDocument.Parse(File.ReadAllText(Path.Combine(Root, "tools/looklab/fixtures/hopf-rings.json")));
        var ringOf = file.RootElement.GetProperty("ringOf").EnumerateArray().Select(v => v.GetInt32()).ToArray();
        var halves = file.RootElement.GetProperty("halfStep").EnumerateArray().Select(v => v.GetInt32()).ToArray();
        for (int cell = 0; cell < HopfChart.Cells; cell++)
            Check(Hopf.RingOf(cell) == ringOf[cell] && Hopf.HalfStep(cell) == halves[cell], $"cell {cell}: ring {Hopf.RingOf(cell)}, half-step {Hopf.HalfStep(cell)}");
        foreach (var ring in Enumerable.Range(0, HopfChart.Rings))
            Equal(Enumerable.Range(0, HopfChart.Cells).Count(cell => Hopf.RingOf(cell) == ring), 30, $"ring {ring}'s cells");
        string good = File.ReadAllText(Path.Combine(Root, "tools/looklab/fixtures/hopf-rings.json"));
        foreach (var (bad, why) in new[]
        {
            (good.Replace("magic600-look-hopf-rings", "magic600-look-other"), "another format"),
            ("{\"format\": \"hopf\", \"J\": [0, 1, 0], \"K\": [0, 0, 1, 0], \"rings\": []}", "three numbers for J"),
        })
        {
            bool refused = false;
            try { HopfChart.Parse(bad); } catch (InvalidDataException) { refused = true; }
            Check(refused, "a ring file with " + why + " was read");
        }
    }

    // C2: a cell's centre lands where the core's chart puts it. On the ring sheet the centre sits at its half-step's
    // column and its ring's row; on the rings each ring's 30 centres lie on one circle of radius 0.28 x 2.62 about their
    // mean, and the 3D spin turns the rings without changing their size.
    private static void D03CHopfChartPlacesCellsOnTheirRings()
    {
        var sheet = Hopf.For(CoreModel, true, Still);
        for (int cell = 0; cell < HopfChart.Cells; cell += 7)
        {
            var (x, y, z) = sheet(cell, CoreModel.CellCentre(cell));
            double wantX = .6 * .68 * (Hopf.HalfStep(cell) / 2.0 - 14.75), wantY = -.6 * .57 * (Hopf.RingOf(cell) - 9.5);
            Check(Math.Abs(x - wantX) < 1e-6 && Math.Abs(y - wantY) < 1e-6 && Math.Abs(z) < 1e-6, $"cell {cell} on the sheet at {x}, {y}, {z}, not {wantX}, {wantY}, 0");
        }
        double[] turned = { 0, -1, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };
        var rings = Hopf.For(CoreModel, false, Still);
        var spun = Hopf.For(CoreModel, false, turned);
        var means = new List<(double X, double Y, double Z)>();
        for (int ring = 0; ring < HopfChart.Rings; ring++)
        {
            var cells = Enumerable.Range(0, HopfChart.Cells).Where(cell => Hopf.RingOf(cell) == ring).ToArray();
            var points = cells.Select(cell => rings(cell, CoreModel.CellCentre(cell))).ToArray();
            var mean = (X: points.Average(p => p.X), Y: points.Average(p => p.Y), Z: points.Average(p => p.Z));
            foreach (var (p, cell) in points.Zip(cells))
            {
                double r = Math.Sqrt((p.X - mean.X) * (p.X - mean.X) + (p.Y - mean.Y) * (p.Y - mean.Y) + (p.Z - mean.Z) * (p.Z - mean.Z));
                Check(Math.Abs(r - .28 * 2.62) < 1e-6, $"cell {cell} lies {r} from ring {ring}'s centre, not {.28 * 2.62}");
                var q = spun(cell, CoreModel.CellCentre(cell));
                Check(Math.Abs(q.X + p.Y) < 1e-9 && Math.Abs(q.Y - p.X) < 1e-9 && Math.Abs(q.Z - p.Z) < 1e-9, $"cell {cell}: the spin did not turn its place");
            }
            Check(means.All(m => Math.Abs(m.X - mean.X) + Math.Abs(m.Y - mean.Y) + Math.Abs(m.Z - mean.Z) > 1e-3), $"ring {ring} shares its centre with another ring");
            means.Add(mean);
        }
    }

    // C2: the strip's anchors are drawn in every Global mode: the chain, the rings and the sheet, each placed by its own
    // projection, so the chart moves them.
    private static void D03CAnchorsInEveryGlobalChart()
    {
        var state = new SolvingDemo(Atlas).State;
        var chain = CoreView.Default(1.5);
        var listed = new Dictionary<string, IReadOnlyList<AnchorPlace>>(StringComparer.Ordinal)
        {
            ["chain"] = CoreModel.AnchorPlaces(state, CoreModel.Projector(() => chain)),
            ["rings"] = CoreModel.AnchorPlaces(state, CoreModel.Projector(() => chain with { Chart = Hopf.For(CoreModel, false, Still) })),
            ["sheet"] = CoreModel.AnchorPlaces(state, CoreModel.Projector(() => chain with { Chart = Hopf.For(CoreModel, true, Still) })),
        };
        foreach (var (mode, anchors) in listed)
        {
            Check(anchors.Count > 0, $"no anchor is drawn on the {mode}");
            Check(anchors.All(a => a.X is >= 0 and <= 1 && a.Y is >= 0 and <= 1), $"an anchor is off the view on the {mode}");
        }
        var target = listed.ToDictionary(pair => pair.Key, pair => pair.Value.FirstOrDefault(a => a.Name == "target"));
        Check(target.Values.All(a => a != null), "the Target's anchor is missing in a chart");
        Check(Math.Abs(target["rings"]!.X - target["chain"]!.X) + Math.Abs(target["rings"]!.Y - target["chain"]!.Y) > 1e-6
            && Math.Abs(target["sheet"]!.X - target["rings"]!.X) + Math.Abs(target["sheet"]!.Y - target["rings"]!.Y) > 1e-6,
            "the chart does not move the Target's anchor");
    }
}
