using System;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The owner's answers of 31 December 2026, in the engine: the band of special states lies over the views and moves none of them (Q1.4), the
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

        // Q1.4: a state brings the band, also in focus mode, over the top edge of the views and below their heads; no view moves when it comes or
        // goes, a press on it is not the view's, its button is reached by key, and a press of the pointer takes no keyboard.
        tree.Root.Size = new Vector2I(1280, 720); await Frames(4);
        foreach (Special state in Enum.GetValues<Special>()) frame.States.Say(state, null);
        await Frames(3); Check(Seen<Control>("StateBandScroll") == null, "nothing is special, and the band is there");
        Rect2[] Views() => new[] { frame.Global.Slot, frame.Local.Slot }.Where(slot => slot.IsVisibleInTree()).Select(slot => slot.GetGlobalRect()).ToArray();
        Rect2[] stood = Views(); int left = 0; Check(stood.Length == 2, $"{stood.Length} views are on the screen");
        frame.States.Say(Special.Recording, StateBand.Recording(true), () => { left++; frame.States.Say(Special.Recording, null); }); await Frames(3);
        Rect2 band = Part<Control>("StateBandScroll").GetGlobalRect(); Check(Views().SequenceEqual(stood), "a view moved when the band came");
        Check(band.Size.Y > 0 && Math.Abs(band.Position.Y - stood.Max(view => view.Position.Y)) < 1 && band.End.Y < stood.Min(view => view.End.Y) && band.End.X > stood[1].Position.X, $"the band is at {band}, the views at {string.Join(" and ", stood)}");
        // The marks at the views' top edge, of which some take a press, stand below it, and the press there is the view's.
        foreach (ViewFrame view in new[] { frame.Global, frame.Local })
            Check(view.Marks.GlobalPosition.Y >= band.End.Y && frame.ViewUnder(view.Marks.GlobalPosition + Vector2.One) == view, $"the band at {band} covers the marks of {view.ViewName} at {view.Marks.GlobalPosition}");
        foreach (Rect2 view in stood) Check(frame.OnBand(new Vector2(view.GetCenter().X, band.GetCenter().Y)) && frame.ViewUnder(new Vector2(view.GetCenter().X, band.GetCenter().Y)) == null, "a press on the band is the view's beneath it");
        Check(frame.ViewUnder(stood[0].GetCenter()) != null, "the view beside the band has no press");
        frame.Model.SetFocusMode(true); await Frames(4); Check(Seen<Control>("StateBandScroll") is { } still && still.GetGlobalRect().Position.Y >= frame.Global.Slot.GetGlobalRect().Position.Y - 1, "focus mode has no band, or it is off the view");
        frame.Model.SetFocusMode(false); await Frames(4); Check(Views().SequenceEqual(stood), "the views are not as they were before focus mode");
        await Click(stood[0].GetCenter()); Control? had = port.GuiGetFocusOwner(); await Click(Part<Button>("LeaveRecording").GetGlobalRect().GetCenter()); Check(left == 1, $"the band's button acts {left} times");
        Check(port.GuiGetFocusOwner() == had && frame.Choice.Chosen == "Global", $"a press on the band leaves the keyboard with {port.GuiGetFocusOwner()?.Name ?? "nothing"} and {frame.Choice.Chosen ?? "no view"}");
        Check(Seen<Control>("StateBandScroll") == null && Views().SequenceEqual(stood), "the band is gone and a view moved");
        foreach (ViewFrame view in new[] { frame.Global, frame.Local }) Check(view.Covered == 0 && view.Marks.Position.Y == frame.Tokens.Px("space.3"), $"the marks of {view.ViewName} stay low after the band");
        // By key the button is reached, and the view that was chosen has the keys again after it.
        frame.States.Say(Special.Recording, StateBand.Recording(true), () => { left++; frame.States.Say(Special.Recording, null); }); await Frames(3);
        port.PushInput(new InputEventKey { Keycode = Key.Shift, Pressed = true }); port.PushInput(new InputEventKey { Keycode = Key.Shift });
        Button leave = Part<Button>("LeaveRecording"); leave.GrabFocus(); await Frames(2); Check(leave.HasFocus(), "the band's button cannot have the keyboard");
        foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = Key.Enter, Pressed = down });
        await Frames(3); Check(left == 2 && frame.Choice.Chosen == "Global", $"Enter on the band's button acts {left - 1} times, and {frame.Choice.Chosen ?? "no view"} is chosen after it");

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
            // The band has the room of its words, however they break; of very many states it scrolls and leaves the views to be seen.
            frame.States.Say(Special.Recording, StateBand.Recording(true)); frame.States.Say(Special.Explore, StateBand.Explore(true)); await Frames(4); Rect2 bar = Part<Control>("StateBandScroll").GetGlobalRect();
            Check(new[] { "LeaveRecording", "LeaveExplore" }.All(name => bar.Grow(1).Encloses(Part<Control>(name).GetGlobalRect())), $"the band cuts a state at {size}");
            foreach (Special state in Enum.GetValues<Special>()) frame.States.Say(state, new BandState(state, "A state whose words are long enough to need a line of the band", "", "Leave this one"));
            await Frames(4); bar = Part<Control>("StateBandScroll").GetGlobalRect(); Check(bar.End.Y < frame.Global.Slot.GetGlobalRect().GetCenter().Y, $"many states hide the view at {size}");
            foreach (Special state in Enum.GetValues<Special>()) frame.States.Say(state, null); await Frames(2);
        }

        // Q2.1: over the views, wide enough, and the views stay as they are; back by a click; docked by the pin.
        string[] panels = frame.Model.Docks[DockSide.Right].Panels.Take(2).ToArray(); Check(panels.Length == 2 && frame.Folds(DockSide.Right), "960 px has room for the right dock, or it has one panel");
        int least = FrameFit.Readable(frame.Tokens.Px("dock.width")); if (frame.CloseDrawer()) await Frames(3);
        Rect2 views = Part<Control>("GlobalFrame").GetGlobalRect();
        frame.Model.RevealDock(DockSide.Right, panels[0], true); await Frames(4);
        Control drawer = Part<Control>("RightDrawer"); float wide = drawer.Size.X;
        Check(wide >= least && frame.DrawerOpen, $"the drawer is {wide} px wide"); Check(Part<Control>("GlobalFrame").GetGlobalRect().IsEqualApprox(views), "the views moved for a drawer");
        Check(frame.OnDrawer(drawer.GetGlobalRect().GetCenter()), "a press on the drawer would be the view's");
        // The drawer covers what is drawn over a view: no sign lies over it, and none under it has the pointer. Beside it the sign has both.
        var mark = new Panel { Name = "mark", MouseFilter = Control.MouseFilterEnum.Stop, Size = new Vector2(wide + 80, 60), Position = drawer.GetGlobalRect().GetCenter() - new Vector2(wide / 2 + 60, 30) }; frame.Signs.AddChild(mark);
        Vector2 on = drawer.GetGlobalRect().GetCenter(), beside = new(drawer.GetGlobalRect().Position.X - 40, on.Y); Point(on); await Frames(2); Control? has = port.GuiGetHoveredControl();
        Check(has != null && (has == drawer || drawer.IsAncestorOf(has)), $"a sign under the drawer has the pointer on it: {has?.Name}"); Point(beside); await Frames(2); Check(port.GuiGetHoveredControl() == mark, "a sign over the view beside the drawer has not the pointer");
        Check(mark.IsGreaterThan(Part<Control>("GlobalFrame")) && drawer.IsGreaterThan(mark) && frame.Overlays.IsGreaterThan(drawer), "the sign is drawn over the drawer, or under the view"); mark.QueueFree(); await Frames(1);
        // The thick frame is drawn over the edge of its pane: what each pane holds begins and ends beside it, in the drawer, the docks and the free panes.
        Control[] rooms = frame.FindChildren("RingRoom", "", true, false).OfType<Control>().Where(room => room.IsVisibleInTree()).ToArray(); int ring = FrameFit.RingWidth(frame.Tokens.Px("focus.width"));
        Check(rooms.Any(drawer.IsAncestorOf) && rooms.Length >= 2, $"{rooms.Length} panes have a room for the frame");
        foreach (Control room in rooms)
        {
            Rect2 pane = room.GetParent<Control>().GetGlobalRect(), holds = room.GetChild<Control>(0).GetGlobalRect();
            Check(holds.Position.X >= pane.Position.X + ring && holds.End.X <= pane.End.X - ring, $"the frame of {ring} px covers what {frame.GetPathTo(room)} holds: {holds} in {pane}");
        }
        frame.Reveal(DockSide.Right, panels[1]); await Frames(4); Check(Math.Abs(Part<Control>("RightDrawer").Size.X - wide) < 1, "another panel opened by a row changes the width");
        int pressed = 0; void Heard(InputEvent input) { if (input is InputEventMouseButton { Pressed: true }) pressed++; }
        Vector2 puzzle = views.Position + new Vector2(views.Size.X / 4, views.Size.Y / 2); Point(puzzle); await Frames(2);
        Control under = port.GuiGetHoveredControl(); Check(under != null && (under == frame.Global.Slot || frame.Global.Slot.IsAncestorOf(under)), "the pointer is not in the view beside the drawer"); under!.GuiInput += Heard;
        await Click(puzzle); Check(!frame.DrawerOpen && Seen<Control>("RightDrawer") == null, "a click in the puzzle leaves the drawer open");
        Check(pressed == 0 && frame.Choice.Chosen == "Global", "the click that closes the drawer is a click in the view too"); await Click(puzzle); Check(pressed == 1, $"the next click reaches the view {pressed} times"); under.GuiInput -= Heard;
        Check(Part<Control>("GlobalFrame").GetGlobalRect().IsEqualApprox(views), "the views moved when the drawer closed");
        frame.Model.RevealDock(DockSide.Right, panels[0], true); await Frames(4);
        await Click(Middle("DrawerPin")); await Frames(3); Check(!frame.DrawerOpen && frame.Sizes.Pinned(frame.Workspace, panels[0]), "the pin does not dock the panel");
        Check(Part<Control>("GlobalFrame").GetGlobalRect().End.X < views.End.X || Seen<Control>("LocalFrame") is { } local && local.GetGlobalRect().End.X < frame.GetGlobalRect().End.X - least, "the views do not give way to a pinned panel");
        await Click(Middle("GlobalFrame")); Check(Seen<Control>("DrawerPin") != null, "a click in the puzzle closes a pinned panel");
        // Another panel of this side lies over it as a drawer; when that one goes, the pinned one stands beside the views again.
        frame.Reveal(DockSide.Right, panels[1]); await Frames(4); Check(frame.DrawerOpen && Seen<Control>("RightDrawer") != null, "another panel of a pinned side is not a drawer");
        frame.CloseDrawer(); await Frames(4); Check(!frame.DrawerOpen && frame.Model.Docks[DockSide.Right].Open == panels[0] && Seen<Control>("DrawerPin") != null, "the pinned panel did not come back");
        await Click(Middle("DrawerPin")); await Frames(3); Check(frame.DrawerOpen, "the pin does not come off");
        // One drawer at a time: the one that gave way is put away, and no later layout brings it back.
        frame.Reveal(DockSide.Left, frame.Model.Docks[DockSide.Left].Panels[0]); await Frames(4); Check(Seen<Control>("LeftDrawer") != null && Seen<Control>("RightDrawer") == null, "two drawers, or the wrong one");
        frame.CloseDrawer(); frame.Invalidate(); await Frames(4); Check(!frame.DrawerOpen, "a drawer that gave way came back by itself");
        tree.Root.Size = was; await Frames(3);
        GD.Print("LOOKLAB_K2_FRAME_PASS");
    }
}
