using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// K2's solving package in the engine: a press on a sign at a view's edge goes to its marks and a press beside it is the view's (Q12.1), an
// open check list reads again when a role is another (Q5.1), and a role that has the focus keeps no key of the window (Q4.2). It runs
// within the mode k2-numbers.
internal static class K2EdgeUi
{
    public static async Task Run(ChromeFrame frame)
    {
        SceneTree tree = frame.GetTree(); Viewport port = frame.GetViewport(); Vector2I was = tree.Root.Size; var bad = new List<string>();
        async Task Frames(int count) { for (int i = 0; i < count; i++) await frame.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        void Check(bool good, string what) { if (!good) bad.Add(what); }

        // The signs, drawn with the frame's own font at the smallest window.
        tree.Root.Size = new Vector2I(960, 600); await Frames(3);
        var gone = new List<string>(); var signs = new EdgeSignsUi(() => frame.Tokens, () => "Ctrl+M", (view, of) => gone.Add(view + ": " + string.Join(" ", of)));
        frame.Overlays.AddChild(signs); frame.Overlays.MoveChild(signs, 0); await Frames(2);
        UnseenMark Mark(int at, double x, double y) => new(at, "m" + at, "Buffer A", at * 433, at, at + 2, (x, y));
        Rect2 opening = frame.Global.GetGlobalRect(); var pane = new PieceBox(opening.Position.X, opening.Position.Y, opening.Size.X, opening.Size.Y);
        IReadOnlyList<EdgeSign> put = EdgeSigns.Put(new[] { Mark(0, 1, 0), Mark(1, -1, 0), Mark(2, -1, .01) }, pane, frame.Tokens.Px("space.2"), signs.Room, Array.Empty<PieceBox>());
        signs.Show(put.Select(sign => ("Global", sign)).ToArray()); await Frames(2);
        Check(put.Count == 2 && put[1].Text == "2 marks" && put.All(sign => pane.Holds(sign.Box)), "the signs: " + string.Join(", ", put.Select(sign => sign.Text + " " + sign.Box)));
        async Task Press(Vector2 at)
        {
            port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at });
            foreach (bool down in new[] { true, false }) { port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = down, Position = at, GlobalPosition = at }); await Frames(1); }
        }
        foreach (EdgeSign sign in put)
        {
            var middle = new Vector2((float)(sign.Box.X + sign.Box.Width / 2), (float)(sign.Box.Y + sign.Box.Height / 2)); Check(signs._HasPoint(middle) && !signs._HasPoint(middle + new Vector2(0, (float)sign.Box.Height)), sign.Text + ": where it is");
            Check(signs.Room(sign.Text).Width <= sign.Box.Width && signs._GetTooltip(middle).Contains("Ctrl+M", StringComparison.Ordinal), sign.Text + ": its words"); await Press(middle);
        }
        Check(string.Join(", ", gone) == "Global: m0, Global: m1 m2", "the presses: " + string.Join(", ", gone));
        signs.Show(Array.Empty<(string, EdgeSign)>()); Check(!signs.Visible && !signs._HasPoint(opening.GetCenter()), "no sign takes the pointer"); signs.QueueFree();

        // The check list: the same preview, and another Target.
        var model = new PreviewModel(); var bar = new CommitBar(model, () => frame.Tokens); frame.AddChild(bar); string target = "364"; int asked = 0;
        bar.Look.State.Setting = () => CheckListOpens.Always; bar.Look.Of = () => target;
        bar.Look.Read = () => { asked++; return new CommitLook(new[] { ("Target", target, "moves") }, null, "No orbit is locked", false, Array.Empty<(string, bool, string)>(), CommitLook.NoneChanges); };
        D03UiA.ShowSample(model); bar.Refresh(); await Frames(2);
        string Lines() => string.Join(" ", bar.Look.FindChildren("*", nameof(Label), true, false).OfType<Label>().Where(line => !line.IsQueuedForDeletion()).Select(line => line.Text));
        bar.Look.Step(); int first = asked; bar.Look.Step(); Check(bar.Look.Visible && Lines().Contains("364", StringComparison.Ordinal) && asked == first, "the check list reads while nothing changes, or not at all: " + Lines());
        target = "115"; bar.Look.Step(); await Frames(1); Check(Lines().Contains("115", StringComparison.Ordinal) && !Lines().Contains("364", StringComparison.Ordinal), "the check list keeps the old Target: " + Lines());
        bar.QueueFree();

        // A role: Enter and Space are its own, everything else is the window's.
        var role = new StripCellView(new StripCell("target", "Target", "364", "", "set"), () => frame.Tokens, true); int keyed = 0; role.Keyed += _ => keyed++; frame.AddChild(role); role.Reached(); await Frames(2); role.GrabFocus(); await Frames(1);
        Check(role.HasFocus(), "a role takes no focus"); foreach (string key in new[] { "Ctrl+Z", "J", "5" }) Check(!frame.Claims(key, _ => false), "a role keeps " + key);
        foreach (Key key in new[] { Key.Enter, Key.Space }) foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, Pressed = down });
        await Frames(1); Check(keyed == 2, $"Enter and Space opened the role {keyed} times"); role.QueueFree();
        tree.Root.Size = was; await Frames(3);
        if (bad.Count > 0) throw new Exception("the edge: " + string.Join("; ", bad));
        GD.Print("LOOKLAB_K2_EDGE_PASS");
    }
}
