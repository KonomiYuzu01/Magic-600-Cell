using System;
using System.Text.Json;
using Godot;
using LookLab.App.Platform;

namespace LookLab.App;

public partial class Entry : Node
{
    public override async void _Ready()
    {
        string[] args = OS.GetCmdlineUserArgs();
        string mode = args.Length > 2 ? args[2] : "interactive";
        string fault = args.Length > 3 ? args[3] : "";
        try
        {
            if (mode == "stage0-cpu")
            {
                GD.Print("LOOKLAB_STAGE0_CPU_PASS");
                Shutdown.Quit(GetTree());
                return;
            }
            if (mode is not ("stage0-gpu" or "geometry" or "stills" or "shot" or "ll8-capture"))
            {
                if (args.Length < 2) throw new Exception("expected checkout root and scratch folder from harness");
                if (mode == "interactive") { Magic600.Chrome.ChromeErrors.Install(System.IO.Path.Combine(args[0], "work/loop-memory/looklab/errors.log")); AddChild(new Live.LiveSession(args[0], System.IO.Path.Combine(args[0], "work/loop-memory/looklab"))); return; }
                if (mode == Live.Sweep.LookMode) { await Live.Sweep.Look(this, args[0], args[1], fault); Magic600.Chrome.ChromeErrors.Remove(); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.Sweep.Mode) { await Live.Sweep.Run(this, args[0], args[1], fault); Magic600.Chrome.ChromeErrors.Remove(); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2NumbersUi.Mode) { await Live.K2NumbersUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.AdrP1Ui.Mode) { await Live.AdrP1Ui.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K0LifeUi.Mode) { await Live.K0LifeUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.P2HeldUi.Mode) { await Live.P2HeldUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.P6MacrosUi.Mode) { await Live.P6MacrosUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.P5LocksUi.Mode) { await Live.P5LocksUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.W4CopyUi.Mode) { await Live.W4CopyUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.P3TreeUi.Mode) { await Live.P3TreeUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.P4PlanUi.Mode) { await Live.P4PlanUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.P7NotebookUi.Mode) { await Live.P7NotebookUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K0OverUi.Mode) { await Live.K0OverUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2BakerUi.Mode) { await Live.K2BakerUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2ControlsUi.Mode) { await Live.K2ControlsUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2GraphiteUi.Mode) { await Live.K2GraphiteUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2GraphiteLinesUi.Mode) { await Live.K2GraphiteLinesUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2GraphiteListsUi.Mode) { await Live.K2GraphiteListsUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2BenchUi.Mode) { await Live.K2BenchUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2SignsUi.Mode) { await Live.K2SignsUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2StylePlansUi.Mode) { await Live.K2StylePlansUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2LightUi.Mode) { await Live.K2LightUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K0SeatsUi.Mode) { await Live.K0SeatsUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == Live.K2NamesUi.Mode) { await Live.K2NamesUi.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (mode == D03UiChecks.Mode) { D03UiChecks.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                if (Live.LiveChecks.Handles(mode)) { Live.LiveChecks.Run(this, args[0], args[1], fault); Shutdown.Quit(GetTree()); return; }
                var app = new LabApp(args[0]); AddChild(app);
                if (mode == "smoke") { AppSmoke.Run(app, args[1], fault); Shutdown.Quit(GetTree()); }
                else if (LL4.LL4Checks.Handles(mode)) { LL4.LL4Checks.Run(app, args[0], mode, fault); Shutdown.Quit(GetTree()); }
                else if (LL6.LL6Checks.Handles(mode)) { LL6.LL6Checks.Run(app, mode, fault); Shutdown.Quit(GetTree()); }
                else if (LL7.LL7Checks.Handles(mode)) { LL7.LL7Checks.Run(app, args[0], mode, fault); Shutdown.Quit(GetTree()); }
                else if (LL8.LL8Checks.Handles(mode)) { await LL8.LL8Checks.Run(this, args[0], args[1], mode, fault); Shutdown.Quit(GetTree()); }
                else if (await LL3.ModeChecks.Dispatch(this, app, args[0], args[1], mode, fault)) return;
                if (LL5.CheckModes.Handles(mode)) { await LL5.CheckModes.Run(this, app, mode, fault); }
                return;
            }
            if (mode == "stage0-gpu") AddChild(new Label { Text = "Look Lab staged probe", Position = new Vector2(24, 24) });
            GetWindow().Mode = Window.ModeEnum.Windowed;
            GetWindow().Show();
            GD.Print("LOOKLAB_GRAPHICS " + JsonSerializer.Serialize(new
            {
                driver = RenderingServer.GetCurrentRenderingDriverName().ToString(),
                display = DisplayServer.GetName(), adapter = RenderingServer.GetVideoAdapterName()
            }));
            if (DisplayServer.GetName().ToLowerInvariant() != "windows" ||
                RenderingServer.GetVideoAdapterName().Trim().Length == 0 ||
                (RenderingServer.GetCurrentRenderingDriverName() != "vulkan" && RenderingServer.GetCurrentRenderingDriverName() != "d3d12"))
                throw new Exception("graphics-environment: Windows display and real driver required");
            await ToSignal(GetTree(), SceneTree.SignalName.ProcessFrame);
            if (GetWindow().Mode == Window.ModeEnum.Minimized || !GetWindow().Visible)
                throw new Exception("graphics-environment: the check window must remain visible");
            await ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw);
            if (mode == "stage0-gpu") { FloatProbe.Check(fault == "float-offset"); Shutdown.Quit(GetTree()); }
            else if (mode == "stills") { await LL7.Stills.Run(this, args[0]); }
            else if (mode == "shot") { await LL8.ShotRender.Run(this, args[0], args[3..]); }
            else if (mode == "ll8-capture") { await LL8.CaptureProbe.Run(this, args[0], fault); Shutdown.Quit(GetTree()); }
            else { await ShaderGeometryCheck.Run(this, args[0], fault); }
        }
        catch (Exception ex)
        {
            GD.Print("LOOKLAB_FAIL " + ex.Message);
            Shutdown.Quit(GetTree(), 1);
        }
    }
}

// ADR-D03 (build step A0): the headless check of the tracks' UI. It mounts the frame as LiveChecks does, at the desktop
// size, and calls each track's Run once, in track order (Live/D03UiA.cs to D03UiE.cs, one file per track). A track adds
// its checks in its own file and never here.
internal static class D03UiChecks
{
    public const string Mode = "d03-ui";

    private static readonly (string Track, Action<Node, Magic600.Chrome.ChromeFrame, string> Run)[] Tracks =
    {
        ("A", Live.D03UiA.Run), ("B", Live.D03UiB.Run), ("C", Live.D03UiC.Run), ("D", Live.D03UiD.Run), ("E", Live.D03UiE.Run),
    };

    public static void Run(Node host, string root, string scratch, string fault)
    {
        host.GetTree().Root.Size = Live.LiveChecks.Desktop;
        string folder = System.IO.Path.Combine(scratch, Mode);
        // Each run starts from no kept view, so a fault is judged by its own check and not by an earlier run's file.
        if (System.IO.Directory.Exists(folder)) System.IO.Directory.Delete(folder, true);
        var session = new Live.LiveSession(root, folder); host.AddChild(session);
        Magic600.Chrome.ChromeFrame frame = session.Frame;
        Require(frame != null && frame.IsInsideTree(), fault, "the frame is not mounted");
        int ran = 0;
        foreach (var (track, run) in Tracks)
        {
            // The lane's injected fault: a track that is not called must fail the count.
            if (fault == "d03-track-skipped" && track == "E") continue;
            run(host, frame!, fault);
            ran++;
        }
        Require(ran == Tracks.Length, fault, $"{ran} of {Tracks.Length} tracks ran");
        GD.Print($"LOOKLAB_D03_UI_PASS tracks={ran}");
    }

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + message);
    }
}
