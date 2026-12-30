using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;

internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> A8Tests() => new (string, Action)[]
    {
        (nameof(A8Rail), A8Rail), (nameof(A8Least), A8Least), (nameof(A8Reach), A8Reach),
        (nameof(A8OneScroll), A8OneScroll), (nameof(A8Arrangement), A8Arrangement),
        (nameof(A8Release), A8Release), (nameof(A8Stable), A8Stable), (nameof(A8Drawer), A8Drawer),
        (nameof(A8Layers), A8Layers), (nameof(A8Round), A8Round), (nameof(A8Refusal), A8Refusal), (nameof(A8Pressed), A8Pressed)
    };

    private static string A8Frame => Read("app/Chrome/Ui/ChromeFrame.cs");
    private static FrameFit.SidePanel A8Panel(int width, bool draws, int dragged = 0, int height = 600) =>
        FrameFit.SidePanelOf(K2PanelsRule(width, height), K2PanelsDock, draws, dragged);

    private static void A8Rail()
    {
        var model = new FrameModel(); model.Bring("steps");
        var row = K2PanelsRow(model, 960, A8Panel(960, false), A8Panel(960, true));
        Equal(row.Left, 0, "Library must fold beside S1 at 960x600");
        K2P4InOrder(A8Frame, "a rail lights only a mounted panel", "private void SideDock(", "if (width == 0) return;",
            "p.Id == shown", "dockTabs[open.Id].Tab.SetPressedNoSignal(true)");
        Check(!A8Frame.Contains("button.SetPressedNoSignal(shown == panel.Id)"), "a rail lights before the widths are known");
    }

    private static void A8Least()
    {
        foreach (var (name, model) in K2PanelsLayouts())
        foreach (int height in new[] { 600, 720, 900, 1080 })
        foreach (int width in new[] { 960, 961, 984, 1000, 1120, 1280, 1440, 1600, 1920 })
        foreach (bool drawLeft in new[] { false, true })
        foreach (bool drawRight in new[] { true, false })
        {
            var left = A8Panel(width, drawLeft, 460, height); var right = A8Panel(width, drawRight, 340, height);
            var row = K2PanelsRow(model, width, left, right);
            Check((row.Left == 0 || row.Left >= left.Least) && (row.Right == 0 || row.Right >= right.Least),
                $"{name} {width}x{height}: {row} below {left.Least}/{right.Least}");
            int centre = width - K2PanelsRails - row.Left - row.Right - FrameFit.Divider * ((row.Left > 0 ? 1 : 0) + (row.Right > 0 ? 1 : 0));
            Check(centre >= model.Centre.Least(row.Pane, model.PairLeast, FrameFit.Divider), $"{name} {width}x{height}: centre {centre}, {row}");
        }
    }

    private static void A8Reach()
    {
        string frame = A8Frame;
        Check(frame.Contains("scroll.FollowFocus = true") && frame.Contains("Key.Pagedown") && frame.Contains("Key.Pageup"),
            "Steps cannot page to Preview and Undo or follow the focused field");
        Check(frame.Contains("class StepsScroll : ScrollContainer, IOwnKeys"), "Home and End can reach the raw view instead of Steps");
        K2P4InOrder(frame, "P selects a phase without moving focus", "FindChildren(\"Choose\"", "ButtonPressed", "InSight.Bring(");
        Check(Read("app/Chrome/Ui/DraftLine.cs").Contains("box.Head.SetPressedNoSignal(phase.Active)"), "the phase marker changed");
    }

    private static void A8OneScroll()
    {
        string frame = A8Frame, bottom = K2P4Body(frame, "private (Control Dock,");
        Check(bottom.Contains("FeedbackPanel") && bottom.Contains("ScrollMode.Disabled"),
            "Problems can have both its own vertical bar and the drawer's");
        string pane = K2P4Body(frame, "private Control Node(PaneNode node)");
        Equal(Regex.Matches(pane, "Name = \"PaneScroll\"").Count, 1, "two Steps scrolls");
        Check(!Read("app/Chrome/Ui/DraftLine.cs").Contains("new ScrollContainer"), "another scroll around the draft");
    }

    private static void A8Arrangement()
    {
        var model = new FrameModel();
        model.AddDockPanel(DockSide.Left, "library"); model.AddDockPanel(DockSide.Right, "slot.1");
        model.PressRail(DockSide.Left, "library", true); model.PressRail(DockSide.Right, "slot.1", true);
        model.Bring("steps"); var stored = model.Arranged(); var shown = model.Plain();
        int changes = 0; model.Changed += () => changes++;
        var left = A8Panel(1600, false, 212); var right = A8Panel(1600, true, 395);
        var low = K2PanelsRow(model, 960, left, right);
        Equal(low.Left, 0, "a temporary fold must leave the solver's 212 px request alone");
        Equal(K2PanelsRow(model, 1600, left, right).Left, 212); Equal(K2PanelsRow(model, 1600, left, right).Right, 395);
        Equal((changes, model.Arranged(), model.Plain()), (0, stored, shown));
        string build = K2P4Body(A8Frame, "private void Build()");
        Check(!Regex.IsMatch(build, @"Model\.(ToggleDock|ShowDock|PressRail)|dockWidths\b"), "resize writes the layout or widths");
    }

    // The icon of a panel that the window has no room for: a press shows it, the other one gives way, and nothing is closed.
    private static void A8Pressed()
    {
        var model = new FrameModel();
        model.AddDockPanel(DockSide.Left, "library"); model.AddDockPanel(DockSide.Right, "slot.1");
        model.PressRail(DockSide.Left, "library", true); model.PressRail(DockSide.Right, "slot.1", true); model.Bring("steps");
        (bool Left, bool Right) Fit(int width)
        {
            var row = K2PanelsRow(model, width, model.Docks[DockSide.Left].Shown(true) == null ? null : A8Panel(width, false),
                model.Docks[DockSide.Right].Shown(true) == null ? null : A8Panel(width, true));
            return (row.Left > 0, row.Right > 0);
        }
        Equal(Fit(960), (false, true), "the panel that was opened last stays");
        var stored = model.Arranged(); var shown = model.Plain();
        Check(model.PressRail(DockSide.Left, "library", true, away: true), model.Refusal ?? "");
        Equal((model.Arranged(), model.Plain()), (stored, shown), "a press on a panel without room is written as a step of the layout");
        Equal(Fit(960), (true, false), "the press shows nothing");
        Check(model.PressRail(DockSide.Right, "slot.1", true, away: true), model.Refusal ?? ""); Equal(Fit(960), (false, true), "and back");
        Equal((model.Arranged(), model.Plain()), (stored, shown)); Equal(Fit(1920), (true, true), "a wide window has both");
        // One that is on the screen closes as before, and the other one has its room.
        Check(model.PressRail(DockSide.Right, "slot.1", true), model.Refusal ?? ""); Equal(model.Docks[DockSide.Right].Open, null); Equal(Fit(960), (true, false));
        // A command that opens a panel shows it too.
        model.RevealDock(DockSide.Right, "slot.1", true); Equal(Fit(960), (false, true)); model.RevealDock(DockSide.Left, "library", true); Equal(Fit(960), (true, false));
        // Alone, each panel has its room in every layout from the least window up. Only the steps beside a layout of panes can
        // take it, and then the frame says so at each press.
        foreach (var (name, layout) in K2PanelsLayouts().Where(one => !one.Name.EndsWith(" with the steps", StringComparison.Ordinal)))
        foreach (int height in new[] { 600, 720 })
        for (int width = 960; width <= 1600; width += 4)
        foreach (bool draws in new[] { false, true })
            Check(K2PanelsRow(layout, width, A8Panel(width, draws, 0, height), null).Left > 0 && K2PanelsRow(layout, width, null, A8Panel(width, draws, 0, height)).Right > 0,
                $"{name} {width}x{height}: no room for a panel alone (draws: {draws})");
        int asks = model.Asks; model.PressRail(DockSide.Right, "slot.1", true, away: true); Equal(model.Asks, asks + 1, "a press that no one hears");
        K2P4InOrder(A8Frame, "a panel without room is not told", "private void TellNoRoom()", "asksHeard == Model.Asks) return;", "away.Contains(side)", "needs a wider window", "private HBoxContainer SideRail(");
        Check(K2P4Body(A8Frame, "private void Build()").Contains("TellNoRoom();"), "no one asks for it");
        K2P4InOrder(A8Frame, "the frame does not tell the press that a panel has no room", "!away.Contains(side)) && Model.RevealDock(", "away.Clear(); if (left != null && leftWidth == 0) away.Add(DockSide.Left)",
            "Model.PressRail(side, panel.Id, Folds(side), away.Contains(side))");
    }

    private static void A8Release()
    {
        string grip = Read("app/Chrome/Ui/DockGrip.cs");
        K2P4InOrder(grip, "motion after release changes the width", "InputEventMouseMotion", "move.ButtonMask & MouseButtonMask.Left",
            "held = null", "ended()", "return;", "drag(from.Width");
    }

    private static void A8Stable()
    {
        var model = new FrameModel(); model.Bring("steps");
        foreach (bool mirror in new[] { false, true })
        {
            (int, int, int) Fit(int w, bool words = true)
            {
                FrameFit.SidePanel? text = words ? A8Panel(w, false, 208) : null, drawing = A8Panel(w, true, 365);
                var row = K2PanelsRow(model, w, mirror ? drawing : text, mirror ? text : drawing);
                return mirror ? (row.Right, row.Left, row.Pane) : (row.Left, row.Right, row.Pane);
            }
            var large = Fit(1600);
            for (int w = 1600; w >= 960; w--)
            {
                var now = Fit(w); Equal(Fit(w), now, $"second fit at {w}");
                if (w - K2PanelsRails - 2 * FrameFit.Divider < model.Centre.Least(FrameFit.FreePaneFloor, model.PairLeast, FrameFit.Divider)
                    + A8Panel(w, false).Least + FrameFit.DrawingLeast)
                    Equal(now, Fit(w, false), $"folded panel still takes room at {w}");
            }
            Equal(Fit(1600), large, "a smaller window changed the next large one");
        }
    }

    private static void A8Drawer()
    {
        // The quarter-window cap can itself be in the middle of a line, even with no other deficit.
        int[] ends = { 60, 88, 116, 144, 172, 200 };
        foreach (int h in new[] { 720, 600, 768 })
        {
            int cap = FrameFit.BottomDockBody(220, h);
            for (int room = 380; room >= 188; room--)
            {
                int[] sizes = FrameFit.Heights(new[] { new FrameFit.Part(128, 128), new FrameFit.Part(cap, 60, ends) }, 0, room);
                Equal(sizes[1], ends.Last(y => y <= Math.Min(cap, room - 128)), $"drawer cuts a row at {h} high, room {room}");
                Equal(sizes.Sum(), room);
            }
        }
        var low = new[] { new FrameFit.Part(128, 128), new FrameFit.Part(180, 70, ends) };
        Equal(FrameFit.Heights(low, 0, 216)[1], 88, "a floor between rows must leave a whole row");
        Equal(FrameFit.Heights(low, 0, 221)[1], 88, "five more pixels go to the pair");
        K2P4InOrder(A8Frame, "drawer does not supply line ends", "BottomDock(); centre.Add(bottom, natural, lines:", "CapMapPanel", "LineEnds(");
    }

    private static void A8Layers()
    {
        string choice = Read("app/Chrome/Ui/PieceFilterUi.cs");
        K2P4InOrder(choice, "L0 to L15 have no downward window bound", "\"FilterDepth\"", "GetPopup()", "FrameFit.", "MaxSize", "Position");
        var window = new PaneRect(0, 0, 1280, 720);
        var dock = new PaneRect(1138, 38, 103, 648);
        Equal(FrameFit.DropDown(window, dock, 526, 24, 10), new PaneRect(1138, 526, 103, 178), "seven items fit, the rest scroll");
        Equal(FrameFit.DropDown(window, dock, 686, 24, 10), new PaneRect(1138, 686, 103, 34), "one item fits exactly");
        Equal(FrameFit.DropDown(window, dock, 687, 24, 10), null, "no cut item");
        Equal(FrameFit.DropDown(window, dock with { X = 1200 }, 302, 24, 10), new PaneRect(1200, 302, 80, 418), "the window edge bounds the list");
    }

    private static void A8Round()
    {
        Equal(FrameFit.SideDockWidth(184, 1280, 720, .16, true), 82, "a fractional panel loses its last pixel");
        Equal(FrameFit.SideDockWidth(184, 1440, 720, .16, false), 92, "an exact half gains a pixel");
        Equal(FrameFit.SideDockWidth(184, 1296, 600, .16, true), 69, "an exact width gains a pixel from two divisions");
        Equal(FrameFit.SideDockWidth(230, 1920, 1080, .16, false), 230);
    }

    private static void A8Refusal()
    {
        string frame = A8Frame;
        Check(!K2P4Body(frame, "private void Build()").Contains("noticeLeft = 6"), "each rebuild buys another six seconds");
        K2P4InOrder(frame, "a refusal gets its time on arrival", "Model.Changed +=", "Model.Refusal != null", "noticeLeft = 6");
        Check(K2P4Body(frame, "private void Build()").Contains("noticeLeft > 0"), "an expired refusal returns on rebuild");
    }
}
