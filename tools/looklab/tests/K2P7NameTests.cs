using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2, P7-05: cap cell notation (C1 to C600) and the repair list's three named turn columns
// (ADR-D02.12, .16, .30, .32 as amended on 24 December 2026; notation.md).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P7NameTests() => new (string, Action)[]
    {
        (nameof(K2P7CapCellRoundTripAndRefusals), K2P7CapCellRoundTripAndRefusals),
        (nameof(K2P7ScreenShowsCellEverywhere), K2P7ScreenShowsCellEverywhere),
        (nameof(K2P7InternalIdsUnchangedForHost), K2P7InternalIdsUnchangedForHost),
        (nameof(K2P7RepairListColumnsAndIdentityLastTurn), K2P7RepairListColumnsAndIdentityLastTurn),
        (nameof(K2P7TurnsFromPinnedMenuNeverGuessed), K2P7TurnsFromPinnedMenuNeverGuessed),
    };

    // Point 1: all 600 caps write to C1..C600 and read back to 0..599; accepted forms from notation.md read back;
    // every invalid form is refused with one plain sentence naming what is accepted.
    private static void K2P7CapCellRoundTripAndRefusals()
    {
        Equal(CapNaming.Cell(0), "C1", "cap 0 writes as C1");
        Equal(CapNaming.Cell(57), "C58", "cap 57 writes as C58");
        Equal(CapNaming.Cell(599), "C600", "cap 599 writes as C600");
        for (int id = 0; id < CapLayout.Caps; id++)
        {
            string cell = CapNaming.Cell(id);
            Equal(cell, "C" + (id + 1).ToString(CultureInfo.InvariantCulture), "cap " + id + " cell name");
            var (parsed, error) = CapNaming.Parse(cell);
            Equal(parsed, (int?)id, "round-trip parse of " + cell);
            Equal(error, null, "round-trip error of " + cell);
            Equal(CapNaming.Typed(cell), (int?)id, "Typed of " + cell);
        }
        // Accepted forms per notation.md §4.2, §4.5: case-insensitive C, outer spaces and tabs.
        foreach ((string text, int want) in new[] { ("c1", 0), ("c58", 57), ("c600", 599), (" C58 ", 57), ("\tc58\t", 57) })
        {
            var (parsed, error) = CapNaming.Parse(text);
            Equal(parsed, (int?)want, "accepted form: " + text);
            Equal(error, null, "accepted form error: " + text);
        }
        // Refused forms per TASK.md point 1 and notation.md §4.1, §4.2, §4.5 (bare numbers and leading zeros refused).
        string[] refused =
        {
            null!, "", "   ", "\t",
            "0", "58", "600", "601",
            "C0", "C601", "C01", "C013", "C058",
            "+58", "-1", "C+58", "C-1", "-C58",
            "D58", "A1", "C", "cap C58", "cap 58", "C 58", "C58.bad", "C58x", "C58\n",
            "\u042158", "C\u0665\u0668", "C\uff15\uff18",
            "C999999999999999999999999999999", "C2147483648", "C1000",
        };
        foreach (string? bad in refused)
        {
            var (parsed, error) = CapNaming.Parse(bad);
            Equal(parsed, (int?)null, "refused form parsed: " + (bad ?? "<null>"));
            Check(error == CapNaming.BadCap && error.Contains("caps are C1 to C600", StringComparison.Ordinal)
                && error.EndsWith(".", StringComparison.Ordinal) && error.Count(c => c == '.') == 1 && !error.Contains('\n'),
                "refusal is not one plain sentence naming C1 to C600: " + error);
        }
        foreach (int outOfRange in new[] { -1, 600 })
        {
            bool threw = false;
            try { CapNaming.Cell(outOfRange); } catch (ArgumentOutOfRangeException) { threw = true; }
            Check(threw, "CapNaming.Cell accepted out-of-range id " + outOfRange);
        }
    }

    // Point 2: every screen surface shows caps as C1..C600, never raw IDs, and copied cell names read back.
    private static void K2P7ScreenShowsCellEverywhere()
    {
        CapMapModel map = Rim("wj-ia-300");
        CapLayout layout = CapLayout.Read(Read("data/samples/jumble/cap-layout.json"));
        // Prompt: labels, narrowing, exact accept, and refusal.
        var prompt = new CapPrompt(() => map, c => CapNaming.Refusal(c, true, 57));
        Equal(prompt.Rows[0].Label.Split(" · ")[0], "cap C1", "prompt row 0");
        Equal(prompt.Rows[57].Label.Split(" · ")[0], "cap C58", "prompt row 57");
        Equal(prompt.Rows[599].Label.Split(" · ")[0], "cap C600", "prompt row 599");
        Equal(prompt.Rows[57].Refusal, "cap C58 is already named; F1 › jumble.cap.unname un-names it", "prompt already-named refusal");
        prompt.Type("C58");
        Check(prompt.Rows.Select(r => r.Cap).SequenceEqual(new[] { 57 }.Concat(Enumerable.Range(579, 10))), "prompt C58 narrowing");
        prompt.Type("58");
        Check(prompt.Rows.Count == 0 && prompt.Accept() == null && prompt.Said!.Contains("caps are C1 to C600", StringComparison.Ordinal), "prompt refuses bare 58");
        // Local default hint readout.
        var local = new LocalCap();
        local.Follow(null, true);
        Check(local.Words("hint")!.StartsWith("Local shows cap C1 by default;", StringComparison.Ordinal), "default local readout");
        local.Follow(57, true);
        local.Follow(null, true);
        Check(local.Words("hint")!.StartsWith("Local shows cap C58, the cap named last;", StringComparison.Ordinal), "last local readout");
        // Refusals and Tier 1 / Tier 2 / Readout / Tooltip.
        Check(CapNaming.Refusal(600, true, null)!.Contains("caps are C1 to C600", StringComparison.Ordinal), "out-of-range refusal");
        var (kind, id, _) = CapFacts.Tier1(map, 57);
        Equal(kind + " " + id, "cap C58", "Tier 1 cap");
        Equal(CapNaming.Parse(id).Cap, (int?)57, "copied Tier 1 cell reads back");
        var tier2 = CapFacts.Tier2(map, layout, map.Readout(57));
        Equal(tier2.Single(f => f.Label == "cap").Fact, "C58", "Tier 2 cap");
        Equal(CapNaming.Parse(tier2.Single(f => f.Label == "cap").Fact).Cap, (int?)57, "copied Tier 2 cell reads back");
        var readout = new CapReadout(57, Numeral.Of(1), Numeral.Of(2), Numeral.Of(3), Numeral.Of(4), Numeral.Of(5), Numeral.Of(0));
        Equal(readout.Slots("seams")[0].Words, "cap C58", "border readout cap slot");
        Equal(CapNaming.Parse(readout.Slots("seams")[0].Shown).Cap, (int?)57, "copied readout cell reads back");
        // Palette argument form and reader.
        ArgumentForm form = SampleArguments.Form("jumble.cap.name")!;
        Equal(form.Words, "a cap C###", "palette argument words");
        Equal(form.Example, "C###", "palette argument example");
        Equal(ArgumentReader.Read(ArgumentReader.CapNumber, "c58"), "C58", "palette reader normalizes c58");
        Equal(ArgumentReader.Read(ArgumentReader.CapNumber, "58"), null, "palette reader refuses bare 58");
        Equal(ArgumentReader.Read(ArgumentReader.CapNumber, "C###"), null, "palette reader refuses schematic example");
        // Cap map click text.
        Equal(CapLayout.Clicked("C58"), (int?)57, "cap map click C58");
        Equal(CapLayout.Clicked("cap C58"), (int?)57, "cap map click cap C58");
        Equal(CapLayout.Clicked("57"), (int?)null, "cap map click refuses bare 57");
        // Cut slice, raw view, overlay.
        var slice = new CutSlice();
        Check(!slice.Press(57, null) && slice.Refusal!.StartsWith("Cap C58 is blocked:", StringComparison.Ordinal), "slice refusal");
        Check(slice.Line(57, true, false).StartsWith("Cut slice at cap C58:", StringComparison.Ordinal), "slice unnamed line");
        Check(slice.Line(57, true, true).StartsWith("Cut slice at cap C58 (blocked):", StringComparison.Ordinal), "slice blocked line");
        var raw = new RawView(); raw.Toggle();
        Check(raw.Line(57).StartsWith("Raw view at cap C58:", StringComparison.Ordinal), "raw view line");
        OverlayView overlay = JumbleOverlay.Of(0, Read("data/samples/jumble/wj-ia-300/cap-0.json"), 177_120);
        Check(JumbleOverlay.Words(overlay, 0).StartsWith("Cut of cap C1 · ", StringComparison.Ordinal), "overlay line");
        // Neighbouring cap lists (CapCovers & CoversInspect).
        CapCovers covers = CapCovers.FromRecord(Read("data/samples/jumble/wj-ia-300/cap-150.json"))!;
        Check(covers.DomainLine().StartsWith("The 80 caps that meet cap C151", StringComparison.Ordinal), "covers domain line");
        Sequence(covers.Columns(), new[] { "cap", "covers C151", "C151 covers" }, "covers table columns");
        Check(covers.Table().Select(r => CapNaming.Parse(r[0]).Cap!.Value).SequenceEqual(covers.Domain), "covers table cells round-trip");
        var inspect = new CoversInspect(); inspect.Hover(8);
        Check(inspect.Line(map).StartsWith("cap C9 · ", StringComparison.Ordinal), "covers inspect line");
        // Kept twist checks, key map grip header, pinned cards, piece filter.
        Equal(KeptChecks.Glyph(57, 12), "C58·12", "kept checks glyph");
        var grip = new GripFrame();
        grip.Set(57, 0, new[] { new GripOrder(0, Array.Empty<GripMark>(), Array.Empty<GripKey>()) });
        Check(KeyMapModel.Header("default", new[] { Keymap.Global }, false, false, false, grip).EndsWith("grip: cap C58, frame 0", StringComparison.Ordinal), "keymap grip header");
        var cards = new PinnedCards(); cards.Pin(57);
        Equal(cards.Cards[0].Title, "Cap C58", "pinned card default title");
        var (expr, filterError) = FilterParser.Parse("inside-a-cap C58 and height >= 2", 2);
        Check(filterError == null && expr != null && expr.Text == "inside-a-cap C58 and height >= 2", "piece filter cell name");
        Check(FilterParser.Parse("inside-a-cap 57", 2).Expr == null, "piece filter refuses bare 57");
        // Repair list empty line and mismatch error.
        string record150 = Read("data/samples/jumble/wj-ia-300/cap-150.json");
        var emptied = JsonNode.Parse(record150)!["repair_list"]!["completed"]!;
        emptied["rows"] = new JsonArray();
        RepairListModel emptyList = RepairListModel.Read(JsonDocument.Parse(emptied.ToJsonString()).RootElement, 300);
        Equal(emptyList.EmptyLine(), "Cap C151, rev 300: no repair lowers N (177 of 177 pairs tried)", "repair empty line");
    }

    // Point 3: internal commands, records, host requests, and B8.json keep raw cap IDs (57 for C58).
    private static void K2P7InternalIdsUnchangedForHost()
    {
        var (parsed, error) = CapNaming.Parse("C58");
        Equal(error, null, "parse C58 error");
        Equal(parsed, (int?)57, "C58 maps to raw cap ID 57");
        var naming = new CapNaming();
        Check(naming.Name(parsed!.Value), "naming cap 57");
        var jobs = new CapJobs(naming);
        Check(jobs.Request(JumbleSlots.Ids[0], 1, "d"), "job request started");
        ToolSlot slot = jobs.Slots[JumbleSlots.Ids[0]];
        var cov = new Coverage("57", 1, "m", "t", "c", 1, 1);
        Check(!slot.Finish(new ToolResult(1, "d", "{\"cap\":58}", JobEnd.Completed, cov)), "host request used cell 58 instead of cap ID 57");
        Check(slot.Finish(new ToolResult(1, "d", "{\"cap\":57}", JobEnd.Completed, cov)), "host request keeps raw cap ID 57");
        // WordCommit.Args sends raw cap ID 57 to the host.
        var row = new RepairRow(1, 1, 91, 50, 1, -434);
        var letters = row.Witness(57).Select(l => new Letter(l.Cap, l.Item)).ToArray();
        string args = WordCommit.Args(letters, letters.Select(l => "{\"menu\":{\"order\":" + l.Item + "}}").ToArray(), "null", "after", Array.Empty<int>());
        using (JsonDocument call = JsonDocument.Parse(args))
        {
            var sent = call.RootElement.GetProperty("letters").EnumerateArray().Select(e => e.GetProperty("cap").GetInt32()).ToArray();
            Sequence(sent, new[] { 57, 91, 57 }, "word commit sends raw cap IDs");
        }
        // Reference script B8.json keeps raw operand 57 while M8's brief shows cap C58.
        using JsonDocument b8 = JsonDocument.Parse(File.ReadAllText(Path.Combine(Root, "renderer/shell/k2_reference/scripts/B8.json")));
        Equal(b8.RootElement.GetProperty("operands").GetProperty("cap").GetProperty("value").GetInt32(), 57, "B8.json keeps raw operand 57");
        using JsonDocument tasks = JsonDocument.Parse(File.ReadAllText(Path.Combine(Root, "renderer/shell/k2_reference/tasks.json")));
        string brief = tasks.RootElement.GetProperty("tasks").EnumerateArray().Single(t => t.GetProperty("id").GetString() == "M8").GetProperty("brief").GetString()!;
        Check(brief.Contains("cap C58", StringComparison.Ordinal) && !brief.Contains("cap 57", StringComparison.Ordinal), "M8 brief says cap C58: " + brief);
    }

    // Point 4: five columns (#, first turn, neighbour's turn, last turn, ΔN); 3-twist and 2-twist formatting;
    // identity last turn written in words; row order, count, records and unfocused open state preserved.
    private static void K2P7RepairListColumnsAndIdentityLastTurn()
    {
        Sequence(RepairListModel.Columns, new[] { "#", "first turn", "neighbour's turn", "last turn", "ΔN" }, "repair list columns");
        string record150 = Read("data/samples/jumble/wj-ia-300/cap-150.json");
        RepairListModel list150 = RepairListModel.From(record150, 300)!;
        Equal(list150.Focused, (int?)null, "no row preselected on open");
        // Row 1 of cap 150 (C151): [x=1, d=91 (C92), y=50, z=1, ΔN=-434].
        Sequence(list150.Cells(list150.Rows[0]), new[] { "1", "C151(ad)(bc)", "C92(0ca) 120°", "C151(ad)(bc)", "-434" }, "3-twist row cells");
        // Row order, count, and underlying records match raw JSON verbatim.
        using (JsonDocument doc = JsonDocument.Parse(record150))
        {
            var raw = doc.RootElement.GetProperty("repair_list").GetProperty("completed").GetProperty("rows").EnumerateArray().ToArray();
            Equal(list150.Rows.Count, raw.Length, "row count preserved");
            for (int i = 0; i < raw.Length; i++)
                Equal(list150.Rows[i], new RepairRow(i + 1, raw[i][0].GetInt32(), raw[i][1].GetInt32(), raw[i][2].GetInt32(), raw[i][3].GetInt32(), raw[i][4].GetInt64()), "record row " + (i + 1));
        }
        // Cap 91 (C92) two-twist row [x=14, d=227 (C228), y=25, z=0, ΔN=-904]: identity last turn says so in words.
        string record91 = Read("data/samples/jumble/wj-ia-300/cap-91.json");
        RepairListModel list91 = RepairListModel.From(record91, 300)!;
        RepairRow two = list91.Rows.First(r => r.TwoTwist);
        Equal((two.X, two.D, two.Y, two.Z, two.DeltaN), (14, 227, 25, 0, -904L), "first two-twist record in cap-91");
        var cells = list91.Cells(two);
        Sequence(cells, new[] { two.Number.ToString(CultureInfo.InvariantCulture), "C92(0a)(cd) 180°", "C228(0c)(bd) 180°", "no third turn", "-904" }, "2-twist row cells");
        Check(!string.IsNullOrWhiteSpace(cells[3]) && cells[3] != "0", "identity last turn is written in words and not empty");
    }

    // Point 5: turns come from the pinned menu I_a (matching rust/c600-names/src/turns.rs) and never guess under another menu or pin.
    private static void K2P7TurnsFromPinnedMenuNeverGuessed()
    {
        string rust = File.ReadAllText(Path.Combine(Root, "rust/c600-names/src/turns.rs"));
        Match block = Regex.Match(rust, @"const ITEMS: \[.*?\] = \[(.*?)\];", RegexOptions.Singleline);
        Check(block.Success, "could not read ITEMS from rust/c600-names/src/turns.rs");
        var expected = Regex.Matches(block.Groups[1].Value, @"\(""([^""]*)"",\s*(\d+)\)")
            .Select(m => (Cycles: m.Groups[1].Value, Angle: int.Parse(m.Groups[2].Value, CultureInfo.InvariantCulture))).ToArray();
        Equal(expected.Length, 60, "pinned menu item count");
        Equal(PinnedMenu.Turn(57, 0, PinnedMenu.Identity, PinnedMenu.Pin), "no turn at C58", "item 0");
        for (int item = 1; item < 60; item++)
        {
            var (cycles, angle) = expected[item];
            string want = cycles.Contains('0', StringComparison.Ordinal)
                ? "C58" + cycles + " " + angle.ToString(CultureInfo.InvariantCulture) + "°"
                : "C58" + cycles;
            Equal(PinnedMenu.Turn(57, item, PinnedMenu.Identity, PinnedMenu.Pin), want, "pinned item " + item);
        }
        // Under another menu identity, another order pin, or missing menu/pin: keep the item number, never guess.
        Equal(PinnedMenu.Turn(150, 1, "other-menu", PinnedMenu.Pin), "C151 item 1", "other menu identity falls back");
        Equal(PinnedMenu.Turn(91, 50, PinnedMenu.Identity, "other-pin"), "C92 item 50", "other order pin falls back");
        Equal(PinnedMenu.Turn(91, 50, null, null), "C92 item 50", "missing menu/pin falls back");
        // Verify RepairListModel uses fallback when the record runs under a different order pin, while identity z stays words.
        var node = JsonNode.Parse(Read("data/samples/jumble/wj-ia-300/cap-91.json"))!["repair_list"]!["completed"]!;
        node["parameters"]!["order_digest"] = "0000000000000000000000000000000000000000000000000000000000000000";
        RepairListModel unpinned = RepairListModel.Read(JsonDocument.Parse(node.ToJsonString()).RootElement, 300);
        RepairRow two = unpinned.Rows.First(r => r.TwoTwist);
        Sequence(unpinned.Cells(two), new[] { two.Number.ToString(CultureInfo.InvariantCulture), "C92 item 14", "C228 item 25", "no third turn", "-904" }, "unpinned repair row keeps item numbers");
    }
}
