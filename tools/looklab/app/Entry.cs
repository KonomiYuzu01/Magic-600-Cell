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
