using System;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// F2, F27 and F32 of run 1, in the engine: what a standing tooltip says follows what its control says, an Escape with a tooltip up
// reaches the window at once, and the tooltip of a shortened text has all of it. It runs within the mode k2-numbers.
internal static partial class K2TipUi
{
    private sealed partial class Place : Control
    {
        public string Says = "15 pieces"; public int Escapes;
        public override string _GetTooltip(Vector2 at) => Says;
        public override void _UnhandledKeyInput(InputEvent input) { if (input is InputEventKey { Pressed: true, Keycode: Key.Escape }) Escapes++; }
    }

    public static async Task Run(ChromeFrame frame, string fault)
    {
        SceneTree tree = frame.GetTree(); Viewport port = frame.GetViewport();
        async Task Frames(int count) { for (int i = 0; i < count; i++) await frame.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        void Check(bool good, string what) { if (!good) throw new Exception((fault.Length > 0 ? fault : "tips") + ": " + what); }
        void Escape() { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = Key.Escape, PhysicalKeycode = Key.Escape, Pressed = down }); }
        async Task<Label> Tip(Control over)
        {
            for (int step = 0; step < 2; step++) { Vector2 at = over.GetGlobalRect().GetCenter() + new Vector2(step, 0); port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at, Relative = Vector2.Right }); }
            for (ulong until = Time.GetTicksMsec() + 5000; Time.GetTicksMsec() < until; await Frames(1))
                if (over.GetChildren().OfType<PopupPanel>().FirstOrDefault(tip => tip.Visible) is { } up) return up.GetChildren().OfType<Label>().Single();
            throw new Exception("tips: no tooltip came up");
        }
        var place = new Place { Position = new Vector2(400, 300), Size = new Vector2(80, 40), ZIndex = 100 }; frame.AddChild(place);
        Label words = await Tip(place); Check(words.Text == "15 pieces", "the tooltip says " + words.Text);
        place.Says = "1510 pieces and more words than before"; await Frames(2);
        Check(words.Text == place.Says && words.GetWindow().Size.X >= words.GetMinimumSize().X, "a standing tooltip still says " + words.Text);
        Escape(); Check(place.Escapes == 1, "a tooltip took the Escape: " + place.Escapes); Check(!GodotObject.IsInstanceValid(words) || !words.GetWindow().Visible, "the tooltip stands after the Escape");
        await Frames(2); await Tip(place); TipWatch.Clear(frame); await Frames(2); Escape(); Check(place.Escapes == 2, "a tooltip that an overlay took away took the Escape");
        await Frames(2); words = await Tip(place); place.Says = ""; await Frames(2); Check(!GodotObject.IsInstanceValid(words), "a tooltip stands with nothing to say");
        place.Free();
        Label cut = ChromeWidgets.Text("1510 pieces in the case", "", true); cut.Position = new Vector2(400, 300); cut.ZIndex = 100; frame.AddChild(cut); cut.Size = new Vector2(30, 20);
        await Frames(3); words = await Tip(cut);
        Check(cut.Atr(cut.Text) is var drawn && drawn != cut.Text && !drawn.Any(char.IsAsciiDigit), "a label too narrow for its number says " + cut.Atr(cut.Text));
        Check(words.Atr(words.Text) == cut.Text, "the tooltip of a shortened text says " + words.Atr(words.Text));
        cut.Text = "15"; cut.Size = new Vector2(200, 20); await Frames(3); Check(cut.Atr(cut.Text) == "15", "a text that fits again says " + cut.Atr(cut.Text));
        cut.Free(); await Frames(2);
        GD.Print("LOOKLAB_K2_TIPS_PASS");
    }
}
