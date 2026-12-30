using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2, a new jumbled solve that starts mixed (SolveMix.cs, SessionLifecycle.cs, SolveStartView).
// Plays back real host answers recorded by jmixed_answers.rs in host_jmixed_answers.json through SessionGate and SessionFeed.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2JumbleMixedTests() => new (string, Action)[]
    {
        ("K2JumbleNever1OnlyThisPressAndNeverTwice", K2JumbleNever1OnlyThisPressAndNeverTwice),
        ("K2JumbleNever2StatusMatchesCommitReceipt", K2JumbleNever2StatusMatchesCommitReceipt),
        ("K2JumbleNever3StopErrorCloseLeavesNothingStaged", K2JumbleNever3StopErrorCloseLeavesNothingStaged),
        ("K2JumbleNever4NoLetterCapOrAngleLeaks", K2JumbleNever4NoLetterCapOrAngleLeaks),
        ("K2JumbleNever5FrameThreadNeverWaits", K2JumbleNever5FrameThreadNeverWaits),
        ("K2JumbleNever6StandardMixUnchanged", K2JumbleNever6StandardMixUnchanged),
        ("K2JumbleTheStopButtonStandsWhileItDraws", K2JumbleTheStopButtonStandsWhileItDraws),
    };

    private const string K2JScramble = "jumble.scramble", K2JCommit = "jumble.word.commit", K2JStop = "job.stop", K2JUndo = "session.undo";

    // The window's gate and feed over the recorded real host answers for jumble.scramble.
    private sealed class K2JMixHost : ISessionHost, IMixHost
    {
        private const string DrawId = "91", PreviewId = "92", Place = "o8";
        private readonly Dictionary<string, JsonObject[]> cases = new();
        private readonly JsonObject[] steps;
        private readonly SessionFeed feed;
        private readonly SessionGate gate;
        private int at, sequence;
        private string state = "", jobs = """{"version":1,"jobs":[],"results":[]}""", receipts = """{"version":1,"oldest":1,"latest":0,"receipts":[]}""";
        private string? jobResult, previewResult;

        public readonly List<string> Calls = new();
        public readonly List<string> Args = new();
        public readonly List<string> Said = new();
        public readonly Dictionary<string, string> Refuses = new();
        // The commit takes long: it runs on beside the frame, and the host answers nothing until `Ends`.
        public bool Long;
        public bool Runs { get; private set; }
        private JsonObject? running;
        public void Ends(bool receipt = true) { string was = receipts; Shows(K2JCommit, running!); Runs = false; if (receipt) ((ISessionHost)this).Read(); else receipts = was; }
        public Func<string?, JsonObject, JsonObject>? Bends;
        public Func<string?, string?>? BendJobResult;
        public Func<string?, string?>? BendPreviewResult;
        public SolveMix? Mix;
        public string? Away { get; set; }
        public int Told, ProgressCalls;

        public K2JMixHost(string name)
        {
            foreach (var (key, value) in JsonNode.Parse(Read("tests/host_jmixed_answers.json"))!.AsObject())
            {
                JsonArray arr = value!.AsArray();
                string raw = value.ToJsonString();
                string? drawId = arr.FirstOrDefault(s => (string?)s!["row"] == K2JScramble)?["job"]?.ToJsonString();
                string? prevId = arr.FirstOrDefault(s => (string?)s!["row"] == K2MixPreview)?["job"]?.ToJsonString();
                if (drawId != null) raw = raw.Replace(drawId, DrawId, StringComparison.Ordinal);
                if (prevId != null) raw = raw.Replace(prevId, PreviewId, StringComparison.Ordinal);
                raw = Regex.Replace(raw, "\"opening\":\"o[0-9]+\"", $"\"opening\":\"{Place}\"")
                    .Replace("\"command ", $"\"{key} ", StringComparison.Ordinal)
                    .Replace("\"request ", $"\"{key} ", StringComparison.Ordinal);
                cases[key] = JsonNode.Parse(raw)!.AsArray().Select(step => step!.AsObject()).ToArray();
            }
            steps = cases[name];
            feed = new SessionFeed(LabRegistry(), () => "10:00");
            gate = new SessionGate(LabRegistry(), feed, this);
            feed.Received += receipt => Mix?.Take(receipt);
            feed.Said += (text, _) => Said.Add(text);
            Shows(null, steps[0]);
            ((ISessionHost)this).Read();
        }

        public SessionFeed Feed => feed;

        private void Shows(string? row, JsonObject step)
        {
            if (Bends is { } bends) step = bends(row, step.DeepClone().AsObject());
            receipts = Regex.Replace(step["receipts"]!.ToJsonString(), "\"sequence\":[0-9]+", _ => "\"sequence\":" + ++sequence);
            receipts = Regex.Replace(receipts, "\"latest\":[0-9]+", "\"latest\":" + sequence);
            state = step["state"]!.ToJsonString();
            jobs = step["jobs"]!.ToJsonString();
            if (step.TryGetPropertyValue("job_result", out JsonNode? jr) && jr != null) jobResult = jr.ToJsonString();
            if (step.TryGetPropertyValue("preview_result", out JsonNode? pr) && pr != null) previewResult = pr.ToJsonString();
            Answer = step["answer"]?.ToJsonString();
            Command = (string?)step["answer"]?["command"];
        }

        public bool Frame()
        {
            if (Runs || at + 1 >= steps.Length || steps[at + 1].ContainsKey("row")) return false;
            Shows(null, steps[++at]);
            ((ISessionHost)this).Read();
            return true;
        }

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
            Calls.Add(row); Args.Add(args);
            Equal(expect, Expect.Opening(Place), row + " is for another solve");
            Answer = Command = null;
            if (Refuses.TryGetValue(row, out string? why)) return (false, 0, why);
            int next = at + 1 < steps.Length && (string?)steps[at + 1]["row"] == row ? ++at : -1;
            JsonObject step = next >= 0 ? steps[next] : cases.Values.SelectMany(one => one).First(one => (string?)one["row"] == row);
            if (row != K2JScramble)
                Check(JsonNode.DeepEquals(JsonNode.Parse(args), step["args"]), $"{row} goes with {args}, and the host was sent {step["args"]!.ToJsonString()}");
            if (row == K2JScramble) at = Array.FindIndex(steps, one => (string?)one["row"] == row);
            if (Long && row == K2JCommit) { (running, state, Runs) = (step, "null", true); return (true, 0, null); }
            Shows(row, step);
            return (true, step["job"]!.GetValue<ulong>(), null);
        }

        public string? Opening => feed.Last?.Opening;
        public double Now { get; set; }
        public SentCall Send(string row, string args, UserEvent asked, string expect) => gate.Send(row, args, asked, expect);
        public HostPreview? Preview() => HostPreview.Read(state);
        public string? Held() => Away;
        public Func<SolveTold<SolveHistoryPage>?>? Heads;
        public SolveTold<SolveHistoryPage>? Head() => Heads?.Invoke();
        // Another window drew and staged the scramble, and went.
        public void Staged() { do { Shows((string?)steps[at + 1]["row"], steps[++at]); ((ISessionHost)this).Read(); } while (!steps[at + 1].ContainsKey("row")); }
        public void Tell() => Told++;

        public (ulong Done, ulong Total)? Progress(ulong job)
        {
            ProgressCalls++;
            return SolveMix.ReadProgress(jobs, job);
        }

        // The draw goes on: the same answer with another count.
        public void Draws(ulong done)
        {
            JsonNode all = JsonNode.Parse(jobs)!;
            foreach (JsonNode? entry in all["jobs"]!.AsArray()) if (entry!["progress"] is JsonObject at) at["done"] = done;
            jobs = all.ToJsonString();
        }

        public string? JobResult(string command, string request, string digest) =>
            BendJobResult != null ? BendJobResult(jobResult) : jobResult;

        public string? PreviewResult(ulong id) =>
            BendPreviewResult != null ? BendPreviewResult(previewResult) : previewResult;

        public void Run(SolveMix mix, int frames = 40)
        {
            for (int n = 0; n < frames && mix.Live; n++) { mix.Step(); Now += .3; Frame(); }
        }
    }

    private static (K2JMixHost Host, SessionLifecycle Life, SolveMix Mix, K2P2Host Solves) K2JMixBegin(string name = "mixed", MixWish? wish = null)
    {
        (K2P2Host solves, SessionLifecycle life) = K2P2Open();
        var host = new K2JMixHost(name);
        life.Mixer = host;
        Equal(life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter")).End, SolveEnd.Asked);
        SolveQuestion chosen = life.Choose(life.Question!, SessionLifecycle.Jumbling, wish ?? new MixWish(6, 7))
            ?? throw new InvalidOperationException("the jumbling choice is not taken");
        Check(chosen.Mix != null, "jumbling with mixed was dropped on the sheet");
        Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched);
        SolveMix mix = life.Mix ?? throw new InvalidOperationException("the new jumbled solve is not mixed");
        host.Mix = mix;
        Equal(host.Calls.Count, 0, "the press itself waits for the scramble");
        return (host, life, mix, solves);
    }

    // Never 1: A solve that was not made by this very press is mixed, or a solve is mixed twice.
    private static void K2JumbleNever1OnlyThisPressAndNeverTwice()
    {
        // Refused session.new never mixes the already-open solve.
        (K2P2Host solves, SessionLifecycle life) = K2P2Open();
        var host = new K2JMixHost("mixed"); life.Mixer = host;
        life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter"));
        SolveQuestion picked = life.Choose(life.Question!, SessionLifecycle.Jumbling, new MixWish(6, 7))!;
        Check(picked.Mix != null, "jumbling choice dropped");
        solves.Refuses = "KN5:io: no room";
        Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused);
        Equal(life.Mix, null, "refused new solve must not mix open solve");
        Equal(host.Calls.Count, 0);

        // Next session.new without Mixed mixes nothing.
        solves.Refuses = null;
        life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter"));
        life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press);
        Equal(life.Mix, null, "earlier jumble mix choice leaked to later solve");

        // Unsaved texts confirmation preserves Jumbling MixWish and shows exact two-part line.
        var window = new K2P2Window(); window.Text("let a = 1;"); life = window.Life; life.Mixer = new K2JMixHost("mixed");
        life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter"));
        life.Choose(life.Question!, SessionLifecycle.Jumbling, new MixWish());
        Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Asked);
        Equal(life.Mix, null);
        Check(life.Question!.Texts.Count == 1 && life.Question!.Lines.Contains("Mixed: 10,000 turns, then 1,000 jumble steps"),
            "unsaved texts question lost jumbling mix: " + string.Join(" | ", life.Question!.Lines));
        Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched);
        Check(life.Mix is { Live: true }, "jumbling mix lost across unsaved texts");

        // Second confirm press during mixing is refused, makes no second solve, and never mixes twice.
        (host, life, SolveMix mix, solves) = K2JMixBegin();
        Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused);
        Equal(solves.Rows.Count, 1, "two solves made");
        Check(ReferenceEquals(life.Mix, mix), "mix restarted");
        Check(!mix.Stop(), "stop before first step");
        mix.Step(); host.Now = SolveMix.Early / 2;
        Check(!mix.Stop() && mix.Live, "double click stopped jumble mix");
        host.Run(mix);
        Equal(mix.At, MixAt.Mixed, mix.Why ?? "");
        Equal(host.Calls.Count(r => r == K2JScramble), 1, "jumble.scramble sent twice");
        Equal(host.Calls.Count(r => r == K2JCommit), 1, "jumble.word.commit sent twice");
        int calls = host.Calls.Count;
        mix.Again(K2P2Press); mix.Step();
        Equal((host.Calls.Count, mix.At), (calls, MixAt.Mixed), "mixed jumbled solve mixed twice");

        // Switching solve drops the running mix; Reset/Practice never accept a jumble mix.
        (host, life, mix, solves) = K2JMixBegin(); mix.Step();
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume, SessionLifecycle.Reset, SessionLifecycle.Practice })
            Equal(life.Reason(row, @"C:\solves\two"), SessionServices.BusyWords, row);
        Equal(life.Reason(SessionLifecycle.Exit, null), null, "cannot close while mixing");
        solves.Opens(@"C:\solves\other", "so");
        Check(life.Follows(solves.Receipts(), out _), "the opening is not followed");
        Equal(life.Mix, null, "mix survived switch to another solve");
    }

    // Never 2: The window says "mixed" before the host's receipt of the commit, or says "solved" after it.
    private static void K2JumbleNever2StatusMatchesCommitReceipt()
    {
        (K2JMixHost host, SessionLifecycle life, SolveMix mix, _) = K2JMixBegin("mixed", new MixWish());
        Sequence(life.Mixing!.Lines, new[] { "10,000 turns, then 1,000 jumble steps" }, "initial wish line");
        // Bend host record so lengths and seed differ from wish — screen must show host record, never wish.
        host.BendJobResult = raw =>
        {
            if (raw == null) return null;
            JsonObject node = JsonNode.Parse(raw)!.AsObject();
            node["value"]!["scramble"]!["lattice_length"] = 9_999;
            node["value"]!["scramble"]!["length"] = 5;
            node["value"]!["scramble"]!["seed"] = 4_000_000_123;
            return node.ToJsonString();
        };
        // Step through draw, preview, show before commit: never Mixed, never "The solve is mixed".
        for (int i = 0; i < 6 && !host.Calls.Contains(K2JCommit); i++)
        {
            Check(mix.At != MixAt.Mixed, "said mixed before commit at step " + i);
            Check(life.Mixing?.Title == "Mixing", "wrong title before commit: " + life.Mixing?.Title);
            mix.Step(); host.Now += .3;
            if (!host.Calls.Contains(K2JCommit)) host.Frame();
        }
        Equal(mix.At, MixAt.Mixed, mix.Why ?? "");
        Sequence(host.Calls, new[] { K2JScramble, K2MixPreview, K2JCommit }, "real host call order");
        Equal(life.Mixing, null, "finished mix still asks");
        Equal(mix.Words, "9,999 turns, then 5 jumble steps, seed 4000000123", "must come from host record, not wish");
        // After commit, Stop and Leave never revert to "solved".
        host.Now = 60; int calls = host.Calls.Count;
        Check(!mix.Stop(), "stop after commit");
        mix.Leave();
        Equal((mix.At, host.Calls.Count), (MixAt.Mixed, calls), "leave after commit changed state");

        // Unknown commit outcome is neither "mixed" nor "still solved".
        (host, life, mix, _) = K2JMixBegin();
        host.Refuses[K2JCommit] = "KN5:unknown_outcome.commit_fate: the commit's end is not known";
        host.Run(mix);
        Equal(mix.At, MixAt.Unknown);
        Equal(life.Mixing!.Title, "It is not known whether the solve is mixed");
        Sequence(life.Mixing!.Answers, new[] { "[" + SessionLifecycle.Exit + "]", SessionLifecycle.CloseWord });
        calls = host.Calls.Count; mix.Again(K2P2Press); mix.Step();
        Equal(host.Calls.Count, calls, "unknown outcome offered second mix");

        // Lost commit receipt where host preview already says committed -> Mixed (never solved).
        (host, life, mix, _) = K2JMixBegin();
        host.Bends = (row, step) => { if (row == K2JCommit) step["receipts"]!["receipts"] = new JsonArray(); return step; };
        host.Run(mix);
        Equal(mix.At, MixAt.Mixed, "landed commit with lost receipt must say mixed");

        // Another control committed this preview right before Stop -> Mixed (never solved).
        (host, life, mix, _) = K2JMixBegin("stopped when shown");
        host.Bends = (row, step) =>
        {
            if (row == null && step["state"]!["presented"]!.GetValue<bool>())
                step["state"] = JsonNode.Parse("""{"computing":null,"end":{"code":null,"event":"e5","preview":92,"state":"committed"},"interval_ms":250,"origin":null,"presented":false,"preview":null,"remaining_ms":0,"sequence":null}""");
            return step;
        };
        for (int i = 0; i < 6 && mix.Live; i++) { mix.Step(); host.Now += .3; host.Frame(); if (host.Calls.Contains(K2MixPreview)) break; }
        host.Frame(); host.Frame(); host.Now = 2;
        mix.Stop();
        Equal(mix.At, MixAt.Mixed, "stop after external commit must not say solved");
    }

    // Never 3: A stop, an error or a closed solve leaves a staged scramble or a preview behind that a later press would commit.
    private static void K2JumbleNever3StopErrorCloseLeavesNothingStaged()
    {
        // 1. Stop during draw -> job.stop only (never session.undo of jumble.on).
        (K2JMixHost host, SessionLifecycle life, SolveMix mix, _) = K2JMixBegin("stopped at draw");
        mix.Step(); host.Frame(); host.Now = 1; mix.Step();
        Check(mix.Stop(), "stop during draw");
        Equal(mix.At, MixAt.Stopped);
        Sequence(host.Calls, new[] { K2JScramble, K2JStop }, "stop at draw");
        Equal(life.Mixing!.Title, "The solve is there and still solved");

        // 2. Race: draw finishes & commits right when Stop sends job.stop -> Take sees commit -> session.undo clears it!
        (host, life, mix, _) = K2JMixBegin("stopped at preview");
        mix.Step(); host.Frame(); // mid-draw
        host.Bends = (row, step) =>
        {
            if (row != K2JStop) return step;
            // Simulate job finishing just before job.stop landed: deliver the committed jumble.scramble receipt.
            JsonObject done = JsonNode.Parse(Read("tests/host_jmixed_answers.json"))!["stopped at preview"]![3]!.AsObject();
            string raw = done.ToJsonString();
            string drawId = Regex.Match(raw, "\"job\":([1-9][0-9]*)").Groups[1].Value;
            raw = Regex.Replace(raw.Replace(drawId, "91", StringComparison.Ordinal), "\"opening\":\"o[0-9]+\"", "\"opening\":\"o8\"");
            step["receipts"] = JsonNode.Parse(raw)!["receipts"]!.DeepClone();
            return step;
        };
        host.Now = 1;
        Check(mix.Stop(), "stop racing draw finish");
        Equal(mix.At, MixAt.Stopped);
        Sequence(host.Calls, new[] { K2JScramble, K2JStop, K2JUndo }, "race must undo newly staged scramble");

        // 3. Stop during preview computing & when preview shown -> cancel preview + session.undo.
        foreach (var (name, stopAfterFrames) in new[] { ("stopped at preview", 0), ("stopped when shown", 2) })
        {
            (host, life, mix, _) = K2JMixBegin(name);
            while (!host.Calls.Contains(K2MixPreview)) { mix.Step(); host.Now += .3; host.Frame(); }
            for (int f = 0; f < stopAfterFrames; f++) { host.Frame(); }
            host.Now = 2;
            Check(mix.Stop(), name);
            Equal(mix.At, MixAt.Stopped, name);
            Sequence(host.Calls, new[] { K2JScramble, K2MixPreview, K2MixCancel, K2JUndo }, name);
            Equal(life.Mixing!.Title, "The solve is there and still solved", name);
            Check(!host.Calls.Contains(K2JCommit), name + " committed");
        }

        // 4. Window close (Leave) at draw and at preview leaves nothing behind.
        (host, life, mix, _) = K2JMixBegin("stopped at draw");
        mix.Step(); host.Frame(); mix.Leave();
        Equal(mix.At, MixAt.Stopped); Sequence(host.Calls, new[] { K2JScramble, K2JStop }, "close at draw");
        (host, life, mix, _) = K2JMixBegin("stopped when shown");
        while (!host.Calls.Contains(K2MixPreview)) { mix.Step(); host.Now += .3; host.Frame(); }
        host.Frame(); mix.Leave();
        Equal(mix.At, MixAt.Stopped); Sequence(host.Calls, new[] { K2JScramble, K2MixPreview, K2MixCancel, K2JUndo }, "close at preview");

        // 5. Errors at every step clean up staged scramble & preview; retrying via Again succeeds.
        var faults = new (string Name, Action<K2JMixHost> Breaks, bool ExpectUndo)[]
        {
            ("draw refused", h => h.Refuses[K2JScramble] = "KN5:input.range: a scramble has 1 to 10,000 turns", false),
            ("job result missing scramble", h => h.BendJobResult = _ => """{"version":1,"stale":false,"dropped":false,"value":{}}""", true),
            ("preview refused", h => h.Refuses[K2MixPreview] = "KN5:input.word: refused", true),
            ("preview result missing commit_args", h => h.BendPreviewResult = _ => """{"type":"preview","preview":92,"stale":false,"value":{"id":92}}""", true),
            ("commit refused", h => h.Refuses[K2JCommit] = "KN5:stale.no_fresh_preview: no preview", true),
        };
        foreach (var (name, breaks, expectUndo) in faults)
        {
            (host, life, mix, _) = K2JMixBegin(); breaks(host); host.Run(mix);
            Equal(mix.At, MixAt.Failed, name);
            Equal(host.Calls[^1] == K2JUndo, expectUndo, name + ": " + string.Join(", ", host.Calls));
            Equal(mix.Left, null, name);
            Equal(life.Mixing!.Title, "The solve is there and still solved", name);
            Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.MixWord, SessionLifecycle.CloseWord }, name);
        }

        // 6. If clearing (session.undo) fails, Left reports it and Again clears first before staging anew.
        (host, life, mix, _) = K2JMixBegin();
        host.Refuses[K2MixPreview] = "no"; host.Refuses[K2JUndo] = "disk full";
        host.Run(mix);
        Equal(mix.At, MixAt.Failed);
        Check(life.Mixing!.Lines.Any(l => l.Contains("disk full", StringComparison.Ordinal)), "failed clear hidden");
        host.Refuses.Clear();
        int before = host.Calls.Count;
        mix.Again(K2P2Press); host.Run(mix);
        Equal(host.Calls[before], K2JUndo, "Again must clear leftover staged scramble first");
        Equal(mix.At, MixAt.Mixed, mix.Why ?? "");
    }

    // Never 4: A letter, a cap or an angle of the scramble reaches the screen, a tooltip, the log or the event file.
    private static void K2JumbleNever4NoLetterCapOrAngleLeaks()
    {
        (K2JMixHost host, SessionLifecycle life, SolveMix mix, _) = K2JMixBegin();
        // Inject secret letter/cap/angle/matrix fields into host answers to verify the window never forwards them.
        const string SecretRot = "c600-rot-1|SECRET_LEAK", SecretAngle = "0.785398163397";
        host.BendJobResult = raw =>
        {
            if (raw == null) return null;
            JsonObject node = JsonNode.Parse(raw)!.AsObject();
            node["value"]!["secret_letters"] = SecretRot;
            node["value"]!["secret_cap"] = "cap_599";
            node["value"]!["secret_angle"] = SecretAngle;
            return node.ToJsonString();
        };
        var seen = new List<string>();
        void Collect()
        {
            seen.Add(mix.Words!);
            if (mix.Held != null) seen.Add(mix.Held);
            if (mix.Why != null) seen.Add(mix.Why);
            if (mix.Left != null) seen.Add(mix.Left);
            if (life.Mixing is { } q) { seen.Add(q.Title); seen.AddRange(q.Lines); seen.AddRange(q.Answers); }
        }
        Collect();
        for (int i = 0; i < 20 && mix.Live; i++) { mix.Step(); host.Now += .3; Collect(); host.Frame(); Collect(); }
        Equal(mix.At, MixAt.Mixed, mix.Why ?? "");
        seen.AddRange(host.Said);
        seen.AddRange(host.Feed.Console.Console);
        foreach (string text in seen)
        {
            foreach (string forbidden in new[] { SecretRot, "cap_599", SecretAngle, "c600-rot-1|", "\"matrix\"", "\"rotations\"" })
                Check(!text.Contains(forbidden, StringComparison.Ordinal), "leaked to screen/log: " + text);
        }

        // Recorded host answers themselves leak zero letters/matrices/rotations.
        string recorded = Read("tests/host_jmixed_answers.json");
        foreach (string forbidden in new[] { "c600-rot-1|", "\"matrix\"", "\"rotations\"" })
            Check(!recorded.Contains(forbidden, StringComparison.Ordinal), "recorded host answers leaked " + forbidden);

        // If preview_result ever tries to supply explicit letters array instead of opaque scramble ref, SolveMix refuses it!
        (host, life, mix, _) = K2JMixBegin();
        host.BendPreviewResult = raw =>
        {
            if (raw == null) return null;
            JsonObject node = JsonNode.Parse(raw)!.AsObject();
            node["value"]!["commit_args"]!["letters"] = JsonNode.Parse("""[{"cap":0,"letter":{}}]""");
            return node.ToJsonString();
        };
        host.Run(mix);
        Equal(mix.At, MixAt.Failed, "explicit letters array in commit_args must be refused");
        Check(!host.Calls.Contains(K2JCommit), "must not commit non-opaque letters");

        // View & model source: "Jumble steps" label present, no literal orbit like "O00", EventLog writes no scramble letters.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        string model = Repo("tools/looklab/app/Chrome/Model/SolveMix.cs");
        Check(model.Contains("Jumble steps", StringComparison.Ordinal), "SolveMix lacks Jumble steps label");
        Check(!model.Contains("O00", StringComparison.Ordinal) && !adapter.Contains("O00", StringComparison.Ordinal), "literal example orbit");
        string eventLog = Repo(K2P2Source + "EventLog.cs");
        Check(!eventLog.Contains("scramble", StringComparison.OrdinalIgnoreCase), "EventLog should not log scramble contents");
    }

    // Never 5: The frame thread waits for the draw, the preview or the commit.
    private static void K2JumbleNever5FrameThreadNeverWaits()
    {
        (K2JMixHost host, SessionLifecycle life, SolveMix mix, _) = K2JMixBegin();
        // Frame 1: sends only jumble.scramble and returns immediately.
        mix.Step();
        Sequence(host.Calls, new[] { K2JScramble }, "frame 1 must only start draw");
        Check(mix.Live, "mix must remain live while draw runs");

        // 100 frames while draw runs on worker: zero Send calls; progress from m6h_jobs shown and throttled.
        host.Frame(); // progress frame (5,000 of 10,006)
        int beforeProgress = host.ProgressCalls;
        for (int n = 0; n < 100; n++) { mix.Step(); host.Now += .016; }
        Equal(host.Calls.Count, 1, "frame thread sent calls while draw was running");
        Check(host.ProgressCalls - beforeProgress is > 0 and < 15, $"progress poll not throttled: {host.ProgressCalls - beforeProgress}");
        Check(life.Mixing!.Lines.Any(l => l.Contains("5,000", StringComparison.Ordinal) && l.Contains("10,006", StringComparison.Ordinal)),
            "m6h_jobs progress not shown: " + string.Join(" | ", life.Mixing!.Lines));

        // Draw completes -> next frame transitions Draw->Preview, following frame sends only operation.preview.
        host.Frame();
        mix.Step();
        Equal(host.Calls.Count, 1, "draw completion frame does not also send preview");
        mix.Step();
        Sequence(host.Calls, new[] { K2JScramble, K2MixPreview }, "next frame starts preview only");

        // 100 frames while preview computes: zero Send calls.
        for (int n = 0; n < 100; n++) { mix.Step(); host.Now += .016; }
        Equal(host.Calls.Count, 2, "frame thread sent calls while preview was computing");
        Check(mix.Live && mix.Held == null, "computing preview marked held");

        // Preview ready but settling -> zero Send calls; once settled -> sends jumble.word.commit.
        host.Frame(); // ready, not presented
        host.Bends = (_, step) => { step["state"]!["remaining_ms"] = 120; return step; };
        host.Frame(); mix.Step();
        Equal(host.Calls.Count, 2, "committed during settle interval");
        host.Bends = null;
        host.Frame(); mix.Step();
        Sequence(host.Calls, new[] { K2JScramble, K2MixPreview, K2JCommit }, "final commit");
        Equal(mix.At, MixAt.Mixed);

        // Neither SolveMix nor MixHost uses any blocking/waiting construct on the frame thread.
        string model = Repo("tools/looklab/app/Chrome/Model/SolveMix.cs");
        string mixHost = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Split("class MixHost")[1].Split("private sealed class SolveHost")[0];
        foreach (string waits in new[] { "Sleep", "Task", "await", "while (", "for (", ".Wait(", "Join(", "Thread." })
        {
            Check(!model.Contains(waits, StringComparison.Ordinal), "SolveMix waits: " + waits);
            Check(!mixHost.Contains(waits, StringComparison.Ordinal), "MixHost waits: " + waits);
        }
    }

    // Never 6: The standard puzzle's mix changes: its recorded answers and its tests stay as they are.
    private static void K2JumbleNever6StandardMixUnchanged()
    {
        // Standard recorded answers JSON is byte-for-byte unchanged.
        byte[] bytes = File.ReadAllBytes(FileAt("tests/host_mixed_answers.json"));
        string sha = Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
        Equal(sha, "bff3c6dd2611b7bdd8204e1d0553fa26f9dfcb2756d0a622be17606ab53f3fc1", "host_mixed_answers.json changed");

        // One SolveMix class serves both puzzles through a small table of the two ways.
        string model = Repo("tools/looklab/app/Chrome/Model/SolveMix.cs");
        Equal(Regex.Matches(model, @"\bclass SolveMix\b").Count, 1, "SolveMix class was copied");
        Check(model.Contains("session.scramble", StringComparison.Ordinal) && model.Contains("jumble.scramble", StringComparison.Ordinal),
            "SolveMix must define both ways in its table");
        Check(LabRegistry().Commands.ContainsKey(K2JScramble) && LabRegistry().Commands.ContainsKey(K2JCommit),
            "registry lacks jumble scramble/commit rows");

        // Standard mix still produces identical calls and words.
        (K2MixHost stdHost, SessionLifecycle stdLife, SolveMix stdMix, _) = K2MixBegin();
        stdHost.Run(stdMix);
        Equal(stdMix.At, MixAt.Mixed);
        Equal(stdMix.Words, "1,000 turns, seed 7");
        Equal(stdLife.Mixing, null);
        Sequence(stdHost.Calls, new[] { K2MixScramble, K2MixPreview, K2MixCommit, K2MixClear });
    }

    // A button acts on the release: one that is built anew between press and release never does.
    private static void K2JumbleTheStopButtonStandsWhileItDraws()
    {
        (K2JMixHost host, SessionLifecycle life, SolveMix mix, _) = K2JMixBegin();
        mix.Step(); host.Frame();
        var seen = new List<SolveQuestion>();
        foreach (ulong done in new ulong[] { 5000, 6000, 7000 })
        {
            host.Draws(done);
            for (int n = 0; n < 20; n++) { mix.Step(); host.Now += .016; }
            seen.Add(life.Mixing!);
        }
        Check(seen[0].Lines.Count > 0 && !seen[1].Lines.SequenceEqual(seen[2].Lines), "the count did not go on");
        Check(seen[1].OnlyLinesOf(seen[0]) && seen[2].OnlyLinesOf(seen[1]), "a count builds the buttons anew");
        SolveQuestion last = seen[2];
        Check(!last.OnlyLinesOf(null) && !last.OnlyLinesOf(last with { Title = "Other" }) && !last.OnlyLinesOf(last with { Row = "other" })
            && !last.OnlyLinesOf(last with { Answers = new[] { "Close" } }) && !last.OnlyLinesOf(last with { Puzzle = "jumble-on" }), "another question keeps the old buttons");
        string sheet = File.ReadAllText(Path.Combine(Root, "renderer/shell/project/ShellAdapters.Lifecycle.cs"));
        string ask = sheet.Split("    public void Ask(SolveQuestion question)")[1].Split("RemoveChild")[0];
        Check(ask.Contains("question.OnlyLinesOf(_question)", StringComparison.Ordinal) && ask.Contains("return;", StringComparison.Ordinal), "the sheet takes its buttons away first");
    }
}
