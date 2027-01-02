using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// Package P8 of the ADR round, the half without a frame: the dial, the line of N, three repairs side by side, the facts of a cap
// and the gauges.
internal static partial class Program
{
    static partial void AdrP8Tests(List<(string Name, Action Run)> tests) { tests.AddRange(AdrP8All()); tests.AddRange(AdrP8WindowAll()); }

    private static IEnumerable<(string Name, Action Run)> AdrP8All() => new (string, Action)[]
    {
        ("AdrP8TheSixtyPlaces", AdrP8TheSixtyPlaces),
        ("AdrP8APlaceNeverMoves", AdrP8APlaceNeverMoves),
        ("AdrP8ATwistByKeyPressAndNumberIsOneStep", AdrP8ATwistByKeyPressAndNumberIsOneStep),
        ("AdrP8NothingIsLaidByItself", AdrP8NothingIsLaidByItself),
        ("AdrP8FiveWordsAndOnlyBlockedSaysWhat", AdrP8FiveWordsAndOnlyBlockedSaysWhat),
        ("AdrP8ABlockedPlaceAfterKeptStepsGoesToTheRow", AdrP8ABlockedPlaceAfterKeptStepsGoesToTheRow),
        ("AdrP8ACheckStandsOnlyAtItsOwnCapAndState", AdrP8ACheckStandsOnlyAtItsOwnCapAndState),
        ("AdrP8TheLineOverFortyCommits", AdrP8TheLineOverFortyCommits),
        ("AdrP8OneDigestAtTwoStepsAndJumbleOffAndOn", AdrP8OneDigestAtTwoStepsAndJumbleOffAndOn),
        ("AdrP8ALateOrForeignPageGivesNothing", AdrP8ALateOrForeignPageGivesNothing),
        ("AdrP8ALongLineAsksLittleAfterACommit", AdrP8ALongLineAsksLittleAfterACommit),
        ("AdrP8AThinLineKeepsEveryPeak", AdrP8AThinLineKeepsEveryPeak),
        ("AdrP8ThreeRowsInTheOrderOfPutting", AdrP8ThreeRowsInTheOrderOfPutting),
        ("AdrP8NoAnswerStandsBesideAnotherRow", AdrP8NoAnswerStandsBesideAnotherRow),
        ("AdrP8AtMostFourWordsAndNoneForTheList", AdrP8AtMostFourWordsAndNoneForTheList),
        ("AdrP8TheGauges", AdrP8TheGauges),
        ("AdrP8TheGaugesKnowNoOtherState", AdrP8TheGaugesKnowNoOtherState),
        ("AdrP8WhatHasNoNumberSaysWhy", AdrP8WhatHasNoNumberSaysWhy),
        ("AdrP8TheEndOfAScaleSaysWhatItIs", AdrP8TheEndOfAScaleSaysWhatItIs),
        ("AdrP8ARefusedWordStandsWithItsReason", AdrP8ARefusedWordStandsWithItsReason),
        ("AdrP8AListThatStopsSaysSo", AdrP8AListThatStopsSaysSo),
        ("AdrP8ASeatCountsWhatIsNotKnown", AdrP8ASeatCountsWhatIsNotKnown),
        ("AdrP8TheFiveFactsOfACap", AdrP8TheFiveFactsOfACap),
        ("AdrP8OneFactIsAskedForAtATime", AdrP8OneFactIsAskedForAtATime),
        ("AdrP8NoWordRanks", AdrP8NoWordRanks),
        ("AdrP8TheFakeHostSpeaksAsTheRealOne", AdrP8TheFakeHostSpeaksAsTheRealOne),
        ("AdrP8UndecidedHasItsWord", AdrP8UndecidedHasItsWord),
        ("AdrP8TheDialSaysOfWhichStateItSpeaks", AdrP8TheDialSaysOfWhichStateItSpeaks),
        ("AdrP8NoTwoNumbersOfTheDialTouch", AdrP8NoTwoNumbersOfTheDialTouch),
        ("AdrP8TheWholeRoomStandsOnOneHead", AdrP8TheWholeRoomStandsOnOneHead),
        ("AdrP8NothingIsAskedForWhatIsNotShown", AdrP8NothingIsAskedForWhatIsNotShown),
        ("AdrP8ThePreviewGivesItsTurnsOnce", AdrP8ThePreviewGivesItsTurnsOnce),
        ("AdrP8WithoutARowNothingIsLaid", AdrP8WithoutARowNothingIsLaid),
        ("AdrP8ABlockedCapBarsItsPlacesWithItsPieces", AdrP8ABlockedCapBarsItsPlacesWithItsPieces),
        ("AdrP8AnotherSolveLeavesNothing", AdrP8AnotherSolveLeavesNothing),
    };

    // The row of steps as IStepsHost has it: the first press puts a loose step, the same turn once more says yes to it.
    private sealed class AdrP8Steps : IStepsHost
    {
        public readonly List<RowStep> Turns = new();
        public int Yes;
        public string? Why;
        public StepsRow Row { get; private set; } = StepsRow.Empty;
        public event Action? Changed;
        public string? Put(RowStep turn, UserEvent asked)
        {
            Turns.Add(turn); bool again = Row.Loose?.Word == turn.Word; if (again) Yes++;
            Row = Row with { Loose = again ? null : turn }; Changed?.Invoke(); return Why;
        }
        public void Keep() => Row = Row with { Steps = Row.Steps.Append(Row.Loose!).ToArray(), Loose = null };
        public void Empty() => Row = StepsRow.Empty;
        public string? Lead(RowStep turn, UserEvent asked) => throw new InvalidOperationException("the dial leads no turn");
        public string? Add(RowStep macro, UserEvent asked) => throw new InvalidOperationException("the dial adds no macro");
    }

    private static readonly UserEvent AdrP8Hand = UserEvent.Click("test");
    private static string AdrP8Digest(long of) => of.ToString("x64", CultureInfo.InvariantCulture);
    private static SeatKeys AdrP8Seats() => SeatKeys.Read(Read("data/design/keymap.json"))!;

    // The envelope of m6h_jumble_observe, as format_envelope writes it.
    private static string AdrP8Says(string kind, string state, JumbleHead? at, int? cap = null, string result = "null", ulong? revision = null, string cut = "null", string refusal = "null", string message = "null") =>
        "{\"counter\":1,\"cut_off\":" + cut + ",\"key\":" + (at == null ? "null" : $"{{\"cap\":{cap?.ToString(CultureInfo.InvariantCulture) ?? "null"},\"digest\":\"{at.Digest}\",\"epoch\":1,\"menu\":\"m\",\"opening\":\"{at.Opening}\",\"session\":\"s\"}}")
        + $",\"kind\":\"{kind}\",\"message\":{message},\"protection_revision\":0,\"refusal\":{refusal},\"result\":{result},\"revision\":{revision ?? at?.Revision ?? 0},\"state\":\"{state}\",\"version\":1}}";

    // A solve and its host. The way holds the steps since Jumble went on; a state is a number, and its N and heights follow from it.
    private sealed class AdrP8Host
    {
        public JumbleHead Head = new("o1", 1, AdrP8Digest(0));
        public readonly List<(long Step, long State)> Way = new();
        public readonly HashSet<long> Counted = new();
        public readonly List<string> Questions = new();
        public bool CountsAtOnce = true;
        public long Last;
        // The answer of a word: null is "pending". The key is the word and the cap that was asked with it.
        public Func<string, int?, string?>? After;
        public Func<string, string?>? Instead;

        public static long N(long state) => state == 0 ? 0 : 400 + state * 7919 % 5003;
        public static TrendHeights Heights(long state) => new(state * 31 % 997, state * 17 % 499, state * 5 % 97, state % 11);

        public void Commit(long state) { Way.Add((++Last, state)); Moved(); }
        public void Moved() => Head = Head with { Revision = Head.Revision + 1, Digest = AdrP8Digest(Way.Count == 0 ? 0 : Way[^1].State) };
        public TrendRow[] Line() => Way.Select(at => new TrendRow(at.Step, N(at.State), Heights(at.State))).ToArray();

        public string? Observe(string request)
        {
            Questions.Add(request);
            if (Instead?.Invoke(request) is { } other) return other;
            using JsonDocument document = JsonDocument.Parse(request);
            JsonElement asked = document.RootElement;
            string kind = asked.GetProperty("kind").GetString()!;
            if (kind == "trend") return Trend(asked.GetProperty("after_step").GetInt64(), asked.GetProperty("limit").GetInt32());
            int? cap = asked.TryGetProperty("cap", out JsonElement c) && c.ValueKind == JsonValueKind.Number ? c.GetInt32() : null;
            if (kind != "after") throw new InvalidOperationException("no such question here: " + kind);
            string word = string.Join(" ", asked.GetProperty("letters").EnumerateArray().Select(l => l.GetProperty("cap").GetInt32() + ":" + l.GetProperty("letter").GetProperty("request").GetString()!.TrimEnd('\n').Split('|')[^1]));
            return After?.Invoke(word, cap) is { } result ? AdrP8Says("after", "complete", Head, cap, result) : AdrP8Says("after", "pending", Head, cap);
        }

        // As Gauges::trend gives a page: the rows after the step, null for what is not counted, the newest counted first.
        private string Trend(long after, int limit)
        {
            if (CountsAtOnce) foreach (var (_, state) in Way) Counted.Add(state);
            (long Step, long State)[] rest = Way.Where(at => at.Step > after).ToArray(), shown = rest.Take(limit).ToArray();
            string rows = string.Join(",", shown.Select(at => Counted.Contains(at.State)
                ? $"[{at.Step},{N(at.State)},[{Heights(at.State).N2},{Heights(at.State).N4},{Heights(at.State).N6},{Heights(at.State).Above6}]]" : $"[{at.Step},null,null]"));
            string next = rest.Length > shown.Length ? shown[^1].Step.ToString(CultureInfo.InvariantCulture) : "null";
            return AdrP8Says("trend", shown.All(at => Counted.Contains(at.State)) ? "complete" : "pending", Head, null, $"{{\"head\":\"{Head.Digest}\",\"kind\":\"trend\",\"next\":{next},\"steps\":[{rows}]}}");
        }

        // The numbers of a word as Numbers::json writes them.
        public string Numbers(long now, long then, int blocked = 5, int blockedThen = 4, string stay = "3,17", (int Id, long Now, long Then)? cap = null, int above = 0, int aboveThen = 0) =>
            $"{{\"above_6\":{{\"now\":{above},\"then\":{aboveThen}}},\"blocked\":{{\"now\":{blocked},\"stay\":[{stay}],\"then\":{blockedThen}}},\"cap\":{(cap is { } c ? $"{{\"id\":{c.Id},\"now\":{c.Now},\"then\":{c.Then}}}" : "null")},"
            + $"\"head\":\"{Head.Digest}\",\"heights\":{{\"now\":[1,2,3],\"then\":[4,5,6]}},\"kind\":\"after\",\"largest\":{{\"now\":{(above == 0 ? "null" : "8")},\"then\":{(aboveThen == 0 ? "null" : "10")}}},\"n\":{{\"now\":{now},\"then\":{then}}}}}";
    }

    // Frames until the line rests, as the window makes them.
    private static int AdrP8Settle(JumbleTrend line, AdrP8Host host, int most = 400)
    {
        line.Stand(host.Head);
        for (int frame = 0; frame < most; frame++)
        {
            int before = host.Questions.Count;
            line.Follow(host.Observe);
            Check(host.Questions.Count <= before + 1, "more than one page in a frame");
            if (host.Questions.Count == before) return frame;
        }
        throw new Exception("the line does not come to rest");
    }

    private static void AdrP8IsTheWay(JumbleTrend line, AdrP8Host host, string when)
    {
        Sequence(line.Rows, host.Line(), when);
        Check(line.Whole && !line.Behind && line.Why == null, when + ": the line is not whole");
    }

    private static void AdrP8TheSixtyPlaces()
    {
        SeatKeys seats = AdrP8Seats();
        var dial = new TwistDial(seats);
        Sequence(dial.Places.Select(p => p.Item).Order(), Enumerable.Range(0, 60), "each item once");
        Sequence(dial.Places.Take(12).Select(p => p.Item), Enumerable.Range(0, 12), "first the 12 that keep the lattice");
        Check(dial.Places.Take(12).All(p => p.Group == 0 && !p.Cycles!.Contains('0')), "a twist of the first twelve moves the inner slab");
        for (int seat = 1; seat <= 4; seat++)
        {
            DialPlace[] group = dial.Places.Skip(seat * 12).Take(12).ToArray();
            Sequence(group.Select(p => p.Item), seats.Seat(seat).Twists.Select(t => t.Item).Order(), "seat " + seat + " in the menu's order");
            // By the menu alone: the twists of a seat are those that bring one and the same slab to the place 0.
            Equal(group.Select(p => Regex.Match(p.Cycles!, @"^\(0[a-d]*?([a-d])\)").Groups[1].Value).Distinct().Single(), "cdba"[seat - 1].ToString(), "the slab of seat " + seat);
            Check(group.All(p => p.Group == seat && p.GroupName == seats.Seat(seat).Label), "the group's name");
        }
        Equal(dial.Places.Where(p => p.Angle is 72 or 144).Count(), 24, "fifth turns"); Equal(dial.Places.Where(p => p.Angle == 180).Count(), 15, "half turns"); Equal(dial.Places.Where(p => p.Angle == 120).Count(), 20, "third turns");
        // Another menu keeps its order and names no group and no cycles.
        var other = new TwistDial(seats, "another menu", "another order");
        Check(other.Places.All(p => p.At == p.Item && p.Group == -1 && p.GroupName == null && p.Cycles == null && p.Angle == null), "another menu is read as the pinned one");
        Check(other.ItemOf(null, seats.Retained[0].Key) == null, "another menu has the seats' keys");
        for (int at = 0; at < 60; at++)
        {
            double turned = TwistDial.Turned(at);
            Equal(TwistDial.Under(100 * Math.Sin(turned), -100 * Math.Cos(turned)), at, "the place under the point");
        }
        Equal(TwistDial.Under(0, 0), null); Equal(TwistDial.Under(double.NaN, 1), null);
    }

    private static void AdrP8APlaceNeverMoves()
    {
        var dial = new TwistDial(AdrP8Seats()); var host = new AdrP8Host();
        var first = dial.Places.Select(p => (p.At, p.Item, p.Group, p.Cycles, p.Angle)).ToArray();
        dial.Choose(40, AdrP8Hand);
        for (int i = 0; i < 40; i++)
        {
            host.Commit(i + 1); dial.Stand(i % 3 == 0 ? null : i * 13 % 600, host.Head, (ulong)(i % 2));
            if (dial.Cap is int cap)
            {
                dial.Read(cap, host.Head, i % 4 == 0 ? CapClass.Blocked : CapClass.AboveFloor);
                var ask = dial.Watching((at, item) => SliceAnswer.Read(item % 2 == 0 ? K2P7Yes(at) : K2P7No(at, "7"), item));
                for (int item = 0; item < 60; item += 7) ask(cap, item);
            }
            Sequence(dial.Places.Select(p => (p.At, p.Item, p.Group, p.Cycles, p.Angle)), first, "a place moved");
            Equal(dial.Chosen, 40, "the chosen place went with a commit");
        }
    }

    private static void AdrP8ATwistByKeyPressAndNumberIsOneStep()
    {
        SeatKeys seats = AdrP8Seats(); var host = new AdrP8Host();
        var dial = new TwistDial(seats); dial.Stand(57, host.Head, 0);
        var steps = new AdrP8Steps(); List<RowStep> put = steps.Turns;
        var keys = seats.Retained.Select(r => (Held: (string?)null, Second: (string?)r.Key, r.Item)).Concat(seats.Held.SelectMany(s => s.Twists.Where(t => t.With != null).Select(t => ((string?)s.Key, t.With, t.Item)))).ToArray();
        Equal(keys.Length, 11 + 44, "the keys of the seats");
        foreach (var (held, second, item) in keys)
        {
            put.Clear();
            Equal(dial.Key(held, second!, UserEvent.Key(second!), steps), null); int byKey = dial.Chosen!.Value;
            dial.Choose(0, AdrP8Hand); Equal(dial.Press(dial.PlaceOf(item), AdrP8Hand, steps), null);
            dial.Choose(0, AdrP8Hand); foreach (char digit in item.ToString(CultureInfo.InvariantCulture)) dial.Digit(digit - '0', AdrP8Hand);
            Equal(dial.Typed, item.ToString(CultureInfo.InvariantCulture)); Equal(dial.Take(UserEvent.Key("Enter"), steps), null);
            Equal((put.Count, put.Distinct().Count(), byKey), (3, 1, dial.PlaceOf(item)), "three ways, one step: " + item);
            Equal((put[0].Word, put[0].Kind, put[0].Name, put[0].Turns, StepTurns.Read(put[0].Word, true)), (TurnRing.Argument(57, item), RowStepKind.Turn, PinnedMenu.Turn(57, item), 1, (57, item)));
        }
        // The seat's own twist, held alone, has no second key: it is reached by its place.
        Equal(dial.ItemOf(seats.Seat(1).Key, "no such key"), null); Equal(dial.ItemOf("no such seat", seats.Retained[0].Key), null);
        // The same press again gives the same turn again: the row of steps takes it as "yes".
        dial.Press(31, AdrP8Hand, steps); put.Clear(); steps.Yes = 0; dial.Press(30, AdrP8Hand, steps); Equal(steps.Yes, 0); dial.Press(30, AdrP8Hand, steps);
        Equal((put.Count, put[0] == put[1], steps.Yes), (2, true, 1), "the second press");
        steps.Why = "it is no turn of this puzzle"; Equal(dial.Press(30, AdrP8Hand, steps), steps.Why, "the row's refusal is not told"); steps.Why = null;
        // Digits: a number that would pass 59 begins anew, and a move of another kind ends it.
        dial.Choose(0, AdrP8Hand); dial.Digit(5, AdrP8Hand); dial.Digit(9, AdrP8Hand); Equal(dial.Choice!.Item, 59);
        dial.Digit(6, AdrP8Hand); Equal((dial.Choice!.Item, dial.Typed), (6, "6")); dial.Digit(0, AdrP8Hand); Equal(dial.Choice!.Item, 6, "60 is no twist, and 0 begins no number");
        dial.Move(1, AdrP8Hand); Equal(dial.Typed, ""); dial.Digit(1, AdrP8Hand); Equal(dial.Choice!.Item, 1);
        // Arrows go round, and by 12 to the same place of the next group.
        dial.Choose(59, AdrP8Hand); dial.Move(1, AdrP8Hand); Equal(dial.Chosen, 0); dial.Move(-1, AdrP8Hand); Equal(dial.Chosen, 59); dial.Move(12, AdrP8Hand); Equal(dial.Chosen, 11);
    }

    private static void AdrP8NothingIsLaidByItself()
    {
        var host = new AdrP8Host(); var dial = new TwistDial(AdrP8Seats()); var steps = new AdrP8Steps();
        Equal(dial.Take(AdrP8Hand, steps), "Jumble is off.");
        dial.Stand(null, host.Head, 0); dial.Choose(20, AdrP8Hand); Equal(dial.Take(AdrP8Hand, steps), TwistDial.NoCap, "the dial named a cap by itself");
        dial.Stand(57, host.Head, 0); dial.Choose(3, AdrP8Hand); dial.Move(1, AdrP8Hand); dial.Digit(4, AdrP8Hand); dial.Digit(2, AdrP8Hand);
        var ask = dial.Watching((cap, item) => SliceAnswer.Read(K2P7Yes(cap), item)); for (int item = 0; item < 60; item++) ask(57, item);
        host.Commit(5); dial.Stand(57, host.Head, 0);
        Equal(steps.Turns.Count, 0, "a move, a check or a commit laid a twist");
        dial.Choose(0, AdrP8Hand); Equal(dial.Take(AdrP8Hand, steps), TwistDial.Resting); Equal(steps.Turns.Count, 0, "rest is a step");
        bool refused = false; try { dial.Take(null!, steps); } catch (ArgumentNullException) { refused = true; }
        Check(refused && steps.Turns.Count == 0, "a twist without the solver's press");
        // It does not wait for a check: a place that is not known, is checked or is undecided is taken, and the host decides.
        foreach (SliceAnswer answer in new[] { SliceAnswer.Failed, SliceAnswer.Pending, SliceAnswer.Undecided })
        { dial.Watching((_, _) => answer)(57, 13); Equal(dial.Press(dial.PlaceOf(13), AdrP8Hand, steps), null); }
        Equal(steps.Turns.Count, 3);
    }

    private static void AdrP8FiveWordsAndOnlyBlockedSaysWhat()
    {
        var host = new AdrP8Host(); var dial = new TwistDial(AdrP8Seats()); dial.Stand(57, host.Head, 0);
        const string uncertain = """{"status":"ok","admissible":false,"failing_status":"uncertain","letter_cap":57,"rim_after":null,"floor":null}""";
        var said = new Dictionary<int, string> { [20] = K2P7Yes(57), [21] = K2P7No(57, "7,1000"), [22] = uncertain, [23] = """{"status":"pending"}""", [24] = "no answer at all", [25] = """{"status":"ok","admissible":false,"failing_status":"blocked","letter_cap":57,"rim_after":null,"floor":null}""" };
        var ask = dial.Watching((_, item) => SliceAnswer.Read(said[item], item)); foreach (int item in said.Keys) ask(57, item);
        DialPlace Of(int item) => dial.Place(dial.PlaceOf(item));
        Sequence(new[] { 20, 21, 22, 23, 24 }.Select(item => Of(item).Word), new[] { "possible", "blocked", "undecided", "checking", "not known" });
        Equal((Of(30).Word, Of(0).Word), ("not known", "rest"), "a place that nobody checked");
        foreach (DialPlace place in dial.Places) Equal(dial.Blocks(place) != null, place.Item is 21 or 25, "what blocks " + place.Item);
        Equal(dial.Blocks(Of(21)), "Blocked: 2 pieces lie across the cut of cap C58: " + PlaceNames.Listed(7) + " " + PlaceNames.Listed(1000) + ".");
        Equal(dial.Blocks(Of(25)), "Blocked: a piece lies across the cut of cap C58.");
        var steps = new AdrP8Steps(); Equal(dial.Press(dial.PlaceOf(21), AdrP8Hand, steps), dial.Blocks(Of(21))); Equal(steps.Turns.Count, 0, "a blocked twist is laid");
        // A check that comes again and fails, waits or stops takes no exact answer away; one that names the pieces adds them.
        foreach (string later in new[] { """{"status":"pending"}""", "no answer", uncertain }) { said[20] = said[21] = later; ask(57, 20); ask(57, 21); Equal((Of(20).Word, Of(21).Word), ("possible", "blocked")); }
        said[25] = K2P7No(57, "9"); ask(57, 25); Equal(dial.Blocks(Of(25)), "Blocked: 1 piece lies across the cut of cap C58: " + PlaceNames.Listed(9) + ".");
        // A blocked cap bars all 59. Any other class says "possible" of none.
        dial.Stand(58, host.Head, 0); dial.Read(58, host.Head, CapClass.AboveFloor); Check(dial.Places.Skip(1).All(p => p.State == DialState.Unknown), "a class says that a twist is possible");
        dial.Read(58, host.Head, CapClass.Blocked, new[] { 7 }); Check(dial.Places.Skip(1).All(p => p.State == DialState.Blocked && p.Pieces.Single() == 7) && dial.Place(0).State == DialState.Rest, "a blocked cap");
    }

    // The engine judges a row turn by turn: a kept turn can open a cap that is blocked on the screen. What the dial knows is of the
    // screen, so it refuses a blocked place only while no step is kept.
    private static void AdrP8ABlockedPlaceAfterKeptStepsGoesToTheRow()
    {
        var host = new AdrP8Host(); var dial = new TwistDial(AdrP8Seats()); int place = dial.PlaceOf(20);
        foreach (bool byCap in new[] { true, false })
        {
            var steps = new AdrP8Steps(); string why = byCap ? "the cap is blocked" : "the twist is blocked";
            dial.Stand(57, host.Head, 0); Equal(dial.Press(place, AdrP8Hand, steps), null); dial.Stand(58, host.Head, 0);
            if (byCap) dial.Read(58, host.Head, CapClass.Blocked, new[] { 7 }); else dial.Watching((cap, item) => SliceAnswer.Read(K2P7No(cap, "7"), item))(58, 20);
            // A loose step alone is no kept one: the next press takes its place, at the state on the screen.
            string blocks = dial.Blocks(dial.Place(place))!; Equal(dial.Press(place, AdrP8Hand, steps), blocks, why); Equal(steps.Turns.Count, 1, why + ", and no step is kept");
            steps.Keep(); Equal(dial.Press(place, AdrP8Hand, steps), null, why + " on the screen, and the row has a kept step"); Equal((steps.Turns.Count, steps.Turns[^1].Word), (2, TurnRing.Argument(58, 20)));
            dial.Press(place, AdrP8Hand, steps); Equal(steps.Yes, 1, "the second press"); steps.Why = "its shadow does not stand yet"; Equal(dial.Press(place, AdrP8Hand, steps), steps.Why); steps.Why = null;
            Equal((dial.Place(place).Word, dial.Blocks(dial.Place(place))), ("blocked", blocks), "what is known of the screen stays"); Equal(dial.Press(0, AdrP8Hand, steps), TwistDial.Resting);
            int put = steps.Turns.Count; steps.Empty(); Equal(dial.Press(place, AdrP8Hand, steps), blocks); Equal(steps.Turns.Count, put, "the row is empty again");
        }
    }

    private static void AdrP8ACheckStandsOnlyAtItsOwnCapAndState()
    {
        var host = new AdrP8Host(); var dial = new TwistDial(AdrP8Seats());
        void Known() { dial.Stand(57, host.Head, 0); dial.Watching((cap, item) => SliceAnswer.Read(K2P7Yes(cap), item))(57, 20); Equal(dial.Place(dial.PlaceOf(20)).State, DialState.Possible); }
        void Gone(string why) => Check(dial.Places.Skip(1).All(p => p.State == DialState.Unknown), why);
        Known(); dial.Stand(58, host.Head, 0); Gone("another cap");
        Known(); dial.Stand(57, host.Head, 1); Gone("other locks");
        Known(); JumbleHead old = host.Head; host.Commit(3); dial.Stand(57, host.Head, 0); Gone("another state");
        dial.Read(57, old, CapClass.Blocked); dial.Read(58, host.Head, CapClass.Blocked); Gone("the class of another state or another cap");
        Known(); host.Moved(); dial.Stand(57, host.Head, 0); Gone("the same state at another step");
        // The state goes while the host is asked, and an answer of another cap.
        dial.Watching((cap, item) => { host.Commit(9); dial.Stand(57, host.Head, 0); return SliceAnswer.Read(K2P7Yes(cap), item); })(57, 20); Gone("an answer that comes to another state");
        dial.Watching((cap, item) => SliceAnswer.Read(K2P7Yes(cap), item))(58, 20); Gone("an answer of another cap");
    }

    private static void AdrP8TheLineOverFortyCommits()
    {
        var host = new AdrP8Host(); var line = new JumbleTrend(7); var undone = new Stack<(long, long)>(); var draw = new Random(5);
        Equal(line.Line, "Jumble is off."); AdrP8Settle(line, host); Check(line.Whole && line.Rows.Count == 0, "Jumble is on and nothing is committed"); Equal(line.Line, "No step since Jumble went on.");
        int commits = 0, back = 0;
        while (commits < 40)
        {
            int what = draw.Next(10);
            if (what < 2 && host.Way.Count > 0) { undone.Push(host.Way[^1]); host.Way.RemoveAt(host.Way.Count - 1); host.Moved(); }
            else if (what == 2 && undone.Count > 0) { host.Way.Add(undone.Pop()); host.Moved(); }
            else if (what == 3 && host.Way.Count > 3)
            {
                // "Go here": several steps back at once. The next commit leaves what was after them for good.
                int to = draw.Next(1, host.Way.Count); while (host.Way.Count > to) { undone.Push(host.Way[^1]); host.Way.RemoveAt(host.Way.Count - 1); } host.Moved(); back++;
            }
            else { host.Commit(draw.Next(1, 100000)); undone.Clear(); commits++; }
            line.Stand(host.Head); Check(line.Behind || line.Rows.Count == 0, "the line of the state before is shown as this one's");
            if (draw.Next(4) == 0) { line.Follow(host.Observe); continue; }
            AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "after " + commits + " commits");
        }
        AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "at the end"); Check(back > 0 && host.Last == 40 && host.Way.Count < 40, "no step was left for good");
        Equal(line.Largest, host.Line().Max(row => row.N));
        // Far back and forth again.
        var way = host.Way.ToArray(); host.Way.RemoveRange(way.Length / 2, way.Length - way.Length / 2); host.Moved(); AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "far back");
        host.Way.Clear(); host.Way.AddRange(way); host.Moved(); AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "forth again");
        host.Way.Clear(); host.Moved(); AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "back to where Jumble went on");
    }

    private static void AdrP8OneDigestAtTwoStepsAndJumbleOffAndOn()
    {
        var host = new AdrP8Host(); var line = new JumbleTrend(2);
        foreach (long state in new long[] { 5, 6, 7 }) host.Commit(state);
        AdrP8Settle(line, host); string digest = host.Head.Digest;
        host.Commit(8); host.Commit(7); Equal(host.Head.Digest, digest, "the state is the one before");
        AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "one state at two steps");
        Equal((line.Rows.Count, line.Rows[2].N == line.Rows[4].N, line.Rows[2].Step, line.Rows[4].Step), (5, true, 3L, 5L));
        line.Choose(3, AdrP8Hand); Equal(line.Chosen!.Step, 3L); line.Move(2, AdrP8Hand); Equal(line.Chosen!.Step, 5L); line.Move(9, AdrP8Hand); Equal(line.Chosen!.Step, 5L);
        // Undone to the first of the two: the digest is the same, only the revision says that it is another place.
        string there = host.Observe("{\"kind\":\"trend\",\"after_step\":4,\"limit\":2}")!;
        host.Way.RemoveRange(3, 2); host.Moved(); Equal(host.Head.Digest, digest); line.Stand(host.Head); Check(!line.Follow(_ => there) && line.Behind, "a page of the other step with the same digest"); AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "the first of the two steps"); Equal(line.Chosen, null, "a step that is not on the way is still chosen");
        // Jumble off takes the line away. On again it begins with the steps after that, also when it went off and on between two frames.
        line.Stand(null); Equal((line.Rows.Count, line.Follow(host.Observe), line.Line), (0, false, "Jumble is off."));
        host.Way.Clear(); host.Last += 2; host.Commit(6); host.Commit(9); AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "on again");
        host.Way.Clear(); host.Last += 2; host.Commit(9); AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "off and on between two frames");
        // Another solve with the very same numbers of steps.
        host.Way.Clear(); host.Last = 0; host.Commit(1); host.Commit(2); host.Head = host.Head with { Opening = "o2" }; line.Stand(host.Head);
        Equal(line.Rows.Count, 0, "the line of another solve"); AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "another solve");
        // The host says that Jumble is off: nothing stays, and nothing is told twice.
        int told = 0; host.Commit(3); line.Stand(host.Head); host.Instead = _ => AdrP8Says("trend", "off", null, revision: host.Head.Revision, refusal: "{\"code\":\"m6h:jumble.off\",\"message\":\"Jumble is off.\"}");
        line.Changed += () => told++; for (int i = 0; i < 5; i++) line.Follow(host.Observe); Equal((line.Rows.Count, told), (0, 1));
        host.Instead = null; AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "after the host said off");
    }

    private static void AdrP8ALateOrForeignPageGivesNothing()
    {
        var host = new AdrP8Host { CountsAtOnce = false }; var line = new JumbleTrend(3); for (int i = 1; i <= 8; i++) host.Commit(i * 11);
        // Nothing is counted: the steps are there, and no number is 0.
        line.Stand(host.Head); for (int i = 0; i < 6; i++) line.Follow(host.Observe);
        Check(line.Rows.Count == 8 && line.Rows.All(row => row.N == null && row.Heights == null) && !line.Whole && line.Largest == null, "a number that is not known"); Equal(line.Line, "Some steps are not known yet.");
        Equal(line.Rows[0].Words, "Step 1: N not known yet · heights not known yet");
        // The newest are counted first; a page that comes late fills what is missing and moves nothing.
        host.Counted.Add(88); host.Counted.Add(77); for (int i = 0; i < 4; i++) line.Follow(host.Observe);
        Sequence(line.Rows.Select(row => row.N), new long?[] { null, null, null, null, null, null, AdrP8Host.N(77), AdrP8Host.N(88) }, "the newest numbers wait for the oldest"); host.CountsAtOnce = true; AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "a page that came late");
        // An answer of the state before, of another solve, of a word, with other heads: none is taken, and the same is asked again.
        JumbleHead old = host.Head; string page = host.Observe("{\"kind\":\"trend\",\"after_step\":0,\"limit\":3}")!; TrendRow[] had = host.Line();
        host.Commit(5); line.Stand(host.Head);
        foreach (string late in new[] { page, page.Replace("\"revision\":" + old.Revision, "\"revision\":" + host.Head.Revision, StringComparison.Ordinal), page.Replace("\"kind\":\"trend\",\"message\"", "\"kind\":\"after\",\"message\"", StringComparison.Ordinal),
            AdrP8Says("trend", "pending", host.Head), AdrP8Says("trend", "complete", host.Head with { Opening = "o9" }, null, "{}"), AdrP8Says("trend", "cancelled", host.Head) })
        { host.Instead = _ => late; Check(!line.Follow(host.Observe) && line.Behind && line.Why == null, "taken: " + late); Sequence(line.Rows, had); }
        host.Instead = null; AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "after the late ones");
        // A page that cannot be read, and one that fails: the old line does not stay as this state's.
        foreach (var (answer, why) in new (string?, string)[] { (null, "the host refused the question"), ("{", "the answer cannot be read"), (AdrP8Says("trend", "failed", host.Head with { Revision = host.Head.Revision + 1, Digest = AdrP8Digest(6) }, message: "\"the walk stopped\""), "the walk stopped"),
            (AdrP8Says("trend", "complete", host.Head with { Revision = host.Head.Revision + 1, Digest = AdrP8Digest(6) }, null, $"{{\"head\":\"{AdrP8Digest(6)}\",\"kind\":\"trend\",\"next\":null,\"steps\":[[3,1,[0,0,0,0]],[2,1,[0,0,0,0]]]}}"), "the answer cannot be read") })
        {
            var failing = new JumbleTrend(); AdrP8Settle(failing, host); JumbleHead kept = host.Head; host.Commit(6); failing.Stand(host.Head);
            Check(failing.Follow(_ => answer), "a failure is not told"); Equal((failing.Rows.Count, failing.Why, failing.Follow(host.Observe)), (0, why, false)); Equal(failing.Line, "The line of N does not go on: " + why + ".");
            host.Way.RemoveAt(host.Way.Count - 1); host.Last--; host.Head = kept;
        }
    }

    private static void AdrP8ALongLineAsksLittleAfterACommit()
    {
        var host = new AdrP8Host(); var line = new JumbleTrend(); for (int i = 1; i <= 2300; i++) host.Commit(i);
        AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "2,300 steps"); Equal(host.Questions.Count, 5, "pages of 500");
        host.Questions.Clear(); host.Commit(7); AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "one more"); Equal(host.Questions.Count, 1, "one page after a commit");
        host.Questions.Clear(); host.Way.RemoveRange(1000, host.Way.Count - 1000); host.Moved(); AdrP8Settle(line, host); AdrP8IsTheWay(line, host, "1,300 steps back"); Check(host.Questions.Count <= 14, "asked " + host.Questions.Count + " times");
    }

    private static void AdrP8AThinLineKeepsEveryPeak()
    {
        var host = new AdrP8Host(); var line = new JumbleTrend(); var draw = new Random(9); for (int i = 0; i < 1501; i++) host.Commit(draw.Next(1, 1000000)); AdrP8Settle(line, host);
        foreach (int width in new[] { 1, 7, 220, 1500, 1501, 4000 })
        {
            IReadOnlyList<TrendColumn> columns = line.Thin(width);
            Equal(columns.Count, Math.Min(width, 1501)); Check(ReferenceEquals(columns, line.Thin(width)), "the same line is thinned again");
            Equal((columns[0].From, columns[^1].To), (0, 1500)); Check(columns.Zip(columns.Skip(1)).All(two => two.First.To + 1 == two.Second.From), "a step is in no column, or in two");
            foreach (TrendMeasure measure in Enum.GetValues<TrendMeasure>())
                foreach (TrendColumn column in columns)
                {
                    long[] slow = line.Rows.Skip(column.From).Take(column.To - column.From + 1).Select(row => row.Of(measure)!.Value).ToArray();
                    Equal(column[measure], new TrendStretch(slow[0], slow[^1], slow.Min(), slow.Max(), false), measure + " at " + column.From);
                }
        }
        Equal(line.Under(-5, 100)!.Step, 1L); Equal(line.Under(100, 100)!.Step, 1501L); Equal(line.Under(50, 100)!.Step, 751L); Equal(line.Under(5, 0), null); Equal(line.Thin(0).Count, 0);
        // A value that is missing in a column is told and is no least value.
        var open = new AdrP8Host { CountsAtOnce = false }; open.Commit(3); open.Commit(4); open.Counted.Add(4); var part = new JumbleTrend(); part.Stand(open.Head); part.Follow(open.Observe);
        Equal(part.Thin(1)[0][TrendMeasure.N], new TrendStretch(null, AdrP8Host.N(4), AdrP8Host.N(4), AdrP8Host.N(4), true));
    }

    private const string AdrP8Rows = "[[1,91,50,1,-434],[2,86,14,0,-904],[3,110,7,2,-120],[4,12,8,9,-60],[5,13,8,9,-1]]";
    private static RepairListModel AdrP8List(AdrP8Host host, int cap = 57) =>
        JumbleRepairs.ParseResult(K2RepEnvelope(17, cap, host.Head.Digest, rowsJson: AdrP8Rows), 2, cap, host.Head.Digest).List!;
    private static string AdrP8Word(RepairRow row, int cap) => string.Join(" ", row.Witness(cap).Select(t => t.Cap + ":" + t.Item));
    private static string AdrP8Bytes(RepairListModel list) => JsonSerializer.Serialize(new { list.Rows, list.Focused, list.Cap, list.InputDigest, list.Reason });

    private static void AdrP8ThreeRowsInTheOrderOfPutting()
    {
        var host = new AdrP8Host(); host.Commit(12); RepairListModel list = AdrP8List(host); string before = AdrP8Bytes(list); Equal(list.Rows.Count, 5);
        var compare = new RepairCompare(); Equal(compare.Press(list, list.Rows[0], AdrP8Hand), RepairCompare.NoList, "a row without a state"); compare.Stand(host.Head);
        foreach (int at in new[] { 3, 0, 2 }) Equal(compare.Press(list, list.Rows[at], AdrP8Hand), null);
        Sequence(compare.Rows.Select(r => r.Row.Number), new[] { 4, 1, 3 }, "the order of putting");
        Equal(compare.Press(list, list.Rows[1], AdrP8Hand), "Three rows stand side by side: take one out first."); Equal(compare.Rows.Count, 3);
        host.After = (word, cap) => list.Rows.Where(r => AdrP8Word(r, 57) == word).Select(r => host.Numbers(5000, 5000 + r.DeltaN, stay: r.Number == 1 ? "" : r.Number + ",17", cap: (cap!.Value, 3, r.Number))).FirstOrDefault();
        Check(compare.Follow(host.Observe) && !compare.Follow(host.Observe), "answered once");
        Sequence(compare.Rows.Select(r => r.Word.Numbers!.NThen), new[] { 4940L, 4566L, 4880L }); Sequence(compare.Rows.Select(r => r.Word.Numbers!.Cap!.Value.Then), new[] { 4L, 1L, 3L });
        Sequence(compare.Rows[0].Cells, new[] { "N 5,000 → 4,940", "blocked caps 5 → 4", "stay blocked: C5 C18" }); Equal(compare.Rows[1].Cells[2], "stay blocked: none"); Equal(compare.Rows[0].Word.Numbers!.Now.LargestText, "none");
        Sequence(compare.Rows[2].Turns, new[] { PinnedMenu.Turn(57, 3), PinnedMenu.Turn(110, 7), PinnedMenu.Turn(57, 2) });
        // The same press takes a row out; the others keep their places and their numbers.
        AfterNumbers kept = compare.Rows[2].Word.Numbers!; Equal(compare.Press(list, list.Rows[0], AdrP8Hand), null); Sequence(compare.Rows.Select(r => r.Row.Number), new[] { 4, 3 }); Check(ReferenceEquals(compare.Rows[1].Word.Numbers, kept), "a row changed its answer");
        Equal(compare.Press(list, list.Rows[1], AdrP8Hand), null); Sequence(compare.Rows.Select(r => r.Row.Number), new[] { 4, 3, 2 });
        Equal(AdrP8Bytes(list), before, "the list is not what it was"); Equal(compare.Preview, null, "a row became the preview by itself");
        // A list of another cap takes the rows away; naming a cap does not come here at all.
        compare.Listing(57); Equal(compare.Rows.Count, 3); compare.Listing(60); Equal(compare.Rows.Count, 0);
        // A row of an older list, a row of no list, a list without rows.
        host.Commit(13); compare.Stand(host.Head); Equal(compare.Press(list, list.Rows[0], AdrP8Hand), RepairCompare.OldList); Equal(compare.Press(AdrP8List(host), new RepairRow(9, 1, 2, 3, 4, 5), AdrP8Hand), RepairCompare.NoRow);
        RepairListModel broken = JumbleRepairs.ParseResult(K2RepEnvelope(17, 57, host.Head.Digest, rowsJson: "[[1,91,50,1,434]]"), 2, 57, host.Head.Digest).List!; Check(broken.Error != null, "a row that raises N is in a list");
        Equal(compare.Press(broken, broken.Rows[0], AdrP8Hand), RepairCompare.NoList); Equal(compare.Rows.Count, 0);
    }

    private static void AdrP8NoAnswerStandsBesideAnotherRow()
    {
        var host = new AdrP8Host(); host.Commit(12); RepairListModel list = AdrP8List(host); var compare = new RepairCompare(); compare.Stand(host.Head);
        compare.Press(list, list.Rows[0], AdrP8Hand); compare.Press(list, list.Rows[1], AdrP8Hand);
        // Swapped: the answer of the other row does not fit the change of N of this one.
        host.After = (word, cap) => host.Numbers(5000, word == AdrP8Word(list.Rows[0], 57) ? 5000 - 904 : 5000 - 434, cap: (57, 1, 1)); compare.Follow(host.Observe);
        Check(compare.Rows.All(r => r.Word.Numbers == null && r.Word.Missing == "not known: the answer is not this word's"), "swapped answers stand");
        // Another cap in the answer, and the numbers of another state inside a right envelope.
        foreach (Func<string, string> wrong in new Func<string, string>[] { s => s.Replace("\"id\":57", "\"id\":58", StringComparison.Ordinal), s => s.Replace(host.Head.Digest, AdrP8Digest(99), StringComparison.Ordinal) })
        {
            var one = new RepairCompare(); one.Stand(host.Head); one.Press(list, list.Rows[0], AdrP8Hand); host.After = (_, _) => wrong(host.Numbers(5000, 4566, cap: (57, 1, 1))); one.Follow(host.Observe);
            Check(one.Rows[0].Word is { Numbers: null, Why: not null }, "numbers of something else stand");
        }
        // Late: an answer of the state before gives nothing, and the row waits on. A commit takes the rows away.
        var late = new RepairCompare(); late.Stand(host.Head); late.Press(list, list.Rows[0], AdrP8Hand); host.After = (_, _) => host.Numbers(5000, 4566, cap: (57, 1, 1));
        string old = host.Observe(late.Rows[0].Word.Request())!; host.Moved(); JumbleHead same = host.Head with { Digest = AdrP8Digest(12) }; host.Head = same; late.Stand(same);
        Equal(late.Rows.Count, 0, "rows of the step before, whose state is the same one"); late.Press(list, list.Rows[0], AdrP8Hand); host.Instead = _ => old;
        Check(!late.Follow(host.Observe) && late.Rows[0].Word.Missing == "not known yet", "an old answer is taken"); host.Instead = null; Check(late.Follow(host.Observe) && late.Rows[0].Word.Numbers != null, "the right one is not");
        // The one preview, with and without a named cap.
        late.Show(new[] { (17, 20) }, null); host.After = (_, cap) => host.Numbers(5000, 0, cap: cap is int c ? (c, 2, 0) : null); late.Follow(host.Observe); Equal((late.Preview!.Numbers!.NThen, late.Preview.Numbers.Cap), (0L, null));
        AfterWord shown = late.Preview; late.Show(new[] { (17, 20) }, null); Check(ReferenceEquals(shown, late.Preview), "the same preview is asked for again"); late.Show(new[] { (17, 20) }, 17); Check(late.Preview!.Waits, "the numbers of another cap stay");
        late.Show(null, 17); Equal(late.Preview, null); host.Commit(1); late.Show(new[] { (17, 20) }, 17); late.Stand(host.Head); Equal(late.Preview, null, "the preview of the state before");
    }

    private static void AdrP8AtMostFourWordsAndNoneForTheList()
    {
        var host = new AdrP8Host(); host.Commit(12); RepairListModel list = AdrP8List(host); var compare = new RepairCompare(); compare.Stand(host.Head);
        compare.Follow(host.Observe); Equal(host.Questions.Count, 0, "the list is asked about"); compare.Show(new[] { (17, 20) }, 17);
        foreach (int at in new[] { 0, 1, 2, 3, 4 }) compare.Press(list, list.Rows[at], AdrP8Hand);
        for (int frame = 0; frame < 3; frame++)
        {
            host.Questions.Clear(); compare.Follow(host.Observe); Equal(host.Questions.Count, RepairCompare.Questions, "words in a frame");
            Check(host.Questions[^1].Contains("\"cap\":17,\"letter\"", StringComparison.Ordinal) && host.Questions.SkipLast(1).All(q => q.EndsWith("\"cap\":57}", StringComparison.Ordinal)), "the preview is asked for at the end");
        }
        // What is known is not asked for again.
        host.After = (word, cap) => word == "17:20" ? null : host.Numbers(5000, 5000 + list.Rows.Single(r => AdrP8Word(r, 57) == word).DeltaN, cap: (57, 1, 1)); compare.Follow(host.Observe);
        host.Questions.Clear(); compare.Follow(host.Observe); Equal(host.Questions.Count, 1);
    }

    private static void AdrP8TheGauges()
    {
        (LiveReads reads, _) = K2P7Shown(); LiveJumble live = reads.Now; var head = new JumbleHead(live.Opening, live.Revision, live.Digest); int cap = K2P7Blocked(live.Facts!.Caps);
        var host = new AdrP8Host { Head = head }; var line = new JumbleTrend(); line.Stand(head); var compare = new RepairCompare(); compare.Stand(head); var gauges = new JumbleGauges();
        // No named cap: the third gauge is empty. The number is there, no preview gives a second needle.
        gauges.Read(head, live, null, line, compare); Equal((gauges.N.NowText, gauges.N.Second, gauges.N.ThenText), ("4,492", null, null));
        Equal((gauges.Across.Words, gauges.Across.Needle, gauges.Across.EndText), ("pieces across the named cap: no cap is named", null, null));
        int blocked = Enumerable.Range(0, 600).Count(c => live.Facts.Caps.Class(c) == CapClass.Blocked); Equal((gauges.Blocked.NowText, gauges.Blocked.EndText, gauges.Blocked.Needle), (LiveJumble.N(blocked), "600", blocked / 600.0));
        // The count of the named cap is not there: no needle, and no 0.
        gauges.Read(head, live, cap, line, compare); Equal((gauges.Across.Name, gauges.Across.NowText, gauges.Across.Needle), ("pieces across " + CapNaming.Cell(cap), "not known yet", null));
        live.Facts.Caps.Count(cap, Numeral.Of(40), null); compare.Show(new[] { (cap, 20) }, cap); gauges.Read(head, live, cap, line, compare); Equal((gauges.Across.NowText, gauges.Across.ThenText, gauges.Across.Second), ("40", "not known yet", null));
        // The preview adds a second needle and leaves the first one. What passes the scale stands at its end and says so.
        double first = gauges.N.Needle!.Value; host.After = (_, _) => host.Numbers(4492, 9000, blocked, blocked + 1, cap: (cap, 40, 60)); compare.Follow(host.Observe); gauges.Read(head, live, cap, line, compare);
        Equal((gauges.N.Needle, gauges.N.Second, gauges.N.ThenBeyond, gauges.N.NowBeyond), ((double?)first, 1.0, true, false)); Equal(gauges.N.Words, "N: now 4,492, then 9,000, beyond the scale, scale 0 to 4,492, the largest N known so far");
        Equal((gauges.Across.ThenText, gauges.Across.ThenBeyond, gauges.Blocked.ThenText), ("60", true, LiveJumble.N(blocked + 1)));
        // The scale of N ends at the largest one since Jumble went on, also where the present N is smaller.
        host.Commit(3); host.Way[0] = (1, 634); long largest = AdrP8Host.N(634); host.Head = head; line = new JumbleTrend(); AdrP8Settle(line, host); gauges = new JumbleGauges(); gauges.Read(head, live, null, line, compare); Equal(gauges.N.End, Math.Max(largest, 4492));
        // N at 0 is a number. A preview from there has a scale of its own.
        var calm = new AdrP8Host(); calm.Head = calm.Head with { Digest = K2P7Digest, Revision = 2 }; LiveJumble zero = live with { Facts = live.Facts with { Totals = live.Facts.Totals with { N = Numeral.Of(0) } } }; JumbleHead at = calm.Head;
        line = new JumbleTrend(); AdrP8Settle(line, calm); compare = new RepairCompare(); compare.Stand(at); gauges = new JumbleGauges(); gauges.Read(at, zero, null, line, compare); Equal((gauges.N.NowText, gauges.N.Needle, gauges.N.EndText), ("0", 0.0, "0"));
        compare.Show(new[] { (17, 20) }, null); calm.After = (_, _) => calm.Numbers(0, 434); compare.Follow(calm.Observe); gauges.Read(at, zero, null, line, compare); Equal((gauges.N.Needle, gauges.N.Second, gauges.N.EndText, gauges.N.ThenBeyond), (0.0, 1.0, "434", false));
        // Nothing is known: the scale of the blocked caps stays, no needle stands at 0, and the words are not those of 0.
        gauges = new JumbleGauges(); gauges.Read(at, LiveJumble.Unknown, null, new JumbleTrend(), new RepairCompare()); Equal((gauges.N.Needle, gauges.N.NowText, gauges.Blocked.Needle, gauges.Blocked.EndText), (null, "not known yet", null, "600"));
    }

    private static void AdrP8TheGaugesKnowNoOtherState()
    {
        (LiveReads reads, _) = K2P7Shown(); LiveJumble live = reads.Now; var head = new JumbleHead(live.Opening, live.Revision, live.Digest); var host = new AdrP8Host { Head = head }; var line = new JumbleTrend(); line.Stand(head);
        var compare = new RepairCompare(); compare.Stand(head); compare.Show(new[] { (17, 20) }, 17); host.After = (_, _) => host.Numbers(4492, 9000, cap: (17, 1, 2)); compare.Follow(host.Observe); var gauges = new JumbleGauges(); gauges.Read(head, live, 17, line, compare);
        // The window shows the next state, and record, line and preview are still those of the one before: the ends stay, the needles go.
        JumbleHead next = head with { Revision = 3 }; gauges.Read(next, live, 17, line, compare);
        Equal((gauges.N.Needle, gauges.N.Second, gauges.N.NowText, gauges.N.EndText), (null, null, "not known yet", "4,492")); Equal((gauges.Blocked.Needle, gauges.Across.Second), (null, null));
        // A preview that was asked with another cap says nothing of the named one.
        gauges.Read(head, live, 18, line, compare); Equal((gauges.Across.Second, gauges.Across.ThenText), (null, "not known yet"));
        // Another solve begins its own scales; without a jumbled state there is nothing.
        gauges.Read(new JumbleHead("o9", 3, live.Digest), LiveJumble.Unknown, 17, line, compare); Equal((gauges.N.End, gauges.Across.End), (null, null));
        gauges.Read(null, live, 17, line, compare); Equal((gauges.N.Needle, gauges.Across.NowText), (null, "Jumble is off"));
    }

    // A refusal as the engine writes it, with its full stop (after.rs), and what the window says of it.
    private const string AdrP8Refusal = "Turn 2 of the word cannot be made: a piece lies across the cut of cap 57.", AdrP8Refused = "Turn 2 of the word cannot be made: a piece lies across the cut of cap C58";
    private static string AdrP8NoWord(JumbleHead at, int? cap) => AdrP8Says("after", "refused", at, cap, refusal: $"{{\"code\":\"word\",\"message\":\"{AdrP8Refusal}\"}}");

    // "not known yet" is only for what is on its way. What ended without a number says that, and why.
    private static void AdrP8WhatHasNoNumberSaysWhy()
    {
        (LiveReads reads, _) = K2P7Shown(); LiveJumble live = reads.Now; var head = new JumbleHead(live.Opening, live.Revision, live.Digest); int cap = K2P7Blocked(live.Facts!.Caps);
        var line = new JumbleTrend(); line.Stand(head); var none = new RepairCompare(); none.Stand(head); var gauges = new JumbleGauges();
        foreach (var (says, why) in new (string?, string)[] { (AdrP8NoWord(head, cap), AdrP8Refused), (AdrP8Says("after", "failed", head, cap, message: "\"no memory\""), "no memory"), ("{", "the answer cannot be read"), (null, "the host refused the question") })
        {
            var compare = new RepairCompare(); compare.Stand(head); compare.Show(new[] { (cap, 20), (57, 1) }, cap); gauges.Read(head, live, cap, line, compare);
            foreach (Gauge gauge in new[] { gauges.N, gauges.Blocked, gauges.Across }) Equal(gauge.ThenText, "not known yet");
            int asked = 0; for (int i = 0; i < 3; i++) compare.Follow(_ => { asked++; return says; }); Equal(asked, 1, "a word that ended is asked about again"); gauges.Read(head, live, cap, line, compare);
            foreach (Gauge gauge in new[] { gauges.N, gauges.Blocked, gauges.Across })
            {
                Equal((gauge.Second, gauge.ThenText), (null, "not known"), gauge.Name + " after a preview that ended: " + why);
                Check(gauge.Words.EndsWith(", then not known: " + why, StringComparison.Ordinal) || gauge.Words.Contains(", then not known: " + why + ", scale", StringComparison.Ordinal), gauge.Words);
            }
            Equal(gauges.N.NowText, "4,492", "the number of the state on the screen stays");
        }
        // The same for the first needle: a count that ended, caps that stay undecided, a total that is not whole, facts that could not be read.
        gauges.Read(head, live, cap, line, none); Equal(gauges.Across.Words, "pieces across " + CapNaming.Cell(cap) + ": now not known yet"); live.Facts.Caps.Count(cap, Numeral.Incomplete, CapStraddlers.AtLimit);
        gauges.Read(head, live, cap, line, none); Equal((gauges.Across.NowText, gauges.Across.Words), ("not known", "pieces across " + CapNaming.Cell(cap) + ": now not known: the exact check stopped at its limit"));
        LiveJumble open = live with { Facts = live.Facts with { Caps = CapMapModel.Pending(), Totals = live.Facts.Totals with { N = Numeral.Incomplete } } }; gauges.Read(head, open, cap, line, none);
        Equal((gauges.Across.NowText, gauges.Blocked.Words), ("not known", "blocked caps: now not known: the exact check stopped at its limit, scale 0 to 600")); Check(gauges.N.Words.StartsWith("N: now not known: the count is not whole", StringComparison.Ordinal), gauges.N.Words);
        LiveJumble failed = live with { State = LiveState.Failed, Facts = null, Message = "no memory" }; gauges.Read(head, failed, cap, line, none); Equal(gauges.Blocked.Words, "blocked caps: now not known: no memory, scale 0 to 600"); Equal((gauges.N.NowText, gauges.Across.NowText), ("not known", "not known"));
        gauges.Read(head, live with { State = LiveState.Pending, Facts = null }, cap, line, none); Equal((gauges.N.NowText, gauges.Blocked.NowText, gauges.Across.NowText), ("not known yet", "not known yet", "not known yet"));
        // With Jumble off nothing is on its way.
        gauges.Read(null, live, cap, line, none); Equal((gauges.N.NowText, gauges.Blocked.NowText, gauges.Across.NowText), ("Jumble is off", "Jumble is off", "Jumble is off"));
    }

    private static void AdrP8TheEndOfAScaleSaysWhatItIs()
    {
        (LiveReads reads, _) = K2P7Shown(); LiveJumble live = reads.Now; var head = new JumbleHead(live.Opening, live.Revision, live.Digest); int cap = K2P7Blocked(live.Facts!.Caps);
        var host = new AdrP8Host { Head = head, CountsAtOnce = false }; host.Way.Add((1, 634)); host.Way.Add((2, 3)); var line = new JumbleTrend(); var compare = new RepairCompare(); compare.Stand(head); var gauges = new JumbleGauges();
        const string soFar = ", the largest N known so far", since = ", the largest N since Jumble went on"; string most = LiveJumble.N(Math.Max(AdrP8Host.N(634), 4492));
        void Ends(string with, string when) { gauges.Read(head, live, null, line, compare); Check(gauges.N.Words.EndsWith(with, StringComparison.Ordinal), when + ": " + gauges.N.Words); }
        Ends("scale 0 to 4,492" + soFar, "the line is of no state"); line.Stand(head); Ends(soFar, "nothing of the line is there"); line.Follow(host.Observe); Ends(soFar, "its numbers are missing");
        host.CountsAtOnce = true; AdrP8Settle(line, host); Ends("scale 0 to " + most + since, "the line is whole");
        var stopped = new JumbleTrend(); stopped.Stand(head); stopped.Follow(_ => null); Check(stopped.Why != null, "the line goes on"); line = stopped; gauges = new JumbleGauges(); Ends("scale 0 to 4,492" + soFar, "the line has ended without its numbers");
        // The host keeps no history of one cap: that end is what this window has seen, and its words say so.
        live.Facts.Caps.Count(cap, Numeral.Of(40), null); gauges.Read(head, live, cap, line, compare); Equal(gauges.Across.Words, "pieces across " + CapNaming.Cell(cap) + ": now 40, scale 0 to 40, the largest number that this window has seen there");
        live.Facts.Caps.Count(cap, Numeral.Of(30), null); gauges.Read(head, live, cap, line, compare); Equal(gauges.Across.Words, "pieces across " + CapNaming.Cell(cap) + ": now 30, scale 0 to 40, the largest number that this window has seen there");
        // From 0 the preview's number gives the end, and the words do not call it the largest one.
        live.Facts.Caps.Count(cap, Numeral.Of(0), null); gauges = new JumbleGauges(); compare.Show(new[] { (17, 20) }, cap); host.After = (_, _) => host.Numbers(4492, 9000, cap: (cap, 0, 6)); compare.Follow(host.Observe); gauges.Read(head, live, cap, line, compare);
        Equal(gauges.Across.Words, "pieces across " + CapNaming.Cell(cap) + ": now 0, then 6, scale 0 to 6, the number after the preview"); Check(gauges.Blocked.Words.EndsWith(", scale 0 to 600", StringComparison.Ordinal), gauges.Blocked.Words);
    }

    private static void AdrP8ARefusedWordStandsWithItsReason()
    {
        var host = new AdrP8Host(); host.Commit(12); RepairListModel list = AdrP8List(host); var compare = new RepairCompare(); compare.Stand(host.Head);
        foreach (int at in new[] { 0, 1, 2 }) compare.Press(list, list.Rows[at], AdrP8Hand);
        // The second of three words is refused: it says why, beside its turns, and the two others have their numbers.
        string refused = compare.Rows[1].Word.Request(); host.Instead = request => request == refused ? AdrP8NoWord(host.Head, 57) : null;
        host.After = (word, _) => host.Numbers(5000, 5000 + list.Rows.Single(r => AdrP8Word(r, 57) == word).DeltaN, cap: (57, 1, 1)); Check(compare.Follow(host.Observe), "nothing came");
        Sequence(compare.Rows[1].Cells, new[] { "not known: " + AdrP8Refused }); Check(compare.Rows[1].Turns.Count == compare.Rows[1].Row.Witness(57).Count && compare.Rows[0].Cells.Count == 3 && compare.Rows[2].Cells.Count == 3, "a refused word takes its neighbours along");
        host.Questions.Clear(); Check(!compare.Follow(host.Observe) && host.Questions.Count == 0, "a refused word is asked about again");
        // The reason belongs to the state: at another one the row is gone, and there the same word is asked about anew.
        host.Instead = null; RepairRow row = list.Rows[1]; host.Moved(); host.Head = host.Head with { Digest = AdrP8Digest(12) }; compare.Stand(host.Head); Equal(compare.Press(list, row, AdrP8Hand), null); Check(compare.Rows.Single().Word.Waits, "the refusal of the state before stays");
        compare.Follow(host.Observe); Check(compare.Rows.Single().Word.Numbers != null, "the word is not asked about at the new state");
    }

    private static void AdrP8AListThatStopsSaysSo()
    {
        var at = new JumbleHead("o1", 4, AdrP8Digest(4)); string refusal = $"{{\"code\":\"word\",\"message\":\"{AdrP8Refusal}\"}}";
        foreach (var (kind, name, cap, first, line) in new[]
        {
            (CapFactKind.Straddlers, "straddlers", (int?)57, $"{{\"blocked\":true,\"cap\":57,\"counts\":{{}},\"exact_evaluations\":9,\"next\":7,\"rows\":[{AdrP8Certificate(7)}],\"total\":3}}", "3 pieces lie across the cut of cap C58."),
            (CapFactKind.Exit, "exit_pieces", null, "{\"allowed\":false,\"checkpoint\":null,\"detail\":null,\"fact\":{\"fact\":\"off_lattice\",\"off\":3},\"next\":4,\"pieces\":[4],\"reason\":\"off_lattice\",\"total\":3}", "Jumble stays on: 3 pieces are off the lattice."),
        })
            foreach (var (says, why) in new (string?, string)[] { (AdrP8Says(name, "failed", at, cap, message: "\"no memory\""), "no memory"), (AdrP8Says(name, "refused", at, cap, refusal: refusal), AdrP8Refused), (AdrP8Says(name, "cut_off", at, cap, cut: "{}"), CapStraddlers.AtLimit), ("{", "the answer cannot be read"), (null, "the host refused the question") })
            {
                var facts = new CapFactsModel(); facts.Stand(at, 57); facts.Press(kind, AdrP8Hand); facts.Follow(_ => AdrP8Says(name, "complete", at, cap, first), false); Equal(facts.Line, line, "the first page alone");
                facts.PressMore(AdrP8Hand); int asked = 0; for (int i = 0; i < 3; i++) facts.Follow(_ => { asked++; return says; }, false);
                Equal((asked, facts.Line), (1, line + " The list stops at 1 of 3: " + why + ".")); Equal(facts.Page!.Straddlers.Count + facts.Page.Pieces.Count, 1, "what was there is gone");
            }
        // The engine's sentence has its full stop, and the window's has one.
        var ended = new CapFactsModel(); ended.Stand(at, 57); ended.Press(CapFactKind.Straddlers, AdrP8Hand); ended.Follow(_ => AdrP8Says("straddlers", "refused", at, 57, refusal: refusal), false); Equal(ended.Line, "Not known: " + AdrP8Refused + ".");
    }

    private static void AdrP8ASeatCountsWhatIsNotKnown()
    {
        var at = new JumbleHead("o1", 4, AdrP8Digest(4)); int[] items = AdrP8Seats().Seat(2).Twists.Select(t => t.Item).Order().ToArray();
        const string uncertain = """{"status":"ok","admissible":false,"failing_status":"uncertain","letter_cap":60,"rim_after":null,"floor":null}""", broken = "{\"status\":\"error\"}";
        string Said(params string[] first)
        {
            var facts = new CapFactsModel(); facts.Stand(at, 60); facts.Press(CapFactKind.Seat, AdrP8Hand); facts.PressSeat(2, AdrP8Hand);
            facts.Follow(_ => AdrP8Says("seat_checks", "complete", at, 60, $"{{\"cap\":60,\"checks\":[{string.Join(",", items.Select((item, i) => $"{{\"check\":{(i < first.Length ? first[i] : K2P7Yes(60))},\"item\":{item}}}"))}],\"items\":[{string.Join(",", items)}],\"seat\":2,\"total\":12}}"), false);
            return facts.Line!;
        }
        Equal(Said(), "Seat 2 at cap C61: 12 of 12 twists are possible."); Equal(Said(K2P7No(60, "7"), K2P7No(60, "7")), "Seat 2 at cap C61: 10 of 12 twists are possible, 2 are blocked.");
        Equal(Said(uncertain), "Seat 2 at cap C61: 11 of 12 twists are possible, 1 is undecided."); Equal(Said(K2P7No(60, "7"), uncertain, broken, broken), "Seat 2 at cap C61: 8 of 12 twists are possible, 1 is blocked, 1 is undecided, 2 are not known.");
    }

    // One certificate as Certificate::to_json writes it.
    private static string AdrP8Certificate(int piece) =>
        $"{{\"grip\":57,\"h_above\":[3,-1,4],\"h_below\":[0,1,1],\"orbit\":8,\"piece\":{piece},\"point_above\":[],\"point_below\":[],\"points_checked_against_all_constraints\":true,\"transport\":0,\"vertex_above\":4,\"vertex_below\":2}}";

    private static void AdrP8TheFiveFactsOfACap()
    {
        var at = new JumbleHead("o1", 4, AdrP8Digest(4)); var facts = new CapFactsModel(); var asked = new List<string>(); Func<string, string?> host = _ => null; Func<string, string?> observe = q => { asked.Add(q); return host(q); };
        facts.Press(CapFactKind.Straddlers, AdrP8Hand); Equal(facts.Line, "Not known: Jumble is off."); facts.Stand(at, null); Equal((facts.Line, facts.Follow(observe, false), asked.Count), ("Name a cap first.", false, 0), "a cap was named by the program");
        // The pieces across the cut, with the exact heights, page by page and only on request.
        facts.Stand(at, 57); Equal(facts.Line, "Not known yet.");
        host = _ => AdrP8Says("straddlers", "complete", at, 57, $"{{\"blocked\":true,\"cap\":57,\"counts\":{{}},\"exact_evaluations\":9,\"next\":7,\"rows\":[{AdrP8Certificate(7)}],\"total\":2}}"); Check(facts.Follow(observe, false), "the pieces");
        Equal(facts.Line, "2 pieces lie across the cut of cap C58."); Equal(facts.Page!.Straddlers.Single(), new Straddler(7, 8, 2, 4, "1√5", "(3 − 1√5)/4")); Check(facts.Page.More && !facts.Follow(observe, false), "the next page comes by itself");
        facts.PressMore(AdrP8Hand); host = _ => AdrP8Says("straddlers", "complete", at, 57, $"{{\"blocked\":true,\"cap\":57,\"counts\":{{}},\"exact_evaluations\":9,\"next\":null,\"rows\":[{AdrP8Certificate(9)}],\"total\":2}}"); Check(facts.Follow(observe, false), "the next page");
        Sequence(facts.Page!.Straddlers.Select(s => s.Piece), new[] { 7, 9 }); Check(asked[^1].EndsWith("\"cap\":57,\"after\":7}", StringComparison.Ordinal) && !facts.Page.More, asked[^1]);
        // The covers, as the window's own model of them reads the 80 caps; a blocked cap has none and says why.
        facts.Press(CapFactKind.Covers, AdrP8Hand); int[] near = Enumerable.Range(100, 80).ToArray();
        string rows = string.Join(",", near.Select(d => $"{{\"c_covers_d\":{(d == 100 ? "{\"reason\":\"blocked\",\"status\":\"not_applicable\"}" : "{\"covers\":false,\"straddlers\":[]}")},\"cap\":{d},\"d_covers_c\":{{\"covers\":true,\"straddlers\":[]}}}}"));
        host = _ => AdrP8Says("covers", "complete", at, 57, $"{{\"domain\":[{string.Join(",", near)}],\"next\":null,\"parameters\":{{\"cap\":57,\"menu_identity\":\"m\",\"menu_order_digest\":\"o\",\"threshold\":3}},\"rows\":[{rows}],\"total\":80}}"); facts.Follow(observe, false);
        Equal((facts.Page!.Covers!.CoveredBy.Count, facts.Page.Covers.CoversCaps.Count, facts.Page.Covers.Undefined.Single()), (80, 0, 100)); Equal(facts.Line, facts.Page.Covers.DomainLine());
        var blockedCap = new CapFactsModel(); blockedCap.Stand(at, 5); blockedCap.Press(CapFactKind.Covers, AdrP8Hand); blockedCap.Follow(_ => AdrP8Says("covers", "refused", at, 5, refusal: "{\"code\":\"m6h:jumble.cap_not_misaligned\",\"message\":\"cap 5: blocked\"}"), false); Equal(blockedCap.Line, "Not known: cap C6: blocked.");
        // ν and the way out are of the state: they need no cap and stay when another one is named.
        facts.Press(CapFactKind.Nu, AdrP8Hand); host = _ => AdrP8Says("nu", "complete", at, null, "{\"catalogue\":[],\"check\":null,\"nu\":{\"defined\":true,\"is_zero\":false,\"nonzero\":[[\"b8\",1],[\"C5_17\",2]],\"undefined\":null}}"); facts.Follow(observe, false); Equal(facts.Line, "ν: b8 C5_17=2"); Equal(asked[^1], "{\"kind\":\"nu\"}");
        facts.Stand(at, 60); Equal(facts.Line, "ν: b8 C5_17=2", "ν went with the cap"); facts.Press(CapFactKind.Straddlers, AdrP8Hand); Equal(facts.Line, "Not known yet.", "the pieces of another cap stay");
        facts.Press(CapFactKind.Exit, AdrP8Hand); host = _ => AdrP8Says("exit_pieces", "complete", at, null, "{\"allowed\":false,\"checkpoint\":null,\"detail\":null,\"fact\":{\"fact\":\"off_lattice\",\"off\":2},\"next\":null,\"pieces\":[4,9],\"reason\":\"off_lattice\",\"total\":2}"); facts.Follow(observe, false);
        Equal(facts.Line, "Jumble stays on: 2 pieces are off the lattice."); Sequence(facts.Page!.Pieces, new[] { 4, 9 });
        var free = new CapFactsModel(); free.Stand(at, null); free.Press(CapFactKind.Exit, AdrP8Hand); free.Follow(_ => AdrP8Says("exit_pieces", "complete", at, null, "{\"allowed\":true,\"checkpoint\":{},\"detail\":null,\"fact\":null,\"next\":null,\"pieces\":[],\"reason\":null,\"total\":0}"), false); Equal(free.Line, "Jumble can be switched off here.");
        var none = new CapFactsModel(); none.Stand(at, null); none.Press(CapFactKind.Nu, AdrP8Hand); none.Follow(_ => AdrP8Says("nu", "complete", at, null, "{\"catalogue\":[],\"check\":null,\"nu\":{\"defined\":false,\"is_zero\":null,\"undefined\":\"off_lattice\",\"values\":null}}"), false); Equal(none.Line, "ν is not defined: pieces are off the lattice.");
        // The checks of a seat go to their places on the dial, and to those of no other cap.
        facts.Press(CapFactKind.Seat, AdrP8Hand); facts.PressSeat(2, AdrP8Hand); int[] items = AdrP8Seats().Seat(2).Twists.Select(t => t.Item).Order().ToArray();
        host = _ => AdrP8Says("seat_checks", "complete", at, 60, $"{{\"cap\":60,\"checks\":[{string.Join(",", items.Select((item, i) => $"{{\"check\":{(i == 0 ? "{\"status\":\"ok\",\"admissible\":false,\"failing_status\":\"blocked\",\"letter_cap\":60,\"rim_after\":null,\"floor\":null}" : K2P7Yes(60))},\"item\":{item}}}"))}],\"items\":[{string.Join(",", items)}],\"seat\":2,\"total\":12}}"); Check(facts.Follow(observe, false), "the checks");
        Check(asked[^1] == "{\"kind\":\"seat_checks\",\"cap\":60,\"seat\":2}", asked[^1]); Equal(facts.Line, "Seat 2 at cap C61: 11 of 12 twists are possible, 1 is blocked.");
        var dial = new TwistDial(AdrP8Seats()); dial.Stand(61, at, 0); dial.Read(facts); Check(dial.Places.Skip(1).All(p => p.State == DialState.Unknown), "the checks of another cap"); dial.Stand(60, at, 0); dial.Read(facts);
        Sequence(dial.Places.Where(p => p.State is DialState.Possible or DialState.Blocked).Select(p => p.Item).Order(), items); Equal(dial.Place(dial.PlaceOf(items[0])).Word, "blocked");
        // Another state takes every fact away.
        facts.Stand(at with { Revision = 5 }, 60); Equal((facts.Line, facts.Page!.Checks.Count), ("Not known yet.", 0));
    }

    private static void AdrP8OneFactIsAskedForAtATime()
    {
        var at = new JumbleHead("o1", 4, AdrP8Digest(4)); var facts = new CapFactsModel(); facts.Stand(at, 57); var asked = new List<string>(); Func<string, string> says = _ => "";
        Func<string, string?> observe = q => { asked.Add(q); return says(q); };
        Check(!facts.Follow(observe, false) && asked.Count == 0, "a closed page asks");
        facts.Press(CapFactKind.Straddlers, AdrP8Hand); Check(!facts.Follow(observe, true) && asked.Count == 0, "two askers at one place of the host");
        says = _ => AdrP8Says("straddlers", "pending", at, 57); for (int i = 0; i < 3; i++) facts.Follow(observe, false); Equal(asked.Distinct().Count(), 1); Equal(asked.Count, 3, "a question that waits is put again");
        facts.Press(CapFactKind.Nu, AdrP8Hand); asked.Clear(); says = _ => AdrP8Says("straddlers", "complete", at, 57, "{\"total\":3}"); Check(!facts.Follow(observe, false), "the answer of another question"); Sequence(asked, new[] { "{\"kind\":\"nu\"}" });
        facts.Press(CapFactKind.Nu, AdrP8Hand); Equal(facts.Open, null, "the same press closes it"); facts.Press(CapFactKind.Straddlers, AdrP8Hand);
        foreach (string late in new[] { AdrP8Says("straddlers", "complete", at, 58, "{}"), AdrP8Says("straddlers", "complete", at with { Revision = 3 }, 57, "{}"), AdrP8Says("straddlers", "complete", at with { Digest = AdrP8Digest(3) }, 57, "{}"), AdrP8Says("straddlers", "cancelled", at, 57), AdrP8Says("straddlers", "off", null, revision: 4) })
        { says = _ => late; Check(!facts.Follow(observe, false) && facts.Line == "Not known yet.", "taken: " + late); }
        // What ends without a fact says why, is asked for once, and never looks like "none".
        foreach (var (end, why) in new[] { (AdrP8Says("straddlers", "cut_off", at, 57, cut: "{\"reason\":\"eval_budget\"}"), CapStraddlers.AtLimit), (AdrP8Says("straddlers", "failed", at, 57, message: "\"no memory\""), "no memory"), ("{", "the answer cannot be read"), (AdrP8Says("straddlers", "complete", at, 57, "{\"cap\":58,\"next\":null,\"rows\":[],\"total\":0}"), "the answer cannot be read") })
        {
            var one = new CapFactsModel(); one.Stand(at, 57); one.Press(CapFactKind.Straddlers, AdrP8Hand); int times = 0; for (int i = 0; i < 3; i++) one.Follow(_ => { times++; return end; }, false);
            Equal((one.Line, times), ("Not known: " + why + ".", 1));
        }
    }

    // Test 7: no text of the package ranks. Every quoted text of its models is looked at, and the sentences that the tests above read.
    private static void AdrP8NoWordRanks()
    {
        var ranks = new Regex(@"\b(best|better|good|great|worse|worst|bad|recommend\w*|suggest\w*|prefer\w*|optimal|ideal|improv\w*|safe\w*|favou?r\w*|winner|rank\w*|progress|should|try this|closer|ahead|warning|danger\w*)\b", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
        Check(ranks.IsMatch("This is the better one") && ranks.IsMatch("Recommended"), "the list of words finds nothing");
        int read = 0; string readouts = Read("app/Chrome/Model/JumbleReadouts.cs");
        foreach (string source in new[] { "TwistDial", "JumbleTrend", "RepairCompare", "CapFacts", "JumbleTable" }.Select(name => Read("app/Chrome/Model/" + name + ".cs")).Append(readouts[readouts.IndexOf("public sealed record Gauge(", StringComparison.Ordinal)..]))
            foreach (string row in source.Split('\n').Select(row => row.Trim()).Where(row => !row.StartsWith("//", StringComparison.Ordinal)))
                foreach (Match text in Regex.Matches(row, "\"((?:[^\"\\\\]|\\\\.)*)\"")) { read++; Check(!ranks.IsMatch(text.Groups[1].Value), "a word that ranks: " + text.Groups[1].Value); }
        Check(read > 150, "only " + read + " texts were read");
        // Nor does a sign or an order: a repair that raises N reads as one that lowers it.
        var row1 = new CompareRow(57, new RepairRow(1, 1, 2, 3, 4, 60), new AfterWord(Array.Empty<(int, int)>(), null, new AfterNumbers(100, 160, 1, 1, Array.Empty<int>(), null, new(0, 0, 0, 0, null), new(0, 0, 0, 0, null))));
        Equal(row1.Cells[0], "N 100 → 160");
    }

    // The forms above are written after the host's own source. If one changes there, the fake host is no longer the real one.
    private static void AdrP8TheFakeHostSpeaksAsTheRealOne()
    {
        string mod = Repo("renderer/bridge/host/src/jumble/mod.rs"), after = Repo("renderer/bridge/host/src/jumble/after.rs"), compute = Repo("renderer/bridge/host/src/jumble/compute.rs"), tests = Repo("renderer/bridge/host/tests/jumble_observe.rs");
        foreach (string part in new[] { "\"{{\\\"counter\\\":{counter},\\\"cut_off\\\":{},\\\"key\\\":{},\\\"kind\\\":\\\"{}\\\",\\\"message\\\":{},\\\"protection_revision\\\":{},\\\"refusal\\\":{},\\\"result\\\":{result_json},\\\"", "(\"opening\", Value::String(h.opening.clone()))",
            "\\\"next\\\":{},\\\"rows\\\":{rows_json},\\\"total\\\":{}}}", "(\"allowed\", Value::Bool(*allowed))", "Some((&head, None)), revision, protection" }) Check(mod.Contains(part, StringComparison.Ordinal), "the envelope has another form: " + part);
        foreach (string part in new[] { "rows.push(Value::Array(vec![Value::Int(*step as i64), n, heights]));", "let mut heights = up_to_6(counts).to_vec();", "[2, 4, 6].map(", "(\"blocked\"", "(\"stay\", ints(stay))", "(\"id\", Value::Int(i64::from(id)))", "(\"above_6\", both(", "(\"largest\", both(", "(\"head\", Value::String(self.head.clone()))", "Turn {at} of the word cannot be made: a piece lies across the cut of cap {}.",
            "(if whole { \"complete\" } else { \"pending\" }, result.canonical(), Value::Null)" }) Check(after.Contains(part, StringComparison.Ordinal) || part == "(\"blocked\"" && after.Contains("\"blocked\",", StringComparison.Ordinal), "the gauges' answers have another form: " + part);
        foreach (string part in new[] { "(\"seat\", int(i64::from(seat)))", "(\"item\", int(item as i64)), (\"check\", check)", "(\"nonzero\", nonzero_json(v))" }) Check(compute.Contains(part, StringComparison.Ordinal), "the facts have another form: " + part);
        // The letter of a word is the one that the engine's own test asks with.
        string letter = new AfterWord(new[] { (57, 20) }, 17).Request(); Check(tests.Contains("fn letters_json", StringComparison.Ordinal) && tests.Contains("\"menu_direct\"", StringComparison.Ordinal), "the engine's test asks in another way");
        Equal(letter, $"{{\"kind\":\"after\",\"letters\":[{{\"cap\":57,\"letter\":{{\"request\":\"LX9B1|M|{PinnedMenu.Identity}|{PinnedMenu.Pin}|20\\n\",\"operation\":{{\"kind\":\"menu_direct\"}},\"menu\":{{\"set\":\"{PinnedMenu.Identity}\",\"order\":\"{PinnedMenu.Pin}\"}}}}}}],\"cap\":17}}");
    }

    // ----- the half with a frame: what its models say -----

    private static void AdrP8UndecidedHasItsWord()
    {
        SliceAnswer undecided = SliceAnswer.Read("""{"status":"ok","admissible":false,"failing_status":"uncertain"}""", 2); Equal(undecided, SliceAnswer.Undecided);
        Equal((undecided.Word, SliceAnswer.Failed.Word, SliceAnswer.Pending.Word, SliceAnswer.Read(K2P7Yes(150), 2).Word, SliceAnswer.Read(K2P7No(150, "7"), 2).Word), ("undecided", "no answer", "checking", "possible", "blocked"));
        var stretch = new TwistStretch(); stretch.Mark(2, 3); stretch.Start(150, 300, 0); stretch.Step(150, 300, 0, false, (_, _) => undecided); stretch.Step(150, 300, 0, false, (_, _) => SliceAnswer.Failed);
        Equal((stretch.Cells(0)[^1], stretch.Cells(1)[^1]), ("undecided", "no answer"));
        // The turn that was let go comes down with the reason, and is no kept check.
        var window = new K2P7Window { Says = """{"status":"ok","admissible":false,"failing_status":"uncertain"}""" }; window.LetGo(2);
        Equal((window.Down, window.Kept.Entries.Count, window.Slice.Refusal), (true, 0, "Undecided: the exact check stopped at its limit."));
        Check(Read("app/Chrome/Ui/TwistStretchView.cs").Contains("answer.State == SliceState.Undecided ? ScriptList.StateGlyph(t, \"pending\", \"Undecided: \"", StringComparison.Ordinal), "the stretch draws an undecided check as a failure");
    }

    private static void AdrP8TheDialSaysOfWhichStateItSpeaks()
    {
        var table = new JumbleTable(AdrP8Seats()); var steps = new AdrP8Steps(); table.Steps = steps; table.Stand(true, AdrP8Digest(4), 9, LiveJumble.Unknown with { Opening = "o1" }, 57, 0);
        Func<int, int, SliceAnswer> ask = table.Dial.Watching((_, item) => item == 20 ? SliceAnswer.Read(K2P7Yes(57).Replace("\"item\":2", "\"item\":20"), 20) : SliceAnswer.Undecided); ask(57, 30);
        DialPlace open = table.Dial.Place(table.Dial.PlaceOf(30)), unknown = table.Dial.Place(table.Dial.PlaceOf(40)), rest = table.Dial.Place(0);
        Equal((table.Dial.Words(open, table.Row), TwistDial.Says(open, table.Row), TwistDial.Speaks(table.Row)), (table.Dial.Words(open), "undecided", null)); Check(table.Dial.Words(open).EndsWith(" · undecided", StringComparison.Ordinal), table.Dial.Words(open));
        // One kept step, then two: a checked place names the state that it is of. One that nothing is known of has nothing to name.
        int told = 0; table.RowChanged += () => told++; table.Press(table.Dial.PlaceOf(20), AdrP8Hand); Equal((told, table.Dial.Loose(table.Row)), (1, (int?)table.Dial.PlaceOf(20))); steps.Keep();
        Equal((TwistDial.Says(open, table.Row), TwistDial.Speaks(table.Row), table.Dial.Loose(table.Row)), ("undecided before your kept step", "Before your kept step", null));
        Check(table.Dial.Words(open, table.Row).EndsWith(" · undecided before your kept step", StringComparison.Ordinal), table.Dial.Words(open, table.Row));
        table.Press(table.Dial.PlaceOf(21), AdrP8Hand); steps.Keep(); Equal((TwistDial.Speaks(table.Row), TwistDial.Says(unknown, table.Row), TwistDial.Says(rest, table.Row)), ("Before your 2 kept steps", "not known", TwistDial.Resting));
        Check(!table.Dial.Words(unknown, table.Row).Contains("before", StringComparison.Ordinal), "nothing is known, and it is of a state");
        // A loose twist of another cap lies on no place.
        table.Press(table.Dial.PlaceOf(22), AdrP8Hand); table.Stand(true, AdrP8Digest(4), 9, LiveJumble.Unknown, 58, 0); Equal(table.Dial.Loose(table.Row), null);
    }

    private static void AdrP8NoTwoNumbersOfTheDialTouch()
    {
        foreach (double radius in new[] { 40.0, 70, 95, 120, 160, 400 })
            foreach (double wide in new[] { 9.0, 12, 16, 24 })
            {
                int every = TwistDial.Every(radius, wide); Equal(60 % every, 0); double apart = 2 * radius * Math.Sin(Math.PI * every / 60); Check(apart >= wide || every == 12, $"numbers of {wide} touch at {radius}");
                Check(every == 1 || 2 * radius * Math.Sin(Math.PI / 60) < wide, "fewer numbers than there is room for");
            }
    }

    private static void AdrP8TheWholeRoomStandsOnOneHead()
    {
        (LiveReads reads, _) = K2P7Shown(); LiveJumble live = reads.Now; var table = new JumbleTable(AdrP8Seats()); table.Shown(Parts.Gauges, true);
        JumbleHead?[] heads() => new[] { table.Dial.At, table.Line.At, table.Compare.At, table.Facts.At };
        table.Stand(true, live.Digest, live.Revision, live, 57, live.Protection); var head = new JumbleHead("o1", live.Revision, live.Digest); Check(heads().All(at => at == head), "two heads"); Equal((table.Why, table.Dial.Cap, table.Facts.Named), (null, (int?)57, (int?)57));
        table.Follow(_ => throw new InvalidOperationException("the host refused"), live); Equal(table.Gauges.N.NowText, "4,492");
        // The next state is shown before anything is known of it: the opening is the solve's, and the numbers of the state before are gone in the same frame.
        table.Stand(true, AdrP8Digest(8), 3, LiveJumble.Unknown, 57, 0); Check(heads().All(at => at == new JumbleHead("o1", 3, AdrP8Digest(8))), "a part stays at the state before"); var host = new AdrP8Host { Head = table.Dial.At! };
        table.Follow(host.Observe, LiveJumble.Unknown); Equal((table.Gauges.N.NowText, table.Gauges.N.Needle), ("not known yet", null)); table.Follow(host.Observe, live); Equal(table.Gauges.N.Needle, null, "the record of the state before gives a number");
        // Jumble off and a state that was not read are not the same.
        table.Stand(false, AdrP8Digest(8), 4, LiveJumble.Unknown, null, 0); table.Follow(host.Observe, LiveJumble.Unknown); Equal((table.Why, table.Gauges.N.NowText, table.Press(3, AdrP8Hand)), ("Jumble is off", "Jumble is off", "Jumble is off.")); Check(heads().All(at => at == null), "a head without Jumble");
        table.Stand(true, "", 5, LiveJumble.Unknown, 57, 0); table.Follow(host.Observe, LiveJumble.Unknown); Equal((table.Why, table.Gauges.N.NowText, table.Press(3, AdrP8Hand)), (LiveJumble.NotYet, LiveJumble.NotYet, LiveJumble.NotYet + "."));
    }

    private static void AdrP8NothingIsAskedForWhatIsNotShown()
    {
        (LiveReads reads, _) = K2P7Shown(); LiveJumble live = reads.Now; int cap = K2P7Blocked(live.Facts!.Caps); var table = new JumbleTable(AdrP8Seats()); var host = new AdrP8Host { Head = new JumbleHead("o1", live.Revision, live.Digest), Instead = request => request.Contains("\"straddlers\"", StringComparison.Ordinal) ? AdrP8Says("straddlers", "pending", new JumbleHead("o1", live.Revision, live.Digest), cap) : null };
        host.Way.Add((1, 634)); RepairListModel list = AdrP8List(host, cap);
        string[] asks() { host.Questions.Clear(); table.Stand(true, live.Digest, live.Revision, live, cap, 0); table.Follow(host.Observe, live); return host.Questions.Select(q => JsonDocument.Parse(q).RootElement.GetProperty("kind").GetString()!).ToArray(); }
        table.Stand(true, live.Digest, live.Revision, live, cap, 0); foreach (RepairRow row in list.Rows.Take(3)) Equal(table.Compare.Press(list, row, AdrP8Hand), null); table.Preview(7, _ => K2P4Real("menu word", "result", ("value.id", 7UL), ("value.base", live.Digest))); table.Facts.Press(CapFactKind.Straddlers, AdrP8Hand);
        int measured = 0; table.Measured += () => measured++; Sequence(asks(), Array.Empty<string>(), "no part is shown"); Equal(measured, 0, "the gauges are worked out for nobody");
        table.Shown(Parts.Dial, true); table.Shown(Parts.CapMap, true); Sequence(asks(), Array.Empty<string>(), "the dial asks nothing of its own");
        // The line alone wants its page; the gauges want the preview's word and the line, for the end of their scale, and no row of the list.
        table.Shown(JumbleTable.LinePart, true); Sequence(asks(), new[] { "trend" }); table.Shown(JumbleTable.LinePart, false); table.Shown(Parts.Gauges, true); Sequence(asks().Order(), new[] { "after" }, "the line is whole by now"); Check(measured > 0, "the gauges wait");
        // With the repairs: three rows and the preview, never more words than four, and one fact. The window's own count at that cap goes first.
        table.Shown(Parts.Repairs, true); string[] all = asks(); Equal((all.Count(k => k == "after"), all.Count(k => k == "straddlers"), all.Length), (4, 0, 4)); live.Facts.Caps.Count(cap, Numeral.Of(40), null); all = asks(); Equal((all.Count(k => k == "after"), all.Count(k => k == "straddlers"), all.Length), (4, 1, 5));
        // Nothing new: the gauges are not worked out again, until a number is there.
        measured = 0; asks(); asks(); Equal(measured, 0, "the gauges are worked out at rest"); host.After = (_, _) => host.Numbers(4492, 4100, cap: (cap, 40, 60)); asks(); Equal(measured, 1); Equal(table.Gauges.N.ThenText, "4,100");
        table.Shown(Parts.Repairs, false); table.Shown(Parts.Gauges, false); Sequence(asks(), Array.Empty<string>(), "what left the screen goes on");
    }

    private static void AdrP8ThePreviewGivesItsTurnsOnce()
    {
        string digest = AdrP8Digest(5), real = K2P4Real("menu word", "result", ("value.id", 7UL), ("value.base", digest));
        Sequence(PreviewTurns.Read(real, 7, digest)!, new[] { (0, 1), (3, 2) });
        foreach (string none in new[] { K2P4Real("menu word", "result", ("value.id", 8UL), ("value.base", digest)), K2P4Real("menu word", "result", ("value.id", 7UL)), K2P4Real("menu word", "result", ("value.id", 7UL), ("value.base", digest), ("value.letters", null)),
            K2P4Real("menu word", "result", ("value.id", 7UL), ("value.base", digest), ("stale", true)), real.Replace(PinnedMenu.Pin + "|1", "other|1"), "{}", "[]", "", "no" }) Equal(PreviewTurns.Read(none, 7, digest), null, none.Length > 60 ? none[..60] : none);
        var table = new JumbleTable(AdrP8Seats()); int read = 0; string? gives = null; string? result(ulong id) { read++; return gives; } void stand(string state, ulong revision, int? cap = 57) => table.Stand(true, state, revision, LiveJumble.Unknown with { Opening = "o1" }, cap, 0);
        stand(digest, 2); table.Preview(null, result); Equal((read, table.Compare.Preview), (0, null)); table.Preview(7, result); table.Preview(7, result); Equal((read, table.Compare.Preview), (2, null), "an answer that is not there is asked for again");
        gives = real; for (int frame = 0; frame < 5; frame++) table.Preview(7, result); Equal(read, 3, "one result is read once"); Equal(table.Compare.Preview!.Cap, 57); Sequence(table.Compare.Preview!.Letters, new[] { (0, 1), (3, 2) });
        // Another named cap is another question about the same word. At another state the word is another one's.
        stand(digest, 2, 58); table.Preview(7, result); Equal((read, table.Compare.Preview!.Cap), (3, (int?)58)); stand(AdrP8Digest(6), 3); table.Preview(7, result); Equal(table.Compare.Preview, null, "the preview of the state before"); table.Preview(7, result); Equal(read, 4);
        stand(digest, 4); table.Preview(7, result); Check(table.Compare.Preview != null, "back at its state"); table.Preview(null, result); Equal(table.Compare.Preview, null, "the preview was let go");
    }

    private static void AdrP8WithoutARowNothingIsLaid()
    {
        var table = new JumbleTable(AdrP8Seats()); table.Stand(true, AdrP8Digest(4), 9, LiveJumble.Unknown with { Opening = "o1" }, 57, 0); Equal((table.Steps, table.Row), (null, StepsRow.Empty));
        Equal((table.Press(5, AdrP8Hand), table.Dial.Chosen), (JumbleTable.NoRow, (int?)5)); Equal(table.Key(null, "I", AdrP8Hand), JumbleTable.NoRow); Equal(table.Take(AdrP8Hand), JumbleTable.NoRow);
        var (first, second) = (new AdrP8Steps(), new AdrP8Steps()); int told = 0; table.RowChanged += () => told++; table.Steps = first; table.Steps = first; Equal(told, 1); Equal(table.Press(5, AdrP8Hand), null); Equal((first.Turns.Count, told), (1, 2));
        // A row that was taken away tells the dial nothing more.
        table.Steps = second; Equal(told, 3); first.Put(StepTurns.Of(57, 1), AdrP8Hand); Equal(told, 3, "the row before is still heard"); table.Steps = null; Equal((table.Press(5, AdrP8Hand), second.Turns.Count), (JumbleTable.NoRow, 0));
        // No named cap: that is said before anything about a row.
        table.Stand(true, AdrP8Digest(4), 9, LiveJumble.Unknown, null, 0); Equal(table.Press(5, AdrP8Hand), TwistDial.NoCap);
    }

    private static void AdrP8ABlockedCapBarsItsPlacesWithItsPieces()
    {
        (LiveReads reads, _) = K2P7Shown(); LiveJumble live = reads.Now; int cap = K2P7Blocked(live.Facts!.Caps); live.Facts.Caps.Count(cap, Numeral.Of(2), null); var head = new JumbleHead("o1", live.Revision, live.Digest);
        var table = new JumbleTable(AdrP8Seats()); table.Steps = new AdrP8Steps(); table.Shown(Parts.Dial, true); table.Shown(Parts.Repairs, true); string row(int piece) => $"{{\"h_above\":[1,0,1],\"h_below\":[0,1,2],\"orbit\":3,\"piece\":{piece},\"vertex_above\":1,\"vertex_below\":0}}";
        string? observe(string request) => AdrP8Says("straddlers", "complete", head, cap, $"{{\"blocked\":true,\"cap\":{cap},\"next\":null,\"rows\":[{row(41)},{row(17)}],\"total\":2}}"); void frame(int? named) { table.Stand(true, live.Digest, live.Revision, live, named, 0); table.Follow(observe, live); }
        frame(cap); Check(table.Dial.Places.Skip(1).All(place => place.State == DialState.Blocked && place.Pieces.Count == 0) && table.Dial.Place(0).State == DialState.Rest, "a blocked cap has a place that is not blocked"); Check(table.Press(5, AdrP8Hand)!.StartsWith("Blocked: a piece lies across", StringComparison.Ordinal), "why");
        // "Look" opens the pieces of the cut; from then on every place names them, also with that page closed again.
        table.Facts.Press(CapFactKind.Straddlers, AdrP8Hand); frame(cap); frame(cap); Sequence(table.Dial.Place(5).Pieces, new[] { 41, 17 }); table.Facts.Press(CapFactKind.Nu, AdrP8Hand); table.Follow(_ => AdrP8Says("nu", "pending", head), live); Sequence(table.Dial.Place(5).Pieces, new[] { 41, 17 }, "the pieces went with their page");
        // Another cap has nothing of this one. A cap of another class bars none of its twists, and calls none possible.
        int free = Enumerable.Range(0, 600).First(c => live.Facts.Caps.Class(c) is not (CapClass.Blocked or CapClass.Pending)); frame(free); Check(table.Dial.Places.Skip(1).All(place => place.State == DialState.Unknown && place.Pieces.Count == 0), "a cap's class says something of its twists");
    }

    private static void AdrP8AnotherSolveLeavesNothing()
    {
        (LiveReads reads, _) = K2P7Shown(); LiveJumble live = reads.Now; var table = new JumbleTable(AdrP8Seats()); var host = new AdrP8Host { Head = new JumbleHead("o1", live.Revision, live.Digest) }; host.Way.Add((1, 634)); table.Shown(Parts.Gauges, true);
        table.Stand(true, live.Digest, live.Revision, live, 57, 0); table.Preview(7, _ => K2P4Real("menu word", "result", ("value.id", 7UL), ("value.base", live.Digest))); table.Follow(host.Observe, live); Check(table.Line.Rows.Count == 1 && table.Compare.Preview != null && table.Gauges.N.End > 0, "the solve has something to leave");
        table.Forget(); Equal((table.Dial.At, table.Dial.Cap, table.Line.At, table.Line.Rows.Count, table.Compare.Preview, table.Compare.Rows.Count, table.Facts.Named, table.Why), (null, null, null, 0, null, 0, null, LiveJumble.Off));
        // The next one is at the same state: its opening is its own, and until that is told nothing is asked.
        host.Questions.Clear(); table.Stand(true, live.Digest, live.Revision, LiveJumble.Unknown, null, 0); table.Follow(host.Observe, LiveJumble.Unknown); Equal((host.Questions.Count, table.Why, table.Gauges.N.End), (0, LiveJumble.NotYet, null));
    }
}
