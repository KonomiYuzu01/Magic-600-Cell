using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// G1 of the styles, the half that needs a window: the whole frame by its plans in `graphite`, for the eye beside the page that was passed, and the
// way there and back. What must never happen: a word, a key, the focus or the place of a press that is another one after the way back, a picture
// baked twice, something of the style over an opening of the core, and a frame that is drawn for the style at rest.
internal static class K2GraphiteUi
{
    public const string Mode = "k2-graphite";
    private const string Id = "graphite";

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode), design = Path.Combine(root, "tools/looklab/data/design"); if (Directory.Exists(folder)) Directory.Delete(folder, true); Directory.CreateDirectory(folder); SceneTree tree = host.GetTree(); bool card = RenderingServer.GetRenderingDevice() != null;
        void Check(bool good, string what) { if (!good) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + what); }
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest(string what) { await Frames(6); for (int i = 0; Baker.Now.IsProcessing(); i++) { Check(i < 2000, what + ": the baker does not come to rest"); await Frames(1); } await Frames(6); }
        if (card) { GD.Print("LOOKLAB_GRAPHICS " + JsonSerializer.Serialize(new { driver = RenderingServer.GetCurrentRenderingDriverName(), display = DisplayServer.GetName(), adapter = RenderingServer.GetVideoAdapterName() })); DisplayServer.WindowSetVsyncMode(DisplayServer.VSyncMode.Disabled); }
        // A window as large as the page, whatever screen there is.
        Node place = host; if (card) { var port = new SubViewport { Size = new Vector2I(1920, 1080), RenderTargetUpdateMode = SubViewport.UpdateMode.Always, GuiEmbedSubwindows = true }; host.AddChild(port); place = port; }
        var session = new LiveSession(root, folder); place.AddChild(session); if (session.FindChild("SampleTaskClock", true, false) is Godot.Timer runs) runs.Stop(); await Frames(60); ChromeFrame frame = session.Frame; var said = new List<string>(); Safe.Reset();
        DesignSystem system = DesignSystem.Load(Path.Combine(design, "system.json")); MotionTable motions = MotionTable.Parse(File.ReadAllText(Path.Combine(design, "motion.json")), system);
        ThemeFamily[] themes = Directory.GetFiles(Path.Combine(design, "themes"), "*.json").OrderBy(path => path, StringComparer.Ordinal).Select(path => ThemeFamily.Load(path, system)).ToArray();
        TokenSet Tokens(bool high = false, string theme = Id, double text = 1) => new(system, themes.First(one => one.Id == theme), system.ShippedDensity, text, null, null, high);
        var styles = new StyleResolver(design, system, themes, motions) { Report = said.Add }; Controls.Into(styles); PartStyles.Plain = (tokens, _) => styles.Look(PlainStyle.Id, tokens); Baker.Folder = Path.Combine(design, "styles/materials"); frame.PlansOf = PlanSet.From(design, said.Add);
        var on = new StyleOn(styles, said.Add); Viewport eye = place as Viewport ?? tree.Root; async Task<Image> Seen() { await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); Image image = eye.GetTexture().GetImage(); image.Convert(Image.Format.Rgba8); return image; }
        async Task Wear(string id, TokenSet tokens) { frame.ApplyTokens(tokens, true); if (on.Id == id) on.Follow(tokens); else Check(on.Put(id, tokens), id + " is refused: " + string.Join("; ", said)); await Rest(id); Check(Safe.Log.All(one => !card && one.Contains("no graphics device")), id + " was put on with faults: " + string.Join(" || ", Safe.Log.Take(3))); }
        async Task Shot(string name) { if (!card) return; using Image image = await Seen(); image.SavePng(Path.Combine(folder, name + ".png")); }
        // What the person sees to press and to read, and where: without the numbers of a clock.
        string Window() => string.Join('\n', session.FindChildren("*", nameof(Control), true, false).OfType<Control>().Where(one => one is BaseButton or LineEdit or Godot.Range && one.IsVisibleInTree())
            .Select(one => $"{(one.Name.ToString().StartsWith((char)64) ? one.GetType().Name : one.Name.ToString())} {(one as Button)?.Text} {(one as BaseButton)?.Shortcut?.GetAsText()} {one.FocusMode} {one.GetGlobalRect()} {string.Join((char)47, session.GetPathTo(one).ToString().Split((char)47).Where(step => !step.StartsWith((char)64)).TakeLast(4))}"));

        void Same(string was, string now, string what) { string[] a = was.Split('\n'), b = now.Split('\n'); Check(was == now, $"{what}: {string.Join(" | ", b.Except(a).Take(4))} for {string.Join(" | ", a.Except(b).Take(4))}"); }

        // Without a card the baker says so once, and the lamp of the bar tells it from then on.
        if (!card) await Wear(Id, Tokens());
        // The rooms one after the other and back to the first, which takes its stored arrangement with that.
        async Task Rooms(string? shots) { foreach (string room in frame.Workspaces.Order.Skip(1).Take(4).Append(frame.Workspaces.Order[0]).ToArray()) { frame.SelectWorkspace(room); await Rest(room); if (shots != null && room != frame.Workspaces.Order[0]) await Shot(shots + string.Concat(room.Where(char.IsLetterOrDigit))); } }
        await Wear(PlainStyle.Id, Tokens()); await Rooms(null); string before = Window(); await Shot("plain");
        LineEdit field = session.FindChildren("*", nameof(LineEdit), true, false).OfType<LineEdit>().FirstOrDefault(one => one.IsVisibleInTree() && one.FocusMode == Control.FocusModeEnum.All) ?? new LineEdit(); bool writes = field.IsInsideTree(); if (writes) { field.GrabFocus(); field.Text = "what is being written"; before = Window(); }
        await Wear(Id, Tokens()); await Shot("graphite"); Check(frame.Places != null && frame.LayersShown.Count == 1, "the style's plans or its ground do not stand: " + string.Join("; ", said)); Check(!writes || eye.GuiGetFocusOwner() == field && field.Text == "what is being written", "the text that was being written lost the keyboard");

        Theme theme = frame.Theme ?? session.FindChildren("*", nameof(Control), true, false).OfType<Control>().First(one => one.Theme != null).Theme; Check(theme.GetColor("font_color", ControlSlots.MainButton).IsEqualApprox(ChromeBody.Engine(PartStyles.Now.Ink(Parts.Bar, "accent.text"))), "the words of a main key have the ink of the others on its bright face");

        // At rest nothing is drawn for it and nothing baked.
        var ground = (GraphiteLayer)frame.LayersShown[0]; int drawn = ground.Drawn; long bytes = Baker.Now.Book.Bytes; int pictures = Baker.Now.Book.Count; await Frames(120); Check(ground.Drawn == drawn && !Baker.Now.IsProcessing() && Baker.Now.Book.Count == pictures, $"at rest the ground was drawn {ground.Drawn - drawn} times and {Baker.Now.Book.Count - pictures} pictures baked");
        foreach (Place view in frame.Places!.Views) Check(ground.Wells.Count(well => well.X <= view.At.X && well.Right >= view.At.Right && well.Y <= view.At.Y && well.Bottom >= view.At.Bottom) == 1, "a view without its well");
        string worn = Window(); await Wear(Id, Tokens(high: true)); await Shot("graphite-high"); await Wear(Id, Tokens(theme: "paper")); Same(worn, Window(), "the light theme is another window in a style that has its own"); await Wear(Id, Tokens(text: 1.5)); await Shot("graphite-large"); await Wear(Id, Tokens()); Same(worn, Window(), "the window is another one after the changes of contrast and text");

        await Rooms("graphite-");

        await Wear(PlainStyle.Id, Tokens()); await Shot("plain-back"); if (writes) Check(field.Text == "what is being written", "the text is gone"); string after = Window();
        Same(before, after, "the window is another one after the way back"); Check(frame.LayersShown.Count == 0, "the ground of the style is left");
        for (double until = Time.GetTicksMsec() + 400; Time.GetTicksMsec() < until;) await Frames(1); await Rest("plain"); Check(ControlForm.Live == 0, "forms of the style are left in the window");
        await Wear(Id, Tokens()); Check(Baker.Now.Book.Count >= 1 || !card, "no picture stands"); string again = Window(); Same(worn, again, "the style is another window the second time"); Check(said.Count == 0, "said: " + string.Join("; ", said));
        GD.Print($"LOOKLAB_K2_GRAPHITE {pictures} pictures with {bytes / 1048576.0:0.00} MB, {ground.Wells.Count} wells of views, {before.Split((char)10).Length} controls the same after the way back"); GD.Print("LOOKLAB_K2_GRAPHITE_PASS"); session.QueueFree(); await Frames(3);
    }
}
