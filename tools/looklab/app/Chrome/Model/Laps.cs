using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Diagnostics.Tracing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime;
using System.Text;

namespace Magic600.Chrome;

// Where the time of a long picture goes (S5e), for a look at JOINT-LOOK.30: with M600_LAPS=<new file> each picture that took longer than Long is
// written there with its parts, their own time, and how much of it .NET spent on compiling a method for its first call. Off, a part costs one look at a flag.
public static partial class Laps
{
    public const string Variable = "M600_LAPS";
    private const double Long = 12;
    // The tracer makes no memory of its own in a picture: a part is found by its name among those of the part around it.
    private sealed class One { public readonly Dictionary<string, One> Parts = new(StringComparer.Ordinal); public string Path = ""; public int Depth, Count; public long Ticks, Made, Bytes; }
    private struct Open { public One Is; public long From, Made, Bytes; public bool Step; }
    private static readonly List<One> now = new(); private static readonly One whole = new(); private static readonly Stack<Open> open = new();
    private static string? file; private static long began, madeAt, pauseAt, bytes; private static int picture, swept1; private static readonly int[] swept = new int[3];
    public static bool On { get; private set; }

    private static bool Start(string? path)
    {
        if (On || path is not { Length: > 0 } || File.Exists(path)) return false;
        file = path; On = true; File.WriteAllText(path, ""); if (Environment.GetEnvironmentVariable(Variable + "_KINDS") == "1") kinds = new Kinds(); began = Stopwatch.GetTimestamp(); Step("input and wait"); return true;
    }

    public readonly struct Lap(int depth) : IDisposable { public void Dispose() { if (depth > 0) Close(depth - 1); } }
    // A part until the block ends; and a part until the next one of the same block.
    public static Lap In(string name) { if (!On) return default; Push(name, false); return new Lap(open.Count); }
    public static void Step(string name) { if (!On) return; if (open.Count > 0 && open.Peek().Step) Close(open.Count - 1); Push(name, true); }
    public static Lap Of(Delegate one) => On ? In((one.Method.DeclaringType?.FullName ?? "").Replace("Magic600.", "", StringComparison.Ordinal) + "." + one.Method.Name) : default;

    private static void Push(string name, bool step)
    {
        One around = open.Count > 0 ? open.Peek().Is : whole;
        if (!around.Parts.TryGetValue(name, out One? one)) { around.Parts[name] = one = new One { Path = around == whole ? name : around.Path + " / " + name, Depth = open.Count }; }
        if (one.Count == 0) now.Add(one);
        one.Count++; open.Push(new Open { Is = one, Step = step, Made = JitInfo.GetCompilationTime(true).Ticks, Bytes = GC.GetAllocatedBytesForCurrentThread(), From = Stopwatch.GetTimestamp() });
    }
    private static void Close(int depth)
    {
        long at = Stopwatch.GetTimestamp(), made = JitInfo.GetCompilationTime(true).Ticks, held = GC.GetAllocatedBytesForCurrentThread();
        while (open.Count > depth) { Open one = open.Pop(); one.Is.Ticks += at - one.From; one.Is.Made += made - one.Made; one.Is.Bytes += held - one.Bytes; }
    }

    // What the memory is made of, by the runtime's own count: one call for each 100 KB, with the kind of object that it met.
    private static Kinds? kinds;
    private sealed class Kinds : EventListener
    {
        private readonly Dictionary<string, int> met = new(StringComparer.Ordinal);
        protected override void OnEventSourceCreated(EventSource source) { if (source.Name == "Microsoft-Windows-DotNETRuntime") EnableEvents(source, EventLevel.Verbose, (EventKeywords)1); }
        protected override void OnEventWritten(EventWrittenEventArgs of)
        {
            if (of.EventName?.StartsWith("GCAllocationTick", StringComparison.Ordinal) != true) return;
            int at = of.PayloadNames?.IndexOf("TypeName") ?? -1; if (at < 0) return;
            string name = (of.Payload![at] as string ?? "") + " on " + of.OSThreadId.ToString(CultureInfo.InvariantCulture); lock (met) met[name] = met.GetValueOrDefault(name) + 1;
        }
        public string Said() { lock (met) { string said = string.Join("; ", met.OrderByDescending(one => one.Value).Take(14).Select(one => one.Value.ToString(CultureInfo.InvariantCulture) + " " + one.Key)); met.Clear(); return said; } }
    }
    private static readonly Dictionary<string, long> since = new(StringComparer.Ordinal);

    /// <summary>A line of somebody else, between the pictures.</summary>
    public static void Say(string line) { if (On) said.Enqueue(line); }
    private static readonly System.Collections.Concurrent.ConcurrentQueue<string> said = new();

    private static void Shown()
    {
        while (said.TryDequeue(out string? line)) File.AppendAllText(file!, "said: " + line + "\n");
        Close(0); long at = Stopwatch.GetTimestamp(); double took = (at - began) * 1000.0 / Stopwatch.Frequency;
        if (took > Long || picture % 500 == 250)
        {
            long made = JitInfo.GetCompilationTime(false).Ticks, pause = GC.GetTotalPauseDuration().Ticks; var text = new StringBuilder(); string F(double ms) => ms.ToString("0.00", CultureInfo.InvariantCulture).PadLeft(8);
            text.Append(CultureInfo.InvariantCulture, $"picture {picture} {F(took)} ms, compiled {F((made - madeAt) / 1e4)} on all threads, collected {F((pause - pauseAt) / 1e4)} (0: {GC.CollectionCount(0) - swept[0]}, 1: {GC.CollectionCount(1) - swept[1]}, 2: {GC.CollectionCount(2) - swept[2]}), made {(GC.GetTotalAllocatedBytes() - bytes) / 1024} KB since the last one here\n"); bytes = GC.GetTotalAllocatedBytes(); for (int i = 0; i < 3; i++) swept[i] = GC.CollectionCount(i); (madeAt, pauseAt) = (made, pause);
            foreach (One one in now) text.Append(F(one.Ticks * 1000.0 / Stopwatch.Frequency)).Append(F(one.Made / 1e4)).Append((one.Bytes / 1024).ToString(CultureInfo.InvariantCulture).PadLeft(7)).Append('K').Append(one.Count.ToString(CultureInfo.InvariantCulture).PadLeft(5)).Append("  ").Append(' ', one.Depth * 2).Append(one.Path.Split(" / ").Last()).Append('\n');
            File.AppendAllText(file!, text.ToString());
        }
        foreach (One one in now) since[one.Path] = since.GetValueOrDefault(one.Path) + one.Bytes;
        if (picture % 500 == 250)
        {
            File.AppendAllText(file!, "since the last one here: " + string.Join("; ", since.OrderByDescending(one => one.Value).Take(60).Select(one => (one.Value / 1024).ToString(CultureInfo.InvariantCulture) + "K " + one.Key)) + "\nkinds: " + kinds?.Said() + "\n"); since.Clear();
        }
        if (GC.CollectionCount(1) != swept1)
        {
            swept1 = GC.CollectionCount(1); GCMemoryInfo of = GC.GetGCMemoryInfo(GCKind.Any);
            File.AppendAllText(file!, FormattableString.Invariant($"collected in picture {picture}: generation {of.Generation}, {string.Join("+", of.PauseDurations.ToArray().Select(one => one.TotalMilliseconds.ToString("0.0", CultureInfo.InvariantCulture)))} ms, kept {of.PromotedBytes / 1024}K of {of.HeapSizeBytes / 1024}K, pinned {of.PinnedObjectsCount}, to finish {of.FinalizationPendingCount}\n"));
        }
        foreach (One one in now) (one.Ticks, one.Made, one.Bytes, one.Count) = (0, 0, 0, 0); now.Clear(); picture++; began = Stopwatch.GetTimestamp(); Step("input and wait");
    }
}
