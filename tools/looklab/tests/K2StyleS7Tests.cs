using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// The plays of the styles (S7 of docs/progress/1.0/k2-round/S7.md, its first piece): the file, the points and the player. What must never happen stands
// first: a play that keeps its last picture from the solver, that queues, that goes back, or that costs a frame when nothing plays.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleS7Tests() => new Action[]
    {
        S7NothingIsAskedWhenNothingPlays, S7TheNextActCutsInTheSameFrame, S7TwentyCommitsEndAsOneByOne, S7ALateFrameStandsAtTheClock, S7MomentsJoinAndRewardsFollow, S7TheEndOfTheSolveHasTwoSteps,
        S7TheKeyAnswersAndNeverComesUp, S7ACounterShowsTwoNumbersAndNoOther, S7APreviewRunsNoPlay, S7AFrameOfAPlayAllocatesNothing, S7APartThatFailsPlaysNoMore, S7SolvingShowingAndStill, S7SeveralOfOneCue,
        S7AWrongPlayIsRefused, S7EveryPlayOfTheStylesIsRead, S7AWrongFileLeavesTheRest, S7ThePointsAreThoseOfThePartsFile,
    }.Select(run => (run.Method.Name, run));

    private static readonly string[] S7Styles = { "graphite", "graphite-expanded", "graphite-bold", "paper", "paper-expanded", "paper-bold" };
    private static string S7Disk(string path) => File.ReadAllText(FileAt("data/design/styles/" + path));
    // A style of the repository; one without a style.json yet has one of its moves and its plays alone, as it will take them in.
    private static string? S7Open(string path, IReadOnlyDictionary<string, string?>? other = null)
    {
        if (other != null && other.TryGetValue(path, out string? text)) return text; string on = FileAt("data/design/styles/" + path); if (File.Exists(on)) return File.ReadAllText(on);
        string id = path.Split('/')[0]; if (path != id + "/style.json" || !File.Exists(FileAt($"data/design/styles/{id}/plays.json"))) return null; string family = id.Split('-')[0];
        return S1Style(id, $"\"moves\": {S7Disk(id + "/moves.json")}, \"plays\": {S7Disk(id + "/plays.json")}", family, family == "paper" ? "light" : "dark");
    }
    private static StyleResolver S7Resolver(List<string>? said = null, IReadOnlyDictionary<string, string?>? other = null) =>
        new(FileAt("data/design"), Design, Themes(), D01Motions()) { Report = line => (said ?? throw new Exception("said without need: " + line)).Add(line), Open = path => S7Open(path, other) };
    private static StyleLook S7Look(string id, bool showing = false, bool reduced = false)
    {
        StyleResolver styles = S7Resolver(); StyleLook look = styles.Look(id, new TokenSet(Design, Themes().First(theme => theme.Id == id.Split('-')[0] || id == PlainStyle.Id), Design.ShippedDensity, 1) { ReducedMotion = reduced }, showing);
        Equal((styles.Why(id), look.Name), ((string?)null, id), "the style is not used"); return look;
    }

    private static SolveEvent S7Event(SolveKind kind, ulong revision = 1, int? orbit = null, CommandReceipt? receipt = null) => K0Event(kind) with { Revision = revision, Orbit = orbit, Receipt = receipt };

    // A part that keeps what it is told, on a clock that the test turns.
    private sealed class S7Part : IPlayed
    {
        public readonly List<string> Told = new(); public readonly List<PlayedCue> Seen = new(); public IReadOnlyList<PlayedCue> Now = Array.Empty<PlayedCue>(); public bool On;
        public void Plays(IReadOnlyList<PlayedCue> cues) { On = true; Now = cues; Seen.AddRange(cues.Where(cue => !Seen.Contains(cue))); Told.Add("plays"); }
        public void Moves() { Check(On, "a part at rest moves"); Told.Add("moves"); }
        public void Rests() { Check(On, "a part at rest rests"); Check(Now.Count == 0, "a part rests while a cue runs"); On = false; Told.Add("rests"); }
        // What stands there: nothing runs, and every cue that it ever had is at its end.
        public void Ended(string what) { Check(!On, what + ": the part still plays"); Check(Seen.All(cue => cue.Share == 1), what + ": a cue stands at " + string.Join(", ", Seen.Select(cue => cue.Share))); }
        public void Forget() { Told.Clear(); Seen.Clear(); }
    }
    private sealed class S7Stage
    {
        public double Seconds; public int Asked; public readonly Player Player; public readonly Dictionary<string, S7Part> Parts = new(); public readonly List<bool> Woke = new(); public IPartStyle Style;
        public S7Stage(IPartStyle style, params string[] parts)
        {
            Style = style; Player = new Player(() => { Asked++; return Seconds; }, () => Style); Player.Woke += on => Woke.Add(on); foreach (string part in parts) Player.Attach(part, Parts[part] = new S7Part());
        }
        public void At(double ms) { Seconds = ms / 1000; if (Player.Runs) Player.Tick(); }
        public S7Part this[string part] => Parts[part];
        public PlayedCue Cue(string part, string move, Func<PlayedCue, bool>? which = null) => Parts[part].Now.Single(cue => cue.Cue.Move == move && (which == null || which(cue)));
        public void Ended(string what) { Check(!Player.Runs, what + ": something still plays"); foreach (S7Part part in Parts.Values) part.Ended(what); }
    }
    // A style with one play of each kind, each with a length of its own.
    private sealed class S7Own : IPartStyle
    {
        public readonly Dictionary<SolveKind, Play> Has = new();
        public S7Own()
        {
            Has[SolveKind.Committed] = new Play("commit", new PlayCue[] { new(0, "commit", "in", "control.press", 90), new(100, "timeline", "now", "part.grow", 400), new(200, "rail", "cell.n", "reward.mark", 600) { For = new[] { SolveKind.PiecePlaced, SolveKind.BlockJoined } } });
            Has[SolveKind.TurnedBack] = Has[SolveKind.Redone] = Has[SolveKind.Jumped] = new Play("back", new PlayCue[] { new(0, "timeline", "now", "cursor.rollback", 300) }); Has[SolveKind.Refused] = new Play("refused", new PlayCue[] { new(0, "commit", "in", "control.refuse", 200) });
            Has[SolveKind.OrbitFinished] = new Play("orbit", new PlayCue[] { new(0, "rail", "cell.n", "orbit.complete", 1000) }); Has[SolveKind.PiecePlaced] = new Play("piece", new PlayCue[] { new(0, "rail", "cell.n", "reward.mark", 500) });
            Has[SolveKind.ColoursRestored] = Has[SolveKind.Solved] = new Play("solve", new PlayCue[] { new(0, "rail", "cell.n", "solve.light", 2000) { For = new[] { SolveKind.ColoursRestored, SolveKind.Solved } }, new(100, "finish", "centre", "mount.open", 700) { For = new[] { SolveKind.Solved }, Step = 2 } }) { After = "solve.still" };
            foreach (SolveKind kind in new[] { SolveKind.LockSet, SolveKind.PreviewShown, SolveKind.PreviewDropped, SolveKind.PreviewStale, SolveKind.JobDone }) Has[kind] = new Play("one", new PlayCue[] { new(0, kind == SolveKind.LockSet ? "locks" : "commit", "out", "lock.set", 400) });
        }
        public string Name => "own"; public IPartForm Form(string part) => throw new NotSupportedException(); public Metrics Of(string part) => throw new NotSupportedException(); public Rgb Ink(string part, string role) => default;
        public Move Move(string name) => new(name, name switch { "solve.still" => 1500, "control.press" => 90, _ => 400 }, new[] { 0.0, 0, 1, 1 }, ""); public Play Play(in SolveEvent of) => Has.TryGetValue(of.Kind, out Play? play) ? play : Magic600.Chrome.Play.None;
    }
    private static S7Stage S7Full() => new(new S7Own(), "commit", "timeline", "rail", "locks", "finish");

    // ----- what must never happen -----

    private static void S7NothingIsAskedWhenNothingPlays()
    {
        // Nobody who plays: no event wakes the clock, whatever it starts.
        foreach (string id in S7Styles.Prepend(PlainStyle.Id)) { var empty = new S7Stage(S7Look(id, true)); foreach (SolveKind kind in Enum.GetValues<SolveKind>()) { empty.Player.Happened(S7Event(kind)); empty.Player.Press("commit", "in"); } Check(!empty.Player.Runs && empty.Woke.Count == 0, id + ": the clock runs for nobody"); }
        // A play wakes it once and lets it sleep once, when its last part has come to rest; each part rests when its own last cue has.
        S7Stage stage = S7Full(); stage.Player.Happened(S7Event(SolveKind.Committed)); Sequence(stage.Woke, new[] { true }); stage.At(95); Check(!stage["commit"].On && stage["timeline"].On, "a part is kept after its last cue"); int told = stage["commit"].Told.Count;
        stage.At(300); Equal(stage["commit"].Told.Count, told, "a part at rest is told something"); stage.At(500); Sequence(stage.Woke, new[] { true, false }); stage.Ended("the end of a play"); Check(stage["rail"].Told.Count == 0 && stage["locks"].Told.Count == 0, "a part that has no cue is told something");
        int asked = stage.Asked; stage.At(5000); Equal(stage.Asked, asked, "the clock is asked while nothing plays");
        // A part whose share stands still is not drawn again.
        stage = S7Full(); stage.Player.Happened(S7Event(SolveKind.Committed)); stage.At(10); stage["timeline"].Forget(); stage.At(50); Equal(stage["timeline"].Told.Count, 0, "a part is drawn again before it moves");
    }

    private static void S7TheNextActCutsInTheSameFrame()
    {
        // Everything that ends a play, at a moment in its middle: in that same call each part stands at its end.
        foreach (var (what, cut) in new (string, Action<S7Stage>)[]
        {
            ("a cut", stage => stage.Player.Cut()), ("a press on a part that plays", stage => stage.Player.Press("timeline")), ("a preview", stage => stage.Player.Happened(S7Event(SolveKind.PreviewShown, 2))),
            ("a step back", stage => stage.Player.Happened(S7Event(SolveKind.TurnedBack, 2))), ("a step again", stage => stage.Player.Happened(S7Event(SolveKind.Redone, 2))), ("a jump", stage => stage.Player.Happened(S7Event(SolveKind.Jumped, 2))),
            ("a refusal", stage => stage.Player.Happened(S7Event(SolveKind.Refused, 1))), ("a commit", stage => stage.Player.Happened(S7Event(SolveKind.Committed, 2))),
        })
        {
            S7Stage stage = S7Full(); stage.Player.Happened(S7Event(SolveKind.LockSet)); stage.Player.Happened(S7Event(SolveKind.Committed)); stage.Player.Happened(S7Event(SolveKind.PiecePlaced)); stage.Player.Happened(S7Event(SolveKind.OrbitFinished, orbit: 3)); stage.At(250);
            PlayedCue[] before = stage.Parts.Values.SelectMany(part => part.Seen).ToArray(); Check(before.Length == 4 && before.Any(cue => cue.Share is > 0 and < 1), what + ": nothing was in its middle"); cut(stage); Check(before.All(cue => cue.Share == 1), what + " leaves a cue at " + string.Join(", ", before.Select(cue => cue.Share)));
            Check(!stage["rail"].On, what + ": the rail still plays"); Check(stage.Parts.Values.All(part => part.Now.All(cue => !before.Contains(cue))), what + " leaves a cue with its part"); int had = stage["rail"].Seen.Count;
            // What waited for the end of that commit never comes.
            for (double ms = 260; ms < 4000; ms += 16) stage.At(ms); stage.Ended(what); Equal(stage["rail"].Seen.Count, had, what + ": a play was queued");
        }
        // A press beside what plays ends nothing, and nor does a preview that goes.
        S7Stage calm = S7Full(); calm.Player.Happened(S7Event(SolveKind.Committed)); calm.At(150); calm.Player.Press("locks"); calm.Player.Happened(S7Event(SolveKind.PreviewStale)); calm.Player.Happened(S7Event(SolveKind.LockSet)); Check(calm["timeline"].On && calm.Cue("timeline", "part.grow").Share is > 0 and < 1, "a press beside it ends a play");
        // Two things of one receipt: the job that is done and its turn.
        var receipt = (CommandReceipt)System.Runtime.CompilerServices.RuntimeHelpers.GetUninitializedObject(typeof(CommandReceipt)); calm = S7Full(); calm.Player.Happened(S7Event(SolveKind.JobDone, receipt: receipt)); calm.Player.Happened(S7Event(SolveKind.Committed, receipt: receipt)); Equal(calm["commit"].Now.Count, 2, "a turn ends the job that made it");
        // The same move again begins anew, and there is one of it.
        calm = S7Full(); calm.Player.Happened(S7Event(SolveKind.LockSet)); calm.At(300); calm.Player.Happened(S7Event(SolveKind.LockSet)); Equal((calm["locks"].Now.Count, calm.Cue("locks", "lock.set").Share), (1, 0.0));
    }

    private static void S7TwentyCommitsEndAsOneByOne()
    {
        foreach (string id in S7Styles.Prepend(PlainStyle.Id))
        {
            string[] parts = { "commit", "timeline", "rail", "local", "global", "stops", "window.over", "steps", "shelf", "el.mount" };
            string[] Run(double apart)
            {
                var stage = new S7Stage(S7Look(id, true), parts); double at = 0;
                for (ulong turn = 1; turn <= 20; turn++, at += apart) { for (double ms = Math.Max(0, at - apart) + 7; ms < at; ms += 16.7) stage.At(ms); stage.Seconds = at / 1000; stage.Player.Happened(S7Event(SolveKind.Committed, turn)); stage.Player.Happened(S7Event(SolveKind.PiecePlaced, turn)); }
                // The last play goes on alone, and never is more on a part than one play has.
                int most = stage.Style.Play(S7Event(SolveKind.Committed)).Cues.Count; Check(stage.Parts.Values.All(part => part.Now.Count <= most && part.Now.All(cue => cue.Of!.Revision == 20)), id + ": an older play still runs");
                for (double ms = at - apart; ms < at + 3000; ms += 16.7) stage.At(ms); stage.Ended(id + ", 20 commits"); return stage.Parts.Select(part => part.Key + " " + string.Join(",", part.Value.Seen.Where(cue => cue.Of!.Revision == 20).Select(cue => cue.Point + "=" + cue.Share))).ToArray();
            }
            Sequence(Run(100), Run(3000), id + ": twenty at once end in another picture");
        }
    }

    private static void S7ALateFrameStandsAtTheClock()
    {
        S7Stage even = S7Full(), late = S7Full(); foreach (S7Stage stage in new[] { even, late }) { stage.Player.Happened(S7Event(SolveKind.Committed)); stage.Player.Happened(S7Event(SolveKind.PiecePlaced)); } for (double ms = 0; ms < 300; ms += 4) even.At(ms); even.At(300); late.At(300);
        foreach (string part in new[] { "timeline", "rail" }) { Equal(even[part].Now.Select(cue => cue.Share).Single(), late[part].Now.Select(cue => cue.Share).Single(), part); } Equal(Math.Round(late.Cue("timeline", "part.grow").Share, 9), .5); Equal(Math.Round(late.Cue("rail", "reward.mark").Share, 9), Math.Round(1 / 6.0, 9));
        // A frame that comes after the end finds the end, once; and a reward that waited stands where it would be by now.
        late.At(9000); late.Ended("a very late frame"); late.Player.Happened(S7Event(SolveKind.Committed, 2)); late.Player.Happened(S7Event(SolveKind.OrbitFinished, 2, 4)); late.At(9000 + 500 + 250); Equal(Math.Round(late.Cue("rail", "orbit.complete").Share, 9), .25);
    }

    private static void S7MomentsJoinAndRewardsFollow()
    {
        // Without the moment its cue is not there; with it, it runs from the commit's own start; two moments bring it once.
        S7Stage stage = S7Full(); stage.Player.Happened(S7Event(SolveKind.Committed)); stage.At(300); Equal(stage["rail"].Told.Count, 0, "a cue for a moment that was not earned"); stage.Seconds = 1; stage.Player.Happened(S7Event(SolveKind.Committed, 2)); stage.Player.Happened(S7Event(SolveKind.PiecePlaced, 2)); stage.Player.Happened(S7Event(SolveKind.BlockJoined, 2)); stage.At(1500); Equal((stage["rail"].Now.Count, Math.Round(stage.Cue("rail", "reward.mark").Share, 9)), (1, .5));
        // An orbit's reward begins when the commit has ended, with its moments; two orbits share it, each with its own cell.
        stage.Player.Happened(S7Event(SolveKind.Committed, 3)); stage.Player.Happened(S7Event(SolveKind.OrbitFinished, 3, 7)); stage.Player.Happened(S7Event(SolveKind.PiecePlaced, 3)); stage.Player.Happened(S7Event(SolveKind.OrbitFinished, 3, 12)); stage["rail"].Forget(); stage.At(1500 + 790); Check(stage["rail"].Now.All(cue => cue.Cue.Move == "reward.mark"), "a reward begins before the commit has ended");
        stage.At(1500 + 800 + 500); Sequence(stage["rail"].Now.Select(cue => (cue.Point, Math.Round(cue.Share, 9))).OrderBy(one => one.Point), new[] { ("cell.12", .5), ("cell.7", .5) }); stage.At(1500 + 1800); stage.Ended("two orbits");
        // Each commit places a piece, so its reward is the settings' to allow; then it follows too, and the orbit's stands in its place.
        stage.Player.Happened(S7Event(SolveKind.PiecePlaced, 9)); Check(!stage.Player.Runs, "a piece has a reward that nobody allowed"); stage.Player.Allows = _ => true; stage.Player.Happened(S7Event(SolveKind.PiecePlaced, 9)); Equal(stage.Cue("rail", "reward.mark").Play, "piece"); stage.Player.Happened(S7Event(SolveKind.OrbitFinished, 9, 1)); Equal(stage["rail"].Now.Single().Play, "orbit");
        stage.Player.Allows = _ => false; stage.Player.Happened(S7Event(SolveKind.Committed, 10)); stage.Player.Happened(S7Event(SolveKind.PiecePlaced, 10)); stage.Player.Happened(S7Event(SolveKind.OrbitFinished, 10, 1)); stage.At(20000); stage.Ended("no rewards"); Check(stage["rail"].Seen.Where(cue => cue.Of!.Revision == 10).All(cue => cue.Play == "commit"), "a reward that is not allowed plays");
    }

    private static void S7TheEndOfTheSolveHasTwoSteps()
    {
        foreach (bool whole in new[] { false, true })
        {
            S7Stage stage = S7Full(); stage.Player.Happened(S7Event(SolveKind.Committed)); stage.Player.Happened(S7Event(SolveKind.PiecePlaced)); stage.Player.Happened(S7Event(SolveKind.OrbitFinished, orbit: 34)); stage.Player.Happened(S7Event(whole ? SolveKind.Solved : SolveKind.ColoursRestored));
            // The commit ends at 800, the stillness at 2,300, the first step at 4,300 and the second at 5,100; the last orbit's own reward gives way to it.
            stage.At(2290); Check(stage.Player.Runs && stage.Parts.Values.All(part => !part.On), "something moves in the stillness"); stage.At(3300); Equal((stage["rail"].Now.Single().Play, Math.Round(stage["rail"].Now.Single().Share, 9)), ("solve", .5)); Equal(stage["finish"].On, whole);
            stage.At(4299); if (whole) Equal(stage.Cue("finish", "mount.open").Share, 0.0, "the second step begins within the first"); stage.At(4750); Equal(stage.Player.Runs, whole); if (whole) Equal(Math.Round(stage.Cue("finish", "mount.open").Share, 9), .5); stage.At(5101); stage.Ended("the end of the solve"); Check(stage["rail"].Seen.All(cue => cue.Play != "orbit"), "two rewards for one action");
        }
        // The styles' own: both steps within their time, and the second after the first.
        foreach (string id in S7Styles)
        {
            StyleLook look = S7Look(id, true); double End(SolveKind kind, int step) => look.Play(S7Event(kind)).Cues.Where(cue => cue.Step == step && cue.For.Contains(kind)).Select(cue => (double)cue.At + cue.Ms).DefaultIfEmpty().Max(); Equal(look.Play(S7Event(SolveKind.Solved)).After, "solve.still");
            Check(End(SolveKind.ColoursRestored, 1) is > 0 and <= 2400 && End(SolveKind.ColoursRestored, 2) == 0 && End(SolveKind.Solved, 1) is > 0 and <= 2400 && End(SolveKind.Solved, 2) <= 2400, id + ": the end of a solve");
        }
    }

    private static void S7TheKeyAnswersAndNeverComesUp()
    {
        S7Stage stage = S7Full(); stage.Player.Press("commit", "in"); Check(stage["commit"].On, "the key waits for the program"); stage.At(30); double had = stage.Cue("commit", "control.press").Share; Equal(Math.Round(had, 9), .5, "the key's answer"); stage.Player.Happened(S7Event(SolveKind.Committed)); PlayedCue now = stage.Cue("commit", "control.press");
        Check(now.Of != null && now.Share >= had, "the key comes up when the program answers"); double last = now.Share; for (double ms = 31; ms < 90; ms += 5) { stage.At(ms); Check(now.Share >= last, "the key goes back"); last = now.Share; }
        // Nothing answers: within 60 ms it is down, and then the part is as it is.
        stage = S7Full(); stage.Player.Press("commit", "in"); stage.At(Player.Answer); stage.Ended("a press alone"); stage.At(40000); stage.Player.Happened(S7Event(SolveKind.Committed)); Equal(stage.Cue("commit", "control.press").Share, 0.0, "an old press is taken for this one");
        // A press in the middle of a play ends it and answers.
        stage.At(40200); stage.Player.Press("commit", "in"); Check(stage["timeline"].On, "a press on a part at rest ends the play of others"); stage.Player.Happened(S7Event(SolveKind.Refused)); stage.At(40250); stage.Player.Press("commit", "in"); Equal(stage["commit"].Now.Single().Of, null);
    }

    // A part with a counter, drawn in each frame: what its picture shows, and what whoever reads it gets.
    private sealed class S7Counter : IPlayed
    {
        public readonly TurningCount Count = new("803"); public void Plays(IReadOnlyList<PlayedCue> cues) => Count.Plays(cues); public void Moves() { } public void Rests() => Count.Rests();
        public string Shows { get { var (from, to, way) = Count.Picture(); return from == null ? to : way <= 0 ? from : $"{from}>{to}"; } }
    }
    private static void S7ACounterShowsTwoNumbersAndNoOther()
    {
        foreach (string id in new[] { "graphite", "paper", "paper-expanded" }) foreach (bool showing in new[] { false, true }) foreach (bool early in new[] { false, true })
        {
            var stage = new S7Stage(S7Look(id, showing)); var part = new S7Counter(); stage.Player.Attach("steps.facts", part); PlayCue cue = stage.Style.Play(S7Event(SolveKind.Committed)).Cues.Single(one => one.Part == "steps.facts"); string what = $"{id}, {(showing ? "full" : "calm")}"; Check(cue.Ms <= 300, what);
            // The reading comes with the event, before it or after it. Who reads has the new number at once, and the picture goes from the one to the other.
            void Commit(ulong turn, string value) { if (early) part.Count.Put(value); stage.Player.Happened(S7Event(SolveKind.Committed, turn)); if (!early) part.Count.Put(value); Equal(part.Count.Value, value, what + ": a reader gets the old number"); }
            Equal(part.Shows, "803"); Commit(1, "801"); var shown = new List<string>(); for (double ms = 0; ms <= 1500; ms += 10) { stage.At(ms); Equal(part.Count.Value, "801"); if (shown.LastOrDefault() != part.Shows) shown.Add(part.Shows); } Sequence(shown, new[] { "803", "803>801", "801" }, what + ": " + string.Join(", ", shown)); Check(!stage.Player.Runs, what);
            // Another act in the middle of the turn: the newest number at once, and it stays.
            stage.At(2000); Commit(2, "799"); stage.At(2000 + cue.At + cue.Ms / 2.0); Equal(part.Shows, "801>799", what); Commit(3, "796"); Equal(part.Shows, "796", what + ": another act in the turn"); for (double ms = 2000 + cue.At + cue.Ms; ms < 5000; ms += 10) { stage.At(ms); Equal(part.Shows, "796", what); }
            // So it does when the other act leaves the number as it is, or says it a frame later.
            stage.At(6000); Commit(6, "794"); stage.At(6000 + cue.At + cue.Ms / 2.0); stage.Player.Happened(S7Event(SolveKind.Refused, 6)); Equal(part.Shows, "794", what + ": a refusal in the turn"); stage.At(8000); Commit(7, "792"); stage.At(8000 + cue.At + cue.Ms / 2.0); stage.Player.Happened(S7Event(SolveKind.Committed, 8)); Equal(part.Shows, "792", what + ": an act that changes no number"); stage.At(8000 + cue.At + cue.Ms / 2.0 + 16); part.Count.Put("791"); Equal(part.Shows, "791", what + ": a late reading"); stage.At(11000);
            // A cut ends it; a number that stood there before the act was told does not go back; a change without an act stands at once.
            Commit(9, "790"); stage.At(11000 + cue.At + 20); stage.Player.Cut(); Equal(part.Shows, "790", what + ": a cut"); part.Count.Put("788"); Equal(part.Shows, "788", what); stage.Player.Happened(S7Event(SolveKind.Committed, 10)); Equal(part.Shows, "788", what + ": the old number comes back");
        }
        // With reduced motion it does not turn.
        foreach (bool early in new[] { false, true }) { var still = new S7Stage(S7Look("paper", true, true)); var part = new S7Counter(); still.Player.Attach("steps.facts", part); if (early) part.Count.Put("801"); still.Player.Happened(S7Event(SolveKind.Committed)); if (!early) part.Count.Put("801"); Check(part.Shows == "801" && !still.Player.Runs, "a counter turns with reduced motion"); }
    }

    private static void S7APreviewRunsNoPlay()
    {
        foreach (string id in S7Styles.Prepend(PlainStyle.Id)) foreach (bool showing in new[] { false, true }) foreach (SolveKind kind in new[] { SolveKind.PreviewShown, SolveKind.PreviewDropped, SolveKind.PreviewStale }) { Play play = S7Look(id, showing).Play(S7Event(kind)); Check(play.Cues.Count == 1 && !play.Name.Contains('/'), $"{id}: {kind} runs {play.Name}"); }
        foreach (string kind in new[] { "PreviewShown", "PreviewDropped", "PreviewStale" }) { StyleResolver styles = S7Resolver(new List<string>(), new Dictionary<string, string?> { ["good/style.json"] = S1Style("good", $"\"plays\": {{\"{kind}\": \"scenes/commit.json\"}}"), ["good/scenes/commit.json"] = S7Play() }); Check(styles.Why("good")?.Contains(kind, StringComparison.Ordinal) == true, kind + " may start a play: " + styles.Why("good")); }
    }

    private static void S7AFrameOfAPlayAllocatesNothing()
    {
        foreach (string id in S7Styles.Prepend(PlainStyle.Id))
        {
            StyleLook look = S7Look(id, true); double clock = 0; var player = new Player(() => clock, () => look); var quiet = new S7Quiet(); foreach (string part in new[] { "commit", "timeline", "rail", "local", "global", "stops", "window.over", "finish", "shelf", "steps" }) player.Attach(part, quiet);
            long Frames(ulong revision)
            {
                clock = revision * 100; player.Happened(S7Event(SolveKind.Committed, revision)); player.Happened(S7Event(SolveKind.PiecePlaced, revision)); player.Happened(S7Event(SolveKind.Solved, revision)); long before = GC.GetAllocatedBytesForCurrentThread(); int frames = 0;
                while (player.Runs) { clock += .004; player.Tick(); frames++; } long after = GC.GetAllocatedBytesForCurrentThread(); Check(frames > 20, "no frame of a play"); return after - before;
            }
            Frames(1); Equal(Frames(2), 0L, id + ": bytes in the frames of a play");
        }
    }
    // Reads what a part reads when it draws.
    private sealed class S7Quiet : IPlayed
    {
        private IReadOnlyList<PlayedCue> cues = Array.Empty<PlayedCue>(); public double Sum;
        public void Plays(IReadOnlyList<PlayedCue> now) => cues = now; public void Rests() { }
        public void Moves() { for (int i = 0; i < cues.Count; i++) Sum += cues[i].Eased + cues[i].Item(2, 5) + cues[i].Time(1); }
    }

    private static void S7APartThatFailsPlaysNoMore()
    {
        foreach (int when in new[] { 0, 1, 2 })
        {
            var said = new List<string>(); double clock = 0; var player = new Player(() => clock, () => new S7Own()) { Report = said.Add }; var good = new S7Part(); player.Attach("timeline", new S7Broken(when)); player.Attach("timeline", good); player.Attach("commit", new S7Broken(when));
            for (ulong turn = 1; turn < 4; turn++) { player.Happened(S7Event(SolveKind.Committed, turn)); for (int i = 0; i < 50; i++) { clock += .02; if (player.Runs) player.Tick(); } } Equal(said.Count, 2, "each part that fails is said once: " + string.Join(" | ", said)); Check(!player.Runs && good.Seen.Count == 3, "another part is kept from its play"); good.Ended("beside one that fails");
        }
        // A form that fails at a point takes only the place from the cue.
        var lost = new List<string>(); var odd = new Player(() => 0, () => new S7Own()) { Report = lost.Add, Where = (part, _) => part == "commit" ? throw new InvalidOperationException("no corner") : new PartPoint(3, 4) }; var key = new S7Part(); var line = new S7Part(); odd.Attach("commit", key); odd.Attach("timeline", line); for (ulong turn = 1; turn < 4; turn++) odd.Happened(S7Event(SolveKind.Committed, turn)); Equal((key.Now.Single().From, line.Now.Single().From, lost.Count), ((PartPoint?)null, new PartPoint(3, 4), 1));
        // One that goes away in the middle is told nothing more, and the clock does not run for it.
        S7Stage stage = S7Full(); stage.Player.Happened(S7Event(SolveKind.LockSet)); stage.At(20); stage.Player.Detach(stage["locks"]); int told = stage["locks"].Told.Count; Check(!stage.Player.Runs && stage.Woke.Last() == false, "the clock runs for a part that is gone"); stage.At(400); Equal(stage["locks"].Told.Count, told);
    }
    private sealed class S7Broken : IPlayed
    {
        private readonly int when; public S7Broken(int when) => this.when = when; private void Fail(int at) { if (at == when) throw new InvalidOperationException("no brush"); }
        public void Plays(IReadOnlyList<PlayedCue> cues) => Fail(0); public void Moves() => Fail(1); public void Rests() => Fail(2);
    }

    private static void S7SolvingShowingAndStill()
    {
        foreach (string id in S7Styles.Prepend(PlainStyle.Id))
        {
            SolveEvent commit = S7Event(SolveKind.Committed); Play calm = S7Look(id).Play(commit), full = S7Look(id, true).Play(commit), still = S7Look(id, true, true).Play(commit); JsonNode file = JsonNode.Parse(S7Disk(id + "/scenes/commit.json"))!;
            foreach (var (play, way) in new[] { (calm, "calm"), (full, "full") }) Sequence(play.Cues.Select(cue => (cue.At, cue.Ms, cue.Part, cue.Point, cue.Move)), file[way]!.AsArray().Select(cue => ((int)cue!["at"]!, (int)cue["ms"]!, (string)cue["part"]!, (string)cue["point"]!, (string)cue["move"]!)), $"{id}, {way}");
            Check(still.Cues.Count > 0 && still.Cues.All(cue => cue.At == 0 && cue.Ms == 0 && !cue.Burst), id + ": something moves with reduced motion");
            // With reduced motion every play is over within its event: the parts know which cues they were, and nobody asks for a frame.
            var stage = new S7Stage(S7Look(id, true, true), "commit", "timeline", "rail", "stops", "finish"); stage.Player.Allows = _ => true;
            foreach (SolveKind kind in Enum.GetValues<SolveKind>()) { stage.Player.Happened(S7Event(kind, (ulong)kind + 1)); stage.Ended($"{id}, reduced, {kind}"); } Check(stage.Woke.Count == 0 && stage.Parts.Values.Any(part => part.Seen.Count > 0), id + ": reduced motion asks for frames");
        }
    }

    private static void S7SeveralOfOneCue()
    {
        PlayedCue Cue(PlayCue cue) => new("p", null, cue, 0, cue.Point, new Move("m", 0, new[] { 1 / 3.0, 1 / 3.0, 2 / 3.0, 2 / 3.0 }, ""), null, null); double Round(double value) => Math.Round(value, 3);
        // Five pins 160 apart in 860: each has 220, and a sixth falls with the fifth.
        PlayedCue pins = Cue(new PlayCue(0, "rail", "cell.n", "reward.mark", 860) { Spread = new PlaySpread(160, "order", 5) }); pins.Share = 270 / 860.0; Sequence(Enumerable.Range(0, 7).Select(one => Round(pins.Item(one, 7))), new[] { 1, .5, 0, 0, 0, 0, 0 }); pins.Share = 750 / 860.0; Sequence(Enumerable.Range(3, 4).Select(one => Round(pins.Item(one, 7))), new[] { 1, .5, .5, .5 });
        // More than there is time for come closer together, and the last ends with the cue.
        PlayedCue many = Cue(new PlayCue(0, "rail", "cell.n", "solve.light", 1000) { Spread = new PlaySpread(60, "in", null) }); many.Share = .875; Equal((Round(many.Item(0, 35)), Round(many.Item(34, 35))), (1.0, .5)); many.Share = 1; Check(Enumerable.Range(0, 35).All(one => many.Item(one, 35) == 1), "one of many has not ended with the cue");
        PlayedCue again = Cue(new PlayCue(0, "commit", "in", "control.refuse", 240) { Repeat = new PlayRepeat(2, 120) }); again.Share = .75; Equal((Round(again.Time(0)), Round(again.Time(1)), Round(again.Eased)), (1.0, .5, .75));
    }

    // ----- the file -----

    private static string S7Play(Action<JsonObject>? change = null, string? cue = null)
    {
        var play = (JsonObject)JsonNode.Parse("""{"format": "magic600-style-play", "version": 1, "calm": [], "full": [{"at": 0, "part": "commit", "point": "in", "move": "control.press", "ms": 60, "for": []}]}""")!; if (cue != null) play["full"]![0] = JsonNode.Parse(cue); change?.Invoke(play); return play.ToJsonString();
    }
    private static StyleFile S7PlainFile => StyleFile.Read(PlainStyle.Id, S1Text, Design, Themes(), null);

    private static void S7AWrongPlayIsRefused()
    {
        StyleFile plain = S7PlainFile; string Cue(string rest, string at = "\"at\": 0", string part = "\"part\": \"commit\"", string point = "\"point\": \"in\"", string move = "\"move\": \"control.press\"", string ms = "\"ms\": 60", string events = "\"for\": []") => "{" + string.Join(", ", new[] { at, part, point, move, ms, events, rest }.Where(one => one.Length > 0)) + "}";
        void Wrong(string word, string text, string scene = "commit") { string? why = null; try { PlayFile.Read($"good/scenes/{scene}.json", text, plain); } catch (FormatException error) { why = error.Message; } Check(why != null, $"{scene} is taken: {text}"); Check(why!.Contains(word, StringComparison.Ordinal) && !why.Contains('\n'), $"{text}: {why}"); }
        void Right(string text, string scene = "commit") => PlayFile.Read($"good/scenes/{scene}.json", text, plain); void Bad(string word, string cue, string scene = "commit") => Wrong(word, S7Play(cue: cue), scene); void Good(string cue, string scene = "commit") => Right(S7Play(cue: cue), scene);
        Right(S7Play()); Wrong("empty", " "); Wrong("line 1", "{"); Wrong("no list of names", "[]"); Wrong("magic600-style", S7Play(play => play["format"] = "magic600-style")); Wrong("version 2", S7Play(play => play["version"] = 2)); Wrong("colour", S7Play(play => play["colour"] = 1)); Wrong("full", S7Play(play => play.Remove("full"))); Wrong("calm is repeated", S7Play().Replace("\"calm\"", "\"calm\": [], \"calm\"", StringComparison.Ordinal)); Wrong("solve.stil", S7Play(play => play["after"] = "solve.stil"));
        // Names.
        Bad("steps.nowhere", Cue("", part: "\"part\": \"steps.nowhere\"")); Bad("slot", Cue("", point: "\"point\": \"slot\"")); Bad("cell.35", Cue("", part: "\"part\": \"rail\"", point: "\"point\": \"cell.35\"")); Good(Cue("", part: "\"part\": \"rail\"", point: "\"point\": \"cell.34\"")); Bad("bounce", Cue("", move: "\"move\": \"bounce\"")); Bad("Commited", Cue("", events: "\"for\": [\"Commited\"]")); Bad("no event", Cue("", events: "\"for\": [3]")); Bad("when", Cue("\"when\": 3"));
        foreach (string key in new[] { "at", "part", "point", "move", "ms", "for" }) Wrong(key, S7Play(play => ((JsonObject)play["full"]![0]!).Remove(key))); Bad("at", Cue("", at: "\"at\": -1")); Bad("ms", Cue("", ms: "\"ms\": 10.5")); Bad("ms", Cue("", ms: "\"ms\": \"60\""));
        // Times: a play, particles, and a light that passes, which is none; a reward, an orbit's in full, the core's own movement, the change of room.
        string Ends(int at, int ms, string rest = "", string part = "commit", string point = "in", string move = "light.pass") => Cue(rest, $"\"at\": {at}", $"\"part\": \"{part}\"", $"\"point\": \"{point}\"", $"\"move\": \"{move}\"", $"\"ms\": {ms}");
        Good(Ends(500, 900)); Bad("1401", Ends(501, 900)); Good(Ends(100, 800, "\"burst\": true")); Bad("901", Ends(101, 800, "\"burst\": true")); Good(Ends(0, 2400), "reward-solve"); Bad("2401", Ends(1, 2400), "reward-solve"); Good(Ends(0, 5000), "reward-orbit"); Wrong("2401", S7Play(play => { play["calm"] = play["full"]!.DeepClone(); }, Ends(1, 2400)), "reward-orbit");
        Good(Ends(150, 2500, part: "local", point: "piece", move: "part.grow"), "reward-block"); Bad("2650", Ends(150, 2500, part: "commit", move: "part.grow"), "reward-block"); Bad("5150", Ends(150, 5000, part: "local", point: "piece", move: "part.grow"), "reward-block"); Good(Ends(0, 1900, part: "stage", point: "centre", move: "room.change"), "stage"); Bad("1901", Ends(0, 1901, part: "stage", point: "centre", move: "room.change"), "stage"); Bad("change of room", Ends(0, 10), "stage");
        Right(S7Play(play => play["full"] = new JsonArray(Enumerable.Range(0, 40).Select(_ => JsonNode.Parse(Cue(""))).ToArray()))); Wrong("41", S7Play(play => play["full"] = new JsonArray(Enumerable.Range(0, 41).Select(_ => JsonNode.Parse(Cue(""))).ToArray())));
        // A word or a number never moves, not as a goal either.
        foreach (var (part, point) in new[] { ("steps.facts", "centre"), ("el.number", "centre"), ("keys", "centre"), ("console.line", "centre"), ("el.mount", "title") }) { Bad("a word or a number", Ends(0, 60, part: part, point: point)); Bad("a word or a number", Cue($"\"to\": {{\"part\": \"{part}\", \"point\": \"{point}\"}}")); }
        // But for a counter in a commit, for at most 300 and nowhere else.
        string Turns(int ms, string part = "steps.facts", string move = "strip.change", string rest = "") => Ends(100, ms, rest, part, "centre", move); Good(Turns(300)); Bad("301", Turns(301)); Bad("a word or a number", Turns(200), "back"); Bad("a word or a number", Turns(200), "reward-orbit"); Bad("a word or a number", Turns(200, move: "part.grow")); Bad("a word or a number", Turns(200, "keys")); Bad("a word or a number", Turns(200, rest: "\"burst\": true"));
        // What the format was given besides.
        Good(Cue("\"to\": {\"part\": \"rail\", \"point\": \"cell.n\"}")); Bad("rails", Cue("\"to\": {\"part\": \"rails\", \"point\": \"cell.n\"}")); Bad("point", Cue("\"to\": {\"part\": \"rail\"}")); Good(Cue("\"step\": 2"), "reward-solve"); Bad("step", Cue("\"step\": 3"), "reward-solve"); Bad("step", Cue("\"step\": 1")); Bad("burst", Cue("\"burst\": 1"));
        Good(Cue("\"spread\": {\"step\": 19, \"order\": \"left\", \"cap\": 4}")); Bad("begins after", Cue("\"spread\": {\"step\": 20, \"order\": \"left\", \"cap\": 4}")); Bad("sideways", Cue("\"spread\": {\"step\": 5, \"order\": \"sideways\"}")); Bad("spread", Cue("\"spread\": {\"order\": \"left\"}")); Good(Cue("\"repeat\": {\"count\": 2}")); Bad("repeat", Cue("\"repeat\": {\"count\": 1}")); Bad("begins after", Cue("\"repeat\": {\"count\": 2, \"step\": 60}")); Bad("a spread and a repeat", Cue("\"repeat\": {\"count\": 2}, \"spread\": {\"step\": 5, \"order\": \"left\"}"));
        // What an event may start, in a style's own file.
        void Plays(string? word, string plays) { var styles = S7Resolver(new List<string>(), new Dictionary<string, string?> { ["good/style.json"] = S1Style("good", "\"plays\": " + plays), ["good/scenes/commit.json"] = S7Play(), ["good/scenes/stage.json"] = S7Play(), ["good/scenes/reward-orbit.json"] = S7Play() }); string? why = styles.Why("good"); Check(word == null ? why == null : why?.Contains(word, StringComparison.Ordinal) == true, plays + ": " + why); }
        Plays(null, "{\"Committed\": \"scenes/commit.json\", \"LockSet\": {\"part\": \"locks\", \"point\": \"layer.0\", \"move\": \"lock.set\"}}"); Plays("stage", "{\"Committed\": \"scenes/stage.json\"}"); Plays("reward-orbit", "{\"Committed\": \"scenes/reward-orbit.json\"}"); Plays(null, "{\"OrbitFinished\": \"scenes/reward-orbit.json\"}");
        Plays("lock.sets", "{\"LockSet\": {\"part\": \"locks\", \"point\": \"layer.0\", \"move\": \"lock.sets\"}}"); Plays("layers", "{\"LockSet\": {\"part\": \"layers\", \"point\": \"layer.0\", \"move\": \"lock.set\"}}"); Plays("nook", "{\"LockSet\": {\"part\": \"locks\", \"point\": \"nook\", \"move\": \"lock.set\"}}"); Plays("ms", "{\"LockSet\": {\"part\": \"locks\", \"point\": \"layer.0\", \"move\": \"lock.set\", \"ms\": 3}}"); Plays("a word or a number", "{\"LockSet\": {\"part\": \"keys\", \"point\": \"centre\", \"move\": \"lock.set\"}}");
    }

    private static void S7EveryPlayOfTheStylesIsRead()
    {
        StyleFile plain = S7PlainFile;
        foreach (string id in S7Styles.Prepend(PlainStyle.Id))
        {
            string[] files = Directory.GetFiles(FileAt($"data/design/styles/{id}/scenes"), "*.json").Select(file => Path.GetFileNameWithoutExtension(file)).OrderBy(name => name, StringComparer.Ordinal).ToArray(); Sequence(files, new[] { "back", "commit", "refused", "reward-block", "reward-orbit", "reward-piece", "reward-solve", "stage" }, id); foreach (string file in files) PlayFile.Read($"{id}/scenes/{file}.json", S7Disk($"{id}/scenes/{file}.json"), plain);
            // Every event starts something, with a move that has an ease, in each scene and with nothing said.
            foreach (bool showing in new[] { false, true }) { StyleLook look = S7Look(id, showing); foreach (SolveKind kind in Enum.GetValues<SolveKind>()) { Play play = look.Play(S7Event(kind)); Check(play.Cues.Count > 0, $"{id}: {kind} starts nothing"); foreach (PlayCue cue in play.Cues) Equal(look.Move(cue.Move).Ease.Count, 4); Check(ReferenceEquals(look.Play(S7Event(kind)), play), "a play is made twice"); } }
        }
        // The numbers that the packages give and the brief took back: a light that passes ends at 1,000 and at 1,400, the pins of graphite at 1,160, the way back in the core after 2,500.
        PlayCue One(string id, SolveKind kind, string move, string part) => S7Look(id, true).Play(S7Event(kind)).Cues.Where(cue => cue.Move == move && cue.Part == part).MaxBy(cue => cue.At + cue.Ms)!; int End(PlayCue cue) => cue.At + cue.Ms;
        Equal((End(One("graphite-expanded", SolveKind.Committed, "light.pass", "window.over")), S7Look("paper-expanded", true).Play(S7Event(SolveKind.Committed)).Cues.Where(cue => cue.Move == "light.pass").Max(End), S7Look("paper-bold", true).Play(S7Event(SolveKind.Committed)).Cues.Where(cue => cue.Move == "light.pass").Max(End), End(One("graphite", SolveKind.Committed, "reward.mark", "rail")), One("paper", SolveKind.BlockJoined, "part.grow", "local").Ms), (1000, 1400, 1400, 1160, 2500));
    }

    private static void S7AWrongFileLeavesTheRest()
    {
        // A style whose play is broken: it is said once, plain's play runs in its place, and everything else of the style stands.
        var said = new List<string>(); TokenSet tokens = S1Ways().First().Tokens; SolveEvent commit = S7Event(SolveKind.Committed); StyleResolver styles = S7Resolver(said, new Dictionary<string, string?> { ["good/style.json"] = S1Style("good", "\"moves\": {\"mount.open\": {\"calm\": 140}}, \"plays\": {\"Committed\": \"scenes/commit.json\", \"Refused\": \"scenes/refused.json\"}"), ["good/scenes/commit.json"] = "{", ["good/scenes/refused.json"] = S7Play() });
        foreach (bool showing in new[] { false, true }) { StyleLook look = styles.Look("good", tokens, showing); Equal((look.Name, look.Play(commit).Name, look.Play(S7Event(SolveKind.Refused)).Name, styles.Why("good")), ("good", "plain/scenes/commit.json", "good/scenes/refused.json", (string?)null)); } Check(said.Count == 1 && said[0].Contains("good/scenes/commit.json", StringComparison.Ordinal) && said[0].Contains("line 1", StringComparison.Ordinal), string.Join(" | ", said));
        // What a style does not say, and every event of plain itself, is plain's; the window of plain stands also without its plays.
        Equal(styles.Look("good", tokens).Play(S7Event(SolveKind.LockSet)).Cues.Single().Move, "lock.set"); Equal(styles.Look(PlainStyle.Id, tokens).Play(commit).Name, "plain/scenes/commit.json"); said.Clear();
        styles = S7Resolver(said, new Dictionary<string, string?> { ["plain/scenes/commit.json"] = null }); StyleLook plain = styles.Look(PlainStyle.Id, tokens); for (int i = 0; i < 2; i++) Equal(plain.Play(commit), Play.None); Check(styles.Why(PlainStyle.Id) == null && plain.Play(S7Event(SolveKind.Jumped)).Cues.Count > 0 && said.Count == 1 && said[0].Contains("not there", StringComparison.Ordinal), string.Join(" | ", said));
    }

    private static void S7ThePointsAreThoseOfThePartsFile()
    {
        using JsonDocument file = JsonDocument.Parse(Repo("docs/progress/1.0/k2-style-parts.json")); StyleFile plain = S7PlainFile; int checkedPoints = 0;
        foreach (JsonElement part in file.RootElement.GetProperty("parts").EnumerateArray())
        {
            string id = part.GetProperty("id").GetString()!; if (!plain.Words!.Kin.ContainsKey(id) && id != PlayPoints.StagePart) continue; string[] said = part.TryGetProperty("points", out JsonElement list) && list.ValueKind == JsonValueKind.Array ? list.EnumerateArray().Select(one => one.GetString()!).ToArray() : Array.Empty<string>();
            foreach (string point in said) { Check(PlayPoints.Of(id).Contains(point), $"{id} has the point {point} in the parts file, and no play finds it"); checkedPoints++; }
            // Nothing stands here that the file has not, but for the middle and what S7.2 added.
            foreach (string point in PlayPoints.Of(id)) Check(said.Contains(point) || point is "centre" or "edge" or "step.0..6" or "tool.0..11", $"{id} has no point {point} in the parts file");
        }
        Check(checkedPoints > 60, "the points of the parts file were not read"); Check(PlayPoints.Has("rail", "cell.n") && PlayPoints.Has("rail", "cell") && PlayPoints.Has("dial", "place.59") && !PlayPoints.Has("dial", "place.60") && PlayPoints.Has("timeline", "goal.120") && !PlayPoints.Has("rail", "cell.") && !PlayPoints.Has("rail", "cell.x") && !PlayPoints.Has("commit", ""), "the families of points");
        Equal((PlayPoints.For("cell.n", S7Event(SolveKind.OrbitFinished, orbit: 12)), PlayPoints.For("cell.n", S7Event(SolveKind.Committed)), PlayPoints.For("now", S7Event(SolveKind.OrbitFinished, orbit: 12))), ("cell.12", "cell.n", "now"));
    }
}
