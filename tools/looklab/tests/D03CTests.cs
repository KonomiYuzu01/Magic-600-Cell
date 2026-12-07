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
        ("D03CConflictsBreakThroughEveryFocusLayer", D03CConflictsBreakThroughEveryFocusLayer),
        ("D03CSampleMapIsSampleDataOfABoundState", D03CSampleMapIsSampleDataOfABoundState),
        ("D03CSampleDraftFeedsUncheckedAndStale", D03CSampleDraftFeedsUncheckedAndStale),
        ("D03CStatusLineNamesTheHoveredSticker", D03CStatusLineNamesTheHoveredSticker),
        ("D03CCameraLinkRowSwitchesTheLink", D03CCameraLinkRowSwitchesTheLink),
        ("ShellEchoKeepsItsColours", ShellEchoKeepsItsColours),
        ("D03CResidualsRowOpensTheOrbitsCell", D03CResidualsRowOpensTheOrbitsCell),
        ("D03C8TheBlockMapInTheViews", D03C8TheBlockMapInTheViews),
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

    // C3 (D03-C-11): under every focus layer a protection conflict stays fully visible (never dimmed or hidden), a member
    // stays drawn and every other piece is outside the pane; the rule reads its inputs and changes none of them.
    private static void D03CConflictsBreakThroughEveryFocusLayer()
    {
        const int pieces = 2000;
        var conflicts = new HashSet<int> { 3, 17, 640, 1999 };
        foreach (var (layer, index) in FocusLayers.Layers.Select((layer, index) => (layer, index)))
        {
            bool Member(int piece) => (piece * 7 + index) % 5 == 0;
            var outside = StatusPatterns.Outside(pieces, Member, conflicts.Contains);
            Equal(outside.Length, pieces, layer.Id + ": the mask's length");
            for (int piece = 0; piece < pieces; piece++)
            {
                bool want = !Member(piece) && !conflicts.Contains(piece);
                Check(outside[piece] == want, $"{layer.Id}: piece {piece} (member {Member(piece)}, conflict {conflicts.Contains(piece)}) outside {outside[piece]}");
            }
            Check(conflicts.All(piece => !outside[piece]), layer.Id + ": a conflict is dimmed or hidden");
        }
        Check(conflicts.SetEquals(new[] { 3, 17, 640, 1999 }), "the rule changed the conflicts");
        var none = StatusPatterns.Outside(pieces, _ => false, _ => false);
        Check(none.All(o => o), "with no member and no conflict every piece is outside");
    }

    private static StatusPatterns.SampleMap SampleMap => StatusPatterns.ReadSampleMap(Read("data/samples/d03/status-sample-map.json"), CorePlaces.Pieces);

    // C3 (D03-C-13): the sample status map is labelled as sample, names a sample state of the Jumble samples and lists
    // distinct valid pieces; a map without its label, with an empty or repeated list or a piece out of range is refused.
    private static void D03CSampleMapIsSampleDataOfABoundState()
    {
        var map = SampleMap;
        using (var states = JsonDocument.Parse(Read("data/samples/jumble/states.json")))
            Check(states.RootElement.GetProperty("states").EnumerateArray().Any(row => row.GetProperty("state").GetString() == map.State),
                $"the map names {map.State}, which is not a Jumble sample state");
        Check(map.Moves.Count > 0 && map.Stale.Length > 0, "the map names no pieces");
        string good = Read("data/samples/d03/status-sample-map.json");
        foreach (var (bad, why) in new[]
        {
            (good.Replace("\"sample\": true", "\"sample\": false"), "no sample label"),
            (good.Replace("magic600-d03-status-sample/1", "magic600-status-fixture/1"), "another format"),
            ("{\"format\": \"magic600-d03-status-sample/1\", \"sample\": true, \"state\": \"wj-ia-300\", \"moves\": [[1, 1]], \"stale\": [2]}", "a repeated piece"),
            ("{\"format\": \"magic600-d03-status-sample/1\", \"sample\": true, \"state\": \"wj-ia-300\", \"moves\": [[]], \"stale\": [2]}", "an empty move"),
            ("{\"format\": \"magic600-d03-status-sample/1\", \"sample\": true, \"state\": \"wj-ia-300\", \"moves\": [[177120]], \"stale\": [2]}", "a piece out of range"),
            ("{\"format\": \"magic600-d03-status-sample/1\", \"sample\": true, \"state\": \"\", \"moves\": [[1]], \"stale\": [2]}", "no state"),
        })
        {
            bool refused = false;
            try { StatusPatterns.ReadSampleMap(bad, CorePlaces.Pieces); } catch (InvalidDataException) { refused = true; }
            Check(refused, "a sample map with " + why + " was read");
        }
    }

    // C3 (D03-C-13, D03-P-10 part): the sample draft's preview feeds the patterns as the repair's does. Ready: its moves'
    // pieces move; at a prefix the prefix's pieces are an unchecked prefix; stale: the map's stale pieces; impossible,
    // refused, empty or none: nothing. The feed reads the preview and changes nothing.
    private static void D03CSampleDraftFeedsUncheckedAndStale()
    {
        var map = SampleMap;
        const int pieces = CorePlaces.Pieces;
        Preview Draft(PreviewStatus status, int moves, bool wholeOnly = false) =>
            new(1, "draft", "draft", Enumerable.Range(0, moves).Select(i => "R" + i).ToArray(), status, null, Array.Empty<OrbitEffect>(), "")
            { WholeOnly = wholeOnly };
        int[] On(byte[]? mask) => mask == null ? Array.Empty<int>() : Enumerable.Range(0, pieces).Where(p => mask[p] > 0).ToArray();
        int[] Union(int moves) => Enumerable.Range(0, moves).SelectMany(i => map.Moves[i % map.Moves.Count]).Distinct().OrderBy(p => p).ToArray();

        Check(StatusPatterns.SampleFeed(map, null, 0, pieces) == default, "no preview fed the patterns");
        var whole = Draft(PreviewStatus.Ready, 3);
        var fed = StatusPatterns.SampleFeed(map, whole, 3, pieces);
        Check(On(fed.Moving).SequenceEqual(Union(3)) && fed.Unchecked == null && fed.Stale == null, "a whole ready preview does not move its moves' pieces only");
        var prefix = StatusPatterns.SampleFeed(map, whole, 1, pieces);
        Check(On(prefix.Unchecked).SequenceEqual(Union(1)) && On(prefix.Moving).SequenceEqual(Union(3)) && prefix.Stale == null,
            "a prefix does not mark its own moves' pieces as an unchecked prefix");
        Check(StatusPatterns.SampleFeed(map, whole, 0, pieces).Unchecked == null, "the scrub at the start marks a prefix");
        Check(StatusPatterns.SampleFeed(map, Draft(PreviewStatus.Ready, 3, wholeOnly: true), 1, pieces).Unchecked == null, "a whole-only preview marks a prefix");
        var stale = StatusPatterns.SampleFeed(map, Draft(PreviewStatus.Stale, 3), 1, pieces);
        Check(On(stale.Stale).SequenceEqual(map.Stale.OrderBy(p => p)) && stale.Moving == null && stale.Unchecked == null, "a stale preview does not mark the stale pieces only");
        foreach (var status in new[] { PreviewStatus.Impossible, PreviewStatus.Refused })
            Check(StatusPatterns.SampleFeed(map, Draft(status, 2), 1, pieces) == default, status + " fed the patterns");
        Check(StatusPatterns.SampleFeed(map, Draft(PreviewStatus.Ready, 0), 0, pieces) == default, "an empty preview fed the patterns");
        // Through the shared status rule, a prefix shows as the unchecked prefix and not as a preview.
        var statuses = StatusPatterns.PreviewStatuses(pieces, Array.Empty<int>(), null, prefix);
        Check(statuses[StatusPatterns.UncheckedPrefix - 1]!.SequenceEqual(Union(1)) && statuses[StatusPatterns.Preview - 1] == null,
            "the prefix's feed does not draw as the unchecked prefix pattern");
        Check(whole.Status == PreviewStatus.Ready && whole.Moves.Count == 3, "the feed changed the preview");
    }

    // C5 (D03-F-02 part): the status line's head names the sticker under the pointer in the inspector's words; the
    // host's own word for a view (not drawn) wins; with nothing under the pointer the line says nothing is hovered.
    private static void D03CStatusLineNamesTheHoveredSticker()
    {
        Equal(StatusLine.PickName(12, 900, 2), "piece 12 · sticker 900 · cell 2", "a hovered sticker's name");
        Equal(StatusLine.PickName(12, 900, null), "piece 12 · sticker 900 · off lattice", "an off-lattice sticker's name");
        Equal(StatusLine.PickName(7, 41, 0), new PieceInspection(7, 41, 0, false, null).Line, "the inspector's words");
        string hovered = StatusLine.Compose(StatusLine.Hovered(null, StatusLine.PickName(7, 41, 0)), new[] { "J K L: twist" }, "revision 3");
        Check(hovered.StartsWith("piece 7 · sticker 41 · cell 0" + StatusLine.Separator, StringComparison.Ordinal), "the line does not open with the hover: " + hovered);
        Equal(StatusLine.Hovered("not drawn", StatusLine.PickName(7, 41, 0)), "not drawn", "the host's word for the view");
        Check(StatusLine.Compose(StatusLine.Hovered(null, null), Array.Empty<string>(), null).StartsWith("nothing hovered", StringComparison.Ordinal),
            "with nothing hovered the line does not say so");
    }

    // C7 (D03-C-04 part): camera.link is a draft row with no key and the link mark's own words; on and off set the link,
    // no argument toggles it, any other argument is refused with Explore's words for the same rule; the mark follows.
    private static void D03CCameraLinkRowSwitchesTheLink()
    {
        Equal(ViewLink.Next(true, null), (bool?)false, "no argument toggles a linked rotation");
        Equal(ViewLink.Next(false, null), (bool?)true, "no argument toggles an unlinked rotation");
        foreach (bool from in new[] { true, false })
        {
            Equal(ViewLink.Next(from, "on"), (bool?)true, "on links");
            Equal(ViewLink.Next(from, "true"), (bool?)true, "true links");
            Equal(ViewLink.Next(from, "off"), (bool?)false, "off unlinks");
            Equal(ViewLink.Next(from, "false"), (bool?)false, "false unlinks");
            Equal(ViewLink.Next(from, "sideways"), (bool?)null, "a wrong argument is not refused");
        }
        Check(ViewLink.ArgumentReason(null) == null && ViewLink.ArgumentReason("off") == null, "a good argument is refused");
        Equal(ViewLink.ArgumentReason("sideways"), ExploreState.ArgumentReason("sideways"), "the refusal's words");
        Equal(ViewLink.Of(true)!.Text, ViewLink.Linked, "the linked mark's word");
        Equal(ViewLink.Of(false)!.Text, ViewLink.Unlinked, "the unlinked mark's word");
        Check(ViewLink.Of(false)!.Glyph == ViewLink.Of(true)!.Glyph, "the mark changes its glyph with the link");
        using var rows = JsonDocument.Parse(Read("data/design/command-rows-d03.json"));
        var row = rows.RootElement.GetProperty("commands").EnumerateArray().Single(r => r.GetProperty("id").GetString() == ViewLink.Row);
        Check(!row.TryGetProperty("key", out _) && !row.TryGetProperty("keys", out _), "camera.link carries a default key");
    }

    // C6 (D03-P-11): the shell's input echo names its colours, with exactly the values it has always drawn (a black
    // backdrop at 0.75, white text), with D02 on or off and with or without the chrome.
    private static void ShellEchoKeepsItsColours()
    {
        var (back, backAlpha) = EchoColours.Of(EchoColours.Backdrop);
        var (text, textAlpha) = EchoColours.Of(EchoColours.Text);
        Check(back == new Rgb(0, 0, 0) && backAlpha == 0.75f, "the echo's backdrop changed: " + back + " at " + backAlpha);
        Check(text == new Rgb(1, 1, 1) && textAlpha == 1f, "the echo's text colour changed: " + text + " at " + textAlpha);
        bool refused = false;
        try { EchoColours.Of("echo.other"); } catch (ArgumentOutOfRangeException) { refused = true; }
        Check(refused, "the echo answers a colour it does not have");
    }

    // The LV3 card's view.residuals: no argument names the working orbit; O07 or 7 names orbit 7; an orbit outside the
    // atlas is refused with the orbit switch's own words, and nothing else is.
    private static void D03CResidualsRowOpensTheOrbitsCell()
    {
        Equal(ResidualsView.Orbit(12, null), (int?)12, "no argument: the working orbit");
        Equal(ResidualsView.Orbit(12, "O07"), (int?)7, "O07");
        Equal(ResidualsView.Orbit(12, "7"), (int?)7, "7");
        Equal(ResidualsView.Orbit(12, "O34"), (int?)(OrbitAtlas.Count - 1), "the last orbit");
        foreach (string bad in new[] { "O35", "O99", "-1", "seven", "" })
        {
            Equal(ResidualsView.Orbit(12, bad), (int?)null, "orbit " + bad);
            Equal(ResidualsView.ArgumentReason(bad), ResidualsView.NoOrbit, "the refusal of " + bad);
        }
        Check(ResidualsView.ArgumentReason(null) == null && ResidualsView.ArgumentReason("O07") == null, "a good argument is refused");
        var demo = new SolvingDemo(Atlas);
        Equal(demo.SwitchOrbit("O99"), ResidualsView.NoOrbit, "the orbit switch's own words");
    }

    // C8 (ADR-D03.21, .27; T3-Q1 (A), T2-Q5 (1); D03-C-14, the view half): the block map as a view draws it. Global
    // outlines only the active block and gives every other block one anchor, on its first member the view shows; Local
    // outlines each block it shows a member of and anchors none. A mark sits on the position that holds its piece now.
    // The map reads the state and changes nothing, and with no projection it draws nothing.
    private static void D03C8TheBlockMapInTheViews()
    {
        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State; int orbit = state.Orbit;
        IReadOnlyDictionary<int, int> displaced = state.Displaced(orbit);
        Check(displaced.Count > 0, "the sample state has no displaced piece");
        KeyValuePair<int, int> moved = displaced.First(); int away = moved.Value, at = moved.Key;
        int[] still = Enumerable.Range(0, state.Facts.Pieces).Where(piece => !displaced.ContainsKey(piece) && !displaced.Values.Contains(piece)).Take(5).ToArray();
        Equal(still.Length, 5, "the sample orbit's pieces at home");
        Equal(BlockPlaces.Where(state, orbit, away), at, "a displaced piece's position");
        Equal(BlockPlaces.Where(state, orbit, still[0]), still[0], "a home piece's position");

        // A view that shows the working orbit, apart from two positions.
        var hidden = new HashSet<int> { still[1], still[3] };
        (double X, double Y) Place(int position) => (position / 20000.0, .25 + position / 40000.0);
        Func<int, int, (double X, double Y)?> project = (o, position) =>
        {
            if (o != orbit || hidden.Contains(position)) return null;
            return Place(position);
        };
        var set = new BlockSet(state.Atlas);
        Block corner = set.Define("Corner block", orbit, away, still[0]), edge = set.Define("Edge block", orbit, still[1], still[2]);
        set.Define("Lost block", orbit, still[3]);
        Block home = set.Home(orbit);
        Equal(set.Add(home, orbit, still[4]), null, "the Home block's piece");
        string before = TruthText.Write(state, false);

        // Global, with the Corner block active: its two members outlined, then one anchor for each other block the view
        // shows a member of. The Edge block's first member is hidden, so its anchor sits on the second; the Lost block has none.
        IReadOnlyList<BlockMark> inGlobal = BlockPlaces.Of(set.Global(corner), state, project);
        Sequence(inGlobal.Select(mark => (mark.Block, mark.Outlined, mark.Piece)),
            new[] { ("Corner block", true, away), ("Corner block", true, still[0]), ("Edge block", false, still[2]), (home.Name, false, still[4]) }, "Global's marks");
        Sequence(inGlobal.Select(mark => (mark.X, mark.Y)), new[] { Place(at), Place(still[0]), Place(still[2]), Place(still[4]) }, "the marks' places");
        Sequence(inGlobal.Select(mark => mark.Kind), new[] { BlockKind.Named, BlockKind.Named, BlockKind.Named, BlockKind.Home }, "the marks' kinds");
        // With the Home block active (the default), it alone is outlined.
        IReadOnlyList<BlockMark> byDefault = BlockPlaces.Of(set.Global(set.Active(null, orbit)), state, project);
        Sequence(byDefault.Select(mark => (mark.Block, mark.Outlined, mark.Piece)),
            new[] { (home.Name, true, still[4]), ("Corner block", false, away), ("Edge block", false, still[2]) }, "Global's marks by default");

        // Local: every block it shows a member of is outlined, by the members it shows; none is anchored.
        IReadOnlyList<BlockMark> inLocal = BlockPlaces.Of(set.Local((o, piece) => project(o, BlockPlaces.Where(state, o, piece)) != null), state, project);
        Sequence(inLocal.Select(mark => (mark.Block, mark.Outlined, mark.Piece)),
            new[] { ("Corner block", true, away), ("Corner block", true, still[0]), ("Edge block", true, still[2]), (home.Name, true, still[4]) }, "Local's marks");

        // One box for each outlined block, round its members' places; a block of one shown member has a box of no size.
        IReadOnlyList<BlockBox> boxes = BlockPlaces.Boxes(inGlobal);
        Equal(boxes.Count, 1, "Global's outlines");
        (double X, double Y) a = Place(at), b = Place(still[0]);
        Equal(boxes[0], new BlockBox("Corner block", BlockKind.Named, Math.Min(a.X, b.X), Math.Min(a.Y, b.Y), Math.Abs(a.X - b.X), Math.Abs(a.Y - b.Y)), "the Corner block's box");
        Sequence(BlockPlaces.Boxes(inLocal).Select(box => (box.Block, box.Width == 0 && box.Height == 0)),
            new[] { ("Corner block", false), ("Edge block", true), (home.Name, true) }, "Local's outlines");

        // No projection, no map; and the map changed nothing.
        Equal(BlockPlaces.Of(set.Global(corner), state, null).Count, 0, "a view with no projection");
        Equal(TruthText.Write(state, false), before, "the block map changed the state");

        // Each kind draws ADR-D01.77's outline placeholder, and the layer draws with those alone.
        foreach (BlockKind kind in new[] { BlockKind.Home, BlockKind.Named })
            Check(InstrumentPlaceholders.Resolve(BlockPlaces.Role(kind)) is { Form: PlaceholderForm.Outline }, kind + " has no outline placeholder");
        string layer = Read("app/Chrome/Ui/BlockLayer.cs");
        Check(layer.Contains("InstrumentGlyphs.Outline(this, region, BlockPlaces.Role(box.Kind), t);", StringComparison.Ordinal)
            && layer.Contains("BlockPlaces.Role(mark.Kind), t);", StringComparison.Ordinal), "the layer does not draw the placeholders");
    }
}
