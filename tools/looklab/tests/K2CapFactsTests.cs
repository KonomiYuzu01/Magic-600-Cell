using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 W5: the facts of a named cap, filled in (W5.1-W5.8).
// Covers all five "Must never happen" rules:
// 1. Stale/foreign facts (opening, revision, digest, cap, seat, correction set).
// 2. Undefined / not known never shown as "no" or "0".
// 3. Human-solve boundary: no ranking/proposing/hinting; neutral ascending id order.
// 4. Single asker waiting both ways and reusing straddler count; non-blocking.
// 5. Partial or stopped lists never told as whole.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2CapFactsTests() => new (string, Action)[]
    {
        ("K2CapFactsCardCoversOnlyNamedAndOpen", K2CapFactsCardCoversOnlyNamedAndOpen),
        ("K2CapFactsSingleAskerWaitsBothWaysAndReusesCount", K2CapFactsSingleAskerWaitsBothWaysAndReusesCount),
        ("K2CapFactsStaleAndForeignRejectedForAllFive", K2CapFactsStaleAndForeignRejectedForAllFive),
        ("K2CapFactsStraddlersCertificateAndViewFocus", K2CapFactsStraddlersCertificateAndViewFocus),
        ("K2CapFactsSeatChecksSeparateNotKnownFromBlocked", K2CapFactsSeatChecksSeparateNotKnownFromBlocked),
        ("K2CapFactsExitRefusalOpensExitHeadAndPartialListSaysSo", K2CapFactsExitRefusalOpensExitHeadAndPartialListSaysSo),
        ("K2CapFactsNuCorrectionsOrderLookupAndHostCheck", K2CapFactsNuCorrectionsOrderLookupAndHostCheck),
        ("K2CapFactsHumanSolveBoundaryAndLiveRows", K2CapFactsHumanSolveBoundaryAndLiveRows),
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

    private static string K2CfCatalogueJson(int count = 36, bool reverse = false)
    {
        IEnumerable<int> ids = reverse ? Enumerable.Range(0, count).Reverse() : Enumerable.Range(0, count);
        string One(int id)
        {
            int[] row = new int[NuConstants.Count];
            row[id % 35] = 1;
            if (id % 5 == 0) row[43] = (id % 4) + 1;
            return $"{{\"family\":\"{(id < 18 ? "commutator" : "conjugate")}\",\"id\":{id},\"length\":{12 + id},\"row\":[{string.Join(",", row)}]}}";
        }
        return "[" + string.Join(",", ids.Select(One)) + "]";
    }

    private static CommandReceipt K2CfOffReceipt(string opening, ulong revision, string digest, CommandOutcome outcome, string? code, bool opens = false, string row = "jumble.off") =>
        new(1, "user", 1, row, $"{{\"revision\":{revision}}}", Array.Empty<Letter>(), outcome, code, "refused", "s1", false, HistoryChange.None, null, 0,
            new(0, 0, 0, 0, null, null), new(0, 0, 0, 0, null, null), null, null, PictureState.Current, revision, opens)
        {
            Opening = opening,
            Moment = new SolveMoment(opening, "s1", 1, "id", "jumble_on", "h1", (long)revision, 0, 0, digest),
        };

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

    // Never #1: every one of the five facts (plus nu check) rejects late and foreign answers across opening, revision, digest, cap, seat, and correction set.
    private static void K2CapFactsStaleAndForeignRejectedForAllFive()
    {
        var at = new JumbleHead("o1", 4, AdrP8Digest(4));
        var otherOpening = at with { Opening = "o2" };
        var otherRev = at with { Revision = 3 };
        var otherDigest = at with { Digest = AdrP8Digest(3) };
        int[] items = AdrP8Seats().Seat(2).Twists.Select(t => t.Item).Order().ToArray();
        string seatResult(int cap, int seat) => $"{{\"cap\":{cap},\"checks\":[{string.Join(",", items.Select(item => $"{{\"check\":{K2P7Yes(cap)},\"item\":{item}}}"))}],\"items\":[{string.Join(",", items)}],\"seat\":{seat},\"total\":12}}";

        var cases = new (CapFactKind Kind, string Name, int? Cap, string Payload)[]
        {
            (CapFactKind.Straddlers, "straddlers", 57, $"{{\"blocked\":true,\"cap\":57,\"counts\":{{}},\"exact_evaluations\":1,\"next\":null,\"rows\":[{AdrP8Certificate(7)}],\"total\":1}}"),
            (CapFactKind.Covers, "covers", 57, K2CfCoversResult(57)),
            (CapFactKind.Nu, "nu", null, $"{{\"catalogue\":{K2CfCatalogueJson(4)},\"check\":null,\"nu\":{{\"defined\":true,\"is_zero\":true,\"nonzero\":[],\"undefined\":null}}}}"),
            (CapFactKind.Seat, "seat_checks", 57, seatResult(57, 2)),
            (CapFactKind.Exit, "exit_pieces", null, "{\"allowed\":false,\"checkpoint\":null,\"detail\":null,\"fact\":{\"fact\":\"off_lattice\",\"off\":1},\"next\":null,\"pieces\":[4],\"reason\":\"off_lattice\",\"total\":1}"),
        };

        foreach (var (kind, name, cap, payload) in cases)
        {
            var facts = new CapFactsModel();
            facts.Stand(at, 57);
            if (kind == CapFactKind.Seat) facts.PressSeat(2, AdrP8Hand);
            facts.Press(kind, AdrP8Hand);
            foreach (JumbleHead foreign in new[] { otherOpening, otherRev, otherDigest })
            {
                Check(!facts.Follow(_ => AdrP8Says(name, "complete", foreign, cap, payload), false), $"{kind} accepted foreign head {foreign}");
                Equal(facts.Page!.State, CapFactState.Waiting, $"{kind} left Waiting on foreign head");
            }
            if (cap != null)
            {
                Check(!facts.Follow(_ => AdrP8Says(name, "complete", at, 58, payload), false), $"{kind} accepted foreign cap");
                Equal(facts.Page!.State, CapFactState.Waiting);
            }
            if (kind == CapFactKind.Seat)
            {
                // Wrong seat inside result must not stand under Seat 2.
                Check(facts.Follow(_ => AdrP8Says(name, "complete", at, 57, seatResult(57, 3)), false) && facts.Page!.State == CapFactState.Ended,
                    "Seat 2 accepted checks of seat 3");
            }
        }

        // Nu check rejects mismatched correction set (foreign set from an earlier press).
        var nuFacts = new CapFactsModel();
        nuFacts.Stand(at, 57);
        nuFacts.Press(CapFactKind.Nu, AdrP8Hand);
        Check(nuFacts.Follow(_ => AdrP8Says("nu", "complete", at, null, $"{{\"catalogue\":{K2CfCatalogueJson()},\"check\":null,\"nu\":{{\"defined\":true,\"is_zero\":false,\"nonzero\":[[\"b0\",1]],\"undefined\":null}}}}"), false), "base nu failed");
        Check(nuFacts.MarkCorrection(0, 1, AdrP8Hand), "mark 0 failed");
        Equal(nuFacts.PressCheckCorrections(AdrP8Hand), null, "check press failed");
        string wrongSetCheck = $"{{\"catalogue\":{K2CfCatalogueJson()},\"check\":{{\"defined\":true,\"is_zero\":true,\"labels_not_predicted\":true,\"nonzero\":[],\"predicted\":[{string.Join(",", Enumerable.Repeat(0, 45))}],\"set\":[[1,1]],\"undefined\":null}},\"nu\":{{\"defined\":true,\"is_zero\":false,\"nonzero\":[[\"b0\",1]],\"undefined\":null}}}}";
        Check(!nuFacts.Follow(_ => AdrP8Says("nu", "complete", at, null, wrongSetCheck), false), "nu check accepted answer for a different correction set");
        Check(nuFacts.CheckedNu == null && nuFacts.CheckingNu, "foreign correction set overwrote check state");
    }

    // W5.3, W5.4, Never #3, #5: straddlers in piece-number order, exact certificate inspection, partial list status,
    // "Show these in both views" off by default, blocked cap only, clears on close/switch, never touches cap map.
    private static void K2CapFactsStraddlersCertificateAndViewFocus()
    {
        var at = new JumbleHead("o1", 4, AdrP8Digest(4));
        var facts = new CapFactsModel();
        facts.Stand(at, 57);
        facts.Press(CapFactKind.Straddlers, AdrP8Hand);

        // Out-of-order straddlers are refused (piece-number order invariant).
        var badOrder = new CapFactsModel();
        badOrder.Stand(at, 57);
        badOrder.Press(CapFactKind.Straddlers, AdrP8Hand);
        Check(badOrder.Follow(_ => AdrP8Says("straddlers", "complete", at, 57,
            $"{{\"blocked\":true,\"cap\":57,\"counts\":{{}},\"exact_evaluations\":2,\"next\":null,\"rows\":[{AdrP8Certificate(9)},{AdrP8Certificate(7)}],\"total\":2}}"), false), "bad order did not end");
        Equal(badOrder.Page!.State, CapFactState.Ended, "out-of-order straddlers were accepted");

        // Partial first page: ListStatus says 1 of 3 (never whole); FocusStraddlers is OFF by default.
        Check(facts.Follow(_ => AdrP8Says("straddlers", "complete", at, 57,
            $"{{\"blocked\":true,\"cap\":57,\"counts\":{{}},\"exact_evaluations\":9,\"next\":7,\"rows\":[{AdrP8Certificate(7)}],\"total\":3}}"), false), "page 1");
        Check(!facts.FocusStraddlers, "FocusStraddlers turned on by itself");
        Equal(facts.HighlightedStraddlers(CapClass.Blocked), null, "highlighted without solver press");
        string partial = CapFactsModel.ListStatus(facts.Page!);
        Check(partial.Contains("1", StringComparison.Ordinal) && partial.Contains("3", StringComparison.Ordinal) && !partial.Contains("all", StringComparison.OrdinalIgnoreCase),
            "partial straddlers list told as whole: " + partial);

        // W5.3: inspecting a piece shows its exact certificate (below + above corners & exact heights).
        Check(facts.InspectStraddler(7, AdrP8Hand), "InspectStraddler failed");
        Equal(facts.InspectedPiece, 7);
        Check(facts.InspectedCertificate != null, "InspectedCertificate was null");
        var cert = CapFactsModel.CertificateFields(facts.InspectedCertificate!, 57);
        Check(cert.Any(f => f.Value.Contains("1√5", StringComparison.Ordinal) && f.Value.Contains("2", StringComparison.Ordinal)), "certificate missing below vertex/height");
        Check(cert.Any(f => f.Value.Contains("(3 − 1√5)/4", StringComparison.Ordinal) && f.Value.Contains("4", StringComparison.Ordinal)), "certificate missing above vertex/height");

        // W5.4: "Show these in both views" works ONLY at a blocked cap on explicit solver press, never at unblocked caps.
        Check(!facts.CanFocusStraddlers(CapClass.AboveFloor) && !facts.CanFocusStraddlers(CapClass.Closed) && !facts.CanFocusStraddlers(CapClass.Pending), "allowed focus on unblocked cap");
        Check(!facts.SetFocusStraddlers(true, CapClass.AboveFloor, AdrP8Hand) && !facts.FocusStraddlers, "turned on focus at unblocked cap");
        Check(facts.CanFocusStraddlers(CapClass.Blocked), "blocked cap with straddlers refused focus");
        Check(facts.SetFocusStraddlers(true, CapClass.Blocked, AdrP8Hand) && facts.FocusStraddlers, "did not turn on focus at blocked cap");
        Sequence(facts.HighlightedStraddlers(CapClass.Blocked)!, new[] { 7 }, "highlighted straddlers mismatch");
        Equal(facts.HighlightedStraddlers(CapClass.Closed), null, "highlighted even when cap became closed");

        // Closing or switching head clears FocusStraddlers automatically.
        facts.Press(CapFactKind.Nu, AdrP8Hand);
        Check(!facts.FocusStraddlers, "FocusStraddlers stayed on after switching head");
        facts.Press(CapFactKind.Straddlers, AdrP8Hand);
        Check(!facts.FocusStraddlers, "FocusStraddlers turned back on by itself when reopening");

        // Second page fails after the first: fetched piece stays, ListStatus says stopped at 1 of 3 with reason.
        facts.PressMore(AdrP8Hand);
        Check(facts.Follow(_ => AdrP8Says("straddlers", "cut_off", at, 57, cut: "{\"reason\":\"eval_budget\"}"), false), "cut_off on page 2");
        Equal(facts.Page!.Straddlers.Count, 1, "first page straddler lost on page 2 cut_off");
        string stopped = CapFactsModel.ListStatus(facts.Page!);
        Check(stopped.Contains("1", StringComparison.Ordinal) && stopped.Contains("3", StringComparison.Ordinal) && stopped.Contains(CapStraddlers.AtLimit, StringComparison.Ordinal),
            "stopped straddlers list did not say where and why: " + stopped);

        // CapMapControl never reads FocusStraddlers or dims.
        string capMapUi = Read("app/Chrome/Ui/CapMapControl.cs");
        Check(!capMapUi.Contains("FocusStraddlers", StringComparison.Ordinal) && !capMapUi.Contains("LiveStraddlers", StringComparison.Ordinal), "CapMapControl was touched by straddlers focus");
    }

    // W5.5, Never #2: seat 1-4 checks show "possible", "blocked", or "not known"; "not known" counted apart from "blocked".
    private static void K2CapFactsSeatChecksSeparateNotKnownFromBlocked()
    {
        var at = new JumbleHead("o1", 4, AdrP8Digest(4));
        SeatKeys seats = AdrP8Seats();
        int[] items = seats.Seat(3).Twists.Select(t => t.Item).Order().ToArray();
        const string uncertain = """{"status":"ok","admissible":false,"failing_status":"uncertain","letter_cap":60,"rim_after":null,"floor":null}""";
        const string broken = "{\"status\":\"error\"}";
        string payload = $"{{\"cap\":60,\"checks\":[{string.Join(",", items.Select((item, i) => $"{{\"check\":{(i == 0 ? K2P7No(60, "7,9") : i == 1 ? uncertain : i == 2 ? broken : K2P7Yes(60))},\"item\":{item}}}"))}],\"items\":[{string.Join(",", items)}],\"seat\":3,\"total\":12}}";

        var facts = new CapFactsModel();
        facts.Stand(at, 60);
        facts.Press(CapFactKind.Seat, AdrP8Hand);
        facts.PressSeat(3, AdrP8Hand);
        Check(facts.Follow(_ => AdrP8Says("seat_checks", "complete", at, 60, payload), false), "seat 3 checks did not load");

        SeatCheckCounts counts = CapFactsModel.CountSeats(facts.Page!.Checks);
        Equal(counts, new SeatCheckCounts(Possible: 9, Blocked: 1, NotKnown: 2, Undecided: 1), "seat counts merged not known into blocked");
        IReadOnlyList<SeatCheckRow> rows = CapFactsModel.SeatRows(60, 3, facts.Page!.Checks, seats);
        Equal(rows.Count, 12);
        Equal(rows[0].Verdict, "blocked");
        Sequence(rows[0].Blocking, new[] { 7, 9 }, "blocking pieces on blocked turn");
        Equal(rows[1].Verdict, "not known");
        Equal(rows[1].Detail, "undecided");
        Equal(rows[2].Verdict, "not known");
        Check(rows.Skip(3).All(r => r.Verdict == "possible"), "possible turns mislabelled");
        Check(rows.All(r => r.Verdict is "possible" or "blocked" or "not known"), "unexpected verdict word");

        // Seat cut_off never says 0 or blocked.
        var cut = new CapFactsModel();
        cut.Stand(at, 60);
        cut.Press(CapFactKind.Seat, AdrP8Hand);
        Check(cut.Follow(_ => AdrP8Says("seat_checks", "cut_off", at, 60, cut: "{\"reason\":\"eval_budget\",\"checked\":4,\"total\":12}"), false), "seat cut_off");
        Equal(cut.Page!.State, CapFactState.Ended);
        Check(cut.Line!.Contains("Not known", StringComparison.Ordinal) && !cut.Line.Contains("blocked", StringComparison.OrdinalIgnoreCase) && !cut.Line.Contains(" 0 ", StringComparison.Ordinal), cut.Line);
    }

    // W5.6, Never #1, #5: live refused jumble.off opens Exit head; stale/historical/other refusals do not; partial exit list says so.
    private static void K2CapFactsExitRefusalOpensExitHeadAndPartialListSaysSo()
    {
        var at = new JumbleHead("o1", 4, AdrP8Digest(4));
        var facts = new CapFactsModel();
        facts.Stand(at, 57);

        // Historical/stale/wrong-opening/other-code receipts must NOT open Exit head.
        foreach (CommandReceipt ignored in new[]
        {
            K2CfOffReceipt("o1", 4, at.Digest, CommandOutcome.Refused, SolveCrossing.OffLatticeCode, opens: true),
            K2CfOffReceipt("o2", 4, at.Digest, CommandOutcome.Refused, SolveCrossing.OffLatticeCode),
            K2CfOffReceipt("o1", 3, at.Digest, CommandOutcome.Refused, SolveCrossing.OffLatticeCode),
            K2CfOffReceipt("o1", 4, at.Digest, CommandOutcome.Committed, null),
            K2CfOffReceipt("o1", 4, at.Digest, CommandOutcome.Refused, SolveCrossing.StaleCode),
            K2CfOffReceipt("o1", 4, at.Digest, CommandOutcome.Refused, SolveCrossing.BusyCode),
            K2CfOffReceipt("o1", 4, at.Digest, CommandOutcome.Refused, SolveCrossing.NeedsOnCode),
            K2CfOffReceipt("o1", 4, at.Digest, CommandOutcome.Refused, SolveCrossing.OffLatticeCode, row: "jumble.on"),
        })
        {
            Check(!facts.FollowReceipt(ignored) && facts.Open == null, "unexpected receipt opened Exit head: " + ignored.Code);
        }

        // Live refused jumble.off for off_lattice, nu_nonzero, or not_shown_reachable opens Exit head.
        foreach (string code in new[] { SolveCrossing.OffLatticeCode, SolveCrossing.NuNonzeroCode, SolveCrossing.NotShownReachableCode })
        {
            var one = new CapFactsModel();
            one.Stand(at, 57);
            Check(one.FollowReceipt(K2CfOffReceipt("o1", 4, at.Digest, CommandOutcome.Refused, code)), "refused jumble.off did not open Exit head: " + code);
            Equal(one.Open, CapFactKind.Exit);
        }

        // Paged exit_pieces: partial says X of Y; failure on page 2 keeps fetched pieces and reports why.
        Check(facts.FollowReceipt(K2CfOffReceipt("o1", 4, at.Digest, CommandOutcome.Refused, SolveCrossing.OffLatticeCode)), "open exit");
        Check(facts.Follow(_ => AdrP8Says("exit_pieces", "complete", at, null,
            "{\"allowed\":false,\"checkpoint\":null,\"detail\":null,\"fact\":{\"fact\":\"off_lattice\",\"off\":5},\"next\":9,\"pieces\":[4,9],\"reason\":\"off_lattice\",\"total\":5}"), false), "exit page 1");
        string part = CapFactsModel.ListStatus(facts.Page!);
        Check(part.Contains("2", StringComparison.Ordinal) && part.Contains("5", StringComparison.Ordinal) && !part.Contains("all", StringComparison.OrdinalIgnoreCase), "partial exit told as whole: " + part);
        facts.PressMore(AdrP8Hand);
        Check(facts.Follow(_ => AdrP8Says("exit_pieces", "failed", at, null, message: "\"cancelled by budget\""), false), "exit page 2 fail");
        Sequence(facts.Page!.Pieces, new[] { 4, 9 }, "page 1 exit pieces lost");
        string stop = CapFactsModel.ListStatus(facts.Page!);
        Check(stop.Contains("2", StringComparison.Ordinal) && stop.Contains("5", StringComparison.Ordinal) && stop.Contains("cancelled by budget", StringComparison.Ordinal), "exit stop status: " + stop);
    }

    // W5.7, Never #2, #3: nu coordinates + 36 catalogue rows in ascending id order, lookup by id,
    // mark signed multiplicities with overflow guard, check sent to host, neutral output saying "labels not predicted".
    private static void K2CapFactsNuCorrectionsOrderLookupAndHostCheck()
    {
        var at = new JumbleHead("o1", 4, AdrP8Digest(4));
        var facts = new CapFactsModel();
        facts.Stand(at, 57);
        facts.Press(CapFactKind.Nu, AdrP8Hand);

        // Out-of-order catalogue must be rejected.
        var badCat = new CapFactsModel();
        badCat.Stand(at, 57);
        badCat.Press(CapFactKind.Nu, AdrP8Hand);
        Check(badCat.Follow(_ => AdrP8Says("nu", "complete", at, null,
            $"{{\"catalogue\":{K2CfCatalogueJson(36, reverse: true)},\"check\":null,\"nu\":{{\"defined\":true,\"is_zero\":true,\"nonzero\":[],\"undefined\":null}}}}"), false), "bad catalogue did not end");
        Equal(badCat.Page!.State, CapFactState.Ended, "out-of-order catalogue was accepted");

        // Valid nu + 36 catalogue rows in id order 0..35.
        var asked = new List<string>();
        Check(facts.Follow(q =>
        {
            asked.Add(q);
            return AdrP8Says("nu", "complete", at, null,
                $"{{\"catalogue\":{K2CfCatalogueJson(36)},\"check\":null,\"nu\":{{\"defined\":true,\"is_zero\":false,\"nonzero\":[[\"b8\",1],[\"C5_17\",2]],\"undefined\":null}}}}");
        }, false), "nu failed");
        Equal(facts.Catalogue.Count, 36, "catalogue must hold 36 corrections");
        Sequence(facts.Catalogue.Select(r => r.Id), Enumerable.Range(0, 36), "catalogue not in ascending id order");

        // Lookup by id (0..35 or c00..c35).
        Equal(CapFactsModel.ParseCorrectionId("0"), 0);
        Equal(CapFactsModel.ParseCorrectionId("c07"), 7);
        Equal(CapFactsModel.ParseCorrectionId("C35"), 35);
        Equal(CapFactsModel.ParseCorrectionId("36"), null);
        Equal(CapFactsModel.ParseCorrectionId("-1"), null);
        Check(facts.LookupCorrection(12, AdrP8Hand), "LookupCorrection failed");
        Equal((facts.SelectedCorrection, facts.LookedUpCorrection), (12, 12));
        string rowLine = facts.CorrectionLine(facts.Catalogue[12]);
        Check(rowLine.Contains("c12", StringComparison.Ordinal) && rowLine.Contains("b12", StringComparison.Ordinal), "correction line missing label or static nu: " + rowLine);

        // Mark signed multiplicities, overflow guard, and ascending id order.
        Equal(CapFactsModel.ParseMark("c07 -2"), (7, -2));
        Equal(CapFactsModel.ParseMark("35 +1"), (35, 1));
        Equal(CapFactsModel.ParseMark("35 999999999999"), null);
        Check(facts.MarkCorrection(35, 1, AdrP8Hand) && facts.MarkCorrection(7, -2, AdrP8Hand), "mark failed");
        Sequence(facts.Marks.Select(p => (p.Key, p.Value)), new[] { (7, -2), (35, 1) }, "marks not in ascending id order");
        Check(facts.MarkRefusal(35, int.MaxValue) != null && !facts.MarkCorrection(35, int.MaxValue, AdrP8Hand), "overflow mark not refused");

        // Check sends {"kind":"nu","corrections":[[7,-2],[35,1]]} to host and shows "labels not predicted".
        Equal(facts.PressCheckCorrections(AdrP8Hand), null, "PressCheckCorrections failed");
        Check(facts.CheckingNu, "CheckingNu not set");
        asked.Clear();
        string zeroCheckJson = $"{{\"catalogue\":{K2CfCatalogueJson(36)},\"check\":{{\"defined\":true,\"is_zero\":true,\"labels_not_predicted\":true,\"nonzero\":[],\"predicted\":[{string.Join(",", Enumerable.Repeat(0, 45))}],\"set\":[[7,-2],[35,1]],\"undefined\":null}},\"nu\":{{\"defined\":true,\"is_zero\":false,\"nonzero\":[[\"b8\",1],[\"C5_17\",2]],\"undefined\":null}}}}";
        Check(facts.Follow(q => { asked.Add(q); return AdrP8Says("nu", "complete", at, null, zeroCheckJson); }, false), "nu check did not complete");
        Equal(asked.Single(), "{\"kind\":\"nu\",\"corrections\":[[7,-2],[35,1]]}", "host request did not carry exact corrections");
        Check(facts.CheckedNu is { Defined: true, IsZero: true, LabelsNotPredicted: true }, "CheckedNu not populated");
        string checkLine = facts.NuCheckLine!;
        Check(checkLine.Contains("ν after this set", StringComparison.Ordinal) && checkLine.Contains("zero", StringComparison.Ordinal)
            && checkLine.Contains("labels not predicted", StringComparison.Ordinal), "check line missing required words: " + checkLine);

        // Editing marks clears CheckedNu immediately.
        Check(facts.MarkCorrection(7, 2, AdrP8Hand), "unmark via +2 failed");
        Check(!facts.Marks.ContainsKey(7) && facts.CheckedNu == null, "mark edit left stale check");

        // Off-lattice check: shows "undefined" + reason and "labels not predicted", NEVER "zero" or "0".
        Equal(facts.PressCheckCorrections(AdrP8Hand), null);
        string offCheckJson = $"{{\"catalogue\":{K2CfCatalogueJson(36)},\"check\":{{\"defined\":false,\"is_zero\":null,\"labels_not_predicted\":true,\"predicted\":null,\"set\":[[35,1]],\"undefined\":\"off_lattice\"}},\"nu\":{{\"defined\":false,\"is_zero\":null,\"undefined\":\"off_lattice\",\"values\":null}}}}";
        Check(facts.Follow(_ => AdrP8Says("nu", "complete", at, null, offCheckJson), false), "off-lattice check did not complete");
        string offLine = facts.NuCheckLine!;
        Check(offLine.Contains("undefined", StringComparison.Ordinal) && offLine.Contains("off the lattice", StringComparison.Ordinal)
            && offLine.Contains("labels not predicted", StringComparison.Ordinal) && !offLine.Contains(": zero", StringComparison.Ordinal),
            "off-lattice check showed zero or omitted reason: " + offLine);

        // Empty set refused on Check; Forget clears marks and check.
        facts.ClearCorrections(AdrP8Hand);
        Check(facts.PressCheckCorrections(AdrP8Hand) != null, "empty check was allowed");
        facts.MarkCorrection(0, 1, AdrP8Hand);
        facts.Forget();
        Equal((facts.Marks.Count, facts.CheckedNu, facts.LookedUpCorrection), (0, (NuCheckFact?)null, (int?)null));
    }

    // Never #3 + wiring checks: no ranking/proposing words in W5 files, W5 rows leave SampleRows/Instead, no hardcoded colours/sizes/timings in CapFactsView.
    private static void K2CapFactsHumanSolveBoundaryAndLiveRows()
    {
        var ranks = new Regex(@"\b(best|better|good|great|worse|worst|bad|recommend\w*|suggest\w*|prefer\w*|optimal|ideal|improv\w*|safe\w*|favou?r\w*|winner|rank\w*|progress|should|try this|closer|ahead|warning|danger\w*)\b",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

        string[] w5Files =
        {
            "tools/looklab/app/Chrome/Model/CapFacts.cs",
            "tools/looklab/app/Chrome/Ui/CapFactsView.cs",
            "renderer/shell/project/ShellAdapters.CapFacts.cs",
        };
        foreach (string rel in w5Files)
        {
            string full = Path.Combine(Root, rel);
            Check(File.Exists(full), "missing W5 file: " + rel);
            string text = File.ReadAllText(full);
            foreach (string line in text.Split('\n').Select(l => l.Trim()).Where(l => !l.StartsWith("//", StringComparison.Ordinal)))
                foreach (Match m in Regex.Matches(line, "\"((?:[^\"\\\\]|\\\\.)*)\""))
                    Check(!ranks.IsMatch(m.Groups[1].Value), $"{rel} contains forbidden ranking word: {m.Groups[1].Value}");
        }

        // CapFactsView uses tokens / PartStyles only: no hardcoded Color constructors or raw timer calls.
        string viewSrc = Read("app/Chrome/Ui/CapFactsView.cs");
        Check(!viewSrc.Contains("new Color(", StringComparison.Ordinal) && !viewSrc.Contains("Colors.", StringComparison.Ordinal)
            && !viewSrc.Contains("GetTicksMsec", StringComparison.Ordinal), "CapFactsView hardcodes colour or timing");

        // All W5 rows have left SampleRows and Instead.
        string[] liveRows =
        {
            "jumble.straddlers", "jumble.certificate.inspect", "jumble.focus.straddlers",
            "jumble.covers", "jumble.nu", "jumble.corrections.mark", "jumble.correction.lookup", "jumble.corrections.check",
        };
        var insteadAll = new HashSet<string>(Instead.Rows.Concat(Instead.OfSamples), StringComparer.Ordinal);
        foreach (string row in liveRows)
        {
            Check(!SampleRows.Has(row), row + " is still in SampleRows");
            Check(!insteadAll.Contains(row), row + " is still in Instead");
        }
    }
}
