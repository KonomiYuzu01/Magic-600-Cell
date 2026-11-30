using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// The ADR-D02 fix round, group A1 (the repair flow), for Astra round 1's findings D02-01, D02-02, D02-06, D02-07 and
// D02-08, on wj-ia-300's record of cap 150.
internal static partial class Program
{
    private const string A1Record = "data/samples/jumble/wj-ia-300/cap-150.json";

    // The request the shell makes for a named cap at wj-ia-300's head, from the samples' index.
    private static RepairRequest A1Request(int cap = 150)
    {
        string states = Read("data/samples/jumble/states.json");
        using JsonDocument index = JsonDocument.Parse(states);
        string digest = index.RootElement.GetProperty("states").EnumerateArray()
            .First(s => s.GetProperty("state").GetString() == "wj-ia-300").GetProperty("digest").GetString()!;
        return RepairRequest.Session(states, cap, digest);
    }

    // D02-02: the staged letters are the picked tuple's witness. A step record that is short or spells other letters
    // refuses the pick with its reason and never lends its moving sets; a matching one stages the tuple.
    private static void D02A1WitnessComesFromThePickedTuple()
    {
        string record = Read(A1Record);
        RepairListModel list = RepairListModel.From(record, 300)!;
        RepairRow row = list.Rows[0];
        string Word(IEnumerable<(int Cap, int Item)> letters) => string.Join(" ", letters.Select(l => new Letter(l.Cap, l.Item)));
        Equal(Word(row.Witness(150)), "150·1 91·50 150·1", "row 1's witness");
        var stage = new RepairStage(new BoundaryLedger(), () => true);
        Check(stage.Stage(list, row, RepairSteps.From(record), UserEvent.Key("1"), Origin.Solver) is { Length: 3 }
            && string.Join(" ", stage.Word.Letters) == "150·1 91·50 150·1" && stage.Records.Single() is { X: 1, D: 91, Y: 50, Z: 1 },
            "the matching record did not stage the picked tuple");
        foreach (var (name, letters) in new[] { ("short", "[[150, 1]]"), ("mismatched", "[[150, 1], [91, 49], [150, 1]]") })
        {
            var node = JsonNode.Parse(record)!;
            Equal(node["repair_steps"]![0]!["row"]!.GetValue<int>(), 1, "the record's first step row");
            node["repair_steps"]![0]!["letters"] = JsonNode.Parse(letters);
            var steps = RepairSteps.From(node.ToJsonString());
            var refused = new RepairStage(new BoundaryLedger(), () => true);
            Check(refused.Stage(list, row, steps, UserEvent.Key("1"), Origin.Solver) == null && refused.Word.Letters.Count == 0
                && refused.Records.Count == 0 && refused.Refusal is { } why && why.Contains("not the picked 150·1 91·50 150·1", StringComparison.Ordinal)
                && refused.Bar == why, "a " + name + " step record was staged; the bar reads " + refused.Bar);
            Check(steps.Moving(row, 1).Kind == NumeralKind.Pending && steps.MovingWords(row, 1).StartsWith("moving set not shown: ", StringComparison.Ordinal),
                "a " + name + " step record lent its moving sets");
            Check(steps.Letters(row, 150).SequenceEqual(row.Witness(150)), "the steps play a " + name + " record's letters");
        }
        var other = JsonNode.Parse(record)!;
        other["repair_steps"]![0]!["delta_N"] = -1;
        Check(RepairSteps.From(other.ToJsonString()).Mismatch(row, 150) is { } deltaN && deltaN.Contains("ΔN -1", StringComparison.Ordinal),
            "a step record with another ΔN was taken");
    }

    // D02-07: a second pick replaces the pending live repair; its preview is the one the second row alone builds.
    private static void D02A1SecondPickReplacesThePendingRepair()
    {
        var ledger = new BoundaryLedger();
        var (list, steps) = RepairAt150(ledger);
        var stage = new RepairStage(ledger, () => true);
        var model = new PreviewModel { Head = () => 300 };
        var builds = new List<int>();
        var preview = new RepairPreview(stage, ledger, model, () => 0, word =>
        {
            builds.Add(word.Count);
            return PreviewFacts((ulong)builds.Count, word.Count);
        });
        stage.Stage(list, list.Rows[0], steps, UserEvent.Key("1"), Origin.Solver);
        stage.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver);
        var alone = new RepairStage(new BoundaryLedger(), () => true);
        alone.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver);
        Check(builds.SequenceEqual(new[] { 3, 3 }), "the previews were built from " + string.Join(", ", builds) + " letters");
        Check(stage.Word.Letters.SequenceEqual(alone.Word.Letters) && stage.Word.Spans.Single().Row == list.Rows[1]
            && model.Pending is { Id: 2 } p && p.Moves.SequenceEqual(alone.Word.Letters.Select(l => l.ToString())),
            "the second pick did not replace the first: " + stage.Word.Text());
        Check(stage.Records.Select(r => r.Row).SequenceEqual(new[] { 1, 2 }) && ledger.Count == 0, "each pick did not write its own record");
    }

    // D02-08: a live list answers the active request. A result for another cap, state, menu pin, menu, tie rule or
    // contract revision is refused with its reason and exposes no pickable row, and so is a row that does not lower N.
    private static void D02A1RepairResultAnswersTheRequest()
    {
        string record = Read(A1Record);
        RepairRequest request = A1Request();
        RepairListModel live = RepairListModel.Answering(record, 300, "completed", request)!;
        Check(live.Error == null && live.Rows.Count > 0 && live.InputDigest == request.InputDigest, "the matching result was refused: " + live.Error);
        Check(RepairListModel.Answering(record, 300, "completed", null)!.Error == RepairListModel.NoRequest, "a result with no active request was shown");
        string[] context = { RepairListModel.Context };
        var cases = new (string Name, RepairRequest Request)[]
        {
            ("cap", request with { Cap = 91 }),
            ("input digest", request with { InputDigest = new string('0', 64) }),
            ("menu pin", request with { Pin = new string('1', 64) }),
            ("menu", request with { Menu = new string('2', 64) }),
            ("tie rule", request with { TieRule = "highest value first" }),
            ("contract revision", request with { Contract = "state-contract 2026-01-01" }),
        };
        foreach (var (name, other) in cases)
        {
            RepairListModel list = RepairListModel.Answering(record, 300, "completed", other)!;
            list.Down(UserEvent.Key("Down"));
            var stage = new RepairStage(new BoundaryLedger(), () => true);
            Check(list.Error != null && list.SectionStatus == LocalAccordion.Unavailable && list.Digit(1, context) == null && list.Enter(context) == null
                && stage.Stage(list, list.Rows[0], RepairSteps.From(record), UserEvent.Key("1"), Origin.Solver) == null && stage.Records.Count == 0,
                "a result with another " + name + " exposed a pickable row");
        }
        // The finding's case: the cap-91 record holding cap 150's completed result, with cap 91 named.
        var swapped = JsonNode.Parse(Read("data/samples/jumble/wj-ia-300/cap-91.json"))!;
        swapped["repair_list"]!["completed"] = JsonNode.Parse(record)!["repair_list"]!["completed"]!.DeepClone();
        RepairListModel inner = RepairListModel.Answering(swapped.ToJsonString(), 300, "completed", A1Request(91))!;
        Check(inner.Error is { } refusal && refusal.Contains("cap 150", StringComparison.Ordinal) && inner.Digit(1, context) == null,
            "naming cap 91 showed cap 150's list: " + inner.Error);
        // A row that does not lower N is refused, with or without a request.
        var flat = JsonNode.Parse(record)!;
        flat["repair_list"]!["completed"]!["rows"]![0]![4] = 0;
        Equal(RepairListModel.Answering(flat.ToJsonString(), 300, "completed", request)!.Error, "row 1 does not lower N (ΔN 0)", "the flat row's error");
        Check(RepairListModel.From(flat.ToJsonString(), 300)!.Error != null, "a row that does not lower N was listed");
        // The pinned tie rule is the engine's.
        Check(File.ReadAllText(Path.Combine(Root, "rust/c600-jumble/src/observe/cuts.rs"))
            .Contains("const TIE_RULE: &str = \"" + RepairRequest.PinnedTieRule + "\";", StringComparison.Ordinal), "the pinned tie rule differs from the engine's");
    }
}
