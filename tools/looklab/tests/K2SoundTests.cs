#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// Tests for SoundSet (SOUND.3 to .5, SOUND.10, SOUND.12, SOUND.16), in the form of K2SmTests.cs.
// Program.cs registers this list once and provides Equal, Check, Sequence, Near and Refuse.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2SoundTests() => new (string, Action)[]
    {
        ("SOUND3WrittenLineWalksAndWraps", SOUND3WrittenLineWalksAndWraps),
        ("SOUND3WrittenLineResetsAfterFourSecondsOfRest", SOUND3WrittenLineResetsAfterFourSecondsOfRest),
        ("SOUND3RandomNeverRepeatsTwiceRunning", SOUND3RandomNeverRepeatsTwiceRunning),
        ("SOUND3CommitFollowsLastPreviewModulo", SOUND3CommitFollowsLastPreviewModulo),
        ("SOUND3APreviewIsForgottenOnceCommittedOrDropped", SOUND3APreviewIsForgottenOnceCommittedOrDropped),
        ("SOUND5FrequentSoundsAttenuateAndFloor", SOUND5FrequentSoundsAttenuateAndFloor),
        ("SOUND5FrequentPitchWandersWithinFourTenthsPercent", SOUND5FrequentPitchWandersWithinFourTenthsPercent),
        ("SOUND5TurnTailFadeAndCallOptions", SOUND5TurnTailFadeAndCallOptions),
        ("SOUND10StepTurnAtOnceAndFirstFinishedAfter450ms", SOUND10StepTurnAtOnceAndFirstFinishedAfter450ms),
        ("SOUND10RewardWithinThreeSecondsWaitsUntilFirstEnds", SOUND10RewardWithinThreeSecondsWaitsUntilFirstEnds),
        ("SOUND12RateLimitThinsAbove25PerSecondAndHoldsLine", SOUND12RateLimitThinsAbove25PerSecondAndHoldsLine),
        ("SOUND16MissingSoundIsSilentAndBadJsonRefused", SOUND16MissingSoundIsSilentAndBadJsonRefused),
        ("SOUND2TheSixSetsAreReadAndHaveEveryName", SOUND2TheSixSetsAreReadAndHaveEveryName),
        ("SOUND8TableVersion2CuesOrderAndRefusals", SOUND8TableVersion2CuesOrderAndRefusals),
        ("SOUND9PreviewsDraggingAndLookingAreSilentByDefault", SOUND9PreviewsDraggingAndLookingAreSilentByDefault),
        ("SOUND10NeverTwoSoundsAtOnceAndUndoneStepCancelsDelayedReward", SOUND10NeverTwoSoundsAtOnceAndUndoneStepCancelsDelayedReward),
        ("SOUND12ThinningReplayHalfLevelAndSingleJumpSound", SOUND12ThinningReplayHalfLevelAndSingleJumpSound),
        ("SOUND6TwentyFourVoicesStealOldestFrequentNeverRewardAndFiveBuses", SOUND6TwentyFourVoicesStealOldestFrequentNeverRewardAndFiveBuses),
        ("SOUND7HushFadesWith8msTauStopsAt50msAndMissingDeviceRetries", SOUND7HushFadesWith8msTauStopsAt50msAndMissingDeviceRetries),
        ("SOUND13BackgroundMinimizedAndWrittenMediaGateAndHushVoices", SOUND13BackgroundMinimizedAndWrittenMediaGateAndHushVoices),
        ("SOUND6NoFrameThreadFileReadDeviceVolumeChangeOrChangedSetFiles", SOUND6NoFrameThreadFileReadDeviceVolumeChangeOrChangedSetFiles),
    };

    // What stands in the repository: the six styles' own files, each with the same 22 names (SOUND.2).
    private static void SOUND2TheSixSetsAreReadAndHaveEveryName()
    {
        string styles = System.IO.Path.Combine(Root, "tools", "looklab", "data", "design", "styles"); string[]? names = null; int files = 0;
        foreach (string id in new[] { "graphite", "graphite-expanded", "graphite-bold", "paper", "paper-expanded", "paper-bold" })
        {
            SoundSetData set = SoundSetData.Read(System.IO.File.ReadAllText(System.IO.Path.Combine(styles, id, "sounds.json")));
            string[] own = set.Sounds.Keys.OrderBy(name => name, StringComparer.Ordinal).ToArray(); names ??= own;
            Equal(set.Style, id, "the set says another style"); Equal(own.Length, 22, id + ", names"); Sequence(own, names, id + ", other names");
            foreach (SoundClip clip in set.Sounds.Values.SelectMany(one => one.Files)) { files++; Check(System.IO.File.Exists(System.IO.Path.Combine(styles, id, clip.File)), id + " has no " + clip.File); }
        }
        Equal(files, 308, "the files of the six sets");
    }

    // Minimal valid sounds.json fixture matching graphite's turn/grow lines and no take line.
    private static string SampleSoundsJson(int previewVariants = 2, int rewardMs = 4200)
    {
        string Files(string name, int count, int ms = 250) =>
            string.Join(",", Enumerable.Range(0, count).Select(i =>
                $$"""{"file":"sounds/{{name}}-{{i}}.ogg","sha256":"{{new string('a', 64)}}","ms":{{ms}}}"""));

        return $$"""
        {
          "format": "magic600-style-sounds",
          "version": 1,
          "style": "graphite",
          "sounds": {
            "commit": {"variants": 2, "files": [{{Files("commit", 2)}}]},
            "done": {"variants": 1, "files": [{{Files("done", 1)}}]},
            "drop": {"variants": 2, "files": [{{Files("drop", 2)}}]},
            "grow": {"variants": 6, "files": [{{Files("grow", 6)}}]},
            "preview": {"variants": {{previewVariants}}, "files": [{{Files("preview", previewVariants)}}]},
            "reward": {"variants": 1, "files": [{{Files("reward", 1, rewardMs)}}]},
            "settle": {"variants": 3, "files": [{{Files("settle", 3)}}]},
            "small-reward": {"variants": 1, "files": [{{Files("small-reward", 1, 1200)}}]},
            "stop": {"variants": 3, "files": [{{Files("stop", 3)}}]},
            "take": {"variants": 4, "files": [{{Files("take", 4)}}]},
            "turn": {"variants": 9, "files": [{{Files("turn", 9)}}]}
          },
          "lines": {
            "grow": [0, 1, 2, 3, 4, 1, 3, 5],
            "turn": [0, 3, 5, 4, 1, 6, 7, 3, 2, 4, 5, 6, 1, 3, 8, 4]
          }
        }
        """;
    }

    private static void SoundNear(double actual, double expected, double tolerance, string why) =>
        Check(Math.Abs(actual - expected) <= tolerance, $"{why}: got {actual}, expected {expected}");

    private static (SoundSet Set, Action<double> Wait) MakeSoundSet(
        string? json = null,
        Func<double>? random = null)
    {
        double now = 100.0;
        SoundSetData data = SoundSetData.Read(json ?? SampleSoundsJson());
        return (new SoundSet(data, () => now, random ?? (() => 0.5)), seconds => now += seconds);
    }

    // A name with a written line walks along it, one entry a call, and wraps back to the beginning.
    // Separate lines (turn and grow) keep independent positions.
    private static void SOUND3WrittenLineWalksAndWraps()
    {
        (SoundSet set, Action<double> wait) = MakeSoundSet();
        int[] expectedTurn = { 0, 3, 5, 4, 1, 6, 7, 3, 2, 4, 5, 6, 1, 3, 8, 4, 0, 3 };
        var gotTurn = new List<int>();
        foreach (int _ in expectedTurn)
        {
            wait(0.2);
            gotTurn.Add(set.Choose("turn")!.Variant);
        }
        Sequence(gotTurn, expectedTurn, "turn does not walk and wrap its written line");

        int[] expectedGrow = { 0, 1, 2, 3 };
        var gotGrow = new List<int>();
        foreach (int _ in expectedGrow)
        {
            wait(0.2);
            gotGrow.Add(set.Choose("grow")!.Variant);
        }
        Sequence(gotGrow, expectedGrow, "grow does not walk its own line");
    }

    // A written line continues at exactly 4.0 seconds and begins again after more than 4.0 seconds of rest.
    private static void SOUND3WrittenLineResetsAfterFourSecondsOfRest()
    {
        (SoundSet set, Action<double> wait) = MakeSoundSet();
        Equal(set.Choose("turn")!.Variant, 0, "first note of line");
        wait(4.0);
        Equal(set.Choose("turn")!.Variant, 3, "exactly 4.0 s rest reset the line");
        wait(2.5);
        Equal(set.Choose("grow")!.Variant, 0, "grow started wrong");
        wait(1.6); // 4.1 s since last turn
        Equal(set.Choose("turn")!.Variant, 0, "more than 4 s of rest did not reset the line");
        wait(0.2);
        Equal(set.Choose("turn")!.Variant, 3, "line did not advance after reset");
    }

    // Any name without a written line picks a random variant, never the same twice running; a single variant always picks 0.
    private static void SOUND3RandomNeverRepeatsTwiceRunning()
    {
        // Even a constant zero random source must never repeat the same variant twice in a row.
        (SoundSet set, _) = MakeSoundSet(random: () => 0.0);
        int prevTake = set.Choose("take")!.Variant;
        for (int n = 0; n < 12; n++)
        {
            int next = set.Choose("take")!.Variant;
            Check(next != prevTake, "take repeated variant " + next);
            Check(next is >= 0 and < 4, "take variant out of range");
            prevTake = next;
        }

        // Two-variant sound strictly alternates.
        int[] drops = Enumerable.Range(0, 6).Select(_ => set.Choose("drop")!.Variant).ToArray();
        Sequence(drops, new[] { 0, 1, 0, 1, 0, 1 }, "two-variant sound repeated");

        // Single-variant sound always picks 0.
        Equal(set.Choose("done")!.Variant, 0, "single variant is not 0");
        Equal(set.Choose("done")!.Variant, 0, "single variant changed");
    }

    // commit takes the variant of the last preview modulo its number; before any preview it uses random without repeat.
    private static void SOUND3CommitFollowsLastPreviewModulo()
    {
        (SoundSet set, _) = MakeSoundSet(SampleSoundsJson(previewVariants: 5), random: () => 0.0);
        // Before any preview, commit picks randomly without repeating.
        int c0 = set.Choose("commit")!.Variant;
        int c1 = set.Choose("commit")!.Variant;
        Check(c0 != c1, "commit before preview repeated");

        // Sweep previews and check commit == preview % 2.
        double[] picks = { 0.7, 0.2, 0.99, 0.5 };
        int idx = 0;
        (SoundSet modSet, _) = MakeSoundSet(SampleSoundsJson(previewVariants: 5), random: () => picks[idx++ % picks.Length]);
        for (int n = 0; n < 4; n++)
        {
            int p = modSet.Choose("preview")!.Variant;
            Equal(modSet.Choose("commit")!.Variant, p % 2, "commit did not follow preview modulo 2");
        }
    }

    // A commit closes what the preview left open: the next commits without a preview are random again and never the same twice running.
    // A preview that is dropped leaves nothing open either.
    private static void SOUND3APreviewIsForgottenOnceCommittedOrDropped()
    {
        (SoundSet set, _) = MakeSoundSet(SampleSoundsJson(previewVariants: 5), random: () => 0.0);
        int p = set.Choose("preview")!.Variant;
        Equal(set.Choose("commit")!.Variant, p % 2, "the commit after a preview does not follow it");
        int[] after = Enumerable.Range(0, 4).Select(_ => set.Choose("commit")!.Variant).ToArray();
        Check(after.Zip(after.Skip(1)).All(two => two.First != two.Second) && after[0] != p % 2, $"commits without a preview still sound like the committed one: {string.Join(",", after)} after {p % 2}");

        (SoundSet dropped, _) = MakeSoundSet(SampleSoundsJson(previewVariants: 5), random: () => 0.0);
        int c = dropped.Choose("commit")!.Variant; int q = dropped.Choose("preview")!.Variant; dropped.Choose("drop");
        int[] next = Enumerable.Range(0, 3).Select(_ => dropped.Choose("commit")!.Variant).ToArray();
        Check(next.Zip(next.Skip(1)).All(two => two.First != two.Second) && next[0] != c, $"commits after a dropped preview sound like it: {string.Join(",", next)} after {c}, preview {q}");
    }

    // take, turn, stop, settle and grow each sound at max(.3, .88^n) of their level, n in the last 2.5 seconds.
    private static void SOUND5FrequentSoundsAttenuateAndFloor()
    {
        (SoundSet set, Action<double> wait) = MakeSoundSet();
        string[] five = { "take", "turn", "stop", "settle", "grow" };
        for (int n = 0; n < 20; n++)
        {
            SoundPlay play = set.Choose(five[n % five.Length])!;
            double want = Math.Max(0.3, Math.Pow(0.88, n));
            SoundNear(play.Level, want, 1e-9, $"frequent sound {n} level");
            wait(0.05);
        }
        // Non-frequent sounds stay at full level and do not add to the window.
        SoundNear(set.Choose("done")!.Level, 1.0, 1e-9, "non-frequent sound attenuated");
        // After more than 2.5 seconds, the window empties and level returns to 1.0.
        wait(2.6);
        SoundNear(set.Choose("turn")!.Level, 1.0, 1e-9, "frequent window did not expire after 2.5 s");
    }

    // The five frequent sounds wander in pitch by at most 0.4 %; other sounds keep exact pitch.
    private static void SOUND5FrequentPitchWandersWithinFourTenthsPercent()
    {
        double u = 0.0;
        (SoundSet set, _) = MakeSoundSet(random: () => u);
        SoundNear(set.Choose("turn")!.Pitch, 0.996, 1e-9, "minimum wander is not -0.4 %");
        u = 0.5;
        SoundNear(set.Choose("stop")!.Pitch, 1.0, 1e-9, "midpoint wander is not 1.0");
        u = 1.0;
        SoundNear(set.Choose("grow", new SoundOptions(Pitch: 2.0))!.Pitch, 2.0 * 1.004, 1e-9, "maximum wander is not +0.4 %");
        SoundNear(set.Choose("done", new SoundOptions(Pitch: 1.5))!.Pitch, 1.5, 1e-9, "non-frequent sound wandered");
    }

    // A new turn fades the tail of the one before from .02 s with tau .07 s; options map place*0.7, softer, pitch, delay.
    private static void SOUND5TurnTailFadeAndCallOptions()
    {
        (SoundSet set, _) = MakeSoundSet();
        SoundPlay first = set.Choose("turn", new SoundOptions(Place: -1.0, Softer: 0.25, Pitch: 1.1, Delay: 0.12))!;
        Equal(first.CutsPrevious, null, "first turn should not cut a previous turn");
        SoundNear(first.Pan, -0.7, 1e-9, "place is not scaled by 0.7");
        SoundNear(first.Level, 0.75, 1e-9, "softer did not reduce level");
        SoundNear(first.Delay, 0.12, 1e-9, "delay was lost");

        SoundPlay second = set.Choose("turn", new SoundOptions(Place: 2.0))!;
        Equal(second.CutsPrevious, new TailFade(0.02, 0.07), "second turn did not specify tail fade");
        SoundNear(second.Pan, 0.7, 1e-9, "place was not clamped before scaling");

        SoundNear(SoundSet.TurnTailGain(0.0), 1.0, 1e-9, "tail faded before 0.02 s");
        SoundNear(SoundSet.TurnTailGain(0.02), 1.0, 1e-9, "tail faded at 0.02 s");
        SoundNear(SoundSet.TurnTailGain(0.09), Math.Exp(-1.0), 1e-9, "tail time constant is not 0.07 s");
    }

    // One step plays its turn at once; what it finished follows 450 ms later, only the first in table order.
    // A whole solve follows after solve.still when given.
    private static void SOUND10StepTurnAtOnceAndFirstFinishedAfter450ms()
    {
        (SoundSet set, Action<double> wait) = MakeSoundSet();
        IReadOnlyList<SoundPlay> step = set.ChooseStep("turn", new[] { "reward", "small-reward" });
        Equal(step.Count, 2, "step must emit turn plus one finished sound");
        Equal(step[0].Name, "turn", "first sound of step is not turn");
        SoundNear(step[0].Delay, 0.0, 1e-9, "turn did not sound at once");
        Equal(step[1].Name, "reward", "did not pick first finished sound in table order");
        SoundNear(step[1].Delay, 0.45, 1e-9, "finished sound did not follow 450 ms later");

        wait(10.0);
        IReadOnlyList<SoundPlay> whole = set.ChooseStep("turn", new[] { "reward" }, solveStillSeconds: 0.9, isWholeSolve: true);
        SoundNear(whole[1].Delay, 0.9, 1e-9, "whole solve did not wait for solve.still");
    }

    // A reward that follows another within three seconds waits until the first has ended.
    private static void SOUND10RewardWithinThreeSecondsWaitsUntilFirstEnds()
    {
        (SoundSet set, Action<double> wait) = MakeSoundSet(SampleSoundsJson(rewardMs: 4200));
        SoundPlay first = set.Choose("reward")!;
        SoundNear(first.Delay, 0.0, 1e-9, "first reward delayed");

        wait(2.0); // within 3 s; first ends at t0 + 4.2 s, so 2.2 s remain
        SoundPlay second = set.Choose("reward")!;
        SoundNear(second.Delay, 2.2, 1e-9, "second reward within 3 s did not wait for first to end");

        // After more than 3 s from the second reward's scheduled start (t0 + 4.2), a third starts without waiting.
        wait(5.3); // now at t0 + 7.3 -> 3.1 s after second's start (t0 + 4.2)
        SoundPlay third = set.Choose("reward")!;
        SoundNear(third.Delay, 0.0, 1e-9, "reward after more than 3 s waited unnecessarily");
    }

    // More than 25 commits a second are thinned to 25, and the line advances once per sound heard.
    // Replay turns play at half level.
    private static void SOUND12RateLimitThinsAbove25PerSecondAndHoldsLine()
    {
        (SoundSet set, Action<double> wait) = MakeSoundSet();
        var heard = new List<SoundPlay>();
        for (int i = 0; i < 50; i++)
        {
            SoundPlay? play = set.ChooseCommit("turn");
            if (play != null) heard.Add(play);
            wait(0.02); // 50 commits per second over 1.0 s
        }
        Equal(heard.Count, 25, "50 commits/s was not thinned to 25");

        int[] line = { 0, 3, 5, 4, 1, 6, 7, 3, 2, 4, 5, 6, 1, 3, 8, 4 };
        int[] expectedVariants = Enumerable.Range(0, 25).Select(i => line[i % line.Length]).ToArray();
        Sequence(heard.Select(p => p.Variant), expectedVariants, "thinned commits advanced the line");

        wait(5.0);
        SoundPlay replay = set.ChooseReplayTurn()!;
        SoundNear(replay.Level, 0.5, 1e-9, "replay turn is not at half level");
    }

    // A style without a file for a name is silent there; invalid sounds.json is refused.
    private static void SOUND16MissingSoundIsSilentAndBadJsonRefused()
    {
        (SoundSet set, _) = MakeSoundSet();
        Equal(set.Choose("nonexistent"), null, "missing sound was not silent");

        Refuse(() => SoundSetData.Read(""), "empty");
        Refuse(() => SoundSetData.Read(SampleSoundsJson().Replace("magic600-style-sounds", "other")), "format");
        Refuse(() => SoundSetData.Read(SampleSoundsJson().Replace("\"version\": 1", "\"version\": 2")), "version");
        Refuse(() => SoundSetData.Read(SampleSoundsJson().Replace("\"variants\": 2", "\"variants\": 3")), "variants");
        Refuse(() => SoundSetData.Read(SampleSoundsJson().Replace("8, 4]", "9, 4]")), "0 to 8");
        Refuse(() => SoundSetData.Read(SampleSoundsJson().Replace("\"grow\": [", "\"unknown\": [")), "not in sounds");
    }

    private static SoundSetData GraphiteSoundSet() =>
        SoundSetData.Read(File.ReadAllText(Path.Combine(Root, "tools", "looklab", "data", "design", "styles", "graphite", "sounds.json")));

    private static (Sounds Sounds, SoundVoices Voices, Action<double> Wait, Func<double> Clock) MakeLiveSounds(
        SoundTable? table = null,
        SoundSetData? set = null)
    {
        double now = 100.0;
        var voices = new SoundVoices(() => now) { Set = set ?? GraphiteSoundSet() };
        var sounds = new Sounds(table ?? SmTable(), voices, () => now, () => 0.5);
        void Wait(double dt)
        {
            now += dt;
            voices.Tick();
        }
        return (sounds, voices, Wait, () => now);
    }

    // SOUND.8, SOUND.11: version 2 table names all 22 sounds, checks/searches are silent in every setting, and invalid tables are refused.
    private static void SOUND8TableVersion2CuesOrderAndRefusals()
    {
        SoundTable table = SmTable();
        Equal(table.Version, 2, "sound-events.json must be version 2");
        SoundSetData graphite = GraphiteSoundSet();
        string[] expected22 = graphite.Sounds.Keys.OrderBy(k => k, StringComparer.Ordinal).ToArray();
        string[] tableSounds = table.Events.Select(e => e.Sound).Distinct(StringComparer.Ordinal).OrderBy(k => k, StringComparer.Ordinal).ToArray();
        Sequence(tableSounds, expected22, "table version 2 must cover every one of the 22 sounds");

        string[] defaultOn = { "cue.jumble_twist", "cue.milestone", "cue.orbit", "cue.task", "cue.twist", "cue.whole" };
        string[] defaultOff = { "cue.fault", "cue.filter", "cue.find", "cue.grow", "cue.hand", "cue.history", "cue.lock", "cue.next", "cue.preview", "cue.ready", "cue.refused", "cue.room", "cue.strip" };
        Sequence(table.Cues.Where(kv => kv.Value).Select(kv => kv.Key).OrderBy(k => k, StringComparer.Ordinal), defaultOn, "cues on by default");
        Sequence(table.Cues.Where(kv => !kv.Value).Select(kv => kv.Key).OrderBy(k => k, StringComparer.Ordinal), defaultOff, "cues off by default");

        // Receipt routing: single turn -> turn, operation/word -> commit, step back/on -> undo/redo, jumps -> undo/redo by direction, program fault -> job.fault.
        var session = new K2P1Session();
        CommandReceipt One(string answer) => CommandReceipt.Read(answer).Single();
        Equal(ReceiptSounds.Of(One(session.Twist(3, 5)), table), SoundTable.Turn, "single turn commit");
        Equal(ReceiptSounds.Of(One(session.Did("operation.execute", "step")), table), SoundTable.Committed, "row of steps commit");
        Equal(ReceiptSounds.Of(One(session.Did("jumble.word.commit", "step")), table), SoundTable.Committed, "jumble repair commit");
        Equal(ReceiptSounds.Of(One(session.Undo()), table), SoundTable.Back, "one step back");
        Equal(ReceiptSounds.Of(One(session.Redo()), table), SoundTable.Redone, "one step on");
        session.Twist(3, 6);
        Equal(ReceiptSounds.Of(One(session.Did("session.undo", "undo", 2)), table), SoundTable.Jumped, "jump back");
        Equal(ReceiptSounds.Of(One(session.Did("session.redo", "redo", 2)), table), SoundTable.JumpedForward, "jump forward");
        Equal(ReceiptSounds.Of(One(session.Did("tool.mine.solve", null, moves: false, outcome: "refused", source: "job", job: 7, code: "KN7:resource_limit.runtime_lost")), table), SoundTable.Fault, "job stopped by program fault");

        // Checks and searches have no sound in ANY setting, even with every cue switched on (SOUND.11).
        var (sounds, voices, wait, clock) = MakeLiveSounds(table);
        foreach (string cue in table.Cues.Keys) sounds.Settings.Set(cue, true);
        var started = new List<string>();
        voices.OnStart = v => started.Add(v.Name);
        var jobRuns = new JobRunSounds(table);
        foreach (string checkRow in new[] { "operation.check", "jumble.repair.list", "jumble.release.check", "macro.compare", "file.document.compile", "operation.preview" })
        {
            Equal(ReceiptSounds.Of(One(session.Did(checkRow, null, moves: false, outcome: "committed", source: "job", job: 9)), table), null, checkRow + " end");
            var job = new SessionJob("session", 99, "c", "r", checkRow, true);
            Equal(jobRuns.Step(new[] { job }, clock()).Count, 0, checkRow + " start");
            wait(0.5);
            Equal(jobRuns.Step(new[] { job }, clock()).Count, 0, checkRow + " after 400 ms");
            jobRuns.Clear();
        }
        Equal(started.Count, 0, "check or search sounded");

        // A job of table.Jobs or a script still running at 400 ms emits job.running once; one finishing at 300 ms does not.
        var fastScript = new SessionJob("session", 11, "c", "r", "tool.mine.run", true);
        Equal(jobRuns.Step(new[] { fastScript }, clock()).Count, 0);
        wait(0.3);
        Equal(jobRuns.Step(Array.Empty<SessionJob>(), clock()).Count, 0);
        wait(0.2);
        Equal(jobRuns.Step(Array.Empty<SessionJob>(), clock()).Count, 0, "finished script sounded run at 400 ms");

        var longScript = new SessionJob("session", 12, "c", "r", "tool.mine.run", true);
        Equal(jobRuns.Step(new[] { longScript }, clock()).Count, 0);
        wait(0.41);
        Sequence(jobRuns.Step(new[] { longScript }, clock()), new[] { SoundTable.Running }, "running script at 400 ms");
        Equal(jobRuns.Step(new[] { longScript }, clock()).Count, 0, "running script sounded twice");

        // Table v2 refusals.
        string raw = Read("data/design/sound-events.json");
        MotionTable motions = D01Motions();
        Refuse(() => SoundTable.Parse(raw.Replace("\"version\": 2", "\"version\": 1"), motions), "version");
        Refuse(() => SoundTable.Parse(raw.Replace("\"sound\": \"turn\"", "\"sound\": \"bell\""), motions), "bell");
    }

    // Must never happen: a sound for a preview with the default settings (SOUND.9).
    private static void SOUND9PreviewsDraggingAndLookingAreSilentByDefault()
    {
        var (sounds, voices, wait, _) = MakeLiveSounds();
        var heard = new List<string>();
        voices.OnStart = v => heard.Add($"{v.Name}:{v.Variant}");
        SolveOpening open = new("s1", "1", "jumble-off");
        long seq = 0;

        string[] silentByDefault =
        {
            SoundTable.Shown, SoundTable.Gone, SoundTable.Ready, SoundTable.Refused,
            SoundTable.Taken, SoundTable.DialStop, SoundTable.Settled,
            SoundTable.Locked, SoundTable.Released, SoundTable.Next, SoundTable.Strip,
            SoundTable.Jumped, SoundTable.JumpedForward, SoundTable.Fault,
            SoundTable.RoomChanged, SoundTable.Found, SoundTable.Filtered, SoundTable.Grown,
        };
        foreach (string id in silentByDefault)
        {
            sounds.Take(new SoundStep(open, ++seq, false, new[] { id }));
            wait(2.0);
        }
        Equal(heard.Count, 0, "preview, dragging, ready or off-by-default event sounded with default settings: " + string.Join(", ", heard));

        // Only commits, jobs and finished things sound by default; Jumble turns/commits use cue.jumble_twist.
        sounds.Settings.Set("cue.jumble_twist", false);
        sounds.Take(new SoundStep(open, ++seq, true, new[] { SoundTable.Turn }));
        sounds.Take(new SoundStep(open, ++seq, true, new[] { SoundTable.Committed }));
        Equal(heard.Count, 0, "jumble turn/commit sounded when cue.jumble_twist was switched off");
        sounds.Settings.Set("cue.jumble_twist", true);
        sounds.Take(new SoundStep(open, ++seq, true, new[] { SoundTable.Turn }));
        Equal(heard.Count, 1, "jumble turn did not sound with cue.jumble_twist on");
    }

    // Must never happen: two sounds at once for one step; a sound that comes when its step has been taken back (SOUND.10).
    private static void SOUND10NeverTwoSoundsAtOnceAndUndoneStepCancelsDelayedReward()
    {
        var (sounds, voices, wait, clock) = MakeLiveSounds();
        sounds.SolveStillSeconds = 1.5;
        var started = new List<(string Name, double At)>();
        voices.OnStart = v => started.Add((v.Name, Math.Round(clock() - 100.0, 3)));
        SolveOpening open = new("s1", "1", "jumble-off");

        // One step with turn + job + multiple finished events: only turn at t=0, and only first finished in table order (orbit.finished -> reward) at +0.45 s.
        sounds.Take(new SoundStep(open, 1, false, new[] { SoundTable.Placed, SoundTable.Block, SoundTable.Orbit, SoundTable.Job, SoundTable.Turn }, Cursor: 1));
        Equal(started.Count, 1, "more than one sound started at once for one step");
        Equal(started[0], ("turn", 0.0), "step did not play turn at once");
        wait(0.44);
        Equal(started.Count, 1, "finished sound came before 450 ms");
        wait(0.02);
        Equal(started.Count, 2, "finished sound did not come at 450 ms");
        Equal(started[1].Name, "reward", "did not pick orbit.finished ahead of block.joined and piece.placed");

        // A forward step does NOT cancel an earlier step's pending reward, but an undo (step taken back) MUST cancel it!
        started.Clear();
        wait(10.0);
        double baseTime = clock();
        voices.OnStart = v => started.Add((v.Name, Math.Round(clock() - baseTime, 3)));
        sounds.Take(new SoundStep(open, 2, false, new[] { SoundTable.Turn, SoundTable.Orbit }, Cursor: 2));
        Equal(started.Count, 1, "turn for step 2");
        wait(0.20);
        // Take step 2 back before 0.45 s!
        sounds.Take(new SoundStep(open, 3, false, new[] { SoundTable.Back }, Cursor: 1));
        Equal(started.Count, 2, "undo sound at 0.20 s");
        Equal(started[1].Name, "undo", "undo sound name");
        wait(2.0);
        Equal(started.Count, 2, "delayed reward sounded after its step was taken back: " + string.Join(", ", started));

        // Whole solve waits for solve.still (1.5 s), and is also cancelled if taken back during solve.still.
        started.Clear();
        baseTime = clock();
        voices.OnStart = v => started.Add((v.Name, Math.Round(clock() - baseTime, 3)));
        sounds.Take(new SoundStep(open, 4, false, new[] { SoundTable.Turn, SoundTable.Orbit, SoundTable.Solved, SoundTable.Colours }, Cursor: 2));
        wait(0.60);
        Equal(started.Count, 1, "whole solve reward came before solve.still");
        wait(0.95);
        Equal(started.Count, 2, "whole solve reward did not come after solve.still (1.5 s)");
        Equal(started[1].Name, "reward", "whole solve sound");
    }

    // SOUND.12: >25 commits/s thinned to 25, muted/hidden commits hold the line, replay turns at half level, jump plays one sound.
    private static void SOUND12ThinningReplayHalfLevelAndSingleJumpSound()
    {
        var (sounds, voices, wait, _) = MakeLiveSounds();
        var plays = new List<(string Name, int Variant, double Gain)>();
        voices.OnStart = v => plays.Add((v.Name, v.Variant, v.BaseLevel));
        SolveOpening open = new("s1", "1", "jumble-off");
        long seq = 0;

        // While muted, commits must NOT advance the written line.
        sounds.Settings.Muted = true;
        for (int i = 0; i < 5; i++) { sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Turn })); wait(0.1); }
        sounds.Settings.Muted = false;
        Equal(plays.Count, 0, "sounded while muted");

        // First heard turn must still start at note 0 of graphite's line (0, 3, 5, ...), and 50/s thins to 25.
        for (int i = 0; i < 50; i++)
        {
            sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Turn }));
            wait(0.02);
        }
        Equal(plays.Count, 25, "50 commits/s must thin to 25");
        Equal(plays[0].Variant, 0, "muted commits advanced the written line before first heard turn");
        Equal(plays[1].Variant, 3, "second heard turn on line");

        // Replay of a stretch plays turns at half level (0.5).
        plays.Clear();
        wait(5.0);
        sounds.ReplayTurn(open);
        Equal(plays.Count, 1, "replay turn did not play");
        Equal(plays[0].Name, "turn", "replay turn name");
        SoundNear(plays[0].Gain, 0.5, 1e-9, "replay turn must be at half level");

        // A jump in history plays one sound (undo or redo by direction) when cue.history is switched on.
        plays.Clear();
        sounds.Settings.Set("cue.history", true);
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Jumped }, Cursor: 2));
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.JumpedForward }, Cursor: 10));
        Sequence(plays.Select(p => p.Name), new[] { "undo", "redo" }, "jumps must play undo/redo once by direction");
    }

    // SOUND.6 & Must never happen: 24 voices at most, oldest frequent gives way, never a reward, 5 buses, level never grows with voice count.
    private static void SOUND6TwentyFourVoicesStealOldestFrequentNeverRewardAndFiveBuses()
    {
        double now = 10.0;
        var voices = new SoundVoices(() => now);
        var stopped = new List<string>();
        voices.OnStop = v => stopped.Add($"{v.Name}#{v.Order}");

        // Five buses at -.7, -.35, 0, .35, .7 chosen by window place.
        Sequence(SoundVoices.BusPans, new[] { -0.7, -0.35, 0.0, 0.35, 0.7 }, "bus pans");
        Equal(SoundVoices.BusForPlace(SoundPlace.FromWindowX(0, 1200)), 0, "far left bus");
        Equal(SoundVoices.BusForPlace(SoundPlace.FromWindowX(300, 1200)), 1, "mid-left bus");
        Equal(SoundVoices.BusForPlace(SoundPlace.FromWindowX(600, 1200)), 2, "centre bus");
        Equal(SoundVoices.BusForPlace(SoundPlace.FromWindowX(900, 1200)), 3, "mid-right bus");
        Equal(SoundVoices.BusForPlace(SoundPlace.FromWindowX(1200, 1200)), 4, "far right bus");
        SoundNear(SoundVoices.LimiterCeilingDb, -1.0, 1e-9, "limiter at -1 dB");

        // Fill 24 voices: 4 rewards first (oldest overall!), then 3 frequent sounds, then 17 commits.
        for (int i = 0; i < 4; i++) { voices.Play(new SoundPlay("reward", 0, "r.ogg", 5000, 0.9, 1.0, 0.0, 0.0)); now += 0.01; }
        voices.Play(new SoundPlay("take", 0, "t0.ogg", 5000, 0.8, 1.0, -0.7, 0.0)); now += 0.01; // Order 5: oldest frequent!
        voices.Play(new SoundPlay("grow", 0, "g0.ogg", 5000, 0.8, 1.0, 0.0, 0.0)); now += 0.01;  // Order 6
        voices.Play(new SoundPlay("stop", 0, "s0.ogg", 5000, 0.8, 1.0, 0.7, 0.0)); now += 0.01;  // Order 7
        for (int i = 0; i < 17; i++) { voices.Play(new SoundPlay("commit", 0, "c.ogg", 5000, 0.8, 1.0, 0.0, 0.0)); now += 0.01; }

        Equal(voices.ActiveCount, 24, "24 voices active");
        Check(voices.Voices.All(v => v.CurrentGain <= 1.0 && SoundVoices.LinearToDb(v.CurrentGain) <= 0.0), "a voice level grew above 0 dB");

        // 25th voice must steal take#5 (the oldest frequent), NEVER reward#1!
        voices.Play(new SoundPlay("lock", 0, "l.ogg", 5000, 0.8, 1.0, 0.35, 0.0));
        Equal(voices.ActiveCount, 24, "still capped at 24 voices");
        Sequence(stopped, new[] { "take#5" }, "must steal oldest frequent voice, never an older reward");
        Equal(voices.Voices.Count(v => v.IsReward && v.Active), 4, "all 4 rewards must still be active");

        // If all 24 active voices are rewards/small-rewards, NO reward ever gives way!
        var allRewards = new SoundVoices(() => now);
        for (int i = 0; i < 24; i++) allRewards.Play(new SoundPlay(i % 2 == 0 ? "reward" : "small-reward", 0, "r.ogg", 5000, 1.0, 1.0, 0.0, 0.0));
        allRewards.Play(new SoundPlay("turn", 0, "t.ogg", 500, 1.0, 1.0, 0.0, 0.0));
        Equal(allRewards.Voices.Count(v => v.IsReward && v.Active), 24, "a reward gave way to a 25th sound");

        // A second turn fades the tail of the previous turn smoothly (no click at cut: gain unchanged at t=0.01, exp(-1) at t=0.09).
        double tClock = 0.0;
        var turnVoices = new SoundVoices(() => tClock);
        turnVoices.Play(new SoundPlay("turn", 0, "turn-0.ogg", 1000, 0.8, 1.0, 0.0, 0.0));
        tClock = 0.10;
        turnVoices.Play(new SoundPlay("turn", 3, "turn-3.ogg", 1000, 0.7, 1.0, 0.0, 0.0, new TailFade(0.02, 0.07)));
        tClock = 0.11; turnVoices.Tick();
        SoundNear(turnVoices.Voices[0].CurrentGain, 0.8, 1e-6, "previous turn clicked/jumped before 20 ms");
        tClock = 0.19; turnVoices.Tick();
        SoundNear(turnVoices.Voices[0].CurrentGain, 0.8 * Math.Exp(-1.0), 1e-4, "previous turn tail did not decay with tau 70 ms");
    }

    // SOUND.7 & Must never happen: hush fades with tau 8 ms and stops after 50 ms on mute/style/close/minimize; missing device shows "no device" and retries.
    private static void SOUND7HushFadesWith8msTauStopsAt50msAndMissingDeviceRetries()
    {
        double now = 50.0;
        var voices = new SoundVoices(() => now);
        voices.Play(new SoundPlay("reward", 0, "reward-0.ogg", 5000, 1.0, 1.0, 0.0, 0.0));
        voices.Play(new SoundPlay("reward", 0, "reward-0.ogg", 5000, 1.0, 1.0, 0.0, 0.45), stepTag: 1);
        Equal((voices.ActiveCount, voices.PendingCount), (1, 1), "active and pending before hush");

        voices.Hush();
        Equal(voices.PendingCount, 0, "hush must clear pending delayed sounds");
        voices.Tick();
        SoundNear(voices.Voices[0].CurrentGain, 1.0, 1e-6, "hush must start smoothly without a click at t=0");

        now += 0.008;
        voices.Tick();
        SoundNear(voices.Voices[0].CurrentGain, Math.Exp(-1.0), 1e-4, "hush gain at 8 ms (tau = 8 ms)");
        Equal(voices.ActiveCount, 1, "voice still fading at 8 ms");

        now += 0.042; // 50 ms total
        voices.Tick();
        Equal(voices.ActiveCount, 0, "hush must stop all voices at 50 ms");

        // Program end: StopAll immediately stops every active voice so nothing goes on after exit.
        voices.Play(new SoundPlay("reward", 0, "reward-0.ogg", 5000, 1.0, 1.0, 0.0, 0.0));
        Equal(voices.ActiveCount, 1);
        voices.StopAll();
        Equal(voices.ActiveCount, 0, "voice went on after StopAll");

        // Missing device & device change retry (SOUND.7): "no device" sign and retry when list changes, never throws.
        int tries = 0;
        bool failSwitch = true;
        var tracker = new SoundDeviceTracker(_ => { tries++; if (failSwitch) throw new InvalidOperationException("unplugged"); return true; });
        tracker.Poll("Dummy", new[] { "Default" });
        Equal((tracker.HasDevice, tracker.SignState(false, null), tracker.SignWords(false, null)), (false, SoundSignState.NoDevice, "no device"), "Dummy driver must show no device");

        // WASAPI with headphones unplugged: list holds only "Default" -> no device.
        tracker.Poll("WASAPI", new[] { "Default" });
        Equal((tracker.HasDevice, tracker.SignWords(false, 8)), (false, "no device"), "Default-only device list must show no device");

        // Headphones plugged in: list changes -> player tries again; even if first switch throws, program does not stop.
        tracker.Poll("WASAPI", new[] { "Default", "Headphones" });
        Check(tries >= 1, "player did not retry when device list changed");
        failSwitch = false;
        tracker.Poll("WASAPI", new[] { "Default", "Speakers" });
        Equal((tracker.HasDevice, tracker.SignState(false, 8), tracker.SignWords(false, 8)), (true, SoundSignState.On, ""), "device recovered");
        Equal(tracker.SignState(true, 8), SoundSignState.Off, "muted sign state");
    }

    // SOUND.13 & Must never happen: no non-allowed sound goes on in another window; background allows only done/small-reward/reward; minimized only done; media none.
    private static void SOUND13BackgroundMinimizedAndWrittenMediaGateAndHushVoices()
    {
        var (sounds, voices, wait, _) = MakeLiveSounds();
        SoundWindowMode mode = SoundWindowMode.Front;
        sounds.Window = () => mode;
        SolveOpening open = new("s1", "1", "jumble-off");
        long seq = 0;

        // Start a commit sound and a reward while in front, then lose focus to another window.
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Committed }));
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Orbit }));
        wait(0.46); // both commit (1332 ms) and reward (4200+ ms) are now playing!
        Equal(voices.ActiveCount, 2, "commit and reward both active in front");

        mode = SoundWindowMode.Background;
        voices.SetWindowMode(mode);
        wait(0.06); // > 50 ms hush
        Equal(voices.ActiveCount, 1, "commit sound must hush when another window comes in front");
        Equal(voices.Voices.Single(v => v.Active).Name, "reward", "reward continues in background");

        // In background: turns/locks/rooms are silent, while done, small-reward and reward sound.
        var bgHeard = new List<string>();
        voices.OnStart = v => bgHeard.Add(v.Name);
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Turn }));
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Job }));
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Placed }));
        wait(0.5);
        Sequence(bgHeard, new[] { "done", "small-reward" }, "background must sound only done, small-reward and reward");

        // Minimized: hushes active reward, silences small-reward and reward, allows ONLY done!
        bgHeard.Clear();
        mode = SoundWindowMode.Minimized;
        voices.SetWindowMode(mode);
        wait(0.06);
        Equal(voices.ActiveCount, 0, "minimized must hush playing voices");
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Orbit }));
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Placed }));
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Job }));
        wait(2.0);
        Sequence(bgHeard, new[] { "done" }, "minimized must allow only done");

        // Writing a picture or film: NO sound at all, not even done!
        bgHeard.Clear();
        mode = SoundWindowMode.WritingMedia;
        voices.SetWindowMode(mode);
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Job }));
        sounds.Take(new SoundStep(open, ++seq, false, new[] { SoundTable.Solved }));
        wait(2.0);
        Equal(bgHeard.Count, 0, "picture or film writing must make no sound");
    }

    // Must never happen: a file read or decoded in a frame; device volume changed; a file of the sets changed or wav/ref entered.
    private static void SOUND6NoFrameThreadFileReadDeviceVolumeChangeOrChangedSetFiles()
    {
        string playerPath = Path.Combine(Root, "renderer", "shell", "project", "SoundPlayer.cs");
        Check(File.Exists(playerPath), "SoundPlayer.cs does not exist yet");
        string player = File.ReadAllText(playerPath);

        // Decoded off the window's thread via Task.Run + AudioStreamOggVorbis.LoadFromBuffer, never LoadFromFile or blocking Wait/Result.
        Check(player.Contains("AudioStreamOggVorbis.LoadFromBuffer", StringComparison.Ordinal) && player.Contains("Task.Run", StringComparison.Ordinal), "SoundPlayer does not decode ogg files off the window's thread");
        Check(!player.Contains("LoadFromFile", StringComparison.Ordinal) && !Regex.IsMatch(player, @"\.\s*(Wait|Result)\b|GetAwaiter\(\)\.GetResult"), "SoundPlayer blocks or reads from file on the window's thread");
        Check(player.Contains("AudioEffectHardLimiter", StringComparison.Ordinal) || player.Contains("AudioEffectLimiter", StringComparison.Ordinal), "SoundPlayer has no -1 dB limiter bus");
        Check(player.Contains("AudioEffectPanner", StringComparison.Ordinal), "SoundPlayer has no five panner buses");

        // No OS device volume API anywhere in the shell, and no wav/mp3/ref in styles/.
        foreach (string cs in Directory.GetFiles(Path.Combine(Root, "renderer", "shell", "project"), "*.cs", SearchOption.AllDirectories))
            Check(!Regex.IsMatch(File.ReadAllText(cs), @"IAudioEndpointVolume|waveOutSetVolume|IMMDevice|NAudio|XAudio|winmm"), Path.GetFileName(cs) + " touches OS audio device volume");

        string stylesDir = Path.Combine(Root, "tools", "looklab", "data", "design", "styles");
        foreach (string file in Directory.GetFiles(stylesDir, "*", SearchOption.AllDirectories))
        {
            string ext = Path.GetExtension(file).ToLowerInvariant();
            Check(ext is not (".wav" or ".mp3"), "forbidden audio file in styles: " + file);
            Check(!file.Replace('\\', '/').Contains("/ref/", StringComparison.OrdinalIgnoreCase), "file from ref/ entered styles: " + file);
        }
        foreach (string id in new[] { "graphite", "graphite-expanded", "graphite-bold", "paper", "paper-expanded", "paper-bold" })
        {
            SoundSetData set = SoundSetData.Read(File.ReadAllText(Path.Combine(stylesDir, id, "sounds.json")));
            foreach (SoundClip clip in set.Sounds.Values.SelectMany(s => s.Files))
            {
                byte[] bytes = File.ReadAllBytes(Path.Combine(stylesDir, id, clip.File));
                string sha = BitConverter.ToString(SHA256.HashData(bytes)).Replace("-", "").ToLowerInvariant();
                Equal(sha, clip.Sha256, $"{id}/{clip.File} sha256 changed");
            }
        }
    }
}
