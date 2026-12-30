using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell.Editor;

// K2, 28 December 2026: the side panels at 1280 by 720, and small faults beside them. The model of the frame lays out the places
// and the widths here; what only a window can show is held in the source.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2PanelsTests() => new (string, Action)[]
    {
        (nameof(K2PanelsAPanelHasTheWidthItNeeds), K2PanelsAPanelHasTheWidthItNeeds),
        (nameof(K2PanelsTheEdgeIsDragged), K2PanelsTheEdgeIsDragged), (nameof(K2PanelsEveryPanelIsDragged), K2PanelsEveryPanelIsDragged),
        (nameof(K2PanelsASmallWindowKeepsTheDrawing), K2PanelsASmallWindowKeepsTheDrawing),
        (nameof(K2PanelsALitIconHasItsPanel), K2PanelsALitIconHasItsPanel),
        (nameof(K2PanelsAKeyWithoutItsOrbitSaysWhy), K2PanelsAKeyWithoutItsOrbitSaysWhy), (nameof(K2PanelsTheCycleSaysThatItIsOff), K2PanelsTheCycleSaysThatItIsOff), (nameof(K2PanelsTheEditorSaysASentence), K2PanelsTheEditorSaysASentence), (nameof(K2PanelsTheLineOfAWaitEnds), K2PanelsTheLineOfAWaitEnds),
    };

    // At a display scale of 1.25, as a headless frame has them: the dock's token width, and the two rails with the frame's margin.
    private const int K2PanelsDock = 230, K2PanelsRails = 77;

    // One window's row of parts, as ChromeFrame.Build lays it out: a panel of `Width` 0 is not on the screen.
    private static (int Left, int Right, int Pane, int Centre) K2PanelsRow(FrameModel model, int width, FrameFit.SidePanel? left, FrameFit.SidePanel? right)
    {
        int room = FrameFit.SideRoom(width, K2PanelsRails, left, right);
        (int l, int r, int pane) = FrameFit.SidePanels(room, left, right, least => model.Centre.Least(least, model.PairLeast, FrameFit.Divider), model.Asked);
        return (l, r, pane, FrameFit.SideRoom(width, K2PanelsRails, l == 0 ? null : left, r == 0 ? null : right) - l - r);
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
        Equal(K2PanelsRule(1280), 103, "the width that O-2 gives, rounded up");
        foreach ((string name, FrameModel model) in K2PanelsLayouts())
        {
            var drawn = K2PanelsRow(model, 1280, null, K2PanelsOpened(true));
            Check(drawn.Right == 300, $"{name}: the drawing's panel is {drawn.Right} wide"); Check(drawn.Centre >= model.Centre.Least(drawn.Pane, model.PairLeast, FrameFit.Divider), $"{name}: the frame is wider than its window");
            // At the left it is the same rule.
            Equal(K2PanelsRow(model, 1280, K2PanelsOpened(true), null).Left, 300);
            // A panel of words and fields opens by O-2. Where even the least width and the edge do not fit, the rail alone stands.
            for (int width = 700; width <= 2000; width += 20)
            {
                int rule = K2PanelsRule(width), least = model.Centre.Least(FrameFit.FreePaneMinWidth, model.PairLeast, FrameFit.Divider); var words = K2PanelsOpened(false, 0, width);
                var row = K2PanelsRow(model, width, words, words); int before = width - K2PanelsRails - 2 * rule;
                Check(row.Centre >= Math.Min(before, least) && (row.Pane == FrameFit.FreePaneMinWidth || width - K2PanelsRails < least), $"{name} at {width}: the edges take the views' least room: {row}");
                if (before - 2 * FrameFit.Divider >= least) Equal((row.Left, row.Right), (rule, rule), $"{name} at {width}");
                else Check((row.Left == 0 || row.Left >= words.Least) && (row.Right == 0 || row.Right >= words.Least), $"{name} at {width}: {row}");
            }
        }
        Check(FrameFit.SidePanelOf(368, 368, true, 0).Wants > 460, "a drawing does not grow with the display's scale");
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        K2P4InOrder(frame, "the frame has another rule than this test", "FrameFit.SideRoom(size.X, rails, left, right)", "FrameFit.SidePanels(room, left, right, CentreLeast, Model.Asked)", "Model.Centre.Least(pane, Model.PairLeast, FrameFit.Divider)",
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
        K2P4InOrder(frame, "the edge", "if (wanted is not { Least: var least }) return;", "new DockGrip(", "dockWidths[open.Id] = "); K2P4InOrder(grip, "the press and the drag", "CursorShape.Hsize", "ButtonIndex: MouseButton.Left", "InputEventMouseMotion");
        Check(!Read("app/Chrome/Model/Frame.cs").Contains("dockWidths", StringComparison.Ordinal), "the stored form of a layout is another");
    }

    // F13 of run 1: so does the edge of every other side panel, and the width stays that panel's.
    private static void K2PanelsEveryPanelIsDragged()
    {
        foreach ((string name, FrameModel model) in K2PanelsLayouts())
        {
            var wide = K2PanelsRow(model, 1280, null, K2PanelsOpened(false, 200)); Check(wide.Right is > 103 and <= 200, $"{name}: a drag gives {wide.Right}");
            Equal(K2PanelsRow(model, 1280, null, K2PanelsOpened(false, 40)).Right, 103, name + ": a panel is dragged narrower than O-2 opens it");
            var all = K2PanelsRow(model, 1280, K2PanelsOpened(false, 5000), K2PanelsOpened(false, 5000));
            Check(all.Centre >= model.Centre.Least(FrameFit.FreePaneMinWidth, model.PairLeast, FrameFit.Divider), $"{name}: a panel of words is dragged over the views: {all}");
            // Beside a drawing, what the words were dragged out goes before the drawing's own width.
            Equal(K2PanelsRow(model, 1280, K2PanelsOpened(false, 5000), K2PanelsOpened(true)).Right, 300, name);
        }
        // In a large window a panel is dragged in to its contents' least width, and no further.
        var large = FrameFit.SidePanelOf(230, 230, false, 20); Equal((large.Wants, large.Least), (115, 115));
    }

    // Too small for all: first what the drawing was dragged out, then the panes beside the views, the other side, and the drawing last.
    private static void K2PanelsASmallWindowKeepsTheDrawing()
    {
        foreach ((string name, FrameModel model) in K2PanelsLayouts())
        {
            var both = K2PanelsRow(model, 1280, K2PanelsOpened(false), K2PanelsOpened(true)); Check((both.Left, both.Right) == (103, 300) && both.Pane >= FrameFit.FreePaneFloor, $"{name}: {both}");
            // Under 740 pixels the views, the two panes and the rails alone fill the window.
            for (int width = 740; width <= 2000; width += 20)
            {
                var row = K2PanelsRow(model, width, K2PanelsOpened(false, 0, width), K2PanelsOpened(true, 0, width));
                Check(row.Left >= 0 && row.Right >= 0 && row.Centre >= model.Centre.Least(row.Pane, model.PairLeast, FrameFit.Divider), $"{name} at {width}: the frame is wider than its window: {row}");
                bool fits = width - K2PanelsRails - FrameFit.Divider >= 300 + model.Centre.Least(FrameFit.FreePaneFloor, model.PairLeast, FrameFit.Divider);
                Equal(row.Right, fits ? 300 : 0, $"{name} at {width}: the drawing gives way first or is cut: {row}");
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
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"); K2P4InOrder(frame, "the light and the panel are one", "if (width == 0) return;", "string? shown = Model.Docks[side].Shown(folds);", "p.Id == shown", "dockTabs[open.Id].Tab.SetPressedNoSignal(true);");
        // The pose tree is asked for by hand, so its panel opens.
        K2P4InOrder(Repo("renderer/shell/project/ShellAdapters.Views.cs"), "the pose tree's panel", "private void PoseTree(string? argument)", "library.OwnViewPoseTree(", "seat.Frame.Reveal(DockSide.Right, Panel);", "public void Attach(");
    }

    // Never: a key that does nothing and says nothing. The session's router has no key for these two rows, so the window has it.
    private static void K2PanelsAKeyWithoutItsOrbitSaysWhy()
    {
        foreach (string why in new[] { "there is no working orbit", SolveRail.JumbleOff })
            foreach (bool session in new[] { true, false })
                Check(SessionRows.ChromeTakes(Found.NextRow, why, session, false, "Ctrl+KeyI"), "Ctrl+I is silent: " + why);
        Check(SessionRows.ChromeTakes(OwnView.AgainRow, "no script ran", true, false, "F5"), "F5 is silent");
        Check(!SessionRows.ChromeTakes("operation.preview", RowWords.NotBuilt, true, false, "KeyP") && !SessionRows.ChromeTakes(Found.NextRow, "x", true, true, "Ctrl+KeyI"), "another key changed hands");
        Check(Regex.IsMatch(Repo("tools/looklab/data/design/keymap-d03.json"), "\"Ctrl\\+I\"[^}]*\"orbit\\.unfinished\\.next\""), "the row has another key");
        K2P4InOrder(Repo("renderer/shell/project/ShellAdapters.Find.cs"), "the row's reasons", "NextRow = Found.NextRow", "_find.Jumble ? SolveRail.JumbleOff : Orbit(argument, out _)", "\"there is no working orbit\"");
        // The line has the reason whole.
        Check(KeyNotice.Line("Ctrl+I", "Next unfinished piece", null, "Next unfinished piece: there is no working orbit").EndsWith("there is no working orbit", StringComparison.Ordinal), "the reason is cut");
    }

    // Never: a word of the cycle that changes nothing in the views.
    private static void K2PanelsTheCycleSaysThatItIsOff()
    {
        var layers = new FocusLayers(); Check(!layers.Leads, "nothing is focused");
        layers.AddPredicate("p", "P", Numeral.Of(3)); Check(!layers.Leads, "a predicate that is not focused leads"); layers.Focus("p"); Check(layers.Leads && !layers.Dimming, "a focused predicate does not lead");
        layers.Cycle(); Check(layers.Dimming, "the cycle dims nothing"); layers.AddPredicate("p", "P", Numeral.Of(3), applies: false); Check(!layers.Leads && !layers.Dimming, "a predicate that does not apply leads");
        string host = Read("app/Chrome/Ui/JumbleHost.cs"), keys = Read("app/Chrome/Ui/Gallery.cs");
        K2P4InOrder(host, "the key and the button", "cycles: Samples ? null : Cycle)", "if (Layered) Cycle(own[", "private void Cycle(FocusLayers layers) { if (Samples || layers.Leads) layers.Cycle(); else frame.Say(FilterRest.Off, true); }");
        K2P4InOrder(keys, "the button's words", "cycles != null && !Layers.Leads", "idle ? FilterRest.Off", "mode.Text = idle ||");
        Check(Repo("renderer/shell/project/ShellAdapters.Filters.cs").Contains("Jumbled ? FilterRest.Off :", StringComparison.Ordinal), "the row says something else than the key");
    }

    // Never: a job's number or a code in the editor's line; the Console keeps both.
    private static void K2PanelsTheEditorSaysASentence()
    {
        Equal(EditorWords.Ended("failed", "a script that waits for a click runs with Jumble off"), "the run ended: a script that waits for a click runs with Jumble off");
        Equal(EditorWords.Ended("void", "KN5:stale.revision_changed: the profile changed after the run started, so its result is void"), "the run ended: the profile changed after the run started, so its result is void");
        Equal(EditorWords.Ended("failed", "`tool.a.b` gave no word: EV1:input.module_not_checked: no version of `a` is active"), "the run ended: `tool.a.b` gave no word: no version of `a` is active", "a code inside");
        foreach (string end in new[] { "it reached a limit at line 10: one answer may hold 16 MiB. Ask for fewer fields, or take a part", "it failed at line 3: a script may not do this here" })
            Equal(EditorWords.Ended("failed", end), "the run ended: " + end);
        Equal(EditorWords.Ended("cancelled", null), "the run ended: you stopped it"); Equal(EditorWords.Ended("failed", "KN5:input.argument_form"), "the run ended: failed", "a code alone");
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs"); Check(!Regex.IsMatch(panel, @"Say\([^;]*(?:\bjob\b|\{code\})"), "the line has a job or a code");
        string shown = panel.Split("private void Shown(")[1].Split("\n    }\n")[0];
        K2P4InOrder(shown, "a result that became void", "Say(EditorWords.Ended(status, detail));", "GetString() == \"void\"", "D03.DocumentProblems.Ran(RunLines.Of(", "{code}: {detail}");
    }

    // Never: a line that says that a script waits when none does.
    private static void K2PanelsTheLineOfAWaitEnds()
    {
        var wait = new ClickWait(); Check(!wait.Over(false, 1), "no wait has begun");
        wait.Begins(2); Check(!wait.Over(false, 2) && !wait.Over(false, 2), "a wait that the views have not read is over"); Check(!wait.Over(true, 2) && !wait.Over(true, 2), "a wait is over while the script waits");
        Check(wait.Over(false, 2), "after Escape the line still says that the script waits"); Check(!wait.Over(false, 3) && !wait.Over(false, 2), "it is said twice");
        // The line says something else since: that stays.
        wait.Begins(4); wait.Over(true, 4); Check(!wait.Over(false, 5) && !wait.Over(false, 4), "another line is written over");
        // A second wait after the first.
        wait.Begins(6); Check(!wait.Over(false, 6), "the second wait has the end of the first"); wait.Over(true, 6); Check(wait.Over(false, 6), "the second wait never ends");
        string pump = Repo("renderer/shell/project/Editor/EditorPanel.cs").Split("private void Pump()")[1];
        K2P4InOrder(pump, "each frame", "_wait.Over(ShellAdapters.Views.Waits, _says)", "Say(EditorWords.WaitsNoMore)", "host.ProgramResult(", "Say(EditorWords.Waits);", "_wait.Begins(_says);");
        Check(Repo("renderer/shell/project/ShellAdapters.Views.cs").Contains("public bool Waits => _view.Asks != null;", StringComparison.Ordinal), "the views' own wait");
    }
}
