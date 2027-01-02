#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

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
}
