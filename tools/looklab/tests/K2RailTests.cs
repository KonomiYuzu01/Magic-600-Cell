using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 gap package 5: the orbit rail of the open solve. Each "never" of its brief has its test here. K2RailHost answers as the
// layer does (roles.rs, layer.rs plan_orbits): what it counts is the host's recorded answer, and a test changes fields that
// it has. Program.cs registers this list once.
internal static partial class Program
{
    // A name of 12 px: in cells of 15 each stands; in cells of 7 every second one, none touches another, and the working
    // cell's is among them wherever it lies.
    private static void K2RailANarrowRailWritesWholeNames()
    {
        const float Name = 12;
        Check(Enumerable.Range(0, OrbitAtlas.Count).All(i => RailTicks.Named(i, 3, Name, 15)), "a wide rail names each cell");
        for (float step = 2; step < 15; step += 0.5f)
            for (int working = -1; working < OrbitAtlas.Count; working++)
            {
                int[] named = Enumerable.Range(0, OrbitAtlas.Count).Where(i => RailTicks.Named(i, working < 0 ? null : working, Name, step)).ToArray();
                Check(working < 0 || named.Contains(working), $"the working cell {working} is named at {step}");
                Check(named.Zip(named.Skip(1)).All(two => (two.Second - two.First) * step >= Name), $"names touch at {step}, working {working}");
                Check(named.Length > 0, "some name stands");
            }
    }

    private static IEnumerable<(string Name, Action Run)> K2RailTests() => new (string, Action)[]
    {
        (nameof(K2RailTheHostsOwnAnswerIsWhatACellSays), K2RailTheHostsOwnAnswerIsWhatACellSays),
        (nameof(K2RailNothingOfAnotherStateLooksLikeNow), K2RailNothingOfAnotherStateLooksLikeNow),
        (nameof(K2RailNotKnownIsNotZero), K2RailNotKnownIsNotZero),
        (nameof(K2RailTheRailSuggestsNothing), K2RailTheRailSuggestsNothing),
        (nameof(K2RailAPressSwitchesAndAsksOnlyForWhatGoes), K2RailAPressSwitchesAndAsksOnlyForWhatGoes),
        (nameof(K2RailALockIsAskedForAndKeepsTheOthers), K2RailALockIsAskedForAndKeepsTheOthers),
        (nameof(K2RailStayChangesNothing), K2RailStayChangesNothing),
        (nameof(K2RailAQuestionGoesWithItsState), K2RailAQuestionGoesWithItsState),
        (nameof(K2RailFinishedIsSaidFromTheExactAnswer), K2RailFinishedIsSaidFromTheExactAnswer),
        (nameof(K2RailAnOrbitThatTheHostToldOfIsSaid), K2RailAnOrbitThatTheHostToldOfIsSaid),
        (nameof(K2RailAPressReadsAsAFrameDoes), K2RailAPressReadsAsAFrameDoes),
        (nameof(K2RailWithJumbleOnOnlyItsLocksWork), K2RailWithJumbleOnOnlyItsLocksWork),
        (nameof(K2RailWithoutASolveItsRowsAreOff), K2RailWithoutASolveItsRowsAreOff),
        (nameof(K2RailItReadsOnceForAState), K2RailItReadsOnceForAState),
        (nameof(K2RailTheSampleIsAsItWas), K2RailTheSampleIsAsItWas),
        (nameof(K2RailItsWordsAreFew), K2RailItsWordsAreFew),
        (nameof(K2RailTheWindowKeepsToTheRules), K2RailTheWindowKeepsToTheRules),
        (nameof(K2RailANarrowRailWritesWholeNames), K2RailANarrowRailWritesWholeNames),
    };

    private static JsonNode K2RailRecorded() => JsonNode.Parse(Repo("renderer/bridge/host/tests/data/solve-readings.json"))!["cases"]!.AsArray().Single(one => (string)one!["name"]! == "completion")!["answer"]!.DeepClone();

    // The host and the layer behind it, as far as the rail sees them.
    private sealed class K2RailHost : IRailHost
    {
        public readonly JsonNode Counts = K2RailRecorded()["value"]!;
        public readonly SortedSet<int> Locked = new() { 2, 30 };
        public int? Orbit = 33, Target = 431, A = 115, B = 237, NextOrbit;
        public string Opening = "o1", Mode = "jumble_off";
        public int State, Workspace, Protection, Reads;
        public string? Busy, Fails;
        public Action? OnPrepare, Meanwhile;
        public SolveRail Rail = null!;
        public readonly List<string> Sent = new(), Said = new(), Asked = new();

        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = Protection, ["digest"] = "d" + State };
        public SolveMoment Moment => SolveMoment.Of(Opening, Revision.ToJsonString())!;
        public CommandReceipt Receipt(CommandOutcome outcome = CommandOutcome.Committed, string? message = null) => new K2MacHost().Receipt(outcome, message) with { Moment = Moment };

        // Something else changed the solve: a turn, a press elsewhere, an undo.
        public void Change(Action? change = null) { if (change == null) State++; else { change(); Workspace++; } Rail.Take(Receipt()); }
        public void Home(int orbit, int home)
        {
            JsonNode row = Counts["facts"]!["orbits"]![orbit]!; int pieces = (int)row["pieces"]!;
            (row["home"], row["moved"], row["turned"], row["solved"]) = (home, pieces - home, 0, home == pieces); State++;
        }

        public string? Prepare() { Action? now = OnPrepare; OnPrepare = null; now?.Invoke(); return Busy; }
        public void Say(string row, string why) => Said.Add(row + ": " + why);

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Reads++; JsonNode asked = JsonNode.Parse(request.Json)!; string read = (string)asked["read"]!; Asked.Add(read);
            Action? now = Meanwhile; Meanwhile = null; now?.Invoke();
            if (Fails != null) return request.Failed(Fails);
            static JsonNode? Role(int? at) => at is { } place ? new JsonObject { ["position"] = place, ["occupant"] = place } : null;
            JsonNode value = read == "solve.completion" ? Counts.DeepClone() : new JsonObject
            {
                ["orbit"] = Orbit, ["target"] = Target is { } target ? new JsonObject { ["position"] = target, ["occupant"] = target, ["wanted"] = 364, ["wanted_at"] = 364, ["current"] = true } : null,
                ["buffers"] = new JsonObject { ["a"] = Role(A), ["b"] = Role(B) }, ["certified"] = new JsonArray(2712, 175618, 35778), ["locked"] = JsonSerializer.SerializeToNode(Locked), ["policy"] = "net",
                ["next"] = NextOrbit is { } next ? new JsonObject { ["position"] = 1, ["orbit"] = next } : null,
            };
            return request.Read(new JsonObject { ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision,
                ["reading"] = new JsonObject(), ["refused"] = null, ["value"] = value }.ToJsonString(), present);
        }

        public SentCall Send(string row, string args, bool confirms)
        {
            Sent.Add(row + " " + args + (confirms ? " confirmed" : "")); JsonNode given = JsonNode.Parse(args)!; string? refused = null;
            Check(confirms == (given["confirm"] != null), "a confirmation goes without the solver's second press");
            if (row == "orbit.switch")
            {
                if (Orbit == (int)given["orbit"]!) refused = OrbitAtlas.Name(Orbit.Value) + " is the working orbit already"; else (Orbit, Target, A, B) = ((int)given["orbit"]!, null, null, null);
            }
            else if (row == "protection.orbit.unlock") { if (Locked.Remove((int)given["orbit"]!)) Protection++; else refused = OrbitAtlas.Name((int)given["orbit"]!) + " is not locked"; }
            else
            {
                int[] list = given["orbits"]!.AsArray().Select(one => (int)one!).ToArray();
                if (Locked.Except(list).Any()) refused = "releasing a protected orbit needs confirmation"; else { Locked.UnionWith(list); Protection++; }
            }
            if (refused == null) Workspace++;
            CommandReceipt receipt = Receipt(refused == null ? CommandOutcome.Committed : CommandOutcome.Refused, refused) with { Row = row }; Rail.Take(receipt);
            return new SentCall(SentState.Ended) { Receipt = receipt };
        }
    }

    private static void K2RailFrames(K2RailHost host, int frames = 4) { for (int i = 0; i < frames; i++) host.Rail.Step(seen: true, waits: false); }
    private static K2RailHost K2RailOpen(Action<K2RailHost>? change = null)
    {
        var host = new K2RailHost(); change?.Invoke(host); host.Rail = new SolveRail(Atlas, host); host.Rail.Take(host.Receipt()); K2RailFrames(host);
        return host;
    }
    private static RailCell K2RailCell(K2RailHost host, int orbit) => host.Rail.Cells(false).Single(cell => cell.Orbit == orbit);
    private static bool K2RailBlank(K2RailHost host) => host.Rail.Cells(false).All(cell => cell is { Level: null, Solved: false, Lock: OrbitLock.None, Working: false, Next: false });

    // The host's recorded answer, unchanged: every cell has its numbers, and a finished mark only where all pieces are home.
    private static void K2RailTheHostsOwnAnswerIsWhatACellSays()
    {
        JsonNode recorded = K2RailRecorded(); var request = new SolveRequest<SolveCounts>(recorded["request"]!.ToJsonString(), SolveRailRequests.Counts.Value);
        SolveMoment of = SolveMoment.Of("o1", recorded["revision"]!.ToJsonString())!;
        var told = request.Read(recorded.ToJsonString(), of) as SolveTold<SolveCounts>; Check(told != null, "the host's own answer does not read");
        JsonArray rows = recorded["value"]!["facts"]!["orbits"]!.AsArray(); Equal(told!.Value.Orbits!.Count, 35);
        K2RailHost host = K2RailOpen();
        foreach (JsonNode? row in rows)
        {
            int orbit = (int)row!["orbit"]!, home = (int)row["home"]!, pieces = (int)row["pieces"]!; RailCell cell = K2RailCell(host, orbit); OrbitCount count = told.Value.Orbits[orbit];
            Equal((count.Home, count.Pieces, count.Solved), (home, pieces, home == pieces)); Equal(pieces, Atlas.Orbits[orbit].Pieces, "the atlas has another orbit");
            Equal((cell.Level, cell.Solved), ((double?)(pieces - home) / pieces, home == pieces), cell.Id); Check(host.Rail.Tip(orbit, false)!.Contains(home == pieces ? "finished" : $"{home:N0} of {pieces:N0} home", StringComparison.Ordinal), host.Rail.Tip(orbit, false)!);
        }
        Check(rows.Any(row => (int)row!["home"]! < (int)row["pieces"]!), "the recorded solve is finished, so this proves nothing");
        Sequence(host.Rail.Cells(false).Where(cell => cell.Working).Select(cell => cell.Orbit), new[] { 33 }); Sequence(host.Rail.Cells(true).Where(cell => cell.Lock == OrbitLock.Whole).Select(cell => cell.Orbit), new[] { 2, 30 });
        // The roles as the host's own test writes them down (renderer/bridge/host/tests/roles.rs).
        string rust = Repo("renderer/bridge/host/tests/roles.rs"); foreach (string field in new[] { "\"orbit\"", "\"target\"", "\"buffers", "\"locked\"" }) Check(rust.Contains(field, StringComparison.Ordinal), "the host's roles have no " + field);
        // An answer that contradicts itself is none.
        foreach (Action<JsonNode> wrong in new Action<JsonNode>[] { one => one["home"] = 1201, one => one["solved"] = true, one => one["orbit"] = 1, one => one["pieces"] = 1199, one => one.AsObject().Remove("home") })
        {
            JsonNode bad = K2RailRecorded(); wrong(bad["value"]!["facts"]!["orbits"]![0]!); Equal((request.Read(bad.ToJsonString(), of) as SolveUntold<SolveCounts>)?.Reason.Code, SolveRequests.Unread);
        }
    }

    // Never 1: a number, a lock or a finished mark of another solve or of an older revision as if it were now.
    private static void K2RailNothingOfAnotherStateLooksLikeNow()
    {
        K2RailHost host = K2RailOpen(); Check(!host.Rail.Earlier && host.Rail.Note == null, "a rail that is as of now says something else"); string before = host.Rail.Tip(1, false)!;
        host.Home(1, 5); host.Rail.Take(host.Receipt()); Check(host.Rail.Earlier && host.Rail.Note == SolveRail.EarlierState, "the numbers of the state before look like now"); Equal(host.Rail.Tip(1, false)!.Split('\n')[0], before.Split('\n')[0] + " · " + SolveRail.EarlierState);
        K2RailFrames(host); Check(!host.Rail.Earlier && host.Rail.Tip(1, false)!.StartsWith("O01 · 5 of ", StringComparison.Ordinal), host.Rail.Tip(1, false)!);
        // Another solve is open: nothing of the one before, not even as an earlier state.
        host.Opening = "o2"; host.Rail.Take(host.Receipt()); Check(K2RailBlank(host) && !host.Rail.Earlier && host.Rail.Note == SolveRail.NotRead, "another solve's rail shows the one before"); K2RailFrames(host); Check(!K2RailBlank(host), "the new solve's rail stays empty");
        // A solve opens under the reading: its answer is not taken.
        host.Meanwhile = () => { host.Opening = "o3"; host.Rail.Take(host.Receipt()); }; host.Change(); host.Rail.Step(true, false); Check(K2RailBlank(host), "an answer of the earlier solve is shown");
        // No solve, or a receipt that does not say where the solve stands: nothing.
        K2RailFrames(host); host.Rail.Close(); Check(K2RailBlank(host), "a closed solve is still shown"); host = K2RailOpen(); host.Rail.Take(host.Receipt() with { Moment = null }); Check(K2RailBlank(host) && host.Rail.Note == SessionFeed.Unreadable, "" + host.Rail.Note);
    }

    // Never 1: what is not known looks like zero.
    private static void K2RailNotKnownIsNotZero()
    {
        K2RailHost host = K2RailOpen(one => { one.Home(4, 0); one.Home(6, (int)one.Counts["facts"]!["orbits"]![6]!["pieces"]!); });
        Equal((K2RailCell(host, 4).Level, K2RailCell(host, 4).Status), ((double?)1, "open")); Equal((K2RailCell(host, 6).Level, K2RailCell(host, 6).Status, K2RailCell(host, 6).Solved), ((double?)0, "solved", true));
        // The host does not know its counts: the locks and the working orbit stand, and no number does.
        host.Counts["facts"] = null; host.Change(); K2RailFrames(host); Equal(host.Rail.Note, SolveRail.NotKnown); Check(host.Rail.Cells(false).All(cell => cell.Level == null && !cell.Solved && cell.Status == "unknown_frame"), "an unknown count is drawn as a number"); Check(K2RailCell(host, 33).Working && K2RailCell(host, 30).Lock == OrbitLock.Whole, "the roles went too");
        Check(host.Rail.Tip(4, false)!.StartsWith("O04 · " + SolveRail.NotKnown, StringComparison.Ordinal) && !host.Rail.Tip(4, false)!.Contains("home", StringComparison.Ordinal), host.Rail.Tip(4, false)!);
        // The reading fails: no mark at all, and the rail says why.
        host = K2RailOpen(one => one.Fails = "the disk is gone"); Check(K2RailBlank(host) && host.Rail.Note == "the disk is gone", "" + host.Rail.Note); Check(host.Rail.Tip(2, false)!.Contains("the disk is gone", StringComparison.Ordinal), host.Rail.Tip(2, false)!);
    }

    // Never 2: another order by state, a stressed first orbit, a movement toward one, a next orbit.
    private static void K2RailTheRailSuggestsNothing()
    {
        K2RailHost host = K2RailOpen(); int[] stage = host.Rail.Cells(false).Select(cell => cell.Orbit).ToArray(); Sequence(stage, Atlas.StageOrder);
        foreach (int orbit in new[] { 0, 7, 33 })
        {
            host.Home(orbit, Atlas.Orbits[orbit].Pieces); host.Rail.Take(host.Receipt()); K2RailFrames(host);
            Sequence(host.Rail.Cells(false).Select(cell => cell.Orbit), stage, "the state moved a cell"); Sequence(host.Rail.Cells(true).Select(cell => cell.Orbit), Enumerable.Range(0, 35)); Check(host.Rail.Cells(false).All(cell => !cell.Next), "a cell is marked as the next one");
        }
        // Two unfinished orbits differ in their own numbers alone.
        Check(host.Rail.Cells(false).Where(cell => !cell.Solved).All(cell => cell.Status == "open"), "an unfinished orbit has a mark of its own");
        string words = Repo("tools/looklab/app/Chrome/Model/SolveRail.cs"); Check(!Regex.IsMatch(words, "OrderBy|MinBy|MaxBy|Next = true|\"[^\"\\n]*\\b([Nn]ext orbit|[Tt]ry|[Ss]uggest|[Bb]est)"), "the model ranks or advises");
        Equal(host.Sent.Count, 0, "the rail pressed something by itself");
    }

    // The press on a cell, and never 3 for a switch: a question where something goes, in the host's words, and none else.
    private static void K2RailAPressSwitchesAndAsksOnlyForWhatGoes()
    {
        K2RailHost host = K2RailOpen(); Equal(host.Rail.Press(7), RailPress.Done); Equal(host.Sent.Count, 0, "it switched without the question");
        Equal(host.Rail.Question!.Words, "Switch to O07? Let go: the Target, buffer A and buffer B. Undo brings them back."); Equal((host.Rail.Question.Orbit, host.Rail.Question.Yes, host.Rail.Question.No), (7, "Switch", "Stay"));
        host.Rail.Answer(true); Sequence(host.Sent, new[] { """orbit.switch {"orbit":7}""" }); Equal(host.Rail.Question, null); K2RailFrames(host); Check(K2RailCell(host, 7).Working && !K2RailCell(host, 33).Working, "the rail works elsewhere");
        // Without roles there is no question.
        host.Rail.Press(9); Equal((host.Rail.Question, host.Sent[^1]), ((RailQuestion?)null, """orbit.switch {"orbit":9}"""));
        // The words are the host's own (filters.rs, let_go), of one and of two.
        host.Change(() => host.B = 5); host.Rail.Press(1); Equal(host.Rail.Question!.Words, "Switch to O01? Let go: buffer B. Undo brings it back."); host.Change(() => host.Target = 5); host.Rail.Press(1); Equal(host.Rail.Question!.Words, "Switch to O01? Let go: the Target and buffer B. Undo brings them back.");
        string filters = Repo("renderer/bridge/host/src/filters.rs"); foreach (string word in new[] { "\"the Target\"", "\"buffer A\"", "\"buffer B\"", "Let go: ", "Undo brings it back.", "Undo brings them back." }) Check(filters.Contains(word, StringComparison.Ordinal), "the host does not say " + word);
        // The orbit that is worked on already sends nothing: its cell is what may open.
        int sent = host.Sent.Count; Equal(host.Rail.Press(9), RailPress.Open); Equal((host.Sent.Count, host.Rail.Question), (sent, (RailQuestion?)null));
        // What the roles were when the cell was drawn does not decide: a press reads them again first.
        host = K2RailOpen(one => (one.Target, one.A, one.B) = (null, null, null)); host.OnPrepare = () => host.Change(() => host.A = 7); host.Rail.Press(1); Equal((host.Sent.Count, host.Rail.Question?.Words), (0, "Switch to O01? Let go: buffer A. Undo brings it back."));
        // Not read is not "nothing is let go".
        host = K2RailOpen(one => one.Fails = "the disk is gone"); host.Rail.Press(1); Equal((host.Sent.Count, host.Said.Single()), (0, "orbit.switch: the disk is gone"));
        host = K2RailOpen(); host.Busy = "a turn has no answer yet"; host.Rail.Press(1); Equal((host.Sent.Count, host.Rail.Question, host.Said.Single()), (0, (RailQuestion?)null, "orbit.switch: a turn has no answer yet"));
    }

    // Never 3: another orbit than the one under the press, a lock that another press has just set, or either without the question.
    private static void K2RailALockIsAskedForAndKeepsTheOthers()
    {
        K2RailHost host = K2RailOpen();
        foreach (int orbit in Enumerable.Range(0, 35))
        {
            // P5.24: closing holds more and asks nothing, and only opening asks.
            if (!host.Locked.Contains(orbit)) { K2RailHost closed = K2RailOpen(); closed.Rail.Lock(orbit); Equal((closed.Sent.Count, closed.Rail.Question), (1, (RailQuestion?)null), "closing asks"); continue; }
            host.Rail.Lock(orbit); Equal(host.Sent.Count, 0, "a lock opened without the question"); RailQuestion asked = host.Rail.Question!;
            Equal((asked.Orbit, asked.Yes, asked.Words), (orbit, "Unlock", $"Unlock {OrbitAtlas.Name(orbit)}? Commits can move it again.")); host.Rail.Answer(false);
        }
        host.Rail.Lock(7); Sequence(host.Sent, new[] { """protection.orbit.set {"orbits":[2,7,30]}""" }, "the list is not the host's and this orbit"); K2RailFrames(host); Equal(K2RailCell(host, 7).Lock, OrbitLock.Whole);
        host.Rail.Lock(30); host.Rail.Answer(true); Equal(host.Sent[^1], """protection.orbit.unlock {"orbit":30,"confirm":true} confirmed"""); Sequence(host.Locked, new[] { 2, 7 });
        // Another press locks O11 between the question and its answer: nothing goes, and O11 stays locked.
        K2RailFrames(host); host.Rail.Lock(2); int sent = host.Sent.Count; host.OnPrepare = () => { host.Locked.Add(11); host.Protection++; host.Rail.Take(host.Receipt()); };
        host.Rail.Answer(true); Equal((host.Sent.Count, host.Rail.Question), (sent, (RailQuestion?)null)); Check(host.Locked.Contains(11) && host.Locked.Contains(2), "a lock went"); Equal(host.Said[^1], "protection.orbit.unlock: " + SolveRail.Moved);
        // The list of a lock never says "confirm", so the layer itself refuses one that would open another orbit.
        K2RailFrames(host); host.Rail.Lock(9); host.Rail.Answer(true); Sequence(host.Locked, new[] { 2, 7, 9, 11 }); Check(host.Sent.Where(one => one.StartsWith("protection.orbit.set", StringComparison.Ordinal)).All(one => !one.Contains("confirm", StringComparison.Ordinal)), "a lock may open another");
        // The same orbit was locked meanwhile: the question that opens is about what is there.
        K2RailFrames(host); host.OnPrepare = () => { host.Locked.Add(12); host.Protection++; host.Rail.Take(host.Receipt()); }; host.Rail.Lock(12); Equal(host.Rail.Question!.Yes, "Unlock");
        // The typed row says which of the two it wants, and what stands already is a refusal.
        host.Rail.Answer(false); host.Rail.Lock(2, true); Equal((host.Rail.Question, host.Said[^1]), ((RailQuestion?)null, "protection.orbit.set: O02 is already locked")); host.Rail.Lock(1, false); Equal((host.Rail.Question, host.Said[^1]), ((RailQuestion?)null, "protection.orbit.unlock: O01 is not locked"));
    }

    // Never 4: "stay" and Escape change something.
    private static void K2RailStayChangesNothing()
    {
        K2RailHost host = K2RailOpen(); int told = 0; string cells = string.Join("|", host.Rail.Cells(false)); host.Rail.Changed += () => told++;
        foreach (Action ask in new Action[] { () => host.Rail.Press(7), () => host.Rail.Lock(2), () => host.Rail.Lock(30) })
        {
            ask(); Check(host.Rail.Question != null, "no question"); int reads = host.Reads; Equal(host.Rail.Answer(false), null); Equal((host.Rail.Question, host.Reads), ((RailQuestion?)null, reads));
        }
        Equal((host.Sent.Count, host.Said.Count, string.Join("|", host.Rail.Cells(false))), (0, 0, cells)); Check(told >= 6, "the rail is not drawn anew");
        host.Rail.Answer(true); host.Rail.Answer(false); Equal(host.Sent.Count, 0, "an answer without a question acts");
        // The drawing sends Escape there, and gives the keyboard back.
        string rail = Read("app/Chrome/Ui/OrbitRail.cs"); Check(rail.Contains("Keycode: Key.Escape }) { button.AcceptEvent(); Decline(); }", StringComparison.Ordinal) && rail.Contains("private void Decline() { source.Answer(false); Refresh(); }", StringComparison.Ordinal), "Escape does not decline");
    }

    // Never 4: a question that outlives its solve or its state, and acts there.
    private static void K2RailAQuestionGoesWithItsState()
    {
        foreach (Action<K2RailHost> ask in new Action<K2RailHost>[] { one => one.Rail.Press(7), one => one.Rail.Lock(2), one => one.Rail.Lock(30) })
        {
            K2RailHost host = K2RailOpen(); ask(host); host.Opening = "o2"; host.Rail.Take(host.Receipt()); Equal(host.Rail.Question, null, "the question stands in another solve"); host.Rail.Answer(true); Equal(host.Sent.Count, 0);
            host = K2RailOpen(); ask(host); host.Change(); Equal(host.Rail.Question, null, "the question stands after a turn");
            host = K2RailOpen(); ask(host); host.Mode = "jumble_on"; host.Change(); Equal(host.Rail.Question, null, "the question stands with Jumble on");
            host = K2RailOpen(); ask(host); host.Rail.Close(); Equal(host.Rail.Question, null, "the question outlives the solve");
            // The solve changes under the answer: a key on its way opened another one.
            host = K2RailOpen(); ask(host); host.OnPrepare = () => { host.Opening = "o2"; host.Rail.Take(host.Receipt()); }; host.Rail.Answer(true); Equal(host.Sent.Count, 0, "the answer went to another solve"); Check(host.Said.Single().EndsWith(": " + SessionRows.OtherSession, StringComparison.Ordinal), host.Said.Single());
            // A receipt that changed nothing leaves it.
            host = K2RailOpen(); ask(host); host.Rail.Take(host.Receipt(CommandOutcome.Refused, "no")); Check(host.Rail.Question != null, "a refusal elsewhere took the question away");
        }
        // A press that was meant for the solve before does not ask in the new one.
        K2RailHost late = K2RailOpen(); late.OnPrepare = () => { late.Opening = "o2"; late.Rail.Take(late.Receipt()); }; late.Rail.Press(7); Equal((late.Rail.Question, late.Sent.Count), ((RailQuestion?)null, 0));
        late = K2RailOpen(one => (one.Target, one.A, one.B) = (null, null, null)); late.Change(); late.Meanwhile = () => { late.Opening = "o2"; late.Rail.Take(late.Receipt()); }; late.Rail.Press(7); Equal(late.Sent.Count, 0, "the press went to a solve that opened under its reading");
    }

    // Never 5: finished from a rounded number, or before the exact answer.
    private static void K2RailFinishedIsSaidFromTheExactAnswer()
    {
        int all = Atlas.Orbits[33].Pieces; K2RailHost host = K2RailOpen(one => one.Home(33, all - 1)); Equal((host.Rail.Finished, K2RailCell(host, 33).Solved), ((int?)null, false)); Check(!host.Rail.Tip(33, false)!.Contains("finished", StringComparison.Ordinal), "one piece short reads as finished");
        host.Home(33, all); host.Rail.Take(host.Receipt()); Equal((host.Rail.Finished, K2RailCell(host, 33).Solved), ((int?)null, false), "it is said before the answer"); K2RailFrames(host); Equal((host.Rail.Finished, K2RailCell(host, 33).Solved), ((int?)33, true));
        Equal(host.Sent.Count, 0, "it locks by itself"); Equal(host.Rail.FinishedWords, "O33 is finished");
        // What moves no piece leaves it.
        host.Change(() => host.A = 5); Equal(host.Rail.Finished, null); K2RailFrames(host); Equal(host.Rail.Finished, 33, "a change of the roles takes the line away");
        // Its button closes the lock as the one on the cell does; the locked orbit needs no button.
        host.Rail.Lock(33); Equal(host.Rail.Question, null); K2RailFrames(host); Equal((host.Rail.Finished, K2RailCell(host, 33).Lock), ((int?)null, OrbitLock.Whole));
        // Taken back, it is not finished; done again, it is.
        host = K2RailOpen(one => one.Home(33, all - 1)); host.Home(33, all); host.Rail.Take(host.Receipt()); K2RailFrames(host); host.Home(33, all - 1); host.Rail.Take(host.Receipt()); Equal(host.Rail.Finished, null, "the line outlives its state"); K2RailFrames(host); Equal(host.Rail.Finished, null);
        host.Home(33, all); host.Rail.Take(host.Receipt()); K2RailFrames(host); Equal(host.Rail.Finished, 33);
        // An orbit that was finished before, another orbit, and another solve say nothing.
        Equal(K2RailOpen(one => one.Home(33, all)).Rail.Finished, null, "an old solve is announced"); host = K2RailOpen(one => { one.Home(33, all - 1); one.Home(7, Atlas.Orbits[7].Pieces); }); host.Change(() => host.Orbit = 7); K2RailFrames(host); Equal(host.Rail.Finished, null, "a switch to a finished orbit is announced");
        host.Home(9, Atlas.Orbits[9].Pieces); host.Rail.Take(host.Receipt()); K2RailFrames(host); Equal(host.Rail.Finished, null, "an orbit that is not worked on is announced");
        host = K2RailOpen(one => one.Home(33, all - 1)); host.Home(33, all); host.Opening = "o2"; host.Rail.Take(host.Receipt()); K2RailFrames(host); Equal(host.Rail.Finished, null, "another solve's number made it finished");
    }

    // D-098: a press that comes before the next frame reads the roles itself. What follows from them is the same as in a frame: the
    // orbit that is worked on now is the one that can become finished, a locked one is not said, and the rail is drawn anew.
    private static void K2RailAPressReadsAsAFrameDoes()
    {
        int own = Atlas.Orbits[33].Pieces, seven = Atlas.Orbits[7].Pieces;
        K2RailHost host = K2RailOpen(one => one.Home(33, own - 1)); host.Change(() => host.Orbit = 7); int drawn = 0; host.Rail.Changed += () => drawn++;
        host.Rail.Lock(2); Check(!host.Rail.Due && drawn > 1, "the press reads and draws nothing"); host.Rail.Answer(false); K2RailFrames(host);
        host.Home(7, seven); host.Rail.Take(host.Receipt()); K2RailFrames(host); Equal(host.Rail.Finished, 7, "the orbit that was finished after the press is missed");
        host = K2RailOpen(one => one.Home(33, own - 1)); host.Home(33, own); host.Rail.Take(host.Receipt()); K2RailFrames(host); Equal(host.Rail.Finished, 33);
        host.Change(() => host.Locked.Add(33)); host.Rail.Lock(9); host.Rail.Answer(false); K2RailFrames(host); Equal(host.Rail.Finished, null, "a locked orbit is still said to be finished");
    }

    // Never 5, for an orbit that is not worked on, or that was finished while nobody saw the rail. The host tells of it by the commit
    // (SolveEvents, orbit.finished); the line stands by the exact counts, and nothing is locked without the solver.
    private static void K2RailAnOrbitThatTheHostToldOfIsSaid()
    {
        int nine = Atlas.Orbits[9].Pieces, seven = Atlas.Orbits[7].Pieces, own = Atlas.Orbits[33].Pieces; K2RailHost host = null!;
        void Turns(int orbit, int home, bool told) { host.Home(orbit, home); CommandReceipt receipt = host.Receipt(); host.Rail.Take(receipt); if (told) host.Rail.Done(receipt.Moment, orbit); }
        void Is(int? orbit, string what) { K2RailFrames(host); Equal(host.Rail.Finished, orbit, what); Equal(host.Sent.Count(one => !one.StartsWith("orbit.switch", StringComparison.Ordinal)), 0, "it locks by itself"); }
        host = K2RailOpen(); Turns(9, nine, true); Equal(host.Rail.Finished, null, "it is said before the answer"); Is(9, "an orbit that the host told of"); Equal(host.Rail.FinishedWords, "O09 is finished");
        // Taken back it is not finished, and done again it is: the host tells of it once.
        Turns(9, nine - 1, false); Is(null, "the line outlives its orbit"); Turns(9, nine, false); Is(9, "it is finished again");
        // The orbit that is worked on comes first, and the other one after it is locked. What was locked is not said again.
        host = K2RailOpen(one => one.Home(33, own - 1)); Turns(9, nine, true); Turns(33, own, true); Is(33, "two of them"); host.Rail.Lock(33); K2RailFrames(host); Equal(host.Rail.Finished, 9, "the other one is lost");
        host.Rail.Lock(9); host.Rail.Answer(true); K2RailFrames(host); Equal(host.Rail.Finished, null); host.Rail.Lock(9); host.Rail.Answer(true); K2RailFrames(host); Equal((host.Rail.Finished, host.Locked.Contains(9)), ((int?)null, false), "an orbit that the solver opened is said again");
        // Out of sight nothing is read, and what was told then is said once the rail is there. So is what a later reading told of.
        host = K2RailOpen(); Turns(9, nine, true); Turns(7, seven, true); int reads = host.Reads; host.Rail.Step(seen: false, waits: false); Equal(host.Reads, reads); Is(7, "the newest of those out of sight");
        host = K2RailOpen(); Turns(9, nine, false); Is(null, "nobody told of it"); int drawn = 0; host.Rail.Changed += () => drawn++; host.Rail.Done(null, 9); Equal((host.Rail.Finished, drawn), ((int?)9, 1), "told after the answers");
        // A switch to another orbit lets it go, but not one that was told of after the switch. Another solve has none of it.
        host = K2RailOpen(one => (one.Target, one.A, one.B) = (null, null, null)); Turns(9, nine, true); Is(9, "before the switch"); host.Rail.Press(7); Is(null, "it stands beside another orbit's work"); host.Rail.Press(33); Turns(7, seven, true); Is(7, "after the switch");
        // The strip's Clear is a switch to the orbit that is worked on already: it lets nothing go. One after an undo may be to another.
        void Switched(int orbit) { host.State++; host.Rail.Take(host.Receipt() with { Row = SolveRail.SwitchRow, Args = $"{{\"orbit\":{orbit}}}" }); }
        host = K2RailOpen(); Turns(9, nine, true); Is(9, "before Clear"); Switched(33); Is(9, "Clear forgets a finished orbit"); Switched(7); Is(null, "it stands beside another orbit's work");
        host = K2RailOpen(); Turns(9, nine, true); Is(9, "before the undo"); host.State++; host.Rail.Take(host.Receipt() with { Way = HistoryWay.Undo }); Switched(33); Is(null, "nobody knows where the undo led");
        host = K2RailOpen(); Turns(9, nine, true); SolveMoment before = host.Moment; host.Opening = "o2"; host.Rail.Take(host.Receipt()); Is(null, "another solve's orbit"); host.Rail.Done(before, 9); Is(null, "a late one of another solve");
        // An orbit that the counts do not know as finished is not said, whoever told of it; and none with Jumble on.
        host = K2RailOpen(); Turns(9, nine - 1, true); Is(null, "against the counts"); host = K2RailOpen(); Turns(9, nine, true); host.Mode = "jumble_on"; host.Change(); Is(null, "with Jumble on");
        // The window brings it from the one stream, and from nowhere else.
        string adapter = Repo(K2P4Shell + "ShellAdapters.Rail.cs"); K2P4InOrder(adapter, "the stream", "public void Attach(", "ShellAdapters.Lifecycle.Events.Begins(", "events.Happened +=", "one is { Kind: SolveKind.OrbitFinished, Orbit: { } orbit }", "_model?.Done(one.Of, orbit)");
    }

    // Never 6: progress or a working orbit with Jumble on. The layer opens the locks there and refuses the switch, and so does the rail.
    private static void K2RailWithJumbleOnOnlyItsLocksWork()
    {
        K2RailHost host = K2RailOpen(); host.Mode = "jumble_on"; host.Change(); host.Asked.Clear(); K2RailFrames(host); IRailSource rail = host.Rail;
        Sequence(host.Asked, new[] { "solve.roles" }, "what it reads"); Equal((rail.Off, rail.Locks, rail.Earlier, rail.Note, rail.BarSummary()), (true, true, false, SolveRail.JumbleOff, null));
        foreach (RailCell cell in rail.Cells(false)) Equal((cell.Level, cell.Solved, cell.Working, cell.Next, cell.Lock), (null, false, false, false, cell.Orbit is 2 or 30 ? OrbitLock.Whole : OrbitLock.None), cell.Id);
        foreach (string row in new[] { SolveRail.LockRow, SolveRail.UnlockRow }) Equal((host.Rail.Why(row, "O07"), host.Rail.Why(row, "O99")), (null, BlockKeys.BadOrbit), row); Equal(host.Rail.Why(SolveRail.SwitchRow, "O07"), SolveRail.JumbleOff);
        host.Rail.Press(7); Equal((host.Sent.Count, host.Said.Single()), (0, SolveRail.SwitchRow + ": " + SolveRail.JumbleOff)); host.Rail.Lock(7); Equal(host.Rail.Question, null); host.Rail.Lock(30); Equal(host.Rail.Question?.Yes, "Unlock"); host.Rail.Answer(true);
        Sequence(host.Sent, new[] { """protection.orbit.set {"orbits":[2,7,30]}""", """protection.orbit.unlock {"orbit":30,"confirm":true} confirmed""" }); K2RailFrames(host); Sequence(rail.Cells(false).Where(cell => cell.Lock == OrbitLock.Whole).Select(cell => cell.Orbit), new[] { 2, 7 });
        Equal((rail.Tip(7, true), rail.Tip(7, false), rail.Tip(8, true)), ("O07 · off while Jumble is on\nPress: unlock O07", "O07 · off while Jumble is on\nlocked · its lock works", "O08 · off while Jumble is on\nPress: lock O08"));
        // The layer's own list of what stays open.
        Check(Repo("rust/c600-command/src/layer.rs").Contains("| \"protection.orbit.set\" | POLICY_ROW |", StringComparison.Ordinal) && Repo("rust/c600-command/src/layer/roles.rs").Contains("if id == UNLOCK_ROW {\n            return Ok(());", StringComparison.Ordinal), "the layer has another rule");
        // The drawing asks for what is off, and draws the locks by themselves.
        string drawn = Read("app/Chrome/Ui/OrbitRail.cs"), map = Read("app/Chrome/Model/OrbitMap.cs"); Check(!Regex.IsMatch(drawn + map, @"Note == SolveRail\.JumbleOff|!source\.Locks"), "a drawing takes the lock for the whole rail"); Check(drawn.Contains("source.Off", StringComparison.Ordinal), "an opened cell stays open");
        host.Mode = "jumble_off"; host.Change(); K2RailFrames(host); Check(!K2RailBlank(host) && !rail.Off && host.Rail.Note == null, "it stays off");
    }

    // With no solve there is nothing to switch, to lock or to unlock, and each place that offers it says so.
    private static void K2RailWithoutASolveItsRowsAreOff()
    {
        K2RailHost host = K2RailOpen(); foreach (string row in new[] { SolveRail.SwitchRow, SolveRail.LockRow, SolveRail.UnlockRow }) Equal((host.Rail.Why(row, "O07"), host.Rail.Why(row, "O99")), (null, BlockKeys.BadOrbit), row);
        host.Rail.Close(); foreach (string row in new[] { SolveRail.SwitchRow, SolveRail.LockRow, SolveRail.UnlockRow }) Equal(host.Rail.Why(row, "O07"), SessionRows.NoSession, row);
        Equal((host.Rail.Note, host.Rail.Tip(7, false)), (SessionRows.NoSession, "O07 · " + SessionRows.NoSession)); host.Rail.Press(7); host.Rail.Lock(7); Equal(host.Sent.Count, 0); Sequence(host.Said, new[] { SolveRail.SwitchRow + ": " + SessionRows.NoSession, SolveRail.LockRow + ": " + SessionRows.NoSession });
        Check(Repo(K2P4Shell + "ShellAdapters.Rail.cs").Contains("Unavailable(string command, string? argument) => _model is not { } model ? SessionRows.NoSession", StringComparison.Ordinal) && Repo(K2P4Shell + "ShellAdapters.Rail.cs").Contains(": model.Why(command, argument);", StringComparison.Ordinal), "the palette and the keys ask somebody else");
    }

    // Never 7: a question to the host in each frame.
    private static void K2RailItReadsOnceForAState()
    {
        K2RailHost host = K2RailOpen(); Equal(host.Reads, 2); K2RailFrames(host, 500); Equal(host.Reads, 2, "the rail asks in each frame"); host.Rail.Cells(false); host.Rail.Tip(3, true); Equal(host.Reads, 2);
        host.Rail.Take(host.Receipt(CommandOutcome.Refused, "no")); K2RailFrames(host); Equal(host.Reads, 2, "a refusal is read after"); host.Change(); host.Rail.Step(seen: false, waits: false); host.Rail.Step(seen: true, waits: true); Equal(host.Reads, 2, "it reads out of sight, or while a key is on its way");
        host.Rail.Step(true, false); Equal(host.Reads, 3, "more than one reading a frame"); K2RailFrames(host, 100); Equal(host.Reads, 4);
        host.Change(() => host.A = 5); K2RailFrames(host, 100); Equal(host.Reads, 5, "what moves no piece leaves the counts"); host.Reads = 4;
        host.Fails = "no"; host.Change(); K2RailFrames(host, 100); Equal(host.Reads, 6, "a reading that failed is asked for in each frame");
    }

    // Never 8: the sample mode changes. Its words, its question and its cells are the model's of before.
    private static void K2RailTheSampleIsAsItWas()
    {
        var demo = new SolvingDemo(Atlas); IRailSource rail = new SampleRail(demo); int told = 0; rail.Changed += () => told++; Check(rail.Sample == demo && rail.Atlas == demo.Atlas, "another sample");
        foreach (bool byId in new[] { false, true }) Sequence(rail.Cells(byId), OrbitRailModel.Cells(demo.State, byId)); Equal((rail.Tip(3, false), rail.Words(rail.Cells(false)[0]), rail.Note, rail.Earlier, rail.Locks, rail.Finished), ((string?)null, (string?)null, (string?)null, false, false, (int?)null));
        int home = demo.State.Orbit, to = home == 14 ? 15 : 14; Equal(rail.Press(home), RailPress.Open); Equal(rail.Question, null); Check(demo.State.UnsetBy(to).Count > 0, "the sample has no role"); Equal(rail.Press(to), RailPress.Done);
        var gate = new OrbitGate(demo); gate.Ask(to); Equal(rail.Question, new RailQuestion(to, gate.Question, "Confirm", "Cancel", "Keep the working orbit")); Equal((rail.Answer(false), rail.Question), ((int?)null, (RailQuestion?)null)); rail.Press(to); Equal(rail.Answer(true), to);
        rail.Press(to); demo.SetTarget(OrbitAtlas.Position(1)); Check(rail.Question == null && told > 0, "a question about an older state stands"); demo.SwitchOrbit(OrbitAtlas.Name(to)); Equal(rail.Press(home), RailPress.Switch);
    }

    // A cell shows no sentence, and the tip has two lines at most.
    private static void K2RailItsWordsAreFew()
    {
        var hosts = new[] { K2RailOpen(), K2RailOpen(one => one.Fails = "the disk is gone"), K2RailOpen(one => one.Mode = "jumble_on"), K2RailOpen(one => one.Counts["facts"] = null) };
        foreach (K2RailHost host in hosts) foreach (int orbit in new[] { 0, 2, 33 }) foreach (bool mark in new[] { false, true })
        {
            string tip = host.Rail.Tip(orbit, mark)!; Check(tip.Split('\n') is { Length: <= 2 } lines && lines.All(line => line.Length is > 0 and <= 72), tip);
        }
        string at = K2RailOpen().Rail.Tip(33, false)!; Check(at.Contains("you work here", StringComparison.Ordinal), at); Check(K2RailOpen().Rail.Tip(2, false)!.Contains("locked", StringComparison.Ordinal), "the tip does not say the lock");
        Check(K2RailOpen().Rail.Tip(2, true)!.EndsWith("Press: unlock O02", StringComparison.Ordinal) && K2RailOpen().Rail.Tip(1, true)!.EndsWith("Press: lock O01", StringComparison.Ordinal), "the lock does not say what a press does");
    }

    // The window's side, which needs Godot, by its source: one way for each press, and no key, wheel or sample of the views'.
    private static void K2RailTheWindowKeepsToTheRules()
    {
        string rail = Read("app/Chrome/Ui/OrbitRail.cs"), own = Repo(K2P4Shell + "ShellAdapters.Rail.cs"), filter = Repo(K2P4Shell + "D02/ShellFilter.cs"), model = Read("app/Chrome/Model/SolveRail.cs");
        // Never 7: a live rail takes no key by itself, and a press only over its own cells.
        Check(rail.Split("public override void _Input(InputEvent @event)")[1].Split('{')[1].Split(';')[0].Contains("if (source.Sample == null) return", StringComparison.Ordinal), "a live rail takes the views' keys"); Check(!Regex.IsMatch(rail + own, "_UnhandledInput|_UnhandledKeyInput|MouseButton.Wheel"), "the rail takes a wheel or a key");
        // Never 1: the live rail cannot read the sample.
        Check(rail.Contains("public SolvingDemo Demo => source.Sample ?? throw ", StringComparison.Ordinal), "a live rail has a sample"); Check(own.Contains("ShellChrome.SampleOn", StringComparison.Ordinal) && !own.Contains("SolvingDemo", StringComparison.Ordinal), "the adapter knows the sample");
        // Never 7: no reading while a turn moves or a key is on its way.
        Check(own.Contains("var idle = !(D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted", StringComparison.Ordinal) && own.Contains("_model?.Step(seen, !idle);", StringComparison.Ordinal), "it reads while a turn moves");
        // The control in the filter's panel presses the rail and shows the host's orbit; "none" is no orbit of its list.
        Check(!filter.Contains("AddItem(\"none\")", StringComparison.Ordinal), "the panel offers what the layer refuses"); K2P4InOrder(filter, "the choice", "_orbit.AddItem(OrbitAtlas.Name(orbit));", "_orbit.ItemSelected += at =>", "ShellAdapters.Rail.Switch((int)at)", "Refresh();", "_orbit.Select(now?.WorkingOrbit ?? -1);");
        // Never 8, and no measured or watched run: only the solver's start has the rail.
        K2P4InOrder(own, "the start", "IPartControl? Rail(ChromeFrame frame, CommandRegistry registry)", "if (!D02.ShellJumble.Solving) return null;", "new SolveRail(", "new OrbitRail(_model");
        // Each row of the rail is written once, in the model.
        foreach (string row in new[] { "orbit.switch", "protection.orbit.set", "protection.orbit.unlock" }) Check(Regex.Matches(model, "\"" + Regex.Escape(row) + "\"").Count <= 1 && !own.Contains("\"" + row + "\"", StringComparison.Ordinal), row + " is written twice");
        // The drawn mark is no lock, and says so. The sample's words stay.
        var registry = K2KeysRegistry(); ChromeCommand before = registry.Commands["protection.pick.set"]; registry.Relabel(SolveRail.MarkWords); ChromeCommand live = registry.Commands["protection.pick.set"];
        Equal((before.Label, live.Label), ("Set protection on piece", "Mark piece")); Check(live.Help.Contains("mark", StringComparison.OrdinalIgnoreCase) && !Regex.IsMatch(live.Label + live.Help, "[Pp]rotect"), live.Help); Check(own.Contains("registry.Relabel(SolveRail.MarkWords)", StringComparison.Ordinal), "the live window keeps the old word");
        Check(!SampleRows.Has("protection.orbit.set") && !SampleRows.Has("protection.orbit.unlock"), "the two rows are still a sample's");
    }
}
