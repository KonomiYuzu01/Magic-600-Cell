using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// K2 wiring package P7: what the window knows of the open jumbled solve. The answers are the real host's, kept by its own test
// (renderer/bridge/host/tests/observation/mod.rs); the window's controls are read from their source. Program.cs registers
// this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P7LiveTests() => new (string, Action)[]
    {
        ("K2P7LiveOnlyTheShownStateHasFacts", K2P7LiveOnlyTheShownStateHasFacts),
        ("K2P7LiveOnlyTheShownStateHasEarlyTotals", K2P7LiveOnlyTheShownStateHasEarlyTotals),
        ("K2P7LiveWhatHasNoAnswerIsNotKnown", K2P7LiveWhatHasNoAnswerIsNotKnown),
        ("K2P7LiveNoLateAnswerComesBack", K2P7LiveNoLateAnswerComesBack),
        ("K2P7LiveOtherLocksAreAnotherRecord", K2P7LiveOtherLocksAreAnotherRecord),
        ("K2P7LiveTheWindowAsksOneQuestionAndNamesNoCap", K2P7LiveTheWindowAsksOneQuestionAndNamesNoCap),
        ("K2P7LiveTwoRefusalsAreTwoSets", K2P7LiveTwoRefusalsAreTwoSets),
        ("K2P7LiveACapIsShownByItsName", K2P7LiveACapIsShownByItsName),
        ("K2P7LiveEveryReaderReadsTheRecord", K2P7LiveEveryReaderReadsTheRecord),
        ("K2P7LiveTheModelsFilesAreOfTheHostsModel", K2P7LiveTheModelsFilesAreOfTheHostsModel),
        ("K2P7LiveLocalKeepsNoEmptyField", K2P7LiveLocalKeepsNoEmptyField),
        ("K2P7LiveTheHintSpeaksTheScreensWords", K2P7LiveTheHintSpeaksTheScreensWords),
        ("K2P7LiveJumbleOffIsTheReason", K2P7LiveJumbleOffIsTheReason),
        ("K2P7LiveABlockedCapNamesTheKeysThatHelp", K2P7LiveABlockedCapNamesTheKeysThatHelp),
        ("K2P7LiveAFailedReadFailsOnce", K2P7LiveAFailedReadFailsOnce),
        ("K2P7LiveLocalKeepsItsSizeUnderAHand", K2P7LiveLocalKeepsItsSizeUnderAHand),
        ("K2P7LiveAnUnknownFieldIsNotDifferent", K2P7LiveAnUnknownFieldIsNotDifferent),
        ("K2P7LiveAHintFollowsTheTheme", K2P7LiveAHintFollowsTheTheme),
        ("K2P7LiveMissingMeetingCapsAreSaid", K2P7LiveMissingMeetingCapsAreSaid),
        ("K2P7LiveTheProgramMovesNoDock", K2P7LiveTheProgramMovesNoDock),
        ("K2P7LiveWithNoCapNamedLocalHasOneLine", K2P7LiveWithNoCapNamedLocalHasOneLine),
        ("K2P7LiveTheLegendStandsOnce", K2P7LiveTheLegendStandsOnce),
        ("K2P7LiveNoValueIsUndefined", K2P7LiveNoValueIsUndefined),
        ("K2P7LiveTheNamedBlockedCapHasItsCount", K2P7LiveTheNamedBlockedCapHasItsCount),
        ("K2P7LiveACountThatIsNotThereSaysWhy", K2P7LiveACountThatIsNotThereSaysWhy),
    };

    private static readonly Lazy<JsonNode> K2P7Answers = new(() => JsonNode.Parse(Read("tests/host_observation_answers.json"))!);
    private const string K2P7Digest = "71625173ccbbdd50a5b9ee442fbfa807405cc4f56e4e6a8b829fc5ce61b9b04d";

    // One of the host's answers; `locked` has the observation of `complete`, which the file keeps once.
    private static string K2P7Real(string name, params (string Path, JsonNode? Value)[] changes)
    {
        JsonNode answer = K2P7Answers.Value[name]!.DeepClone();
        if (answer["observation"] is JsonValue of) answer["observation"] = K2P7Answers.Value[of.GetValue<string>()]!["observation"]!.DeepClone();
        foreach (var (path, value) in changes)
        {
            string[] steps = path.Split('.');
            JsonNode at = answer;
            foreach (string step in steps[..^1]) at = at[step]!;
            at[steps[^1]] = value;
        }
        return answer.ToJsonString();
    }

    // The host as the window sees it: the present answer with its number, and that answer's poses.
    private sealed class K2P7Host : ILiveHost
    {
        public ulong Number;
        public string Says = "";
        public int[]? Rows = K2P7Rows();
        public bool Refuses;
        public Exception? AskFails, ReadFails;
        public int Asked, Read;

        public K2P7Host Gives(string answer, ulong? number = null) { (Says, Number) = (answer, number ?? Number + 1); return this; }
        public ulong? Ask(ulong known) { Asked++; if (AskFails != null) throw AskFails; return Refuses ? null : Number; }
        public string Answer() { Read++; if (ReadFails != null) throw ReadFails; return Says; }
        public int[]? Poses(ulong number) => number == Number ? Rows : null;
        public Func<string, string?> Details = _ => null;
        public readonly List<string> Questions = new();
        public string? Detail(string request) { Questions.Add(request); return Details(request); }
    }

    // A pose row for each piece, as many of each as the real answer counts.
    private static int[] K2P7Rows() => K2P7Answers.Value["complete"]!["observation"]!["poses"]!.AsArray()
        .SelectMany((row, index) => Enumerable.Repeat(index, row!["count"]!.GetValue<int>())).ToArray();

    private static (LiveReads Reads, K2P7Host Host) K2P7Shown(string answer = "complete")
    {
        var (reads, host) = (new LiveReads(), new K2P7Host().Gives(K2P7Real(answer)));
        reads.Show(K2P7Digest, 2);
        Check(reads.Follow(host), "the first answer changed nothing");
        return (reads, host);
    }

    // Never (1): a fact of another state, of another solve, or of none.
    private static void K2P7LiveOnlyTheShownStateHasFacts()
    {
        var (reads, host) = K2P7Shown();
        LiveJumble now = reads.Now; LiveFacts facts = now.Facts!;
        Equal((now.State, now.Digest, now.Revision, now.Session, now.Epoch, now.Opening, now.Protection), (LiveState.Complete, K2P7Digest, 2UL, "one session", "1", "o1", (ulong?)0));
        Equal(facts.Totals, new GlobalTotals(Numeral.Of(4492), Numeral.Of(4389), Numeral.Of(103), Numeral.Of(4), Numeral.Of(8956), Numeral.Of(8956), Numeral.Of(0), Numeral.Of(0), Numeral.Of(0), Numeral.Undefined));
        Equal((facts.Style.Domains.Count, facts.Style.LatticeDomain, facts.Contact!.Domains, facts.OffLattice.Count, facts.Undecided), (4, 2, 4, 8956, 0L));
        Check(facts.OffLattice.All(piece => !facts.Style.RowOnLattice(facts.Poses[piece])), "a piece on the lattice is named as one that is off it");
        // The next state is shown: at once nothing is known, before any answer.
        Check(reads.Show(K2P7Digest, 3) && reads.Now.Facts == null && reads.Now.Why == LiveJumble.NotYet, "the numbers of revision 2 stand at revision 3");
        Check(!reads.Follow(host) && reads.Now.Facts == null, "the answer of revision 2 is taken at revision 3");
        Check(!reads.Show(new string('0', 64), 2) && !reads.Follow(host) && reads.Now.Facts == null, "the answer of another state with the same revision is taken");
        // Back at that state the present answer is read again.
        reads.Show(K2P7Digest, 2); Check(reads.Follow(host) && reads.Now.Facts != null, "the shown state's own answer is not taken");
        // Jumble off, or no solve: nothing is known and nothing is asked.
        int asked = host.Asked;
        Check(reads.Show(null, 4) && !reads.Follow(host) && reads.Now.Facts == null && host.Asked == asked, "a state without such facts keeps some or asks for them");
        // An answer that contradicts itself is none: another state than its key, or other poses than it counts.
        foreach (string wrong in new[] { K2P7Real("complete", ("observation.state_digest", new string('0', 64))), K2P7Real("complete", ("version", 2)), "{", "{}" })
        {
            var other = new LiveReads(); other.Show(K2P7Digest, 2); other.Follow(new K2P7Host().Gives(wrong));
            Check(other.Now is { Facts: null, State: LiveState.Failed, Line: not null }, "an answer that does not read gives numbers or no word");
        }
        var poses = new K2P7Host { Rows = K2P7Rows() }; poses.Rows![0] = 1; reads = new LiveReads(); reads.Show(K2P7Digest, 2); reads.Follow(poses.Gives(K2P7Real("complete")));
        Equal((reads.Now.State, reads.Now.Facts), (LiveState.Failed, (LiveFacts?)null), "poses of another state are taken");
        poses = new K2P7Host { Rows = null }; reads = new LiveReads(); reads.Show(K2P7Digest, 2); reads.Follow(poses.Gives(K2P7Real("complete")));
        Equal((reads.Now.State, reads.Now.Facts), (LiveState.Pending, (LiveFacts?)null), "an answer whose poses went is taken without them");
    }

    // Never (2): zero, "none" or "allowed" where there is no answer yet.
    private static void K2P7LiveOnlyTheShownStateHasEarlyTotals()
    {
        var (reads, host) = K2P7Shown("pending");
        GlobalTotals all = K2P7Shown().Reads.Now.Facts!.Totals;
        GlobalTotals part = all with { N = Numeral.Pending, OnGrip = Numeral.Pending, OffGrip = Numeral.Pending };
        host.Rows = null;
        Check(reads.Follow(host.Gives(K2P7Real("early"))), "the early totals were missed");
        Equal(reads.Now.Early, part);
        Check(reads.Now is { State: LiveState.Pending, Facts: null }, "early numbers gave a cap or poses");
        Check(reads.Show(K2P7Digest, 3) && reads.Now.Early == null, "early survived the revision");
        Check(!reads.Follow(host), "a stale early part came back");
        reads.Show(K2P7Digest, 2);
        reads.Follow(host.Gives(K2P7Real("early", ("early.state_digest", new string('0', 64)))));
        Check(reads.Now is { State: LiveState.Failed, Early: null, Facts: null }, "wrong digest gave early numbers");
        reads.Follow(host.Gives(K2P7Real("early")));
        host.Rows = K2P7Rows();
        reads.Follow(host.Gives(K2P7Real("complete")));
        Check(reads.Now.Early == null && reads.Now.Facts?.Totals == all, "early numbers survived completion");
    }

    private static void K2P7LiveWhatHasNoAnswerIsNotKnown()
    {
        var (reads, _) = K2P7Shown("pending");
        Equal((reads.Now.State, reads.Now.Facts, reads.Now.Why, reads.Now.Line, reads.Now.Protection), (LiveState.Pending, (LiveFacts?)null, LiveJumble.NotYet, (string?)null, (ulong?)0));
        Check(LiveJumble.Unknown.Why == LiveJumble.NotYet && LiveJumble.Unknown.Protection == null, "nothing asked yet looks like an answer");
        Equal(JumbleTint.Unavailable(TintMode.Height, false, reads.Now.Why), JumbleTint.Title(TintMode.Height) + " · not known yet at this state");
        Check(new CutSlice().Bar(CapClass.Pending) == "no turn preview; whether pieces cross the cut is not known yet at this state", "an unknown cap is called blocked or free");
        var piece = new PieceInspection(4021, 17, 57, true, null) { Awaits = false, Observed = true, Why = reads.Now.Why };
        Equal(piece.Line, "piece 4021 · sticker 17 · cell C58 · domain and height not known yet at this state");
        Equal((piece with { Sample = (2, "d2", 4), Why = null }).Line, "piece 4021 · sticker 17 · cell C58 · domain 2 · height 4", "the solve's own numbers are called a sample's");
        Equal(string.Join("|", PinnedCards.Observed(null, null).Select(f => f.Value)), string.Join("|", Enumerable.Repeat(LiveJumble.NotYet, 3)), "a card's domain");
        // Every cap undecided: no cap is closed or blocked, the count is said, and what was counted stands.
        (reads, _) = K2P7Shown("incomplete");
        Check(reads.Now.Facts is { Undecided: 600 } facts && Enumerable.Range(0, 600).All(cap => facts.Caps.Class(cap) == CapClass.Pending && facts.Caps.Readout(cap).U.Kind == NumeralKind.Pending), "an undecided cap has a class");
        Equal(reads.Now.Line, "600 caps are undecided: the exact check stopped at its limit.");
        // Seams that were not all counted have no total.
        var cut = new LiveReads(); cut.Show(K2P7Digest, 2); cut.Follow(new K2P7Host().Gives(K2P7Real("complete", ("observation.seams.status", "cut_off"))));
        Equal((cut.Now.Facts!.Totals.N, cut.Now.Facts.Totals.OnGrip, cut.Now.Facts.Totals.OffLattice), (Numeral.Incomplete, Numeral.Incomplete, Numeral.Of(8956)));
        // The host's own failure is said with its words.
        var failed = new LiveReads(); failed.Show(K2P7Digest, 2); failed.Follow(new K2P7Host().Gives(K2P7Real("pending", ("state", "failed"), ("message", "no memory"))));
        Equal((failed.Now.Why, failed.Now.Line), ("could not be read: no memory", "The facts of this state could not be read: no memory"));
        // A host that refuses the question leaves nothing standing.
        var (gone, host) = K2P7Shown(); host.Refuses = true; Check(gone.Follow(host) && gone.Now.Facts == null, "a refused question leaves the old numbers");
    }

    // Never (2): a late answer over a newer one.
    private static void K2P7LiveNoLateAnswerComesBack()
    {
        var (reads, host) = K2P7Shown(); host.Gives(K2P7Real("locked"), 9); Check(reads.Follow(host), "the newer answer is not taken"); LiveJumble newest = reads.Now;
        host.Gives(K2P7Real("complete"), 5); Check(!reads.Follow(host) && ReferenceEquals(reads.Now, newest), "an answer with a lower number replaced the newer one");
        reads.Show(K2P7Digest, 3); reads.Show(K2P7Digest, 2); Check(!reads.Follow(host) && reads.Now.Facts == null, "it came back after another state was shown");
        // The same answer is read once, however often the window asks.
        (reads, host) = K2P7Shown(); int read = host.Read; for (int frame = 0; frame < 5; frame++) Check(!reads.Follow(host), "nothing new is called new"); Equal(host.Read, read, "one answer is read each frame");
        // Another host's numbers begin again.
        reads.Forget(); Check(reads.Now.Facts == null && reads.Locks == null, "the earlier host's facts stay"); reads.Show(K2P7Digest, 2); Check(reads.Follow(new K2P7Host().Gives(K2P7Real("complete"), 1)), "the next host is not heard");
    }

    // Never (3): a verdict under the earlier locks at the same revision.
    private static void K2P7LiveOtherLocksAreAnotherRecord()
    {
        var (reads, host) = K2P7Shown(); LiveJumble before = reads.Now; Equal(reads.Locks, (ulong?)0);
        host.Gives(K2P7Real("locked")); Check(reads.Follow(host) && !ReferenceEquals(reads.Now, before) && !ReferenceEquals(reads.Now.Facts, before.Facts), "a lock at the same revision leaves the old record");
        Equal((reads.Now.Protection, reads.Locks, reads.Now.Revision), ((ulong?)1, (ulong?)1, before.Revision));
        // The number stays known while the next state's answer is on its way, so nothing is read twice for a turn.
        reads.Show(K2P7Digest, 3); Equal((reads.Now.Protection, reads.Locks), ((ulong?)null, (ulong?)1));
        var slice = new CutSlice(); slice.Refuse("Twist 1 cannot turn.", 57, 2); slice.Retire(); Check(slice.Refusal == null && !slice.Line(57, false).Contains("cannot", StringComparison.Ordinal), "a refusal stands under other locks");
        string turn = Repo(K2P4Shell + "D02/ShellTurn.cs"), cut = Repo(K2P4Shell + "D02/ShellSlice.cs");
        Check(turn.Contains("if (_read == (cap, revision, ShellJumble.Locks))", StringComparison.Ordinal) && turn.Contains("early.Locks == ShellJumble.Locks", StringComparison.Ordinal), "a turn's row outlives the locks that it was read under");
        K2P4InOrder(cut, "the turn in the air goes before it is judged", "if (_locks != ShellJumble.Locks)", "Drop();", "Model.Retire();", "_locks = ShellJumble.Locks;", "Judge(library, host, revision);");
    }

    // Never (4) and (5): a cap that is hovered or opened starts a search, or a frame waits for a read. One place asks, once a
    // frame, and it names no cap; the host's worker computes (its own tests hold that no call waits). Beside it stands one question
    // about the named cap: how many pieces block it (F6).
    private static void K2P7LiveTheWindowAsksOneQuestionAndNamesNoCap()
    {
        string shell = string.Concat(System.IO.Directory.GetFiles(System.IO.Path.Combine(Root, K2P4Shell), "*.cs", System.IO.SearchOption.AllDirectories)
            .Where(path => !path.Replace('\\', '/').Contains("/obj/", StringComparison.Ordinal) && !path.Replace('\\', '/').Contains("/.godot/", StringComparison.Ordinal)).Select(System.IO.File.ReadAllText));
        Equal(shell.Split("library.Observation(").Length - 1, 1, "the places that ask"); Equal(shell.Split("_exports[\"m6h_observation\"]").Length - 1, 1);
        Check(shell.Contains("_exports[\"m6h_observation\"])(host, None, known, &n);", StringComparison.Ordinal), "the question names a cap");
        Equal(shell.Split("D02.ShellJumble.Follow(host);").Length - 1, 1, "more than one question a frame"); Equal(shell.Split("library.JumbleDetail(").Length - 1, 1, "the places that ask about one cap");
        string surface = string.Concat(new[] { "JumbleHost", "JumbleLegend", "JumbleSurface", "CapMapControl", "CapPromptOverlay" }.Select(name => Read("app/Chrome/Ui/" + name + ".cs")));
        Check(!surface.Contains("Observation", StringComparison.Ordinal) && !surface.Contains("ILiveHost", StringComparison.Ordinal), "a control asks the host");
        // No sample answers for the covers, the repair list or the record of a named cap in a live solve, and nothing else does.
        string jumble = Repo(K2P4Shell + "D02/ShellJumble.cs");
        Check(jumble.Contains("private static bool Sampled(string path) => Watched && File.Exists(path);", StringComparison.Ordinal), "a live solve reads a sample's file");
        var reads = new LiveReads(); var idle = new K2P7Host().Gives(K2P7Real("complete")); reads.Follow(idle); Equal(idle.Asked, 0, "asked with no jumbled state on the screen");
    }

    // The envelope of m6h_jumble_observe (renderer/bridge/host/src/jumble/mod.rs, format_envelope) for the count at one cap.
    private static string K2P7Count(int cap, string state, string result = "null", ulong revision = 2, string digest = K2P7Digest, string cut = "null", string refusal = "null", string message = "null") =>
        $"{{\"counter\":1,\"cut_off\":{cut},\"key\":{{\"cap\":{cap},\"digest\":\"{digest}\",\"epoch\":1,\"menu\":\"m\",\"opening\":\"1\",\"session\":\"s\"}},\"kind\":\"straddlers\",\"message\":{message},\"protection_revision\":0,\"refusal\":{refusal},\"result\":{result},\"revision\":{revision},\"state\":\"{state}\",\"version\":1}}";
    private static int K2P7Blocked(CapMapModel caps, int after = -1) => Enumerable.Range(after + 1, 599 - after).First(cap => caps.Class(cap) == CapClass.Blocked);

    // F6: "u pending" stood for ever at a named blocked cap (ADR-D02.22). The host is asked for that cap alone, once at each state.
    private static void K2P7LiveTheNamedBlockedCapHasItsCount()
    {
        var (reads, host) = K2P7Shown(); LiveJumble now = reads.Now; CapMapModel caps = now.Facts!.Caps; int cap = K2P7Blocked(caps), other = K2P7Blocked(caps, cap);
        Equal(caps.Readout(cap).U, Numeral.Pending);
        host.Details = _ => K2P7Count(cap, "pending"); Check(!CapStraddlers.Follow(now, cap, host) && !CapStraddlers.Follow(now, cap, host), "a count that is on its way is news");
        host.Details = _ => K2P7Count(cap, "complete", "{\"blocked\":true,\"cap\":" + cap + ",\"next\":17,\"rows\":[{}],\"total\":123}");
        Check(CapStraddlers.Follow(now, cap, host), "the count is not taken"); Equal(caps.Readout(cap).U, Numeral.Of(123)); Equal(CapStraddlers.Line(caps, cap), null);
        Check(ReadoutSlot.Line(ReadoutSlot.Known(caps.Readout(cap).Slots("seams"))).EndsWith("u 123", StringComparison.Ordinal), "Local's line");
        int asked = host.Questions.Count; Check(!CapStraddlers.Follow(now, cap, host), "it is news twice"); Equal(host.Questions.Count, asked, "a count that is there is asked for again");
        using (var question = System.Text.Json.JsonDocument.Parse(host.Questions[0])) Equal((question.RootElement.GetProperty("kind").GetString(), question.RootElement.GetProperty("cap").GetInt32(), question.RootElement.GetProperty("limit").GetInt32()), ("straddlers", cap, 1));
        // An answer of another cap, another state or another revision is not this cap's.
        foreach (string late in new[] { K2P7Count(cap, "complete", "{\"total\":5}"), K2P7Count(other, "complete", "{\"total\":5}", revision: 3), K2P7Count(other, "complete", "{\"total\":5}", digest: new string('0', 64)) })
        { host.Details = _ => late; Check(!CapStraddlers.Follow(now, other, host), "an answer of something else is taken"); }
        Equal(caps.Readout(other).U, Numeral.Pending);
        // Only a named blocked cap asks: no name, an open cap and a state without facts ask for nothing.
        asked = host.Questions.Count; int open = Enumerable.Range(0, 600).First(at => caps.Class(at) == CapClass.AboveFloor);
        foreach (var (at, of) in new[] { ((int?)null, now), (open, now), (cap, LiveJumble.Unknown) }) Check(!CapStraddlers.Follow(of, at, host), "asked");
        Equal(host.Questions.Count, asked, "a cap that no solver named, or that nothing blocks, is asked for");
        string jumble = Repo(K2P4Shell + "D02/ShellJumble.cs"), envelope = Repo("renderer/bridge/host/src/jumble/mod.rs");
        Check(jumble.Contains("CapStraddlers.Follow(Live, _host?.Naming.Named, host)", StringComparison.Ordinal), "the window does not ask");
        Check(Repo(K2P4Shell + "ShellAdapters.Observation.cs").Contains("library.JumbleDetail(host, request) == HostLibrary.Ok ? library.Answer(host) : null;", StringComparison.Ordinal), "the question does not reach the host");
        foreach (string part in new[] { "\\\"rows\\\":{rows_json},\\\"total\\\":{}", "\\\"state\\\":\\\"{state}\\\"", "(\"cap\", cap.map_or" }) Check(envelope.Contains(part, StringComparison.Ordinal), "the host's answer has another form: " + part);
    }

    private static void K2P7LiveACountThatIsNotThereSaysWhy()
    {
        foreach (var (state, cut, refusal, message, shown, why) in new[]
        {
            ("cut_off", "{\"reason\":\"eval_budget\"}", "null", "null", Numeral.Incomplete, "the exact check stopped at its limit"),
            ("refused", "null", "{\"code\":\"x\",\"message\":\"no such cap\"}", "null", Numeral.Undefined, "no such cap"),
            ("failed", "null", "null", "\"worker did not start\"", Numeral.Undefined, "worker did not start"),
        })
        {
            var (reads, host) = K2P7Shown(); CapMapModel caps = reads.Now.Facts!.Caps; int cap = K2P7Blocked(caps);
            host.Details = _ => K2P7Count(cap, state, cut: cut, refusal: refusal, message: message);
            Check(CapStraddlers.Follow(reads.Now, cap, host), state); Equal(caps.Readout(cap).U, shown);
            Equal(CapStraddlers.Line(caps, cap), "No count of u at cap " + CapNaming.Cell(cap) + ": " + why + ".");
            Check(!CapStraddlers.Follow(reads.Now, cap, host), state + " is asked again");
        }
        // A question that the host does not take, and an answer that does not read, end too.
        foreach (string? says in new[] { null, "{}" })
        {
            var (reads, host) = K2P7Shown(); int cap = K2P7Blocked(reads.Now.Facts!.Caps); host.Details = _ => says;
            Check(CapStraddlers.Follow(reads.Now, cap, host) && CapStraddlers.Line(reads.Now.Facts!.Caps, cap) != null && !CapStraddlers.Follow(reads.Now, cap, host), "it is asked for ever");
        }
        Check(Read("app/Chrome/Ui/JumbleHost.cs").Contains("\"JumbleStraddlers\", Source.State.Mode && Naming.Named is int at ? CapStraddlers.Line(map, at) : null", StringComparison.Ordinal), "Local does not say why");
    }

    // Never (6): the pieces that cross a turn's cut and the pieces off the lattice are taken for each other, or one of them for all.
    private static void K2P7LiveTwoRefusalsAreTwoSets()
    {
        // The turn: at a cap that pieces block, the release of the preview key asks for the whole set.
        var slice = new CutSlice(); Check(!slice.Press(65, null, slice.Bar(CapClass.Blocked), asks: true) && slice.InAir == null && !slice.Ghost, "a blocked turn is shown in the air");
        NamedTwist asked = slice.Release()!; Equal((asked.Cap, asked.Item, slice.Barred), (65, 1, (NamedTwist?)null));
        var kept = new KeptChecks(new ReleaseRecord(), 65, 2); slice.Check(2, kept.Release(asked.Item), 0);
        Check(slice.Judge(65, 2, kept, turn => SliceAnswer.Read(K2P7No(65, "7,1000,9"), turn.Twist.Item)), "the verdict is not taken");
        string line = slice.Line(65, true, true, 0, slice.Bar(CapClass.Blocked));
        Check(line.StartsWith("Cut slice at cap C66: blocked, so no turn preview · press Down to see which pieces cross the cut", StringComparison.Ordinal) && line.EndsWith("C66(ad)(bc) cannot turn: 3 pieces cross the cut.", StringComparison.Ordinal), line);
        Equal(slice.Crossing, "Pieces that cross the cut: " + string.Join(" ", new[] { 7, 1000, 9 }.Select(OrbitAtlas.Piece)));
        // No preview, but no piece in the way: a lock is the reason, and the release asks for nothing.
        Check(slice.Bar(CapClass.AtFloor).Contains("a protected piece would move", StringComparison.Ordinal) && !slice.Bar(CapClass.AtFloor).Contains("blocked", StringComparison.Ordinal), "a lock is called a crossing");
        slice.Press(65, null, slice.Bar(CapClass.AtFloor)); Equal(slice.Release(), (NamedTwist?)null, "a turn that no piece blocks is asked for");
        // The exit: its refusal names the pieces off the lattice, all of them counted, at the state that refused.
        LiveJumble now = K2P7Shown().Reads.Now; var exit = new ExitRefusal();
        CommandReceipt Refused(string? code, ulong revision) => K2P7Receipt(code, revision);
        Check(!exit.Received(Refused("KN2:cap_blocked", 2)) && exit.Line(now, 2) == null, "a blocked turn is called an exit");
        Check(exit.Received(Refused(ExitRefusal.Code, 2)), "the exit's refusal is not heard"); (string words, string pieces) = exit.Line(now, 2)!.Value;
        Equal(words, "Jumble stays on: 8,956 pieces are off the lattice.");
        Check(pieces.StartsWith("Pieces off the lattice: " + OrbitAtlas.Piece(now.Facts!.OffLattice[0]) + " ", StringComparison.Ordinal) && pieces.EndsWith("\nand 8,756 more. The off-lattice tint marks every one in the views.", StringComparison.Ordinal), "the pieces: " + pieces[^90..]);
        Check(!words.Contains("cut", StringComparison.Ordinal) && !pieces.Contains("cut", StringComparison.Ordinal), "the exit names a cut");
        Equal((exit.Line(now, 3), exit.Line(LiveJumble.Unknown, 2)), (((string, string)?)null, ((string, string)?)null), "the refusal stands at another state"); exit.Drop(); Equal(exit.Line(now, 2), ((string, string)?)null);
        Check(Repo("rust/c600-command/src/receipt.rs").Contains("\"" + ExitRefusal.Code + "\"", StringComparison.Ordinal), "the command layer has another code for it");
    }

    private static CommandReceipt K2P7Receipt(string? code, ulong revision) => new(1, "key", null, null, null, Array.Empty<Letter>(), CommandOutcome.Refused, code, null, "one session", false,
        default, null, 0, default!, default!, null, null, default!, revision, false);

    // Never (7): a cap by its number from 0. C1, C58 and C600 are the caps 0, 57 and 599.
    private static void K2P7LiveACapIsShownByItsName()
    {
        CapMapModel caps = K2P7Shown().Reads.Now.Facts!.Caps; JsonArray rows = K2P7Answers.Value["complete"]!["observation"]!["caps"]!.AsArray();
        foreach (var (cap, name) in new[] { (0, "C1"), (57, "C58"), (599, "C600") })
        {
            Equal((CapNaming.Cell(cap), CapNaming.Typed(name)), (name, (int?)cap)); JsonNode row = rows[cap]!; Equal(row["cap"]!.GetValue<int>(), cap, "the host's rows are in cap order");
            bool blocked = row["blocked"]!.GetValue<bool>(); CapReadout shown = caps.Readout(cap); Equal(caps.Class(cap) == CapClass.Blocked, blocked, name);
            if (!blocked) Equal((shown.In, shown.Nc, shown.Floor), (Numeral.Of(row["rim"]!["inside"]!.GetValue<long>()), Numeral.Of(row["rim"]!["n"]!.GetValue<long>()), Numeral.Of(row["rim"]!["floor"]!.GetValue<long>())), name + ": the numbers of another cap");
            Equal(shown.Slots("seams")[0].Shown, name); Check(CapPrompt.Label(caps, cap).StartsWith("cap " + name, StringComparison.Ordinal), "the prompt's row");
            Check(new PieceInspection(1, 2, cap, true, null) { Awaits = false }.Line.EndsWith("cell " + name, StringComparison.Ordinal), "the inspector's line"); Check(CapNaming.Refusal(cap, true, cap)!.StartsWith("cap " + name + " ", StringComparison.Ordinal), "the refusal");
        }
        Equal(Enumerable.Range(0, 600).Count(cap => caps.Class(cap) == CapClass.Blocked), 67, "the blocked caps");
    }

    // Never (1): one reader has another source. In the solver's start each number comes from the one record.
    private static void K2P7LiveEveryReaderReadsTheRecord()
    {
        string jumble = Repo(K2P4Shell + "D02/ShellJumble.cs"), host = Read("app/Chrome/Ui/JumbleHost.cs"), slice = Repo(K2P4Shell + "D02/ShellSlice.cs");
        foreach (string read in new[] { "return Live.Facts?.Totals ?? Live.Early ?? GlobalTotals.Pending;", "return Live.Facts?.Caps ?? CapMapModel.Pending();", "return Live.Facts?.Style;", "return Live.Facts?.Contact;", "return Live.Facts is { } facts ? (facts.Poses, Live.Digest) : null;" })
            Check(jumble.Contains(read, StringComparison.Ordinal), read);
        // What was known goes before the window says that the next state is on the screen, in each of the three ways there.
        K2P4InOrder(jumble, "a state that is bound", "JumbleState next = JumbleFeed.Read(digests, revision);", "Shows(next.Mode ? StateDigest : null, revision);", "Feed.Adopt(next);");
        K2P4InOrder(jumble, "a state that is not known", "Shows(null, revision);", "Feed.Adopt(Feed.State with { LatticeFlag = false, Revision = revision });");
        K2P4InOrder(jumble, "another solve", "Exit.Drop();", "Shows(null, 0);");
        Check(host.Contains("CapReadout? readout = cap is int c ? map.Readout(c) : null;", StringComparison.Ordinal) && slice.Contains("Model.Bar(ShellJumble.Known(cap.Value, ShellTurn.RowRevision))", StringComparison.Ordinal), "the named cap or the slice has another source");
        Check(host.Contains("private string? NoNumbers() => Samples ? null : LiveJumble.NoNumbers(Source.State.Mode, NotKnown());", StringComparison.Ordinal), "a map without facts says that the build has no layout");
        Check(Repo(K2P4Shell + "ShellAdapters.cs").Contains("Filters, Observation, ", StringComparison.Ordinal), "nobody follows the host's answers");
    }

    private static void K2P7LiveTheModelsFilesAreOfTheHostsModel()
    {
        string manifest = Repo("assets/manifest.json"), model = K2P7Shown().Reads.Now.Model;
        foreach (string name in new[] { "cap-layout.json", "meeting-caps.json" })
        {
            string file = Read("data/samples/jumble/" + name); Check(ModelFiles.Fits(file, manifest, model), name + " is not of the host's model");
            Check(!ModelFiles.Fits(file, manifest, "") && !ModelFiles.Fits(file, manifest, new string('0', 64)), name + ": another model takes it");
            JsonNode other = JsonNode.Parse(file)!; other["model"] = new string('0', 64); Check(!ModelFiles.Fits(other.ToJsonString(), manifest, model), name + " of another model is taken");
        }
    }

    // The layout fault of 25 December: with Jumble off, and with a closed list, two fifths of Local were an empty field.
    private static void K2P7LiveLocalKeepsNoEmptyField()
    {
        // Local's slot as the pictures of 25 December show it at 1280 by 720, and its opening with nothing below it.
        Equal(ViewPanes.OpeningHeight(593, 445, true, 0), 445, "Jumble off: Local has the whole slot");
        Equal(ViewPanes.OpeningHeight(593, 381, true, 26), 355, "a closed list takes one line");
        // A long section has what it had, and scrolls.
        Equal((ViewPanes.OpeningHeight(593, 445, true, 178), ViewPanes.OpeningHeight(593, 445, true, 900)), (267, 267)); Equal(ViewPanes.OpeningHeight(300, 700, true, 900), 300, "a narrow slot");
        Equal(ViewPanes.OpeningHeight(593, 445, false, 0), 0, "nothing to draw");
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        K2P4InOrder(frame, "the opening follows what the sections need", "content.MinimumSizeChanged += Again;", "(int)Math.Ceiling(content.GetCombinedMinimumSize().Y)", "ViewPanes.OpeningHeight((int)Size.X, (int)Size.Y, frame.LocalOpen, need)");
        Check(Read("app/Chrome/Ui/JumbleSurface.cs").Contains("foreach (string section in Accordion.Shown)", StringComparison.Ordinal), "a section with nothing in it is drawn");
    }

    private static void K2P7LiveTheHintSpeaksTheScreensWords()
    {
        string hint = CapNaming.HowTo("E"); Equal(HintWords.Plain(hint), "Open the cap map below, or pick a sticker and press E");
        Sequence(HintWords.Parts(hint), new[] { ("Open the cap map below,", false), ("or pick a sticker and press", false), ("E", true) });
        var local = new LocalCap(); local.Follow(null, true); string words = HintWords.Plain(local.Words(hint)!);
        Equal(words, "Local shows cap C1 by default; no cap is named. Open the cap map below, or pick a sticker and press E");
        foreach (string said in new[] { words, CapNaming.Refusal(57, true, 57)! }) Check(!said.Contains("jumble.", StringComparison.Ordinal), "a row's code is on the screen: " + said);
        var names = new Dictionary<string, string> { ["twist_check"] = "Twist check", ["named_cap"] = "Named cap" }; var live = new LocalAccordion(LocalAccordion.Live);
        live.SetCount("twist_check", 2); Equal(live.Header("twist_check", names), "Twist check · 2");
        Equal(new LocalAccordion().Header("twist_check", names), "Twist check · 0", "a watched start's words"); live.SetCount("named_cap", 1, "C58"); Equal(live.Header("named_cap", names), "Named cap · C58"); live.SetCount("repair_list", 0, "ask"); Sequence(live.Shown, LocalAccordion.Live);
    }

    // The repairs of 25 December. With Jumble off, what a solver left on says that and no "not known yet": nothing is on its way.
    private static void K2P7LiveJumbleOffIsTheReason()
    {
        string host = Read("app/Chrome/Ui/JumbleHost.cs"), legend = Read("app/Chrome/Ui/JumbleLegend.cs");
        Check(legend.Contains("JumbleTint.Unavailable(mode, Style != null, NoNumbers())", StringComparison.Ordinal), "the tint's legend has a reason of its own");
        Check(host.Contains("when Style == null => LiveJumble.OfPieces(NoNumbers())", StringComparison.Ordinal), "the focus rows have a reason of their own");
        Check(host.Contains("CapMap.Why = NoNumbers;", StringComparison.Ordinal), "the cap map has a reason of its own");
        Equal((LiveJumble.NoNumbers(false, LiveJumble.NotYet), LiveJumble.NoNumbers(true, LiveJumble.NotYet), LiveJumble.NoNumbers(true, null)), ("Jumble is off", LiveJumble.NotYet, (string?)null));
        Equal(JumbleTint.Unavailable(TintMode.Height, false, LiveJumble.NoNumbers(false, LiveJumble.NotYet)), JumbleTint.Title(TintMode.Height) + " · Jumble is off");
        Equal((LiveJumble.OfPieces("Jumble is off"), LiveJumble.OfPieces(LiveJumble.NotYet), LiveJumble.OfPieces(null)), ("Jumble is off", "each piece's domain and height: not known yet at this state", "no state is bound"));
        Equal((host + legend).Split("NotKnown()").Length - 1, 1, "the places that read the record's reason");
    }

    // The words send the solver to Down only where Down asks: menu item 0 turns nothing, so its release asks for nothing.
    private static void K2P7LiveABlockedCapNamesTheKeysThatHelp()
    {
        var slice = new CutSlice(); string Said() => slice.Line(65, true, true, 0, slice.Bar(CapClass.Blocked));
        Check(Said().Contains("press Down to see which pieces cross the cut", StringComparison.Ordinal), Said());
        slice.StepItem(-1); Equal(slice.Item, 0);
        Check(!Said().Contains("press Down to see", StringComparison.Ordinal) && Said().Contains("press Shift+↑, then Down, to see which pieces cross the cut", StringComparison.Ordinal), Said());
        slice.StepItem(1); Check(Said().Contains("press Down to see", StringComparison.Ordinal), "the item that Shift+↑ picks asks");
    }

    // Whatever goes wrong in a read, it is one failed state with its reason, and no frame after it reads that answer again.
    private static void K2P7LiveAFailedReadFailsOnce()
    {
        foreach (Exception wrong in new Exception[] { new OverflowException("too large"), new IndexOutOfRangeException("no such row"), new ArgumentException("no argument"), new System.Text.Json.JsonException("no JSON") })
        {
            var reads = new LiveReads(); reads.Show(K2P7Digest, 2); var host = new K2P7Host { ReadFails = wrong }.Gives(K2P7Real("complete"));
            Check(reads.Follow(host) && reads.Now is { State: LiveState.Failed, Facts: null } && reads.Now.Why == "could not be read: " + wrong.Message, wrong.GetType().Name + " is no failed state");
            for (int frame = 0; frame < 5; frame++) Check(!reads.Follow(host), "it fails again"); Equal(host.Read, 1, "the frames that read it");
            // Another state is another question, and its answer stands.
            host.ReadFails = null; host.Gives(K2P7Real("complete", ("revision", 3))); reads.Show(K2P7Digest, 3); Check(reads.Follow(host) && reads.Now.Facts != null, "the next state is not read");
        }
        // A question that itself fails is not asked again at that state.
        var asks = new LiveReads(); asks.Show(K2P7Digest, 2); var broken = new K2P7Host { AskFails = new InvalidOperationException("no such call") }.Gives(K2P7Real("complete"));
        for (int frame = 0; frame < 5; frame++) asks.Follow(broken); Equal((broken.Asked, asks.Now.Why), (1, "could not be read: no such call"));
        broken.AskFails = null; asks.Show(K2P7Digest, 2); Check(!asks.Follow(broken), "the same state asks again"); asks.Show(K2P7Digest, 3); asks.Show(K2P7Digest, 2); Check(asks.Follow(broken) && asks.Now.Facts != null, "no other state asks");
        // Numbers that do not read leave the locks that the same answer names, so no turn's row outlives them.
        var (kept, locked) = K2P7Shown(); locked.Gives(K2P7Real("locked", ("observation.state_digest", new string('0', 64)))); Check(kept.Follow(locked), "nothing changed");
        Equal((kept.Now.State, kept.Now.Protection, kept.Locks), (LiveState.Failed, (ulong?)1, (ulong?)1), "the locks of an answer whose numbers do not read");
    }

    // Local's puzzle changes its size neither under a held pointer nor under a turn that is previewed there, and once afterwards.
    private static void K2P7LiveLocalKeepsItsSizeUnderAHand()
    {
        // Local at 1280 by 720: a drag begins with a closed list, and the cap that is named under it opens a section of 178 pixels.
        var height = new ViewPanes.SteadyHeight(); Equal((height.Next(355, 381, false), height.Waits), (355, false));
        Equal((height.Next(228, 381, true), height.Waits), (355, true), "the puzzle is resized under a hand"); Equal((height.Next(228, 381, true), height.Waits), (355, true));
        Equal((height.Next(228, 381, false), height.Waits), (228, false), "it does not follow afterwards");
        // A slot that has less room gives what it has, and gets it back.
        height.Next(355, 381, false); Equal((height.Next(200, 300, true), height.Next(228, 381, true)), (300, 355));
        // An opening that comes or goes under a hand was not drawn before, or is not drawn any more.
        Equal((height.Next(0, 381, true), height.Next(355, 381, true), height.Waits), (0, 355, false));
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        K2P4InOrder(frame, "the opening waits", "ViewPanes.OpeningHeight((int)Size.X, (int)Size.Y, frame.LocalOpen, need)", "steady.Next(wanted, (int)Size.Y, Held)", "if (steady.Waits && !Held) QueueSort();");
        Check(frame.Contains("private bool Held => Input.GetMouseButtonMask() != 0 || frame.LocalBusy();", StringComparison.Ordinal), "what holds it");
        Check(Repo(K2P4Shell + "ShellChrome.cs").Contains("frame.LocalBusy = () => ShellSlice.Previews || _liveSeats.Active;", StringComparison.Ordinal), "a previewed turn holds nothing");
        Check(Repo(K2P4Shell + "D02/ShellSlice.cs").Contains("public static bool Previews => (Model.InAir ?? Model.Barred) != null;", StringComparison.Ordinal), "what a preview is");
    }

    // A field that is not known is neither equal to a reference nor different from it.
    private sealed record K2P7Card(string Name, params CardField[] Fields) : ICardReader { public IReadOnlyList<CardField> Read(PinnedCard card) => Fields; }
    private static void K2P7LiveAnUnknownFieldIsNotDifferent()
    {
        PoseStyle style = K2P7Shown().Reads.Now.Facts!.Style; var cards = new PinnedCards(); cards.Track(4021); PinnedCard card = cards.Cards[0];
        CardField[] known = PinnedCards.Followed(4021, true, 57, 9).Concat(PinnedCards.Observed(style, 0)).ToArray(), waits = PinnedCards.Followed(4021, false, 57, 9).Concat(PinnedCards.Observed(null, null)).ToArray();
        cards.SetReference(new K2P7Card("Start", known)); var rows = cards.Rows(card, new K2P7Card("Now", waits));
        Check(rows.All(row => !row.Differs), "after a turn these differ: " + string.Join(", ", rows.Where(row => row.Differs).Select(row => row.Label)));
        cards.SetReference(new K2P7Card("Start", waits)); Check(cards.Rows(card, new K2P7Card("Now", known)).All(row => !row.Differs), "a reference that was not known differs");
        // What is known on both sides still differs.
        cards.SetReference(new K2P7Card("Start", known)); rows = cards.Rows(card, new K2P7Card("Now", PinnedCards.Followed(4021, true, 58, 9).Concat(PinnedCards.Observed(style, 1)).ToArray()));
        Equal(string.Join(" ", rows.Where(row => row.Differs).Select(row => row.Label)), "Cell Domain Height On lattice");
        Check(Repo(K2P4Shell + "D02/ShellCards.cs").Contains("}, slot.Value.Kind != NumeralKind.Pending)).ToList();", StringComparison.Ordinal), "a cap's number that is on its way is compared");
    }

    // The same words after a change of the theme take its colour.
    private static void K2P7LiveAHintFollowsTheTheme()
    {
        string line = Read("app/Chrome/Ui/ViewLine.cs");
        K2P4InOrder(line, "the kept hint", "if (line != null && words != null && line.TooltipText == plain)", "foreach (Label part in line.GetChildren().OfType<Label>()) part.AddThemeColorOverride(\"font_color\", colour);", "return;");
    }

    // Meeting caps that the build does not have, or has of another model, are said as a missing cap layout is.
    private static void K2P7LiveMissingMeetingCapsAreSaid()
    {
        CapMapModel caps = K2P7Shown().Reads.Now.Facts!.Caps; CapLayout layout = CapLayout.Read(Read("data/samples/jumble/cap-layout.json"));
        string Fact(int meeting) => CapFacts.Tier2(caps, layout, caps.Readout(57), meeting).Single(fact => fact.Label == "meeting caps").Fact;
        Equal((Fact(MeetingCaps.Count), Fact(0)), ("80", "not in this build"));
        Check(Read("app/Chrome/Ui/JumbleHost.cs").Contains("CapFacts.Tier2(map, layout, readout, meeting == null ? 0 : MeetingCaps.Count)", StringComparison.Ordinal), "Local's named cap counts caps that the build does not have");
        Check(Read("app/Chrome/Ui/JumbleSurface.cs").Contains("MeetingCaps.Words(Map.Meeting.Count)", StringComparison.Ordinal), "the cap map says 0 meeting caps");
    }

    // The finding of 25 December: a jumbled solve that was opened and closed asked whether to lose a layout that the solver
    // had not touched, since the entry had opened the cap map. In a solver's start the entry leaves the docks alone.
    private static void K2P7LiveTheProgramMovesNoDock()
    {
        var frame = new FrameModel(); frame.AddDockPanel(DockSide.Bottom, "problems"); frame.AddDockPanel(DockSide.Bottom, EntrySlot.CapMapPanel);
        var settings = new ChromeSettings(); _ = new DockSetting(settings, frame); var entry = new EntrySlot(settings);
        string? Open() => frame.Docks[DockSide.Bottom].Open;
        string kept = frame.Store();
        entry.Follow(D02On(2), false); Equal(frame.Store(), kept, "a jumbled solve that is opened has something to lose");
        Equal((settings.Get(EntrySlot.ContactClasses), settings.Get(EntrySlot.NeverHidden)), (EntrySlot.Armed, EntrySlot.Armed), "the rest of the entry");
        entry.Follow(JumbleState.Off(3), false); entry.Follow(D02On(4), false); entry.Follow(JumbleState.Off(5), false); Equal(frame.Store(), kept, "Jumble on and off has something to lose");
        // What the solver opens or closes stays as they left it.
        frame.ShowDock(DockSide.Bottom, EntrySlot.CapMapPanel); entry.Follow(D02On(6), false); entry.Follow(JumbleState.Off(7), false); Equal(Open(), EntrySlot.CapMapPanel, "the solver's cap map is closed");
        frame.ShowDock(DockSide.Bottom, "problems"); entry.Follow(D02On(8), false); Equal(Open(), "problems", "the solver's panel is replaced");
        // The entry preset's row opens it, and Jumble off leaves it open.
        entry.Revert(); entry.Apply(); Equal(Open(), EntrySlot.CapMapPanel, "the row opens the cap map"); entry.Follow(JumbleState.Off(9), false); Equal(Open(), EntrySlot.CapMapPanel, "Jumble off closes what the row opened");
        // A watched start keeps its entry.
        frame.ShowDock(DockSide.Bottom, null); entry.Follow(D02On(10)); Equal(Open(), EntrySlot.CapMapPanel, "a watched start"); entry.Follow(JumbleState.Off(11)); Equal(Open(), null, "a watched start's end");
        string host = Read("app/Chrome/Ui/JumbleHost.cs");
        Check(host.Contains("Entry.Follow(state, Samples);", StringComparison.Ordinal), "a solver's start moves the docks"); Check(host.Contains("new DockSetting(Settings, frame.Model);", StringComparison.Ordinal), "the dock's setting");
        Check(!host.Contains("ShowDock(", StringComparison.Ordinal), "the host moves a dock past the setting");
    }

    // With no cap named, Local says in one line what to do next. The rest is in that line's tooltip.
    private static void K2P7LiveWithNoCapNamedLocalHasOneLine()
    {
        string hint = CapNaming.HowTo("E"); var local = new LocalCap(); local.Follow(null, true);
        Equal(HintWords.Plain(local.Line(hint)!), "No cap is named. Open the cap map below, or pick a sticker and press E");
        local.Follow(57, true); Equal((local.Line(hint), local.Words(hint)), (null, null), "a cap is named"); local.Follow(null, true); Equal(HintWords.Plain(local.Line(hint)!), "No cap is named. Open the cap map below, or pick a sticker and press E");
        string host = Read("app/Chrome/Ui/JumbleHost.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs");
        Check(host.Contains("ViewLine.SetHint(view, \"JumbleLocalDefault\", LocalCap.Line(hint), frame.Tokens.C(\"text.dim\"), LocalTip());", StringComparison.Ordinal), "the line and its tooltip");
        Check(chrome.Contains("if (Jumble is { Samples: false } host) words = host.SliceWords(words);", StringComparison.Ordinal), "the cut slice's line stands with no cap named");
        // A section with nothing in it takes no height; one that could not be read says so.
        var live = new LocalAccordion(LocalAccordion.Live); Sequence(live.Shown, Array.Empty<string>()); live.SetCount("twist_check", 0, LocalAccordion.Unavailable); Sequence(live.Shown, new[] { "twist_check" });
        live.SetCount("twist_check", 1); live.SetCount("named_cap", 1, "C58"); Sequence(live.Shown, new[] { "named_cap", "twist_check" });
        Check(Read("app/Chrome/Ui/JumbleSurface.cs").Contains("sections.Visible = jumbleSections && Accordion.Shown.Any();", StringComparison.Ordinal), "an empty list keeps a gap");
        // The heights of the pictures at 1280 by 720 with the bottom dock closed: a view of 571, of which its status, gestures and
        // name take 128; Local's line takes 27, and Global's totals two rows of 20.
        Check(3 * ViewPanes.OpeningHeight(593, 571 - 128 - 27, true, 0) >= 2 * 571 && 3 * (571 - 128 - 2 * 20) >= 2 * 571, "the puzzle has less than two thirds of its view");
    }

    // The legend stands on Global alone, and only with something in it, or when the solver chose a mode.
    private static void K2P7LiveTheLegendStandsOnce()
    {
        PoseStyle style = K2P7Shown().Reads.Now.Facts!.Style; IReadOnlyList<TintLegendEntry> none = JumbleTint.Legend(TintMode.ContactClass, style, null), drawn = JumbleTint.Legend(TintMode.Height, style, null);
        Check(!JumbleTint.Drawn(TintMode.ContactClass, none) && JumbleTint.Drawn(TintMode.Height, drawn), "what is drawn");
        Check(!JumbleTint.Stands(TintMode.ContactClass, none, false, false, false), "a line stands with nothing to draw"); Check(JumbleTint.Stands(TintMode.Height, drawn, false, false, false), "what is drawn has no legend");
        Check(JumbleTint.Stands(TintMode.ContactClass, none, true, false, false), "a mode that the solver chose does not say why nothing is drawn");
        // While the next state's numbers are on their way the row stays, so that the view keeps its size; none comes then.
        Check(JumbleTint.Stands(TintMode.ContactClass, none, false, true, true) && !JumbleTint.Stands(TintMode.ContactClass, none, false, false, true), "the row while the numbers are on their way");
        Check(!JumbleTint.Stands(TintMode.ContactClass, none, false, true, false) && !JumbleTint.Stands(TintMode.None, none, true, true, true), "a row stays that nothing asks for");
        string legend = Read("app/Chrome/Ui/JumbleLegend.cs");
        K2P4InOrder(legend, "one view", "Samples ? new[] { frame.Global, frame.Local } : new[] { frame.Global }", "JumbleTint.Stands(Tint, TintLegend, Settings.Get(JumbleTint.ModeKey) != null, row != null, NoNumbers() != null)");
    }

    // "undefined" is a programmer's word: a solver's rows leave a field out while it has no value. The fields before it stay in
    // their places, and a number stands clear of its unit.
    private static void K2P7LiveNoValueIsUndefined()
    {
        GlobalTotals flat = GlobalTotals.Pending with { N = Numeral.Of(0), Above6 = Numeral.Of(0), Above6Max = Numeral.Undefined }, high = flat with { Above6 = Numeral.Of(3), Above6Max = Numeral.Of(8) };
        IReadOnlyList<ReadoutSlot> all = flat.Slots("seams", "above 6"), shown = ReadoutSlot.Known(all);
        Sequence(shown, all.Take(9)); Check(!ReadoutSlot.Line(shown).Contains("undefined", StringComparison.Ordinal), ReadoutSlot.Line(shown)); Equal(ReadoutSlot.Line(ReadoutSlot.Known(high.Slots("seams", "above 6"))).Split(" · ")[^1], "max 8");
        // While the next state's numbers are on their way a row has the fields that it had.
        IReadOnlyList<ReadoutSlot> waits = GlobalTotals.Pending.Slots("seams", "above 6"); Equal((ReadoutSlot.Known(waits, shown).Count, ReadoutSlot.Known(waits, all).Count, ReadoutSlot.Known(waits).Count), (9, 10, 10));
        var blocked = new CapReadout(57, Numeral.Undefined, Numeral.Undefined, Numeral.Undefined, Numeral.Undefined, Numeral.Undefined, Numeral.Of(3));
        Equal(ReadoutSlot.Line(ReadoutSlot.Known(blocked.Slots("seams"))), "cap C58 57 · u 3", "a blocked cap");
        string host = Read("app/Chrome/Ui/JumbleHost.cs");
        foreach (string row in new[] { "Shown(value.Slots(unit, above), totals)", "Shown(named.Slots(unit), cap)", "Samples ? slots : ReadoutSlot.Known(slots, before);" })
            Check(host.Contains(row, StringComparison.Ordinal), "a row of the solver's start: " + row);
        Check(Read("app/Chrome/Ui/JumbleReadouts.cs").Contains("word.CustomMinimumSize = new Vector2(Width(word, unit) + t.Px(\"space.1\"), 0);", StringComparison.Ordinal), "a number touches its unit");
    }
}
