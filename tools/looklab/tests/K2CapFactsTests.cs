using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// K2 W5: the facts of a named cap, filled in (W5.1, W5.2, W5.8).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2CapFactsTests() => new (string, Action)[]
    {
        ("K2CapFactsCardCoversOnlyNamedAndOpen", K2CapFactsCardCoversOnlyNamedAndOpen),
        ("K2CapFactsSingleAskerWaitsBothWaysAndReusesCount", K2CapFactsSingleAskerWaitsBothWaysAndReusesCount),
    };

    private static string K2CfCoversResult(int cap, int[]? undefinedBlocked = null, int[]? undefinedClosed = null, int[]? coveredBy = null, int[]? covers = null)
    {
        int[] domain = Enumerable.Range(100, 80).ToArray();
        var undefB = new HashSet<int>(undefinedBlocked ?? Array.Empty<int>());
        var undefC = new HashSet<int>(undefinedClosed ?? Array.Empty<int>());
        var by = new HashSet<int>(coveredBy ?? Array.Empty<int>());
        var cov = new HashSet<int>(covers ?? Array.Empty<int>());
        string Row(int d)
        {
            string dCoversC = by.Contains(d) ? "{\"covers\":true,\"straddlers\":[]}" : "{\"covers\":false,\"straddlers\":[]}";
            string cCoversD = undefB.Contains(d) ? "{\"reason\":\"blocked\",\"status\":\"not_applicable\"}"
                : undefC.Contains(d) ? "{\"reason\":\"closed\",\"status\":\"not_applicable\"}"
                : cov.Contains(d) ? "{\"covers\":true,\"straddlers\":[]}"
                : "{\"covers\":false,\"straddlers\":[]}";
            return $"{{\"c_covers_d\":{cCoversD},\"cap\":{d},\"d_covers_c\":{dCoversC}}}";
        }
        return $"{{\"domain\":[{string.Join(",", domain)}],\"next\":null,\"parameters\":{{\"cap\":{cap},\"menu_identity\":\"m\",\"menu_order_digest\":\"o\",\"threshold\":3}},\"rows\":[{string.Join(",", domain.Select(Row))}],\"total\":80}}";
    }

    // W5.1, W5.2, Never #1, #2, #4: live cap card covers asked only when card is open and cap is named, never on hover;
    // undefined carries host reason and never reads "no" or "0"; blocked/closed cap shows host refusal.
    private static void K2CapFactsCardCoversOnlyNamedAndOpen()
    {
        var at = new JumbleHead("o1", 4, AdrP8Digest(4));
        var facts = new CapFactsModel();
        var asked = new List<string>();
        Func<string, string?> host = _ => null;
        Func<string, string?> observe = q => { asked.Add(q); return host(q); };

        // Closed card or no named cap asks for nothing (never for a hovered/unnamed cap).
        facts.Stand(at, null);
        Check(!facts.Follow(observe, false, cardOpenForNamed: true) && asked.Count == 0, "asked for card covers with no named cap");
        facts.Stand(at, 57);
        Check(!facts.Follow(observe, false, cardOpenForNamed: false) && asked.Count == 0, "asked for card covers while card is closed");

        // Card open and cap named: asks covers once; late/foreign answers are rejected.
        host = _ => AdrP8Says("covers", "complete", at, 58, K2CfCoversResult(58));
        Check(!facts.Follow(observe, false, cardOpenForNamed: true), "accepted foreign cap covers on card");
        Equal(asked.Count, 1);
        Equal(asked[0], "{\"kind\":\"covers\",\"cap\":57}");
        host = _ => AdrP8Says("covers", "complete", at with { Opening = "o2" }, 57, K2CfCoversResult(57));
        Check(!facts.Follow(observe, false, cardOpenForNamed: true), "accepted foreign opening covers on card");
        host = _ => AdrP8Says("covers", "complete", at with { Revision = 3 }, 57, K2CfCoversResult(57));
        Check(!facts.Follow(observe, false, cardOpenForNamed: true), "accepted stale revision covers on card");
        host = _ => AdrP8Says("covers", "complete", at with { Digest = AdrP8Digest(3) }, 57, K2CfCoversResult(57));
        Check(!facts.Follow(observe, false, cardOpenForNamed: true), "accepted stale digest covers on card");

        // Pending before completion: waiting card fields are marked Known == false, never "no" or "0".
        IReadOnlyList<CardField> waiting = facts.CardCoversFields(57, jumbled: true);
        Equal(waiting.Count, 3, "card covers always produce three fields");
        Sequence(waiting.Select(f => f.Label), new[] { "covered by", "covers", "undefined covers" }, "field labels");
        Check(waiting.All(f => !f.Known && f.Value != "no" && f.Value != "0" && f.Value != "none"), "waiting card covers appeared known or zero");

        // Complete with undefined rows (one blocked, one closed): undefined shows word "undefined" + host reasons, never "no".
        host = _ => AdrP8Says("covers", "complete", at, 57, K2CfCoversResult(57, undefinedBlocked: new[] { 100 }, undefinedClosed: new[] { 101 }, coveredBy: new[] { 102, 105 }, covers: Array.Empty<int>()));
        Check(facts.Follow(observe, false, cardOpenForNamed: true), "card covers did not complete");
        int countAfter = asked.Count;
        Check(!facts.Follow(observe, false, cardOpenForNamed: true) && asked.Count == countAfter, "completed card covers asked again");

        IReadOnlyList<CardField> fields = facts.CardCoversFields(57, jumbled: true);
        Equal(fields.Single(f => f.Label == "covered by").Value, "C103 C106", "covered by cells in cap-id order");
        Check(fields.Single(f => f.Label == "covered by").Known, "covered by is known");
        string coversVal = fields.Single(f => f.Label == "covers").Value;
        Check(coversVal != "no" && coversVal != "0" && coversVal != "none", "partial covers read as flat none/no/0: " + coversVal);
        string undefVal = fields.Single(f => f.Label == "undefined covers").Value;
        Check(undefVal.Contains("undefined", StringComparison.Ordinal) && undefVal.Contains("blocked", StringComparison.Ordinal)
            && undefVal.Contains("closed", StringComparison.Ordinal) && undefVal.Contains("C101", StringComparison.Ordinal)
            && undefVal.Contains("C102", StringComparison.Ordinal), "undefined covers missing reason or cells: " + undefVal);

        // If every meeting cap in c_covers_d is undefined, "covers" never says "no", "0", or "none".
        var allUndef = new CapFactsModel();
        allUndef.Stand(at, 57);
        allUndef.Follow(_ => AdrP8Says("covers", "complete", at, 57, K2CfCoversResult(57, undefinedBlocked: Enumerable.Range(100, 80).ToArray())), false, cardOpenForNamed: true);
        string allUndefCovers = allUndef.CardCoversFields(57, jumbled: true).Single(f => f.Label == "covers").Value;
        Check(allUndefCovers.Contains("undefined", StringComparison.Ordinal) && allUndefCovers != "no" && allUndefCovers != "0" && allUndefCovers != "none",
            "all-undefined direction showed as no/0/none: " + allUndefCovers);

        // Blocked cap and closed (not misaligned) cap show host refusal verbatim on the card, Known == false.
        foreach (var (cap, msg, expect) in new[]
        {
            (5, "cap 5: blocked", "cap C6: blocked"),
            (9, "cap 9: closed (not misaligned)", "cap C10: closed (not misaligned)"),
        })
        {
            var refModel = new CapFactsModel();
            refModel.Stand(at, cap);
            Check(refModel.Follow(_ => AdrP8Says("covers", "refused", at, cap, refusal: $"{{\"code\":\"m6h:jumble.cap_not_misaligned\",\"message\":\"{msg}\"}}"), false, cardOpenForNamed: true), "refusal not taken");
            IReadOnlyList<CardField> refFields = refModel.CardCoversFields(cap, jumbled: true);
            Equal(refFields.Count, 3);
            Check(refFields.All(f => !f.Known && f.Value.Contains(expect, StringComparison.Ordinal) && f.Value != "no" && f.Value != "0"),
                "refusal missing from card fields: " + string.Join(" | ", refFields.Select(f => f.Value)));
        }

        // Another cap that is NOT named does not ask and does not reuse cap 57's covers.
        IReadOnlyList<CardField> otherCard = facts.CardCoversFields(60, jumbled: true);
        Check(otherCard.All(f => !f.Known && !f.Value.Contains("C103", StringComparison.Ordinal)), "unnamed cap card reused cap 57 covers");

        // Changing state clears card covers immediately.
        facts.Stand(at with { Revision = 5 }, 57);
        Check(facts.CardCoversPage(57) == null && facts.CardCoversFields(57, jumbled: true).All(f => !f.Known), "stale card covers survived revision change");

        // ShellCards live wiring check: live solve uses CapFacts.CardCovers, never sample CapCovers.FromRecord.
        string cardsSrc = Repo(K2P4Shell + "D02/ShellCards.cs");
        Check(cardsSrc.Contains("ShellAdapters.CapFacts.CardCovers(cap)", StringComparison.Ordinal), "ShellCards does not read live CapFacts card covers");
    }

    // W5.8, Never #4: CapStraddlers and CapFactsModel wait for each other in both directions and reuse the count.
    private static void K2CapFactsSingleAskerWaitsBothWaysAndReusesCount()
    {
        var (reads, host) = K2P7Shown();
        LiveJumble now = reads.Now;
        CapMapModel caps = now.Facts!.Caps;
        int cap = K2P7Blocked(caps), other = K2P7Blocked(caps, cap);
        var at = new JumbleHead(now.Opening, now.Revision, now.Digest);

        // Direction 1: CapStraddlers starts and gets pending -> CapFactsModel waits (does not cancel CapStraddlers).
        var flight = new CapStraddlerFlight();
        var facts = new CapFactsModel();
        facts.Stand(at, cap);
        facts.Press(CapFactKind.Nu, AdrP8Hand);
        host.Details = _ => K2P7Count(cap, "pending");
        Check(!CapStraddlers.Follow(now, cap, host, facts, flight), "pending straddler count should not complete");
        Check(flight.Busy(at, cap), "flight did not mark CapStraddlers in flight");
        int qBefore = host.Questions.Count;
        Check(!facts.Follow(host.Detail, flight.Busy(at, cap)), "CapFactsModel did not wait for in-flight CapStraddlers");
        Equal(host.Questions.Count, qBefore, "CapFactsModel sent a query while CapStraddlers was in flight");
        // CapStraddlers finishes -> flight clears -> CapFactsModel proceeds.
        host.Details = _ => K2P7Count(cap, "complete", "{\"blocked\":true,\"cap\":" + cap + ",\"next\":null,\"rows\":[],\"total\":11}");
        Check(CapStraddlers.Follow(now, cap, host, facts, flight), "CapStraddlers did not finish");
        Check(!flight.Busy(at, cap), "flight stayed busy after CapStraddlers finished");
        Equal(caps.Readout(cap).U, Numeral.Of(11));
        host.Details = _ => AdrP8Says("nu", "complete", at, null, "{\"catalogue\":[],\"check\":null,\"nu\":{\"defined\":true,\"is_zero\":true,\"nonzero\":[],\"undefined\":null}}");
        Check(facts.Follow(host.Detail, flight.Busy(at, cap)), "CapFactsModel did not run after CapStraddlers finished");

        // Direction 2: CapFactsModel is in flight (pending on Exit) -> CapStraddlers waits (does not preempt CapFactsModel).
        var (reads2, host2) = K2P7Shown();
        LiveJumble now2 = reads2.Now;
        var at2 = new JumbleHead(now2.Opening, now2.Revision, now2.Digest);
        var flight2 = new CapStraddlerFlight();
        var facts2 = new CapFactsModel();
        facts2.Stand(at2, other);
        facts2.Press(CapFactKind.Exit, AdrP8Hand);
        host2.Details = _ => AdrP8Says("exit_pieces", "pending", at2, null);
        Check(!facts2.Follow(host2.Detail, flight2.Busy(at2, other)), "pending exit should not complete");
        Check(facts2.InFlight, "CapFactsModel did not mark InFlight on pending");
        int q2Before = host2.Questions.Count;
        Check(!CapStraddlers.Follow(now2, other, host2, facts2, flight2), "CapStraddlers ran while CapFactsModel was in flight");
        Equal(host2.Questions.Count, q2Before, "CapStraddlers preempted in-flight CapFactsModel");

        // Reuse: when CapFactsModel has Straddlers open (waiting or completed) for the SAME (at, cap),
        // CapStraddlers waits for it and then takes the count directly with ZERO limit:1 host calls!
        var (reads3, host3) = K2P7Shown();
        LiveJumble now3 = reads3.Now;
        CapMapModel caps3 = now3.Facts!.Caps;
        int cap3 = K2P7Blocked(caps3);
        var at3 = new JumbleHead(now3.Opening, now3.Revision, now3.Digest);
        var flight3 = new CapStraddlerFlight();
        var facts3 = new CapFactsModel();
        facts3.Stand(at3, cap3);
        facts3.Press(CapFactKind.Straddlers, AdrP8Hand);
        Check(facts3.WantsStraddlers(at3, cap3), "CapFactsModel should report WantsStraddlers");
        Check(!CapStraddlers.Follow(now3, cap3, host3, facts3, flight3) && host3.Questions.Count == 0, "CapStraddlers sent duplicate limit:1 while Straddlers head was open");
        host3.Details = _ => AdrP8Says("straddlers", "complete", at3, cap3, $"{{\"blocked\":true,\"cap\":{cap3},\"counts\":{{}},\"exact_evaluations\":4,\"next\":7,\"rows\":[{AdrP8Certificate(7)}],\"total\":19}}");
        Check(facts3.Follow(host3.Detail, flight3.Busy(at3, cap3)), "Straddlers page did not load");
        int q3After = host3.Questions.Count;
        Equal(facts3.StraddlerCountFor(at3, cap3), (Numeral.Of(19), (string?)null), "StraddlerCountFor did not return total");
        Check(CapStraddlers.Follow(now3, cap3, host3, facts3, flight3), "CapStraddlers did not adopt count from open Straddlers fact");
        Equal(host3.Questions.Count, q3After, "CapStraddlers called host despite open Straddlers fact already holding the count");
        Equal(caps3.Readout(cap3).U, Numeral.Of(19));

        // Reuse on cut_off too: CapFactsModel Straddlers cut_off -> CapStraddlers adopts Incomplete without re-asking.
        var (reads4, host4) = K2P7Shown();
        LiveJumble now4 = reads4.Now;
        int cap4 = K2P7Blocked(now4.Facts!.Caps);
        var at4 = new JumbleHead(now4.Opening, now4.Revision, now4.Digest);
        var facts4 = new CapFactsModel();
        facts4.Stand(at4, cap4);
        facts4.Press(CapFactKind.Straddlers, AdrP8Hand);
        host4.Details = _ => AdrP8Says("straddlers", "cut_off", at4, cap4, cut: "{\"reason\":\"eval_budget\"}");
        Check(facts4.Follow(host4.Detail, false), "cut_off did not end");
        int q4After = host4.Questions.Count;
        Check(CapStraddlers.Follow(now4, cap4, host4, facts4, new CapStraddlerFlight()), "CapStraddlers did not adopt cut_off");
        Equal(host4.Questions.Count, q4After, "CapStraddlers re-asked after Straddlers cut_off");
        Equal(now4.Facts!.Caps.Readout(cap4).U, Numeral.Incomplete);
    }
}
