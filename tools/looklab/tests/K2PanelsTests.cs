using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2, 28 December 2026: the side panels at 1280 by 720, and small faults beside them. The model of the frame lays out the places
// and the widths here; what only a window can show is held in the source.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2PanelsTests() => new (string, Action)[]
    {
        (nameof(K2PanelsAPanelHasTheWidthItNeeds), K2PanelsAPanelHasTheWidthItNeeds),
        (nameof(K2PanelsTheEdgeIsDragged), K2PanelsTheEdgeIsDragged),
        (nameof(K2PanelsASmallWindowKeepsTheDrawing), K2PanelsASmallWindowKeepsTheDrawing),
        (nameof(K2PanelsALitIconHasItsPanel), K2PanelsALitIconHasItsPanel),
    };

    // At a display scale of 1.25, as a headless frame has them: the dock's token width, and the two rails with the frame's margin.
    private const int K2PanelsDock = 230, K2PanelsRails = 77;

    // One window's row of parts, as ChromeFrame.Build lays it out: a panel of `Width` 0 is not on the screen.
    private static (int Left, int Right, int Pane, int Centre) K2PanelsRow(FrameModel model, int width, FrameFit.SidePanel? left, FrameFit.SidePanel? right)
    {
        int room = FrameFit.SideRoom(width, K2PanelsRails, left, right);
        (int l, int r, int pane) = FrameFit.SidePanels(room, left, right, least => model.Centre.Least(least, model.PairLeast, FrameFit.Divider));
        return (l, r, pane, room - l - r);
    }

    private static int K2PanelsRule(int width, int height = 720) => FrameFit.SideDockWidth(K2PanelsDock, width, height, .16, true);
    private static FrameFit.SidePanel K2PanelsOpened(bool draws, int dragged = 0, int width = 1280) => FrameFit.SidePanelOf(K2PanelsRule(width), K2PanelsDock, draws, dragged);

    // Each shipped layout, as a live solve shows it: with the steps of solving beside the views.
    private static IEnumerable<(string Name, FrameModel Model)> K2PanelsLayouts()
    {
        WorkspaceSet shipped = WorkspaceSet.Load(FileAt("data/design/workspaces.json")); Check(shipped.Order.Count > 4, "no layouts");
        foreach (string id in shipped.Order)
        {
            var model = new FrameModel(); foreach (DockSide side in model.Docks.Keys) foreach (string panel in side == DockSide.Left ? new[] { "library", "scripts" } : side == DockSide.Right ? new[] { "history", "inspector", "slot.1" } : new[] { "problems" }) model.AddDockPanel(side, panel);
            Check(model.Apply(shipped.Stored[id]), id + ": " + model.Refusal); yield return (id, model);
            var live = new FrameModel(); foreach (var (side, dock) in model.Docks) foreach (string panel in dock.Panels) live.AddDockPanel(side, panel);
            Check(live.Apply(shipped.Stored[id]), id); live.Bring("strip"); yield return (id + " with the steps", live);
        }
    }

    // Never: a script's drawing, its buttons or its words cut at the edge of a panel of a hundred pixels.
    private static void K2PanelsAPanelHasTheWidthItNeeds()
    {
        Equal(K2PanelsRule(1280), 102, "the width that O-2 gives");
        foreach ((string name, FrameModel model) in K2PanelsLayouts())
        {
            var drawn = K2PanelsRow(model, 1280, null, K2PanelsOpened(true));
            Check(drawn.Right == 300, $"{name}: the drawing's panel is {drawn.Right} wide"); Check(drawn.Centre >= model.Centre.Least(drawn.Pane, model.PairLeast, FrameFit.Divider), $"{name}: the frame is wider than its window");
            // At the left it is the same rule.
            Equal(K2PanelsRow(model, 1280, K2PanelsOpened(true), null).Left, 300);
            // A panel of words and fields keeps the owner's pick O-2, and nothing beside it moves.
            for (int width = 700; width <= 2000; width += 20)
            {
                int rule = K2PanelsRule(width); var words = K2PanelsOpened(false, 500, width);
                Equal(K2PanelsRow(model, width, words, words), (rule, rule, FrameFit.FreePaneMinWidth, width - K2PanelsRails - 2 * rule), $"{name} at {width}");
            }
        }
        Check(FrameFit.SidePanelOf(368, 368, true, 0).Wants > 460, "a drawing does not grow with the display's scale");
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        K2P4InOrder(frame, "the frame has another rule than this test", "FrameFit.SideRoom(size.X, rails, left, right)", "FrameFit.SidePanels(room, left, right, CentreLeast)", "Model.Centre.Least(pane, Model.PairLeast, FrameFit.Divider)",
            "FrameFit.SidePanelOf(rule, Tokens.Px(\"dock.width\"), open.Draws, ", "private HBoxContainer SideRail(DockSide side)", "private void SideDock(HBoxContainer row, DockSide side, FrameFit.SidePanel? wanted, int width, int most)");
        // The two panels of the scripts hold a drawing, whoever fills them; the pose tree is drawn in the first.
        Check(Repo("renderer/shell/project/ShellChrome.cs").Contains("draws: panel.Id is \"slot.1\" or \"slot.2\"", StringComparison.Ordinal), "the shell does not say which panels hold a drawing");
    }

    // The edge of a drawing's panel follows the pointer between what the drawing needs and what the views and the panes need.
    private static void K2PanelsTheEdgeIsDragged()
    {
        foreach ((string name, FrameModel model) in K2PanelsLayouts())
        {
            var wide = K2PanelsRow(model, 1280, null, K2PanelsOpened(true, 420)); Check(wide.Right is > 300 and <= 420, $"{name}: a drag gives {wide.Right}");
            Equal(K2PanelsRow(model, 1280, null, K2PanelsOpened(true, 120)).Right, 300, name + ": the drawing was dragged away");
            // More than the window has: the views and the panes keep their least width.
            var all = K2PanelsRow(model, 1280, null, K2PanelsOpened(true, 5000)); Equal(all.Centre, model.Centre.Least(FrameFit.FreePaneMinWidth, model.PairLeast, FrameFit.Divider), name); Equal(all.Pane, FrameFit.FreePaneMinWidth);
        }
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"), grip = Read("app/Chrome/Ui/DockGrip.cs");
        K2P4InOrder(frame, "the edge", "if (wanted is not { Draws: true, Least: var least }) return;", "new DockGrip(", "dockWidths[open.Id] = "); K2P4InOrder(grip, "the press and the drag", "CursorShape.Hsize", "ButtonIndex: MouseButton.Left", "InputEventMouseMotion");
        Check(!Read("app/Chrome/Model/Frame.cs").Contains("dockWidths", StringComparison.Ordinal), "the stored form of a layout is another");
    }

    // Too small for all: first what the drawing was dragged out, then the panes beside the views, the other side, and the drawing last.
    private static void K2PanelsASmallWindowKeepsTheDrawing()
    {
        foreach ((string name, FrameModel model) in K2PanelsLayouts())
        {
            var both = K2PanelsRow(model, 1280, K2PanelsOpened(false), K2PanelsOpened(true)); Check((both.Left, both.Right) == (102, 300) && both.Pane >= FrameFit.FreePaneFloor, $"{name}: {both}");
            // Under 740 pixels the views, the two panes and the rails alone fill the window.
            for (int width = 740; width <= 2000; width += 20)
            {
                var row = K2PanelsRow(model, width, K2PanelsOpened(false, 0, width), K2PanelsOpened(true, 0, width));
                Check(row.Left >= 0 && row.Right >= 0 && row.Centre >= model.Centre.Least(row.Pane, model.PairLeast, FrameFit.Divider), $"{name} at {width}: the frame is wider than its window: {row}");
                Check(row.Right == 300 || row.Left == 0 && row.Pane == FrameFit.FreePaneFloor, $"{name} at {width}: the drawing gives way first: {row}");
            }
        }
    }

    // Never: a lit icon without its panel. S1 opened over the fold in Script, another layout, and S1 again.
    private static void K2PanelsALitIconHasItsPanel()
    {
        WorkspaceSet shipped = WorkspaceSet.Load(FileAt("data/design/workspaces.json"));
        FrameModel model = K2PanelsLayouts().First(one => one.Name == "script").Model; DockState right = model.Docks[DockSide.Right];
        Check(model.PressRail(DockSide.Right, "slot.1", true) && right.Shown(true) == "slot.1", "S1 does not open in Script");
        Check(model.Apply(shipped.Stored["solve"]) && right.Open == "history", "the fixture"); Equal(right.Shown(true), null, "a folded panel counts as shown"); Equal(right.Shown(false), "history");
        Check(model.PressRail(DockSide.Right, "slot.1", true), model.Refusal ?? ""); Equal(right.Shown(true), "slot.1", "S1 does not open in Solve");
        Check(model.PressRail(DockSide.Right, "slot.1", true), model.Refusal ?? ""); Equal((right.Open, right.Shown(true)), (null, null), "the second press does not close it");
        // Back in the layout where it was open, the panel is there and not only its light.
        Check(model.PressRail(DockSide.Right, "slot.1", true) && model.ShowDock(DockSide.Right, "history"), "the fixture"); Equal(right.Shown(true), null); Check(model.ShowDock(DockSide.Right, "slot.1") && right.Shown(true) == "slot.1", "it does not come back");
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"); K2P4InOrder(frame, "the light and the panel are one", "string? shown = state.Shown(folds);", "button.SetPressedNoSignal(shown == panel.Id);", "string? shown = Model.Docks[side].Shown(folds);", "p.Id == shown");
        // The pose tree is asked for by hand, so its panel opens.
        K2P4InOrder(Repo("renderer/shell/project/ShellAdapters.Views.cs"), "the pose tree's panel", "private void PoseTree(string? argument)", "library.OwnViewPoseTree(", "seat.Frame.Reveal(DockSide.Right, Panel);", "public void Attach(");
    }
}
