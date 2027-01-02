using Godot;

namespace Magic600.Chrome;

// The pictures of the window for Laps: the program says once that it runs, and nothing is there without M600_LAPS.
public static partial class Laps
{
    public static void Begin(SceneTree tree)
    {
        if (!Start(System.Environment.GetEnvironmentVariable(Variable))) return;
        tree.ProcessFrame += () => { Step("process: others"); }; RenderingServer.FramePreDraw += () => Step("draw"); RenderingServer.FramePostDraw += Shown;
    }
}
