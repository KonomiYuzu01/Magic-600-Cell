using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2, a new solve that starts mixed (SolveMix.cs, SessionLifecycle.Mixing, SolveStartView). The host here gives the answers of
// the real one, which mixed_answers.rs keeps in host_mixed_answers.json, through the window's own gate and feed. A call with other
// arguments than the real host was sent fails.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2MixedTests() => new (string, Action)[]
    {
        ("K2MixedTheWindowSendsWhatTheHostTook", K2MixedTheWindowSendsWhatTheHostTook),
        ("K2MixedAFailureSaysWhatIsThere", K2MixedAFailureSaysWhatIsThere),
        ("K2MixedACommitThatIsNotKnownIsNotSaid", K2MixedACommitThatIsNotKnownIsNotSaid),
        ("K2MixedOnlyTheSolveOfThePressIsMixed", K2MixedOnlyTheSolveOfThePressIsMixed),
        ("K2MixedOnePressMixesOnce", K2MixedOnePressMixesOnce),
        ("K2MixedAStopSaysWhatIsThere", K2MixedAStopSaysWhatIsThere),
        ("K2MixedTheNumbersAreTheHosts", K2MixedTheNumbersAreTheHosts),
        ("K2MixedAPuzzleThatCannotBeMixedSaysWhy", K2MixedAPuzzleThatCannotBeMixedSaysWhy),
        ("K2MixedNoFrameWaits", K2MixedNoFrameWaits),
        ("K2MixedOnlyANewSolveHasTheChoice", K2MixedOnlyANewSolveHasTheChoice),
    };

    private const string K2MixScramble = "session.scramble", K2MixPreview = "operation.preview", K2MixCancel = "operation.preview.cancel", K2MixCommit = "operation.execute", K2MixClear = "operation.phase.edit";

    // The window's gate and feed over the kept answers. Each case is of one solve; here all of them are of the same.
    private sealed class K2MixHost : ISessionHost, IMixHost
    {
        private const string Id = "99", Place = "o6";
        private readonly Dictionary<string, JsonObject[]> cases = new();
        private readonly JsonObject[] steps;
        private readonly SessionFeed feed;
        private readonly SessionGate gate;
        private int at, sequence;
        private string state = "", receipts = """{"version":1,"oldest":1,"latest":0,"receipts":[]}""";

        public readonly List<string> Calls = new();
        public readonly List<string> Args = new();
        // A row that does not go through: what the host says instead, for its first call only where Once.
        public readonly Dictionary<string, string> Refuses = new();
        // Changes the answer of a row or of a frame.
        public Func<string?, JsonObject, JsonObject>? Bends;
        public SolveMix? Mix;
        public string? Away;
        public int Told;

        public K2MixHost(string name)
        {
            foreach (var (key, value) in JsonNode.Parse(Read("tests/host_mixed_answers.json"))!.AsObject())
            {
                string raw = value!.ToJsonString(), id = Regex.Match(raw, "\"job\":([1-9][0-9]*)").Groups[1].Value;
                raw = Regex.Replace(raw.Replace(id, Id, StringComparison.Ordinal), "\"opening\":\"o[0-9]+\"", $"\"opening\":\"{Place}\"").Replace("\"command ", $"\"{key} ", StringComparison.Ordinal);
                cases[key] = JsonNode.Parse(raw)!.AsArray().Select(step => step!.AsObject()).ToArray();
            }
            steps = cases[name];
            feed = new SessionFeed(LabRegistry(), () => "10:00");
            gate = new SessionGate(LabRegistry(), feed, this);
            feed.Received += receipt => Mix?.Take(receipt);
            Shows(null, steps[0]); ((ISessionHost)this).Read();
        }

        // What the host says after a call or a frame; its receipts have the numbers of this run.
        private void Shows(string? row, JsonObject step)
        {
            if (Bends is { } bends) step = bends(row, step.DeepClone().AsObject());
            receipts = Regex.Replace(step["receipts"]!.ToJsonString(), "\"sequence\":[0-9]+", _ => "\"sequence\":" + ++sequence);
            receipts = Regex.Replace(receipts, "\"latest\":[0-9]+", "\"latest\":" + sequence);
            state = step["state"]!.ToJsonString(); Answer = step["answer"]?.ToJsonString(); Command = (string?)step["answer"]?["command"];
        }

        // The next frame, where the kept case has one.
        public bool Frame()
        {
            if (at + 1 >= steps.Length || steps[at + 1].ContainsKey("row")) return false;
            Shows(null, steps[++at]); ((ISessionHost)this).Read();
            return true;
        }

        public SessionFeed Feed => feed;
        public bool Open => true;
        public string? Command { get; private set; }
        public string? Answer { get; private set; }
        public void SettleKeys() { }
        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args) => throw new InvalidOperationException(row + " goes to whatever solve is open");
        public (bool Taken, bool Ended, string? Why) Cancel(SessionJob job) => throw new InvalidOperationException("a job is cancelled");
        public string? Recover() => null;
        void ISessionHost.Read() => feed.Take(receipts);

        public (bool Taken, ulong Job, string? Why) InvokeOn(string row, string args, string expect)
        {
            Calls.Add(row); Args.Add(args); Equal(expect, Expect.Opening(Place), row + " is for another solve");
            Answer = Command = null;
            if (Refuses.TryGetValue(row, out string? why)) return (false, 0, why);
            // The next step of this case, or the same row of another one.
            int next = at + 1 < steps.Length && (string?)steps[at + 1]["row"] == row ? ++at : -1;
            JsonObject step = next >= 0 ? steps[next] : cases.Values.SelectMany(one => one).First(one => (string?)one["row"] == row);
            if (row != K2MixScramble) Check(JsonNode.DeepEquals(JsonNode.Parse(args), step["args"]), $"{row} goes with {args}, and the host was sent {step["args"]!.ToJsonString()}");
            // A mix that begins again meets the case from its start.
            if (row == K2MixScramble) at = Array.FindIndex(steps, one => (string?)one["row"] == row);
            Shows(row, step);
            return (true, step["job"]!.GetValue<ulong>(), null);
        }

        public string? Opening => feed.Last?.Opening;
        public double Now { get; set; }
        public SentCall Send(string row, string args, UserEvent asked, string expect) => gate.Send(row, args, asked, expect);
        public HostPreview? Preview() => HostPreview.Read(state);
        public string? Held() => Away;
        // What the solve's history says, and what the pending preview is of: the host's own state names it, unless a test does.
        public Func<SolveTold<SolveHistoryPage>?>? Heads;
        public string? Origin;
        public SolveTold<SolveHistoryPage>? Head() => Heads?.Invoke();
        public string? PreviewResult(ulong id) => $"{{\"type\":\"preview\",\"preview\":{id},\"stale\":false,\"value\":null,\"effect\":{{\"origin\":" + (Origin ?? JsonNode.Parse(state)!["origin"]?.ToJsonString() ?? "null") + "}}";
        // Another window staged the scramble, and went.
        public void Staged() { Shows(K2MixScramble, steps[++at]); ((ISessionHost)this).Read(); }
        public void Tell() => Told++;

        // One step of the mix and one frame of the host, for as long as it goes on.
        public void Run(SolveMix mix, int frames = 40)
        {
            for (int n = 0; n < frames && mix.Live; n++) { mix.Step(); Now += .1; Frame(); }
        }
    }

    // The solver asks for a new solve, chooses mixed and confirms: the mix that the lifecycle begins.
    private static (K2MixHost Host, SessionLifecycle Life, SolveMix Mix, K2P2Host Solves) K2MixBegin(string name = "mixed", MixWish? wish = null)
    {
        (K2P2Host solves, SessionLifecycle life) = K2P2Open(); var host = new K2MixHost(name); life.Mixer = host;
        Equal(life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter")).End, SolveEnd.Asked);
        Check(life.Choose(life.Question!, SessionLifecycle.Standard, wish ?? new MixWish(Seed: 7)) != null, "the choice is not taken");
        Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched);
        SolveMix mix = life.Mix ?? throw new InvalidOperationException("the new solve is not mixed");
        host.Mix = mix; Equal(host.Calls.Count, 0, "the press itself waits for the scramble");
        return (host, life, mix, solves);
    }

    private static void K2MixedTheWindowSendsWhatTheHostTook()
    {
        (K2MixHost host, SessionLifecycle life, SolveMix mix, _) = K2MixBegin(); host.Run(mix);
        Equal(mix.At, MixAt.Mixed, mix.Why ?? ""); Sequence(host.Calls, new[] { K2MixScramble, K2MixPreview, K2MixCommit, K2MixClear }, "the calls of the act");
        JsonNode sent = JsonNode.Parse(host.Args[0])!, took = JsonNode.Parse(Read("tests/host_mixed_answers.json"))!["mixed"]!.AsArray().First(step => (string?)step!["row"] == K2MixScramble)!["args"]!;
        Check(JsonNode.DeepEquals(sent, took), $"the scramble goes with {sent.ToJsonString()}, and the host was sent {took.ToJsonString()}");
        Equal(life.Mixing, null, "a solve that is mixed whole is still asked about"); Equal(mix.Words, "1,000 turns, seed 7");
        // The stops, each against what the host answered to them.
        foreach (var (name, frames, calls) in new[] { ("stopped at work", 0, new[] { K2MixScramble, K2MixPreview, K2MixCancel, K2MixClear }), ("stopped when shown", 1, new[] { K2MixScramble, K2MixPreview, K2MixCancel, K2MixClear }) })
        {
            (host, life, mix, _) = K2MixBegin(name); mix.Step(); mix.Step(); host.Now = 1;
            for (int n = 0; n < frames; n++) { host.Frame(); mix.Step(); }
            Check(mix.Stop(), name); Equal(mix.At, MixAt.Stopped, name); Sequence(host.Calls, calls, name);
        }
    }

    // Never 1: where the act ends before the commit, the solve is said to be solved, the scramble is out of the draft, and one
    // button mixes it.
    private static void K2MixedAFailureSaysWhatIsThere()
    {
        JsonObject Preview(JsonObject step, Action<JsonNode> bend) { bend(step["state"]!); return step; }
        var faults = new (string Name, Action<K2MixHost> Breaks, string Why, bool Staged)[]
        {
            ("the scramble is refused", host => host.Refuses[K2MixScramble] = "KN5:input.range: a scramble has 1 to 10,000 turns", MixWish.BadTurns, false),
            ("the preview is refused", host => host.Refuses[K2MixPreview] = "KN5:input.word: the word is refused", "the word is refused", true),
            ("the commit is refused", host => host.Refuses[K2MixCommit] = "KN5:stale.no_fresh_preview: no preview", "no preview", true),
            ("the preview goes", host => host.Bends = (row, step) => row == null ? Preview(step, state => state["preview"] = null) : step, Presses.Gone, true),
            ("another preview comes", host => host.Bends = (row, step) => row == null ? Preview(step, state => state["preview"] = 100) : step, Presses.Replaced, true),
            ("the preview is stale", host => host.Bends = (row, step) => row == null ? Preview(step, state => state["end"] = JsonNode.Parse("""{"code":null,"event":null,"preview":99,"state":"stale"}""")) : step, HostPreview.OutOfDate, true),
        };
        foreach (var (name, breaks, why, staged) in faults)
        {
            (K2MixHost host, SessionLifecycle life, SolveMix mix, _) = K2MixBegin(); breaks(host); host.Run(mix);
            Equal(mix.At, MixAt.Failed, name); Check(host.Told > 0, name + ": the solver is not told"); Equal(mix.Left, null, name);
            SolveQuestion asks = life.Mixing!; Equal(asks.Title, "The solve is there and still solved", name); Sequence(asks.Lines, new[] { why }, name);
            Sequence(asks.Answers, new[] { SessionLifecycle.MixWord, SessionLifecycle.CloseWord }, name);
            Equal(host.Calls[^1] == K2MixClear, staged, name + ": the scramble stays in the draft");
            // The one button does the whole of it again.
            host.Refuses.Clear(); host.Bends = null; mix.Again(K2P2Press); host.Run(mix); Equal(mix.At, MixAt.Mixed, name + ", once more"); Equal(life.Mixing, null, name);
        }
        // The draft that could not be cleared is said, before the commit and after it, and the button of a mixed solve mixes nothing.
        (K2MixHost held, SessionLifecycle holds, SolveMix half, _) = K2MixBegin(); held.Refuses[K2MixPreview] = "no"; held.Refuses[K2MixClear] = "the log is full"; held.Run(half);
        Sequence(holds.Mixing!.Lines, new[] { "no", "The scramble still stands in the steps: the log is full" }, "a failure hides the draft");
        held.Refuses.Clear(); half.Again(K2P2Press); held.Run(half); Equal(half.At, MixAt.Mixed); Equal(held.Calls.Skip(3).First(), K2MixClear, "the draft is not cleared first");
        (held, holds, half, _) = K2MixBegin(); held.Refuses[K2MixClear] = "the log is full"; held.Run(half);
        Equal((half.At, holds.Mixing!.Title), (MixAt.Mixed, "The solve is mixed")); Sequence(holds.Mixing!.Answers, new[] { SessionLifecycle.ClearWord, SessionLifecycle.CloseWord }, "the answers of a mixed solve");
        held.Refuses.Clear(); int calls = held.Calls.Count; half.Again(K2P2Press); Sequence(held.Calls.Skip(calls), new[] { K2MixClear }, "the button of a mixed solve does more than clear"); Equal(holds.Mixing, null);
    }

    // Never 1: a commit whose end nobody knows is neither "mixed" nor "still solved", unless the host's own preview says that it landed.
    private static void K2MixedACommitThatIsNotKnownIsNotSaid()
    {
        (K2MixHost host, SessionLifecycle life, SolveMix mix, _) = K2MixBegin(); host.Refuses[K2MixCommit] = "KN5:unknown_outcome.commit_fate: the commit's end is not known"; host.Run(mix);
        Equal(mix.At, MixAt.Unknown); Equal(life.Mixing!.Title, "It is not known whether the solve is mixed"); Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.CloseWord, "[" + SessionLifecycle.Exit + "]" }, "an unknown end offers a second mix");
        int calls = host.Calls.Count; mix.Again(K2P2Press); mix.Step(); Equal(host.Calls.Count, calls, "an unknown end is mixed again");
        // The receipt is lost, and the preview says committed.
        (host, life, mix, _) = K2MixBegin(); host.Bends = (row, step) => { if (row == K2MixCommit) step["receipts"]!["receipts"] = new JsonArray(); return step; }; host.Run(mix);
        Equal(mix.At, MixAt.Mixed, "the host says that the preview is committed");
        // Another control committed this very preview, just before the stop.
        (host, life, mix, _) = K2MixBegin(); host.Bends = (row, step) => { if (row == null) step["state"] = JsonNode.Parse("""{"computing":null,"end":{"code":null,"event":"e3","preview":99,"state":"committed"},"interval_ms":250,"origin":null,"presented":false,"preview":null,"remaining_ms":0,"sequence":null}"""); return step; };
        mix.Step(); mix.Step(); host.Frame(); host.Now = 1; mix.Stop(); Equal(mix.At, MixAt.Mixed, "a mixed solve is said to be solved");
    }

    // Never 2: the mix is for the opening that this press made, and for no other.
    private static void K2MixedOnlyTheSolveOfThePressIsMixed()
    {
        (K2P2Host solves, SessionLifecycle life) = K2P2Open(); var host = new K2MixHost("mixed"); life.Mixer = host;
        life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter")); life.Choose(life.Question!, SessionLifecycle.Standard, new MixWish()); solves.Refuses = "KN5:io: no room";
        Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused); Equal(life.Mix, null, "the solve that was open is mixed"); Equal(host.Calls.Count, 0);
        // The next yes, without the choice, mixes nothing.
        solves.Refuses = null; life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter")); life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press); Equal(life.Mix, null, "an earlier choice mixes a later solve");
        // While it runs no row leaves the solve, but the window can close; and when the host itself opens another solve, the mix is gone.
        (host, life, SolveMix mix, solves) = K2MixBegin(); mix.Step();
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume, SessionLifecycle.Reset, SessionLifecycle.Practice }) Equal(life.Reason(row, @"C:\solves\two"), SessionServices.BusyWords, row);
        Equal(life.Reason(SessionLifecycle.Exit, null), null, "the window cannot be closed");
        solves.Opens(@"C:\solves\before", "sb"); Check(life.Follows(solves.Receipts(), out _), "the opening is not followed"); Equal(life.Mix, null, "the mix goes on in another solve");
        // The question about unsaved texts stands before the new solve, says what comes, and keeps the choice.
        var window = new K2P2Window(); window.Text("let a = 1;"); life = window.Life; life.Mixer = new K2MixHost("mixed");
        life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter")); life.Choose(life.Question!, SessionLifecycle.Standard, new MixWish(500));
        Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Asked, "the unsaved text is not asked about"); Equal(life.Mix, null);
        Check(life.Question!.Texts.Count == 1 && life.Question!.Lines.Contains("Mixed: 500 turns"), "the question about the texts drops the mix: " + string.Join(" | ", life.Question!.Lines));
        Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched); Check(life.Mix is { Live: true }, "the choice is lost over the question about the texts");
    }

    // Never 3: a second press makes no second solve, stops nothing and mixes nothing twice.
    private static void K2MixedOnePressMixesOnce()
    {
        (K2MixHost host, SessionLifecycle life, SolveMix mix, K2P2Host solves) = K2MixBegin();
        Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused, "the second press is taken"); Equal(solves.Rows.Count, 1, "two solves are made"); Check(ReferenceEquals(life.Mix, mix), "the mix begins again");
        Check(!mix.Stop(), "a press before the first step stops"); mix.Step(); host.Now = SolveMix.Early / 2; Check(!mix.Stop() && mix.Live, "the second press of a double click stops the mix");
        host.Run(mix); Equal(mix.At, MixAt.Mixed); Equal(host.Calls.Count(row => row == K2MixScramble), 1);
        int calls = host.Calls.Count; mix.Again(K2P2Press); mix.Step(); Equal((host.Calls.Count, mix.At), (calls, MixAt.Mixed), "a mixed solve is mixed again");
        // The one button, pressed twice.
        (host, life, mix, _) = K2MixBegin(); host.Refuses[K2MixPreview] = "no"; host.Run(mix); host.Refuses.Clear(); calls = host.Calls.Count;
        mix.Again(K2P2Press); mix.Step(); mix.Again(K2P2Press); Check(!mix.Stop(), "the button's double click stops the mix"); host.Run(mix);
        Equal((mix.At, host.Calls.Skip(calls).Count(row => row == K2MixScramble), host.Calls.Count(row => row == K2MixCommit)), (MixAt.Mixed, 1, 1), "the button mixes twice");
    }

    // Never 3: a stop after the commit is none.
    private static void K2MixedAStopSaysWhatIsThere()
    {
        (K2MixHost host, SessionLifecycle life, SolveMix mix, _) = K2MixBegin(); host.Run(mix); host.Now = 60; int calls = host.Calls.Count;
        Check(!mix.Stop(), "a mixed solve is stopped"); mix.Leave(); Equal((mix.At, host.Calls.Count), (MixAt.Mixed, calls), "the end of a mixed solve");
        for (int steps = 1; steps <= 5; steps++)
        {
            (host, life, mix, _) = K2MixBegin("stopped when shown"); for (int n = 0; n < steps; n++) { mix.Step(); if (n < 3) host.Frame(); if (!mix.Live) break; }
            if (!mix.Live) break;
            host.Now = 1; Equal(life.Mixing!.Title, "Mixing"); Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.StopWord }, "a mix that runs cannot be stopped"); Check(mix.Stop(), "after step " + steps);
            Equal(life.Mixing!.Title, "The solve is there and still solved"); Check(!host.Calls.Contains(K2MixCommit) && host.Calls[^1] == K2MixClear, "after step " + steps + ": " + string.Join(", ", host.Calls));
            Check(!mix.Stop(), "a second stop"); mix.Step(); Check(!host.Calls.Contains(K2MixCommit), "a stopped mix goes on");
        }
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(Regex.IsMatch(adapter, @"case SolveAsks\.Mix when word == SessionLifecycle\.StopWord:\s*(//[^\n]*\s*)*if \(lifecycle\.Mix\?\.Stop\(\) == false\)"), "the stop's answer is not looked at");
        Check(Regex.IsMatch(adapter, @"public void Closing\(HostLibrary library, IntPtr host\)\s*\{\s*_lifecycle\?\.Mix\?\.Leave\(\);"), "a window that closes leaves its mix");
    }

    // Never 4: the numbers on the screen are the host's record's, and the window draws none.
    private static void K2MixedTheNumbersAreTheHosts()
    {
        (K2MixHost host, SessionLifecycle life, SolveMix mix, _) = K2MixBegin(wish: new MixWish());
        Sequence(life.Mixing!.Lines, new[] { "1,000 turns" }, "a seed is named before the host drew it");
        host.Bends = (row, step) => { if (row == K2MixScramble) { step["answer"]!["scramble"]!["seed"] = 4_000_000_123; step["answer"]!["scramble"]!["length"] = 998; } return step; }; mix.Step();
        Equal(host.Args[0], """{"seed":null,"length":null,"phase":"Core"}""", "the window draws a number"); Equal(mix.Made, new MixMade(998, 4_000_000_123)); Sequence(life.Mixing!.Lines, new[] { "998 turns, seed 4000000123" }, "the host's numbers");
        (host, life, mix, _) = K2MixBegin(wish: new MixWish(20, long.MaxValue)); mix.Step(); Equal(host.Args[0], """{"seed":9223372036854775807,"length":20,"phase":"Core"}""", "a number is cut on its way");
        // An answer without its numbers gives no solve that is mixed by numbers nobody knows.
        foreach (var bend in new Action<JsonObject>[] { answer => answer.Remove("scramble"), answer => answer["scramble"] = "7", answer => answer["scramble"]!["seed"] = 1.5 })
        {
            (host, life, mix, _) = K2MixBegin(); host.Bends = (row, step) => { if (row == K2MixScramble) bend(step["answer"]!.AsObject()); return step; }; host.Run(mix); Equal(mix.At, MixAt.Failed); Sequence(host.Calls, new[] { K2MixScramble, K2MixClear }, "an answer without its numbers");
        }
        // The fields: empty is the host's own choice, and what the host would not take whole goes nowhere.
        Equal(MixWish.Read("", " ", out string? why), new MixWish()); Equal(why, null);
        Equal(MixWish.Read(" 10000", "9223372036854775807 ", out why), new MixWish(10_000, long.MaxValue)); Equal(MixWish.Read("1", "0", out why), new MixWish(1, 0));
        Equal(MixWish.Read("1,000", "", out why), new MixWish(1_000)); Equal(MixWish.Read("10,000", "", out why), new MixWish(10_000));
        foreach (string turns in new[] { "0", "10001", "10,001", "-1", "1,00", "10,00", ",100", "1e3", "x", "99999999999999999999" }) { Equal(MixWish.Read(turns, "", out why), null, turns); Equal(why, MixWish.BadTurns, turns); }
        foreach (string seed in new[] { "-1", "9223372036854775808", "1.5", "0x7", "seven" }) { Equal(MixWish.Read("", seed, out why), null, seed); Equal(why, MixWish.BadSeed, seed); }
        string rust = Repo("rust/c600-command/src/layer/scramble.rs") + Repo("rust/c600-command/src/layer.rs") + Repo("renderer/bridge/host/src/services.rs");
        Check(Regex.IsMatch(rust, @"\b1_000\b") && Regex.IsMatch(rust, @"\b10_000\b") && rust.Contains(MixWish.BadTurns, StringComparison.Ordinal), "the host has other lengths");
    }

    // Never 5: a puzzle that has a row can be mixed, and any other says why not, on the question itself.
    private static void K2MixedAPuzzleThatCannotBeMixedSaysWhy()
    {
        Equal(SessionLifecycle.NoMix(SessionLifecycle.Standard), null); Equal(SessionLifecycle.NoMix(SessionLifecycle.Jumbling), null); Equal(SessionLifecycle.NoMix(null), RowWords.NotBuilt); Equal(SessionLifecycle.NoMix("other"), RowWords.NotBuilt);
        (_, SessionLifecycle life) = K2P2Open(); life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter"));
        SolveQuestion mixed = life.Choose(life.Question!, SessionLifecycle.Standard, new MixWish(20, 7))!; Sequence(mixed.Lines, new[] { "Puzzle: Standard", "Mixed: 20 turns, seed 7", K2FaultsKept(life) }, "the question's lines");
        SolveQuestion other = life.Choose(mixed, SessionLifecycle.Jumbling, mixed.Mix)!; Equal(other.Mix, mixed.Mix, "jumbling should keep the mix wish"); Sequence(other.Lines, new[] { "Puzzle: Jumbling", "Mixed: 10,000 turns, then 20 jumble steps, seed 7", K2FaultsKept(life) }, "the question's lines");
        // The rows of the table are the window's rows, and each puzzle that can be mixed is one entry.
        string source = Repo("tools/looklab/app/Chrome/Model/SolveMix.cs");
        string[] rows = Regex.Matches(source, @"new\(""([a-z.]+)""").Select(row => row.Groups[1].Value).ToArray(); Check(rows.Length == 2, string.Join(", ", rows)); foreach (string row in rows) Check(LabRegistry().Commands.ContainsKey(row), row + " is no row");
        string view = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Split("class SolveStartView")[1].Split("\ninternal ")[0];
        foreach (string part in new[] { "var missing = SessionLifecycle.NoMix(puzzle);", "_mixed.Disabled = missing is not null;", "_confirm.Disabled = why is not null;", "_solved.ButtonPressed = true;" }) Check(view.Contains(part, StringComparison.Ordinal), "the view lacks " + part);
    }

    // Never 6: a frame sends a call and goes on. The host works the preview out on its own thread, and the frames only look.
    private static void K2MixedNoFrameWaits()
    {
        (K2MixHost host, _, SolveMix mix, _) = K2MixBegin();
        foreach (string row in new[] { K2MixScramble, K2MixPreview }) { int calls = host.Calls.Count; mix.Step(); Sequence(host.Calls.Skip(calls), new[] { row }, "one frame does more"); }
        // Nothing comes: each frame looks and sends nothing, and after a while the solver hears what keeps the preview away.
        for (int n = 0; n < 100; n++) mix.Step(); Equal(host.Calls.Count, 2, "a frame asks again for what is on its way"); Check(mix.Live && mix.Held == null, "a preview that is worked out is held");
        host.Frame(); host.Away = "the pane Preview is closed"; mix.Step(); Equal(mix.Held, null, "it is said at once"); int told = host.Told; host.Now += SolveMix.Patience + 1; mix.Step(); mix.Step(); Equal((mix.Held, host.Told), (host.Away, told + 1), "what keeps the preview away");
        // The settle interval is the host's.
        host.Bends = (_, step) => { step["state"]!["remaining_ms"] = 120; return step; }; host.Frame(); mix.Step(); Equal(host.Calls.Count, 2, "a commit comes before the host takes it"); host.Bends = null; host.Frame(); mix.Step(); Equal(mix.At, MixAt.Mixed);
        string model = Repo("tools/looklab/app/Chrome/Model/SolveMix.cs");
        foreach (string waits in new[] { "Sleep", "Task", "await", "while (", "for (", ".Wait", "Join(" }) Check(!model.Contains(waits, StringComparison.Ordinal), "the mix waits: " + waits);
    }

    // Never 7: only the question of a new solve has the choice, and a window of the sample has no mix at all.
    private static void K2MixedOnlyANewSolveHasTheChoice()
    {
        foreach (var (row, argument) in new[] { (SessionLifecycle.Practice, @"C:\fixtures\f1.json"), (SessionLifecycle.Reset, (string?)null) })
        {
            (_, SessionLifecycle life) = K2P2Open(); var host = new K2MixHost("mixed"); life.Mixer = host;
            if (row == SessionLifecycle.Practice) life.Drops = () => new[] { new Loss("draft word") };
            Equal(life.Run(row, argument, UserEvent.Key("Enter")).End, SolveEnd.Asked, row); Equal((life.Question!.Puzzle, life.Question!.Mix), (null, null), row);
            Equal(life.Choose(life.Question!, SessionLifecycle.Standard, new MixWish()), null, row + " takes the choice"); Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched, row); Equal((life.Mix, host.Calls.Count), (null, 0), row + " is mixed");
        }
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), attach = adapter.Split("public void Attach(")[1].Split("\n    }\n")[0], sheet = adapter.Split("public void Ask(SolveQuestion question)")[1].Split("\n    }\n")[0];
        Check(attach.IndexOf("ShellChrome.SampleOn", StringComparison.Ordinal) is > 0 and var sample && sample < attach.IndexOf("lifecycle.Mixer =", StringComparison.Ordinal), "the sample has a mix");
        Check(sheet.Split("if (question.Puzzle is { } puzzle)")[1].Split("\n        }\n")[0].Contains("new SolveStartView(", StringComparison.Ordinal) && Regex.Matches(adapter, @"new SolveStartView\(").Count == 1, "another question has the choice");
    }
}
