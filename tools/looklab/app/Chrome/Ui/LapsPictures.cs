using Godot;

namespace Magic600.Chrome;

// The pictures of the window for Laps: the program says once that it runs, and nothing is there without M600_LAPS.
public static partial class Laps
{
    private static long Count(Performance.Monitor of) => (long)Performance.GetMonitor(of);
    public static void Begin(SceneTree tree)
    {
        if (!Start(System.Environment.GetEnvironmentVariable(Variable))) return;
        tree.ProcessFrame += () => { Step("process: others"); }; RenderingServer.FramePreDraw += () => Step("draw"); RenderingServer.FramePostDraw += Shown;
        // What is never given back shows as a number that only grows from one time to the next.
        int drawn = 0; RenderingServer.FramePostDraw += () => { if (++drawn % 250 == 0) Say($"nodes {Count(Performance.Monitor.ObjectNodeCount)}, orphans {Count(Performance.Monitor.ObjectOrphanNodeCount)}, objects {Count(Performance.Monitor.ObjectCount)}"); };
    }
}
