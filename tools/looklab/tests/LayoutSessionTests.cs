using System;
using System.Collections.Generic;
using System.Linq;
using System.IO.Compression;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> HandTests() => new (string, Action)[]
    {
        (nameof(HandOneGesture), HandOneGesture),
        (nameof(HandStaysBesideAStepThatIsUndone), HandStaysBesideAStepThatIsUndone),
        (nameof(HandNamesTheInputThatChangedIt), HandNamesTheInputThatChangedIt),
        (nameof(HandSkipsWindowChanges), HandSkipsWindowChanges),
        (nameof(HandTurnThenSwitch), HandTurnThenSwitch),
        (nameof(HandMissingParts), HandMissingParts),
        (nameof(HandBothTargets), HandBothTargets),
        (nameof(HandMixedRoll), HandMixedRoll),
        (nameof(HandRestartsAfterPrepared), HandRestartsAfterPrepared),
        (nameof(HandLeavesTheLookToTheCustomisation), HandLeavesTheLookToTheCustomisation),
        (nameof(HandPersonalSettings), HandPersonalSettings),
        (nameof(HandUnavailableTheme), HandUnavailableTheme),
        (nameof(HandRefusedAndSwitched), HandRefusedAndSwitched),
        (nameof(HandWithoutSolve), HandWithoutSolve),
        (nameof(HandTellsAStepFromAnOpening), HandTellsAStepFromAnOpening),
        (nameof(HandAnOldSolveBringsNoTheme), HandAnOldSolveBringsNoTheme),
        (nameof(HandTheThemeOutlivesTheSolve), HandTheThemeOutlivesTheSolve),
        (nameof(HandAThemeStepKeepsItsUndo), HandAThemeStepKeepsItsUndo),
        (nameof(HandAScriptsLayoutIsThereAgain), HandAScriptsLayoutIsThereAgain),
        (nameof(HandTheNewerOfScriptAndHandStands), HandTheNewerOfScriptAndHandStands),
        (nameof(HandAScriptsLayoutSetAside), HandAScriptsLayoutSetAside),
        (nameof(HandAScriptsLayoutAfterAStepOfTheWindow), HandAScriptsLayoutAfterAStepOfTheWindow),
        (nameof(HandTheStepsStandAsTheSheetSays), HandTheStepsStandAsTheSheetSays),
        (nameof(HandAnOlderRecordLeavesTheHandStanding), HandAnOlderRecordLeavesTheHandStanding),
        (nameof(HandTheLastOneStandsWhateverItSays), HandTheLastOneStandsWhateverItSays),
        (nameof(HandAnUndoBringsWhatStoodBeforeTheStep), HandAnUndoBringsWhatStoodBeforeTheStep),
        (nameof(HandAScriptAfterPutBack), HandAScriptAfterPutBack),
        (nameof(HandTheProgramStopsBeforeTheRecord), HandTheProgramStopsBeforeTheRecord),
        (nameof(HandAChangeThatWaitsForTheFile), HandAChangeThatWaitsForTheFile),
        (nameof(HandAnUndoAloneStandsTheSteps), HandAnUndoAloneStandsTheSteps),
        (nameof(HandTheStepsOfSolveComeWithEachStart), HandTheStepsOfSolveComeWithEachStart),
        (nameof(HandANewSolveStandsAtTheLayoutsOwn), HandANewSolveStandsAtTheLayoutsOwn),
        (nameof(HandAResumedSolveStandsAsItWasLeft), HandAResumedSolveStandsAsItWasLeft),
        (nameof(HandAPracticeCopyStandsAtTheLayoutsOwn), HandAPracticeCopyStandsAtTheLayoutsOwn),
        (nameof(HandTheRecordStaysSmall), HandTheRecordStaysSmall),
        (nameof(HandARestartChangesNothing), HandARestartChangesNothing),
        (nameof(HandARestartIsNotNoticed), HandARestartIsNotNoticed),
    };

    private static K2C1Window HandWindow(K2C1Host host, Func<bool>? busy = null, Func<bool>? drag = null, bool solve = true, bool safe = false, Action<Appearance>? now = null, TestFolder? settings = null, bool steps = false)
    {
        var w = new K2C1Window(host, safe);
        if (steps) w.WithSteps();
        if (settings != null) SettingsWorn(w, settings);
        if (now != null) w.Tune(now);
        // The engine's window of 100 places on the history (layer.rs, hand_layouts).
        JsonElement? Page()
        {
            int redo = Math.Min(host.Steps.Count - 1 - host.At, 99 - Math.Min(host.At, 50)), at = Math.Min(host.At, 99 - redo);
            return JsonSerializer.SerializeToElement(new { at, now = host.Now, steps = Enumerable.Range(host.At - at + 1, at + redo).Select(i => host.Hand.GetValueOrDefault(i)).ToArray() });
        }
        w.Overlay.BindLayouts(() => solve && !host.Copy, Page, busy ?? (() => false), drag ?? (() => false), id => id != "gone");
        w.Overlay.LayoutInput(UserEvent.Click("layout"));
        return w;
    }

    // ----- a layout that a script arranged, at the next start (the full window test of 31 December 2026) -----

    // What a script's run makes of the file: the two views of one layout, as rust/c600-overlay/src/plan.rs writes them. A layout
    // that is then as it was shipped leaves the file.
    private static K2C1Custom HandViews(string direction, double ratio, string layout = "script")
    {
        WorkspaceSet shipped = K2C1Product().Layouts; var arrangement = (JsonObject)JsonNode.Parse(shipped.Stored[layout])!;
        arrangement["pair"] = new JsonObject { ["arrangement"] = direction, ["ratio"] = ratio };
        return new K2C1Custom('v') { Shown = layout, Layouts = K2C1Same(arrangement.ToJsonString(), shipped.Stored[layout]) ? new() : new() { [layout] = (shipped.Names[layout], arrangement.ToJsonString()) } };
    }

    private static (string Layout, string Views, double Ratio, bool Rearranged) HandShows(K2C1Window w) => (w.Layout, w.Model.PairArrangement, w.Model.PairRatio, w.Rearranged);
    // The program is closed and started again on the same session and the same files.
    private static K2C1Window HandNext(K2C1Host host, bool safe = false) { host.Safe = safe; var w = HandWindow(host.Reopened(), safe: safe, steps: true); w.Frame(); w.Frame(); return w; }
    private static void HandRuns(K2C1Window w, K2C1Custom asked) { Check(w.Script(asked).StartsWith("studio: a layout is prepared", StringComparison.Ordinal), w.Notice); w.Apply(); w.Frame(); w.Frame(); }
    private static K2C1Window HandInScript(K2C1Host host) { var w = HandWindow(host, steps: true); w.Pick("script"); w.Panes(_ => { }); return w; }

    // Never: what a script arranged, and the solver applied, is gone at the next start, since they had picked the layout by hand before.
    private static void HandAScriptsLayoutIsThereAgain()
    {
        foreach (var (direction, ratio) in new[] { ("stacked", .6), ("side", .7) })
        {
            var host = new K2C1Host(); var w = HandInScript(host); var theirs = ("script", "side", .5, false); var own = ("script", direction, ratio, false);
            Equal((HandShows(w), host.Now != null), (theirs, true)); HandRuns(w, HandViews(direction, ratio)); Equal(HandShows(w), own, "after Apply");
            int stored = w.Called("work.layout.set"); w = HandNext(host); Equal(HandShows(w), own, "the next start"); Equal(w.Called("work.layout.set"), stored, "the start writes");
            w = HandNext(host); Equal(HandShows(w), own, "the start after it"); Equal(w.Said.Count, 0, w.Notice);
            // The step goes back and forth, in the sitting after it too.
            w.Press(K2C1Undo); w.Frame(); Equal(HandShows(w), theirs, "the undo"); w = HandNext(host); Equal(HandShows(w), theirs, "the start after the undo");
            w.Press(K2C1Redo); w.Frame(); Equal(HandShows(w), own, "the redo"); w = HandNext(host); Equal(HandShows(w), own, "the start after the redo");
        }
        // In the sitting of the run itself.
        var at = new K2C1Host(); var sat = HandInScript(at); HandRuns(sat, HandViews("stacked", .6)); sat.Press(K2C1Undo); sat.Frame(); Equal(HandShows(sat), ("script", "side", .5, false)); Equal(HandShows(HandNext(at)), ("script", "side", .5, false));
        // Another solve, which was left before the script ran, opens as the customisations say now.
        var other = new K2C1Host(); HandInScript(other); other.File = HandViews("stacked", .6); Equal(HandShows(HandNext(other)), ("script", "stacked", .6, false), "another solve");
    }

    // The one that came last is there: the script's layout over an older hand, and a newer hand over the script's.
    private static void HandTheNewerOfScriptAndHandStands()
    {
        var host = new K2C1Host(); var w = HandInScript(host); w.Arrange(.7); w.Panes(m => m.ToggleDock(DockSide.Right, "history"));
        HandRuns(w, HandViews("stacked", .6)); Equal(HandShows(w), ("script", "stacked", .6, false)); w = HandNext(host); Equal((HandShows(w), w.Model.Docks[DockSide.Right].Open), (("script", "stacked", .6, false), null), "an older hand");
        w.Panes(m => m.SetPairArrangement("stacked", .35)); w = HandNext(host); Equal(HandShows(w), ("script", "stacked", .35, true), "a newer hand");
        w.Panes(m => m.SetPairArrangement("side", .5)); w = HandNext(host); Equal(HandShows(w), ("script", "side", .5, true), "a newer hand that stands the views as the program ships them");
        // The next run over that hand, and one that stands the views as they were shipped: the layout leaves the file, and the hand before it is older.
        HandRuns(w, HandViews("stacked", .65)); w = HandNext(host); Equal(HandShows(w), ("script", "stacked", .65, false), "a second run"); w.Panes(m => m.SetPairArrangement("stacked", .4));
        HandRuns(w, HandViews("side", .5)); Equal(HandShows(w), ("script", "side", .5, false)); w = HandNext(host); Equal(HandShows(w), ("script", "side", .5, false), "side by side by script");
        // A script that says nothing of the panes leaves them to the hand.
        w.Panes(m => m.SetPairArrangement("stacked", .3)); HandRuns(w, K2C1Dense with { Shown = "script" }); w = HandNext(host); Equal((HandShows(w), w.Look.Density), (("script", "stacked", .3, true), "comfortable"), "a script of the density");
    }

    // Without the customisations the layout is the program's, and what the solver arranged over the script's stays theirs.
    private static void HandAScriptsLayoutSetAside()
    {
        var host = new K2C1Host(); var w = HandInScript(host); HandRuns(w, HandViews("stacked", .6)); var shipped = ("script", "side", .5, false); var own = ("script", "stacked", .6, false);
        w = HandNext(host, safe: true); Equal(HandShows(w), shipped, "safe mode"); w = HandNext(host); Equal(HandShows(w), own, "the start after safe mode");
        // The same after the solver has picked the layout again under the script's arrangement.
        w.Pick("solve"); w.Panes(_ => { }); w.Pick("script"); w.Panes(_ => { }); w = HandNext(host, safe: true); Equal(HandShows(w), shipped, "safe mode, picked again"); w.Pick("solve"); w.Panes(_ => { }); w.Pick("script"); w.Panes(_ => { });
        w = HandNext(host); Equal(HandShows(w), own, "after a hand in safe mode");
        w.Panes(m => m.SetPairArrangement("stacked", .35)); w = HandNext(host, safe: true); Equal(HandShows(w), ("script", "stacked", .35, true), "the hand over it, in safe mode"); w = HandNext(host); Equal(HandShows(w), ("script", "stacked", .35, true));
        // Put back in the list of own changes: that is a step, whose undo brings the script's layout again.
        host = new K2C1Host(); w = HandInScript(host); HandRuns(w, HandViews("stacked", .6)); w.Back("layouts.script"); w.Frame(); Equal(HandShows(w), shipped, "put back: " + w.Notice); w = HandNext(host); Equal(HandShows(w), shipped, "the start after it was put back");
        // The file is damaged and set aside.
        host = new K2C1Host(); w = HandInScript(host); HandRuns(w, HandViews("stacked", .6)); host.File = new K2C1Custom('0'); host.Line = "overlay.json is damaged"; w = HandNext(host); Equal(HandShows(w), shipped, "a file that was set aside");
    }

    // The solve keeps a step of the window's, and no arrangement by hand after it.
    private static void HandAScriptsLayoutAfterAStepOfTheWindow()
    {
        var host = new K2C1Host(); var w = HandInScript(host); w.RunLook(a => a.SetDensity("comfortable")); w.Frame(); host.Record = host.Hand[1]; Equal(host.Now, null);
        HandRuns(w, HandViews("stacked", .6)); w = HandNext(host); Equal((host.At, HandShows(w)), (2, ("script", "stacked", .6, false)), "the next start");
        w.Press(K2C1Undo); w.Frame(); Equal((host.At, HandShows(w)), (1, ("script", "side", .5, false)), "its undo");
        // A program before this one leaves no record there at all: what the log's own steps say stands.
        host.Record = null; w = HandNext(host); Equal((host.At, HandShows(w), w.Look.Density), (1, ("script", "side", .5, false), "comfortable"), "no record");
    }

    // Never: the sheet says that a pane closes which stays, or the next start or an undo takes the steps away that stood there. Closed by
    // hand they stay closed.
    private static void HandTheStepsStandAsTheSheetSays()
    {
        string Tree(K2C1Window w) => K2EditorTree(w.Model.Centre); const string with = "((pair | steps) | editor)", without = "(pair | editor)";
        var host = new K2C1Host(); var w = HandInScript(host); Equal(Tree(w), with);
        w.Script(HandViews("stacked", .6)); string value = w.Previews!.Current!.Value; Sequence(w.Previews.Closes(value), Array.Empty<string>(), "the sheet closes"); Sequence(w.Previews.Opens(value), Array.Empty<string>(), "the sheet opens");
        Check(w.Previews.Boxes(value).Any(box => box.Panes.Contains(SolvingSteps.Pane)), "the picture of the sheet has no steps"); w.Apply(); w.Frame(); Equal(Tree(w), with, "after Apply");
        w = HandNext(host); Equal(Tree(w), with, "the next start"); w.Press(K2C1Undo); w.Frame(); Equal(Tree(w), with, "the undo"); w.Press(K2C1Redo); w.Frame(); Equal(Tree(w), with, "the redo");
        // Closed by the solver, after the script and before it.
        w.Panes(m => m.Close(SolvingSteps.Pane)); Equal(Tree(w), without); w = HandNext(host); Equal((Tree(w), HandShows(w)), (without, ("script", "stacked", .6, true)), "closed by hand, at the next start");
        w.Script(HandViews("side", .7)); value = w.Previews!.Current!.Value; Sequence(w.Previews.Opens(value), new[] { SolvingSteps.Pane }, "the sheet says nothing of the steps that come back"); w.Apply(); w.Frame(); Equal(Tree(w), with, "a layout with other panes of its own has its steps"); Equal(Tree(HandNext(host)), with);
        // Opened again by hand.
        w = HandNext(host); w.Panes(m => m.Close(SolvingSteps.Pane)); w.Panes(m => m.Drop(SolvingSteps.Pane, FrameModel.Pair, DropZone.Right)); Equal(Tree(HandNext(host)), with, "opened again");
        // With no script at all: the solver picked Script, closed nothing and moved nothing (the window test, D2 and D4). The next start, and the
        // one after it, have the steps there and call nothing rearranged. Closed by hand, they are closed then too.
        host = new K2C1Host(); HandInScript(host); w = HandNext(host); Equal((Tree(w), HandShows(w)), (with, ("script", "side", .5, false)), "picked alone"); w = HandNext(host); Equal((Tree(w), HandShows(w)), (with, ("script", "side", .5, false)), "picked alone, a second time");
        w.Panes(m => m.Close(SolvingSteps.Pane)); w = HandNext(host); Equal((Tree(w), HandShows(w)), (without, ("script", "side", .5, true)), "closed by hand, without a script"); w.ResetLayout("script"); w.Panes(_ => { }); Equal((Tree(HandNext(host)), w.Rearranged), (with, false), "after a reset");
        // A solve whose panes were arranged by hand alone has its steps again too, in each layout.
        host = new K2C1Host(); w = HandWindow(host, steps: true); w.Arrange(.7); w.Frame(); w = HandNext(host); Equal((Tree(w), HandShows(w)), ("(pair | steps)", ("solve", "side", .7, true)), "a hand alone");
        // A layout that has the map of the orbits in their place has none, and the sheet says so.
        host = new K2C1Host(); w = HandInScript(host); w.Script(new K2C1Custom('u') { Shown = "finish-" }); value = w.Previews!.Current!.Value; Check(w.Previews.Closes(value).Contains(SolvingSteps.Pane), "the steps stay in Finish");
    }

    // ----- one record says what stands, and a start asks nothing else -----

    private static string HandUnpacked(string packed) { var bytes = new byte[65536]; Check(BrotliDecoder.TryDecompress(Convert.FromBase64String(packed), bytes, out int n), "what is kept cannot be read by the programs before this one"); return Encoding.UTF8.GetString(bytes, 0, n); }
    private static string HandPacked(string text) { var bytes = new byte[6141]; Check(BrotliEncoder.TryCompress(Encoding.UTF8.GetBytes(text), bytes, out int n, 5, 16), "too large"); return Convert.ToBase64String(bytes, 0, n); }
    // The record as a program before this one wrote it: what the customisations said of the look, and the old parts.
    private static void HandOlder(K2C1Host host)
    {
        string[] parts = HandUnpacked(host.Now![4..]).Split(LayoutTracker.Cut); Equal(parts.Length, 13, "the old parts");
        Check(parts[6] is "" or "maximised" && parts[12] is "" or "maximised", "a program before this one does not read the pair: " + parts[12]);
        parts[0] = string.Join("\n", parts[0].Split('\n').Where(line => line.StartsWith("density=", StringComparison.Ordinal) || line.StartsWith("theme=", StringComparison.Ordinal))); host.Record = "AAAA" + HandPacked(string.Join(LayoutTracker.Cut, parts));
    }
    private static void HandDrags(K2C1Window w, string direction, double ratio) => w.Panes(m => m.SetPairArrangement(direction, ratio));
    private static void HandOpens(K2C1Window w, string panel) => w.Panes(m => m.ToggleDock(DockSide.Right, panel));
    private static string? HandOpen(K2C1Window w) => w.Model.Docks[DockSide.Right].Open;

    // Never: the first start of this program over an older record shows the script's layout, where the hand had arranged it since.
    private static void HandAnOlderRecordLeavesTheHandStanding()
    {
        var host = new K2C1Host(); var w = HandInScript(host); HandRuns(w, HandViews("stacked", .6)); HandDrags(w, "stacked", .35); HandOpens(w, "history"); HandOlder(host);
        w = HandNext(host); Equal((HandShows(w), HandOpen(w)), (("script", "stacked", .35, true), "history"), "the first start over an older record");
        w.Press(K2C1Undo); w.Frame(); HandDrags(w, "side", .55); w = HandNext(host); Equal(HandShows(w), ("script", "side", .55, true), "and it goes on from there");
    }

    // Never: an arrangement that looks like an older one is taken for it. The last one stands, whoever made it.
    private static void HandTheLastOneStandsWhateverItSays()
    {
        var host = new K2C1Host(); var w = HandInScript(host); HandDrags(w, "side", .7); HandRuns(w, HandViews("stacked", .6)); HandRuns(w, HandViews("side", .5)); Equal(HandShows(w), ("script", "side", .5, false));
        w = HandNext(host); Equal(HandShows(w), ("script", "side", .5, false), "a script that stands the views as they were shipped");
        host = new K2C1Host(); w = HandInScript(host); HandRuns(w, HandViews("stacked", .6)); HandDrags(w, "stacked", .35); HandRuns(w, HandViews("side", .7)); HandRuns(w, HandViews("stacked", .6)); Equal(HandShows(w), ("script", "stacked", .6, false));
        w = HandNext(host); Equal(HandShows(w), ("script", "stacked", .6, false), "the first script again, after a hand over it");
        // A script that shows another layout and arranges it: both are the script's.
        host = new K2C1Host(); w = HandWindow(host, steps: true); HandDrags(w, "side", .7); HandRuns(w, HandViews("stacked", .6)); w = HandNext(host); Equal(HandShows(w), ("script", "stacked", .6, false), "another layout");
        w.Press(K2C1Undo); w.Frame(); Equal(HandShows(w), ("solve", "side", .7, true), "its undo"); Equal(HandShows(HandNext(host)), ("solve", "side", .7, true));
    }

    // Never: an undo brings something else after a restart than in the sitting, or anything but what stood before the step.
    private static void HandAnUndoBringsWhatStoodBeforeTheStep()
    {
        foreach (bool restart in new[] { false, true })
            foreach (var since in new Action<K2C1Window>[] { _ => { }, w => HandOpens(w, "history"), w => HandDrags(w, "stacked", .35), w => { w.Pick("solve"); w.Panes(_ => { }); }, w => HandDrags(w, "side", .7) })
            {
                var host = new K2C1Host(); var w = HandInScript(host); HandDrags(w, "side", .7); HandOpens(w, "inspector"); HandRuns(w, HandViews("stacked", .6)); since(w); if (restart) w = HandNext(host);
                w.Press(K2C1Undo); w.Frame(); var before = (("script", "side", .7, true), "inspector"); Equal((HandShows(w), HandOpen(w)), before, "the undo, restart " + restart); w = HandNext(host); Equal((HandShows(w), HandOpen(w)), before, "the start after it");
                // The redo is the step's own result, and its undo brings what stood before the redo.
                HandDrags(w, "side", .3); w.Press(K2C1Redo); w.Frame(); Equal((HandShows(w), HandOpen(w)), (("script", "stacked", .6, false), (string?)null), "the redo"); if (restart) w = HandNext(host); Equal(HandShows(w), ("script", "stacked", .6, false));
                w.Press(K2C1Undo); w.Frame(); Equal((HandShows(w), HandOpen(w)), (("script", "side", .3, true), "inspector"), "the undo of the redo");
            }
    }

    private static void HandAScriptAfterPutBack()
    {
        var host = new K2C1Host(); var w = HandInScript(host); HandDrags(w, "side", .7); w.Tune(a => a.SetDensity("comfortable")); w.Frame(); w.Back("theme.density"); w.Frame(); Equal((w.Look.Density, host.At, host.Now != null), ("compact", 1, true), w.Notice);
        w = HandNext(host); Equal(HandShows(w), ("script", "side", .7, true), "the start after Put back"); HandRuns(w, HandViews("stacked", .6)); w = HandNext(host); Equal(HandShows(w), ("script", "stacked", .6, false), "the script after it");
        w.Press(K2C1Undo); w.Frame(); Equal(HandShows(w), ("script", "side", .7, true), "its undo"); w.Press(K2C1Undo); w.Frame(); Equal((HandShows(w), w.Look.Density), (("script", "side", .7, true), "comfortable"), "the undo of Put back");
    }

    // The step is in the solve's log and the program stops before the record of it: the log's step is what stands.
    private static void HandTheProgramStopsBeforeTheRecord()
    {
        var host = new K2C1Host(); var w = HandInScript(host); HandDrags(w, "side", .7); string? record = host.Record; HandRuns(w, HandViews("stacked", .6)); string? after = host.Record;
        host.Record = record; w = HandNext(host); Equal(HandShows(w), ("script", "stacked", .6, false), "stopped after the script"); host.Record = after;
        // What stood before an undone step is in the record of that step.
        w = HandNext(host); HandDrags(w, "stacked", .35); record = host.Record; w.Press(K2C1Undo); w.Frame(); host.Record = record; w = HandNext(host); Equal(HandShows(w), ("script", "side", .7, true), "stopped after the undo");
        w.Press(K2C1Redo); w.Frame(); Equal(HandShows(w), ("script", "stacked", .6, false), "the redo after that");
        // A run of a script has both arrangements in the log, and takes the record's place there.
        host = new K2C1Host(); w = HandInScript(host); HandDrags(w, "side", .7); w.RunPair(.4); w.Frame(); HandDrags(w, "side", .3); host.Record = host.Hand[1]; w = HandNext(host); Equal(HandShows(w), ("script", "side", .4, true), "stopped after a run"); w.Press(K2C1Undo); w.Frame(); Equal(HandShows(w), ("script", "side", .7, true));
    }

    // The step is in the log and the file cannot be written, so nothing of it stands yet: not in the sitting, and not after a start. Once
    // a retry has the file take it, it is that step, and its undo brings what stood before it.
    private static void HandAChangeThatWaitsForTheFile()
    {
        var hand = ("script", "side", .7, true); var script = ("script", "stacked", .6, false); const string full = "the disk is full";
        foreach (bool restart in new[] { false, true })
        {
            var host = new K2C1Host(); var w = HandInScript(host);
            void Waits(Action act, (string, string, double, bool) stands, (string, string, double, bool) then, string what)
            {
                what += restart ? " over a start" : ""; host.WriteFails = full; act(); w.Frame(); Equal((HandShows(w), w.Overlay.Waiting != null), (stands, true), what + " waits");
                if (restart) { w = HandNext(host); Equal((HandShows(w), w.Overlay.Waiting != null), (stands, true), what + " waits at the start"); }
                host.WriteFails = null; w.Press(OverlaySession.RetryRow); w.Apply(); w.Frame(); w.Frame(); Equal((HandShows(w), w.Overlay.Waiting == null, w.Tracker.Layout.Cursor), (then, true, host.At), what);
                if (restart) { w = HandNext(host); Equal(HandShows(w), then, what + ", and the next start"); }
            }
            HandDrags(w, "side", .7); Waits(() => HandRuns(w, HandViews("stacked", .6)), hand, script, "a script");
            Waits(() => w.Press(K2C1Undo), script, hand, "its undo"); Waits(() => w.Press(K2C1Redo), hand, script, "its redo");
            HandDrags(w, "stacked", .35); w.Press(K2C1Undo); w.Frame(); Equal(HandShows(w), hand, "the undo after all that"); Equal(HandShows(HandNext(host)), hand);
        }
    }

    // Never: the steps come back only since the look was drawn again.
    private static void HandAnUndoAloneStandsTheSteps()
    {
        foreach (string layout in new[] { "script", "solve" })
        {
            var host = new K2C1Host(); var w = HandWindow(host, steps: true); w.Pick(layout); w.Panes(_ => { }); HandDrags(w, "side", .7); string tree = K2EditorTree(w.Model.Centre); Check(tree.Contains("steps"), tree);
            HandRuns(w, HandViews("stacked", .6, "reference")); w.Press(K2C1Undo); Equal((w.Layout, K2EditorTree(w.Model.Centre), w.Model.PairRatio), (layout, tree, .7), "the undo of another layout");
            w.RunPair(.4); w.Frame(); w.Press(K2C1Undo); Equal((K2EditorTree(w.Model.Centre), w.Model.PairRatio), (tree, .7), "the undo of a divider");
            // Closed by hand before the step, they are closed after its undo.
            w.Panes(m => m.Close(SolvingSteps.Pane)); HandRuns(w, HandViews("stacked", .6, "reference")); w.Press(K2C1Undo); w.Frame(); Check(!w.Model.IsOpen(SolvingSteps.Pane), "the steps stand where the solver had closed them"); Check(!HandNext(host).Model.IsOpen(SolvingSteps.Pane), "and after a start");
        }
    }

    // Never: the steps are gone from Solve after a start, where no layout was ever applied; or they come back where the solver closed them.
    private static void HandTheStepsOfSolveComeWithEachStart()
    {
        const string with = "(pair | steps)"; string Tree(K2C1Window w) => w.Layout + " " + K2EditorTree(w.Model.Centre) + (w.Rearranged ? " rearranged" : "");
        var host = new K2C1Host(); var w = HandWindow(host, steps: true); w.Frame(); Equal(Tree(w), "solve " + with); w = HandNext(host); Equal((Tree(w), host.Record), ("solve " + with, null), "a start with nothing arranged"); Equal(Tree(HandNext(host)), "solve " + with);
        // A panel opened by hand, which is kept, as this program and as the ones before it write it.
        foreach (bool older in new[] { false, true }) { host = new K2C1Host(); w = HandWindow(host, steps: true); w.Frame(); HandOpens(w, "inspector"); Check(host.Now != null, "not kept"); if (older) HandOlder(host); for (int i = 0; i < 2; i++) { w = HandNext(host); Equal((Tree(w), HandOpen(w)), ("solve " + with + " rearranged", "inspector"), "a panel opened by hand, older " + older); } }
        // Closed by hand, they stay closed until the layout is reset.
        host = new K2C1Host(); w = HandWindow(host, steps: true); w.Frame(); w.Panes(m => m.Close(SolvingSteps.Pane)); Equal(Tree(w), "solve pair rearranged"); for (int i = 0; i < 2; i++) { w = HandNext(host); Equal(Tree(w), "solve pair rearranged", "closed by hand"); }
        HandOpens(w, "inspector"); w = HandNext(host); Equal(Tree(w), "solve pair rearranged", "closed by hand, and a panel after it");
        // Chosen again, with another thing of the solver's in it too.
        w.Pick("script"); w.Panes(_ => { }); w.Pick("solve"); w.Panes(_ => { }); Equal(Tree(w), "solve pair rearranged", "chosen again"); w = HandNext(host); Equal(Tree(w), "solve pair rearranged", "closed by hand, chosen again, and a start");
        w.ResetLayout("solve"); w.Panes(_ => { }); Equal(Tree(w), "solve " + with, "the reset"); Equal(Tree(HandNext(host)), "solve " + with, "the start after the reset");
    }

    // ----- the three ways into another solve: an arrangement is its session's (ADR-D01.38, ADR-D03.4, ADR-D03.5), never a half of one -----

    private const string HandSolve = "solve | compact | (pair | steps)", HandWrite = "script | compact | ((pair | steps) | editor)";
    private static string HandWhole(K2C1Window w) => w.Layout + (w.Rearranged ? ", rearranged" : "") + (w.Model.PairMaximised ? ", maximised" : "") + " | " + w.Look.Density + " | " + K2EditorTree(w.Model.Centre);
    // A solve with all that a hand can do to it: nothing; a turn of the divider; the steps closed in two layouts; the pair maximised; a script.
    private static readonly Action<K2C1Window>[] HandDone =
    {
        _ => { }, w => HandDrags(w, "side", .7), w => { w.Panes(m => m.Close(SolvingSteps.Pane)); w.Pick("script"); w.Panes(m => m.Close(SolvingSteps.Pane)); w.Pick("solve"); w.Panes(_ => { }); },
        w => w.Panes(m => m.SetPairMaximised(true)), w => { w.RunPair(.4); w.Frame(); },
    };
    private static (K2C1Host, K2C1Window) HandDoes(Action<K2C1Window> does) { var host = new K2C1Host(); var w = HandWindow(host, steps: true); w.Frame(); Equal(HandWhole(w), HandSolve); does(w); return (host, w); }

    // Another solve is open, and its solver has the mouse.
    private static void HandComes(K2C1Window w, Action? back = null) { if (back == null) w.Switch(); else { back(); w.Host.Receipt(null, null); w.Follows(); } w.Frame(); w.Overlay.LayoutInput(UserEvent.Click("layout")); }

    private static void HandANewSolveStandsAtTheLayoutsOwn()
    {
        foreach (var does in HandDone)
        {
            var (host, w) = HandDoes(does); HandComes(w); Equal((HandWhole(w), w.Model.PairRatio, host.Record), (HandSolve, .5, null), "a new solve");
            w.Pick("script"); w.Panes(_ => { }); Equal(HandWhole(w), HandWrite, "another layout in it");
            Equal(HandWhole(HandNext(host)), HandWrite, "its next start");
        }
    }

    private static void HandAResumedSolveStandsAsItWasLeft()
    {
        foreach (var does in HandDone)
        {
            var (host, w) = HandDoes(does); string left = HandStands(w); Action back = host.Leaves();
            HandComes(w); HandDrags(w, "stacked", .35); w.Panes(m => m.Close(SolvingSteps.Pane)); int writes = w.Called("work.layout.set");
            HandComes(w, back); Equal((HandStands(w), w.Called("work.layout.set")), (left, writes), "resumed"); Equal(HandStands(HandNext(host)), left, "its next start");
        }
    }

    private static void HandAPracticeCopyStandsAtTheLayoutsOwn()
    {
        foreach (var does in HandDone)
        {
            var (host, w) = HandDoes(does); string left = HandStands(w); Action back = host.Leaves(); int writes = w.Called("work.layout.set");
            host.Copy = true; HandComes(w); Equal((HandWhole(w), w.Model.PairRatio), (HandSolve, .5), "a practice copy");
            // What is arranged in the copy is the window's alone, and the solve comes back as it was left.
            HandDrags(w, "stacked", .35); w.Panes(m => m.Close(SolvingSteps.Pane)); w.Panes(m => m.SetPairMaximised(true)); Equal(w.Called("work.layout.set"), writes, "the copy keeps an arrangement");
            host.Copy = false; HandComes(w, back); Equal(HandStands(w), left, "the solve after the copy");
            // And a new solve after it has nothing of the copy.
            host.Copy = true; HandComes(w); w.Panes(m => m.Close(SolvingSteps.Pane)); host.Copy = false; HandComes(w); Equal((HandWhole(w), w.Model.PairRatio, host.Record), (HandSolve, .5, null), "a new solve after the copy");
        }
    }

    // What is kept has a bound of its own (layer.rs, hand_data): the latest steps stay, however many there were.
    private static void HandTheRecordStaysSmall()
    {
        var host = new K2C1Host(); var w = HandInScript(host); var random = new Random(5); var stood = new List<(string, string, double, bool)>();
        for (int i = 0; i < 70; i++) { HandDrags(w, i % 3 == 0 ? "stacked" : "side", Math.Round(.3 + random.NextDouble() * .4, 6)); stood.Add(HandShows(w)); HandRuns(w, HandViews(i % 2 == 0 ? "stacked" : "side", Math.Round(.3 + random.NextDouble() * .4, 6))); Check(host.Now is { Length: <= 8192 }, "step " + i + ": " + host.Now?.Length); }
        w = HandNext(host); Equal(w.Said.Count(said => said.Warns), 0, w.Notice); for (int i = 69; i >= 60; i--) { w.Press(K2C1Undo); w.Frame(); Equal(HandShows(w), stood[i], "the undo of step " + i); }
    }

    // What stands, whole: the named layout, its arrangement, every pane that is open, the pair, the look of the solve, and whether it is marked.
    private static string HandStands(K2C1Window w) => w.Layout + (w.Rearranged ? ", rearranged" : "") + (w.Model.PairMaximised ? ", maximised" : "") + " | " + w.Look.Density + " | " + K2EditorTree(w.Model.Centre) + " | " + w.Model.Arranged();

    // One act of a random sitting, by its number. `alike`: a layout that is chosen shows its own arrangement, since the edits of a layout that is
    // not in use are this window's alone, and no start brings them. So are its closed steps: they are closed in one layout alone, which no script shows from another.
    private static string HandActs(K2C1Window w, Random random, bool alike)
    {
        double Ratio() => new[] { .3, .35, .5, .6, .7 }[random.Next(5)]; string Way() => random.Next(2) == 0 ? "side" : "stacked"; string Id() => new[] { "script", "solve", "reference" }[random.Next(3)];
        void Runs(K2C1Custom asked) { w.Script(asked); w.Apply(); w.Frame(); w.Frame(); }
        string way = Way(), id = Id(); double ratio = Ratio();
        switch (random.Next(14))
        {
            case 0: case 1: HandDrags(w, way, ratio); return "drag " + way + " " + ratio;
            case 2: string panel = ratio < .5 ? "history" : "inspector"; HandOpens(w, panel); return "toggle " + panel;
            case 3: if (alike && w.Layout != "script") return "nothing"; if (w.Model.IsOpen(SolvingSteps.Pane)) w.Panes(m => m.Close(SolvingSteps.Pane)); else w.Panes(m => m.Drop(SolvingSteps.Pane, FrameModel.Pair, DropZone.Right)); return "steps opened or closed";
            case 4: case 5: if (alike && id == "script") id = w.Layout; if (alike && id != w.Layout) w.Keeps!.Forget(id); Runs(HandViews(way, ratio, id)); return "script " + id + " " + way + " " + ratio;
            case 6: Runs(K2C1Dense with { Shown = w.Layout, Layouts = w.Host.File.Layouts, Look = new() { ["density"] = ratio < .5 ? "compact" : "comfortable" } }); return "script of the density";
            case 7: w.Pick(id); if (alike) w.ResetLayout(id); w.Panes(_ => { }); return "pick " + id;
            case 8: if (ratio < .5 || alike) { w.Tune(a => a.SetDensity(ratio < .6 ? "compact" : "comfortable")); w.Frame(); w.Back("theme.density"); } else w.Back("layouts." + id); w.Frame(); return "put back";
            case 9: w.RunPair(ratio); w.Frame(); return "run " + ratio;
            case 10: w.Panes(m => m.SetPairMaximised(!m.PairMaximised)); return "maximise";
            case 11: w.Press(K2C1Redo); w.Frame(); return "redo";
            case 12: string to = random.Next(Math.Max(1, w.Steps.Length)).ToString(System.Globalization.CultureInfo.InvariantCulture); w.Press(K2C1Roll, to); w.Frame(); return "roll " + to;
            default: w.Press(K2C1Undo); w.Frame(); return "undo";
        }
    }

    // Never: a start shows anything but what stood when the program was closed, whatever came before it; or it writes; or it loses a step.
    private static void HandARestartChangesNothing()
    {
        for (int seed = 1; seed <= 16; seed++)
        {
            var random = new Random(seed); var host = new K2C1Host(); var w = HandWindow(host, steps: true); w.Frame(); var did = new List<string>();
            for (int i = 0; i < 150; i++)
            {
                did.Add(HandActs(w, random, false)); if (random.Next(4) != 0) continue;
                string stood = HandStands(w), trail = "seed " + seed + ", act " + i + ": " + string.Join("; ", did.TakeLast(10)); int writes = w.Called("work.layout.set"), at = host.At;
                w = HandNext(host); did.Add("RESTART"); Equal(HandStands(w), stood, trail); Equal((w.Called("work.layout.set"), host.At), (writes, at), "the start writes: " + trail); Equal(w.Steps.Length, Math.Min(100, host.Steps.Count), "the steps: " + trail);
            }
        }
    }

    // The same acts in two windows, and one of them is closed and started again between them: both show the same after each act.
    private static void HandARestartIsNotNoticed()
    {
        for (int seed = 101; seed <= 112; seed++)
        {
            K2C1Host one = new(), two = new(); var w = HandWindow(one, steps: true); var other = HandWindow(two, steps: true); var rests = new Random(seed * 7); var did = new List<string>(); w.Frame(); other.Frame();
            for (int i = 0; i < 45; i++)
            {
                did.Add(HandActs(w, new Random(seed * 1000 + i), true)); HandActs(other, new Random(seed * 1000 + i), true); string trail = "seed " + seed + ", act " + i + ": " + string.Join("; ", did.TakeLast(12));
                Equal((HandStands(w), one.At), (HandStands(other), two.At), trail); if (rests.Next(3) == 0) { w = HandNext(one); did.Add("RESTART"); Equal(HandStands(w), HandStands(other), trail); }
            }
        }
    }

    // Q2.3 of the owner's picks of 31 December 2026: what the hand arranges is kept with the solve, once for a whole drag. It is no
    // step, no undo takes it back, and the next opening has it.
    private static void HandOneGesture()
    {
        bool down = true;
        var host = new K2C1Host();
        var w = HandWindow(host, drag: () => down);
        for (int i = 1; i <= 12; i++) { w.Tune(a => a.SetDisplayScale(1 + i / 100.0)); w.Frame(); }
        w.Arrange(.55); w.Arrange(.6); w.Frame();
        Equal(w.Called("work.layout.set"), 0);
        down = false; w.Frame(); w.Frame();
        Equal((w.Called("work.layout.set"), host.At, w.Steps.Length), (1, 0, 1), "a drag is stored more than once, or is a step");
        w.Press(K2C1Undo); Equal((w.Look.DisplayScale, w.Model.PairRatio), (1.12, .6), "an undo took back what the hand arranged"); Check(w.Warned, "a press on nothing to undo says nothing");
        Check(host.Now!.Length <= 512 && host.Now.Length % 4 == 0, "what is kept is too large: " + host.Now.Length);
        w = HandWindow(host.Reopened()); w.Frame();
        Equal((w.Model.PairRatio, host.At, w.Steps.Length, w.Called("work.layout.set")), (.6, 0, 1, 1), "the next opening");
    }

    // A script's step is undone alone: the hand's panes, before and after it, stay, in the window and in the solve.
    private static void HandStaysBesideAStepThatIsUndone()
    {
        var host = new K2C1Host(); var w = HandWindow(host);
        w.Arrange(.6); w.Frame(); w.RunLook(a => a.SetDensity("comfortable")); w.Frame(); w.Model.ToggleDock(DockSide.Left, "scripts"); w.Tracker.Record(); w.Frame();
        Equal((host.At, w.Steps.Length), (1, 2));
        void Stands(string density, string when) => Equal((w.Look.Density, w.Model.PairRatio, w.Model.Docks[DockSide.Left].Open), (density, .6, "scripts"), when);
        w.Press(K2C1Undo); w.Frame(); Stands("compact", "after the undo"); w = HandWindow(host.Reopened()); Stands("compact", "the next opening after the undo");
        w.Press(K2C1Redo); w.Frame(); Stands("comfortable", "after the redo"); w = HandWindow(host.Reopened()); Stands("comfortable", "the next opening after the redo"); Equal(host.At, 1);
    }

    private static void HandNamesTheInputThatChangedIt()
    {
        long now = 0; bool busy = false;
        var host = new K2C1Host();
        var w = HandWindow(host, () => busy);
        var told = new List<long>();
        w.Overlay.PressNow = () => now; w.Overlay.TellsPress = told.Add; w.Model.Changed += w.Overlay.LayoutChangesNow;
        // The window hears of the change while the input is at work, and records the layout when the frame is laid out again.
        void Change(long press, double ratio, string input)
        {
            w.Overlay.LayoutInput(UserEvent.Click(input));
            now = press; w.Model.SetPairArrangement(w.Model.PairArrangement, ratio); now = 0;
        }
        Change(7, .6, "a"); w.Tracker.Record(); w.Frame();
        Equal(string.Join(" ", told), "7");
        // A key that changed nothing, and after it a change that no input made: the last press is not named for it.
        w.Overlay.LayoutInput(UserEvent.Key("K")); w.Arrange(.65); w.Frame();
        Equal(string.Join(" ", told), "7 0", "a press that changed nothing was named");
        // A run has what stands stored after it, and so has its undo. The input is not named for that or for the next change.
        w.RunPair(.68); w.Frame();
        now = 8; w.Press(K2C1Undo); now = 0; w.Overlay.LayoutTaken();
        Equal(w.Model.PairRatio, .65);
        w.Arrange(.72); w.Frame();
        Equal(string.Join(" ", told), "7 0 0 0 0 0", "the input of an undo was named");
        // A change that no input made, and an input that has the frame laid out before its turn: it only records what stands there.
        w.Model.SetPairArrangement(w.Model.PairArrangement, .45);
        w.Overlay.LayoutInput(UserEvent.Click("e")); now = 12; w.Tracker.Record(); now = 0; w.Frame();
        Equal(string.Join(" ", told), "7 0 0 0 0 0 0", "the input that recorded a change was named for it");
        // Two that wait keep their own, and a drag is one step under the press that began it.
        busy = true;
        Change(9, .5, "c"); w.Tracker.Record();
        Change(10, .55, "d"); w.Tracker.Record(); w.Arrange(.57);
        busy = false; w.Frame();
        Equal(string.Join(" ", told), "7 0 0 0 0 0 0 9 10", "changes that waited");
    }

    private static void HandSkipsWindowChanges()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.Model.Itself(() => w.Model.ToggleDock(DockSide.Right, "history")); w.Tracker.Record();
        w.Model.Bring("editor"); w.Tracker.Record(); w.Frame();
        Equal(w.Called("work.layout.set"), 0, "automatic folds or Bring were stored");
        w.Model.ToggleDock(DockSide.Left, "scripts"); w.Tracker.Record(); w.Frame();
        Equal((w.Called("work.layout.set"), host.At), (1, 0));
        var opened = HandWindow(host.Reopened());
        Equal(opened.Model.Docks[DockSide.Left].Open, "scripts");
        Check(!opened.Model.IsOpen("editor"), "Bring leaked into the next step");
    }

    private static void HandTurnThenSwitch()
    {
        bool busy = true;
        var host = new K2C1Host();
        var w = HandWindow(host, () => busy);
        w.Arrange(.6); w.Frame(); Equal(w.Called("work.layout.set"), 0);
        busy = false; w.Frame(); Equal(w.Called("work.layout.set"), 1, "the pending edit never followed the turn");
        busy = true; w.Arrange(.7); w.Switch(); busy = false; w.Frame();
        Equal((w.Called("work.layout.set"), w.Model.PairRatio), (1, .5), "a pending edit crossed the switch");
    }

    private static void HandMissingParts()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.Model.AddDockPanel(DockSide.Left, "missing");
        w.Model.ToggleDock(DockSide.Left, "missing");
        w.Model.Drop("gone", FrameModel.Pair, DropZone.Right);
        w.Arrange(.65); w.Frame();
        var opened = HandWindow(host.Reopened());
        opened.Frame(); opened.Frame();
        Equal(opened.Said.Count(s => s.Warns), 1, "one fallback warning");
        Equal(opened.Model.PairRatio, .65);
        Check(!opened.Model.IsOpen("gone"), "an unavailable view came back");
        Equal(w.Called("work.layout.set"), 1, "fallback is stored");
    }

    private static void HandBothTargets()
    {
        var host = new K2C1Host { Safe = true };
        var w = HandWindow(host, safe: true);
        w.RunLook(a => a.SetDensity("comfortable")); w.Frame();
        w.RunPair(.65); w.Frame();
        w.Press(K2C1Undo);
        var opened = HandWindow(host.Reopened(), safe: true);
        Equal((opened.Look.Density, opened.Cursor, opened.Steps.Length), ("comfortable", 1, 3));
        opened.Press(K2C1Redo); Equal(opened.Model.PairRatio, .65);
        opened.Press(K2C1Roll, "0"); Equal((host.At, opened.Look.Density), (0, "compact"));
        opened.Press(K2C1Roll, "2"); Equal((host.At, opened.Look.Density), (2, "comfortable"));
        opened.Switch(); Equal((opened.Look.Density, opened.Cursor), ("compact", 0));
    }

    private static void HandMixedRoll()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.RunPair(.6); w.Frame(); w.Script(K2C1Studio); w.Apply(); w.Frame();
        w.RunPair(.7); w.Frame(); Equal((host.At, w.Cursor), (3, 3));
        w.Press(K2C1Roll, "0"); Equal((host.At, w.Shows), (0, K2C1Shipped));
        w.Press(K2C1Roll, "3"); Equal((host.At, w.Shows, w.Model.PairRatio), (3, K2C1InStudio, .7));
        w = HandWindow(host.Reopened());
        w.Press(K2C1Roll, "0"); Equal((host.At, w.Shows), (0, K2C1Shipped));
        w.Press(K2C1Roll, "3"); Equal((host.At, w.Shows, w.Model.PairRatio), (3, K2C1InStudio, .7));
    }

    // The step before the restart came out of the customisation file and holds no arrangement, so the hand's last one stands.
    private static void HandRestartsAfterPrepared()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.RunPair(.6); w.Frame(); w.Script(K2C1Studio); w.Apply(); w.Frame();
        Equal((host.At, w.Model.PairRatio), (2, .6));
        w = HandWindow(host.Reopened());
        Equal((host.At, w.Model.PairRatio), (2, .6));
    }

    // Never: what a customisation says of the look goes with the next opening since the solver had arranged a pane before it, or stays
    // after its undo since they arranged one under it. What they arranged stays, and so does a density that no customisation touches. A
    // divider that they set in a layout of the customisation's own goes with its undo, after a restart as in the sitting itself.
    private static void HandLeavesTheLookToTheCustomisation()
    {
        void Stands(K2C1Window w, string? key, string theme, string density, double pair, string when) => Equal((w.Row("F8"), w.Look.Theme, w.Look.Density, w.Model.PairRatio), (key, theme, density, pair), when);
        K2C1Window Next(K2C1Host host, bool safe = false) { var w = HandWindow(host.Reopened(), safe: safe); w.Frame(); return w; }
        var host = new K2C1Host(); var w = HandWindow(host); w.Arrange(.7); w.Frame(); w.Script(K2C1Studio); w.Apply(); w.Frame(); w.Tracker.Record(); w.Frame();
        Equal(w.Called("work.layout.set"), 2, "what stands is stored once by the hand, and once after the customisation");
        w = Next(host); Stands(w, "display.frame.toggle", "paper", "comfortable", .6, "arranged before the customisation, which shows a layout that it arranged itself");
        w.Press(K2C1Undo); w.Frame(); Stands(w, null, "graphite", "compact", .7, "its undo"); w.Press(K2C1Redo); w.Frame(); Stands(w, "display.frame.toggle", "paper", "comfortable", .6, "its redo");
        host = new K2C1Host(); w = HandWindow(host); w.Script(K2C1Studio); w.Apply(); w.Arrange(.7); w.Frame();
        w = Next(host); Stands(w, "display.frame.toggle", "paper", "comfortable", .7, "arranged under the customisation");
        w.Press(K2C1Undo); w.Frame(); Stands(w, null, "graphite", "compact", .5, "the undo of the customisation under it");
        w = Next(host); Stands(w, null, "graphite", "compact", .5, "the opening after that undo");
        host = new K2C1Host(); w = HandWindow(host); w.Script(K2C1Studio); w.Apply(); w.Arrange(.7); w.Frame(); w.Press(K2C1Undo); w.Frame(); Stands(w, null, "graphite", "compact", .5, "the undo in the sitting itself");
        // The turn that ran held the arrangement back until the customisation was applied.
        bool busy = true; host = new K2C1Host(); w = HandWindow(host, () => busy); w.Arrange(.7); w.Script(K2C1Studio); w.Apply(); busy = false; w.Frame();
        Equal(w.Called("work.layout.set"), 2); Stands(Next(host), "display.frame.toggle", "paper", "comfortable", .6, "held back by a turn");
        // A customisation of the keys alone leaves the density that the solver chose.
        host = new K2C1Host(); w = HandWindow(host); w.Tune(a => a.SetDensity("comfortable")); w.Frame(); w.Script(new('k') { Keys = new() { ["F8"] = "display.frame.toggle" } }); w.Apply(); w.Frame();
        Stands(Next(host), "display.frame.toggle", "graphite", "comfortable", .5, "the solver's own density");
        // Without the customisations their density goes too.
        host = new K2C1Host(); w = HandWindow(host); w.Script(K2C1Studio); w.Apply(); w.Arrange(.7); w.Frame(); Stands(Next(host, safe: true), null, "graphite", "compact", .7, "safe mode");
    }

    private static void HandPersonalSettings()
    {
        var host = new K2C1Host();
        string file = host.File.Text;
        var w = HandWindow(host);
        w.Tune(a => a.HighContrast = true); w.Frame(); Equal(host.At, 0);
        w.RunLook(a => a.SetDensity("comfortable")); w.Frame(); Equal(host.At, 1);
        w.Press(K2C1Undo); w.Frame(); Check(w.Look.HighContrast, "undo overwrote high contrast");
        var next = HandWindow(host.Reopened());
        next.Press(K2C1Redo);
        Equal((next.Look.HighContrast, next.Look.Density, host.File.Text, next.Keeps!.Writes), (false, "comfortable", file, 0));
        next.Switch(); Equal((next.Look.Density, host.File.Text), ("compact", file));
    }

    private static void HandUnavailableTheme()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.RunLook(a => a.SetDensity("comfortable")); w.Frame();
        byte[] buffer = new byte[65536];
        Check(BrotliDecoder.TryDecompress(Convert.FromBase64String(host.Hand[1]), buffer, out int n), "layout payload");
        var text = Encoding.UTF8.GetString(buffer, 0, n).Replace("theme=graphite", "theme=retired");
        Check(BrotliEncoder.TryCompress(Encoding.UTF8.GetBytes(text), buffer, out n), "test theme");
        host.Hand[1] = host.Record = Convert.ToBase64String(buffer, 0, n);
        var next = HandWindow(host.Reopened());
        Equal((next.Look.Theme, next.Look.Density), ("graphite", "comfortable"));
        next.Press(K2C1Undo); next.Press(K2C1Redo);
        Equal(next.Said.Count(s => s.Warns), 0, "a theme that is not taken is missed");
        // The density is taken, so one that is gone is said, once, and the density of now stands.
        Check(BrotliEncoder.TryCompress(Encoding.UTF8.GetBytes(text.Replace("density=comfortable", "density=retired")), buffer, out n), "test density");
        host.Hand[1] = host.Record = Convert.ToBase64String(buffer, 0, n);
        next = HandWindow(host.Reopened());
        Equal((next.Look.Theme, next.Look.Density), ("graphite", "compact"));
        next.Press(K2C1Undo); next.Press(K2C1Redo);
        Equal(next.Said.Count(s => s.Warns), 1);
    }

    private static void HandRefusedAndSwitched()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.RunPair(.6); w.Frame();
        host.StepFails = "not now";
        w.Press(K2C1Undo); Equal((w.Cursor, w.Model.PairRatio), (1, .6));
        host.StepFails = null;
        host.Place = host.Passed + 1;
        host.Comes = () => { host.Another(null, null, false); host.Receipt(null, null); };
        host.Over = w.Follows;
        w.RunPair(.7); w.Frame();
        Equal(host.Openings, 1);
        Equal(host.Hand.Count, 0, "an edit followed a key into another solve");
    }

    // Run 2: the private record of a unit hears of a density that the solver chose or took back, and of none that a solve brought.
    private static void HandTellsAStepFromAnOpening()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.RunLook(a => a.SetDensity("comfortable")); w.Frame();
        w.Press(K2C1Undo); w.Press(K2C1Redo);
        Sequence(w.Densities, new[] { ("compact", false), ("comfortable", false) });
        w = HandWindow(host.Reopened());
        Sequence(w.Densities, new[] { ("comfortable", true) }, "the stored layout of an opening");
        w.Press(K2C1Undo); Equal(w.Densities[^1], ("compact", false));
        w.Press(K2C1Redo); w.Switch();
        Sequence(w.Densities.Skip(2), new[] { ("comfortable", false), ("compact", true) }, "the solve is left");
        Check(!w.Overlay.TakesUp, "it never ends");
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"), evidence = Repo("renderer/shell/project/Shell.Evidence.cs");
        K2P4InOrder(chrome, "the density", "int dense = Dense();", "int was = dense;", "dense = Dense();", "if (was != dense && !overlay.TakesUp) DensityChanged?.Invoke(was, dense);");
        K2P4InOrder(chrome, "the help card", "helpCard.Open(helpCatalog.Card(resolved)", "HelpOpened?.Invoke(resolved.Id);");
        K2P4InOrder(evidence, "what the record hears", "if (_evidence is not { } library) return;", "GetWindow().WindowInput += Received;", "library.EvidenceNamed(2, chrome.Frame.OwnHolds(ResearchPane.PaneId) ? 1 : 0, chrome.Frame.Workspace);", "chrome.Frame.WorkspaceSelected += _ => Shown();\n        Shown();", "chrome.HelpOpened = topic => library.EvidenceNamed(1, 0, topic);", "chrome.DensityChanged = (was, now) => library.Evidence(15, was, (ulong)now);");
        // Eleven plays, M11: a press in an open list never comes to the shell's _Input, and neither does a key that the editor takes for a
        // row of its own, so every one is heard at the window, before anything takes it, and once.
        Equal(System.Text.RegularExpressions.Regex.Matches(evidence, @"\bReceived\b").Count, 2, "a press is told twice");
        Check(!System.Text.RegularExpressions.Regex.IsMatch(Repo("renderer/shell/project/Shell.cs"), @"\bReceived\("), "a press is told twice, or only when nothing took it");
    }

    private static void HandWithoutSolve()
    {
        var host = new K2C1Host();
        var w = HandWindow(host, solve: false);
        w.RunLook(a => a.SetDensity("comfortable")); w.Frame(); w.Arrange(.65); w.Model.ToggleDock(DockSide.Left, "scripts"); w.Tracker.Record();
        Equal((host.At, w.Cursor), (0, 1));
        w.Press(K2C1Undo); Equal((w.Look.Density, w.Model.PairRatio, w.Model.Docks[DockSide.Left].Open), ("compact", .65, "scripts"));
    }

    // ----- a solve brings back its arrangement and its density; theme, text size and fine tuning are the person's (owner, 28 December 2026) -----

    private static string HandWorn(K2C1Window w) => string.Join("\n", w.Look.Store().Split('\n').Where(line => !line.StartsWith("density=", StringComparison.Ordinal)));
    private static void HandWear(Appearance look, string theme, double scale, double share)
    {
        look.SetTheme(theme); look.SetDisplayScale(scale); look.SetSceneLook(ThemeFamily.SceneLooks[1]);
        Knob knob = look.Family.Knobs["blackLevel"]; look.SetKnob("blackLevel", knob.Min + (knob.Max - knob.Min) * share);
        look.SetOverride(look.System.Roles.Keys.First(), new Oklch(.5, .1, 200));
    }

    // It was left in another theme, size and tuning, with its own density and arrangement: five steps.
    private static K2C1Host HandOldSolve()
    {
        var host = new K2C1Host(); var w = HandWindow(host);
        foreach (var change in new Action<Appearance>[] { a => HandWear(a, "paper", 1.5, 1), a => a.SetDensity("comfortable"), a => a.SetDisplayScale(1.25), a => a.SetTheme("graphite") }) { w.RunLook(change); w.Frame(); }
        w.RunPair(.65); w.Frame(); w.RunLook(a => a.SetTheme("paper")); w.Frame(); w.Press(K2C1Undo);
        Equal((host.At, host.Hand.Count, w.Look.Theme, w.Look.DisplayScale), (5, 6, "graphite", 1.25));
        return host.Reopened();
    }

    // Never: opening a solve changes the theme or the size, an undo there brings a theme that was not chosen since, or the opening writes.
    private static void HandAnOldSolveBringsNoTheme()
    {
        var host = HandOldSolve(); var hand = host.Hand.OrderBy(step => step.Key).ToArray(); string file = host.File.Text;
        foreach (var now in new Action<Appearance>?[] { null, a => HandWear(a, "paper", 2, .25) })
        {
            var plain = new K2C1Window(new K2C1Host()); if (now != null) plain.Tune(now);
            string worn = HandWorn(plain); host.Calls.Clear();
            var w = HandWindow(host.Reopened(), now: now);
            Equal(HandWorn(w), worn, "opening the solve"); Equal((w.Look.Density, w.Model.PairRatio), ("comfortable", .65));
            w.Tracker.Record(); w.Frame(); w.Frame();
            Equal((host.At, w.Cursor, w.Steps.Length), (5, 5, 7), "opening makes a step");
            Check(host.Hand.OrderBy(step => step.Key).SequenceEqual(hand) && host.File.Text == file && !host.Calls.Any(call => call == "work.layout.set" || call.StartsWith("commit", StringComparison.Ordinal)), "opening writes: " + string.Join(", ", host.Calls));
            w.Press(K2C1Redo); Equal((HandWorn(w), host.At), (worn, 6), "a redo from an earlier sitting");
            for (int at = 5; at >= 0; at--) { w.Press(K2C1Undo); Equal((HandWorn(w), host.At), (worn, at), "an undo from an earlier sitting"); }
            Equal((w.Look.Density, w.Model.PairRatio), ("compact", .5));
            w.Press(K2C1Roll, "5"); Equal((HandWorn(w), w.Look.Density, w.Model.PairRatio), (worn, "comfortable", .65));
            Equal(w.Said.Count(said => said.Warns), 0, "a layout that is whole is said to miss a part");
        }
    }

    // Never: a theme or a size that was chosen in an open solve goes when it closes, or when another one opens.
    private static void HandTheThemeOutlivesTheSolve()
    {
        var old = HandOldSolve(); bool busy = false;
        foreach (bool safe in new[] { false, true })
        {
            busy = false; var host = new K2C1Host { Safe = safe }; var w = HandWindow(host, () => busy, safe: safe);
            w.Tune(a => HandWear(a, "paper", 1.75, .75)); w.Frame(); w.Tune(a => a.SetDensity("comfortable")); w.Frame(); w.Arrange(.6); w.Frame();
            string worn = HandWorn(w);
            w.Switch(); Equal((HandWorn(w), w.Look.Density, w.Model.PairRatio), (worn, "compact", .5), "the solve closes");
            Equal((w.Cursor, w.Steps.Length), (0, 1));
            w.Switch(then: () => { foreach (var (at, step) in old.Hand) host.Hand[at] = step; host.Steps.AddRange(old.Steps.Skip(1)); host.At = old.At; });
            Equal((HandWorn(w), w.Look.Density, w.Model.PairRatio, w.Cursor), (worn, "comfortable", .65, 5), "another one opens");
            // One that was not yet sent as a step, since a turn ran, stays as well.
            busy = true; w.Tune(a => a.SetTheme("graphite")); w.Frame(); Equal(host.At, 5); worn = HandWorn(w);
            w.Switch(); Equal((HandWorn(w), w.Look.Theme, w.Look.Density), (worn, "graphite", "compact"), "it closes before the step was sent");
        }
    }

    // Never: a theme step can no longer be undone with its own key while the solve is open, or is no step for who reads them.
    private static void HandAThemeStepKeepsItsUndo()
    {
        var host = HandOldSolve(); var w = HandWindow(host); host.Calls.Clear();
        w.RunLook(a => a.SetTheme("paper")); w.Frame(); w.RunLook(a => a.SetDisplayScale(2)); w.Frame(); w.RunLook(a => a.SetDensity("compact")); w.Frame();
        Equal((host.At, host.Calls.Count(call => call == "work.layout.set")), (8, 6), "a step of the look is not sent, and what stands after it");
        (string, double, string) Now() => (w.Look.Theme, w.Look.DisplayScale, w.Look.Density);
        w.Press(K2C1Undo); Equal(Now(), ("paper", 2.0, "comfortable")); w.Press(K2C1Undo); Equal(Now(), ("paper", 1.0, "comfortable"));
        w.Press(K2C1Undo); Equal(Now(), ("graphite", 1.0, "comfortable")); w.Press(K2C1Undo); Equal((Now(), w.Model.PairRatio), (("graphite", 1.0, "comfortable"), .5));
        w.Press(K2C1Roll, "8"); Equal((Now(), w.Model.PairRatio), (("paper", 2.0, "compact"), .65)); w.Press(K2C1Roll, "0"); Equal(Now(), ("graphite", 1.0, "compact"));
        // Over a prepared step the steps are read again: the ones of this opening still have their theme.
        host = new K2C1Host(); w = HandWindow(host); w.RunLook(a => a.SetTheme("paper")); w.Frame(); w.Script(K2C1Dense); w.Apply(); w.Frame(); Equal(host.At, 2);
        w = HandWindow(host.Reopened()); Equal(Now(), ("graphite", 1.0, "comfortable")); w.RunLook(a => a.SetDisplayScale(1.5)); w.Frame(); w.RunLook(a => a.SetTheme("paper")); w.Frame(); Equal(host.At, 4);
        w.Press(K2C1Roll, "0"); Equal((host.At, Now()), (0, ("graphite", 1.0, "compact"))); w.Press(K2C1Roll, "4"); Equal((host.At, Now()), (4, ("paper", 1.5, "comfortable")));
        w = HandWindow(host.Reopened()); Equal(Now(), ("graphite", 1.0, "comfortable")); w.Press(K2C1Roll, "0"); w.Press(K2C1Roll, "4"); Equal((host.At, Now()), (4, ("graphite", 1.0, "comfortable")), "the next opening");
    }
}
