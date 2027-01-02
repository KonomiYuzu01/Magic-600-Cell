using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// S5.14: the whole window by the plans of the six styles, in the material of `plain`, in every room and the five windows that the plans are proved in, with
// a picture of each. What must never happen: a place that breaks a rule, a part that asks for more width than its seat has (it is cut at the edge or
// pushes what stands beside it out), a bar or a line of keys that is lower than its keys, and a word about a fault that the frame met meanwhile.
internal static class K2StylePlansUi
{
    public const string Mode = "k2-style-plans";
    // Makes what stands in a seat wider than the seat, and so has to end red.
    private const string Wide = "k2-style-plans-wide";
    public static readonly IReadOnlyList<string> Styles = Array.AsReadOnly(new[] { "graphite", "graphite-bold", "graphite-expanded", "paper", "paper-bold", "paper-expanded" });
    private static readonly (int Width, int Height, double Text)[] Cases = { (960, 600, 1), (1280, 720, 1), (1920, 1080, 1), (1280, 720, 1.5), (960, 600, 1.5) };

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode), design = Path.Combine(root, "tools/looklab/data/design"); if (Directory.Exists(folder)) Directory.Delete(folder, true); Directory.CreateDirectory(folder);
        SceneTree tree = host.GetTree(); bool card = RenderingServer.GetRenderingDevice() != null; var wrong = new List<string>(); var said = new List<string>(); int pictures = 0;
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        if (card) { GD.Print("LOOKLAB_GRAPHICS " + JsonSerializer.Serialize(new { driver = RenderingServer.GetCurrentRenderingDriverName(), display = DisplayServer.GetName(), adapter = RenderingServer.GetVideoAdapterName() })); DisplayServer.WindowSetVsyncMode(DisplayServer.VSyncMode.Disabled); }
        // A window of each size, whatever screen there is.
        var port = new SubViewport { Size = new Vector2I(1920, 1080), RenderTargetUpdateMode = SubViewport.UpdateMode.Always, GuiEmbedSubwindows = true }; host.AddChild(port);
        var session = new LiveSession(root, folder); port.AddChild(session); await Frames(60); ChromeFrame frame = session.Frame; Safe.Reset(); frame.PlansOf = PlanSet.From(design, said.Add);
        DesignSystem system = DesignSystem.Load(Path.Combine(design, "system.json")); ThemeFamily theme = ThemeFamily.Load(Path.Combine(design, "themes/graphite.json"), system); string[] rooms = frame.Workspaces.Order.Take(4).ToArray();
        foreach (string style in Styles) foreach (var (width, height, text) in Cases)
        {
            var tokens = new TokenSet(system, theme, system.ShippedDensity, text, null, null); port.Size = new Vector2I(width, height); frame.ApplyTokens(tokens, true); PartStyles.Put(new K0SeatsUi.Dress(style, tokens, false));
            foreach (string room in rooms)
            {
                string name = $"{style}-{room}-{width}x{height}{(text == 1 ? "" : "-large")}"; frame.SelectWorkspace(room); await Frames(12);
                if (fault == Wide && frame.FindChildren("Seat_*", nameof(Control), true, false).OfType<SeatBox>().FirstOrDefault(box => box.Visible && !box.View) is { } first) { first.GetChild<Control>(0).CustomMinimumSize = new Vector2(2 * width, 0); await Frames(2); }
                if (frame.Places is not { } places) { wrong.Add(name + " has no places"); continue; }
                foreach (string one in places.Faults()) wrong.Add(name + ": " + one);
                if (places.Views.Count() < 2) wrong.Add($"{name}: {places.Views.Count()} views");
                foreach (SeatBox box in frame.FindChildren("Seat_*", nameof(Control), true, false).OfType<SeatBox>().Where(box => box.IsVisibleInTree() && !box.View))
                {
                    // The ground takes the size of its seat, or what stands on it asks for more.
                    Vector2 asks = box.GetChild<Control>(0).GetCombinedMinimumSize(); if (asks.X > box.Size.X + 1 || asks.Y > box.Size.Y + 1) wrong.Add($"{name}: {box.Name} with {box.Part} asks for {asks} and has {box.Size}");
                    if (box.Part is Parts.Bar or Parts.Keys && box.High(box.Part) > box.Size.Y + 1) wrong.Add($"{name}: {box.Part} is {box.High(box.Part)} high in {box.Size.Y}");
                }
                if (!card) continue;
                await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); using Image image = port.GetTexture().GetImage(); image.SavePng(Path.Combine(folder, name + ".png")); pictures++;
            }
        }
        wrong.AddRange(said.Concat(Safe.Log)); File.WriteAllLines(Path.Combine(folder, "faults.txt"), wrong);
        foreach (string one in wrong.Take(12)) GD.Print("LOOKLAB_K2_STYLE_PLANS " + one);
        if (wrong.Count > 0) throw new Exception($"{(fault.Length > 0 ? fault : Mode)}: {wrong.Count} faults, such as {wrong[0]}");
        GD.Print($"LOOKLAB_K2_STYLE_PLANS {Styles.Count} styles, {Cases.Length} windows, {rooms.Length} rooms, {pictures} pictures"); GD.Print("LOOKLAB_K2_STYLE_PLANS_PASS"); port.QueueFree(); await Frames(3);
    }
}
