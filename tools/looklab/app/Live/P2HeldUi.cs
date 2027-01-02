using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// P2.21 in the engine: the lines that say what holds a turn back, over the views of the mounted frame, by a pointer and by keys. They stand where the press
// was and never on it, whole in one view; a press on Look leaves the keyboard with the views; with the two rows the keys go through the lines; and nothing
// is made anew while nothing is said anew.
internal static class P2HeldUi
{
    public const string Mode = "p2-held", OverFault = "p2-held-over";

    private static string Layers(params (string Name, int[] Pieces, int More)[] all) => "{\"blocked_by\":[],\"cap\":null,\"message\":null,\"revision\":2,\"version\":1,\"touched\":["
        + string.Join(",", all.Select((one, n) => $"{{\"layer\":{{\"record\":\"lock/{n + 1}\",\"version\":1}},\"name\":\"{one.Name}\",\"step\":1,\"pieces\":[{string.Join(",", one.Pieces)}],\"more\":{one.More}}}")) + "]}";
    private const string Cut = "{\"blocked_by\":[40,177119],\"cap\":57,\"message\":\"The turn is blocked: 2 pieces cross cap 57's cut\",\"revision\":2,\"touched\":[],\"version\":1}";

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true); Directory.CreateDirectory(folder);
        SceneTree tree = host.GetTree(); var wrong = new List<string>(); int looked = 0; bool card = DisplayServer.GetName() != "headless";
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest() { await Frames(4); await host.ToSignal(tree.CreateTimer(.3), SceneTreeTimer.SignalName.Timeout); await Frames(2); }
        async Task Shot(string name) { if (!card) return; await Frames(2); await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); using Image image = host.GetViewport().GetTexture().GetImage(); image.SavePng(Path.Combine(folder, name + ".png")); }
        void Check(bool good, string what) { looked++; if (!good && wrong.Count < 60) { wrong.Add(what); GD.Print("LOOKLAB_P2_HELD_WRONG " + what); } }
        foreach (Vector2I size in new[] { new Vector2I(1280, 720), new Vector2I(1920, 1080) })
        {
        // Each size has a window of its own.
        tree.Root.Size = size; Safe.Reset(); var session = new LiveSession(root, Path.Combine(folder, "session" + size.X)); host.AddChild(session); ChromeFrame frame = session.Frame; Viewport port = frame.GetViewport(); await Rest();
        // A software driver draws the puzzle for a second and more: its first picture stays.
        if (card) foreach (SubViewport view in session.FindChildren("*", nameof(SubViewport), true, false).OfType<SubViewport>()) view.RenderTargetUpdateMode = SubViewport.UpdateMode.Disabled;

        var held = new HeldPiece(); var line = new HeldLine(held); var seen = new List<string>(); held.Looked += thing => seen.Add(thing.Name); int edition = 0, gave = 0;
        var box = new HeldLineUi(line, () => frame.Tokens, () => gave++); frame.OnViews.AddChild(box); frame.Recoloured += box.Dress; frame.Rebuilt += box.Dress; int built = 0, alerts = 100; frame.Rebuilt += () => built++; (double, double)? cap = null;
        PieceBox[] Views() => new[] { frame.Global, frame.Local }.Where(view => view != null && view.IsVisibleInTree()).Select(view => view!.Slot.GetGlobalRect()).Select(at => new PieceBox(at.Position.X, at.Position.Y, at.Size.X, at.Size.Y)).ToArray();
        var step = new P5LocksUi.Each(() => { if (box.Wants) box.Step(Views(), () => cap); if (fault == OverFault && box.Visible) box.Position = port.GetMousePosition() - box.Size / 2; }); host.AddChild(step);
        void Button(Vector2 at, bool down) => port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = down, Position = at, GlobalPosition = at, ButtonMask = down ? MouseButtonMask.Left : 0 }, true);
        void Move(Vector2 at) { port.WarpMouse(at); port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at }, true); }
        async Task Click(Vector2 at) { Move(at); await Frames(1); Button(at, true); Button(at, false); await Frames(4); }
        async Task Press(Key key) { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, Pressed = down }); await Frames(4); }
        string Keys() => port.GuiGetFocusOwner()?.Name.ToString() ?? "nothing";
        async Task Hold(string answer) { held.Follow(new("o1", 2, (ulong)++edition), 0); held.TakeTurn(answer, "C58 +120", new("o1", 2, (ulong)edition), 0); await Frames(4); }
        Button[] Looks() => box.FindChildren("HeldLook*", "", true, false).OfType<Button>().ToArray();
        // What a person sees of it: in one view, every word and every button whole and named.
        void Whole(string where)
        {
            var at = box.GetGlobalRect(); Check(box.Visible && Views().Any(view => new Rect2((float)view.X, (float)view.Y, (float)view.Width, (float)view.Height).Grow(.5f).Encloses(at)), $"{where}: {at}, shown {box.Visible}, is in none of {string.Join(" ", Views())}");
            foreach (Control one in box.FindChildren("*", "", true, false).OfType<Control>().Where(one => one is Label or BaseButton && one.IsVisibleInTree())) Check(at.Grow(.5f).Encloses(one.GetGlobalRect()) && one.Size.X + .5f >= one.GetCombinedMinimumSize().X && one.Size.Y + .5f >= one.GetCombinedMinimumSize().Y && (one as Button)?.Text != "", $"{where}: {one.Name} {one.GetGlobalRect()} of {at}");
            foreach (Label words in box.FindChildren("HeldWords", "", true, false).OfType<Label>()) Check(words.GetVisibleLineCount() == Math.Min(words.GetLineCount(), 3) && words.TooltipText == words.Text, $"{where}: {words.GetVisibleLineCount()} of {words.GetLineCount()} lines, \"{words.Text}\"");
        }

        string two = Layers(("Cross", new[] { 7 }, 0), ("Layer 3 around C22", new[] { 7, 9, 1200, 30000, 41000, 52000, 90000, 177119 }, 1_200));
        {
            string at = $"{size.X}x{size.Y}";
            foreach (PieceBox view in Views())
                foreach (var (x, y) in new[] { (.03, .03), (.5, .5), (.97, .97), (.97, .03), (.03, .97) })
                {
                    var hand = new Vector2((float)(view.X + view.Width * x), (float)(view.Y + view.Height * y)); held.Forget(); await Frames(2); await Click(hand); await Hold(two); Whole($"{at}, the hand at {hand}"); Check(!box.GetGlobalRect().Grow(-1).HasPoint(hand), $"{at}: {box.GetGlobalRect()} lies on the hand at {hand}"); if (x == .5) await Shot($"{at}-{(view == Views()[0] ? "global" : "local")}-two");
                }
            await Hold(Cut); Whole(at + ", a cut"); await Shot(at + "-cut"); await Hold(Layers(Enumerable.Range(1, 9).Select(n => ("Layer " + n, new[] { n }, 0)).ToArray())); Whole(at + ", nine layers"); await Shot(at + "-nine");
            var more = ((Button)box.FindChild("HeldMore", true, false)).GetGlobalRect().GetCenter(); await Click(more); Check(line.Shown.SequenceEqual(new[] { 4, 5, 6, 7 }) && Looks()[0].Name == "HeldLook4", $"{at}: the foot went to {string.Join(", ", line.Shown)}"); Whole(at + ", the next lines");
            // A key: where the cap stands, or the foot of the first view.
            await Press(Key.F13); var first = Views()[0]; cap = (first.X + first.Width / 3, first.Y + first.Height / 3); await Hold(two); Whole(at + ", a key"); Check(box.Position.DistanceTo(new Vector2((float)cap.Value.Item1, (float)cap.Value.Item2)) < 40, at + ": far from the cap"); cap = null; await Hold(Cut); Whole(at + ", a key without a cap"); await Shot(at + "-key");

            // Look with the mouse: one after the other, and the keyboard stays where it was. The box and its buttons stand still under the pointer.
            await Click(new Vector2((float)(first.X + first.Width / 2), (float)(first.Y + first.Height / 2))); await Hold(two); string before = Keys(); var stood = box.Position; seen.Clear(); Button second = Looks()[1]; var middle = second.GetGlobalRect().GetCenter(); await Click(middle); await Click(middle);
            Check(seen.SequenceEqual(new[] { PlaceNames.Piece(7), PlaceNames.Piece(9) }), $"{at}: Look went to {string.Join(", ", seen)}"); Check(Keys() == before && box.Position == stood, $"{at}: a press on Look moves the keyboard from {before} to {Keys()} or the box from {stood} to {box.Position}");
            await Press(Key.F13); Check(box.FindChildren("Held*", nameof(Button), true, false).OfType<Button>().All(one => one.FocusMode == Control.FocusModeEnum.All), at + ": after a key Tab does not reach the lines");
            // Nothing is made anew while nothing is said anew and the frame stands. On a screen the frame can build itself once more on its own.
            Button same; int was; do { was = built; same = Looks()[0]; await Frames(6); } while (built != was); Check(Looks()[0] == same, at + ": the lines are made anew at each step");
            // The two rows: Down, Enter, Up, Esc.
            seen.Clear(); line.Open(); box.Ask(); await Frames(4); string on = Keys(); await Press(Key.Down); string below = Keys(); await Press(Key.Enter); await Press(Key.Up); string above = Keys(); Check((on, below, above) == ("HeldLook1", "HeldLook1", "HeldLook0") && seen.Count == 1, $"{at}: the keys go {on}, {below}, {above}, and looked at {seen.Count}");
            await Shot(at + "-keys"); gave = 0; await Press(Key.Escape); Check(!box.Visible && line.Shown.Count == 0 && held.Reasons.Count > 0 && gave == 1, $"{at}: Esc leaves the lines, or the keyboard on them ({gave})");
            // Close, with the mouse.
            await Hold(two); await Click(((Button)box.FindChild("HeldClose", true, false)).GetGlobalRect().GetCenter()); Check(!box.Visible && line.Shown.Count == 0 && held.Reasons.Count > 0, at + ": Close does nothing");
            // The frame builds itself anew: what is said, what goes and what the solver puts away afterwards are seen all the same.
            held.Forget(); await Frames(2); int before2 = built; frame.SetAlert(++alerts, ""); await Frames(4); Check(built > before2, at + ": the frame did not build itself"); await Hold(Cut); Whole(at + ", after a rebuild"); frame.SetAlert(++alerts, ""); await Frames(4); Check(box.Visible, at + ": a rebuild takes the lines away"); held.Forget(); await Frames(4); Check(!box.Visible, at + ": the lines stay after their reason is gone");
            // The size of the window changes under it.
            await Hold(two); tree.Root.Size = new Vector2I(1000, 640); await Rest(); Whole(at + ", then a smaller window");
        }

        Check(Safe.Failures == 0, "a part failed: " + Safe.Log.FirstOrDefault()); frame.Recoloured -= box.Dress; frame.Rebuilt -= box.Dress; step.QueueFree(); session.QueueFree(); await Frames(2);
        }
        if (wrong.Count > 0) throw new Exception($"{(fault.Length > 0 ? fault : Mode)}: {wrong.Count} wrong, first: {wrong[0]}");
        GD.Print($"LOOKLAB_P2_HELD_PASS looked={looked}");
    }
}
