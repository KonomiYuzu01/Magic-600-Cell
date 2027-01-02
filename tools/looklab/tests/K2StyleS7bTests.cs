using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using Magic600.Chrome;

// The second part of the plays (S7.7 to S7.9, S7.11 and S7.12 of docs/progress/1.0/k2-round/S7.md). What must never happen stands first: a counter that
// slows what it counts, a press that waits, a play that the solver did not ask for.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleS7bTests() => new Action[]
    {
        S7bEachPictureHasItsTime, S7bACutPlayEndsWithItsPicture, S7bNothingIsWrittenOrMadeInAPlay, S7bAPlayIsCountedWhole, S7bCountingChangesNoPicture, S7bWhatIsMeasuredIsNeverLostInSilence, S7bTheBenchPlaysAtItsSpeed,
        S7bAPressNeverWaitsForAMove, S7bAPressTurnsAMoveRound, S7bAMoveBeginsWhenItsLayoutIsSeen, S7bByKeyboardAPanelIsThereAtOnce, S7bOneClockForThePlaysAndTheWindow, S7bWithoutMovementsTheChangedPlaceIsMarked, S7bTheSettingSaysHowMuchMoves,
        S7bWhatMovesInTheWindow, S7bTheGroundClosesOverTheChange, S7bOnlyTheFirstPieceAndBlockAreRewarded, S7bARewardEndsWithTheNextAct,
    }.Select(run => (run.Method.Name, run));

    // ----- the counter -----

    // A window that shows pictures: the player steps, and a little later the picture is on the screen. What is to be written waits until the test lets it.
    private sealed class S7bFilm : IDisposable
    {
        private readonly string folder = Path.Combine(Path.GetTempPath(), "s7b-" + Guid.NewGuid().ToString("N")); public double Ms; public readonly Player Player; public readonly PlayTimes Times; public readonly List<Action> Waits = new(); public readonly List<string> Said = new(); public readonly S7Quiet Part = new();
        public S7bFilm(IPartStyle style, string[] parts, int room = PlayTimes.Room, string name = "times.tsv")
        {
            Directory.CreateDirectory(folder); Player = new Player(() => Ms / 1000, () => style); foreach (string part in parts) Player.Attach(part, Part); Times = new PlayTimes(Path.Combine(folder, name), () => Ms / 1000, Waits.Add, room) { Report = Said.Add }; Player.Times = Times;
        }
        // One picture: what happens in it, at its beginning, and when it is shown.
        public void Picture(double at, double shown, Action? happens = null) { Ms = at; happens?.Invoke(); if (Player.Runs) Player.Tick(); Ms = shown; Times.Shown(Player.Runs); }
        public void Write() { foreach (Action one in Waits.ToArray()) one(); Waits.Clear(); }
        public string Text => File.ReadAllText(Times.Path);
        public Dictionary<string, string>[] Lines { get { string[] all = Text.Split('\n', StringSplitOptions.RemoveEmptyEntries), head = all[0].Split('\t'); return all.Skip(1).Where(line => line[0] != '#').Select(line => head.Zip(line.Split('\t')).ToDictionary(one => one.First, one => one.Second)).ToArray(); } }
        public void Dispose() => Directory.Delete(folder, true);
    }
    private static double S7bNumber(Dictionary<string, string> line, string key) => double.Parse(line[key], CultureInfo.InvariantCulture);

    private static void S7bEachPictureHasItsTime()
    {
        using var film = new S7bFilm(new S7Own(), new[] { "commit", "timeline" }); film.Picture(0, 10); film.Picture(10, 20);
        // The event comes in the middle of a picture's work, and that work is long: the picture that shows it is a late one, and the play's.
        film.Picture(25, 50, () => film.Player.Happened(S7Event(SolveKind.Committed))); film.Picture(51, 60); film.Picture(61, 90); film.Picture(535, 540); film.Picture(541, 550); film.Times.Close();
        var lines = film.Lines; Sequence(lines.Select(line => S7bNumber(line, "frame_ms")), new[] { 30.0, 10, 30, 450 }, "the time of each picture"); Sequence(lines.Select(line => S7bNumber(line, "since_ms")), new[] { 25.0, 35, 65, 515 }, "since the event"); Sequence(lines.Select(line => S7bNumber(line, "stands_ms")), new[] { 0.0, 26, 36, 510 }, "where the play stood");
        Sequence(lines.Select(line => line["state"]), new[] { "runs", "runs", "runs", "ends" }); Check(lines.All(line => (line["play"], line["style"], line["event"], line["turn"], line["parts"]) == ("commit", "own", "Committed", "1", "2")), "the play by its name");
        Sequence(lines.Select(line => S7bNumber(line, "shown_qpc")), new[] { 50.0, 60, 90, 540 }.Select(ms => Math.Round(ms / 1000 * System.Diagnostics.Stopwatch.Frequency)), "the machine's own count, by which another program's list is laid beside it");
    }

    private static void S7bACutPlayEndsWithItsPicture()
    {
        using var film = new S7bFilm(new S7Own(), new[] { "commit", "timeline" }); film.Picture(0, 10, () => film.Player.Press("commit", "in")); film.Picture(20, 30, () => film.Player.Happened(S7Event(SolveKind.Committed))); film.Picture(200, 210);
        // The next act comes in the middle of it: the picture in which it ends is the last of the old play and the first of the new one.
        film.Picture(220, 230, () => film.Player.Happened(S7Event(SolveKind.TurnedBack, 2))); film.Picture(240, 250, () => { film.Player.Happened(S7Event(SolveKind.Redone, 3)); film.Player.Happened(S7Event(SolveKind.Jumped, 4)); }); film.Times.Close();
        Sequence(film.Lines.Select(line => $"{line["event"]} {line["play"]} {line["frame_ms"]} {line["state"]}"), new[] { "press control.press  runs", "press control.press 20.000 cut", "Committed commit 20.000 runs", "Committed commit 180.000 runs", "Committed commit 20.000 cut", "TurnedBack back 20.000 runs", "TurnedBack back 20.000 cut", "Redone back 20.000 cut", "Jumped back 20.000 runs" }, string.Join(" | ", film.Lines.Select(line => string.Join(',', line.Values))));
    }

    private static void S7bNothingIsWrittenOrMadeInAPlay()
    {
        foreach (string id in S7Styles.Prepend(PlainStyle.Id))
        {
            using var film = new S7bFilm(S7Look(id, true), new[] { "commit", "timeline", "rail", "local", "global", "stops", "window.over", "finish", "shelf", "steps" }); double at = 0; string head = film.Text;
            long Frames(ulong revision)
            {
                film.Ms = at += 20; film.Player.Happened(S7Event(SolveKind.Committed, revision)); film.Player.Happened(S7Event(SolveKind.PiecePlaced, revision)); film.Player.Happened(S7Event(SolveKind.Solved, revision)); int frames = 0; long before = GC.GetAllocatedBytesForCurrentThread();
                while (film.Player.Runs) { film.Ms = at += 3; film.Player.Tick(); film.Ms = at += 1; film.Times.Shown(film.Player.Runs); frames++; } long after = GC.GetAllocatedBytesForCurrentThread(); Check(frames > 20, "no frame of a play"); return after - before;
            }
            Frames(1); Equal(Frames(2), 0L, id + ": bytes in the frames of a play that is counted"); Equal(film.Waits.Count, 0, id + ": something is to be written in a play");
            // Nothing is asked for right after it either, where the next one may begin; only when it has been quiet.
            film.Picture(at + 400, at + 401); Equal(film.Waits.Count, 0, id + ": it writes at once after a play"); film.Picture(at + 600, at + 601); Equal((film.Waits.Count, film.Text), (1, head)); int lines = 0; film.Write(); lines = film.Lines.Length; Check(lines > 40, $"{id}: {lines} lines"); film.Picture(at + 2000, at + 2001); Equal(film.Waits.Count, 0, id + ": nothing is written twice");
            // A play that runs while the last one is being written keeps its own.
            at += 3000; film.Ms = at; Frames(3); film.Picture(at + 600, at + 601); Equal(film.Waits.Count, 1); at += 700; Frames(4); film.Picture(at + 600, at + 601); Equal(film.Waits.Count, 1, id + ": two write at once"); film.Write(); film.Times.Close(); Check(film.Lines.Select(line => line["turn"]).Distinct().Count() >= 8 && film.Lines.Length > lines * 2 - 9, $"{id}: {film.Lines.Length} lines of {lines} each two"); Equal(film.Said.Count, 0);
        }
    }

    private static void S7bAPlayIsCountedWhole()
    {
        // Nobody draws it yet, or one part of many: it has its pictures to the end of its last cue, and says how many parts draw it.
        foreach (string[] parts in new[] { Array.Empty<string>(), new[] { "commit" } })
        {
            using var film = new S7bFilm(new S7Own(), parts); film.Picture(0, 1, () => { film.Player.Happened(S7Event(SolveKind.Committed)); film.Player.Happened(S7Event(SolveKind.PiecePlaced)); }); for (double ms = 10; ms < 1000; ms += 10) film.Picture(ms, ms + 1); film.Times.Close();
            var lines = film.Lines; Equal((lines.Length, lines[^1]["state"], S7bNumber(lines[^1], "stands_ms"), lines[0]["parts"]), (81, "ends", 800.0, parts.Length.ToString(CultureInfo.InvariantCulture)), string.Join(", ", parts)); Check(!film.Player.Runs, "it runs on");
        }
        // An event that starts nothing is no play.
        using var none = new S7bFilm(new S7Own(), Array.Empty<string>()); none.Picture(0, 1, () => none.Player.Happened(S7Event(SolveKind.GoalNamed))); none.Times.Close(); Check(!none.Player.Runs && none.Lines.Length == 0, "an event without a play is counted");
    }

    private static void S7bCountingChangesNoPicture()
    {
        foreach (string id in S7Styles)
        {
            string[] parts = { "commit", "timeline", "rail", "steps", "shelf" }; var pictures = new List<string>[2];
            for (int way = 0; way < 2; way++)
            {
                var stage = new S7Stage(S7Look(id, true), parts); using var film = new S7bFilm(stage.Style, Array.Empty<string>()); if (way == 1) stage.Player.Times = film.Times; pictures[way] = new();
                void Event(double ms, SolveKind kind, ulong turn) { stage.Seconds = ms / 1000; stage.Player.Happened(S7Event(kind, turn)); } void Keep() => pictures[way].Add(string.Join(";", stage.Parts.Select(part => part.Key + part.Value.On + string.Join(",", part.Value.Now.Select(cue => cue.Share)) + part.Value.Told.Count)));
                Event(0, SolveKind.Committed, 1); for (double ms = 0; ms < 500; ms += 16) { stage.At(ms); Keep(); } stage.Player.Press("timeline"); Keep(); Event(510, SolveKind.Committed, 2); Event(510, SolveKind.OrbitFinished, 2); for (double ms = 511; ms < 9000; ms += 16) { stage.At(ms); Keep(); }
            }
            Sequence(pictures[1], pictures[0], id + ": counted it plays otherwise");
        }
    }

    private static void S7bWhatIsMeasuredIsNeverLostInSilence()
    {
        // More pictures than there is room for: the first stand, and the file says how many are missing.
        using (var film = new S7bFilm(new S7Own(), Array.Empty<string>(), 5)) { film.Picture(0, 1, () => film.Player.Happened(S7Event(SolveKind.LockSet))); for (double ms = 10; ms < 90; ms += 10) film.Picture(ms, ms + 1); film.Times.Close(); Equal((film.Lines.Length, film.Text.Contains("# 4 pictures found no room\n", StringComparison.Ordinal)), (5, true), film.Text); }
        // A file that cannot be written is said, and the play goes on.
        using (var film = new S7bFilm(new S7Own(), new[] { "locks" })) { film.Picture(0, 1, () => film.Player.Happened(S7Event(SolveKind.LockSet))); File.Delete(film.Times.Path); Directory.CreateDirectory(film.Times.Path); film.Picture(500, 501); film.Picture(1100, 1101); film.Write(); Check(film.Said.Count == 1 && film.Said[0].Contains("not written", StringComparison.Ordinal), string.Join(" | ", film.Said)); film.Picture(1200, 1201, () => film.Player.Happened(S7Event(SolveKind.LockSet))); Check(film.Player.Runs, "the play waits for the file"); }
        // What was measured before is never written over; an option without its file is said at the start.
        using (var film = new S7bFilm(new S7Own(), Array.Empty<string>())) { var second = new PlayTimes(film.Times.Path, () => 0); Check(second.Path != film.Times.Path && File.Exists(second.Path) && second.Path.EndsWith("times-2.tsv", StringComparison.Ordinal), second.Path); }
        Equal((PlayTimes.Asked(new[] { "a", "--play-times", "C:/x y/t.tsv" }), PlayTimes.Asked(new[] { "a" })), ("C:/x y/t.tsv", null)); foreach (string[] wrong in new[] { new[] { "--play-times" }, new[] { "--play-times", "--frame" } }) S3Refused<ArgumentException>(() => PlayTimes.Asked(wrong));
    }

    private static void S7bTheBenchPlaysAtItsSpeed()
    {
        Equal((BenchAsks.Read("style=paper").Plays, BenchAsks.Read("plays=1").Plays, BenchAsks.Read("plays=0.1 out=C:/a b").Plays), ((double?)null, 1.0, 0.1)); foreach (string wrong in new[] { "plays=yes", "plays=0", "plays=-1", "plays=20" }) S3Refused<FormatException>(() => BenchAsks.Read(wrong));
        var times = new BenchTimes(); times.Add(new[] { 1.0, 2, 3 }); times.Add(new[] { 10.0 }); Equal((times.Average, new BenchTimes().Average), (4.0, 0.0));
    }

    // ----- the window's own moves -----

    // A stage whose window moves, and what each move was told. Every move of S7Own but the key's takes 400 ms and goes evenly.
    private static (S7Stage Stage, List<(string Name, double Way)> Told, Action<string, bool, bool> Moves) S7bWindow()
    {
        S7Stage stage = S7Full(); var told = new List<(string, double)>(); return (stage, told, (name, opens, atOnce) => stage.Player.Glide(name, opens ? "panel.open" : "panel.close", opens, one => told.Add((one.Name, one.Way is 0 or 1 ? one.Way : Math.Round(one.Way, 6))), atOnce));
    }

    private static void S7bAPressNeverWaitsForAMove()
    {
        var (stage, told, moves) = S7bWindow(); moves("dock", true, false); Check(stage.Player.Runs, "nothing moves"); Equal(told[^1].Way, 0.0); stage.At(200); Equal(told[^1].Way, .5);
        // A press of another thing in the middle: the move stands at its end in the next picture, and what the press did is told beside it.
        stage.Player.Hurry(200); stage.Player.Happened(S7Event(SolveKind.Committed)); Check(stage["commit"].On, "an act waits for the window"); stage.At(210); Equal(told[^1].Way, 1.0); int count = told.Count; stage.At(300); stage.At(2000); Equal(told.Count, count, "a move that has ended is told again"); stage.Ended("after the press");
        // An act alone does not end what the window does, and the window does not end the act's play.
        stage.Seconds = 3; moves("dock", false, false); stage.Player.Happened(S7Event(SolveKind.Committed, 2)); stage.At(3200); Equal((told[^1].Way, stage["commit"].Seen.Count > 0), (.5, true));
        // Another room, style or solve: all stands at its end at once.
        stage.Player.Cut(); Equal(told[^1].Way, 0.0); stage.Ended("cut");
        // One that fails is said once and keeps nobody.
        var said = new List<string>(); var alone = new Player(() => stage.Seconds, () => stage.Style) { Report = said.Add }; int calls = 0; alone.Glide("bad", "panel.open", true, _ => { calls++; throw new Exception("no"); }); alone.Tick(); Equal((calls, said.Count, alone.Runs), (1, 1, false));
    }

    private static void S7bAPressTurnsAMoveRound()
    {
        var (stage, told, moves) = S7bWindow(); moves("dock", true, false); stage.At(200); int before = told.Count;
        // The same press that turns it round would also hurry it, and does not: it goes back from where it is, in as much of the time as there is way.
        stage.Player.Hurry(200); moves("dock", false, false); Check(told.Skip(before).All(one => one.Way == .5), "it jumps as it turns round"); stage.At(300); Equal(told[^1].Way, .25);
        moves("dock", true, false); stage.At(500); Equal(told[^1].Way, .75); moves("dock", false, false); stage.At(700); Equal(told[^1].Way, .25); stage.At(800); Equal(told[^1].Way, 0.0); stage.Ended("turned round three times");
        // Asked again for what it does already, it goes on.
        stage.Seconds = 2; moves("dock", true, false); stage.At(2100); moves("dock", true, false); stage.At(2200); Equal(told[^1].Way, .5); stage.At(2400); Equal(told[^1].Way, 1.0);
        // However often and whenever it is turned, no picture is further from the one before than its time allows.
        var random = new Random(7); bool opens = false; stage.Seconds = 5; double was = 1, at = 5000; moves("dock", false, false); for (int i = 0; i < 400; i++) { double step = random.Next(1, 30); at += step; stage.At(at); if (stage.Player.Runs) Check(Math.Abs(told[^1].Way - was) <= step / 400 + 1e-5, $"a jump from {was} to {told[^1].Way} in {step} ms"); was = told[^1].Way; if (random.Next(4) == 0) moves("dock", opens = !opens, false); }
    }

    // What opens is laid out and drawn first, and that one picture may take long: none of it is taken from the move, which would jump.
    private static void S7bAMoveBeginsWhenItsLayoutIsSeen()
    {
        var (stage, told, _) = S7bWindow(); void Laid(bool opens) => stage.Player.Glide("dock", opens ? "panel.open" : "panel.close", opens, one => told.Add((one.Name, one.Way is 0 or 1 ? one.Way : Math.Round(one.Way, 6))), false, true);
        Laid(true); stage.At(40); Equal(told[^1].Way, 0.0); stage.At(140); Equal(told[^1].Way, 0.0, "the long picture is a part of the move"); stage.At(340); Equal(told[^1].Way, .5); stage.At(540); Equal(told[^1].Way, 1.0); stage.Ended("after its layout");
        // Turned round in the middle it stays where it is for that picture, and goes back from there. A press before it began still ends it.
        stage.Seconds = 2; Laid(true); stage.At(2000); stage.At(2000); stage.At(2200); Laid(false); stage.At(2201); stage.At(2300); Equal(told[^1].Way, .5); stage.At(2400); Equal(told[^1].Way, .25); stage.At(2500); Equal(told[^1].Way, 0.0);
        stage.Seconds = 3; Laid(true); stage.At(3004); stage.Player.Hurry(3002); stage.At(3005); Equal(told[^1].Way, 1.0, "a press waits for the layout of a move"); stage.Ended("hurried");
    }

    private static void S7bByKeyboardAPanelIsThereAtOnce()
    {
        var (stage, told, moves) = S7bWindow(); moves("dock", true, true); Equal((told.Count, told[^1].Way, stage.Player.Runs, stage.Woke.Count), (1, 1.0, false, 0));
        // Also in the middle of one that the pointer began; and another panel goes on.
        moves("dock", false, false); moves("other", true, false); stage.At(100); moves("dock", true, true); Equal(told.Last(one => one.Name == "dock").Way, 1.0); stage.At(200); Equal(told[^1], ("other", .5));
        // A style without a time for it, and reduced motion, are the same: it stands there.
        foreach (StyleLook look in new[] { S7Look("graphite"), S7Look("paper", false, true) }) { var still = new S7Stage(look, "commit"); double way = -1; still.Player.Glide("dock", "panel.open", true, one => way = one.Way); Equal((way, still.Player.Runs), (1.0, false), look.Name); }
        var paper = new S7Stage(S7Look("paper"), "commit"); paper.Player.Glide("dock", "panel.open", true, _ => { }); Check(paper.Player.Runs, "paper's panels do not move"); paper.At(139); Check(paper.Player.Runs, "it ends early"); paper.At(140); Check(!paper.Player.Runs, "it ends late");
    }

    private static void S7bOneClockForThePlaysAndTheWindow()
    {
        var (stage, told, moves) = S7bWindow(); double way = 0; stage.Player.Glide("dock", "panel.open", true, one => way = one.Way); stage.Player.Happened(S7Event(SolveKind.Committed)); int asked = stage.Asked; stage.At(120); Equal(stage.Asked, asked + 1, "the clock is read more than once in a picture");
        Equal((Math.Round(way, 6), stage.Cue("timeline", "part.grow").Share), (.3, .05)); foreach (S7Part part in stage.Parts.Values) part.Told.Capacity = 4096; stage.At(130);
        long had = GC.GetAllocatedBytesForCurrentThread(); for (int i = 0; i < 20; i++) stage.At(140 + i); long made = GC.GetAllocatedBytesForCurrentThread() - had; Equal(made, 0L, "a picture of a move makes something"); stage.At(2000); asked = stage.Asked; stage.At(3000); Equal((stage.Asked, stage.Player.Runs), (asked, false));
        // The counter has the window's moves too, each by its name, for the look at how smooth a change of room is.
        using var film = new S7bFilm(new S7Own(), new[] { "commit" }); film.Picture(0, 5); film.Picture(10, 15, () => film.Player.Glide("room", "room.change", true, _ => { })); film.Picture(210, 215); film.Picture(410, 415); film.Times.Close(); film.Write();
        Sequence(film.Lines.Select(line => (line["play"], line["state"], line["parts"])), new[] { ("room.change", "runs", "1"), ("room.change", "runs", "1"), ("room.change", "ends", "1") });
    }

    private static void S7bWithoutMovementsTheChangedPlaceIsMarked()
    {
        foreach (string id in S7Styles.Prepend(PlainStyle.Id))
        {
            var stage = new S7Stage(S7Look(id, false, true), "commit", "timeline", "rail", Player.ChangedPart) { Seconds = 1 }; stage.Player.Still = () => true; stage.Player.Where = (part, point) => part == "rail" && point == "cell.n" ? null : new PartPoint(part.Length, point.Length); S7Part marks = stage[Player.ChangedPart];
            stage.Player.Happened(S7Event(SolveKind.Committed)); Check(marks.On && marks.Now.Count > 0, id + ": nothing is marked"); Check(!stage["commit"].On && !stage["timeline"].On && stage["timeline"].Seen.Count > 0, id + ": a part waits for the mark");
            Check(marks.Now.All(cue => cue.From != null && cue.Cue.Move is not ("control.press" or "play.run" or "light.pass")), id + ": a mark without a place, or on a key that did nothing else"); Check(marks.Now.Select(cue => (cue.Cue.Part, cue.Point)).Distinct().Count() == marks.Now.Count, id + ": a place is marked twice");
            stage.At(1999); Check(marks.On, id + ": the mark goes early"); stage.At(2000); Check(!marks.On && !stage.Player.Runs, id + ": the mark stays");
            // The next act takes the marks of the one before with it; the rail says where its cell is only when it knows.
            stage.Seconds = 3; stage.Player.Happened(S7Event(SolveKind.Committed, 2)); stage.At(3500); var old = marks.Now.ToArray(); stage.Player.Happened(S7Event(SolveKind.TurnedBack, 3)); Check(old.All(cue => cue.Share == 1) && marks.Now.All(cue => cue.Of!.Revision == 3), id + ": an old mark stands"); stage.At(4600); stage.Ended(id);
            // With movements nothing is marked.
            var moving = new S7Stage(S7Look(id), "commit", Player.ChangedPart); moving.Player.Where = (_, _) => new PartPoint(1, 1); moving.Player.Happened(S7Event(SolveKind.Committed)); Check(moving[Player.ChangedPart].Seen.Count == 0, id + ": a mark beside a movement");
        }
    }

    private static void S7bTheSettingSaysHowMuchMoves()
    {
        Appearance look = TuningLook(); string first = look.Store(); Equal((look.Movements, look.Resolve().FullMotion, look.Resolve().ReducedMotion), (Movements.Quiet, false, false)); Sequence(MovementWords.Each.Select(MovementWords.Of), new[] { "While solving: quiet", "Full", "None" });
        look.Movements = Movements.Full; Equal((look.ReducedMotion, look.Resolve().FullMotion), (false, true)); string full = look.Store(); Check(full != first, "the setting is not kept"); Appearance again = TuningLook(); again.Restore(full); Equal((again.Movements, again.Store()), (Movements.Full, full));
        // None is reduced motion, and the switch of that is the same setting: whoever puts it off has again what they had.
        look.Movements = Movements.None; Equal((look.ReducedMotion, look.Resolve().FullMotion), (true, false)); look.ReducedMotion = false; Equal(look.Movements, Movements.Full); look.ReducedMotion = true; Equal(look.Movements, Movements.None); look.Movements = Movements.Quiet; Equal((look.ReducedMotion, look.Store()), (false, first));
        again.Restore(first + "\nmotion=reduced"); Equal(again.Movements, Movements.None);
        // The style's times follow it, with whatever scene the host asks for.
        StyleResolver styles = S7Resolver(); ThemeFamily theme = Themes().First(one => one.Id == "graphite"); TokenSet On(bool all, bool still) => new(Design, theme, Design.ShippedDensity, 1) { FullMotion = all, ReducedMotion = still };
        Equal((styles.Look("graphite", On(false, false)).Move("room.change").Ms, styles.Look("graphite", On(true, false)).Move("room.change").Ms, styles.Look("graphite", On(false, false), true).Move("room.change").Ms, styles.Look("graphite", On(true, true), true).Move("room.change").Ms), (180, 950, 950, 0));
        Setting? row = SettingsList.Named(SettingsList.Of(look), "motion.movements"); Equal((row?.Label, row?.Value, row?.Differs, row?.Control), ("Movements", "While solving: quiet", false, "MovementsChoice")); look.Movements = Movements.Full; row = SettingsList.Named(SettingsList.Of(look), "motion.movements"); Equal((row?.Value, row?.Differs), ("Full", true));
    }

    private static SeatNow S7bSeat(string id, PaneRect at, string front, bool drawer = false, bool open = true, params string[] parts) => new(id, new Place(new Seat(id, Magic600.Chrome.Seats.Kind(id)), "box", at, parts.Length == 0 ? new[] { front } : parts, 0, null, null), parts.Length == 0 ? new[] { front } : parts, front, drawer, open);

    private static void S7bWhatMovesInTheWindow()
    {
        var window = new PaneRect(0, 0, 1000, 600); SeatNow views = S7bSeat(Magic600.Chrome.Seats.Views, new PaneRect(200, 40, 600, 400), Parts.Global), side = S7bSeat(Magic600.Chrome.Seats.Aside, new PaneRect(800, 40, 200, 560), "locks", false, true, "locks", "steps"), low = S7bSeat(Magic600.Chrome.Seats.Under, new PaneRect(200, 440, 600, 160), "timeline");
        (string, string, bool, MoveEdge)[] Of(SeatNow[] was, SeatNow[] now, bool room = false) => WindowMoves.Between(was, now, room, window).Select(one => (one.Move, one.Name, one.Opens, one.Edge)).ToArray(); var all = new[] { views, side, low };
        Sequence(Of(all, all), Array.Empty<(string, string, bool, MoveEdge)>()); Sequence(Of(Array.Empty<SeatNow>(), all), Array.Empty<(string, string, bool, MoveEdge)>(), "the window moves as it is made");
        Sequence(Of(new[] { views, low }, all), new[] { ("panel.open", "seat.aside", true, MoveEdge.Right) }); Sequence(Of(all, new[] { views, side }), new[] { ("panel.close", "seat.under", false, MoveEdge.Bottom) });
        Sequence(Of(all, new[] { views, side with { Front = "steps", Fronts = new[] { "steps" } }, low }), new[] { ("tab.change", "tab.aside", true, MoveEdge.None) });
        SeatNow shut = S7bSeat(Magic600.Chrome.Seats.Lookup, new PaneRect(0, 40, 300, 560), "shelf", true, false), open = shut with { Open = true }; Sequence(Of(new[] { views, shut }, new[] { views, open }), new[] { ("dock.open", "seat.lookup", true, MoveEdge.Left) }); Sequence(Of(new[] { views, open }, new[] { views, shut }), new[] { ("dock.open", "seat.lookup", false, MoveEdge.Left) });
        // Another room is one move of everything but the views, which jump: the puzzle is never covered by it.
        WindowChange room = WindowMoves.Between(all, new[] { views, side with { Front = "steps" } }, true, window).Single(); Equal((room.Move, room.Name, room.Opens, room.Edge), ("room.change", "room", true, MoveEdge.None)); Sequence(room.Places, new[] { side.Place.At });
        // What is wide comes down or up, also where the bar lies over it, and what is tall from its side.
        Sequence(new[] { new PaneRect(0, 42, 578, 52), new PaneRect(0, 500, 400, 100), new PaneRect(0, 42, 200, 500), new PaneRect(700, 42, 300, 558) }.Select(at => WindowMoves.EdgeOf(at, window)), new[] { MoveEdge.Top, MoveEdge.Bottom, MoveEdge.Left, MoveEdge.Right });
        // A seat that only has another size, and a view, make no move.
        Sequence(Of(all, new[] { S7bSeat(Magic600.Chrome.Seats.Views, new PaneRect(200, 40, 500, 400), Parts.Global), side with { Place = side.Place with { At = new PaneRect(700, 40, 300, 560) } }, low }), Array.Empty<(string, string, bool, MoveEdge)>()); Sequence(Of(new[] { side }, new[] { side, views }), Array.Empty<(string, string, bool, MoveEdge)>());
    }

    private static void S7bTheGroundClosesOverTheChange()
    {
        var at = new PaneRect(100, 50, 200, 80);
        // Opening: the panel is there, and the ground goes off it from its edge. Closing: it has gone, and the ground goes back to the edge. The line between them is the same.
        Equal((WindowMoves.Ground(at, MoveEdge.Left, true, .25), WindowMoves.Ground(at, MoveEdge.Left, false, .25)), ((150.0, 50.0, 150.0, 80.0), (100.0, 50.0, 50.0, 80.0))); Equal((WindowMoves.Ground(at, MoveEdge.Right, true, .25), WindowMoves.Ground(at, MoveEdge.Right, false, .25)), ((100.0, 50.0, 150.0, 80.0), (250.0, 50.0, 50.0, 80.0)));
        Equal((WindowMoves.Ground(at, MoveEdge.Bottom, true, .25), WindowMoves.Ground(at, MoveEdge.Top, false, .25)), ((100.0, 50.0, 200.0, 60.0), (100.0, 50.0, 200.0, 20.0)));
        foreach (MoveEdge edge in new[] { MoveEdge.Left, MoveEdge.Right, MoveEdge.Top, MoveEdge.Bottom }) { var (_, _, wide, high) = WindowMoves.Ground(at, edge, true, 1); Equal(wide * high, 0.0, "the ground stays over an open panel"); (_, _, wide, high) = WindowMoves.Ground(at, edge, false, 0); Equal(wide * high, 0.0, "the ground stays where a panel was"); }
    }

    // ----- what was earned -----

    private static void S7bOnlyTheFirstPieceAndBlockAreRewarded()
    {
        SolveFacts Facts(params SolveEarned[] earned) => new(0, "mixed", false, false, false, 100, earned); SolveEvent Piece(ulong revision) => S7Event(SolveKind.PiecePlaced, revision) with { Order = (long)revision }; SolveEvent Block(ulong revision) => S7Event(SolveKind.BlockJoined, revision) with { Order = (long)revision, Block = "current" };
        var firsts = new Firsts(); foreach (SolveEvent one in new[] { Piece(1), Piece(2), Block(3), Block(4) }) firsts.Hear(one, Facts()); Sequence(new[] { Piece(1), Piece(2), Block(3), Block(4) }.Select(firsts.Has), new[] { true, false, true, false });
        // A solve that is opened again had its first piece before; and while the host's facts are not read nobody can say that it is the first.
        firsts = new Firsts(); firsts.Hear(Piece(9), Facts(new SolveEarned(SolveKind.PiecePlaced, 5, 90, null))); firsts.Hear(Block(9), Facts(new SolveEarned(SolveKind.PiecePlaced, 5, 90, null))); Equal((firsts.Has(Piece(9)), firsts.Has(Block(9))), (false, true)); firsts = new Firsts(); firsts.Hear(Piece(3), null); firsts.Hear(Piece(4), Facts()); Equal((firsts.Has(Piece(3)), firsts.Has(Piece(4))), (false, false));
        // Of the pieces the host names the newest alone: where it names one already, there may have been others before. It names every block.
        firsts = new Firsts(); SolveFacts after = Facts(new SolveEarned(SolveKind.PiecePlaced, 7, 90, null), new SolveEarned(SolveKind.BlockJoined, 7, 90, null, "current")); firsts.Hear(Piece(7), after); firsts.Hear(Block(7), after); Equal((firsts.Has(Piece(7)), firsts.Has(Block(7))), (false, true)); Check(firsts.Has(S7Event(SolveKind.OrbitFinished)) && firsts.Has(S7Event(SolveKind.Solved)), "an orbit has its moment each time");
        Sequence(PlayFile.Moments.Select(Rewards.Occasion), new string?[] { Occasions.Insertion, Occasions.Block, Occasions.Orbit, Occasions.Whole, Occasions.Whole }); Equal(Rewards.Occasion(SolveKind.Committed), null);
    }

    private static void S7bARewardEndsWithTheNextAct()
    {
        Appearance look = TuningLook(); foreach (string id in S7Styles) foreach (bool showing in new[] { false, true }) foreach (SolveKind kind in PlayFile.Moments)
        {
            StyleLook its = S7Look(id, showing); var stage = new S7Stage(its, its.Play(S7Event(kind)).Cues.Concat(its.Play(S7Event(SolveKind.TurnedBack)).Cues).Select(cue => cue.Part).Distinct().ToArray()); stage.Player.Allows = of => look.Marks(Rewards.Occasion(of.Kind)!); double most = kind == SolveKind.OrbitFinished && showing ? 5000 : kind is SolveKind.ColoursRestored or SolveKind.Solved ? 2 * 2400 : 2400, still = stage.Style.Move("solve.still").Ms; string what = $"{id}, {showing}, {kind}";
            stage.Player.Happened(S7Event(kind, 1, kind == SolveKind.OrbitFinished ? 3 : null)); Check(stage.Player.Runs || its.Play(S7Event(kind)).Cues.All(cue => cue.At + cue.Ms == 0), what + ": nothing plays"); stage.At(most + still); stage.Ended(what + " is too long");
            // In its middle the next act has the window at once; and where its switch is off nothing plays at all.
            stage.Seconds = 10; stage.Player.Happened(S7Event(kind, 2, kind == SolveKind.OrbitFinished ? 3 : null)); stage.At(10300 + still); stage.Player.Happened(S7Event(SolveKind.TurnedBack, 3)); Check(stage.Parts.Values.SelectMany(part => part.Seen).Where(cue => cue.Of!.Revision == 2).All(cue => cue.Share == 1), what + " stays under the next act"); stage.At(20000); stage.Ended(what);
            look.SetMark(Rewards.Occasion(kind)!, false); int woke = stage.Woke.Count; stage.Player.Happened(S7Event(kind, 4)); Equal((stage.Player.Runs, stage.Woke.Count), (false, woke), what + " plays though it is off"); look.SetMark(Rewards.Occasion(kind)!, true);
        }
    }
}
