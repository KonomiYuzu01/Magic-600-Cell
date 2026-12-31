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
        (nameof(K2PanelsD125TableNotEstablishedHasNoteAndMark), K2PanelsD125TableNotEstablishedHasNoteAndMark),
        (nameof(K2PanelsD126LostReceiptDoesNotLockFilter), K2PanelsD126LostReceiptDoesNotLockFilter),
        (nameof(K2PanelsD128ApplyClearsReplaceQuestion), K2PanelsD128ApplyClearsReplaceQuestion),
        (nameof(K2PanelsD129FailedContextAndCountAgainRetry), K2PanelsD129FailedContextAndCountAgainRetry),
        (nameof(K2PanelsD130HiddenHistoryDockQuestionRowAndPosition), K2PanelsD130HiddenHistoryDockQuestionRowAndPosition),
        (nameof(K2PanelsD155DoubleClickIntoEmptyPhaseLeavesNoQuestion), K2PanelsD155DoubleClickIntoEmptyPhaseLeavesNoQuestion),
        (nameof(K2PanelsX1LayoutTrackerNamesPaneChanges), K2PanelsX1LayoutTrackerNamesPaneChanges),
        (nameof(K2PanelsX2TipSubwindowPointerAndTallClamp), K2PanelsX2TipSubwindowPointerAndTallClamp),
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

    private static int K2PanelsRule(int width, int height = 720) => FrameFit.SideDockWidth(K2PanelsDock, width, height, .16);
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
        Equal(K2PanelsRule(1280), 103, "the width that the window gives, rounded up");
        foreach ((string name, FrameModel model) in K2PanelsLayouts())
        {
            var drawn = K2PanelsRow(model, 1280, null, K2PanelsOpened(true));
            Check(drawn.Right == 300, $"{name}: the drawing's panel is {drawn.Right} wide"); Check(drawn.Centre >= model.Centre.Least(drawn.Pane, model.PairLeast, FrameFit.Divider), $"{name}: the frame is wider than its window");
            // At the left it is the same rule.
            Equal(K2PanelsRow(model, 1280, K2PanelsOpened(true), null).Left, 300);
            // A panel of words and fields has the window's share. Where even the least width and the edge do not fit, the rail alone stands.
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
            "FrameFit.SidePanelOf(rule, token, open.Draws || Folds(side), ", "private HBoxContainer SideRail(DockSide side)", "private void SideDock(HBoxContainer row, DockSide side, DockPanel? open, FrameFit.SidePanel? wanted, int width, int most)");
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
        K2P4InOrder(frame, "the edge", "wanted is not { Least: var least }) return;", "new DockGrip(", "KeepWidth(side, open, holder)"); K2P4InOrder(grip, "the press and the drag", "CursorShape.Hsize", "ButtonIndex: MouseButton.Left", "InputEventMouseMotion");
        Check(!Read("app/Chrome/Model/Frame.cs").Contains("SideSizes", StringComparison.Ordinal), "the stored form of a layout is another");
    }

    // F13 of run 1: so does the edge of every other side panel, and the width stays that panel's.
    private static void K2PanelsEveryPanelIsDragged()
    {
        foreach ((string name, FrameModel model) in K2PanelsLayouts())
        {
            var wide = K2PanelsRow(model, 1280, null, K2PanelsOpened(false, 200)); Check(wide.Right is > 103 and <= 200, $"{name}: a drag gives {wide.Right}");
            Equal(K2PanelsRow(model, 1280, null, K2PanelsOpened(false, 40)).Right, 103, name + ": a panel is dragged narrower than the window gives it");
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
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"); K2P4InOrder(frame, "the light and the panel are one", "if (width == 0 || open == null", "private PanelContainer SideBox(", "dockTabs[open.Id].Tab.SetPressedNoSignal(true);");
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
        // A key that a script bound to a filter: the name is gone, or no working orbit is set.
        foreach (string row in new[] { SolveFilterRows.Preset, SolveFilterRows.Load })
            Check(SessionRows.ChromeTakes(row, "No focus layer has this name", true, false, "Ctrl+F8"), "a filter's own key is silent: " + row);
        Check(SessionRows.ChromeTakes(EdgeSigns.Row, EdgeSigns.NoMark, true, false, "Ctrl+KeyM"), "Ctrl+M is silent");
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

    // D-125: a table with a not-established row names it in its legend notes and draws a non-colour bar beside the row.
    private static void K2PanelsD125TableNotEstablishedHasNoteAndMark()
    {
        OwnView withHollow = K2V1View(K2V1Answer(Array.Empty<string>(), "table", cells: """[0,"admissible",["r0","1"]],[1,"blocked",["r1","2"]]"""));
        Check(withHollow.Drawing!.Notes.Any(n => n.Contains("not established", StringComparison.Ordinal)), "table with not-established row has no legend note");
        OwnView allGood = K2V1View(K2V1Answer(Array.Empty<string>(), "table", cells: """[0,"admissible",["r0","1"]]"""));
        Check(!allGood.Drawing!.Notes.Any(n => n.Contains("not established", StringComparison.Ordinal)), "table without not-established row shows the note");
        // ShellOwnView requires Godot; verify the non-colour mark in Rows.
        string rows = K2P4Body(Repo("renderer/shell/project/D02/ShellOwnView.cs"), "private void Rows(OwnDrawing table, TokenSet t, Font font, int size)");
        Check(rows.Contains("DrawLine(", StringComparison.Ordinal) && rows.Contains(".Hollow", StringComparison.Ordinal), "ShellOwnView draws not-established table rows only dimmed");
    }

    // D-126: a lost receipt does not keep Apply off forever or lock the filter panel indefinitely.
    private static void K2PanelsD126LostReceiptDoesNotLockFilter()
    {
        // Case 1: preview receipt never arrives, but m6h_filters advances with the fresh count.
        var host = new K2P5Host(); var panel = new SolveFilter(); panel.Follow(host, 2);
        panel.Choose(30); panel.Choose(34);
        host.Answers = _ => K2P5Answered("preview, sent"); panel.CountConditions(host);
        Check(panel.Busy && panel.Applicable == null, "count did not start");
        host.Goes("counted"); panel.Follow(host, 2);
        Check(!panel.Busy && panel.Applicable != null, "lost preview receipt kept Apply off after fresh count arrived");
        // Case 2: apply receipt never arrives and nothing completes it: wait is bounded.
        string shown = panel.Applicable!; host.Answers = _ => K2P5Answered("apply, sent");
        panel.Apply(host, shown); Check(panel.Busy, "apply did not start");
        for (int i = 0; i < 650; i++) { host.Now += 16; panel.Follow(host, 2); }
        Check(!panel.Busy && panel.Problem != null, "lost apply receipt locked the filter panel forever");
    }

    // D-128: applying a filter (or an external change to the applied filter) closes any open replace question.
    private static void K2PanelsD128ApplyClearsReplaceQuestion()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Counted();
        host.State["applied"] = K2P5Real("saved")["applied"]!.DeepClone(); host.Number++; panel.Follow(host, 2);
        string shown = panel.Applicable!;
        host.Answers = _ => K2P5Answered("name is taken");
        panel.Save(host, "near three");
        Equal(panel.Replaces, "near three", "replace question did not open");
        host.Answers = _ => K2P5Answered("apply, sent");
        panel.Apply(host, shown);
        Equal(panel.Replaces, null, "replace question stayed open after Apply");
        int sent = host.Sent.Count;
        panel.Replace(host, true);
        Equal(host.Sent.Count, sent, "stale replace question sent a save after Apply");
        // External change to the applied filter also drops a standing replace question.
        (host, panel) = K2P5Applied("saved"); host.Answers = _ => K2P5Answered("name is taken");
        panel.Save(host, "near three"); Equal(panel.Replaces, "near three");
        host.Goes("nothing"); panel.Follow(host, 2);
        Equal(panel.Replaces, null, "replace question stayed open after applied filter went away");
    }

    // D-129: a failed filter_context is retried and Told() stays honest; Count again is offered after a failed Apply.
    private static void K2PanelsD129FailedContextAndCountAgainRetry()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Counted();
        // Failed filter_context: Select must not mark piece as told and must retry once the host recovers.
        var failing = new K2PanelsContextHost(host) { Fails = "host busy" };
        panel.Select(failing, 5);
        Check(!panel.Told(5), "Told(5) returned true after failed filter_context");
        Check(panel.Problem != null, "failed filter_context left no problem");
        failing.Fails = null;
        for (int i = 0; i < 8 && !panel.Told(5); i++) panel.Select(failing, 5);
        Check(panel.Told(5) && failing.Told.Contains("""{"selected_piece":5}"""), "failed filter_context was never retried");
        // Failed Apply (stale) still offers Count again so the solver can recount.
        host.Answers = _ => K2P5Answered("apply, stale", "apply, stale, ended");
        panel.Apply(host, panel.Applicable!);
        Check(panel.Repeats, "Count again was hidden after a failed Apply");
    }

    private sealed class K2PanelsContextHost(K2P5Host inner) : IFilterHost
    {
        public string? Fails;
        public List<string> Told => inner.Told;
        public bool Serial(out ulong serial) => inner.Serial(out serial);
        public string Opening => inner.Opening;
        public long Now => inner.Now;
        public long Press { get; set; }
        public string? Filters() => inner.Filters();
        public (string? Answer, string? Why) Prepare(string request) => inner.Prepare(request);
        public (string? Answer, string? Why) Members(string request) => inner.Members(request);
        public (ulong? Revision, string? Why) Mask(string request, byte[] mask) => inner.Mask(request, mask);
        public (string? Answer, string? Why) Context(string request) => Fails != null ? (null, Fails) : inner.Context(request);
        public SentCall Send(string row, string args, string expect) => inner.Send(row, args, expect);
    }

    // D-130: when History dock is hidden, a question is not marked Drawn, typed rows are not blocked as "being read",
    // and stale entries are not reported as current.
    private static void K2PanelsD130HiddenHistoryDockQuestionRowAndPosition()
    {
        (SolveHistory history, K2HistHost host) = K2HistOpen(SolveHistory.PageSize, K2HistLived);
        history.Press("session.rollback", "history:0", host);
        Check(history.Asked is { Drawn: false }, "question started already drawn");
        // Stepping while waits=true (e.g. dock hidden) must NOT mark the question as Drawn/seen.
        history.Watch(false);
        history.Step(host, waits: true);
        Check(history.Asked is { Drawn: false }, "question was marked Drawn while dock was hidden (waits=true)");
        K2HistNotSent(history.Press("session.rollback", history.Asked!.Argument, host), SolveHistory.NotAsked, "unseen question was accepted");
        // Hidden dock with stale list: Opens() is true and Why() does not refuse with "the history is being read again".
        history.Take(K2HistReceipt("lived first"));
        Check(history.Opens("session.rollback", "history:55") && history.Why("session.rollback", "history:55") == null, "hidden dock refused typed row as being read");
        string? heldWhy = "unset";
        history.Hold("session.rollback", "history:55", why => heldWhy = why);
        history.Watch(true); history.Step(host, waits: false);
        Equal(heldWhy, null, "held row did not run once History opened and read");
        // Closing dock while a row is held reports Shut; another solve reports OtherSession.
        history.Take(K2HistReceipt("lived first")); history.Watch(false);
        string? closedWhy = "unset"; history.Hold("session.rollback", "history:55", why => closedWhy = why);
        history.Step(host, waits: true); Equal(closedWhy, SolveHistory.Shut, "closing dock did not end held row");
        // Source check for DescribeEntry guarding Stands (requires Godot adapter wiring).
        string adapter = Repo("renderer/shell/project/ShellAdapters.History.cs");
        string describe = K2P4Body(adapter, "private (int? Step, int Total) DescribeEntry(long entry)");
        Check(describe.Contains("Stands: true", StringComparison.Ordinal), "DescribeEntry reads stale Moves.Shown without checking Stands");
    }

    // D-155: double-clicking Copy into an empty phase opens the copy once and leaves no replace question.
    private static void K2PanelsD155DoubleClickIntoEmptyPhaseLeavesNoQuestion()
    {
        K2MwSession at = K2MwCopy();
        // Immediately (within Deliberate ms) a second Copy press of the same untouched macro into the same phase arrives.
        at.Solve.Now += 150;
        MacroPress second = at.Macros.Press(MacroBlocks.CopyRow, "macro:2:cycle");
        Check(second.Row == null && at.Macros.Blocks.Asked == null, "double click into empty phase left a replace question: " + at.Macros.Blocks.Asked?.Text);
        // After Deliberate ms, clicking Copy again asks to replace as usual.
        at.Solve.Now += SolveMacros.Deliberate;
        at.Macros.Press(MacroBlocks.CopyRow, "macro:2:cycle");
        Check(at.Macros.Blocks.Asked != null, "Copy after Deliberate ms did not ask before replacing");
    }

    // X-1: LayoutTracker names what changed (pane/dock and action) instead of repeating "Arrange panes".
    private static void K2PanelsX1LayoutTrackerNamesPaneChanges()
    {
        var model = new FrameModel();
        model.AddDockPanel(DockSide.Right, "history"); model.AddDockPanel(DockSide.Right, "inspector");
        var layout = new LayoutHistory();
        string labels = "off";
        var titles = new Dictionary<string, string> { ["history"] = "History", ["inspector"] = "Inspector", ["editor"] = "Editor", ["strip"] = "Steps" };
        var tracker = new LayoutTracker(id => id, () => { }, layout, id => titles.GetValueOrDefault(id, id));
        tracker.Track(() => new[] { "look", "solve", model.Store(), labels, "keys", LayoutTracker.MaximisedPart(model) },
            parts => { LayoutTracker.ApplyPanes(model, parts); labels = parts[3]; });
        model.ShowDock(DockSide.Right, "history"); tracker.Record();
        model.ShowDock(DockSide.Right, "inspector"); tracker.Record();
        model.ShowDock(DockSide.Right, null); tracker.Record();
        model.Drop("editor", FrameModel.Pair, DropZone.Right); tracker.Record();
        model.Resize(model.Centre, .7); tracker.Record();
        model.MoveToEdge("editor", DropZone.Top); tracker.Record();
        model.Drop("strip", "editor", DropZone.Tab); tracker.Record();
        model.Activate("editor"); tracker.Record();
        model.Close("editor"); tracker.Record();
        model.SetFocusMode(true); tracker.Record();
        labels = "on"; tracker.Record();
        model.SetPairArrangement("stacked", .5); tracker.Record();
        model.SetPairArrangement("stacked", .4); tracker.Record();
        string[] names = layout.Steps.Skip(1).Select(s => s.Name).ToArray();
        Sequence(names, new[] { "Open History", "Open Inspector", "Close Inspector", "Open Editor", "Resize Editor", "Move Editor", "Open Steps", "Show Editor", "Close Editor", "Focus: on", "Labels: on", "Views stacked", "Resize views" },
            "unexpected pane step names: " + string.Join(" | ", names));
        Equal(tracker.Execute("layout.undo", null), null, "undo after named pane steps");
        Equal(model.PairRatio, .5, "undo did not restore ratio");
    }

    // X-2: a menu tooltip whose text changes uses the subwindow's pointer, and a tooltip taller than every side stays inside the window.
    private static void K2PanelsX2TipSubwindowPointerAndTallClamp()
    {
        var win = new TipRect(0, 0, 1280, 720);
        // Wide control in the middle: Below has larger strip area (1280x346) than Right (274x720), yet Right holds far more of a 200x800 tooltip.
        var midControl = new TipRect(100, 340, 900, 28);
        TipLayout tall = TipPlace.Place(midControl, new TipSize(200, 800), win, new TipPoint(540, 354));
        Check(tall.Box.Inside(win) && !tall.Box.Overlaps(midControl) && !tall.Fits, $"tall tooltip misplaced: {tall}");
        Check(tall.Box.Height >= 700, $"tall tooltip got short side ({tall.Side}, height {tall.Box.Height}) instead of taller side");
        // Pure helpers for subwindow pointer translation, line fitting, and window clamping.
        Equal(TipPlace.SubwindowPointer(new TipPoint(30, 12), new TipPoint(720, 351), new TipPoint(200, 100)), new TipPoint(550, 263), "subwindow pointer translation");
        Equal(TipPlace.FitLines(100, 12, 18, 2), 4, "FitLines");
        Equal(TipPlace.FitLines(10, 12, 18, 2), 1, "FitLines floor");
        TipRect clamped = TipPlace.SeatInWindow(new TipRect(1100, 600, 200, 400), new TipSize(200, 800), win);
        Check(clamped.Inside(win) && clamped.Height <= win.Height, $"SeatInWindow left window: {clamped}");
        // TipWatch requires Godot for live window calls; verify subwindow pointer forwarding and height clamping in source
        // (and run headless k2-numbers for live engine verification).
        string watch = Read("app/Chrome/Ui/TipWatch.cs");
        Check(!watch.Contains("Apply(tip, targetHovered, pointer);", StringComparison.Ordinal), "TipWatch.Follow still passes stale root pointer to Apply");
        Check(watch.Contains("MaxLinesVisible", StringComparison.Ordinal) && watch.Contains("TipPlace.SubwindowPointer(", StringComparison.Ordinal) && watch.Contains("TipPlace.SeatInWindow(", StringComparison.Ordinal), "TipWatch does not use TipPlace subwindow/clamp helpers");
    }
}
