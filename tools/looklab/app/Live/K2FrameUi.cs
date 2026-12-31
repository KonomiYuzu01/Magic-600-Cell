using System;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The owner's answers of 31 December 2026, in the engine: the band of special states takes no room while nothing is special (Q1.4), the
// keyboard's pane is the one that was clicked and the row of key caps is whole (Q2.2), and a side panel without room is a drawer that can be
// read, that a click in the puzzle closes and that a pin docks (Q2.1). It runs within the mode k2-numbers.
internal static class K2FrameUi
{
    public static async Task Run(ChromeFrame frame)
    {
        SceneTree tree = frame.GetTree(); Viewport port = frame.GetViewport(); Vector2I was = tree.Root.Size;
        async Task Frames(int count) { for (int i = 0; i < count; i++) await frame.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        void Check(bool good, string what) { if (!good) throw new Exception("frame: " + what); }
        T? Seen<T>(string name) where T : Control => frame.FindChildren(name, "", true, false).OfType<T>().FirstOrDefault(part => part.IsVisibleInTree());
        T Part<T>(string name) where T : Control => Seen<T>(name) ?? throw new Exception("frame: no " + name + " is on the screen");
        void Point(Vector2 at) => port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at });
        async Task Click(Vector2 at)
        {
            Point(at);
            foreach (bool down in new[] { true, false }) port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = down, Position = at, GlobalPosition = at });
            await Frames(3);
        }
        Vector2 Middle(string name) => Part<Control>(name).GetGlobalRect().GetCenter();

        // Q1.4: no band, no room; a state brings it, also in focus mode, its button is reached by key, and it goes with the state.
        tree.Root.Size = new Vector2I(1280, 720); await Frames(4);
        foreach (Special state in Enum.GetValues<Special>()) frame.States.Say(state, null);
        await Frames(3); Check(Seen<Control>("StateBandScroll") == null, "nothing is special, and the band is there");
        float top = Part<Control>("GlobalFrame").GetGlobalRect().Position.Y; int left = 0;
        frame.States.Say(Special.Recording, StateBand.Recording(true), () => { left++; frame.States.Say(Special.Recording, null); }); await Frames(3);
        Control band = Part<Control>("StateBandScroll"); Check(band.Size.Y > 0 && Part<Control>("GlobalFrame").GetGlobalRect().Position.Y > top, "the band covers the views or is not above them");
        frame.Model.SetFocusMode(true); await Frames(4); Check(Seen<Control>("StateBandScroll") != null, "focus mode has no band"); frame.Model.SetFocusMode(false); await Frames(4);
        Button leave = Part<Button>("LeaveRecording"); leave.GrabFocus(); Check(leave.HasFocus(), "the band's button cannot have the keyboard");
        await Click(leave.GetGlobalRect().GetCenter()); Check(left == 1, $"the band's button acts {left} times");
        Check(Seen<Control>("StateBandScroll") == null && Math.Abs(Part<Control>("GlobalFrame").GetGlobalRect().Position.Y - top) < 1, "the band is gone and its room is not");

        // Q2.2: a click chooses, the pointer does not. The row of key caps is one line within the window, and none of its words is cut.
        await Click(Middle("GlobalFrame")); Check(frame.Choice.Chosen == "Global", $"a click in Global chooses {frame.Choice.Chosen}");
        Point(Middle("LocalFrame")); await Frames(3); Check(frame.Choice.Chosen == "Global", "the pointer took the keyboard");
        await Click(Middle("LocalFrame")); Check(frame.Choice.Chosen == "Local", $"a click in Local chooses {frame.Choice.Chosen}");
        await Click(Middle("GlobalFrame"));
        foreach (Vector2I size in new Vector2I[] { new(1280, 720), new(960, 600) })
        {
            tree.Root.Size = size; await Frames(4); Control row = Part<Control>("KeyRow"); Rect2 whole = row.GetGlobalRect();
            Check(frame.FindChildren("KeyRow", "", true, false).Count == 1 && whole.End.Y <= frame.GetGlobalRect().End.Y + 1, $"the row of key caps is not once at the bottom at {size}");
            Label[] words = row.FindChildren("*", nameof(Label), true, false).OfType<Label>().Where(label => label.IsVisibleInTree()).ToArray();
            Check(words.Length > 0 && words.All(label => whole.Grow(1).Encloses(label.GetGlobalRect())), $"the row is empty or cut at {size}");
        }

        // Q2.1: over the views, wide enough, and the views stay as they are; back by a click; docked by the pin.
        string[] panels = frame.Model.Docks[DockSide.Right].Panels.Take(2).ToArray(); Check(panels.Length == 2 && frame.Folds(DockSide.Right), "960 px has room for the right dock, or it has one panel");
        int least = FrameFit.Readable(frame.Tokens.Px("dock.width")); if (frame.CloseDrawer()) await Frames(3);
        Rect2 views = Part<Control>("GlobalFrame").GetGlobalRect();
        frame.Model.RevealDock(DockSide.Right, panels[0], true); await Frames(4);
        Control drawer = Part<Control>("RightDrawer"); float wide = drawer.Size.X;
        Check(wide >= least && frame.DrawerOpen, $"the drawer is {wide} px wide"); Check(Part<Control>("GlobalFrame").GetGlobalRect().IsEqualApprox(views), "the views moved for a drawer");
        Check(frame.OnDrawer(drawer.GetGlobalRect().GetCenter()), "a press on the drawer would be the view's");
        frame.Reveal(DockSide.Right, panels[1]); await Frames(4); Check(Math.Abs(Part<Control>("RightDrawer").Size.X - wide) < 1, "another panel opened by a row changes the width");
        await Click(views.Position + new Vector2(views.Size.X / 4, views.Size.Y / 2)); Check(!frame.DrawerOpen && Seen<Control>("RightDrawer") == null, "a click in the puzzle leaves the drawer open");
        Check(Part<Control>("GlobalFrame").GetGlobalRect().IsEqualApprox(views), "the views moved when the drawer closed");
        frame.Model.RevealDock(DockSide.Right, panels[0], true); await Frames(4);
        await Click(Middle("DrawerPin")); await Frames(3); Check(!frame.DrawerOpen && frame.Sizes.Pinned(frame.Workspace, panels[0]), "the pin does not dock the panel");
        Check(Part<Control>("GlobalFrame").GetGlobalRect().End.X < views.End.X || Seen<Control>("LocalFrame") is { } local && local.GetGlobalRect().End.X < frame.GetGlobalRect().End.X - least, "the views do not give way to a pinned panel");
        await Click(Middle("GlobalFrame")); Check(Seen<Control>("DrawerPin") != null, "a click in the puzzle closes a pinned panel");
        await Click(Middle("DrawerPin")); await Frames(3); Check(frame.DrawerOpen, "the pin does not come off"); frame.CloseDrawer();
        tree.Root.Size = was; await Frames(3);
        GD.Print("LOOKLAB_K2_FRAME_PASS");
    }
}
