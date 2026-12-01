using System;
using System.Runtime;
using Godot;

namespace LookLab.App.Platform;

// Every Look Lab quit goes through Shutdown.Quit; tests/harness_test.py refuses any other call to Quit in C#.
//
// Godot 4.7 disposes the C# wrappers of engine objects that are still alive when it shuts C# down
// (CSharpLanguage::finalize). A wrapper that the lab dropped earlier, such as a StyleBox, Theme, Image or
// ImageTexture of a rebuilt look, is not among them once a collection has found it unreachable: it waits for the
// .NET finalizer thread. If that thread reaches it after Godot has shut C# down, the engine stops with FATAL at
// csharp_script.cpp:1220 (_instance_binding_free_callback) and exit code 0xC000001D instead of the run's own
// result; Godot first reports such wrappers as "Leaked unsafe reference". A collection late in the exit, for
// instance one that Godot's own disposal of the live wrappers sets off, decides whether that happens.
//
// So a quit runs every pending finalizer while the engine is up, then allows no collection until the process ends.
// With no collection nothing new reaches the finalizer queue, and every wrapper still left, reachable or not, is
// one that Godot's own shutdown disposes. check.py fails an app run that reports a wrapper left over, or Unguarded.
public static class Shutdown
{
    public const string Unguarded = "Look Lab could not stop collections for its exit";

    // The rest of the frame, the scene teardown and Godot's disposal of the remaining wrappers allocate far less.
    private const long Allowance = 64L << 20;

    public static void Quit(SceneTree tree, int code = 0)
    {
        try
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            if (GCSettings.LatencyMode != GCLatencyMode.NoGCRegion && !GC.TryStartNoGCRegion(Allowance))
                GD.PushError(Unguarded);
            // Starting the region may have collected once more.
            GC.WaitForPendingFinalizers();
        }
        catch (Exception ex) when (ex is ArgumentOutOfRangeException or InvalidOperationException)
        {
            GD.PushError(Unguarded + ": " + ex.Message);
        }
        tree.Quit(code);
    }
}
