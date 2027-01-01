using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 P5, the filter's panel on the live solve. What must never happen there, each with its test: a count, a list or a picture
// of an earlier state passes for the present one; the picture of another opening, puzzle or filter colours the views; a frame
// waits for more than the serial; Apply applies something else than the count on the screen, or twice; a saved filter goes
// without a question; a refusal has no words, or a control does nothing; the panel names, ranks or picks a step; an epoch or a
// job is read as a double. The host's answers are its own: renderer/bridge/editor/tests/filter_answers.rs wrote the file, and
// measures there what each call takes. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P5Tests() => new (string, Action)[]
    {
        ("K2P5AnEarlierStateSaysSo", K2P5AnEarlierStateSaysSo),
        ("K2P5APictureIsOfItsOwnSolveAndFilter", K2P5APictureIsOfItsOwnSolveAndFilter),
        ("K2P5AFrameAsksForOneNumber", K2P5AFrameAsksForOneNumber),
        ("K2P5ApplyIsOfTheCountOnTheScreen", K2P5ApplyIsOfTheCountOnTheScreen),
        ("K2P5ASavedFilterGoesOnlyAfterTheQuestion", K2P5ASavedFilterGoesOnlyAfterTheQuestion),
        ("K2P5EveryRefusalHasItsWords", K2P5EveryRefusalHasItsWords),
        ("K2P5NothingIsRankedOrChosen", K2P5NothingIsRankedOrChosen),
        ("K2P5TheHostsNumbersGoBackWhole", K2P5TheHostsNumbersGoBackWhole),
        ("K2P5ANumberIsItsPieces", K2P5ANumberIsItsPieces),
        ("K2P5TheFilterIsNotTheWorkingOrbit", K2P5TheFilterIsNotTheWorkingOrbit),
        ("K2P5WhatIsKeptStaysVisible", K2P5WhatIsKeptStaysVisible),
        ("K2P5OnePressShowsEverything", K2P5OnePressShowsEverything),
        ("K2P5APresetAndASavedFilterAreCounted", K2P5APresetAndASavedFilterAreCounted),
        ("K2P5AScriptsRequestMeetsThePresentState", K2P5AScriptsRequestMeetsThePresentState),
        ("K2P5AFilterOfTheSolveIsOffWithJumble", K2P5AFilterOfTheSolveIsOffWithJumble),
        ("K2P5TheFirstFrameOfATwistIsFiltered", K2P5TheFirstFrameOfATwistIsFiltered),
        ("K2P5TheRestShowsInThreeWays", K2P5TheRestShowsInThreeWays),
        ("K2P5AFillThatIsNoLongerWantedIsTakenBack", K2P5AFillThatIsNoLongerWantedIsTakenBack),
        ("K2P5TheWindowFollowsTheRules", K2P5TheWindowFollowsTheRules),
    };

    private const string K2P5Epoch = "7981502070843201649", K2P5Project = "renderer/shell/project/";
    private static readonly Lazy<string> K2P5File = new(() => Read("tests/host_filter_answers.json"));
    // A fresh copy of the host's answer, which a test may change in fields that it has.
    private static JsonNode K2P5Real(string name) => JsonNode.Parse(K2P5File.Value)![name] ?? throw new InvalidOperationException("the host's file has no case " + name);

    private static CommandReceipt K2P5Receipt(string name) => CommandReceipt.Read("{\"version\":1,\"receipts\":[" + K2P5Real(name).ToJsonString() + "]}")[0];

    // The host as the panel's rules see it. Its answers are those of the file; a test says which one is there now.
    private sealed class K2P5Host : IFilterHost
    {
        public ulong Number = 1, Assigned = 2;
        public bool Busy, NoPicture;
        public string Shows = "o4";
        public JsonNode State = K2P5Real("nothing");
        public Func<string, SentCall> Answers = _ => new SentCall(SentState.Running, 1);
        public Func<string, (string?, string?)> Makes = _ => (K2P5Real("prepared").ToJsonString(), null);
        public Func<string, (string?, string?)> Lists = null!;
        public Func<string, byte[]> Bytes = K2P5Host.Of;
        public Action? Between;
        public readonly List<(string Row, string Args, string Expect)> Sent = new();
        public long Press { get; set; }
        public readonly List<long> Pressed = new();
        public readonly List<string> Told = new(), Prepared = new(), Masked = new(), Listed = new();
        public int Serials, Reads;
        public long Now { get; set; }

        public K2P5Host() => Lists = request => (Listing(request), null);

        public bool Serial(out ulong serial) { Serials++; serial = Number; return !Busy; }
        public string Opening => Shows;
        public string? Filters() { Reads++; string answer = State.ToJsonString(); Between?.Invoke(); return answer; }
        public (string?, string?) Prepare(string request) { Prepared.Add(request); return Makes(request); }
        public (string?, string?) Members(string request) { Listed.Add(request); return Lists(request); }
        public (ulong?, string?) Mask(string request, byte[] mask)
        {
            Masked.Add(request);
            if (NoPicture) return (null, "the display has not been given this state yet");
            Bytes(request).CopyTo(mask, 0);
            return (Assigned, null);
        }
        public (string?, string?) Context(string request) { Told.Add(request); return ("""{"opening":"o4","refused":null,"version":1}""", null); }
        public SentCall Send(string row, string args, string expect) { Sent.Add((row, args, expect)); Pressed.Add(Press); return Answers(row); }

        public void Goes(string state) { State = K2P5Real(state); Number++; }

        // A twist: the same filter is applied and evaluated again, and the kept count is of the state before.
        public void Twist(string? predicate = null)
        {
            JsonNode? filter = State["applied"]!["filter"]?.DeepClone(); Goes("twisted"); State["applied"]!["filter"] = filter ?? State["applied"]!["filter"]!.DeepClone();
            if (predicate != null) State["previews"]![0]!["predicate"] = JsonNode.Parse(predicate);
        }

        // As many pieces of each byte as the host counted.
        public static byte[] Of(string request)
        {
            var mask = new byte[SolveFilter.PieceCount]; int at = 0;
            foreach (var (value, count) in K2P5Real(request.Contains("applied", StringComparison.Ordinal) ? "applied, mask" : "count's mask").AsObject().Reverse())
                for (int left = count!.GetValue<int>(); left > 0; left--) mask[at++] = byte.Parse(value, CultureInfo.InvariantCulture);
            Equal(at, mask.Length, "the host's bytes are not of every piece");
            if (request.Contains("\"removed\"", StringComparison.Ordinal)) mask = mask.Select(one => (byte)(1 - one)).ToArray();
            return mask;
        }

        // A page of names with the total that the state on the host gives to that number.
        private string Listing(string request)
        {
            JsonNode asked = JsonNode.Parse(request)!, page = K2P5Real("members"), one = page["members"]![0]!;
            string set = asked["set"]!.GetValue<string>(); int from = asked["from"]!.GetValue<int>();
            JsonNode pair = asked["of"] is JsonObject ? State["previews"]![0]!["counts"]![set]! : State["applied"]!["shown"]![set]!;
            page["total"] = pair.DeepClone(); page["from"] = from;
            page["members"] = new JsonArray(Enumerable.Range(from, Math.Max(0, Math.Min(asked["count"]!.GetValue<int>(), pair["pieces"]!.GetValue<int>() - from)))
                .Select(i => { JsonNode name = one.DeepClone(); name["piece_name"] = "p" + i; name["position_name"] = "@p" + i; return name; }).ToArray());
            return page.ToJsonString();
        }
    }

    // A row that runs on as a job, or one that was refused at once, as the host answered it.
    private static SentCall K2P5Answered(string name, string? receipt = null)
    {
        JsonNode sent = K2P5Real(name); ulong job = sent["job"]!.GetValue<ulong>();
        return new SentCall(job != 0 ? SentState.Running : SentState.Ended, job != 0 ? job : null) { Answer = sent["answer"]!.ToJsonString(), Receipt = receipt == null ? null : K2P5Receipt(receipt) };
    }

    // The panel after the solver counted both conditions.
    private static (K2P5Host Host, SolveFilter Panel) K2P5Counted()
    {
        var host = new K2P5Host(); var panel = new SolveFilter(); panel.Follow(host, 2);
        panel.Choose(30); panel.Choose(34); panel.SetCell("C3");
        host.Answers = _ => K2P5Answered("preview, sent"); panel.Place(host, FilterSentence.WhereWord, "adjacent", 0, false);
        host.Goes("counted"); Check(panel.Received(K2P5Receipt("preview, ended")), "the count's receipt is not the panel's"); panel.Follow(host, 2);
        Check(panel.Applicable != null, "the count is not there: " + panel.Problem);
        return (host, panel);
    }

    private static (K2P5Host Host, SolveFilter Panel) K2P5Applied(string state = "applied")
    {
        var host = new K2P5Host(); var panel = new SolveFilter(); host.Goes(state); panel.Follow(host, 2);
        Check(panel.PictureAt(2) != null && panel.Current, "the applied filter has no picture");
        return (host, panel);
    }

    // Never 1.
    private static void K2P5AnEarlierStateSaysSo()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Applied(); FilterPicture before = panel.PictureAt(2)!;
        Equal(panel.Sign!.Value.Text, "Focus layer on"); panel.Press(host, "applied", "work"); Check(panel.MarkedAt(2) != null, "nothing is marked: " + panel.Problem);
        // A twist. The picture before it goes with its pieces, and both views and the panel say that it is the one before.
        host.Twist(); host.Assigned = 3; panel.Follow(host, 2);
        Check(ReferenceEquals(panel.PictureAt(3), before), "the pieces lose their picture while the state is counted");
        Equal((panel.Sign!.Value.Text, panel.Sign.Value.Token), ("Focus layer: earlier state", "state.stale"), "an earlier picture passes for the present one");
        Check(panel.ShownNumbers().Count == 0 && panel.KeptNumbers().Count == 0, "numbers of the earlier state are on the panel");
        Check(panel.MarkedAt(9) == null, "the pieces of an earlier number are still marked");
        // The count is there and its picture is not: still the one before.
        host.Goes("applied"); host.NoPicture = true; panel.Follow(host, 2);
        Equal(panel.Sign!.Value.Text, "Focus layer: earlier state");
        panel.Press(host, "applied", "work"); Check(panel.MarkedAt(9) == null && panel.Problem == SolveFilter.OnItsWay, "a number marks pieces of the earlier picture");
        // The picture is of a state that no frame shows yet.
        host.NoPicture = false; for (int i = 0; i < 4; i++) panel.Follow(host, 2);
        Check(ReferenceEquals(panel.PictureAt(2), before) && !ReferenceEquals(panel.PictureAt(3), before), "a picture is drawn over the state before its own");
        Equal(panel.Sign!.Value.Text, "Focus layer: earlier state"); panel.Follow(host, 3); Equal(panel.Sign!.Value.Text, "Focus layer on");
        // Something changed between the number and the answer: the answer is not taken.
        (host, panel) = K2P5Counted(); host.Number++; host.Between = () => host.Number++; panel.Follow(host, 2);
        Check(!panel.Current && panel.Applicable == null && panel.CountNumbers().All(one => one.Not != null), "an answer that was overtaken is the present one");
        host.Between = null; panel.Follow(host, 2); panel.Follow(host, 2); Check(panel.Current, "the panel does not ask again");
        // A kept count of the state before: it says so, has no numbers and is counted again only when the solver asks.
        (host, panel) = K2P5Counted(); int sent = host.Sent.Count; string predicate = panel.Counted!.Predicate;
        host.Twist(predicate); for (int i = 0; i < 20; i++) panel.Follow(host, 3);
        Check(panel.Counted is { Fresh: false } && panel.CountNumbers().Count == 0 && panel.Applicable == null, "a count of the state before passes for the present one");
        Equal(host.Sent.Count, sent, "it was counted again without a press"); panel.Again(host); Equal(host.Sent.Count, sent + 1);
    }

    // Never 2.
    private static void K2P5APictureIsOfItsOwnSolveAndFilter()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Applied(); panel.Press(host, "applied", "work"); long version = panel.Version;
        panel.Forget(); Check(panel.PictureAt(99) == null && panel.MarkedAt(99) == null && panel.Now == null && panel.Version != version, "the earlier solve still colours the views");
        // The host is in another solve already, and the window is not.
        host.Goes("applied"); host.State["opening"] = "o5"; panel.Follow(host, 2);
        Check(panel.Now == null && panel.PictureAt(99) == null, "the filter of a solve that the window does not show is taken");
        host.Shows = "o5"; for (int i = 0; i < 4; i++) panel.Follow(host, 2);
        Check(panel.PictureAt(2) is { Opening: "o5" }, "the solve's own filter is not taken");
        // Another opening of the same filter, another filter, none, one that cannot be applied, and the jumbled puzzle: the
        // picture before is of none of them.
        foreach ((string what, Action<JsonNode> change) in new (string, Action<JsonNode>)[]
        {
            ("another opening", state => state["opening"] = "o5"), ("another filter", state => state["applied"]!["filter"]!["predicate"]!["job"] = 5),
            ("no filter", state => state["applied"] = K2P5Real("nothing")["applied"]!.DeepClone()), ("the jumbled puzzle", state => state["applied"] = K2P5Real("jumble on")["applied"]!.DeepClone()),
        })
        {
            (host, panel) = K2P5Applied(); host.Twist();
            change(host.State); host.Shows = host.State["opening"]!.GetValue<string>(); panel.Follow(host, 3);
            Check(panel.Current && panel.PictureAt(99) == null, what + " is drawn with the picture before it");
        }
        // A picture that came between two states is of neither.
        (host, panel) = K2P5Applied(); host.Goes("applied"); host.State["applied"]!["filter"]!["predicate"]!["job"] = 5; host.Bytes = request => { host.Number++; return K2P5Host.Of(request); };
        panel.Follow(host, 2); Check(panel.PictureAt(99) == null, "a picture that was overtaken is drawn");
    }

    // Never 3. What the calls take is measured on the real host, in filter_answers.rs.
    private static void K2P5AFrameAsksForOneNumber()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Applied(); host.Serials = host.Reads = 0; host.Masked.Clear();
        for (int frame = 0; frame < 1000; frame++) panel.Follow(host, 2);
        Equal((host.Serials, host.Reads, host.Masked.Count, host.Listed.Count, host.Told.Count), (1000, 0, 0, 0, 0), "a frame asks for more than the number");
        host.Busy = true; host.Number++; panel.Follow(host, 2); Equal(host.Reads, 0, "a frame waits for a key"); host.Busy = false;
        // Another number: one read and one picture.
        for (int frame = 0; frame < 10; frame++) panel.Follow(host, 2); Equal((host.Reads, host.Masked.Count), (1, 1));
        // A picture or an answer that does not come is asked for less and less often.
        host.NoPicture = true; host.Number++; host.Masked.Clear(); for (int frame = 0; frame < 600; frame++) panel.Follow(host, 2);
        Check(host.Masked.Count is > 5 and < 20, $"a missing picture was asked for {host.Masked.Count} times in 600 frames");
        host.State["version"] = 2; host.Number++; host.Reads = 0; for (int frame = 0; frame < 600; frame++) panel.Follow(host, 2);
        Check(host.Reads is > 5 and < 20 && !panel.Current, $"an answer that does not read was asked for {host.Reads} times in 600 frames");
    }

    // Never 4.
    private static void K2P5ApplyIsOfTheCountOnTheScreen()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Counted(); string shown = panel.Applicable!; host.Sent.Clear(); host.Answers = _ => K2P5Answered("apply, sent");
        // The button says which count it stood at. Another one is there now, or the count is of the state before.
        panel.Apply(host, shown.Replace("}", " }")); Equal((host.Sent.Count, panel.Problem), (0, SolveFilter.Late), "a press applied another count than the one on the screen");
        panel.Apply(host, shown); panel.Apply(host, shown); panel.Follow(host, 2); panel.Apply(host, shown);
        Equal(host.Sent.Count, 1, "one press applied twice"); Equal(host.Sent[0].Row, "filter.apply"); Check(panel.Applicable == null, "the button can be pressed while it applies");
        Equal(JsonNode.Parse(host.Sent[0].Args)!["preview"]!.ToJsonString(), shown, "something else than the count on the screen was applied");
        Equal(host.Sent[0].Expect, """{"opening":"o4"}"""); Check(!panel.Received(K2P5Receipt("preview, ended")) && panel.Busy, "another command's receipt ended the apply");
        host.Goes("applied"); panel.Received(K2P5Receipt("apply, ended")); panel.Follow(host, 2);
        Check(panel.Done == "Applied." && panel.Counted == null && panel.Applicable == null, "the applied count can be applied again");
        panel.Apply(host, shown); Equal(host.Sent.Count, 1);
        // Not fresh.
        (host, panel) = K2P5Counted(); shown = panel.Applicable!; host.Sent.Clear(); string predicate = panel.Counted!.Predicate;
        host.Twist(predicate); panel.Follow(host, 3); panel.Apply(host, shown);
        Equal((host.Sent.Count, panel.Problem), (0, SolveFilter.Late), "a count of the state before was applied");
        // The solver changed a condition after the count: the count on the panel is not of it.
        foreach (Action<SolveFilter> edit in new Action<SolveFilter>[] { one => one.Choose(3), one => one.Back(), one => one.SetText("solved") })
        {
            (host, panel) = K2P5Counted(); shown = panel.Applicable!; host.Sent.Clear(); edit(panel);
            Check(panel.Applicable == null && panel.Counted == null, "the count stays beside a condition that it is not of"); panel.Apply(host, shown); Equal(host.Sent.Count, 0);
        }
        // Counted once more while the first count runs: only the second one is shown.
        host = new K2P5Host(); panel = new SolveFilter(); panel.Follow(host, 2); panel.Choose(30); host.Answers = _ => K2P5Answered("preview, sent"); panel.CountConditions(host);
        panel.Choose(34); host.Answers = _ => K2P5Answered("apply, sent"); host.Makes = _ => { JsonNode other = K2P5Real("prepared"); other["candidate"]!["predicate"]!["job"] = 77; return (other.ToJsonString(), null); };
        panel.CountConditions(host); Check(!panel.Received(K2P5Receipt("preview, ended")), "the first count ended the second"); host.Goes("counted"); panel.Follow(host, 2);
        Check(panel.Counted == null && panel.Applicable == null, "the first count is shown as the second");
    }

    // Never 5.
    private static void K2P5ASavedFilterGoesOnlyAfterTheQuestion()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Applied("saved"); host.Answers = _ => K2P5Answered("name is taken");
        panel.Save(host, " near three "); Equal(host.Sent.Count, 1); Equal(host.Sent[0].Expect, """{"opening":"o4"}""", "the first save already says that the other one goes");
        Equal(host.Sent[0].Args, "{\"name\":\"near three\",\"predicate\":" + K2P5Real("saved")["applied"]!["filter"]!["predicate"]!.ToJsonString() + "}", "something else than the applied filter is saved");
        Check(panel.Replaces == "near three" && panel.Done == null && panel.Problem == null, "the solver is not asked");
        for (int i = 0; i < 9; i++) panel.Follow(host, 2);
        panel.Replace(host, false); Check(panel.Replaces == null && host.Sent.Count == 1, "it is replaced after a no"); panel.Replace(host, true); Equal(host.Sent.Count, 1, "a yes without a question");
        // Yes: exactly the filter that the solver was shown goes. Another one has the name by then, and the question comes again.
        string existing = K2P5Real("name is taken")["answer"]!["existing"]!.ToJsonString(); panel.Save(host, "near three"); panel.Replace(host, true);
        Equal(host.Sent.Count, 3); Equal(host.Sent[2].Expect, "{\"opening\":\"o4\",\"replace\":" + existing + "}"); Equal(panel.Replaces, "near three", "another filter is replaced without a question");
        host.Answers = _ => K2P5Answered("save, sent"); panel.Replace(host, true); panel.Received(K2P5Receipt("save, ended")); Equal((panel.Done, panel.Replaces), ("Saved as near three.", null));
        // Another save, or another count, takes the question back.
        host.Answers = _ => K2P5Answered("name is taken"); panel.Save(host, "near three"); host.Answers = _ => K2P5Answered("preview, sent"); panel.SetText("O30"); panel.CountText(host);
        Equal(panel.Replaces, null); int sent = host.Sent.Count; panel.Replace(host, true); Equal(host.Sent.Count, sent, "an old question is answered later");
    }

    // Never 6, the rules' half. K2P5TheWindowFollowsTheRules reads the panel's.
    private static void K2P5EveryRefusalHasItsWords()
    {
        var host = new K2P5Host(); var panel = new SolveFilter(); panel.Follow(host, 2);
        void Says(string words, string what) { Equal(panel.Problem, words, what); Check(!panel.Busy && panel.Applicable == null, what + " leaves the panel at work"); }
        host.Makes = _ => (K2P5Real("refused text").ToJsonString(), null); panel.SetText("cel(C3)"); panel.CountText(host); Says("unknown word cel", "a text that does not read");
        Equal(host.Sent.Count, 0); Equal(panel.Text, "cel(C3)", "the solver's text is gone");
        host.Makes = _ => (null, "the call failed"); panel.CountText(host); Says("the call failed", "a call that failed");
        host.Makes = _ => (K2P5Real("prepared").ToJsonString(), null);
        host.Answers = _ => new SentCall(SentState.NotSent, Why: SessionGate.Changed); panel.CountText(host); Says(SessionGate.Changed, "a row that was not sent");
        host.Answers = _ => new SentCall(SentState.Ended); panel.CountText(host); Says("Nobody knows how it ended.", "a row without an end");
        host.Answers = _ => K2P5Answered("preview, sent"); panel.CountText(host); JsonNode ended = K2P5Real("preview, ended"); (ended["outcome"], ended["code"], ended["message"]) = ("refused", "KN5:resource.x", "too many pieces");
        panel.Received(CommandReceipt.Read("{\"version\":1,\"receipts\":[" + ended.ToJsonString() + "]}")[0]); Says("too many pieces", "a count that ended with a refusal");
        panel.CountText(host); (ended["outcome"], ended["code"], ended["message"]) = ("cancelled", null, null);
        panel.Received(CommandReceipt.Read("{\"version\":1,\"receipts\":[" + ended.ToJsonString() + "]}")[0]); Says("It was stopped.", "a count that was stopped");
        // The apply that the host finds stale.
        (host, panel) = K2P5Counted(); host.Answers = _ => K2P5Answered("apply, stale", "apply, stale, ended"); panel.Apply(host, panel.Applicable!);
        Equal(panel.Problem, "the filter preview's dependencies differ from the current ones"); Check(!panel.Busy, "a refused apply still runs");
        // What cannot be done now has its reason, and a call beside it says the same.
        host = new K2P5Host(); panel = new SolveFilter(); panel.Choose(1); panel.CountConditions(host); Equal(panel.Problem, SessionRows.NoSession);
        panel = new SolveFilter(); panel.Follow(host, 2);
        foreach ((string? no, Action call) in new (string?, Action)[]
        {
            (panel.NoConditions, () => panel.CountConditions(host)), (panel.NoText, () => panel.CountText(host)), (panel.NoPreset, () => panel.Preset(host, "orbit")),
            (panel.NoLoad("x"), () => panel.Load(host, "x")), (panel.NoSave, () => panel.Save(host, "x")),
        })
        {
            Check(no is { Length: > 0 }, "a control has no reason"); call(); Equal(panel.Problem, no); Equal(host.Sent.Count + host.Prepared.Count, 0);
        }
        Check(panel.NoEdit is { Length: > 0 } && panel.NoEverything is { Length: > 0 }, "a control has no reason");
        panel.SetCell("7"); panel.Place(host, FilterSentence.WhereWord, "adjacent", 0, false); Equal(panel.Problem, CapNaming.BadCap);
        // A list that the host refuses, and a picture that is not there.
        (host, panel) = K2P5Counted(); host.Lists = _ => (K2P5Real("refused text").ToJsonString(), null); panel.Press(host, "count", "visible"); Equal((panel.Problem, panel.Marks), ("unknown word cel", null));
        host.NoPicture = true; panel.Press(host, "count", "visible"); Equal((panel.Problem, panel.Marks), (SolveFilter.OnItsWay, null));
        // A filter that cannot be applied says why, and that every piece shows.
        host = new K2P5Host(); panel = new SolveFilter(); host.Goes("jumble on"); panel.Follow(host, 2); Check(panel.Sign is { Text: "Focus layer off", More.Length: > 30 }, "a filter that is off says nothing");
    }

    // Never 7.
    private static void K2P5NothingIsRankedOrChosen()
    {
        // The host's order, and the pieces by ascending place, as they came.
        (K2P5Host host, SolveFilter panel) = K2P5Counted(); Sequence(panel.Now!.Presets, new[] { "orbit", "unsolved-in-orbit", "orientation-wrong-in-orbit" });
        panel.Press(host, "count", "visible"); Sequence(panel.Marks!.Names, Enumerable.Range(0, 104).Select(i => "p" + i), "the names have another order than the host's");
        // Nothing is chosen, sent or told without a press, whatever stands on the host.
        foreach (string state in new[] { "nothing", "counting", "counted", "applied, counting", "applied", "saved", "staged", "preset, counted", "loaded", "twisted", "jumble on" })
        {
            host = new K2P5Host(); panel = new SolveFilter(); host.Goes(state); for (int i = 0; i < 5; i++) panel.Follow(host, 2);
            Check(host.Sent.Count + host.Prepared.Count + host.Told.Count == 0 && panel.Sentence.Text == (panel.Now?.Filter?.Text ?? "all") && !panel.Differs && panel.Cell == "" && panel.Text == "" && panel.Counted == null && panel.Marks == null, state + ": the panel chose something by itself");
        }
        foreach (string file in new[] { "tools/looklab/app/Chrome/Model/SolveFilter.cs", K2P5Project + "D02/ShellFilter.cs", K2P5Project + "ShellAdapters.Filters.cs" })
            Check(!Regex.IsMatch(Repo(file), @"\b(best|suggest\w*|recommend\w*|target\w*|OrderByDescending|solving step)\b", RegexOptions.IgnoreCase), file + " ranks or picks");
    }

    // Never 8.
    private static void K2P5TheHostsNumbersGoBackWhole()
    {
        Check((long)(double)long.Parse(K2P5Epoch, CultureInfo.InvariantCulture) != long.Parse(K2P5Epoch, CultureInfo.InvariantCulture), "the example fits a double");
        (K2P5Host host, SolveFilter panel) = K2P5Counted();
        Equal(host.Sent[0].Args, "{\"predicate\":" + K2P5Real("prepared")["candidate"]!["predicate"]!.ToJsonString() + ",\"revision\":" + K2P5Real("prepared")["revision"]!.ToJsonString() + "}", "the host's refs come back otherwise");
        Check(host.Sent[0].Args.Contains("\"epoch\":" + K2P5Epoch, StringComparison.Ordinal), "the epoch is another number");
        host.Answers = _ => K2P5Answered("apply, sent"); panel.Press(host, "count", "visible"); Check(host.Masked[^1].Contains(K2P5Epoch, StringComparison.Ordinal) && host.Listed[^1].Contains(K2P5Epoch, StringComparison.Ordinal), "a number is asked for with another epoch");
        panel.Apply(host, panel.Applicable!); Equal(host.Sent[1].Args, K2P5Real("apply, ended")["args"]!.ToJsonString(), "the host was sent another count");
        // A number at the end of 64 bits.
        host = new K2P5Host { Number = ulong.MaxValue }; panel = new SolveFilter(); host.Makes = _ => (K2P5Real("prepared").ToJsonString().Replace(K2P5Epoch, "9223372036854775807"), null); panel.Follow(host, 2); panel.Choose(1); panel.CountConditions(host);
        Check(host.Sent[0].Args.Contains("\"epoch\":9223372036854775807,", StringComparison.Ordinal), "the greatest epoch is another number");
        foreach (string file in new[] { "tools/looklab/app/Chrome/Model/SolveFilter.cs", K2P5Project + "ShellAdapters.Filters.cs" }) Check(!Regex.IsMatch(Repo(file), @"GetDouble|\bdouble\b(?! holds)|GetSingle"), file + " reads a number as a double");
    }

    private static void K2P5ANumberIsItsPieces()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Counted(); Sequence(panel.CountNumbers().Select(one => (one.Set, one.Word, one.Pair.Pieces, one.Not)),
            new[] { ("visible", "Shows", 104L, (string?)null), ("added", "New", 0, "No piece"), ("removed", "Gone", 177016, null) });
        long version = panel.Version; panel.Press(host, "count", "visible");
        Check(panel.Marks is { Total: 104, Names.Count: 104 } && panel.MarkedAt(2)!.Count(one => one) == 104 && panel.CountNumbers()[0].On && panel.Version != version, "the views mark other pieces than were counted: " + panel.Problem);
        bool[] first = panel.MarkedAt(2)!; panel.Press(host, "count", "visible"); Check(panel.Marks == null && !panel.CountNumbers()[0].On, "a number does not go off again");
        panel.Press(host, "count", "visible"); Sequence(panel.MarkedAt(2)!, first, "the same number meant two sets");
        panel.Press(host, "count", "removed"); Check(panel.Marks is { Set: "removed" } && !panel.CountNumbers()[0].On, "two numbers are on");
        // Other pieces than were counted are not marked, and neither is a list of another length.
        host.Bytes = request => { byte[] bytes = K2P5Host.Of(request); bytes[^1] ^= 1; return bytes; }; panel.Press(host, "count", "visible"); Equal((panel.Problem, panel.Marks?.Set), (SolveFilter.Other, "removed"));
        host.Bytes = K2P5Host.Of; host.Lists = _ => (K2P5Real("members").ToJsonString().Replace("\"pieces\":104", "\"pieces\":105"), null); panel.Press(host, "count", "visible"); Equal(panel.Problem, SolveFilter.Other);
        // The applied filter's numbers, and what keeps pieces. Every one of them marks as many as it says.
        (host, panel) = K2P5Applied(); int marked = 0;
        foreach (FilterNumber number in panel.ShownNumbers().Concat(panel.KeptNumbers()).Where(one => one.Not == null))
        {
            panel.Press(host, number.Of, number.Set); Check(panel.Marks is { } marks && marks.Pieces.LongCount(one => one) == number.Pair.Pieces, number.Word + " marks other pieces: " + panel.Problem); marked++;
            Equal(panel.Marks!.List == null, number.Set is "protected" or "selected", number.Word + ": the host lists no pieces that a mark keeps");
        }
        Equal(marked, 4); Sequence(panel.ShownNumbers().Select(one => one.Pair.Pieces), new[] { 104L, 177016 }); Sequence(panel.KeptNumbers().Select(one => one.Pair.Pieces), new[] { 112L, 0, 0, 1 });
        // The names come page by page, each once.
        panel.Press(host, "applied", "left_out"); Equal(panel.Marks!.Names.Count, SolveFilter.Page); panel.More(host); panel.More(host); Equal(panel.Marks.Names.Distinct().Count(), 3 * SolveFilter.Page);
        host.Number++; panel.More(host); Equal((panel.Problem, panel.Marks.Names.Count), (SolveFilter.Other, 3 * SolveFilter.Page), "a page of another state follows");
        // A piece that is selected meanwhile changes what is kept and not what is left out.
        panel.Follow(host, 2); Check(panel.Marks != null, "the marks went without a reason"); host.State["applied"]!["shown"]!["hidden_marks"]!["selected"]!["piece"] = 7; host.Number++; panel.Follow(host, 2); Check(panel.Marks != null, "a selection takes the marks away");
        panel.Press(host, "applied", "selected"); host.State["applied"]!["shown"]!["hidden_marks"]!["selected"]!["piece"] = 8; host.Number++; panel.Follow(host, 2); Check(panel.Marks == null, "another selected piece is still marked as the first one");
    }

    private static void K2P5TheFilterIsNotTheWorkingOrbit()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Counted(); Equal(host.Told.Count, 0, "the filter's orbits were told as the working orbit"); Sequence(panel.Orbits, new[] { 30, 34 });
        panel.Work(host, 12); Sequence(host.Told, new[] { """{"working_orbit":12}""" }); Sequence(panel.Orbits, new[] { 30, 34 }); Check(panel.Applicable != null, "the working orbit took the count away");
        host.State["context"]!["working_orbit"] = 12; host.Number++; panel.Follow(host, 2); Equal(panel.Now!.WorkingOrbit, 12); panel.Choose(30); Equal(panel.Now.WorkingOrbit, 12); Equal(host.Told.Count, 1);
        panel.Work(host, 12); Equal(host.Told.Count, 1, "what stands already is told again");
        // The selection is told once for each piece, and never while the present state is not known.
        panel.Select(host, 5); panel.Select(host, 5); panel.Select(host, null); Equal(string.Join(" ", host.Told.Skip(1)), """{"selected_piece":5}""", "no selection stands on the host yet");
        host.State["context"]!["selected_piece"] = 5; host.Number++; panel.Follow(host, 2); panel.Select(host, 5); panel.Select(host, null); Equal(host.Told[^1], """{"selected_piece":null}"""); Equal(host.Told.Count, 3);
        panel.Forget(); panel.Select(host, 9); Equal(host.Told.Count, 3, "a solve that is not known was told");
    }

    private static void K2P5WhatIsKeptStaysVisible()
    {
        (_, SolveFilter panel) = K2P5Applied(); FilterPicture picture = panel.PictureAt(2)!;
        foreach (byte mark in new[] { FilterPicture.Protected, FilterPicture.Preview, FilterPicture.Blocked, FilterPicture.Selected })
            Check(!new FilterPicture("o", "k", 1, new[] { mark }).Outside[0], $"a piece with the mark {mark} is left out");
        Sequence(new FilterPicture("o", "k", 1, new byte[] { 0, 1, 2 }).Outside, new[] { true, false, false });
        Equal(picture.Outside.LongCount(one => one), 176903, "the pieces that are left out are not the host's");
        Equal(panel.KeptNumbers().Sum(one => one.Pair.Pieces), 113, "the panel says another number than it keeps");
        // Beside what a view leaves out by itself; a marked piece shows whatever leaves it out.
        var mask = new FilterPicture("o", "k", 1, new byte[] { 0, 0, 1, 1 }); bool[] view = { false, false, false, true }, marked = { true, false, false, false };
        Sequence(FilterPicture.Among(view, mask, marked)!, new[] { false, true, false, true }); Sequence(FilterPicture.Among(null, mask, null)!, new[] { true, true, false, false });
        Check(FilterPicture.Among(null, null, marked) == null && ReferenceEquals(FilterPicture.Among(view, null, null), view), "a view without a filter is another one");
        Check(FilterPicture.Among(new[] { true }, mask, null)!.Length == 4, "a view of another length counts");
        // The piece that was selected a moment ago shows before the host has learned of it; the view's own layer still leaves it out.
        Sequence(FilterPicture.Among(null, mask, null, 1)!, new[] { true, false, false, false }); Sequence(FilterPicture.Among(new[] { false, true, false, false }, mask, null, 1)!, new[] { true, true, false, false });
    }

    private static void K2P5OnePressShowsEverything()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Applied(); host.Answers = row => K2P5Answered(row == "filter.apply" ? "apply, sent" : "preview, sent"); panel.Everything(host);
        Equal(host.Prepared[0], """{"text":"all"}"""); Sequence(host.Sent.Select(one => one.Row), new[] { "filter.preview" });
        JsonNode counted = K2P5Real("counted"); counted["applied"] = K2P5Real("applied")["applied"]!.DeepClone(); host.State = counted; host.Number++; panel.Received(K2P5Receipt("preview, ended")); panel.Follow(host, 2);
        Sequence(host.Sent.Select(one => one.Row), new[] { "filter.preview", "filter.apply" }, "one press does not show everything"); panel.Follow(host, 2); Equal(host.Sent.Count, 2);
        // The record of a unit has the apply as the act of that press, however many frames later it comes, and what the window sends after it as nobody's.
        (host, panel) = K2P5Applied(); host.Answers = row => K2P5Answered(row == "filter.apply" ? "apply, sent" : "preview, sent"); host.Press = 41; panel.Everything(host); host.Press = 0;
        host.State = counted; host.Number++; panel.Received(K2P5Receipt("preview, ended")); panel.Follow(host, 2); Sequence(host.Pressed, new[] { 41L, 41L }, "nobody pressed Show everything"); Equal(host.Press, 0L);
        // The state changed before the count came: nothing is applied, and the panel says so.
        (host, panel) = K2P5Applied(); host.Answers = _ => K2P5Answered("preview, sent"); panel.Everything(host); host.Goes("twisted"); panel.Received(K2P5Receipt("preview, ended")); panel.Follow(host, 3);
        Equal((host.Sent.Count, panel.Problem), (1, SolveFilter.Late), "a count of the state before was applied"); for (int i = 0; i < 5; i++) panel.Follow(host, 3); Equal(host.Sent.Count, 1);
        // A press on something else ends it.
        (host, panel) = K2P5Applied(); host.Answers = _ => K2P5Answered("preview, sent"); panel.Everything(host); panel.Choose(4); host.State = counted; host.Number++; panel.Received(K2P5Receipt("preview, ended")); panel.Follow(host, 2); Equal(host.Sent.Count, 1);
        // Everything shows already: nothing is applied, or every piece without a condition. A filter that leaves nothing out now is on (K2SayAFilterIsOnByItsCondition).
        (host, panel) = K2P5Applied(); host.State["applied"]!["filter"]!["rules"]![0]!["text"] = "all"; host.Number++; panel.Follow(host, 2);
        Check(panel.NoEverything != null && panel.Sign == null, "the views say that a filter is on, and it has no condition"); panel.Everything(host); Equal(host.Sent.Count, 0);
    }

    private static void K2P5APresetAndASavedFilterAreCounted()
    {
        var host = new K2P5Host(); var panel = new SolveFilter(); host.Goes("saved"); panel.Follow(host, 2); host.Answers = row => K2P5Answered(row == "filter.preview" ? "preview, sent" : "preset, sent");
        panel.Choose(30); Check(panel.NoPreset != null, "a preset without an orbit"); panel.Preset(host, "unsolved-in-orbit"); Equal(panel.Problem, panel.NoPreset); panel.Choose(30); panel.Choose(34); Check(panel.NoPreset != null, "a preset takes one orbit"); panel.Choose(34);
        panel.Preset(host, "unsolved-in-orbit"); Equal(host.Sent[0].Args, K2P5Real("preset, ended")["args"]!.ToJsonString());
        for (int i = 0; i < 5; i++) panel.Follow(host, 2); Equal(host.Sent.Count, 1, "something is counted before the preset is there");
        host.Goes("staged"); panel.Received(K2P5Receipt("preset, ended")); panel.Follow(host, 2); Equal(host.Sent[1].Row, "filter.preview");
        Equal(JsonNode.Parse(host.Sent[1].Args)!["predicate"]!.ToJsonString(), K2P5Real("staged")["draft"]!["predicate"]!.ToJsonString(), "another filter than the preset is counted");
        host.Goes("preset, counted"); panel.Received(K2P5Receipt("preview, ended")); panel.Follow(host, 2);
        Check(panel.Applicable != null && panel.AskedText == K2P5Real("staged")["draft"]!["rules"]![0]!["text"]!.GetValue<string>(), "the preset is not counted, or its text is not said");
        host.Sent.Clear(); panel.Load(host, "near three"); Equal(host.Sent[0].Args, "{\"filter\":" + K2P5Real("preset, counted")["saved"]![0]!["filter"]!.ToJsonString() + "}"); Equal(host.Sent[0].Row, "filter.load");
        host.State["saved"]![0]!["usable"] = false; host.State["saved"]![0]!["message"] = "made for another puzzle"; host.Number++; panel.Follow(host, 2); Equal(panel.NoLoad("near three"), "made for another puzzle");
        // The two conditions as the host takes them, and the text of the applied filter back in the line.
        (host, panel) = K2P5Counted(); Equal(JsonNode.Parse(host.Prepared[0])!.ToJsonString(), JsonNode.Parse("""{"text":"(O30 | O34) & adjacent(C3)"}""")!.ToJsonString()); panel.Choose(30); panel.Choose(34); panel.CountConditions(host); Equal(host.Prepared[1], """{"text":"adjacent(C3)"}""");
        (host, panel) = K2P5Applied(); panel.Edit(); Equal(panel.Text, "(O30 | O34) & adjacent(C3)"); panel.CountText(host); Equal(JsonNode.Parse(host.Prepared[0])!["text"]!.GetValue<string>(), panel.Text);
        host.State["applied"]!["filter"]!["held"] = 104; host.Number++; panel.Follow(host, 2); Check(panel.NoEdit != null && panel.Now!.Filter!.Text.EndsWith("(frozen)", StringComparison.Ordinal), "a frozen filter passes for its text");
    }

    // A script's request comes in a later frame than the state that it is for, before the window's own step has read that state.
    private static void K2P5AScriptsRequestMeetsThePresentState()
    {
        // The filter was saved, and the working orbit was set, in the frame before.
        var host = new K2P5Host(); var panel = new SolveFilter(); panel.Follow(host, 2); Check(panel.NoLoad("near three") != null, "the file's first state has the filter already");
        host.Goes("saved"); host.State["context"]!["working_orbit"] = 7;
        Equal(panel.Asks(host, 7, 2, out bool changed), Asking.Now); Check(changed, "the panel is not drawn again"); Equal((panel.NoLoad("near three"), panel.Now!.WorkingOrbit, panel.Closed), (null, 7, null), "a request is refused, or takes the orbit of before, since the window was a frame behind");
        // It is pressed once, however often its result is read again. The next run asks anew, and so does the next solve's job of the same number.
        Equal((panel.Asks(host, 7, 2, out _), panel.Asks(host, 8, 2, out _), panel.Asks(host, 8, 2, out _)), (Asking.Made, Asking.Now, Asking.Made), "a run's filter is pressed twice");
        panel.Forget(); Equal(panel.Asks(host, 8, 2, out _), Asking.Now, "the next solve's first run asks for nothing");
        // The host gives nothing while a key is under way: the request waits, and is not used up.
        host.Goes("nothing"); host.Busy = true; for (int frame = 0; frame < 5; frame++) { host.Now += 16; Equal(panel.Asks(host, 9, 2, out _), Asking.Waits, "a request meets a state that the host did not give"); }
        host.Busy = false; Equal((panel.Asks(host, 9, 2, out _), panel.Current, panel.Asks(host, 9, 2, out _)), (Asking.Now, true, Asking.Made));
        // An apply that is on its way ends first.
        (host, panel) = K2P5Counted(); host.Answers = _ => K2P5Answered("apply, sent"); panel.Apply(host, panel.Applicable!); Equal(panel.Asks(host, 3, 2, out _), Asking.Waits, "a request comes between a press and its end");
        host.Goes("applied"); panel.Received(K2P5Receipt("apply, ended")); Equal((panel.Asks(host, 3, 2, out _), panel.Closed), (Asking.Now, null));
        // It waits for ten seconds of the window at most and is then answered with the reason. A window that stood still has not waited, and the host is not asked for its whole state in every frame.
        host.Goes("saved"); host.State["opening"] = "o5"; host.Now += 600_000; host.Reads = 0; int waited = 0;
        while (panel.Asks(host, 4, 2, out _) == Asking.Waits) { host.Now += 50; Check(++waited < 1000, "a request waits for ever"); }
        Check(waited is > 150 and < 250 && host.Reads < 12, $"a request waited for {waited} frames and read {host.Reads} times"); Check(panel.Closed != null, "it is taken without a state");
    }

    // Where a sample's editor has rows of the same names, a key that the solver bound to a filter of the solve is not for it.
    private static void K2P5AFilterOfTheSolveIsOffWithJumble()
    {
        var host = new K2P5Host(); var panel = new SolveFilter(); Check(!panel.Owns("filter.preset", "orbit O30"), "a filter without a solve"); host.Goes("jumble on"); host.State["saved"] = K2P5Real("saved")["saved"]!.DeepClone(); panel.Follow(host, 2);
        foreach (var (row, argument) in new[] { ("filter.preset", "orbit working"), ("filter.preset", "unsolved-in-orbit O33"), ("filter.preset", "orbit"), ("filter.load", "near three") })
            Equal((panel.Owns(row, argument), panel.ClosedFor(row)), (true, SolveRail.JumbleOff), row + " " + argument);
        foreach (var (row, argument) in new[] { ("filter.preset", "Lattice domain"), ("filter.preset", null), ("filter.load", "mine"), ("filter.load", null), ("filter.open", null), ("filter.preview", "lattice") })
            Check(!panel.Owns(row, argument), "the sample's own editor lost " + row + " " + argument);
    }

    // The pieces outside the filter are shown, faded or hidden. The choice is kept, and no layout, undo or solve has it.
    private static void K2P5TheRestShowsInThreeWays()
    {
        Appearance look = SettingsLook(); string stored = look.Store(); var seen = new List<string> { FilterRest.Word(look) };
        for (int press = 0; press < 3; press++) { Check(FilterRest.Set(look, null), "a press changes nothing"); seen.Add(FilterRest.Word(look)); }
        Sequence(seen, new[] { "faded", "hidden", "shown", "faded" }); Sequence(FilterRest.Words, new[] { "shown", "faded", "hidden" });
        Check(FilterRest.Set(look, "hidden") && !FilterRest.Set(look, "hidden") && look.LeftOut == InactiveMode.Hidden, "a word sets another way");
        Check(FilterRest.Why("gone") != null && !FilterRest.Set(look, "gone") && look.LeftOut == InactiveMode.Hidden && FilterRest.Words.All(way => FilterRest.Why(way) == null), "an unknown word is taken");
        Equal(look.Store(), stored, "the choice stands in the stored appearance"); look.Restore(stored); Equal(look.LeftOut, InactiveMode.Hidden, "an undo of the layout takes the choice back");
        // The file of the settings keeps it; a word it does not know puts the file aside.
        using var folder = new TestFolder(); Appearance one = SettingsLook(); var own = new OwnSettings(folder.Path); own.Lay(one); FilterRest.Set(one, "hidden"); Equal(own.Keep(one), null);
        Equal(SettingsJson(folder)["left_out"]!.GetValue<string>(), "hidden"); Appearance after = SettingsLook(); new OwnSettings(folder.Path).Lay(after); Equal(after.LeftOut, InactiveMode.Hidden, "the next start");
        File.WriteAllText(SettingsFile(folder), File.ReadAllText(SettingsFile(folder)).Replace("hidden", "gone")); after = SettingsLook(); var odd = new OwnSettings(folder.Path); odd.Lay(after); Check(after.LeftOut == InactiveMode.Dimmed && odd.Line != null, "an unknown way is laid");
        // A press goes on without the session, the views say the way, and shown is the picture without a filter.
        string adapter = Repo(K2P5Project + "ShellAdapters.Filters.cs"), set = K2P4Body(adapter, "private void SetRest(string? way)"), style = Repo(K2P5Project + "D02/ShellStyle.cs");
        K2P4InOrder(set, "a press", "FilterRest.Set(look, way)", "RowsSettings.Kept?.Invoke()", "ShellStyle.Invalidate()", "Dress()"); Check(!set.Contains("Pressed(", StringComparison.Ordinal) && !set.Contains("Prepare", StringComparison.Ordinal), "the way asks the session");
        Check(style.Contains("LeftOutLook == InactiveMode.Normal ? null : Filtered?.Invoke(revision);", StringComparison.Ordinal) && Regex.Matches(style, @"Filtered\?\.Invoke").Count == 1, "the picture is asked beside the choice");
        Check(Repo("tools/looklab/app/Chrome/Ui/JumbleHost.cs").Contains("; else Safe.Raise(Rest); };", StringComparison.Ordinal), "F10 does nothing in a solve without Jumble");
    }

    // The core drops the style of each piece with every adoption, so the first frame of a twist would show every piece.
    private static void K2P5TheFirstFrameOfATwistIsFiltered()
    {
        bool[] outside = { true, false, true };
        Sequence(StyleSends.HeldFill(outside, false)!, outside.Select(one => JumbleStyle.Encode(0, 0, false, OverlayInk.None, one, one).Fill)); Check(StyleSends.HeldFill(null, false) == null, "a view without a filter is sent a fill");
        string style = Repo(K2P5Project + "D02/ShellStyle.cs"), held = K2P4Body(style, "private static void SendHeld(HostLibrary library, IntPtr host, ulong pending)");
        Check(held.Contains("SendLeftOut(library, host, pending);", StringComparison.Ordinal), "a revision that comes is not told what the filter leaves out");
        K2P4InOrder(K2P4Body(style, "private static void SendLeftOut(HostLibrary library, IntPtr host, ulong pending)"), "the fill ahead", "Picture(pending)", "_leftOut.Send(pending, StyleSends.HeldFill(", "library.SetPieceStyle(host, ahead, HostLibrary.StyleFill, fill, false)", "if (stands) _fillSent = true;");
    }

    // Two quick undos: the turn's undo is handed out with the filter's fill, then the filter goes before that revision is adopted.
    private static void K2P5AFillThatIsNoLongerWantedIsTakenBack()
    {
        var held = new Dictionary<ulong, byte[]?>();
        bool takes = true;
        bool Host(ulong revision, byte[]? fill) { if (takes) held[revision] = fill; return takes; }
        var sends = new HeldFillSend();
        byte[] fill = { 1, 0, 1 };
        Check(!sends.Send(7, null, Host) && held.Count == 0, "a send with nothing to say");
        Check(sends.Send(7, fill, Host) && ReferenceEquals(held[7], fill), "the fill does not go ahead");
        takes = false;
        Check(sends.Send(7, null, Host) && held[7] != null, "a refused taking back counts as done: the adopting frame would not clear it");
        takes = true;
        Check(!sends.Send(7, null, Host) && held[7] == null, "the fill of a filter that is gone still waits for its revision");
        Check(!sends.Send(7, null, Host) && sends.Send(8, fill, Host) && !sends.Send(9, null, Host) && !held.ContainsKey(9), "another revision's fill is taken for this one's");
    }

    private static void K2P5TheWindowFollowsTheRules()
    {
        string adapter = Repo(K2P5Project + "ShellAdapters.Filters.cs"), panel = Repo(K2P5Project + "D02/ShellFilter.cs"), style = Repo(K2P5Project + "D02/ShellStyle.cs"), results = Repo(K2P5Project + "Shell.Results.cs");
        // The package is one of the shell's, a switch of the solve clears it, and a step asks by the rules alone.
        Check(Repo(K2P5Project + "ShellAdapters.cs").Contains("Overlay, Views, Filters, ", StringComparison.Ordinal), "the shell does not know the package");
        Check(K2P4Body(results, "private void Switched(ulong revision)").Contains("ShellAdapters.Filters.Forget();", StringComparison.Ordinal), "a switch keeps the filter of the earlier solve");
        string step = K2P4Body(adapter, "public void Step(ulong adopted)"); K2P4InOrder(step, "a step", "_filter.Follow(host, adopted)", "seat.Waits()", "_filter.Select(host,");
        Check(!Regex.IsMatch(step, @"\.(Filters|FilterMask|FilterMembers|FilterPrepare|FilterContext)\("), "a step asks the host beside the rules");
        // A press meets the state after the keys on their way, and hands over the count that its button stood at.
        K2P4InOrder(K2P4Body(adapter, "private string? Pressed(Action<IFilterHost> act, UserEvent? asked, long? press = null)"), "a press", "seat.Prepare()", "_filter.Follow(", "host.Press = press ?? seat.Pressed();", "act(host)", "host.Press = 0;", "panel.Refresh()");
        Check(panel.Contains("_filter.Apply(host, count)", StringComparison.Ordinal) && Regex.IsMatch(panel, @"_drawn = _filter\.Applicable;"), "the button applies whatever is counted now");
        // A script's request waits in the panel that reads the run's result: the host's next answer may have it void. What it sends is the act of the press that ran the script.
        K2P4InOrder(K2P4Body(adapter, "public string? Ask(ulong job, long press, string command, string? argument, out bool waits)"), "a script's request", "_filter.Asks(host, job, _adopted, out var changed)", "waits = ", "Unavailable(command, argument)", "Press(command, argument, ");
        K2P4InOrder(K2P4Body(Repo(K2P5Project + "Editor/EditorPanel.cs"), "private void Shown(JsonElement run, JsonElement result)"), "a script's request", "ShellAdapters.Filters.Ask(", "GetProperty(\"press\").GetInt64()", "out var waits)", "if (waits)", "_shown = string.Empty;");
        K2P4InOrder(K2P4Body(Repo(K2P5Project + "Shell.Evidence.cs"), "private void AsPress(long at, System.Action act)"), "an act of an earlier press", "_received = at", "act()", "finally", "_received = previous");
        Check(results.Contains("Pressed = () => _received, AsPress = AsPress", StringComparison.Ordinal) && K2P4Body(adapter, "public SentCall Send(string row, string args, string expect)").Contains("_seat.AsPress(Press, ", StringComparison.Ordinal), "a row of a later frame has no press");
        // The look of what is left out stands in one place, and the picture is asked for the revision that is drawn.
        Equal(Regex.Matches(style, @"LeftOutLook => LeftOut\?\.Invoke\(\)\.LeftOut \?\? InactiveMode\.Dimmed;").Count, 1); Equal(new[] { adapter, panel, Repo("tools/looklab/app/Chrome/Model/SolveFilter.cs") }.Sum(text => Regex.Matches(text, "InactiveMode|DimAmount").Count), 0, "the look is chosen in two places");
        Check(style.Contains("Picture(revision)", StringComparison.Ordinal) && style.Contains("Counted?.Invoke(revision)", StringComparison.Ordinal), "the style does not ask for its revision's picture");
        // Every control of the panel is one that has the keyboard and keeps its keys, and one that is off says why.
        Check(!panel.Contains("number.Visible = false", StringComparison.Ordinal), "a number that is drawn again loses the keyboard");
        Check(panel.Contains("Escapes(_rows);", StringComparison.Ordinal) && panel.Contains("Escapes(button);", StringComparison.Ordinal), "Escape does nothing at a control");
        Check(!Regex.IsMatch(panel, @"new (Button|CheckBox|CheckButton|OptionButton|MenuButton)\b") && !panel.Contains("FocusModeEnum.None", StringComparison.Ordinal), "a control is out of the keyboard's reach");
        foreach (Match off in Regex.Matches(panel, @"\.Disabled = ")) Check(K2P4Body(panel, "private static void Can(BaseButton button, string? not, string tip)").Contains("button.Disabled = ", StringComparison.Ordinal), "a control is off without its reason");
        Equal(Regex.Matches(panel, @"\.Disabled = ").Count, 1, "a control is off without its reason");
        foreach (Match made in Regex.Matches(panel, @"(_\w+) = new\(""Filter\w+"", ""[^""]*""")) Check(Regex.IsMatch(panel, made.Groups[1].Value + @"\.(Pressed|ItemSelected) \+= "), made.Groups[1].Value + " does nothing");
        // Colours by their tokens, each of which has a meaning.
        string meanings = Repo("docs/architecture/1.0/design/colour-meanings.json");
        foreach (Match token in Regex.Matches(panel + adapter + Repo("tools/looklab/app/Chrome/Model/SolveFilter.cs"), @"""((?:state|severity|lamp|text|accent)\.[a-z_]+)""")) Check(token.Groups[1].Value is "text.dim" || meanings.Contains(token.Groups[0].Value, StringComparison.Ordinal), token.Value + " has no meaning");
        Check(!Regex.IsMatch(panel, @"new Color\(|Colors\."), "a colour beside the tokens");
        // The words that stand on the panel, without the solver's own and the host's.
        string[] words = K2P4Between(panel, "// Words:", "// End of the words.").Split('"').Where((_, i) => i % 2 == 1).Concat(new SolveFilter() is var empty ? K2P5Words() : Array.Empty<string>()).SelectMany(one => one.Split(' ', StringSplitOptions.RemoveEmptyEntries)).ToArray();
        Check(words.Length is > 20 and <= 50, $"the panel has {words.Length} words: {string.Join(" ", words)}");
    }

    // The words of the numbers, as a panel with every one of them would have them.
    private static IEnumerable<string> K2P5Words() => new[] { "Shows", "New", "Gone", "Shows", "Left out", "Protected", "Preview", "Blocked", "Selected" };
}
