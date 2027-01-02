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
}
