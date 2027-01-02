using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Threading;
using System.Threading.Tasks;

namespace Magic600.Chrome;

// The counter of the plays (S7.12 of docs/progress/1.0/k2-round/S7.md): when each picture of a play was shown, for the look at how smooth it is beside the
// moving page (JOINT-LOOK.30). The program counts when it is started with `-- --play-times <file>`, and the bench on its page `plays`; tools/looklab/play_times.py
// reads the file. A play is counted whole, from its event to the end of its last cue, also where only some of its parts are drawn yet, or none.
//
// It may not change what it counts. A picture costs a few numbers in lists that stand ready, and nothing is made, written or let go of while a play runs:
// the lines are written by another thread once nothing has played for half a second, and at the end.

public enum PlayPicture { Runs, Ends, Cut }

public sealed class PlayTimes
{
    public const string Option = "--play-times", Head = "turn\tplay\tstyle\tevent\tpicture\tparts\tshown_qpc\tframe_ms\tsince_ms\tstands_ms\tcollections\tstate";
    // So many pictures wait for their writing: nine minutes of plays without a pause, at 120 a second. And how long nothing plays before they are written, in milliseconds.
    public const int Room = 1 << 16, Rest = 500;

    // One play while it runs. Told: when its event was told. At and Picture: its line of the picture that is being made.
    internal sealed class Mark { public int Turn, At, Picture = -1; public string Play = "", Style = ""; public SolveKind? Of; public double Told; }
    private struct Line { public Mark Of; public int Picture, Parts, Swept; public double Shown, Before, Stands; public PlayPicture State; }

    private readonly string path; private readonly Func<double> seconds; private readonly Action<Action> later;
    private Line[] lines, others; private int noted, shown, turns, pictures, lost, writing, swept = GC.CollectionCount(0); private double before = double.NaN, last; private bool closed;
    public Action<string> Report { get; init; } = Safe.Report;
    // The file, which is a new one: what was measured before is never written over.
    public string Path => path;

    // seconds: the clock of the machine, which the pictures are shown by. later: who writes, when a play has ended; another thread, or the test.
    public PlayTimes(string file, Func<double> seconds, Action<Action>? later = null, int room = Room)
    {
        this.seconds = seconds; this.later = later ?? (write => Task.Run(write)); lines = new Line[room]; others = new Line[room]; string folder = System.IO.Path.GetDirectoryName(file) ?? "", name = System.IO.Path.GetFileNameWithoutExtension(file), end = System.IO.Path.GetExtension(file);
        for (int i = 2; File.Exists(file); i++) file = System.IO.Path.Combine(folder, name + "-" + i.ToString(CultureInfo.InvariantCulture) + end);
        path = file; File.WriteAllText(path, Head + "\n");
    }

    // The file that a program is started with, or null. An option without its file is a wrong start, and it says so.
    public static string? Asked(IReadOnlyList<string> arguments)
    {
        for (int i = 0; i < arguments.Count; i++) if (arguments[i] == Option) return i + 1 < arguments.Count && !arguments[i + 1].StartsWith("--", StringComparison.Ordinal) ? arguments[i + 1] : throw new ArgumentException(Option + " needs the name of a file");
        return null;
    }

    // ----- what the player tells -----

    internal Mark Begins(string play, string style, SolveEvent? of) => new() { Turn = ++turns, Play = play, Style = style, Of = of?.Kind, Told = seconds() * 1000 };

    // The picture that is being made shows this play where it stands: once for each picture, whatever happens to the play within it.
    internal void Draws(Mark mark, double stands, int parts, PlayPicture state)
    {
        if (mark.Picture != pictures) { if (noted == lines.Length) { lost++; return; } mark.Picture = pictures; mark.At = noted++; }
        ref Line line = ref lines[mark.At]; line.Of = mark; line.Picture = pictures; line.Parts = parts; line.Stands = stands; line.State = state;
    }

    // ----- what the window tells -----

    // The picture has been handed to the screen. runs: whether the player still has something to play.
    public void Shown(bool runs)
    {
        // A collection of memory stops the window: a long picture that had one says so.
        double now = seconds() * 1000; int had = swept; swept = GC.CollectionCount(0); if (noted > shown) last = now;
        for (; shown < noted; shown++) { ref Line line = ref lines[shown]; line.Shown = now; line.Before = before; line.Swept = swept - had; }
        before = now; pictures++; if (!runs && noted + lost > 0 && now - last >= Rest && Volatile.Read(ref writing) == 0) Write(later);
    }

    // The end of the window: what is not written yet is written now.
    public void Close()
    {
        if (closed) return; closed = true; noted = shown; for (int i = 0; i < 2000 && Volatile.Read(ref writing) != 0; i++) Thread.Sleep(1);
        if (noted + lost > 0) Write(write => write());
    }

    private void Write(Action<Action> by)
    {
        Line[] ready = lines; int count = noted, missing = lost; lines = others; others = ready; noted = shown = lost = 0; Volatile.Write(ref writing, 1);
        by(() => { try { Put(ready, count, missing); } catch (Exception error) { Report($"The times of the plays are not written: {error.Message}"); } finally { Volatile.Write(ref writing, 0); } });
    }

    private void Put(Line[] ready, int count, int missing)
    {
        using var file = new StreamWriter(path, true); static string F(double value) => double.IsNaN(value) ? "" : value.ToString("0.000", CultureInfo.InvariantCulture);
        for (int i = 0; i < count; i++)
        {
            Line line = ready[i]; Mark of = line.Of; ready[i] = default; long ticks = (long)Math.Round(line.Shown / 1000 * Stopwatch.Frequency);
            file.Write(string.Join('\t', of.Turn.ToString(CultureInfo.InvariantCulture), of.Play, of.Style, of.Of?.ToString() ?? "press", line.Picture.ToString(CultureInfo.InvariantCulture), line.Parts.ToString(CultureInfo.InvariantCulture), ticks.ToString(CultureInfo.InvariantCulture), F(line.Shown - line.Before), F(line.Shown - of.Told), F(line.Stands), line.Swept.ToString(CultureInfo.InvariantCulture), line.State.ToString().ToLowerInvariant()) + "\n");
        }
        if (missing > 0) file.Write($"# {missing.ToString(CultureInfo.InvariantCulture)} pictures found no room\n");
    }
}
