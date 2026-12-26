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
        public int Asked, Read;

        public K2P7Host Gives(string answer, ulong? number = null) { (Says, Number) = (answer, number ?? Number + 1); return this; }
        public ulong? Ask(ulong known) { Asked++; return Refuses ? null : Number; }
        public string Answer() { Read++; return Says; }
        public int[]? Poses(ulong number) => number == Number ? Rows : null;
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
    private static void K2P7LiveWhatHasNoAnswerIsNotKnown()
    {
        var (reads, _) = K2P7Shown("pending");
        Equal((reads.Now.State, reads.Now.Facts, reads.Now.Why, reads.Now.Line, reads.Now.Protection), (LiveState.Pending, (LiveFacts?)null, LiveJumble.NotYet, (string?)null, (ulong?)0));
        Check(LiveJumble.Unknown.Why == LiveJumble.NotYet && LiveJumble.Unknown.Protection == null, "nothing asked yet looks like an answer");
        Equal(JumbleTint.Unavailable(TintMode.Height, false, reads.Now.Why), JumbleTint.Title(TintMode.Height) + " · not known yet at this state");
        Check(CutSlice.Bar(CapClass.Pending) == "no turn preview; whether pieces cross the cut is not known yet at this state", "an unknown cap is called blocked or free");
        var piece = new PieceInspection(4021, 17, 57, true, null) { Awaits = false, Observed = true, Why = reads.Now.Why };
        Equal(piece.Line, "piece 4021 · sticker 17 · cell C58 · domain and height not known yet at this state");
        Equal((piece with { Sample = ("d2", 4), Why = null }).Line, "piece 4021 · sticker 17 · cell C58 · domain d2 · height 4", "the solve's own numbers are called a sample's");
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

    // Never (4) and (5): a cap that is named, hovered or opened starts a search, or a frame waits for a read. One place asks,
    // once a frame, and it names no cap; the host's worker computes (its own tests hold that no call waits).
    private static void K2P7LiveTheWindowAsksOneQuestionAndNamesNoCap()
    {
        string shell = string.Concat(System.IO.Directory.GetFiles(System.IO.Path.Combine(Root, K2P4Shell), "*.cs", System.IO.SearchOption.AllDirectories)
            .Where(path => !path.Replace('\\', '/').Contains("/obj/", StringComparison.Ordinal) && !path.Replace('\\', '/').Contains("/.godot/", StringComparison.Ordinal)).Select(System.IO.File.ReadAllText));
        Equal(shell.Split("library.Observation(").Length - 1, 1, "the places that ask"); Equal(shell.Split("_exports[\"m6h_observation\"]").Length - 1, 1);
        Check(shell.Contains("_exports[\"m6h_observation\"])(host, None, known, &n);", StringComparison.Ordinal), "the question names a cap");
        Equal(shell.Split("D02.ShellJumble.Follow(host);").Length - 1, 1, "more than one question a frame");
        string surface = string.Concat(new[] { "JumbleHost", "JumbleLegend", "JumbleSurface", "CapMapControl", "CapPromptOverlay" }.Select(name => Read("app/Chrome/Ui/" + name + ".cs")));
        Check(!surface.Contains("Observation", StringComparison.Ordinal) && !surface.Contains("ILiveHost", StringComparison.Ordinal), "a control asks the host");
        // No sample answers for the covers, the repair list or the record of a named cap in a live solve, and nothing else does.
        string jumble = Repo(K2P4Shell + "D02/ShellJumble.cs");
        Check(jumble.Contains("private static bool Sampled(string path) => Watched && File.Exists(path);", StringComparison.Ordinal), "a live solve reads a sample's file");
        var reads = new LiveReads(); var idle = new K2P7Host().Gives(K2P7Real("complete")); reads.Follow(idle); Equal(idle.Asked, 0, "asked with no jumbled state on the screen");
    }

    // Never (6): the pieces that cross a turn's cut and the pieces off the lattice are taken for each other, or one of them for all.
    private static void K2P7LiveTwoRefusalsAreTwoSets()
    {
        // The turn: at a cap that pieces block, the release of the preview key asks for the whole set.
        var slice = new CutSlice(); Check(!slice.Press(65, null, CutSlice.Bar(CapClass.Blocked), asks: true) && slice.InAir == null && !slice.Ghost, "a blocked turn is shown in the air");
        NamedTwist asked = slice.Release()!; Equal((asked.Cap, asked.Item, slice.Barred), (65, 1, (NamedTwist?)null));
        var kept = new KeptChecks(new ReleaseRecord(), 65, 2); slice.Check(2, kept.Release(asked.Item), 0);
        Check(slice.Judge(65, 2, kept, turn => SliceAnswer.Read(K2P7No(65, "7,1000,9"), turn.Twist.Item)), "the verdict is not taken");
        string line = slice.Line(65, true, true, 0, CutSlice.Bar(CapClass.Blocked));
        Check(line.StartsWith("Cut slice at cap C66: blocked, so no turn preview · press Down to see which pieces cross the cut", StringComparison.Ordinal) && line.EndsWith("Twist 1 cannot turn: 3 pieces cross the cut.", StringComparison.Ordinal), line);
        Equal(slice.Crossing, "Pieces that cross the cut: " + string.Join(" ", new[] { 7, 1000, 9 }.Select(OrbitAtlas.Piece)));
        // No preview, but no piece in the way: a lock is the reason, and the release asks for nothing.
        Check(CutSlice.Bar(CapClass.AtFloor).Contains("a protected piece would move", StringComparison.Ordinal) && !CutSlice.Bar(CapClass.AtFloor).Contains("blocked", StringComparison.Ordinal), "a lock is called a crossing");
        slice.Press(65, null, CutSlice.Bar(CapClass.AtFloor)); Equal(slice.Release(), (NamedTwist?)null, "a turn that no piece blocks is asked for");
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
        foreach (string read in new[] { "return Live.Facts?.Totals ?? GlobalTotals.Pending;", "return Live.Facts?.Caps ?? CapMapModel.Pending();", "return Live.Facts?.Style;", "return Live.Facts?.Contact;", "return Live.Facts is { } facts ? (facts.Poses, Live.Digest) : null;" })
            Check(jumble.Contains(read, StringComparison.Ordinal), read);
        // What was known goes before the window says that the next state is on the screen, in each of the three ways there.
        K2P4InOrder(jumble, "a state that is bound", "JumbleState next = JumbleFeed.Read(digests, revision);", "Shows(next.Mode ? StateDigest : null, revision);", "Feed.Adopt(next);");
        K2P4InOrder(jumble, "a state that is not known", "Shows(null, revision);", "Feed.Adopt(Feed.State with { LatticeFlag = false, Revision = revision });");
        K2P4InOrder(jumble, "another solve", "Exit.Drop();", "Shows(null, 0);");
        Check(host.Contains("CapReadout? readout = cap is int c ? map.Readout(c) : null;", StringComparison.Ordinal) && slice.Contains("CutSlice.Bar(ShellJumble.Known(cap.Value, ShellTurn.RowRevision))", StringComparison.Ordinal), "the named cap or the slice has another source");
        Check(host.Contains("if (!samples) CapMap.Why = () => Source.State.Mode ? NotKnown() : \"Jumble is off\";", StringComparison.Ordinal), "a map without facts says that the build has no layout");
        Check(Repo(K2P4Shell + "ShellAdapters.cs").Contains("Filters, Observation }", StringComparison.Ordinal), "nobody follows the host's answers");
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
        string hint = CapNaming.HowTo("E"); Equal(HintWords.Plain(hint), "Click a cap on the cap map, or pick a sticker and press E");
        Sequence(HintWords.Parts(hint), new[] { ("Click a cap on the cap map,", false), ("or pick a sticker and press", false), ("E", true) });
        var local = new LocalCap(); local.Follow(null, true); string words = HintWords.Plain(local.Words(hint)!);
        Equal(words, "Local shows cap C1 by default; no cap is named. Click a cap on the cap map, or pick a sticker and press E");
        foreach (string said in new[] { words, CapNaming.Refusal(57, true, 57)! }) Check(!said.Contains("jumble.", StringComparison.Ordinal), "a row's code is on the screen: " + said);
        var names = new Dictionary<string, string> { ["twist_check"] = "Twist check", ["named_cap"] = "Named cap" }; var live = new LocalAccordion(LocalAccordion.Live);
        Equal(live.Header("twist_check", names), "Twist check · none yet"); live.SetCount("twist_check", 2); Equal(live.Header("twist_check", names), "Twist check · 2");
        Equal(new LocalAccordion().Header("twist_check", names), "Twist check · 0", "a watched start's words"); live.SetCount("named_cap", 1, "C58"); Equal(live.Header("named_cap", names), "Named cap · C58"); Sequence(live.Shown, LocalAccordion.Live);
    }
}
