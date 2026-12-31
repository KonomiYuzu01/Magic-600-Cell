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

    // D02-01: a whole repair commits through the word commit only, in one call, in `jumble.word.commit`'s argument form.
    // While the session lacks the row, Commit is off with its reason and the preview stays readable (scrub, overlay,
    // Escape); a preview without one menu letter per step has no commit call.
    private static void D02A1RepairCommitsAsOneTransaction()
    {
        double clock = 0;
        bool offered = false;
        var ledger = new BoundaryLedger();
        var (list, steps) = RepairAt150(ledger);
        var stage = new RepairStage(ledger, () => true);
        var model = new PreviewModel { Head = () => 300 };
        var preview = new RepairPreview(stage, ledger, model, () => clock,
            word => PreviewFacts(7, word.Count) with { LayerRevision = "{\"epoch\":1,\"state\":300}", ProtectedOrbits = new[] { 4, 9 },
                MenuLetters = word.Select(l => "{\"menu\":{\"order\":" + l.Item + "}}").ToArray() },
            wordCommit: () => offered ? null : WordCommit.Missing);
        stage.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver);
        clock = PreviewModel.Settle + 0.1;
        var asked = UserEvent.Key("Ctrl+Enter");
        Check(preview.CommitRefusal(asked) == WordCommit.Missing && model.CommitRefusal(clock) == WordCommit.Missing
            && model.Take(clock) == null && model.Pending is { Status: PreviewStatus.Ready, WholeOnly: true },
            "a whole repair could commit without the word commit");
        preview.Scrub("back", UserEvent.Key("Left"));
        preview.ToggleOverlay();
        Check(model.Scrub == 2 && preview.Overlay && model.Pending != null, "the refused preview was not readable");
        offered = true;
        Check(preview.CommitRefusal(asked) == null, "the word commit did not open Commit");
        using (JsonDocument call = JsonDocument.Parse(preview.CommitArgs()!))
        {
            JsonElement root = call.RootElement;
            Equal(root.GetProperty("letters").GetRawText(),
                "[{\"cap\":150,\"letter\":{\"menu\":{\"order\":1}}},{\"cap\":215,\"letter\":{\"menu\":{\"order\":21}}},"
                + "{\"cap\":150,\"letter\":{\"menu\":{\"order\":1}}}]", "the word commit's letters");
            Equal(root.GetProperty("revision").GetProperty("state").GetInt32(), 300, "the word commit's revision");
            Equal(root.GetProperty("post").GetString(), "after", "the word commit's final pose digest");
            Equal(root.GetProperty("orbits").GetRawText(), "[4,9]", "the word commit's protected orbits");
            Equal(root.GetProperty("preview").GetInt32(), 7, "the word commit's preview");
            Equal(string.Join(",", root.EnumerateObject().Select(field => field.Name)), "letters,revision,post,orbits,preview", "the word commit's fields");
        }
        bool threw = false;
        try { WordCommit.Args(new[] { new Letter(150, 1) }, Array.Empty<string>(), "null", "after", Array.Empty<int>(), 7); }
        catch (ArgumentException) { threw = true; }
        Check(threw, "a word commit was assembled without one menu letter per letter");
        var unbound = new RepairStage(ledger, () => true);
        var unboundPreview = new RepairPreview(unbound, ledger, new PreviewModel { Head = () => 300 }, () => clock,
            word => PreviewFacts(7, word.Count), wordCommit: () => null);
        unbound.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver);
        Check(unboundPreview.CommitArgs() == null, "a preview without its steps' menu letters had a commit call");
        Check(WordCommit.Offered("{\"revision\":3,\"entries\":[{\"row\":\"jumble.twist.menu\"},{\"row\":\"jumble.word.commit\"}]}")
            && !WordCommit.Offered("{\"revision\":3,\"entries\":[{\"row\":\"jumble.twist.menu\"}]}"), "the palette's word commit row was misread");
        // A whole-only preview no host has answered for is refused, never committed by its letters.
        var bare = new PreviewModel();
        bare.Show(Origin.Solver, "w", "Repair list", new[] { "150·1", "91·50" }, PreviewStatus.Ready, null,
            new[] { new OrbitEffect("Orbit 0", 1, 2) }, "ok", 0, wholeOnly: true);
        Check(bare.CommitRefusal(10) == PreviewModel.NoWholeCommit && bare.Take(10) == null, "a whole-only preview committed without a word commit");
        preview.Cancel();
        Check(model.Pending == null && stage.Word.Letters.Count == 0 && preview.CommitArgs() == null, "Escape left the preview or its word");
    }

    // D02-02: the staged letters are the picked tuple's witness. A step record that is short or spells other letters
    // refuses the pick with its reason and never lends its moving sets; a matching one stages the tuple.
    private static void D02A1WitnessComesFromThePickedTuple()
    {
        string record = Read(A1Record);
        RepairListModel list = RepairListModel.From(record, 300)!;
        RepairRow row = list.Rows[0];
        string Word(IEnumerable<(int Cap, int Item)> letters) => string.Join(" ", letters.Select(l => new Letter(l.Cap, l.Item)));
        Equal(Word(row.Witness(150)), "C151(ad)(bc) C92(0ca) 120° C151(ad)(bc)", "row 1's witness");
        var stage = new RepairStage(new BoundaryLedger(), () => true);
        Check(stage.Stage(list, row, RepairSteps.From(record), UserEvent.Key("1"), Origin.Solver) is { Length: 3 }
            && string.Join(" ", stage.Word.Letters) == "C151(ad)(bc) C92(0ca) 120° C151(ad)(bc)" && stage.Records.Single() is { X: 1, D: 91, Y: 50, Z: 1 },
            "the matching record did not stage the picked tuple");
        foreach (var (name, letters) in new[] { ("short", "[[150, 1]]"), ("mismatched", "[[150, 1], [91, 49], [150, 1]]") })
        {
            var node = JsonNode.Parse(record)!;
            Equal(node["repair_steps"]![0]!["row"]!.GetValue<int>(), 1, "the record's first step row");
            node["repair_steps"]![0]!["letters"] = JsonNode.Parse(letters);
            var steps = RepairSteps.From(node.ToJsonString());
            var refused = new RepairStage(new BoundaryLedger(), () => true);
            Check(refused.Stage(list, row, steps, UserEvent.Key("1"), Origin.Solver) == null && refused.Word.Letters.Count == 0
                && refused.Records.Count == 0 && refused.Refusal is { } why && why.Contains("not the picked C151(ad)(bc) C92(0ca) 120° C151(ad)(bc)", StringComparison.Ordinal)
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

    // D02-06: the preview's check reads the one protection source the palette writes and the status drawing reads. A
    // marked piece the repair moves shows in the preview and turns Commit off; a mark it does not move does not.
    private static void D02A1ProtectionConflictDisablesCommit()
    {
        double clock = 0;
        var marked = new HashSet<int> { 1 };
        byte[] mask = { 0, 1, 1, 0 };
        var ledger = new BoundaryLedger();
        var (list, steps) = RepairAt150(ledger);
        var stage = new RepairStage(ledger, () => true);
        var model = new PreviewModel { Head = () => 300 };
        var preview = new RepairPreview(stage, ledger, model, () => clock, word => PreviewFacts(1, word.Count) with { MovedMask = mask },
            protectedPieces: () => marked, wordCommit: () => null);
        stage.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver);
        clock = PreviewModel.Settle + 0.1;
        var asked = UserEvent.Key("Ctrl+Enter");
        Check(model.Pending is { Status: PreviewStatus.Ready } shown && shown.Protection == "Conflict: 1 protected piece would move · No protected orbits",
            "the preview's protection line reads " + model.Pending?.Protection);
        Check(preview.CommitRefusal(asked) == RepairPreview.ConflictReason(1) && model.Take(clock) == null, "a conflicting repair could commit");
        var drawn = StatusPatterns.PreviewStatuses(mask.Length, marked, null, StatusPatterns.RepairFeed(model.Pending, 300, mask, null));
        Check(drawn[StatusPatterns.Conflict - 1]!.SequenceEqual(preview.Conflicts()), "the drawing and the preview check disagree on the conflict");
        // The source is read live: a mark the repair does not move keeps Commit on, and the next preview says so.
        marked.Clear();
        marked.Add(3);
        Check(preview.CommitRefusal(asked) == null, "a mark the repair does not move kept Commit off");
        stage.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver);
        Equal(model.Pending?.Protection, "Marked protection unchanged (1 piece) · No protected orbits", "the protection line");
        Check(ledger.Count == 0, "the preview counted an unasked act");
    }

    // D02-06, the fix round's read (R-P1): when the host's moved set cannot be read, the check fails closed. With a
    // marked piece, Commit is off with its reason and the protection line says the check could not run; with no mark,
    // nothing can conflict and Commit follows the word commit's availability.
    private static void D02A1UnreadMovedSetFailsClosed()
    {
        double clock = 0;
        var marked = new HashSet<int> { 1 };
        var ledger = new BoundaryLedger();
        var (list, steps) = RepairAt150(ledger);
        var stage = new RepairStage(ledger, () => true);
        var model = new PreviewModel { Head = () => 300 };
        var preview = new RepairPreview(stage, ledger, model, () => clock, word => PreviewFacts(1, word.Count) with { MovedMask = null },
            protectedPieces: () => marked, wordCommit: () => null);
        stage.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver);
        clock = PreviewModel.Settle + 0.1;
        var asked = UserEvent.Key("Ctrl+Enter");
        Equal(preview.CommitRefusal(asked), RepairPreview.NoMovedSet, "Commit with an unread moved set and a marked piece");
        Check(model.Take(clock) == null, "a repair whose moved set could not be read committed past a marked piece");
        Equal(model.Pending?.Protection, "Protection unchecked: " + RepairPreview.NoMovedSet + " · No protected orbits",
            "the protection line");
        marked.Clear();
        Check(preview.CommitRefusal(asked) == null, "with no marked piece the unread moved set still kept Commit off");
        Check(ledger.Count == 0, "the preview counted an unasked act");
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
        Check(inner.Error is { } refusal && refusal.Contains("cap C151", StringComparison.Ordinal) && inner.Digit(1, context) == null,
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
