using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

// ADR-D03, track C (canvas and views): its console tests. Program.cs registers this list once (build step A0); the track
// adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03CTests() => new (string, Action)[]
    {
        ("D03CAnchorPlacesFollowTheStrip", D03CAnchorPlacesFollowTheStrip),
        ("D03CHopfChartReadsTheRingFile", D03CHopfChartReadsTheRingFile),
        ("D03CHopfChartPlacesCellsOnTheirRings", D03CHopfChartPlacesCellsOnTheirRings),
        ("D03CAnchorsInEveryGlobalChart", D03CAnchorsInEveryGlobalChart),
        ("D03CConflictsBreakThroughEveryFocusLayer", D03CConflictsBreakThroughEveryFocusLayer),
        ("D03CSampleMapIsSampleDataOfABoundState", D03CSampleMapIsSampleDataOfABoundState),
        ("D03CSampleDraftFeedsUncheckedAndStale", D03CSampleDraftFeedsUncheckedAndStale),
        ("D03CStatusLineNamesTheHoveredSticker", D03CStatusLineNamesTheHoveredSticker),
        ("D03CCameraLinkRowSwitchesTheLink", D03CCameraLinkRowSwitchesTheLink),
        ("ShellEchoKeepsItsColours", ShellEchoKeepsItsColours),
        ("D03CResidualsRowOpensTheOrbitsCell", D03CResidualsRowOpensTheOrbitsCell),
        ("D03C8TheBlockMapInTheViews", D03C8TheBlockMapInTheViews),
        ("D03C9TheSixCases", D03C9TheSixCases),
        ("D03C9TheBandAndItsMemory", D03C9TheBandAndItsMemory),
        ("D03C9NoCaseReadsTheResidual", D03C9NoCaseReadsTheResidual),
        ("D03C9NoArrowWhereTheStripShowsUndefined", D03C9NoArrowWhereTheStripShowsUndefined),
        ("D03C9PlacesTellOutsideFromNoProjection", D03C9PlacesTellOutsideFromNoProjection),
        ("D03C10TheLettersTheMarksAndThePane", D03C10TheLettersTheMarksAndThePane),
        ("D03C11APlanSetsItsPartsAndTheDefaultRestoresThem", D03C11APlanSetsItsPartsAndTheDefaultRestoresThem),
        ("D03C11ARefusedPlanChangesNothing", D03C11ARefusedPlanChangesNothing),
        ("D03C11NoPlanTouchesThePickLayer", D03C11NoPlanTouchesThePickLayer),
        ("D03C12PresetsAreCalledByTheirRows", D03C12PresetsAreCalledByTheirRows),
        ("D03C12NoPresetChangesThePickLayer", D03C12NoPresetChangesThePickLayer),
        ("D03C13OnlyAFullClassIsPicked", D03C13OnlyAFullClassIsPicked),
        ("D03C13TheViewSectionSetsEachViewsAmounts", D03C13TheViewSectionSetsEachViewsAmounts),
        ("D03C13AClassUnderFullTakesTheWholeView", D03C13AClassUnderFullTakesTheWholeView),
        ("D03C14ASelectedEntryBindsTheHistoryView", D03C14ASelectedEntryBindsTheHistoryView),
        ("D03C14TheOutlineIsTheSelectedEntrysMovedSet", D03C14TheOutlineIsTheSelectedEntrysMovedSet),
        ("D03C14HistoryViewsAreOffInAJumbleSession", D03C14HistoryViewsAreOffInAJumbleSession),
        ("D03C15APinnedViewKeepsItsSource", D03C15APinnedViewKeepsItsSource),
        ("D03C15TheHeldFlipShowsTheOtherState", D03C15TheHeldFlipShowsTheOtherState),
        ("D03C16AnAdoptedRevisionsFirstFrameDrawsTheStyleWords", D03C16AnAdoptedRevisionsFirstFrameDrawsTheStyleWords),
        ("D03C16TheHeldSendCarriesThePieceMarksOnce", D03C16TheHeldSendCarriesThePieceMarksOnce),
        ("D03C15TheFlipRowByAKeyAndWithout", D03C15TheFlipRowByAKeyAndWithout),
        ("D03TheTwoDefaultKeysCollideWithNothing", D03TheTwoDefaultKeysCollideWithNothing),
        ("D03C17APanelsContentAndActivityAreTwoAxes", D03C17APanelsContentAndActivityAreTwoAxes),
        ("D03C17ARefusedOrBudgetStoppedSlotIsNeverTheErrorPlate", D03C17ARefusedOrBudgetStoppedSlotIsNeverTheErrorPlate),
        ("D03C17TheJobsShowOnTheirPanels", D03C17TheJobsShowOnTheirPanels),
        ("D03C18ADropSaysItsReasonBeforeItIsMade", D03C18ADropSaysItsReasonBeforeItIsMade),
        ("D03C18TheDropZonesOfATarget", D03C18TheDropZonesOfATarget),
        ("D03C18MovePaneTakesAPaneToAnEdge", D03C18MovePaneTakesAPaneToAnEdge),
        ("D03C25TheCameraRowsReadAZoomAndACentre", D03C25TheCameraRowsReadAZoomAndACentre),
        ("D03C25LocateSelectsAPieceOrAPositionOfTheWorkingOrbit", D03C25LocateSelectsAPieceOrAPositionOfTheWorkingOrbit),
        ("D03C22BlockMarksAreThreeSeparateFacts", D03C22BlockMarksAreThreeSeparateFacts),
        ("D03C23TheViewLinesGesturesAndValues", D03C23TheViewLinesGesturesAndValues),
        ("D03C19ALayoutKeepsItsWorkingArrangement", D03C19ALayoutKeepsItsWorkingArrangement),
        ("D03C19OnlySaveAsWritesTheUsersStore", D03C19OnlySaveAsWritesTheUsersStore),
        ("D03C19TheSessionsLayoutLoadsOnceAndSaysSo", D03C19TheSessionsLayoutLoadsOnceAndSaysSo),
        ("D03C19ASavedNameInAnotherCaseIsTheSameLayout", D03C19ASavedNameInAnotherCaseIsTheSameLayout),
        ("D03C20APreparedLayoutAppliesOnlyByApply", D03C20APreparedLayoutAppliesOnlyByApply),
        ("D03C20TheSchematicNamesItsBoxesAndWhatCloses", D03C20TheSchematicNamesItsBoxesAndWhatCloses),
        ("D03C21AChangeThePointerDidNotMakeIsNamed", D03C21AChangeThePointerDidNotMakeIsNamed),
        ("D03C21ABurstIsOneLineAndTheUndoKeyShowsWhileNewest", D03C21ABurstIsOneLineAndTheUndoKeyShowsWhileNewest),
        (nameof(D03ReviewA7ALayoutFileTakesANameOnce), D03ReviewA7ALayoutFileTakesANameOnce),
        (nameof(D03ReviewA8MaximiseIsAStepOfTheLayoutHistory), D03ReviewA8MaximiseIsAStepOfTheLayoutHistory),
        (nameof(D03ReviewA9ADropIsCheckedAsTheLayoutItWouldGive), D03ReviewA9ADropIsCheckedAsTheLayoutItWouldGive),
    };

    // The outside review of 8 December 2026, A-9 (ADR-D03.6): one validator checks a layout on every route, a drag
    // as the layout the drop would give. A drop, and the keyboard's move, published their centre without the check a
    // stored arrangement gets (a pane twice, the pair left out, a pane tabbed over the pair). Both now ask the one
    // check, and the reason before the release is still the drop's own.
    private static void D03ReviewA9ADropIsCheckedAsTheLayoutItWouldGive()
    {
        static PaneNode Group(PaneNode node, string pane) => !node.IsSplit ? node : node.A!.Panes().Contains(pane) ? Group(node.A!, pane) : Group(node.B!, pane);
        FrameModel Arranged()
        {
            var made = new FrameModel();
            Check(made.Drop("editor", FrameModel.Pair, DropZone.Right) && made.Drop("log", "editor", DropZone.Tab), "the arrangement could not be made");
            return made;
        }
        // Every drop and every move the model makes gives a centre that the stored form's check accepts.
        foreach (string pane in new[] { "editor", "log", "canvas" })
            foreach (string target in new[] { FrameModel.Pair, "editor", "log" })
                foreach (DropZone zone in PaneDrops.Zones)
                {
                    FrameModel model = Arranged();
                    if (!model.Drop(pane, target, zone)) continue;
                    Check(new FrameModel().Apply(model.Store()), $"{pane} on {target} at {zone} gave an arrangement its own check refuses");
                }
        foreach (string pane in new[] { FrameModel.Pair, "editor", "log" })
            foreach (DropZone zone in PaneDrops.Zones.Where(zone => zone != DropZone.Tab))
            {
                FrameModel model = Arranged();
                Check(model.MoveToEdge(pane, zone) && new FrameModel().Apply(model.Store()), $"{pane} moved {zone} gave an arrangement its own check refuses");
            }
        // A centre that the check refuses is never published by a drop or a move. The tree is public, so a host's
        // fault can break it: a pane twice, and a pane tabbed over the pair.
        foreach (var (damage, part) in new (Action<FrameModel>, string)[] {
            (model => Group(model.Centre, "editor").Tabs.Add("log"), " opens a pane twice"),
            (model => Group(model.Centre, FrameModel.Pair).Tabs.Add("notes"), " tabs a pane over the Global and Local views") })
        {
            FrameModel model = Arranged(); damage(model);
            string before = model.Store();
            Equal(model.DropReason("canvas", "editor", DropZone.Bottom), FrameModel.DropGives + part, "the reason before the release");
            Check(!model.Drop("canvas", "editor", DropZone.Bottom) && model.Refusal == FrameModel.DropGives + part && model.Store() == before && model.LastFree != "canvas",
                "a drop published a centre the layout check refuses: " + (model.Refusal ?? "it was made"));
            Equal(model.EdgeReason("editor", DropZone.Left), FrameModel.MoveGives + part, "the move's reason");
            Check(!model.MoveToEdge("editor", DropZone.Left) && model.Refusal == FrameModel.MoveGives + part && model.Store() == before, "a move published a centre the layout check refuses");
            Check(!new FrameModel().Apply(before), "the stored form of the damaged centre was accepted");
        }
        // The stored form's own reasons are as they were.
        var read = new FrameModel();
        Check(!read.Apply("{\"docks\":{\"left\":null,\"right\":null,\"bottom\":null},\"pair\":{\"arrangement\":\"side\",\"ratio\":0.5},\"focus\":false,\"centre\":{\"tabs\":[\"editor\"],\"active\":0}}")
            && read.Refusal == "the stored arrangement leaves out the Global and Local views", "a stored arrangement without the pair: " + read.Refusal);
    }

    // The outside review of 8 December 2026, A-8 (ADR-D03.7, CR-D03-5): maximise made no step of the layout history,
    // because no stored arrangement holds the maximised pair. So after a layout switch and a maximise, layout.undo
    // took back the switch. The maximised pair is a part of the history's state: maximising and restoring are each a
    // step, and an undone or redone step puts the pair back as that step had it.
    private static void D03ReviewA8MaximiseIsAStepOfTheLayoutHistory()
    {
        var model = new FrameModel(); string workspace = "solve";
        var layout = new LayoutHistory(); var tracker = new LayoutTracker(id => id, () => { }, layout);
        tracker.Track(() => new[] { "look", workspace, model.Store(), "off", "keys", LayoutTracker.MaximisedPart(model) },
            parts => { workspace = parts[1]; LayoutTracker.ApplyPanes(model, parts); });
        model.Changed += tracker.Record;
        string[] Names() => layout.Steps.Select(step => step.Name).ToArray();
        // The review's example: switch the layout, maximise, undo.
        workspace = "analyse"; model.SetPairArrangement("stacked", .5);
        Sequence(Names(), new[] { "Opened", "Workspace: analyse" }, "the steps after a layout switch");
        string switched = model.Store();
        Check(model.SetPairMaximised(true), "the pair was not maximised");
        Sequence(Names(), new[] { "Opened", "Workspace: analyse", LayoutTracker.MaximiseStep }, "the steps after maximise");
        Equal(tracker.Execute("layout.undo", null), null, "layout.undo after maximise");
        Check(!model.PairMaximised && workspace == "analyse" && model.Store() == switched && layout.Cursor == 1, "layout.undo after maximise took back the layout switch, or left the pair maximised");
        Equal(tracker.Execute("layout.redo", null), null, "layout.redo");
        Check(model.PairMaximised && workspace == "analyse" && model.Store() == switched && layout.Steps.Count == 3, "layout.redo did not maximise the pair again");
        // Restoring the other panes is a step too, and each undo takes one back.
        Check(model.SetPairMaximised(false), "the panes were not restored");
        Sequence(Names(), new[] { "Opened", "Workspace: analyse", LayoutTracker.MaximiseStep, LayoutTracker.RestoreStep }, "the steps after the panes are restored");
        Check(tracker.Execute("layout.undo", null) == null && model.PairMaximised && tracker.Execute("layout.undo", null) == null && !model.PairMaximised && workspace == "analyse", "two undos did not take back the restore and then the maximise");
        Check(tracker.Execute("layout.undo", null) == null && workspace == "solve" && !model.PairMaximised, "the third undo did not take back the layout switch");
        // A pane change made while the pair is maximised is named as a pane change, and its step keeps the pair maximised.
        Check(tracker.Execute("layout.roll", "2") == null && model.PairMaximised, "rolling to the maximise step did not maximise the pair");
        model.SetPairArrangement("side", .4);
        Check(layout.Steps[^1].Name == "Arrange panes" && model.PairMaximised, "a pane change under a maximised pair is not named as one");
        Check(tracker.Execute("layout.undo", null) == null && model.PairMaximised && model.Store() == switched, "undoing the pane change ended the maximise");
        // A stored arrangement still never holds the maximised pair: applying one ends it.
        Check(model.Apply(switched) && !model.PairMaximised, "a stored arrangement kept the pair maximised");
        // The History panel lists each step by name and A5's sweep counts the words: both names are two words, as "Arrange panes" is.
        Check(new[] { LayoutTracker.MaximiseStep, LayoutTracker.RestoreStep }.All(name => name.Split(' ').Length == 2), "a maximise step's name is longer than a pane change's (it took the Script screen over A5's word limit)");
        // A host that keeps the five older parts records and restores as before, with no maximise step.
        var plain = new FrameModel(); var older = new LayoutHistory(); var five = new LayoutTracker(id => id, () => { }, older);
        five.Track(() => new[] { "look", "solve", plain.Store(), "off", "keys" }, parts => LayoutTracker.ApplyPanes(plain, parts));
        plain.Changed += five.Record;
        plain.SetPairMaximised(true); plain.SetPairArrangement("stacked", .5);
        Check(older.Steps.Count == 2 && older.Steps[1].Name == "Arrange panes" && five.Execute("layout.undo", null) == null && !plain.PairMaximised, "a five-part host's history changed");
    }

    // The outside review of 8 December 2026, A-7: a layout file's names were validated trimmed and compared untrimmed,
    // so "Study" and " Study " passed the check as two layouts and the load wrote Study twice, keeping the second.
    // A file's name is read as Save as takes it, so the two are one name and the file is refused whole.
    private static void D03ReviewA7ALayoutFileTakesANameOnce()
    {
        var desk = new LayoutDesk();
        desk.Select("solve"); string solve = desk.Baseline;
        desk.Model.SetFocusMode(true); string focus = desk.Model.Store(); desk.Reset();
        string File(params (string Name, string Arrangement)[] entries) => "{\"format\":\"" + LayoutKeeps.Format + "\",\"version\":1,\"layouts\":["
            + string.Join(",", entries.Select(entry => "{\"name\":\"" + entry.Name + "\",\"arrangement\":" + entry.Arrangement + "}")) + "]}";
        foreach (string second in new[] { " Study ", "Study ", " study" })
        {
            string twice = File(("Study", solve), (second, focus));
            var (none, why) = LayoutKeeps.Read(twice, desk.PresetNames);
            Check(none.Count == 0 && why == second.Trim() + ": repeated layout", "a name given twice passed the check: " + (why ?? "no reason") + " [" + second + "]");
            Equal(LayoutKeeps.CheckLine("twice.json", twice, desk.PresetNames, out bool refused), LayoutKeeps.Refused("twice.json", why!), "what the check says");
            var (said, reason) = desk.Load("twice.json", twice);
            Check(refused && said == null && reason != null && desk.Keeps.Writes == 0 && desk.Keeps.Saved.Count == 0, "a file that names a layout twice wrote the store");
        }
        // One name with spaces around it is the name without them, as Save as has it.
        var (read, clean) = LayoutKeeps.Read(File((" Study ", focus)), desk.PresetNames);
        Check(clean == null && read.Count == 1 && read[0].Name == "Study", "a name is not read trimmed");
        var (loaded, refusal) = desk.Load("one.json", File((" Study ", focus)));
        Check(refusal == null && loaded != null && desk.Keeps.Saved.SequenceEqual(new[] { "user:Study" }) && desk.Keeps.Writes == 1 && desk.Keeps.Stored("user:Study") != null, "the load did not write the one layout under its trimmed name");
    }

    // C20: a frame's model with the docks' panels, in the Solve preset with an editor beside the pair and a canvas
    // under the editor.
    private static FrameModel PreviewDesk()
    {
        var model = new FrameModel();
        foreach (string panel in new[] { "library", "scripts" }) model.AddDockPanel(DockSide.Left, panel);
        model.AddDockPanel(DockSide.Right, "history"); model.AddDockPanel(DockSide.Bottom, "problems");
        WorkspaceSet presets = WorkspaceSet.Parse(Read("data/design/workspaces.json"));
        Check(model.Apply(presets.Stored["solve"]) && model.Drop("editor", FrameModel.Pair, DropZone.Right) && model.Drop("canvas", "editor", DropZone.Bottom), "the desk was not arranged");
        return model;
    }

    // C20 (ADR-D03.6): a program prepares a layout and nothing applies without Apply. Preparing it holds a whole value,
    // an id and the layout revision it was read at, and changes neither the frame nor the layout history; a value the
    // frame's validator refuses is refused whole; Dismiss applies nothing; Apply uses the held value and is one named
    // step of the layout history, which layout.undo takes back; after any layout change the preview is stale and is
    // not applied.
    private static void D03C20APreparedLayoutAppliesOnlyByApply()
    {
        FrameModel model = PreviewDesk();
        var layout = new LayoutHistory(); var tracker = new LayoutTracker(id => id, () => { }, layout);
        tracker.Track(() => new[] { "look", "solve", model.Store(), "off", "keys" }, parts => model.Apply(parts[2]));
        var previews = new LayoutPreviews(model);
        string before = model.Store(); int steps = layout.Steps.Count, changes = 0; previews.Changed += () => changes++;
        Equal(previews.Apply(), LayoutPreviews.NoPreview, "Apply with nothing prepared"); Check(!previews.Dismiss(), "Dismiss with nothing prepared");

        Equal(previews.Prepare("layout.stacked", "Stacked", "layout.6cs", arranged => arranged.SetPairArrangement("stacked", .5)), null, "a program prepares a layout");
        Check(model.Store() == before && layout.Steps.Count == steps && previews.Revision == 0 && changes == 1, "preparing a layout changed the frame, its revision or its history");
        LayoutPreview held = previews.Current!;
        Check(held.Id == "layout.stacked" && held.Name == "Stacked" && held.Source == "layout.6cs" && held.Revision == 0 && !previews.Stale, "the preview does not hold its id, its name and the revision it was read at");
        // The value is whole, in the store's own form: it is the frame's arrangement with the one change.
        var whole = new FrameModel(); foreach (var dock in model.Docks) foreach (string panel in dock.Value.Panels) whole.AddDockPanel(dock.Key, panel);
        Check(whole.Apply(held.Value) && whole.PairArrangement == "stacked" && PaneMoves.Describe(whole.Centre) == PaneMoves.Describe(model.Centre) && whole.Docks[DockSide.Left].Open == "library", "the held value is not the whole layout");
        // What is not held: a layout that changes nothing, a change the model refuses, a value the validator refuses.
        Equal(previews.Prepare("layout.side_by_side", "Side by side", "layout.6cs", arranged => arranged.SetPairArrangement("side", .5)), LayoutPreviews.Same, "a layout that is in force already");
        Equal(previews.Prepare("layout.thin", "Thin", "layout.6cs", arranged => arranged.SetPairArrangement("stacked", .1)), "each main view keeps at least a fifth of the pair", "a change the model refuses");
        Equal(previews.Prepare("layout.tabbed", "Tabbed", "layout.6cs", "{\"docks\":{\"left\":null,\"right\":null,\"bottom\":null},\"pair\":{\"arrangement\":\"side\",\"ratio\":0.5},\"focus\":false,\"centre\":{\"tabs\":[\"pair\",\"editor\"],\"active\":0}}"),
            "the stored arrangement tabs a pane over the Global and Local views", "a value the validator refuses");
        Check(ReferenceEquals(previews.Current, held) && changes == 1 && model.Store() == before && model.Refusal == null, "a refused layout took the held one's place or touched the frame");

        // Dismiss applies nothing.
        Check(previews.Dismiss() && previews.Current == null && changes == 2 && model.Store() == before && layout.Steps.Count == steps, "Dismiss changed the frame or its history");

        // Apply: by the preview's id, with the held value, as one named step.
        previews.Prepare("layout.stacked", "Stacked", "layout.6cs", arranged => arranged.SetPairArrangement("stacked", .5)); held = previews.Current!;
        Equal(previews.ApplyReason("layout.studio"), "no layout preview is named layout.studio", "Apply of another id"); Equal(previews.ApplyReason("layout.stacked"), null, "Apply of the held id"); Equal(previews.ApplyReason(), null, "Apply of what is held");
        Equal(LayoutPreviews.IdOf("preview:layout.stacked"), "layout.stacked", "the row's argument"); Equal(LayoutPreviews.IdOf("layout:solve"), null, "a layout's name is not a preview"); Equal(LayoutPreviews.IdOf("preview:"), null, "no id");
        string? refused = "unset";
        tracker.Run(LayoutPreviews.StepName(held), () => refused = previews.Apply("layout.stacked"));
        Check(refused == null && model.PairArrangement == "stacked" && previews.Current == null && previews.Revision == 1, "Apply did not arrange the frame by the held value");
        Check(layout.Steps.Count == steps + 1 && layout.Steps[^1].Name == "Layout preview: Stacked", "Apply is not one named step of the layout history");
        Equal(tracker.Execute("layout.undo", null), null, "the layout history's undo"); Check(model.Store() == before, "layout.undo did not take the applied layout back");

        // Stale after any layout change: it is said and not applied, and a refused Apply makes no step.
        previews.Prepare("layout.stacked", "Stacked", "layout.6cs", arranged => arranged.SetPairArrangement("stacked", .5)); held = previews.Current!;
        Check(held.Revision == previews.Revision && !previews.Stale, "a fresh preview is stale");
        // Any layout change (ADR-D03.6): the maximised pair, which no stored arrangement holds, is one, and restoring it
        // is another.
        Check(model.SetPairMaximised(true) && previews.Stale && model.SetPairMaximised(false) && previews.Stale, "maximising the pair did not make the preview stale, or restoring it made it fresh");
        Check(model.Drop("log", "editor", DropZone.Tab) && previews.Stale, "a layout change did not make the preview stale");
        // The frame records the solver's own change after it is laid out, as its tracker does on a rebuild.
        tracker.Record();
        string changed = model.Store(); int now = layout.Steps.Count;
        Equal(previews.ApplyReason(), "the layout changed after Stacked was prepared; run layout.stacked again", "why a stale preview is not applied");
        tracker.Run(LayoutPreviews.StepName(held), () => refused = previews.Apply());
        Check(refused == LayoutPreviews.StaleReason(held) && model.Store() == changed && ReferenceEquals(previews.Current, held) && layout.Steps.Count == now, "a stale preview was applied or made a step");
        // The program runs again: the new preview is read at the new revision.
        Equal(previews.Prepare("layout.stacked", "Stacked", "layout.6cs", arranged => arranged.SetPairArrangement("stacked", .5)), null, "the program runs again");
        Check(!previews.Stale && previews.Current!.Revision == previews.Revision && previews.Apply() == null && model.PairArrangement == "stacked" && model.IsOpen("log"), "the new preview does not apply on the changed layout");
        // The parts of the layout the frame model does not hold, as the host names them: giving them is no change, and
        // a change of one (here the density) is a layout change.
        Equal(previews.Prepare("layout.side", "Side", "layout.6cs", arranged => arranged.SetPairArrangement("side", .5)), null, "a third layout is prepared");
        string rest = "solve\ncomfortable\nlabels"; int read = previews.Revision;
        previews.Rest = () => rest;
        Check(!previews.Stale && previews.Revision == read, "naming the rest of the layout made the preview stale");
        rest = "solve\ncompact\nlabels";
        Check(previews.Stale && previews.Revision == read + 1 && previews.ApplyReason() == LayoutPreviews.StaleReason(previews.Current!), "a change of the density did not make the preview stale");
        previews.Rest = null;
        Check(previews.Revision == read + 1, "taking the host's part away moved the revision");
        // Each change of the frame model is seen as it is made; a previews object that is let go sees none.
        model.SetPairMaximised(true); model.SetPairMaximised(false);
        Check(previews.Revision == read + 3, "a change and its return are not two revisions");
        previews.Dispose();
        model.SetPairMaximised(true); model.SetPairMaximised(false);
        Check(previews.Revision == read + 3, "a previews object that was let go still listens to the frame model");
        // The words.
        Equal(LayoutPreviews.ChipText(held, false), "Layout: Stacked", "the chip"); Equal(LayoutPreviews.ChipText(held, true), "Layout: Stacked (stale)", "a stale chip");
        Equal(LayoutPreviews.ChipTip(held, false), "A layout prepared by layout.stacked (layout.6cs). Open it to see what it would change; nothing moves before Apply", "the chip's tooltip");
        Equal(LayoutPreviews.PreparedLine(held), "Stacked: a layout is prepared; its chip in the top bar opens it", "what preparing says");
        Equal(LayoutPreviews.AppliedLine(held), "Applied the layout Stacked", "what Apply says"); Equal(LayoutPreviews.DismissedLine(held), "Dismissed the layout Stacked", "what Dismiss says");
    }

    // C20 (ADR-D03.6): the schematic of a prepared layout, as the frame would show it. Its boxes are each open dock
    // panel, the two main views by the pair's arrangement and ratio, and each group of panes with its tabs, in
    // fractions of the frame; and it marks the panes the layout would close, which are shown now and not by it.
    private static void D03C20TheSchematicNamesItsBoxesAndWhatCloses()
    {
        FrameModel model = PreviewDesk();
        var previews = new LayoutPreviews(model);
        string Lines(IEnumerable<LayoutBox> boxes) => string.Join("; ", boxes.Select(box =>
            FormattableString.Invariant($"{box.Kind} {string.Join("+", box.Panes)} {box.X:0.###},{box.Y:0.###} {box.W:0.###}x{box.H:0.###}")));
        // The arrangement in force: both side docks, the pair left of the editor over the canvas.
        Equal(Lines(LayoutPreviews.Boxes(model)), "dock library 0,0 0.18x1; dock history 0.82,0 0.18x1; view Global 0.18,0 0.192x1; view Local 0.372,0 0.192x1; pane editor 0.564,0 0.256x0.6; pane canvas 0.564,0.6 0.256x0.4", "the boxes of the layout in force");
        // The Script preset on this frame: the Scripts dock, no right dock, the pair at six tenths, the editor.
        string script = WorkspaceSet.Parse(Read("data/design/workspaces.json")).Stored["script"];
        Equal(Lines(previews.Boxes(script)), "dock scripts 0,0 0.18x1; view Global 0.18,0 0.246x1; view Local 0.426,0 0.246x1; pane editor 0.672,0 0.328x1", "the boxes of the prepared layout");
        Sequence(previews.Closes(script), new[] { "library", "history", "canvas" }, "what the prepared layout would close"); Sequence(previews.Opens(script), new[] { "scripts" }, "what it would open");
        Equal(LayoutPreviews.ClosesLine(new[] { "Library", "History", "Canvas" }), "Closes: Library, History, Canvas", "the line of what closes"); Equal(LayoutPreviews.ClosesLine(Array.Empty<string>()), "Closes no pane", "the line when nothing closes");
        // A stacked pair, a bottom dock and a group with two tabs.
        var other = new FrameModel(); foreach (var dock in model.Docks) foreach (string panel in dock.Value.Panels) other.AddDockPanel(dock.Key, panel);
        other.Apply(model.Store()); other.ShowDock(DockSide.Right, null); other.ShowDock(DockSide.Bottom, "problems"); other.SetPairArrangement("stacked", .75); other.Drop("canvas", "editor", DropZone.Tab);
        Equal(Lines(previews.Boxes(other.Store())), "dock library 0,0 0.18x1; dock problems 0.18,0.76 0.82x0.24; view Global 0.18,0 0.492x0.57; view Local 0.18,0.57 0.492x0.19; pane editor+canvas 0.672,0 0.328x0.76", "a stacked pair, a bottom dock and tabs");
        Sequence(previews.Closes(other.Store()), new[] { "history" }, "a layout that hides one dock"); Sequence(previews.Opens(other.Store()), new[] { "problems" }, "and opens another");
        // Focus mode shows the pair alone, so every pane and panel closes.
        other.SetFocusMode(true);
        Equal(Lines(previews.Boxes(other.Store())), "view Global 0,0 1x0.75; view Local 0,0.75 1x0.25", "focus mode");
        Sequence(previews.Closes(other.Store()), new[] { "library", "history", "editor", "canvas" }, "what focus mode closes");
        // A value the validator refuses has no schematic; the frame is as it was.
        string before = model.Store();
        Check(previews.Boxes("{}").Count == 0 && previews.Closes("{}").Count == 0 && previews.Opens("{}").Count == 0 && model.Store() == before && model.Refusal == null, "a refused value has boxes, or the schematic touched the frame");
    }

    // C21: the frame's part of naming a layout change (ChromeFrame notes each change at the change and sees it when it
    // is laid out again), on a model alone.
    private sealed class ChangeDesk
    {
        public readonly FrameModel Model = PreviewDesk();
        public readonly LayoutChanges Changes = new() { Title = id => char.ToUpperInvariant(id[0]) + id.Substring(1) };
        public readonly WorkspaceSet Presets = WorkspaceSet.Parse(Read("data/design/workspaces.json"));
        public string Layout = "solve", Density = "compact"; public bool Labels, Held; public int Raised;
        public ChangeDesk() { Changes.Itself = () => Model.ByItself; Model.Changed += () => Changes.Note(Held); Changes.Changed += () => Raised++; Changes.See(Facts()); }
        public LayoutFacts Facts() => new(Layout, Presets.Names[Layout], Model.Store(), Model.PairArrangement, LayoutPreviews.Boxes(Model), Model.FocusMode, Model.PairMaximised, Density, Labels, Model.Arranged());
        // One step and the frame laid out again: by a key, by the pointer, or by neither (a script, a palette row).
        public bool Step(Action change, string? key = null, bool pointer = false)
        {
            Changes.By = key; Changes.Pointer = pointer;
            try { change(); } finally { Changes.By = null; Changes.Pointer = false; }
            return Changes.See(Facts());
        }
        // The pause that ends a burst; the marks of the change before it still show.
        public void Pause() => Changes.Tick(LayoutChanges.BurstSeconds + .1);
    }

    // C21 (ADR-D03.8): every layout, focus, maximise, density or labels step that the pointer did not make is named:
    // the kind of change, what changed and the key that made it; each cell whose place changed carries the mark, once.
    // The solver's own pointer step is not named and clears the line and the marks. Density and labels change every
    // cell alike and mark none. Maximise is a step of the layout history as the others are (the outside review's A-8),
    // so its line shows the undo key too.
    private static void D03C21AChangeThePointerDidNotMakeIsNamed()
    {
        const string Undo = "Ctrl+Alt+Z";
        var desk = new ChangeDesk(); LayoutChanges changes = desk.Changes; FrameModel model = desk.Model;
        Check(changes.Line == null && changes.Marked.Count == 0 && changes.Text(Undo, true) == null, "a line stands before any change");
        // A key's step names the key; the pair's two views are the cells that changed.
        Check(desk.Step(() => model.SetPairArrangement("stacked", .5), "S") && desk.Raised == 1, "a key's change was not seen");
        Equal(changes.Text(Undo, true), "Layout: views stacked by S; undo Ctrl+Alt+Z", "a key's change of the pair");
        Sequence(changes.Marked, new[] { "view:Global", "view:Local" }, "the cells a stacked pair changes");
        // A step with no key and no pointer (a script, a palette row) is named without a key. A closed pane is named by
        // its title, and the pane that takes its room is the changed cell.
        desk.Pause();
        Check(desk.Step(() => model.Close("canvas")), "a script's change was not seen");
        Equal(changes.Text(Undo, true), "Layout: closed Canvas; undo Ctrl+Alt+Z", "a change with no key"); Sequence(changes.Marked, new[] { "pane:editor" }, "the cell that grew");
        desk.Pause();
        Check(desk.Step(() => model.ShowDock(DockSide.Bottom, "problems"), "P"), "an opened panel was not seen");
        Equal(changes.Text(Undo, true), "Layout: opened Problems by P; undo Ctrl+Alt+Z", "an opened panel");
        Sequence(changes.Marked, new[] { "dock:problems", "view:Global", "view:Local", "pane:editor" }, "the new cell and the cells it moved");
        // The pointer's own step is not named: the line and the marks clear. A button held down counts as the pointer.
        int raised = desk.Raised;
        Check(desk.Step(() => model.SetPairArrangement("side", .5), pointer: true) && changes.Line == null && changes.Marked.Count == 0 && desk.Raised == raised + 1, "the pointer's step was named, or the line stayed");
        Check(!desk.Step(() => model.SetPairArrangement("side", .4), pointer: true) && changes.Line == null && desk.Raised == raised + 1, "a second pointer step changed something");
        desk.Held = true;
        Check(!desk.Step(() => model.SetPairArrangement("side", .45)) && changes.Line == null, "a change while a button is down was named");
        desk.Held = false;
        // A key that runs a row while the pointer acts is the key's step.
        Check(desk.Step(() => model.SetFocusMode(true), "F", pointer: true), "a key's step under the pointer was not named");
        Equal(changes.Text(Undo, true), "Focus: on by F; undo Ctrl+Alt+Z", "focus mode by its key"); Sequence(changes.Marked, new[] { "view:Global", "view:Local" }, "focus mode's cells");
        desk.Pause();
        Check(desk.Step(() => model.SetFocusMode(false), "F"), "leaving focus mode was not seen");
        Equal(changes.Line!.What, "off", "leaving focus mode");
        Sequence(changes.Marked, new[] { "dock:library", "dock:history", "dock:problems", "view:Global", "view:Local", "pane:editor" }, "the cells that come back");
        // Maximise is a step of the layout history (ADR-D03.7): its line carries the undo key while it is the newest.
        desk.Pause();
        Check(desk.Step(() => model.SetPairMaximised(true), "M"), "maximise was not seen");
        Equal(changes.Text(Undo, true), "Maximise: on by M; undo Ctrl+Alt+Z", "maximise by its key"); Sequence(changes.Marked, new[] { "view:Global", "view:Local" }, "maximise's cells");
        Equal(changes.Text(Undo, false), "Maximise: on by M", "maximise once its step is not the newest");
        desk.Pause();
        Check(desk.Step(() => model.SetPairMaximised(false), "M") && changes.Line!.What == "off" && changes.Line.Undoable, "restoring the panes was not named");
        // Density and labels: the line, and no cell marked.
        desk.Pause();
        Check(desk.Step(() => { desk.Density = "comfortable"; changes.Note(); }), "a density step was not seen");
        Equal(changes.Text(Undo, true), "Density: comfortable; undo Ctrl+Alt+Z", "a density step"); Check(changes.Marked.Count == 0, "a density step marked a cell");
        desk.Pause();
        Check(desk.Step(() => { desk.Labels = true; changes.Note(); }, "L"), "a labels step was not seen");
        Equal(changes.Text(Undo, true), "Labels: on by L; undo Ctrl+Alt+Z", "a labels step"); Check(changes.Marked.Count == 0, "a labels step marked a cell");
        // The pointer's own density and labels steps are not named either.
        Check(desk.Step(() => { desk.Labels = false; changes.Note(); }, pointer: true) && changes.Line == null, "the pointer's labels step was named");
        // Another layout is named by its name; every cell that is new or lies elsewhere is marked.
        Check(desk.Step(() => { desk.Layout = "analyse"; Check(model.Apply(desk.Presets.Stored["analyse"]), "the Analyse preset was refused"); }, "3"), "a layout switch was not seen");
        Equal(changes.Text(Undo, true), "Layout: Analyse by 3; undo Ctrl+Alt+Z", "a layout switch");
        Sequence(changes.Marked, LayoutPreviews.Boxes(model).Select(LayoutChanges.CellId).Where(cell => cell != "dock:library").ToArray(), "the cells of another layout");
        // A change the model refuses changes nothing and names nothing.
        LayoutChange stands = changes.Line!;
        Check(!desk.Step(() => Check(!model.SetPairArrangement("side", .05) && model.Refusal != null, "a view of a twentieth was accepted"), "X") && ReferenceEquals(changes.Line, stands), "a refused change was named");
        // The mark shows once: it clears by itself after its time, and the line stays.
        raised = desk.Raised;
        changes.Tick(LayoutChanges.MarkSeconds - .25);
        Check(changes.Marked.Count > 0 && desk.Raised == raised, "the marks cleared before their time");
        changes.Tick(.5);
        Check(changes.Marked.Count == 0 && desk.Raised == raised + 1 && ReferenceEquals(changes.Line, stands), "the marks did not clear by themselves, or the line went with them");
        // F30 of run 1: the line goes by itself too, once, and a change after it is told as the first.
        changes.Tick(LayoutChanges.LineSeconds - LayoutChanges.MarkSeconds - .5);
        Check(desk.Raised == raised + 1 && ReferenceEquals(changes.Line, stands), "the line went before its time");
        changes.Tick(.5); Check(desk.Raised == raised + 2 && changes.Line == null, "the line stands on after its time"); changes.Tick(60); Equal(desk.Raised, raised + 2, "the cleared line cleared again");
        Equal(LayoutChanges.Slot, "layout.change", "the slot's name");
    }

    // C21 (ADR-D03.8): a burst of typing gives one line of about eight words: the kind of change, the last change, a
    // count of the others, the key that caused it and the key of layout.undo. The undo key shows only while the
    // line's step is the newest of the layout history. A pause or the pointer's own step ends the burst.
    private static void D03C21ABurstIsOneLineAndTheUndoKeyShowsWhileNewest()
    {
        const string Undo = "Ctrl+Alt+Z";
        var desk = new ChangeDesk(); LayoutChanges changes = desk.Changes; FrameModel model = desk.Model;
        void Switch(string layout, string key) => Check(desk.Step(() => { desk.Layout = layout; Check(model.Apply(desk.Presets.Stored[layout]), layout + " was refused"); }, key), "the switch to " + layout + " was not seen");
        Switch("script", "2"); changes.Tick(.5);
        Check(desk.Step(() => model.SetFocusMode(true), "F"), "focus was not seen"); changes.Tick(.5);
        Check(desk.Step(() => model.SetFocusMode(false), "F"), "focus off was not seen"); changes.Tick(LayoutChanges.BurstSeconds);
        Switch("analyse", "3");
        string line = changes.Text(Undo, true)!;
        Equal(line, "Layout: Analyse (+3 more) by 3; undo Ctrl+Alt+Z", "a burst's line"); Equal(line.Split(' ').Length, 8, "the words of a burst's line");
        Check(changes.Line is { Kind: LayoutChanges.LayoutKind, What: "Analyse", Others: 3, Key: "3", Undoable: true }, "the parts of a burst's line");
        // The undo key shows only while the step is the newest, and only where the keymap binds layout.undo.
        Equal(changes.Text(Undo, false), "Layout: Analyse (+3 more) by 3", "the line when its step is not the newest");
        Equal(changes.Text(null, true), "Layout: Analyse (+3 more) by 3", "the line where layout.undo has no key"); Equal(changes.Text("", true), "Layout: Analyse (+3 more) by 3", "the line where layout.undo's keys are empty");
        // A pause ends the burst: the next change counts no others.
        desk.Pause();
        Switch("solve", "1");
        Equal(changes.Text(Undo, true), "Layout: Solve by 1; undo Ctrl+Alt+Z", "the first change after a pause");
        // The pointer's own step ends it too.
        changes.Tick(.5); Switch("script", "2");
        Check(changes.Line!.Others == 1, "two changes in a burst do not count one other");
        Check(desk.Step(() => model.SetPairArrangement("stacked", .5), pointer: true) && changes.Line == null, "the pointer's step did not clear the line");
        Switch("analyse", "3");
        Check(changes.Line is { Others: 0, Key: "3" }, "a burst went on over the pointer's step");
        // The words, part by part.
        Equal(LayoutChanges.Words(new LayoutChange(LayoutChanges.DensityKind, "compact", 0, null, true), null), "Density: compact", "the least line");
        Equal(LayoutChanges.Words(new LayoutChange(LayoutChanges.LabelsKind, "off", 2, "L", true), Undo), "Labels: off (+2 more) by L; undo Ctrl+Alt+Z", "the fullest line");
    }

    // C19: the frame's part of the layout rules (ChromeFrame.SelectWorkspace, ResetWorkspace, SaveWorkspace), on a
    // model alone: the layout in use, its own arrangement as the frame stores it, and what the frame said last.
    private sealed class LayoutDesk
    {
        public readonly WorkspaceSet Presets = WorkspaceSet.Parse(Read("data/design/workspaces.json"));
        public readonly LayoutKeeps Keeps = new();
        public readonly FrameModel Model = new();
        public string? Layout; public string Baseline = ""; public string? Said;
        public IEnumerable<string> PresetNames => Presets.Order.Concat(Presets.Names.Values);
        public bool Rearranged => Model.Store() != Baseline;
        private string? Own(string id) => Presets.Stored.TryGetValue(id, out string? stored) ? stored : Keeps.Stored(id);
        private string Name(string id) => Presets.Names.TryGetValue(id, out string? name) ? name : Keeps.Name(id) ?? id;
        public bool Select(string id)
        {
            Said = null;
            if (Own(id) is not { } own) return false;
            if (id == Layout) return true;
            if (!Keeps.Enter(Model, Layout, Baseline, id, Name(id), own, out Baseline, out Said)) return false;
            Layout = id;
            return true;
        }
        public bool Reset(string? id = null)
        {
            id ??= Layout!;
            if (!Keeps.Reset(id == Layout ? Model : null, id, Own(id)!)) return false;
            if (id == Layout) Baseline = Model.Store();
            return true;
        }
        public string? Save(string name)
        {
            if (LayoutKeeps.NameReason(name, PresetNames) is { } reason) return reason;
            Layout = Keeps.SaveAs(Model, Layout!, Baseline, name); Baseline = Model.Store();
            return null;
        }
        public string? ResetReason(string? argument) => Keeps.ResetReason(argument, Layout!, Rearranged, id => Own(id) != null, Name, Presets.Stored.ContainsKey);
        // ADR-D03 A20: a layout file's layouts, as ChromeFrame.LoadLayouts loads them. What was said, or the refusal.
        public (string? Said, string? Refused) Load(string path, string text)
        {
            var (layouts, reason) = LayoutKeeps.Read(text, PresetNames);
            if (reason != null) return (null, LayoutKeeps.Refused(path, reason));
            if (layouts.Count == 0) return (null, LayoutKeeps.NoLayouts(path));
            int over = layouts.Count(layout => Keeps.IsSaved(layout.Name));
            string first = Keeps.Load(layouts)[0];
            if (string.Equals(first, Layout, StringComparison.OrdinalIgnoreCase)) { Layout = first; Reset(first); }
            else Select(first);
            return (LayoutKeeps.LoadedLine(path, layouts.Count, over, Name(first)), null);
        }
    }

    // C19 (ADR-D03.4): each layout keeps its own working arrangement in the session. An edit is never lost by selecting
    // another layout and never saved by itself; selecting the layout in use changes nothing; only Reset restores a
    // layout's own arrangement, for the layout in use or for one that is named.
    private static void D03C19ALayoutKeepsItsWorkingArrangement()
    {
        var desk = new LayoutDesk();
        Check(desk.Select("solve") && !desk.Rearranged && desk.Said == null, "the first layout does not open at its preset");
        string solve = desk.Baseline;
        Equal(desk.ResetReason(null), "Solve is at its preset already", "a reset with nothing to restore");
        Check(desk.Model.Drop("canvas", FrameModel.Pair, DropZone.Bottom) && desk.Rearranged, "an edit does not rearrange the layout");
        string edited = desk.Model.Store();
        Check(desk.Select("solve") && desk.Model.Store() == edited, "selecting the layout in use changed it");
        Check(desk.Select("script") && !desk.Rearranged && desk.Model.Store() != edited, "another layout does not open at its preset");
        Equal(desk.Keeps.Working("solve"), edited, "the layout that was left keeps its arrangement");
        Check(desk.Model.SetFocusMode(true) && desk.Rearranged, "the second layout was not edited");
        string focused = desk.Model.Store();
        Check(desk.Select("solve") && desk.Model.Store() == edited && desk.Rearranged && desk.Baseline == solve, "coming back does not show the kept arrangement against the preset");
        Check(desk.Select("script") && desk.Model.Store() == focused && desk.Rearranged, "the second layout lost its edit");
        Check(desk.Keeps.Writes == 0 && desk.Keeps.Saved.Count == 0, "an edit was saved by itself");
        // Reset, for the layout in use and for a named one.
        Equal(desk.ResetReason("solve"), LayoutKeeps.ResetWords, "a reset's argument without its form"); Equal(desk.ResetReason("layout:none"), "no layout is named none", "a layout that is not there");
        Equal(desk.ResetReason(null), null, "a rearranged layout in use can be reset"); Equal(desk.ResetReason("layout:solve"), null, "a rearranged layout that is not in use can be reset");
        Check(desk.Reset() && !desk.Rearranged && !desk.Model.FocusMode, "Reset does not restore the preset of the layout in use");
        Check(desk.Reset("solve") && desk.Keeps.Working("solve") == null && !desk.Rearranged, "Reset of a named layout touched the one in use or kept the edit");
        Equal(desk.ResetReason("layout:solve"), "Solve is at its preset already", "a second reset of the named layout");
        Check(desk.Select("solve") && desk.Model.Store() == solve && !desk.Rearranged, "a reset layout does not open at its preset");
        // A layout whose own arrangement is refused is not entered, and the one in use stays as it is.
        var keeps = new LayoutKeeps(); var model = new FrameModel(); model.Drop("editor", FrameModel.Pair, DropZone.Right); string before = model.Store();
        Check(!keeps.Enter(model, "solve", solve, "bad", "Bad", "{}", out string baseline, out string? said) && model.Store() == before && baseline == solve && said == null && keeps.Working("solve") == null,
            "a refused layout changed the frame or what it keeps");
    }

    // C19 (ADR-D03.4; CR-D03-8): only "Save as" writes the user's store. A saved layout has its own name, never a
    // preset's; the frame then stands in the saved layout and the layout it left keeps its edits; a layout file is the
    // saved layouts, and a file is checked whole.
    private static void D03C19OnlySaveAsWritesTheUsersStore()
    {
        var desk = new LayoutDesk();
        foreach (string? none in new[] { null, "", "   " }) Equal(LayoutKeeps.NameReason(none, desk.PresetNames), LayoutKeeps.NoName, "no name");
        Equal(LayoutKeeps.NameReason(new string('a', LayoutKeeps.NameLength + 1), desk.PresetNames), "a layout's name has at most 24 characters", "a long name");
        Equal(LayoutKeeps.NameReason("a/b", desk.PresetNames), "a layout's name takes letters, digits, spaces, hyphens and underscores", "a name with a path in it");
        foreach (string preset in new[] { "Solve", "solve", "LEARN", "reference" }) Equal(LayoutKeeps.NameReason(preset, desk.PresetNames), preset + " is a preset's name; a saved layout takes another", "the preset name " + preset);
        Equal(LayoutKeeps.NameReason(" Blocks 2 ", desk.PresetNames), null, "a plain name");
        Equal(LayoutKeeps.SaveName("save: Blocks "), "Blocks", "the name in the row's argument"); Equal(LayoutKeeps.SaveName("layout:solve"), null, "another argument of the row");

        desk.Select("solve"); string solve = desk.Baseline;
        Equal(desk.Keeps.ExportReason("layouts.json"), LayoutKeeps.NothingSaved, "an export with nothing saved");
        desk.Model.Drop("editor", FrameModel.Pair, DropZone.Right); string edited = desk.Model.Store();
        Equal(desk.Save("Solve"), "Solve is a preset's name; a saved layout takes another", "saving over a preset"); Check(desk.Keeps.Writes == 0 && desk.Layout == "solve", "a refused save wrote the store");
        Equal(desk.Save("Blocks"), null, "Save as");
        Check(desk.Layout == "user:Blocks" && !desk.Rearranged && desk.Model.Store() == edited, "the frame does not stand in the saved layout as it was saved");
        Sequence(desk.Keeps.Saved, new[] { "user:Blocks" }, "the saved layouts"); Equal(desk.Keeps.Name("user:Blocks"), "Blocks", "the saved layout's name"); Equal(desk.Keeps.Stored("user:Blocks"), edited, "the saved arrangement");
        Check(desk.Keeps.Writes == 1 && desk.Keeps.Working("solve") == edited, "the layout that was left lost its edits, or the store was written twice");
        // The saved layout is a layout like the presets: it keeps a working arrangement, and Reset restores what was saved.
        desk.Model.SetFocusMode(true);
        Check(desk.Select("solve") && desk.Model.Store() == edited && desk.Select("user:Blocks") && desk.Model.FocusMode && desk.Rearranged, "the saved layout does not keep its working arrangement");
        Equal(desk.ResetReason(null), null, "a rearranged saved layout can be reset");
        Check(desk.Reset() && desk.Model.Store() == edited && !desk.Rearranged && desk.Keeps.Writes == 1, "Reset does not restore the layout as saved");
        Equal(desk.ResetReason(null), "Blocks is as it was saved already", "a reset of a saved layout with nothing to restore");
        // Saving under a name that is saved writes over it, whatever its case; the list keeps one entry.
        desk.Model.SetFocusMode(true); Check(desk.Keeps.IsSaved("BLOCKS"), "a saved name is not found by another case");
        Equal(desk.Save("blocks"), null, "saving over a saved layout");
        Check(desk.Layout == "user:blocks" && desk.Keeps.Saved.Count == 1 && desk.Keeps.Name("user:Blocks") == "blocks" && desk.Keeps.Writes == 2 && !desk.Rearranged, "saving over a layout added a second one");
        Equal(LayoutKeeps.SavedLine("blocks", true), "Saved over the layout blocks", "what a save over a layout says"); Equal(LayoutKeeps.SavedLine("Blocks", false), "Saved as the layout Blocks", "what a save says");

        // The file: the saved layouts, read back whole.
        desk.Select("solve"); desk.Reset(); desk.Model.SetPairMaximised(true); desk.Save("Wide views");
        Equal(desk.Keeps.ExportReason(null), LayoutKeeps.NoPath, "an export without a file name"); Equal(desk.Keeps.ExportReason("layouts.json"), null, "an export");
        string file = desk.Keeps.Export();
        Equal(desk.Keeps.ExportLine("layouts.json"), "Exported 2 layouts to layouts.json", "what the export says");
        var (layouts, reason) = LayoutKeeps.Read(file, desk.PresetNames);
        Equal(reason, null, "the exported file's check"); Sequence(layouts.Select(layout => layout.Name), new[] { "blocks", "Wide views" }, "the layouts of the exported file");
        foreach (var (name, arrangement) in layouts)
        {
            var read = new FrameModel(); var kept = new FrameModel();
            Check(read.Apply(arrangement) && kept.Apply(desk.Keeps.Stored("user:" + name)!) && read.Store() == kept.Store(), name + " is not the arrangement that was saved");
        }
        Equal(LayoutKeeps.CheckLine("layouts.json", file, desk.PresetNames, out bool refused), "layouts.json: 2 layouts, each a legal arrangement", "what a passed check says"); Check(!refused, "a legal file is refused");
        Equal(LayoutKeeps.CheckReason(null, false), LayoutKeeps.NoPath, "a check without a file name"); Equal(LayoutKeeps.CheckReason("none.json", false), "no file is named none.json", "a check of no file");
        // A file is refused whole: by its format, a preset's name, a repeated name or one arrangement that is not legal.
        var files = LayoutKeeps.SampleFiles(desk.Presets);
        Equal(LayoutKeeps.CheckLine(LayoutKeeps.SampleFile, files[LayoutKeeps.SampleFile], desk.PresetNames, out refused), "sample-layouts.json: 2 layouts, each a legal arrangement", "the sample file");
        Equal(LayoutKeeps.CheckLine(LayoutKeeps.DamagedFile, files[LayoutKeeps.DamagedFile], desk.PresetNames, out refused),
            "damaged-layouts.json is refused whole: Editor over views: the stored arrangement tabs a pane over the Global and Local views", "the damaged sample file");
        Check(refused && LayoutKeeps.Read(files[LayoutKeeps.DamagedFile], desk.PresetNames).Layouts.Count == 0, "a damaged file gave some of its layouts");
        string one = "{\"name\":\"One\",\"arrangement\":" + solve + "}";
        string File(string format, params string[] entries) => "{\"format\":\"" + format + "\",\"version\":1,\"layouts\":[" + string.Join(",", entries) + "]}";
        Check(LayoutKeeps.Read(File(LayoutKeeps.Format, one), desk.PresetNames) is { Reason: null, Layouts.Count: 1 }, "a file of one layout");
        Check(LayoutKeeps.Read(File(LayoutKeeps.Format), desk.PresetNames) is { Reason: null, Layouts.Count: 0 }, "a file of no layout");
        foreach (var (text, part) in new[] { (File("magic600-design-workspaces", one), "format"), (File(LayoutKeeps.Format, one, one), "One: repeated layout"),
            (File(LayoutKeeps.Format, one.Replace("One", "Solve")), "Solve is a preset's name"), (File(LayoutKeeps.Format, one.Replace(solve, "{}")), "One: the stored arrangement cannot be read"), ("not json", "") })
        {
            var (none, why) = LayoutKeeps.Read(text, desk.PresetNames);
            Check(why != null && why.Contains(part, StringComparison.Ordinal) && none.Count == 0, "a file that should be refused: " + (why ?? "it passed") + " (" + part + ")");
        }
    }

    // C19 (ADR-D03.5): "Load the session's layout" is on by default. The first time a layout opens, the arrangement the
    // session holds for it takes effect, once, and one notice says so; Reset restores the layout's own and the session's
    // does not come back; with the switch off the layout opens at its own arrangement. A session layout that fails the
    // check is refused whole.
    // A saved layout's name is one name in any case: its working arrangement and the session's are found by it, and
    // saving over it in another case leaves nothing behind under the old spelling.
    private static void D03C19ASavedNameInAnotherCaseIsTheSameLayout()
    {
        var keeps = new LayoutKeeps(); var model = new FrameModel();
        string own = model.Store();
        model.Drop("editor", FrameModel.Pair, DropZone.Right); string edited = model.Store();
        string id = keeps.Save("Blocks", own);
        Check(id == "user:Blocks" && keeps.Working(id) == null, "a layout that was just saved has a working arrangement");
        keeps.Keep(id, edited, own);
        Check(keeps.Working("user:Blocks") == edited && keeps.Working("user:blocks") == edited, "a saved layout's working arrangement is not found by its name in another case");
        string again = keeps.Save("blocks", edited);
        Check(again == "user:blocks" && keeps.Saved.SequenceEqual(new[] { "user:blocks" }) && keeps.Name("user:BLOCKS") == "blocks", "saving over a name in another case is not the one layout under the new spelling");
        Check(keeps.Working("user:Blocks") == null && keeps.Working(again) == null, "saving over a name in another case left the old spelling's working arrangement behind");
        keeps.Keep("user:BLOCKS", own, edited); keeps.Forget("user:blocks");
        Check(keeps.Working("user:BLOCKS") == null && keeps.Working("user:Blocks") == null, "Forget does not find the layout by its name in another case");
        Equal(keeps.SetSession("user:Blocks", own), null, "the session's arrangement for the saved layout");
        Check(keeps.TakeSession("user:blocks") == own && keeps.TakeSession("user:Blocks") == null, "the session's layout is not given once to the layout in any case");
    }

    private static void D03C19TheSessionsLayoutLoadsOnceAndSaysSo()
    {
        var desk = new LayoutDesk();
        Check(desk.Keeps.LoadSession && !desk.Keeps.HasSession, "the switch is not on by default, or a session layout is there before one is set");
        string left = LayoutKeeps.SampleSession(desk.Presets)!;
        Check(left != desk.Presets.Stored[LayoutKeeps.SampleLayout] && LayoutKeeps.ArrangementReason(left) == null, "the sample session's layout is the preset or not legal");
        Equal(desk.Keeps.SetSession(LayoutKeeps.SampleLayout, left), null, "the sample session's layout");
        Equal(desk.Keeps.SetSession("solve", "{\"docks\":{}}"), "the stored arrangement cannot be read: pair: missing in arrangement", "a session layout that fails its check");
        Sequence(desk.Keeps.SessionLayouts, new[] { "gallery" }, "the layouts the session holds");
        Check(desk.Select("solve") && desk.Said == null && !desk.Rearranged, "a layout the session holds nothing for said something");
        Check(desk.Select("gallery") && desk.Rearranged, "the session's layout did not take effect");
        Equal(desk.Said, "Gallery: the session's layout is loaded; Reset restores the layout's own", "the one notice");
        var shown = new FrameModel(); shown.Apply(left); Equal(desk.Model.Store(), shown.Store(), "the arrangement in force");
        Check(desk.Model.Centre.Ratio == .4, "the sample session's Gallery does not give the views more room");
        Check(desk.Select("solve") && desk.Select("gallery") && desk.Said == null && desk.Model.Store() == shown.Store(), "coming back said it again or lost the arrangement");
        Check(desk.Reset() && !desk.Rearranged && desk.Select("solve") && desk.Select("gallery") && desk.Said == null && !desk.Rearranged, "after Reset the session's layout came back");
        // The switch.
        Equal(LayoutKeeps.SwitchOf("session:on"), true, "on"); Equal(LayoutKeeps.SwitchOf("session:off"), false, "off"); Equal(LayoutKeeps.SwitchOf("session:maybe"), null, "neither");
        var off = new LayoutDesk(); off.Keeps.SetSession(LayoutKeeps.SampleLayout, left);
        Equal(off.Keeps.SwitchReason("session:on"), "Load the session's layout is on already", "the switch set to what it is"); Equal(off.Keeps.SwitchReason("session:maybe"), LayoutKeeps.SwitchWords, "an argument that is neither");
        Equal(off.Keeps.SwitchReason("session:off"), null, "turning the switch off");
        int changes = 0; off.Keeps.Changed += () => changes++;
        Equal(off.Keeps.SetLoadSession(false), "Load the session's layout: off; a layout opens at its own arrangement", "what turning it off says");
        Check(changes == 1 && !off.Keeps.LoadSession, "the switch did not change");
        Check(off.Select("solve") && off.Select("gallery") && off.Said == null && !off.Rearranged, "with the switch off the session's layout took effect");
        Equal(off.Keeps.SetLoadSession(true), "Load the session's layout: on; a layout first opens as the session left it", "what turning it on says");
        Check(off.Select("solve") && off.Select("gallery") && off.Said == null && !off.Rearranged, "a layout that was open already took the session's layout later");
    }

    // C1 (D03-C-18, D03-C-02): the dump's anchors are the strip's anchors as the view's own projection places them, in
    // name order, each with the slot its position stands for; a view that draws nothing, or no projection, lists none;
    // listing them changes nothing.
    private static void D03CAnchorPlacesFollowTheStrip()
    {
        var demo = new SolvingDemo(Atlas);
        SolvingState state = demo.State;
        var project = CoreModel.Projector(() => CoreView.Default(1.5));
        var (target, a, b, wanted) = (state.Target, state.BufferA, state.BufferB, state.WantedAt);
        var listed = CoreModel.AnchorPlaces(state, project);
        var drawn = StripAnchors.Of(state, project);
        Check(drawn.Count > 0, "the sample strip draws no anchor in the default view");
        Equal(string.Join(",", listed.Select(anchor => anchor.Name)), string.Join(",", drawn.Keys.OrderBy(k => k, StringComparer.Ordinal)), "the listed anchors");
        foreach (var anchor in listed)
        {
            var (x, y, onPiece) = drawn[anchor.Name];
            Check(anchor.X == x && anchor.Y == y && anchor.OnPiece == onPiece, $"{anchor.Name}: listed at {anchor.X}, {anchor.Y}, drawn at {x}, {y}");
            Check(anchor.X is >= 0 and <= 1 && anchor.Y is >= 0 and <= 1, $"{anchor.Name} is off the view");
            int? position = anchor.Name switch
            {
                "target" => state.Target, "buffer_a" => state.BufferA, "buffer_b" => state.BufferB, "wanted" => state.WantedAt,
                "next" => state.Next is { } next ? state.Where(next.Piece) : null, _ => null,
            };
            Check(position != null, $"{anchor.Name} has no position");
            Equal(anchor.Slot, CoreModel.Slot(state.Orbit, position!.Value), anchor.Name + "'s slot");
            Check(anchor.Slot is >= 0 and < CorePlaces.Slots, $"{anchor.Name} names slot {anchor.Slot}");
        }
        if (state.Target is int t && project(state.Orbit, t) != null)
            Check(listed.Any(anchor => anchor.Name == "target"), "the Target's anchor is drawn but not listed");
        Check(CoreModel.AnchorPlaces(state, null).Count == 0, "anchors are listed with no projection");
        Check(CoreModel.AnchorPlaces(state, CoreModel.Projector(() => null)).Count == 0, "anchors are listed for a view that is not drawn");
        Check(CoreModel.AnchorPlaces(state, CoreModel.Projector(() => new CoreView(CoreView.Identity, .76, .82, 1.18, 400, 1))).Count == 0,
            "anchors are listed off the pane");
        Check(state == demo.State && state.Target == target && state.BufferA == a && state.BufferB == b && state.WantedAt == wanted,
            "listing the anchors changed the strip");
    }

    private static HopfChart? hopfChart;
    private static HopfChart Hopf => hopfChart ??= HopfChart.Load(Path.Combine(Root, "tools/looklab/fixtures/hopf-rings.json"));
    private static readonly double[] Still = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };

    // C2 (D03-C-12): the chart reads each cell's ring and half-step from the ring file the shell sends as Global's
    // layout, every ring holds 30 cells, and a file of another shape is refused by name.
    private static void D03CHopfChartReadsTheRingFile()
    {
        using var file = JsonDocument.Parse(File.ReadAllText(Path.Combine(Root, "tools/looklab/fixtures/hopf-rings.json")));
        var ringOf = file.RootElement.GetProperty("ringOf").EnumerateArray().Select(v => v.GetInt32()).ToArray();
        var halves = file.RootElement.GetProperty("halfStep").EnumerateArray().Select(v => v.GetInt32()).ToArray();
        for (int cell = 0; cell < HopfChart.Cells; cell++)
            Check(Hopf.RingOf(cell) == ringOf[cell] && Hopf.HalfStep(cell) == halves[cell], $"cell {cell}: ring {Hopf.RingOf(cell)}, half-step {Hopf.HalfStep(cell)}");
        foreach (var ring in Enumerable.Range(0, HopfChart.Rings))
            Equal(Enumerable.Range(0, HopfChart.Cells).Count(cell => Hopf.RingOf(cell) == ring), 30, $"ring {ring}'s cells");
        string good = File.ReadAllText(Path.Combine(Root, "tools/looklab/fixtures/hopf-rings.json"));
        foreach (var (bad, why) in new[]
        {
            (good.Replace("magic600-look-hopf-rings", "magic600-look-other"), "another format"),
            ("{\"format\": \"hopf\", \"J\": [0, 1, 0], \"K\": [0, 0, 1, 0], \"rings\": []}", "three numbers for J"),
        })
        {
            bool refused = false;
            try { HopfChart.Parse(bad); } catch (InvalidDataException) { refused = true; }
            Check(refused, "a ring file with " + why + " was read");
        }
    }

    // C2: a cell's centre lands where the core's chart puts it. On the ring sheet the centre sits at its half-step's
    // column and its ring's row; on the rings each ring's 30 centres lie on one circle of radius 0.28 x 2.62 about their
    // mean, and the 3D spin turns the rings without changing their size.
    private static void D03CHopfChartPlacesCellsOnTheirRings()
    {
        var sheet = Hopf.For(CoreModel, true, Still);
        for (int cell = 0; cell < HopfChart.Cells; cell += 7)
        {
            var (x, y, z) = sheet(cell, CoreModel.CellCentre(cell));
            double wantX = .6 * .68 * (Hopf.HalfStep(cell) / 2.0 - 14.75), wantY = -.6 * .57 * (Hopf.RingOf(cell) - 9.5);
            Check(Math.Abs(x - wantX) < 1e-6 && Math.Abs(y - wantY) < 1e-6 && Math.Abs(z) < 1e-6, $"cell {cell} on the sheet at {x}, {y}, {z}, not {wantX}, {wantY}, 0");
        }
        double[] turned = { 0, -1, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };
        var rings = Hopf.For(CoreModel, false, Still);
        var spun = Hopf.For(CoreModel, false, turned);
        var means = new List<(double X, double Y, double Z)>();
        for (int ring = 0; ring < HopfChart.Rings; ring++)
        {
            var cells = Enumerable.Range(0, HopfChart.Cells).Where(cell => Hopf.RingOf(cell) == ring).ToArray();
            var points = cells.Select(cell => rings(cell, CoreModel.CellCentre(cell))).ToArray();
            var mean = (X: points.Average(p => p.X), Y: points.Average(p => p.Y), Z: points.Average(p => p.Z));
            foreach (var (p, cell) in points.Zip(cells))
            {
                double r = Math.Sqrt((p.X - mean.X) * (p.X - mean.X) + (p.Y - mean.Y) * (p.Y - mean.Y) + (p.Z - mean.Z) * (p.Z - mean.Z));
                Check(Math.Abs(r - .28 * 2.62) < 1e-6, $"cell {cell} lies {r} from ring {ring}'s centre, not {.28 * 2.62}");
                var q = spun(cell, CoreModel.CellCentre(cell));
                Check(Math.Abs(q.X + p.Y) < 1e-9 && Math.Abs(q.Y - p.X) < 1e-9 && Math.Abs(q.Z - p.Z) < 1e-9, $"cell {cell}: the spin did not turn its place");
            }
            Check(means.All(m => Math.Abs(m.X - mean.X) + Math.Abs(m.Y - mean.Y) + Math.Abs(m.Z - mean.Z) > 1e-3), $"ring {ring} shares its centre with another ring");
            means.Add(mean);
        }
    }

    // C2: the strip's anchors are drawn in every Global mode: the chain, the rings and the sheet, each placed by its own
    // projection, so the chart moves them.
    private static void D03CAnchorsInEveryGlobalChart()
    {
        var state = new SolvingDemo(Atlas).State;
        var chain = CoreView.Default(1.5);
        var listed = new Dictionary<string, IReadOnlyList<AnchorPlace>>(StringComparer.Ordinal)
        {
            ["chain"] = CoreModel.AnchorPlaces(state, CoreModel.Projector(() => chain)),
            ["rings"] = CoreModel.AnchorPlaces(state, CoreModel.Projector(() => chain with { Chart = Hopf.For(CoreModel, false, Still) })),
            ["sheet"] = CoreModel.AnchorPlaces(state, CoreModel.Projector(() => chain with { Chart = Hopf.For(CoreModel, true, Still) })),
        };
        foreach (var (mode, anchors) in listed)
        {
            Check(anchors.Count > 0, $"no anchor is drawn on the {mode}");
            Check(anchors.All(a => a.X is >= 0 and <= 1 && a.Y is >= 0 and <= 1), $"an anchor is off the view on the {mode}");
        }
        var target = listed.ToDictionary(pair => pair.Key, pair => pair.Value.FirstOrDefault(a => a.Name == "target"));
        Check(target.Values.All(a => a != null), "the Target's anchor is missing in a chart");
        Check(Math.Abs(target["rings"]!.X - target["chain"]!.X) + Math.Abs(target["rings"]!.Y - target["chain"]!.Y) > 1e-6
            && Math.Abs(target["sheet"]!.X - target["rings"]!.X) + Math.Abs(target["sheet"]!.Y - target["rings"]!.Y) > 1e-6,
            "the chart does not move the Target's anchor");
    }

    // C3 (D03-C-11): under every focus layer a protection conflict stays fully visible (never dimmed or hidden), a member
    // stays drawn and every other piece is outside the pane; the rule reads its inputs and changes none of them.
    private static void D03CConflictsBreakThroughEveryFocusLayer()
    {
        const int pieces = 2000;
        var conflicts = new HashSet<int> { 3, 17, 640, 1999 };
        foreach (var (layer, index) in FocusLayers.Layers.Select((layer, index) => (layer, index)))
        {
            bool Member(int piece) => (piece * 7 + index) % 5 == 0;
            var outside = StatusPatterns.Outside(pieces, Member, conflicts.Contains);
            Equal(outside.Length, pieces, layer.Id + ": the mask's length");
            for (int piece = 0; piece < pieces; piece++)
            {
                bool want = !Member(piece) && !conflicts.Contains(piece);
                Check(outside[piece] == want, $"{layer.Id}: piece {piece} (member {Member(piece)}, conflict {conflicts.Contains(piece)}) outside {outside[piece]}");
            }
            Check(conflicts.All(piece => !outside[piece]), layer.Id + ": a conflict is dimmed or hidden");
        }
        Check(conflicts.SetEquals(new[] { 3, 17, 640, 1999 }), "the rule changed the conflicts");
        var none = StatusPatterns.Outside(pieces, _ => false, _ => false);
        Check(none.All(o => o), "with no member and no conflict every piece is outside");
    }

    private static StatusPatterns.SampleMap SampleMap => StatusPatterns.ReadSampleMap(Read("data/samples/d03/status-sample-map.json"), CorePlaces.Pieces);

    // C3 (D03-C-13): the sample status map is labelled as sample, names a sample state of the Jumble samples and lists
    // distinct valid pieces; a map without its label, with an empty or repeated list or a piece out of range is refused.
    private static void D03CSampleMapIsSampleDataOfABoundState()
    {
        var map = SampleMap;
        using (var states = JsonDocument.Parse(Read("data/samples/jumble/states.json")))
            Check(states.RootElement.GetProperty("states").EnumerateArray().Any(row => row.GetProperty("state").GetString() == map.State),
                $"the map names {map.State}, which is not a Jumble sample state");
        Check(map.Moves.Count > 0 && map.Stale.Length > 0, "the map names no pieces");
        string good = Read("data/samples/d03/status-sample-map.json");
        foreach (var (bad, why) in new[]
        {
            (good.Replace("\"sample\": true", "\"sample\": false"), "no sample label"),
            (good.Replace("magic600-d03-status-sample/1", "magic600-status-fixture/1"), "another format"),
            ("{\"format\": \"magic600-d03-status-sample/1\", \"sample\": true, \"state\": \"wj-ia-300\", \"moves\": [[1, 1]], \"stale\": [2]}", "a repeated piece"),
            ("{\"format\": \"magic600-d03-status-sample/1\", \"sample\": true, \"state\": \"wj-ia-300\", \"moves\": [[]], \"stale\": [2]}", "an empty move"),
            ("{\"format\": \"magic600-d03-status-sample/1\", \"sample\": true, \"state\": \"wj-ia-300\", \"moves\": [[177120]], \"stale\": [2]}", "a piece out of range"),
            ("{\"format\": \"magic600-d03-status-sample/1\", \"sample\": true, \"state\": \"\", \"moves\": [[1]], \"stale\": [2]}", "no state"),
        })
        {
            bool refused = false;
            try { StatusPatterns.ReadSampleMap(bad, CorePlaces.Pieces); } catch (InvalidDataException) { refused = true; }
            Check(refused, "a sample map with " + why + " was read");
        }
    }

    // C3 (D03-C-13, D03-P-10 part): the sample draft's preview feeds the patterns as the repair's does. Ready: its moves'
    // pieces move; at a prefix the prefix's pieces are an unchecked prefix; stale: the map's stale pieces; impossible,
    // refused, empty or none: nothing. The feed reads the preview and changes nothing.
    private static void D03CSampleDraftFeedsUncheckedAndStale()
    {
        var map = SampleMap;
        const int pieces = CorePlaces.Pieces;
        Preview Draft(PreviewStatus status, int moves, bool wholeOnly = false) =>
            new(1, "draft", "draft", Enumerable.Range(0, moves).Select(i => "R" + i).ToArray(), status, null, Array.Empty<OrbitEffect>(), "")
            { WholeOnly = wholeOnly };
        int[] On(byte[]? mask) => mask == null ? Array.Empty<int>() : Enumerable.Range(0, pieces).Where(p => mask[p] > 0).ToArray();
        int[] Union(int moves) => Enumerable.Range(0, moves).SelectMany(i => map.Moves[i % map.Moves.Count]).Distinct().OrderBy(p => p).ToArray();

        Check(StatusPatterns.SampleFeed(map, null, 0, pieces) == default, "no preview fed the patterns");
        var whole = Draft(PreviewStatus.Ready, 3);
        var fed = StatusPatterns.SampleFeed(map, whole, 3, pieces);
        Check(On(fed.Moving).SequenceEqual(Union(3)) && fed.Unchecked == null && fed.Stale == null, "a whole ready preview does not move its moves' pieces only");
        var prefix = StatusPatterns.SampleFeed(map, whole, 1, pieces);
        Check(On(prefix.Unchecked).SequenceEqual(Union(1)) && On(prefix.Moving).SequenceEqual(Union(3)) && prefix.Stale == null,
            "a prefix does not mark its own moves' pieces as an unchecked prefix");
        Check(StatusPatterns.SampleFeed(map, whole, 0, pieces).Unchecked == null, "the scrub at the start marks a prefix");
        Check(StatusPatterns.SampleFeed(map, Draft(PreviewStatus.Ready, 3, wholeOnly: true), 1, pieces).Unchecked == null, "a whole-only preview marks a prefix");
        var stale = StatusPatterns.SampleFeed(map, Draft(PreviewStatus.Stale, 3), 1, pieces);
        Check(On(stale.Stale).SequenceEqual(map.Stale.OrderBy(p => p)) && stale.Moving == null && stale.Unchecked == null, "a stale preview does not mark the stale pieces only");
        foreach (var status in new[] { PreviewStatus.Impossible, PreviewStatus.Refused })
            Check(StatusPatterns.SampleFeed(map, Draft(status, 2), 1, pieces) == default, status + " fed the patterns");
        Check(StatusPatterns.SampleFeed(map, Draft(PreviewStatus.Ready, 0), 0, pieces) == default, "an empty preview fed the patterns");
        // Through the shared status rule, a prefix shows as the unchecked prefix and not as a preview.
        var statuses = StatusPatterns.PreviewStatuses(pieces, Array.Empty<int>(), null, prefix);
        Check(statuses[StatusPatterns.UncheckedPrefix - 1]!.SequenceEqual(Union(1)) && statuses[StatusPatterns.Preview - 1] == null,
            "the prefix's feed does not draw as the unchecked prefix pattern");
        Check(whole.Status == PreviewStatus.Ready && whole.Moves.Count == 3, "the feed changed the preview");
    }

    // C5 (D03-F-02 part): the status line's head names the sticker under the pointer in the inspector's words; the
    // host's own word for a view (not drawn) wins; with nothing under the pointer the line says nothing is hovered.
    private static void D03CStatusLineNamesTheHoveredSticker()
    {
        Equal(StatusLine.PickName(12, 900, 2), "piece 12 · sticker 900 · cell C3", "a hovered sticker's name");
        Equal(StatusLine.PickName(12, 900, null), "piece 12 · sticker 900 · off lattice", "an off-lattice sticker's name");
        Equal(StatusLine.PickName(7, 41, 0), new PieceInspection(7, 41, 0, false, null).Line, "the inspector's words");
        string hovered = StatusLine.Compose(StatusLine.Hovered(null, StatusLine.PickName(7, 41, 0)), new[] { "J K L: twist" }, "revision 3");
        Check(hovered.StartsWith("piece 7 · sticker 41 · cell C1" + StatusLine.Separator, StringComparison.Ordinal), "the line does not open with the hover: " + hovered);
        Equal(StatusLine.Hovered("not drawn", StatusLine.PickName(7, 41, 0)), "not drawn", "the host's word for the view");
        Check(StatusLine.Compose(StatusLine.Hovered(null, null), Array.Empty<string>(), null).StartsWith("nothing hovered", StringComparison.Ordinal),
            "with nothing hovered the line does not say so");
    }

    // C7 (D03-C-04 part): camera.link is a draft row with no key and the link mark's own words; on and off set the link,
    // no argument toggles it, any other argument is refused with Explore's words for the same rule; the mark follows.
    private static void D03CCameraLinkRowSwitchesTheLink()
    {
        Equal(ViewLink.Next(true, null), (bool?)false, "no argument toggles a linked rotation");
        Equal(ViewLink.Next(false, null), (bool?)true, "no argument toggles an unlinked rotation");
        foreach (bool from in new[] { true, false })
        {
            Equal(ViewLink.Next(from, "on"), (bool?)true, "on links");
            Equal(ViewLink.Next(from, "true"), (bool?)true, "true links");
            Equal(ViewLink.Next(from, "off"), (bool?)false, "off unlinks");
            Equal(ViewLink.Next(from, "false"), (bool?)false, "false unlinks");
            Equal(ViewLink.Next(from, "sideways"), (bool?)null, "a wrong argument is not refused");
        }
        Check(ViewLink.ArgumentReason(null) == null && ViewLink.ArgumentReason("off") == null, "a good argument is refused");
        Equal(ViewLink.ArgumentReason("sideways"), ExploreState.ArgumentReason("sideways"), "the refusal's words");
        Equal(ViewLink.Of(true)!.Text, ViewLink.Linked, "the linked mark's word");
        Equal(ViewLink.Of(false)!.Text, ViewLink.Unlinked, "the unlinked mark's word");
        Check(ViewLink.Of(false)!.Glyph == ViewLink.Of(true)!.Glyph, "the mark changes its glyph with the link");
        // C24 (ADR-D01.41; D03-C-04): where a host answers a click on the mark, the tooltip ends with what the click
        // does, and nothing else of the mark changes; a host that answers none has the tooltip it had.
        foreach (bool linked in new[] { true, false })
        {
            LinkMark plain = ViewLink.Of(linked)!, same = ViewLink.Of(linked, false)!, clicked = ViewLink.Of(linked, true)!;
            Equal(same, plain, "the mark with no click");
            Equal(clicked.Tip, plain.Tip + (linked ? ViewLink.ClickUnlinks : ViewLink.ClickLinks), "the tooltip where the mark takes a click");
            Equal(clicked with { Tip = plain.Tip }, plain, "the click changed more than the tooltip");
            Check(!plain.Tip.Contains("Click", StringComparison.Ordinal), "a mark that takes no click names one");
        }
        Equal(ViewLink.ClickUnlinks, " Click to unlink.", "what a click on a linked mark does");
        Equal(ViewLink.ClickLinks, " Click to link.", "what a click on an unlinked mark does");
        Check(ViewLink.Of(null, true) == null, "a host with no Local view shows a link mark");
        using var rows = JsonDocument.Parse(Read("data/design/command-rows-d03.json"));
        var row = rows.RootElement.GetProperty("commands").EnumerateArray().Single(r => r.GetProperty("id").GetString() == ViewLink.Row);
        Check(!row.TryGetProperty("key", out _) && !row.TryGetProperty("keys", out _), "camera.link carries a default key");
    }

    // C6 (D03-P-11): the shell's input echo names its colours, with exactly the values it has always drawn (a black
    // backdrop at 0.75, white text), with D02 on or off and with or without the chrome.
    private static void ShellEchoKeepsItsColours()
    {
        var (back, backAlpha) = EchoColours.Of(EchoColours.Backdrop);
        var (text, textAlpha) = EchoColours.Of(EchoColours.Text);
        Check(back == new Rgb(0, 0, 0) && backAlpha == 0.75f, "the echo's backdrop changed: " + back + " at " + backAlpha);
        Check(text == new Rgb(1, 1, 1) && textAlpha == 1f, "the echo's text colour changed: " + text + " at " + textAlpha);
        bool refused = false;
        try { EchoColours.Of("echo.other"); } catch (ArgumentOutOfRangeException) { refused = true; }
        Check(refused, "the echo answers a colour it does not have");
    }

    // The LV3 card's view.residuals: no argument names the working orbit; O07 or 7 names orbit 7; an orbit outside the
    // atlas is refused with the orbit switch's own words, and nothing else is.
    private static void D03CResidualsRowOpensTheOrbitsCell()
    {
        Equal(ResidualsView.Orbit(12, null), (int?)12, "no argument: the working orbit");
        Equal(ResidualsView.Orbit(12, "O07"), (int?)7, "O07");
        Equal(ResidualsView.Orbit(12, "7"), (int?)7, "7");
        Equal(ResidualsView.Orbit(12, "O34"), (int?)(OrbitAtlas.Count - 1), "the last orbit");
        foreach (string bad in new[] { "O35", "O99", "-1", "seven", "" })
        {
            Equal(ResidualsView.Orbit(12, bad), (int?)null, "orbit " + bad);
            Equal(ResidualsView.ArgumentReason(bad), ResidualsView.NoOrbit, "the refusal of " + bad);
        }
        Check(ResidualsView.ArgumentReason(null) == null && ResidualsView.ArgumentReason("O07") == null, "a good argument is refused");
        var demo = new SolvingDemo(Atlas);
        Equal(demo.SwitchOrbit("O99"), ResidualsView.NoOrbit, "the orbit switch's own words");
    }

    // C8 (ADR-D03.21, .27; T3-Q1 (A), T2-Q5 (1); D03-C-14, the view half): the block map as a view draws it. Global
    // outlines only the active block and gives every other block one anchor, on its first member the view shows; Local
    // outlines each block it shows a member of and anchors none. A mark sits on the position that holds its piece now.
    // The map reads the state and changes nothing, and with no projection it draws nothing.
    private static void D03C8TheBlockMapInTheViews()
    {
        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State; int orbit = state.Orbit;
        IReadOnlyDictionary<int, int> displaced = state.Displaced(orbit);
        Check(displaced.Count > 0, "the sample state has no displaced piece");
        KeyValuePair<int, int> moved = displaced.First(); int away = moved.Value, at = moved.Key;
        int[] still = Enumerable.Range(0, state.Facts.Pieces).Where(piece => !displaced.ContainsKey(piece) && !displaced.Values.Contains(piece)).Take(5).ToArray();
        Equal(still.Length, 5, "the sample orbit's pieces at home");
        Equal(BlockPlaces.Where(state, orbit, away), at, "a displaced piece's position");
        Equal(BlockPlaces.Where(state, orbit, still[0]), still[0], "a home piece's position");

        // A view that shows the working orbit, apart from two positions.
        var hidden = new HashSet<int> { still[1], still[3] };
        (double X, double Y) Place(int position) => (position / 20000.0, .25 + position / 40000.0);
        Func<int, int, (double X, double Y)?> project = (o, position) =>
        {
            if (o != orbit || hidden.Contains(position)) return null;
            return Place(position);
        };
        var set = new BlockSet(state.Atlas);
        Block corner = set.Define("Corner block", orbit, away, still[0]), edge = set.Define("Edge block", orbit, still[1], still[2]);
        set.Define("Lost block", orbit, still[3]);
        Block home = set.Home(orbit);
        Equal(set.Add(home, orbit, still[4]), null, "the Home block's piece");
        string before = TruthText.Write(state, false);

        // Global, with the Corner block active: its two members outlined, then one anchor for each other block the view
        // shows a member of. The Edge block's first member is hidden, so its anchor sits on the second; the Lost block has none.
        IReadOnlyList<BlockMark> inGlobal = BlockPlaces.Of(set.Global(corner), state, project);
        Sequence(inGlobal.Select(mark => (mark.Block, mark.Outlined, mark.Piece)),
            new[] { ("Corner block", true, away), ("Corner block", true, still[0]), ("Edge block", false, still[2]), (home.Name, false, still[4]) }, "Global's marks");
        Sequence(inGlobal.Select(mark => (mark.X, mark.Y)), new[] { Place(at), Place(still[0]), Place(still[2]), Place(still[4]) }, "the marks' places");
        Sequence(inGlobal.Select(mark => mark.Kind), new[] { BlockKind.Named, BlockKind.Named, BlockKind.Named, BlockKind.Home }, "the marks' kinds");
        // With the Home block active (the default), it alone is outlined.
        IReadOnlyList<BlockMark> byDefault = BlockPlaces.Of(set.Global(set.Active(null, orbit)), state, project);
        Sequence(byDefault.Select(mark => (mark.Block, mark.Outlined, mark.Piece)),
            new[] { (home.Name, true, still[4]), ("Corner block", false, away), ("Edge block", false, still[2]) }, "Global's marks by default");

        // Local: every block it shows a member of is outlined, by the members it shows; none is anchored.
        IReadOnlyList<BlockMark> inLocal = BlockPlaces.Of(set.Local((o, piece) => project(o, BlockPlaces.Where(state, o, piece)) != null), state, project);
        Sequence(inLocal.Select(mark => (mark.Block, mark.Outlined, mark.Piece)),
            new[] { ("Corner block", true, away), ("Corner block", true, still[0]), ("Edge block", true, still[2]), (home.Name, true, still[4]) }, "Local's marks");

        // One box for each outlined block, round its members' places; a block of one shown member has a box of no size.
        IReadOnlyList<BlockBox> boxes = BlockPlaces.Boxes(inGlobal);
        Equal(boxes.Count, 1, "Global's outlines");
        (double X, double Y) a = Place(at), b = Place(still[0]);
        Equal(boxes[0], new BlockBox("Corner block", BlockKind.Named, Math.Min(a.X, b.X), Math.Min(a.Y, b.Y), Math.Abs(a.X - b.X), Math.Abs(a.Y - b.Y)), "the Corner block's box");
        Sequence(BlockPlaces.Boxes(inLocal).Select(box => (box.Block, box.Width == 0 && box.Height == 0)),
            new[] { ("Corner block", false), ("Edge block", true), (home.Name, true) }, "Local's outlines");

        // No projection, no map; and the map changed nothing.
        Equal(BlockPlaces.Of(set.Global(corner), state, null).Count, 0, "a view with no projection");
        Equal(TruthText.Write(state, false), before, "the block map changed the state");

        // Each kind draws ADR-D01.77's outline placeholder, and the layer draws with those alone.
        foreach (BlockKind kind in new[] { BlockKind.Home, BlockKind.Named })
            Check(InstrumentPlaceholders.Resolve(BlockPlaces.Role(kind)) is { Form: PlaceholderForm.Outline }, kind + " has no outline placeholder");
        string layer = Read("app/Chrome/Ui/BlockLayer.cs");
        Check(layer.Contains("InstrumentGlyphs.Outline(this, region, BlockPlaces.Role(box.Kind), t);", StringComparison.Ordinal)
            && layer.Contains("BlockPlaces.Role(mark.Kind), t);", StringComparison.Ordinal), "the layer does not draw the placeholders");
    }

    // C9 (ADR-D03.24 to .26; T2-K2 (o)): the state arrow's six cases, read from the tuple and from one view's two points.
    // The numbers are binary fractions, so "at L_min" and "at the band" are exact.
    private static readonly ArrowMetrics D03C9Metrics = new(1024, 512, 32);
    private static SeenPoint D03C9At(double x, double y, double depth = 5) => new(PlaceKind.Placed, x, y, depth);
    private static SeenPoint D03C9Out(double x, double y) => new(PlaceKind.Outside, x, y, 5);
    private static SolvingState D03C9State()
    {
        SolvingState state = new SolvingDemo(Atlas).State;
        Check(state.Target is int && state.WantedAt is int && state.WantedAt != state.Target && state.Problems().Count == 0,
            "the sample tuple is not a valid tuple with the Wanted piece away from the Target");
        return state;
    }

    private static void D03C9TheSixCases()
    {
        SolvingState state = D03C9State();
        ArrowDrawing Draw(SeenPoint wanted, SeenPoint target, ArrowMetrics? metrics = null) => StateArrow.Of(state, false, wanted, target, metrics ?? D03C9Metrics);
        bool Empty(ArrowDrawing d) => !d.HasArrow && d.Tail == null && d.Head == null && d.Mark == null && d.MarkAt == null;

        // (b) Apart: the arrow, its tail at the Wanted piece's place and its head at the Target. Exactly L_min is apart.
        ArrowDrawing apart = Draw(D03C9At(.25, .5), D03C9At(.75, .5));
        Check(apart.Case == ArrowCase.Apart && apart.HasArrow && apart.Tail == (.25, .5) && apart.Head == (.75, .5) && apart.Mark == null && apart.MarkAt == null, "apart: " + apart);
        Equal(apart.Derived, state.WantedDerived, "the arrow says whether the Wanted piece is derived");
        Equal(Draw(D03C9At(.5, .5), D03C9At(.53125, .5)).Case, ArrowCase.Apart, "two points L_min apart");
        Equal(Draw(D03C9At(.5, .5), D03C9At(.5, .5625)).Case, ArrowCase.Apart, "two points L_min apart down the pane");

        // (c) Overlapping: below L_min, the overlap mark at the Target and no arrow, never an empty or headless one.
        ArrowDrawing over = Draw(D03C9At(.5, .5), D03C9At(.515625, .5));
        Check(over.Case == ArrowCase.Overlapping && !over.HasArrow && over.Tail == null && over.Head == null && over.Mark == StateArrow.OverlapUnsigned && over.MarkAt == (.515625, .5), "overlapping: " + over);
        // The sign needs the two depths to differ by at least the margin. Toward: the Target is nearer the viewer.
        var half = D03C9Metrics with { DepthMargin = .5 };
        Equal(Draw(D03C9At(.5, .5, 5), D03C9At(.515625, .5, 4.5), half).Mark, StateArrow.OverlapToward, "the Target nearer by the margin");
        Equal(Draw(D03C9At(.5, .5, 5), D03C9At(.515625, .5, 5.5), half).Mark, StateArrow.OverlapAway, "the Target farther by the margin");
        Equal(Draw(D03C9At(.5, .5, 5), D03C9At(.515625, .5, 4.75), half).Mark, StateArrow.OverlapUnsigned, "the Target nearer by less than the margin");
        Equal(Draw(D03C9At(.5, .5, 5), D03C9At(.515625, .5, 5.25), half).Mark, StateArrow.OverlapUnsigned, "the Target farther by less than the margin");
        // Two ends that share a 3D point, and differ only along the 4D projection ray, are unsigned.
        Equal(Draw(D03C9At(.5, .5, 5), D03C9At(.5, .5, 5)).Mark, StateArrow.OverlapUnsigned, "two ends at one 3D point");
        Check(StateArrow.DepthMargin > 0 && StateArrow.Band == 1.25, "the tuned values");

        // (d) One end outside the pane: the arrow runs from the placed end to the pane's edge toward the other end, and
        // the outside end carries the directed outside mark.
        ArrowDrawing off = Draw(D03C9At(.5, .5), D03C9Out(1.5, .5));
        Check(off.Case == ArrowCase.OutsidePane && off.Tail == (.5, .5) && off.Head == (1, .5) && off.Mark == StateArrow.OutsideDirected && off.MarkAt == (1, .5), "the Target outside: " + off);
        ArrowDrawing from = Draw(D03C9Out(-.5, .25), D03C9At(.5, .75));
        Check(from.Case == ArrowCase.OutsidePane && from.Tail == (0, .5) && from.Head == (.5, .75) && from.Mark == StateArrow.OutsideDirected && from.MarkAt == (0, .5), "the Wanted piece outside: " + from);
        // Where the run to the edge is too short for a shaft and a head, the mark stands alone at the edge.
        ArrowDrawing brief = Draw(D03C9At(.984375, .5), D03C9Out(1.5, .5));
        Check(brief.Case == ArrowCase.OutsidePane && !brief.HasArrow && brief.Tail == null && brief.Head == null && brief.Mark == StateArrow.OutsideDirected && brief.MarkAt == (1, .5), "a short run to the edge: " + brief);

        // (e) One end with no projection: the undirected outside mark at the placed end, and no arrow.
        ArrowDrawing lost = Draw(D03C9At(.25, .5), SeenPoint.None);
        Check(lost.Case == ArrowCase.NoProjection && !lost.HasArrow && lost.Mark == StateArrow.OutsideUndirected && lost.MarkAt == (.25, .5), "the Target with no projection: " + lost);
        ArrowDrawing lostTail = Draw(SeenPoint.None, D03C9At(.75, .5));
        Check(lostTail.Case == ArrowCase.NoProjection && !lostTail.HasArrow && lostTail.Mark == StateArrow.OutsideUndirected && lostTail.MarkAt == (.75, .5), "the Wanted piece with no projection: " + lostTail);
        // With neither anchor placed the view draws nothing.
        Check(Draw(SeenPoint.None, SeenPoint.None) is { Case: ArrowCase.NoProjection } none && Empty(none), "neither end with a projection");
        Check(Draw(D03C9Out(1.5, .5), SeenPoint.None) is { Case: ArrowCase.NoProjection } mixed && Empty(mixed), "one end outside and one with no projection");
        Check(Draw(D03C9Out(1.5, .5), D03C9Out(-.5, .5)) is { Case: ArrowCase.OutsidePane } both && Empty(both), "both ends outside the pane");

        // (a) At the Target: no arrow and no mark, wherever the two points are.
        int home = Enumerable.Range(0, state.Facts.Pieces).First(p => state.Occupant(p) == p && p != state.BufferA && p != state.BufferB);
        int? keptTarget = state.Target;
        state.SetFrame(TargetFrameKind.Home); state.Target = home;
        Check(state.WantedAt == home && state.Problems().Count == 0, "a piece at home is not the Wanted piece at the Target");
        foreach (var (w, t) in new[] { (D03C9At(.25, .5), D03C9At(.75, .5)), (D03C9At(.5, .5), D03C9At(.5, .5)), (D03C9At(.5, .5), SeenPoint.None), (D03C9Out(1.5, .5), D03C9At(.5, .5)) })
            Check(Draw(w, t) is { Case: ArrowCase.AtTarget } at && Empty(at), "at the Target something is drawn");

        // (f) No relation: the tuple unset, invalid, or with an unknown Target frame. Nothing is drawn.
        state.Target = null;
        Check(Draw(D03C9At(.25, .5), D03C9At(.75, .5)) is { Case: ArrowCase.NoRelation } unset && Empty(unset), "an unset Target draws something");
        state.Target = state.BufferA;
        Check(state.Problems().Count > 0 && Draw(D03C9At(.25, .5), D03C9At(.75, .5)) is { Case: ArrowCase.NoRelation } invalid && Empty(invalid), "an invalid tuple draws something");
        state.Target = null; state.SetFrame(TargetFrameKind.Captured); state.Target = keptTarget;
        Check(state.Problems().Count > 0 && Draw(D03C9At(.25, .5), D03C9At(.75, .5)) is { Case: ArrowCase.NoRelation } frame && Empty(frame), "a Captured frame with no capture draws something");
    }

    // C9: a view that has entered (c) returns to (b) only above 1.25 L_min. The memory is cleared at a commit and when
    // the view's chart or pane changes; a turn of the camera keeps it.
    private static void D03C9TheBandAndItsMemory()
    {
        SolvingState state = D03C9State();
        var memory = new ArrowMemory(); memory.At(7, "plain", "global 1024x512");
        ArrowCase At(double pixels, ArrowMemory? with) => StateArrow.Of(state, false, D03C9At(.5, .5), D03C9At(.5 + pixels / 1024, .5), D03C9Metrics, with).Case;
        Equal(At(36, memory), ArrowCase.Apart, "36 px before any overlap");
        Check(!memory.Overlapping, "the memory starts in (c)");
        Equal(At(24, memory), ArrowCase.Overlapping, "24 px");
        Check(memory.Overlapping, "entering (c) is not remembered");
        Equal(At(36, memory), ArrowCase.Overlapping, "36 px after an overlap: inside the band");
        Equal(At(40, memory), ArrowCase.Overlapping, "exactly 1.25 L_min after an overlap");
        Equal(At(41, memory), ArrowCase.Apart, "above 1.25 L_min");
        Check(!memory.Overlapping, "leaving (c) is not remembered");
        Equal(At(36, memory), ArrowCase.Apart, "36 px after leaving the band");
        // Without a memory there is no band.
        Equal(At(24, null), ArrowCase.Overlapping, "24 px with no memory");
        Equal(At(36, null), ArrowCase.Apart, "36 px with no memory");

        // The same revision, chart and pane keep the memory, as a turn of the camera does.
        Equal(At(24, memory), ArrowCase.Overlapping, "24 px again");
        memory.At(7, "plain", "global 1024x512");
        Equal(At(36, memory), ArrowCase.Overlapping, "the memory was dropped with nothing changed");
        // A commit clears it.
        memory.At(8, "plain", "global 1024x512");
        Check(!memory.Overlapping, "a commit kept the memory");
        Equal(At(36, memory), ArrowCase.Apart, "36 px after a commit");
        // A change of chart clears it, and so does a change of pane.
        Equal(At(24, memory), ArrowCase.Overlapping, "24 px at revision 8");
        memory.At(8, "rings", "global 1024x512");
        Equal(At(36, memory), ArrowCase.Apart, "36 px after a change of chart");
        Equal(At(24, memory), ArrowCase.Overlapping, "24 px under the rings");
        memory.At(8, "rings", "global 800x512");
        Equal(At(36, memory), ArrowCase.Apart, "36 px after a change of pane");
        Equal(At(24, memory), ArrowCase.Overlapping, "24 px in the new pane");
        memory.Clear();
        Equal(At(36, memory), ArrowCase.Apart, "36 px after the memory was cleared");
        // The other cases leave the memory as it is: only two placed ends enter or leave (c).
        Equal(At(24, memory), ArrowCase.Overlapping, "24 px once more");
        StateArrow.Of(state, false, D03C9At(.5, .5), SeenPoint.None, D03C9Metrics, memory);
        StateArrow.Of(state, false, D03C9At(.5, .5), D03C9Out(1.5, .5), D03C9Metrics, memory);
        StateArrow.Of(state, true, D03C9At(.25, .5), D03C9At(.75, .5), D03C9Metrics, memory);
        Check(memory.Overlapping, "a case without two placed ends changed the memory");
    }

    // C9 (ADR-D03.26): no case reads the residual, and the arrow's length states no quantity: the drawing carries no
    // length, and the same tuple draws the same whatever is left of the orbit.
    private static void D03C9NoCaseReadsTheResidual()
    {
        string source = Read("app/Chrome/Model/StateArrow.cs");
        foreach (string word in new[] { "Residual", "NotHome", "WrongBuffer", "Unfinished", "Orientation", "Displaced" })
            Check(!source.Contains(word, StringComparison.Ordinal), "the state arrow's model names " + word);
        Check(typeof(ArrowDrawing).GetProperties().All(p => !p.Name.Contains("Length", StringComparison.Ordinal) && !p.Name.Contains("Distance", StringComparison.Ordinal)), "the drawing carries a length");
        SolvingState state = D03C9State();
        (SeenPoint Wanted, SeenPoint Target)[] views =
        {
            (D03C9At(.25, .5), D03C9At(.75, .5)), (D03C9At(.5, .5), D03C9At(.515625, .5, 4)), (D03C9At(.5, .5), D03C9Out(1.5, .5)), (D03C9At(.5, .5), SeenPoint.None),
        };
        ArrowDrawing[] before = views.Select(v => StateArrow.Of(state, false, v.Wanted, v.Target, D03C9Metrics)).ToArray();
        OrbitResidual residual = state.Residual;
        residual.NotHome = (residual.NotHome ?? 0) + 40; residual.WrongBuffer = (residual.WrongBuffer ?? 0) + 3; residual.Orientation = (residual.Orientation ?? 0) + 9;
        residual.UnknownFrames = 2; residual.Protection |= ProtectionKinds.Orbit;
        Sequence(views.Select(v => StateArrow.Of(state, false, v.Wanted, v.Target, D03C9Metrics)), before, "the drawings after the residual changed");
        // The same two points draw the same in a pane twice the size: the case follows the screen, not a quantity.
        Equal(StateArrow.Of(state, false, D03C9At(.5, .5), D03C9At(.515625, .5), D03C9Metrics with { PaneWidth = 2048 }).Case, ArrowCase.Apart, "the same points in a wider pane");
    }

    // C9 (ADR-D03.24): where the strip shows numeral.undefined as a whole (ADR-D02.6), no arrow is drawn.
    private static void D03C9NoArrowWhereTheStripShowsUndefined()
    {
        SolvingState state = D03C9State();
        var offLattice = new JumbleState(true, false, null, 0, JumbleSessionKind.Solving);
        Check(JumbleNumerals.Undefined(offLattice) && !JumbleNumerals.Undefined(JumbleState.Off()) && !JumbleNumerals.Undefined(offLattice with { LatticeFlag = true }), "the strip's own switch");
        var memory = new ArrowMemory();
        foreach (var (w, t) in new[] { (D03C9At(.25, .5), D03C9At(.75, .5)), (D03C9At(.5, .5), D03C9At(.515625, .5)), (D03C9At(.5, .5), D03C9Out(1.5, .5)), (D03C9At(.5, .5), SeenPoint.None), (SeenPoint.None, SeenPoint.None) })
        {
            ArrowDrawing drawn = StateArrow.Of(state, JumbleNumerals.Undefined(offLattice), w, t, D03C9Metrics, memory);
            Check(drawn.Case == ArrowCase.NoRelation && !drawn.HasArrow && drawn.Tail == null && drawn.Head == null && drawn.Mark == null && drawn.MarkAt == null, "off the lattice something is drawn: " + drawn);
        }
        Check(!memory.Overlapping, "off the lattice the memory entered (c)");
        Check(StateArrow.Of(state, JumbleNumerals.Undefined(JumbleState.Off()), D03C9At(.25, .5), D03C9At(.75, .5), D03C9Metrics).HasArrow, "on the lattice the arrow is not drawn");
    }

    // C9: the placement tells a point outside the pane from a point with no projection, and gives each placed point's
    // depth. The anchors' own places are as they were.
    private static void D03C9PlacesTellOutsideFromNoProjection()
    {
        CoreView view = CoreView.Default(1.5);
        int[] slots = Enumerable.Range(0, CorePlaces.Cells).Where(c => c % 7 == 0).SelectMany(c => new[] { c * CorePlaces.StickersPerCell, c * CorePlaces.StickersPerCell + 200, c * CorePlaces.StickersPerCell + 432 }).ToArray();
        void Agrees(CoreView shown, string name)
        {
            foreach (int slot in slots)
            {
                var at = CoreModel.Place(slot, shown); SeenPoint seen = CoreModel.Seen(slot, shown);
                if (at is { } place) Check(seen.Placed && seen.X == place.X && seen.Y == place.Y, $"{name}: slot {slot} is placed at {place} and seen as {seen}");
                if (seen.Placed) Check(seen.X >= 0 && seen.X <= 1 && seen.Y >= 0 && seen.Y <= 1, $"{name}: slot {slot} is placed outside the pane: {seen}");
                if (seen.Kind == PlaceKind.Outside) Check(at == null && (seen.X < 0 || seen.X > 1 || seen.Y < 0 || seen.Y > 1), $"{name}: slot {slot} is outside at a place inside the pane: {seen}");
                if (seen.Kind != PlaceKind.None) Check(seen.Depth >= .05 && seen.Depth <= 100, $"{name}: slot {slot} has the depth {seen.Depth}");
            }
        }
        Agrees(view, "the default view");
        Check(slots.All(slot => CoreModel.Seen(slot, view).Kind != PlaceKind.None) && slots.Any(slot => CoreModel.Seen(slot, view).Placed), "the default view loses a point or places none");

        // Zoomed far in, a point still has a projection; it lands outside the pane.
        var zoomed = new CoreView(CoreView.Identity, .76, .82, 1.18, 400, 1);
        Agrees(zoomed, "zoomed in");
        Check(slots.All(slot => CoreModel.Seen(slot, zoomed).Kind != PlaceKind.None) && slots.Count(slot => CoreModel.Seen(slot, zoomed).Kind == PlaceKind.Outside) > slots.Length / 2, "zoomed in, the points are not outside the pane");
        // A panned view: a point the pan moves out of the pane is outside, with where it lands.
        var panned = view with { PanX = .9 };
        Agrees(panned, "panned");
        Check(slots.Any(slot => CoreModel.Seen(slot, panned).Kind == PlaceKind.Outside && CoreModel.Seen(slot, panned).X > 1), "the pan moves no point out to the right");

        // A focused view cuts what is outside its cap: no projection there.
        double[] pole = CoreModel.CellCentre(0);
        var focused = new CoreView(CoreView.Identity, .76, .82, 1.18, 1.15, 1.5, false, pole, .9);
        Agrees(focused, "focused");
        int far = Enumerable.Range(0, CorePlaces.Cells).First(c => CoreModel.CellCentre(c).Zip(pole, (a, b) => a * b).Sum() < 0);
        Equal(CoreModel.Seen(far * CorePlaces.StickersPerCell, focused), SeenPoint.None, "a slot outside the focus cap");
        Check(CoreModel.Seen(0, focused).Kind != PlaceKind.None, "a slot of the focus cell has no projection");

        // At or beyond the 4D eye a point has no projection for the arrow, although the picture places it.
        var close = new CoreView(CoreView.Identity, .76, .82, .5, 1.15, 1.5);
        Agrees(close with { D4 = 1.18 }, "the default shape");
        int past = slots.First(slot => CoreModel.Home(slot, .76)[3] >= .5), before = slots.First(slot => CoreModel.Home(slot, .76)[3] < .4);
        Equal(CoreModel.Seen(past, close), SeenPoint.None, "a slot beyond the 4D eye");
        Check(CoreModel.Seen(before, close).Kind != PlaceKind.None, "a slot before the 4D eye has no projection");
        Check(slots.All(slot => CoreModel.Home(slot, .76)[3] < 1.18), "a slot of the default shape is beyond the 4D eye");

        // The depth is the distance from the viewer: turning the picture over mirrors it about the viewer's 5.
        var over = new CoreView(new double[] { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1 }, .76, .82, 1.18, 1.15, 1.5);
        foreach (int slot in slots)
            if (CoreModel.Seen(slot, view) is { Kind: not PlaceKind.None } front && CoreModel.Seen(slot, over) is { Kind: not PlaceKind.None } back)
                Check(Math.Abs(front.Depth + back.Depth - 10) < 1e-9, $"slot {slot}: the depths {front.Depth} and {back.Depth} do not mirror");
        Check(slots.Select(slot => CoreModel.Seen(slot, view).Depth).Distinct().Count() > slots.Length / 2, "the depths do not tell the points apart");

        // The projection a host hands on: no view, or no such position, is no projection.
        Equal(CoreModel.Seer(() => null)(0, 0), SeenPoint.None, "a view that is not drawn");
        Equal(CoreModel.Seer(() => view)(0, -1), SeenPoint.None, "a position the orbit does not have");
        Equal(CoreModel.Seer(() => view)(0, 0), CoreModel.Seen(CoreModel.Slot(0, 0)!.Value, view), "a position's point");
    }

    // C10 (ADR-D03.23 to .25): what the arrow layer and the dump take from the model: a case's letter, a mark's plain
    // glyph, and a drawing moved from a pane's own places into the layer that holds the pane.
    private static void D03C10TheLettersTheMarksAndThePane()
    {
        Sequence(Enum.GetValues<ArrowCase>().Select(StateArrow.Letter), new[] { "a", "b", "c", "d", "e", "f" }, "the cases' letters");
        string[] marks = { StateArrow.OverlapUnsigned, StateArrow.OverlapToward, StateArrow.OverlapAway, StateArrow.OutsideDirected, StateArrow.OutsideUndirected };
        // Each mark's placeholder: the overlap mark's ring with a dot (toward), a cross (away) or neither; the outside
        // mark's bar with a chevron where it has a direction.
        Sequence(marks.Select(StateArrow.OverlapSign), new int?[] { 0, 1, -1, null, null }, "the overlap marks' signs");
        Sequence(marks.Select(StateArrow.OutsideHasDirection), new bool?[] { null, null, null, true, false }, "the outside marks' directions");
        Check(StateArrow.OverlapSign("mark.other") == null && StateArrow.OutsideHasDirection(null) == null, "a mark the arrow does not have");
        // The marks have no slot of their own yet: they draw in the arrow's role, which the design system has.
        Check(InstrumentPlaceholders.Resolve(StateArrow.Instrument) is { Form: PlaceholderForm.Arrow }, "arrow.state is not a placeholder arrow");
        Check(marks.All(mark => InstrumentPlaceholders.Resolve(mark) == null), "a mark has a placeholder of its own");

        // Local's layer covers its slot and the view draws in the slot's opening: a quarter in, half the size.
        var apart = new ArrowDrawing(ArrowCase.Apart, (0, 0), (1, 1), null, null, true);
        ArrowDrawing moved = StateArrow.In(apart, .25, .125, .5, .25);
        Check(moved.Case == ArrowCase.Apart && moved.Tail == (.25, .125) && moved.Head == (.75, .375) && moved.Mark == null && moved.MarkAt == null && moved.Derived, "moved: " + moved);
        var marked = new ArrowDrawing(ArrowCase.Overlapping, null, null, StateArrow.OverlapToward, (.5, .5), false);
        ArrowDrawing kept = StateArrow.In(marked, .25, .125, .5, .25);
        Check(kept.Tail == null && kept.Head == null && kept.Mark == StateArrow.OverlapToward && kept.MarkAt == (.5, .25), "a mark moved: " + kept);
        Equal(StateArrow.In(apart, 0, 0, 1, 1), apart, "a pane that fills its layer");
    }

    // C11 (ADR-D03.15; T2-Q1 (1); D03-C-01, C-05): a Local plan is one named preset. Setting it sets the framing, the
    // focus predicate, the class opacities and the orbit highlight together, and carries the pending overlay's switch;
    // the default plan puts each back.
    private static void D03C11APlanSetsItsPartsAndTheDefaultRestoresThem()
    {
        var layers = new FocusLayers(); layers.AddPredicate("focus.sample", "Sample focus", Numeral.Of(12));
        var framing = new LocalPlan(false);
        var plans = new LocalPlans(layers) { Framing = framing };
        int changed = 0; plans.Changed += () => changed++;
        Check(plans.AtDefault && plans.Mark == null && plans.RestoreReason(null) == LocalPlans.AlreadyDefault, "Local does not open in the default plan");
        var preset = new LocalPreset("Ring study", AutoFrame: false, Focus: "focus.sample",
            Opacities: new Dictionary<string, double> { ["cells"] = .4, ["axes"] = 0 }, Orbit: "O07", Pending: true);
        string? refusal = plans.Set(preset);
        Check(refusal == null, "the plan was refused: " + refusal);
        Check(!framing.AutoFrame, "the plan did not set the framing");
        Equal(layers.Focused, "focus.sample", "the plan's focus predicate");
        Equal(layers.ClassOpacity("cells"), .4, "the cells' amount"); Equal(layers.ClassOpacity("axes"), 0.0, "the axes' amount"); Equal(layers.ClassOpacity("stickers"), 1.0, "a class the plan does not name");
        Equal(layers.Orbit, "O07", "the orbit highlight");
        Check(plans.Current.Pending && !plans.AtDefault && plans.RestoreReason(null) == null, "the plan in force is not the one set");
        Equal(plans.Mark?.Text, "plan: Ring study", "the plan's mark");
        Equal(preset.Words(layers), "keeps its framing when the selection changes; focus on Sample focus; cells at 40%; axes at 0%; O07 highlighted; the pending overlay on", "the plan's words");
        Check(plans.Mark!.Tip.Contains(preset.Words(layers), StringComparison.Ordinal) && plans.Mark.Glyph == LocalPlans.Glyph, "the mark's tooltip does not say what the plan sets");
        // The same plan again is the same state; the default restores every part.
        Check(plans.Set(preset) == null && layers.Focused == "focus.sample", "setting the plan in force again un-focused its predicate");
        Check(plans.Restore() == null, "the default plan was refused");
        Check(framing.AutoFrame && layers.Focused == null && layers.Orbit == null && FocusLayers.Layers.All(layer => layers.ClassOpacity(layer.Id) == 1), "the default plan left a part set");
        Check(plans.AtDefault && plans.Mark == null && !plans.Current.Pending, "the default plan is not in force after the restore");
        Equal(changed, 3, "the plan's changes");
        // A part changed by hand after the default plan: the restore row has something to do again.
        layers.SetOpacity("grips", .5);
        Check(!plans.AtDefault && plans.RestoreReason(null) == null && plans.RestoreReason("x") == "nothing to do for x", "the restore row's reason");
        Check(plans.Restore() == null && plans.AtDefault, "the restore did not put a hand-set amount back");
        // The default by another name is still no mark; the sample plan names its orbit.
        Check(new LocalPreset("Plain").IsDefault && !LocalPlans.OrbitStudy("O03").IsDefault, "which presets are the default's state");
        Equal(LocalPlans.OrbitStudy("O03").Words(), "keeps its framing when the selection changes; cells at 40%; axes at 20%; O03 highlighted", "the sample plan's words");
        // Without a host that frames by the selection the plan still applies, and keeps the choice itself.
        var alone = new LocalPlans(new FocusLayers());
        Check(alone.Set(LocalPlans.OrbitStudy("O00")) == null && !alone.Current.AutoFrame && !alone.AtDefault, "a plan without a framing host");
    }

    // A preset Local cannot take is refused in words, and nothing of it is applied.
    private static void D03C11ARefusedPlanChangesNothing()
    {
        var layers = new FocusLayers(); layers.AddPredicate("focus.sample", "Sample focus", Numeral.Of(12));
        var framing = new LocalPlan(false);
        var plans = new LocalPlans(layers) { Framing = framing };
        int changed = 0; plans.Changed += () => changed++; layers.Changed += () => changed++;
        var good = new Dictionary<string, double> { ["cells"] = .4 };
        (LocalPreset Preset, string Words)[] refused =
        {
            (new LocalPreset(" ", AutoFrame: false, Opacities: good), "a Local plan needs a name"),
            (new LocalPreset("P", AutoFrame: false, Opacities: new Dictionary<string, double> { ["cells"] = .4, ["faces"] = .5 }), "P: no element class is named faces"),
            (new LocalPreset("P", AutoFrame: false, Opacities: new Dictionary<string, double> { ["cells"] = 1.5 }), "P: the opacity of cells must be from 0 to 1"),
            (new LocalPreset("P", AutoFrame: false, Opacities: new Dictionary<string, double> { ["cells"] = double.NaN }), "P: the opacity of cells must be from 0 to 1"),
            (new LocalPreset("P", AutoFrame: false, Focus: "focus.other", Opacities: good), "P: Local has no focus layer focus.other"),
            (new LocalPreset("P", AutoFrame: false, Opacities: good, Orbit: "O35"), "P: " + BlockKeys.BadOrbit),
            (new LocalPreset("P", AutoFrame: false, Opacities: good, Orbit: "7"), "P: " + BlockKeys.BadOrbit),
        };
        foreach (var (preset, words) in refused)
        {
            Equal(plans.Set(preset), words, "the refusal");
            Check(framing.AutoFrame && layers.ClassOpacity("cells") == 1 && layers.Focused == null && layers.Orbit == null && plans.Current == LocalPreset.Default && changed == 0,
                "a refused plan changed something: " + words);
        }
    }

    // The pick layer and how the inactive layers show are the solver's own: no plan, and not the default, moves them.
    private static void D03C11NoPlanTouchesThePickLayer()
    {
        var layers = new FocusLayers(); layers.SetPick("stickers"); layers.Cycle();
        var plans = new LocalPlans(layers);
        foreach (LocalPreset preset in new[] { LocalPlans.OrbitStudy("O07"), new LocalPreset("Dim", Opacities: new Dictionary<string, double> { ["stickers"] = .1 }), LocalPreset.Default })
        {
            Check(plans.Set(preset) == null, preset.Name + " was refused");
            Check(layers.Pick == "stickers" && layers.Inactive == InactiveMode.Dimmed, preset.Name + " moved the pick layer or the inactive mode");
        }
        // The record has no field for either.
        string[] fields = typeof(LocalPreset).GetProperties(System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Instance)
            .Select(property => property.Name).OrderBy(name => name, StringComparer.Ordinal).ToArray();
        Sequence(fields, new[] { "AutoFrame", "Focus", "IsDefault", "Name", "Opacities", "Orbit", "Pending" }, "the preset's fields");
    }

    // C12 (ADR-D03.18; T2-Q4 (1)): a view's presets are a name and the row that applies it. Global's are its charts and
    // Local's its plans; the switcher's words name the present one; the radial menu lists them by their own rows; a view
    // the host says nothing of offers none. The radial's row is a draft row with no default key.
    private static void D03C12PresetsAreCalledByTheirRows()
    {
        ViewPresets.Offer charts = ViewPresets.Charts(null);
        Sequence(charts.Entries.Select(entry => entry.Name + " = " + entry.Command).ToArray(), new[]
        {
            "projection chain = view.preset.global.chain", "ring sheet = view.preset.global.ring_sheet", "Hopf rings = view.preset.global.hopf_rings",
        }, "Global's presets");
        Equal(charts.Present, "projection chain", "the present chart on the chain");
        Equal(ViewPresets.Charts(JumbleViews.HopfRings).Present, "Hopf rings", "the present chart on the Hopf rings");

        var layers = new FocusLayers(); var plans = new LocalPlans(layers);
        var presets = new ViewPresets();
        Equal(ViewPresets.Words(presets.Of(ViewPresets.Local)), "preset: none", "a view the host says nothing of");
        Check(presets.Radial(ViewPresets.Local, "Local") == null, "a view with no presets opens a radial menu");
        Equal(presets.RadialReason(ViewPresets.Local, null), ViewPresets.NoPresets, "the radial row with no presets");
        presets.Give(ViewPresets.Global, () => ViewPresets.Charts(null));
        presets.Give(ViewPresets.Local, () => ViewPresets.Plans(plans));
        Sequence(presets.Of(ViewPresets.Local).Entries.Select(entry => entry.Name + " = " + entry.Command).ToArray(),
            new[] { "Default = view.local.plan.default", "Orbit study = script.layout.orbit_plan" }, "Local's presets");
        Equal(ViewPresets.Words(presets.Of(ViewPresets.Local)), "preset: Default", "the switcher's words under the default plan");
        Check(plans.Set(LocalPlans.OrbitStudy("O07")) == null, "the sample plan was refused");
        Equal(ViewPresets.Words(presets.Of(ViewPresets.Local)), "preset: Orbit study", "the switcher's words follow the plan");
        Check(ViewPresets.Tip("Local", presets.Of(ViewPresets.Local)).Contains("Default, Orbit study", StringComparison.Ordinal), "the switcher's tooltip does not list the presets");

        RadialMenu menu = presets.Radial(ViewPresets.Global, "Global")!;
        Equal(menu.Id, ViewPresets.RadialRow, "the radial's id"); Equal(menu.Label, "Global presets", "the radial's label");
        Sequence(menu.Entries.Select(entry => entry.Label + " = " + entry.Command).ToArray(), charts.Entries.Select(entry => entry.Name + " = " + entry.Command).ToArray(), "the radial's entries");
        Check(presets.RadialReason(ViewPresets.Global, null) == null && presets.RadialReason(ViewPresets.Global, "x") == "nothing to do for x", "the radial row's reasons");
        int raised = 0; presets.Changed += () => raised++; presets.Refresh();
        Equal(raised, 1, "the switchers are told once");

        // An entry is a name and a row: it has no field for a pick layer.
        Sequence(typeof(ViewPresetEntry).GetProperties(System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Instance)
            .Select(property => property.Name).OrderBy(name => name, StringComparer.Ordinal).ToArray(), new[] { "Argument", "Command", "Name" }, "an entry's fields");
        // Every preset's row is a row the palette lists: a chart row, the default plan's row or the sample script's entry.
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" }) registry.AddRows(Read(rows));
        foreach (ViewPresetEntry entry in charts.Entries.Concat(presets.Of(ViewPresets.Local).Entries).Where(entry => entry.Command != LocalPlans.OrbitStudyRow))
            Check(registry.Commands.ContainsKey(entry.Command), entry.Command + " is no row");
        Check(Read("data/samples/layout.6cs").Contains("export command orbit_plan()", StringComparison.Ordinal), "the sample plan's script entry is gone");
        Check(registry.Commands.ContainsKey(ViewPresets.RadialRow), "the radial's row is no row");
        Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, Keymap.Parse(Read("data/design/keymap.json"), registry));
        // Its default key is Shift+V in the two view contexts (the integrator's default; D03TheTwoDefaultKeysCollideWithNothing).
        Sequence(keys.Bindings.Where(binding => binding.Command == ViewPresets.RadialRow).Select(binding => binding.Key + " " + binding.Context).ToArray(),
            new[] { "Shift+V global-view", "Shift+V local-view" }, "the radial row's keys");
    }

    // ADR-D03.17 by a key (the integrator's default key, 7 December 2026): the flip's row. It needs a ready preview
    // and a stage that shows one end, as the control in the preview view does. A key always holds the flip on; without
    // a key the argument says on or off, and none asks for the other of what it is.
    private static void D03C15TheFlipRowByAKeyAndWithout()
    {
        var stage = new PreviewModel();
        Equal(PreviewFlips.Reason(null, null), PreviewFlips.NoPreview, "no stage");
        Equal(PreviewFlips.Reason(stage, null), PreviewFlips.NoPreview, "no preview");
        Check(PreviewFlips.Run(stage, null, true) == null && PreviewFlips.Run(null, null, true) == null && !stage.Flipped, "a flip with no preview");
        stage.Show(Origin.Solver, "preview refused", "test", new[] { "a" }, PreviewStatus.Refused, "refused", new[] { new OrbitEffect("orbit 1", 2, 10) }, "Protected orbits untouched.", 0);
        Equal(PreviewFlips.Reason(stage, null), PreviewFlips.NoPreview, "a preview that is not ready");
        stage.Show(Origin.Solver, "preview a", "test", new[] { "a" }, PreviewStatus.Ready, null, new[] { new OrbitEffect("orbit 1", 2, 10) }, "Protected orbits untouched.", 10);
        stage.SetSide(PreviewSide.Both);
        Equal(PreviewFlips.Reason(stage, null), PreviewModel.FlipsNothing, "a stage that shows both ends");
        Check(PreviewFlips.Run(stage, null, true) == null && !stage.Flipped, "a flip of a stage that shows both ends");
        stage.SetSide(PreviewSide.After);
        Equal(PreviewFlips.Reason(stage, null), null, "a ready preview that shows one end");
        Equal(PreviewFlips.Reason(stage, "sideways"), ExploreState.ArgumentReason("sideways"), "an argument that is neither on nor off");
        Check(PreviewFlips.Run(stage, "sideways", false) == null && !stage.Flipped, "a refused argument flipped the stage");
        // By a key: on, and on again at the next press, whatever the argument; the key's release is the host's.
        Equal(PreviewFlips.Run(stage, null, true), "Flip held: showing before", "the key's first press");
        Check(stage.Flipped && stage.Side == PreviewSide.After && stage.Shown == PreviewSide.Before, "the key did not flip the stage, or changed the side");
        Equal(PreviewFlips.Run(stage, "off", true), "Flip held: showing before", "a key press while the flip is on");
        Check(stage.Flipped, "a second key press let the flip go");
        stage.Flip(false);
        // Without a key: none asks for the other of what it is, on and off say which.
        Equal(PreviewFlips.Run(stage, null, false), "Flip on: showing before", "the row without a key");
        Equal(PreviewFlips.Run(stage, null, false), "Flip off: showing after", "the row again");
        Check(PreviewFlips.Run(stage, "on", false) != null && PreviewFlips.Run(stage, "true", false) != null && stage.Flipped, "on, twice");
        Check(PreviewFlips.Run(stage, "off", false) == "Flip off: showing after" && PreviewFlips.Run(stage, "false", false) != null && !stage.Flipped, "off, twice");
        Check(PreviewFlips.Next(false, null, false) && !PreviewFlips.Next(true, null, false) && PreviewFlips.Next(true, "off", true), "what the row leaves the flip at");
        // A key with modifiers is held by its last part, as a radial menu's key is.
        Check(PreviewFlips.HeldBy("K") == "K" && PreviewFlips.HeldBy("Shift+V") == "V" && PreviewFlips.HeldBy("Ctrl+Shift+Enter") == "Enter", "the key that holds");
        Check(Keymap.KeyOf("Ctrl++") == "+" && Keymap.KeyOf("+") == "+" && Keymap.KeyOf("Shift+Kp Enter") == "Kp Enter" && Keymap.KeyOf(Keymap.KeyName(true, false, true, "Kp Enter")) == "Kp Enter",
            "a chord's key is not what the keymap's key name was given");
        CommandRegistry table = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Check(!table.Commands.ContainsKey(PreviewFlips.Row), "the table has the flip's row now: delete the draft row (CR-D03-18)");
    }

    // The integrator's two default keys (7 December 2026; checked at the sitting): Shift+V opens the view presets'
    // radial in the two view contexts, and K holds the preview view's flip while a preview waits. Each is free: no
    // default binding, no other key set, no seat key and no held key of ADR-D02 has it.
    private static void D03TheTwoDefaultKeysCollideWithNothing()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" }) registry.AddRows(Read(rows));
        Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, defaults);
        foreach (string view in new[] { "global-view", "local-view" })
        {
            Equal(keys.Resolve("Shift+V", Keymap.Chain(null, view, null))?.Command, ViewPresets.RadialRow, "Shift+V on " + view);
            Equal(keys.Resolve("V", Keymap.Chain(null, view, null))?.Command, "radial.view", "V on " + view);
            Equal(keys.Resolve("K", Keymap.Chain(new[] { "preview" }, view, null))?.Command, PreviewFlips.Row, "K on " + view + " while a preview waits");
            Check(keys.Resolve("K", Keymap.Chain(null, view, null)) == null, "K runs a row on " + view + " with no preview waiting");
        }
        Check(keys.Resolve("Shift+V", Keymap.Chain(null, null, null)) == null, "Shift+V runs a row outside the views");
        Equal(keys.Resolve("K", Keymap.Chain(new[] { "preview" }, null, null))?.Command, PreviewFlips.Row, "K while a preview waits, outside the views");
        Equal(keys.Bindings.Count(binding => binding.Command == PreviewFlips.Row), 1, "the flip's keys");
        // Free among the defaults: no binding on Shift+V or bare K (Q3.2 binds Ctrl+K to command.find in global).
        Check(defaults.Bindings.All(binding => binding.Key != "Shift+V" && (PreviewFlips.HeldBy(binding.Key) != "K" || binding is { Key: "Ctrl+K", Command: "command.find" })), "a default binding has one of the two keys");
        Check(keys.Bindings.Count(binding => PreviewFlips.HeldBy(binding.Key) == "K" && binding is not { Key: "Ctrl+K", Command: "command.find" }) == 1 && keys.Bindings.Count(binding => binding.Key == "Shift+V") == 2, "the overlay binds one of the two keys twice");
        foreach (string file in Directory.GetFiles(Path.Combine(Root, "tools/looklab/data/design/keymaps"), "*.json"))
        {
            Keymap set = Keymap.Parse(File.ReadAllText(file), registry, defaults);
            Check(set.Bindings.Where(binding => !defaults.Bindings.Contains(binding)).All(binding => binding.Key != "Shift+V" && PreviewFlips.HeldBy(binding.Key) != "K"),
                Path.GetFileName(file) + " binds one of the two keys");
        }
        SeatKeys seats = SeatKeys.Read(Read("data/design/keymap.json")) ?? throw new Exception("keymap.json has no seat keys");
        var seatKeys = seats.Retained.Select(key => key.Key).Concat(seats.Held.Select(seat => seat.Key)).ToHashSet(StringComparer.Ordinal);
        Check(!seatKeys.Contains("K") && !seatKeys.Contains("V"), "one of the two keys is a seat key");
        Check(CutSlice.SplitKey != "K" && CutSlice.PreviewKey != "K" && CutSlice.SplitKey != "V" && CutSlice.PreviewKey != "V", "one of the two keys is a held key of ADR-D02");
        Check(FocusLayers.Layers.All(layer => PickLayer.KeyOf(layer.Id) is not ("K" or "V")), "one of the two keys is a pick-layer key");
    }

    // C12 (ADR-D03.19; T2-Q7): the pick layer changes only by its own key. No preset moves it or its mark, whichever
    // layer is picked; each layer has its own mark and its own words for the status line; the layer keys are 6 to 0.
    private static void D03C12NoPresetChangesThePickLayer()
    {
        foreach (var layer in FocusLayers.Layers)
        {
            var layers = new FocusLayers(); layers.SetPick(layer.Id);
            var plans = new LocalPlans(layers);
            ViewMark mark = PickLayer.Mark(layers); string words = PickLayer.Status(layers);
            Equal(mark.Glyph, layer.Icon, layer.Id + "'s mark"); Equal(words, "picks " + layer.Name.ToLowerInvariant(), layer.Id + "'s status words");
            foreach (LocalPreset preset in new[] { LocalPlans.OrbitStudy("O07"), new LocalPreset("Dim", Opacities: new Dictionary<string, double> { [layer.Id] = .1 }), LocalPreset.Default })
            {
                Check(plans.Set(preset) == null, preset.Name + " was refused");
                Check(layers.Pick == layer.Id && PickLayer.Mark(layers) == mark && PickLayer.Status(layers) == words, $"{preset.Name} moved the pick layer from {layer.Id}");
            }
            // The layer's own key is the one way: picking the present layer again changes nothing.
            int changes = 0; layers.Changed += () => changes++;
            Check(!layers.SetPick(layer.Id) && changes == 0, "picking the present layer raised a change");
        }
        Equal(FocusLayers.Layers.Select(layer => PickLayer.Mark(Picked(layer.Id)).Words).Distinct().Count(), FocusLayers.Layers.Count, "the layers' marks differ");
        Sequence(FocusLayers.Layers.Select(layer => PickLayer.KeyOf(layer.Id)).Append(PickLayer.KeyOf("cycle")).ToArray(), new[] { "6", "7", "8", "9", "0", "F10" }, "the layer keys");
        Equal(PickLayer.Slot, "pick.layer", "the mark's slot");

        static FocusLayers Picked(string id) { var layers = new FocusLayers(); layers.SetPick(id); return layers; }
    }

    // C13 (ADR-D03.20; T2-Q7 (3)): an amount is set continuously from 0 to 1, and for the rule that picking follows
    // visibility a class at 1 is normal, a class at 0 is hidden and a class anywhere between is dimmed. Only a class
    // at 1 is picked, in every layer, at every amount of the field's grid.
    private static void D03C13OnlyAFullClassIsPicked()
    {
        Equal(ClassOpacities.State(1), InactiveMode.Normal, "an amount of 1"); Equal(ClassOpacities.State(0), InactiveMode.Hidden, "an amount of 0");
        foreach (var layer in FocusLayers.Layers)
        {
            var layers = new FocusLayers(); layers.SetPick(layer.Id);
            Check(layers.CanPick(layer.Id), layer.Id + " at full opacity is not picked");
            for (int step = 99; step >= 0; step--)
            {
                double amount = step / 100.0;
                Check(layers.SetOpacity(layer.Id, amount), $"{layer.Id} refused the amount {amount}");
                Equal(ClassOpacities.State(amount), step == 0 ? InactiveMode.Hidden : InactiveMode.Dimmed, $"the state of {amount}");
                Check(!layers.CanPick(layer.Id), $"{layer.Id} at {amount} is picked");
            }
            Check(layers.SetOpacity(layer.Id, 1) && layers.CanPick(layer.Id), layer.Id + " back at 1 is not picked");
            // Another class's amount never decides this class's picking, and a class that is not the pick layer is never picked.
            string other = FocusLayers.Layers.First(l => l.Id != layer.Id).Id;
            Check(layers.SetOpacity(other, .5) && layers.CanPick(layer.Id) && !layers.CanPick(other), $"{other}'s amount decided {layer.Id}'s picking");
        }
        // The amount is not three levels: every amount of the grid is kept as set.
        var kept = new FocusLayers();
        foreach (double amount in new[] { .01, .37, .5, .99 }) { kept.SetOpacity("stickers", amount); Equal(kept.ClassOpacity("stickers"), amount, "the kept amount"); }
        Check(!kept.SetOpacity("stickers", 1.01) && !kept.SetOpacity("stickers", -.01) && !kept.SetOpacity("stickers", double.NaN) && !kept.SetOpacity("edges", .5), "an amount outside 0 to 1, or a class that is none, was taken");
        // What the control says: nothing at 1; the state the scene draws for the class the core draws; kept for the rest.
        Check(ClassOpacities.Says("stickers", 1) == null && ClassOpacities.Says("cells", 1) == null, "a full class says something");
        Equal(ClassOpacities.Says(ClassOpacities.Drawn, .4), "drawn dimmed", "a dimmed drawn class"); Equal(ClassOpacities.Says(ClassOpacities.Drawn, 0), "drawn hidden", "a hidden drawn class");
        foreach (var layer in FocusLayers.Layers.Where(l => l.Id != ClassOpacities.Drawn))
            Check(ClassOpacities.Says(layer.Id, .4) == ClassOpacities.NotDrawn && ClassOpacities.Says(layer.Id, 0) == ClassOpacities.NotDrawn, layer.Id + " says it is drawn");
    }

    // C13: the View section holds one field for each class, and an edit under a scope sets the amount in each view the
    // scope writes; an amount set elsewhere (a Local plan's) shows in the section; nothing loops.
    private static void D03C13TheViewSectionSetsEachViewsAmounts()
    {
        var layers = new Dictionary<string, FocusLayers>(StringComparer.Ordinal) { ["Global"] = new FocusLayers(), ["Local"] = new FocusLayers() };
        var inspector = new InspectorModel(); var changes = new List<ViewChange>(); int edits = 0;
        var views = new ViewFields(inspector, ViewFields.Product.Concat(ClassOpacities.Fields).ToArray(), true,
            (view, id) => ClassOpacities.ClassOf(id) is { } layer ? layers[view].ClassOpacity(layer) : id == ViewFields.CellShrink || id == ViewFields.StickerShrink ? .8 : 0);
        views.Changed += changes.Add; inspector.Edited += _ => edits++;
        ClassOpacities.Bind(views, view => layers[view]);
        Sequence(ClassOpacities.Fields.Select(f => f.Id).ToArray(), FocusLayers.Layers.Select(layer => "view.opacity." + layer.Id).ToArray(), "the class fields");
        Sequence(ClassOpacities.Fields.Select(f => f.Label).ToArray(), new[] { "Cells opacity", "Stickers opacity", "Grips opacity", "Axes opacity", "Orbit opacity" }, "the labels");
        Check(ClassOpacities.Fields.All(f => f.Min == 0 && f.Max == 1 && f.Step == .01 && f.Choices == null), "a class field is not a continuous amount from 0 to 1");
        Check(ClassOpacities.ClassOf("view.opacity.stickers") == "stickers" && ClassOpacities.ClassOf(ViewFields.CellShrink) == null && ClassOpacities.ClassOf("view.opacity.edges") == null, "the class of a field");
        string stickers = ClassOpacities.Field("stickers"), cells = ClassOpacities.Field("cells");
        InspectField field = inspector[stickers];
        Check(field.Value == 1 && field.Default == 1 && field.Provenance == Provenance.Default && field.Note == null && field.Tip == ClassOpacities.Tip, "a class field does not open at 1 with nothing said");
        Check(inspector[ViewFields.CellShrink].Note == null && inspector[ViewFields.CellShrink].Tip == null, "a shape field says something");

        // Under Both an edit sets both views' layers, once.
        Check(inspector.Set(stickers, .4) && layers["Global"].ClassOpacity("stickers") == .4 && layers["Local"].ClassOpacity("stickers") == .4 && changes.Count == 1 && edits == 1, "an edit under Both");
        Equal(field.Note, "drawn dimmed", "what the field says at .4");
        // Under Local only Local's layers change, and Global's value shows again under Global.
        Check(inspector.SetScope(ViewScope.Local) && inspector.Set(stickers, 0) && layers["Local"].ClassOpacity("stickers") == 0 && layers["Global"].ClassOpacity("stickers") == .4, "an edit under Local reached Global");
        Equal(field.Note, "drawn hidden", "what the field says at 0");
        Check(inspector.SetScope(ViewScope.Global) && field.Value == .4 && field.Note == "drawn dimmed", "Global's amount is not shown under Global");
        Check(inspector.Set(cells, .5) && layers["Global"].ClassOpacity("cells") == .5 && layers["Local"].ClassOpacity("cells") == 1 && inspector[cells].Note == ClassOpacities.NotDrawn, "a class the core does not draw");
        // A reset is an edit like any other: the amount is 1 again and the field says nothing.
        inspector.Reset(stickers);
        Check(layers["Global"].ClassOpacity("stickers") == 1 && field.Note == null && field.Provenance == Provenance.Default, "the reset");

        // An amount set elsewhere shows in the section without being an edit: a Local plan's amounts.
        int before = changes.Count, edited = edits;
        var plans = new LocalPlans(layers["Local"]);
        Check(plans.Set(LocalPlans.OrbitStudy("O07")) == null, "the sample plan was refused");
        Check(inspector.SetScope(ViewScope.Local), "the scope");
        foreach (var layer in FocusLayers.Layers)
        {
            Equal(views.Value("Local", ClassOpacities.Field(layer.Id)), layers["Local"].ClassOpacity(layer.Id), layer.Id + "'s amount in the section");
            Equal(inspector[ClassOpacities.Field(layer.Id)].Value, layers["Local"].ClassOpacity(layer.Id), layer.Id + "'s shown amount");
        }
        Check(layers["Local"].ClassOpacity("cells") != 1, "the sample plan names no amount: the check reads nothing");
        Check(changes.Count == before && edits == edited, "an amount set elsewhere counted as an edit");
        Check(layers["Global"].ClassOpacity("cells") == .5, "Local's plan reached Global's layers");
        // The default plan puts Local's amounts back, and the section follows.
        Check(plans.Restore() == null && FocusLayers.Layers.All(layer => inspector[ClassOpacities.Field(layer.Id)].Value == 1), "the default plan's amounts are not shown");
    }

    // C13 (ADR-D03.20): the core has one mode for each view, so a drawn class under 1 wins over the focus layer: its
    // state is on every piece, the focus layer's members included, and no piece of it draws full. The read of block 4
    // found the old rule, the stronger of the two, drawing a hiding focus layer's members full under a dimmed class.
    private static void D03C13AClassUnderFullTakesTheWholeView()
    {
        var layers = new FocusLayers();
        // What the shell's style path makes of a rule's answer (ShellStyle.Focus): the pieces that take the mode.
        const int pieces = 8; Func<int, bool> inFocus = piece => piece < 3, conflict = piece => piece == 7;
        int[] Full(InactiveMode focus)
        {
            var (mode, whole) = ClassOpacities.Style(layers, focus);
            if (mode == InactiveMode.Normal) return Enumerable.Range(0, pieces).ToArray();
            bool[] outside = StatusPatterns.Outside(pieces, whole ? _ => false : inFocus, conflict);
            return Enumerable.Range(0, pieces).Where(piece => !outside[piece]).ToArray();
        }
        foreach (InactiveMode focus in new[] { InactiveMode.Normal, InactiveMode.Dimmed, InactiveMode.Hidden })
        {
            layers.SetOpacity(ClassOpacities.Drawn, 1);
            Check(ClassOpacities.Style(layers, focus) == (focus, false) && !ClassOpacities.Under(layers), $"a full class changed the focus layer's {focus}");
            Sequence(Full(focus), focus == InactiveMode.Normal ? Enumerable.Range(0, pieces).ToArray() : new[] { 0, 1, 2, 7 }, $"the full pieces of a full class under the focus layer's {focus}");
            layers.SetOpacity(ClassOpacities.Drawn, 0);
            Check(ClassOpacities.Style(layers, focus) == (InactiveMode.Hidden, true) && ClassOpacities.Under(layers), $"a hidden class under the focus layer's {focus}");
            Sequence(Full(focus), new[] { 7 }, $"the full pieces of a hidden class under the focus layer's {focus}");
            layers.SetOpacity(ClassOpacities.Drawn, .5);
            Check(ClassOpacities.Style(layers, focus) == (InactiveMode.Dimmed, true), $"a dimmed class under the focus layer's {focus}");
            // Only a protection conflict breaks through: no member of the focus layer draws full, so none is picked.
            Sequence(Full(focus), new[] { 7 }, $"the full pieces of a dimmed class under the focus layer's {focus}");
        }
        // Only the class the core draws decides a view's style.
        var others = new FocusLayers();
        foreach (var layer in FocusLayers.Layers.Where(l => l.Id != ClassOpacities.Drawn)) others.SetOpacity(layer.Id, 0);
        Check(ClassOpacities.Style(others, InactiveMode.Normal) == (InactiveMode.Normal, false) && !ClassOpacities.Under(others), "a class the core does not draw changed the view's style");
        Check(ClassOpacities.Style(null, InactiveMode.Dimmed) == (InactiveMode.Dimmed, false) && !ClassOpacities.Under(null), "a view without layers");
        // Every piece takes the class's state but a protection conflict (StatusPatterns.Outside with no member).
        bool[] outside = StatusPatterns.Outside(6, _ => false, piece => piece == 4);
        Sequence(outside, new[] { true, true, true, true, false, true }, "the whole view but the conflict");
    }

    private static MoveHistory C14History()
    {
        var moves = new MoveHistory();
        moves.Commit("hand", "First", "10:00", "commit First", new[] { "a1", "a2" });
        moves.Commit("macro", "Second", "10:01", "commit Second", new[] { "b1", "b2", "b3" });
        moves.Commit("script", "Third", "10:02", "commit Third", new[] { "c1" });
        return moves;
    }

    // C14 (ADR-D03.16; T2-Q2 (3)): a history view is bound to the position after the selected entry's last move, in
    // moves; with no selection it is bound to the head. An undo moves the head and no selected entry's position.
    private static void D03C14ASelectedEntryBindsTheHistoryView()
    {
        MoveHistory moves = C14History();
        string first = moves.Entries[0].Id, second = moves.Entries[1].Id, third = moves.Entries[2].Id;
        Equal(HistoryViews.Count(moves), 6, "the moves of the line");
        Check(HistoryViews.Span(moves, first) == (0, 2) && HistoryViews.Span(moves, second) == (2, 3) && HistoryViews.Span(moves, third) == (5, 1) && HistoryViews.Span(moves, "t-9999") == null && HistoryViews.Span(moves, null) == null, "an entry's moves");
        Equal(HistoryViews.Binding(moves, second).Words, "history 5 of 6", "the second entry's binding");
        Equal(HistoryViews.Binding(moves, first).Words, "history 2 of 6", "the first entry's binding");
        Equal(HistoryViews.Binding(moves, third), ViewBinding.At(6, 6), "the last entry's binding");
        Check(HistoryViews.Binding(moves, second).Source == BindingSource.History, "a history view's source is not a history position");
        // With no selection, or an entry that is not in the line, the view is bound to the head.
        Equal(HistoryViews.Binding(moves, null), ViewBinding.At(6, 6), "the head with nothing selected");
        Equal(HistoryViews.Binding(moves, "t-9999"), HistoryViews.Head(moves), "an entry that is not in the line");
        Check(moves.Undo(), "the undo");
        Equal(HistoryViews.Head(moves), ViewBinding.At(5, 6), "the head after an undo");
        Equal(HistoryViews.Binding(moves, second), ViewBinding.At(5, 6), "the selected entry's position after an undo");
        Equal(HistoryViews.Binding(moves, third), ViewBinding.At(6, 6), "an undone entry's position");
        Check(moves.StepBack(), "the step back");
        Equal(HistoryViews.Head(moves), ViewBinding.At(4, 6), "the head inside an entry");
        Equal(HistoryViews.Binding(moves, second), ViewBinding.At(5, 6), "the selected entry's position with the head inside it");
        // No call here gives the main pair a binding: every binding made is a history position, and only for the view.
        Check(new[] { first, second, third, null }.All(id => HistoryViews.Binding(moves, id).Source == BindingSource.History), "a binding that is not a history position");
        // What the view says on sample data: its position, the entry and its moves, and that no snapshot is drawn.
        IReadOnlyList<string> lines = HistoryViews.Lines(moves, second);
        Equal(lines[0], "Shows the state after move 5 of 6", "the view's first line");
        Check(lines.Any(line => line.Contains("Second") && line.Contains("macro") && line.Contains(second)) && lines.Contains("Moves 3 to 5:") && lines.Contains("    b1") && lines.Contains("    b3") && lines[^1] == HistoryViews.NoSnapshot,
            "the view's words: " + string.Join(" | ", lines));
        Check(HistoryViews.Lines(moves, third).Contains("Move 6:"), "an entry of one move");
        Check(HistoryViews.Lines(moves, null).Contains(HistoryViews.NoSelection) && HistoryViews.Lines(moves, null)[^1] == HistoryViews.NoSnapshot, "the view's words with nothing selected");
        var longer = new MoveHistory(); longer.Commit("hand", "Long", "10:00", "commit Long", Enumerable.Range(1, HistoryViews.ShownMoves + 3).Select(i => "m" + i).ToArray());
        Check(HistoryViews.Lines(longer, longer.Entries[0].Id).Contains("    and 3 more"), "a long entry's moves are not cut with their count");
    }

    // C14: the main pair's outline is the set of pieces the selected entry moved, by the sample status map, in the
    // cue a moved set already has; the hover's and the selection's outlines, drawn after it, stay on top.
    private static void D03C14TheOutlineIsTheSelectedEntrysMovedSet()
    {
        MoveHistory moves = C14History();
        string first = moves.Entries[0].Id, second = moves.Entries[1].Id, third = moves.Entries[2].Id;
        var map = new StatusPatterns.SampleMap("check", new[] { new[] { 1, 2 }, new[] { 4 }, new[] { 2, 7 } }, new[] { 9 });
        static int[] Set(bool[]? moved) => moved == null ? Array.Empty<int>() : Enumerable.Range(0, moved.Length).Where(piece => moved[piece]).ToArray();
        // The first entry holds moves 0 and 1; the second 2, 3 and 4 (the map's entries 2, 0 and 1); the third move 5 (entry 2).
        Sequence(Set(HistoryViews.Moved(moves, first, map, 12)), new[] { 1, 2, 4 }, "the first entry's moved pieces");
        Sequence(Set(HistoryViews.Moved(moves, second, map, 12)), new[] { 1, 2, 4, 7 }, "the second entry's moved pieces");
        Sequence(Set(HistoryViews.Moved(moves, third, map, 12)), new[] { 2, 7 }, "the third entry's moved pieces");
        Check(HistoryViews.Moved(moves, null, map, 12) == null && HistoryViews.Moved(moves, "t-9999", map, 12) == null && HistoryViews.Moved(moves, first, null, 12) == null, "a moved set with no selection or no map");
        // A map with no moves names no moved piece (it divided by zero before).
        Check(HistoryViews.Moved(moves, first, new StatusPatterns.SampleMap("empty", Array.Empty<int[]>(), Array.Empty<int>()), 12) == null, "a moved set from a map with no moves");
        // The set is the entry's, wherever the head is: an undo changes no entry's moved pieces.
        moves.Undo(); moves.Undo();
        Sequence(Set(HistoryViews.Moved(moves, third, map, 12)), new[] { 2, 7 }, "an undone entry's moved pieces");
        // The cue is D02's for a moved set; a piece that is not moved keeps its outline; later outlines stay on top.
        var outline = new byte[12]; outline[0] = 3; outline[2] = 5;
        HistoryViews.Outline(outline, HistoryViews.Moved(moves, third, map, 12));
        Check(outline[2] == JumbleOverlay.Entry && outline[7] == JumbleOverlay.Entry && outline[0] == 3 && outline.Count(value => value == JumbleOverlay.Entry) == 2, "the outline is not the moved set in the moved set's cue");
        outline[7] = 1;
        Check(outline[7] == 1 && outline[2] == JumbleOverlay.Entry, "an outline drawn after the moved set does not stay on top");
        var untouched = new byte[12]; HistoryViews.Outline(untouched, null);
        Check(untouched.All(value => value == 0), "no moved set drew an outline");
        Equal(HistoryViews.OutlineSlot, "outline.history.moved", "the art hooks list's slot");
    }

    // C14: history views are unavailable in a Jumble session, whatever is open; on the base puzzle the view opens once
    // and closes only while it is open. The rows are the table's own.
    private static void D03C14HistoryViewsAreOffInAJumbleSession()
    {
        foreach (string row in new[] { HistoryViews.OpenRow, HistoryViews.CloseRow })
            foreach (bool open in new[] { false, true })
                Equal(HistoryViews.Reason(row, true, open), HistoryViews.InJumble, $"{row} in a Jumble session");
        Check(HistoryViews.Reason(HistoryViews.OpenRow, false, false) == null && HistoryViews.Reason(HistoryViews.OpenRow, false, true) == HistoryViews.AlreadyOpen, "the open row on the base puzzle");
        Check(HistoryViews.Reason(HistoryViews.CloseRow, false, true) == null && HistoryViews.Reason(HistoryViews.CloseRow, false, false) == HistoryViews.NotOpen, "the close row on the base puzzle");
        CommandRegistry table = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Check(table.Commands.ContainsKey(HistoryViews.OpenRow) && table.Commands.ContainsKey(HistoryViews.CloseRow), "view.open or view.close is not a row of the command table");
    }

    // C15 (ADR-D03.17; T2-Q3 (1), T2-K1): a free view keeps its source while it is pinned, takes its driver's again
    // when it is unpinned, and returns to the committed state by a row of its own. The shell caps nothing: any number
    // of views is held and pinned.
    private static void D03C15APinnedViewKeepsItsSource()
    {
        var views = new FreeViews(); var changed = new List<string>(); views.Changed += changed.Add;
        MoveHistory moves = C14History();
        string first = moves.Entries[0].Id, second = moves.Entries[1].Id;
        views.Set("history", HistoryViews.Binding(moves, second));
        Equal(views.Of("history")!.Words, "history 5 of 6", "the view opens on the selected entry");
        // The view alone asks for the other of what it has; on and off ask for one.
        Equal(views.Pin("history", out string said), null, "the pin");
        Equal(said, "View history: pinned to history 5 of 6", "what the pin said");
        Check(views.Of("history")!.Pinned && views.Of("history")!.Words == "history 5 of 6 \u00b7 pinned" && views.Of("history")!.Tip.EndsWith(ViewBinding.PinTip, StringComparison.Ordinal),
            "the chip does not say the pin: " + views.Of("history")!.Words);
        Equal(views.PinReason("history on"), FreeViews.AlreadyPinned, "a pin on a pinned view");
        // A driver's source is declined while the view is pinned.
        Check(!views.Drive("history", HistoryViews.Binding(moves, first)) && views.Of("history")!.Position == 5, "a pinned view took its driver's source");
        // A held position counts the line's moves again when the line changes, and stays pinned.
        moves.Commit("hand", "Fourth", "10:03", "commit Fourth", new[] { "d1", "d2" });
        views.Set("history", HistoryViews.Recount(views.Of("history")!, moves));
        Equal(views.Of("history")!.Words, "history 5 of 8 \u00b7 pinned", "the held position after the line grew");
        // A pinned view names the entry at its own position, whatever is selected.
        IReadOnlyList<string> held = HistoryViews.Lines(moves, views.Of("history")!, false);
        Check(held.Any(line => line.Contains("Second")) && !held.Contains(HistoryViews.NoSelection), "a pinned view's words: " + string.Join(" | ", held));
        Equal(views.Pin("history off", out said), null, "the unpin");
        Equal(said, "View history: unpinned from history 5 of 8", "what the unpin said");
        Equal(views.PinReason("history off"), FreeViews.NotPinned, "an unpin on a view that is not pinned");
        Check(views.Drive("history", HistoryViews.Binding(moves, first)) && views.Of("history") == ViewBinding.At(2, 8), "an unpinned view did not take its driver's source");
        // Returned to committed: unpinned, on the committed state; the next act of the driver moves it again.
        Equal(views.Pin("history on", out _), null, "the second pin");
        Equal(views.Return("history", out said), null, "the return");
        Equal(said, "View history: returned to the committed state", "what the return said");
        Equal(views.Of("history"), ViewBinding.Committed, "the returned view's source");
        Equal(views.ReturnReason("history"), FreeViews.AlreadyCommitted, "a return on a view that shows the committed state");
        Sequence(HistoryViews.Lines(moves, ViewBinding.Committed, true), new[] { "Shows the committed state", HistoryViews.SameAsPair }, "a returned view's words");
        Check(views.Drive("history", HistoryViews.Binding(moves, second)) && views.Of("history")!.Position == 5, "a returned view did not follow the next selection");
        // The arguments, in words.
        Equal(views.PinReason(null), FreeViews.NeedsPin, "a pin with no view");
        Equal(views.PinReason("history maybe"), FreeViews.NeedsPin, "a pin with another word");
        Equal(views.PinReason("preview"), "no free view named preview is open", "a pin on a view that is not open");
        Equal(views.ReturnReason(null), FreeViews.NeedsView, "a return with no view");
        Equal(views.ReturnReason("reference"), "no free view named reference is open", "a return on a view that is not open");
        // T2-K1: the shell sets no cap of its own. Twelve more views open and all of them are pinned.
        for (int i = 0; i < 12; i++)
        {
            views.Set("v" + i, ViewBinding.At(i % 7, 8));
            Equal(views.Pin("v" + i + " on", out _), null, "pin " + i);
        }
        Check(views.Open.Count == 13 && views.Open.Count(id => views.Of(id)!.Pinned) == 12, "a cap on the pinned views");
        views.Close("history");
        Check(views.Of("history") == null && views.PinReason("history") == "no free view named history is open" && changed.Contains("history"), "a closed view");
        // The pin and the wipe are the table's rows; the row that returns a view is a draft row (CR-D03-17).
        CommandRegistry table = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Check(table.Commands.ContainsKey(FreeViews.PinRow) && table.Commands.ContainsKey(FreeViews.WipeRow) && !table.Commands.ContainsKey(FreeViews.ReturnRow), "the rows' places");
    }

    // C15: the held flip shows the other end of the comparison in the same place and changes no side. It raises its
    // own event, so the panel that holds the control is not rebuilt under the press. The split wipe's reason names
    // the core change.
    private static void D03C15TheHeldFlipShowsTheOtherState()
    {
        var model = new PreviewModel(); int changed = 0, flipping = 0;
        model.Changed += () => changed++; model.Flipping += () => flipping++;
        model.SetSide(PreviewSide.After); changed = 0;
        model.Flip(true);
        Check(model.Flipped && model.Side == PreviewSide.After && model.Shown == PreviewSide.Before && flipping == 1 && changed == 0, "the held flip");
        model.Flip(true);
        Equal(flipping, 1, "a flip that is already held");
        model.Flip(false);
        Check(!model.Flipped && model.Shown == PreviewSide.After && flipping == 2 && changed == 0, "letting go");
        model.SetSide(PreviewSide.Before); model.Flip(true);
        Equal(model.Shown, PreviewSide.After, "the flip from before");
        model.Flip(false); model.SetSide(PreviewSide.Both); model.Flip(true);
        Check(model.Shown == PreviewSide.Both && model.Side == PreviewSide.Both, "a stage that shows both ends has nothing to flip");
        model.Flip(false);
        // The split's fall-back (ViewPanes.Comparison) flips as well: one pane shows After, and Before while held.
        Equal(PreviewModel.Other(ViewPanes.Comparison(PreviewSide.Both, ViewPanes.MaxPanes - 1)), PreviewSide.Before, "the flip of the fall-back");
        Check(FreeViews.WipeReason.Contains("two states drawn in one pane") && FreeViews.WipeReason.Contains("core change") && FreeViews.WipeReason.Contains("ADR-D03.17") && FreeViews.WipeReason.Contains("Flip"),
            "the wipe's reason does not name the core change");
    }

    // C16: a stand-in for the host's piece style, by the contract HostLibrary.SetPieceStyle states: the adopted
    // revision's style is set at once; one for a revision handed out but not adopted yet is held and set with its
    // adoption; any other is refused; and the adoption drops the style that was set.
    private sealed class C16Host
    {
        public ulong Adopted = 1, Pending;
        public int Refused, Sets;
        // The core has not finished the pending revision: a frame adopts nothing while this is set.
        public bool Stall;
        private string? drawn;
        private (ulong Revision, string Words)? held;

        public bool Set(ulong revision, string words)
        {
            Sets++;
            if (revision == Adopted) { drawn = words; return true; }
            if (Pending != 0 && revision == Pending) { held = (revision, words); return true; }
            Refused++;
            return false;
        }

        // One frame: a revision that is handed out is adopted first, which drops the style. Returns the words drawn.
        public string? Frame()
        {
            if (Pending != 0 && !Stall)
            {
                Adopted = Pending; Pending = 0;
                drawn = held is { } kept && kept.Revision == Adopted ? kept.Words : null;
                held = null;
            }
            return drawn;
        }
    }

    // C16 (ADR-D03's section 9, item 4; D02-18): after the shell adopts a new revision, the per-piece style words it
    // had sent are drawn by that revision's first frame, not one frame late. The steps below are the shell's: plan,
    // send, then submit a frame.
    private static void D03C16AnAdoptedRevisionsFirstFrameDrawsTheStyleWords()
    {
        var host = new C16Host(); ulong sentAdopted = 0, sentHeld = 0; bool changed = true; string words = "selection";
        string? Step()
        {
            (bool adopted, bool held) = StyleSends.Plan(host.Adopted, host.Pending, sentAdopted, sentHeld, changed);
            if (adopted && host.Set(host.Adopted, words)) { sentAdopted = host.Adopted; }
            if (held) { host.Set(host.Pending, words); sentHeld = host.Pending; }
            changed = false;
            return host.Frame();
        }
        Equal(Step(), "selection", "the first frame of the opening revision");
        // A committed twist hands out revision 2. The step before its adoption sends its words ahead.
        host.Pending = 2;
        Equal(Step(), "selection", "revision 2's first frame drew no style words");
        Equal(host.Adopted, 2UL, "the adoption");
        // The next step sends the adopted revision's own words (with its bound state's styles), once.
        Equal(Step(), "selection", "revision 2's second frame");
        Equal(sentAdopted, 2UL, "the adopted revision's send");
        (bool again, bool ahead) = StyleSends.Plan(host.Adopted, host.Pending, sentAdopted, sentHeld, false);
        Check(!again && !ahead, "an unchanged style was sent again at the same revision");
        // A change while a revision is pending reaches both: the frame now, and the frame that adopts.
        host.Pending = 3; Step();
        host.Pending = 4; words = "hover"; changed = true;
        (bool now, bool next) = StyleSends.Plan(host.Adopted, host.Pending, sentAdopted, sentHeld, changed);
        Check(now && next, "a change while a revision is pending");
        Equal(Step(), "hover", "the changed words at the adopting frame");
        // A held send is tried once for each pending revision: the same pending revision with no change plans none.
        host.Pending = 5; Step(); host.Pending = 0;
        Check(!StyleSends.Plan(5, 5, 5, 5, false).Held && !StyleSends.Plan(5, 0, 5, 0, true).Held, "a held send with nothing pending, or twice for one revision");
        Equal(host.Refused, 0, "a send the host refused");
    }

    // C16, after the read of block 4: the held send's bytes and its record are the model's (StyleSends.Held, HeldSend),
    // and the shell's SendHeld only hands them to the host. The bytes: the hover's, the selection's and the error
    // overlay's words alone, packed for the view style in force. The record: one send for each pending revision and
    // each change, counted as tried whatever the host answers.
    private static void D03C16TheHeldSendCarriesThePieceMarksOnce()
    {
        const int pieces = 8; int[] errors = { 5, 7 };
        static string Words(byte[] outline) => string.Join(",", outline);
        byte[] plain = StyleSends.Held(pieces, 2, 5, errors, false);
        Equal(Words(plain), "0,0,2,0,0,17,0,16", "the held send's words");
        Equal(Words(StyleSends.Held(pieces, 3, 3, Array.Empty<int>(), false)), "0,0,0,1,0,0,0,0", "a piece both hovered and selected");
        Equal(Words(StyleSends.Held(4, 9, -1, new[] { -1, 4 }, false)), "0,0,0,0", "a piece outside the puzzle");
        // With a fill height sent, each byte is the height mode's: the stroke, no overlay ink, the error bit kept.
        byte[] high = StyleSends.Held(pieces, 2, 5, errors, true);
        // A fixed byte for the selected piece that is also an error: stroke 1, no ink in bits 2 and 3, the error bit.
        Equal(high[5], (byte)0x11, "the selected error piece's byte in the height mode");
        Equal(Words(high), "0,0,2,0,0,17,0,16", "the height mode's held words");
        for (int piece = 0; piece < pieces; piece++)
            Equal(high[piece], JumbleStyle.Encode(plain[piece], 0, true, OverlayInk.None, false, false).Outline, $"piece {piece} in the height mode");
        Check(high.All(word => (word & 0x0c) == 0) && (high[5] & StyleSends.Error) != 0 && (high[5] & 3) == StyleSends.Selected && (high[2] & 3) == StyleSends.Hovered, "the height mode's held bytes");
        // The adopted send draws the same marks over the bound state's words, which only it carries.
        var over = new byte[] { JumbleOverlay.Entry, 7, 7, 7 };
        StyleSends.Marks(over, 1, 2, new[] { 0 });
        Equal(Words(over), $"{JumbleOverlay.Entry | StyleSends.Error},{StyleSends.Hovered},{StyleSends.Selected},7", "the marks over an earlier outline");

        // The shell's step with the bytes, against the host's contract: plan, the adopted send, the held send, a frame.
        var host = new C16Host(); var held = new HeldSend(); ulong sentAdopted = 0; bool changed = true; int? hovered = 2, selected = 5;
        string Adopted() { var outline = new byte[pieces]; outline[0] = JumbleOverlay.Entry; StyleSends.Marks(outline, hovered, selected, errors); return Words(outline); }
        string Ahead() => Words(StyleSends.Held(pieces, hovered, selected, errors, false));
        string? Step()
        {
            (bool adopted, bool ahead) = StyleSends.Plan(host.Adopted, host.Pending, sentAdopted, held.For, changed);
            if (adopted && host.Set(host.Adopted, Adopted())) sentAdopted = host.Adopted;
            if (ahead) held.Send(host.Pending, StyleSends.Held(pieces, hovered, selected, errors, false), (revision, bytes) => host.Set(revision, Words(bytes)) ? 0 : 1);
            changed = false;
            return host.Frame();
        }
        Equal(Step(), Adopted(), "the opening frame");
        Check(held.For == 0 && host.Sets == 1, "a held send with nothing pending");
        // A committed twist hands out revision 2: its first frame draws the pieces' marks, without the old state's word.
        host.Pending = 2;
        Equal(Step(), Ahead(), "revision 2's first frame");
        Check(held.For == 2 && held.Code == 0 && Ahead() != Adopted(), "the held send's record");
        Equal(Step(), Adopted(), "revision 2's second frame");
        // While the core has not finished a revision, the held send is made once, and again only at a change.
        host.Pending = 3; host.Stall = true;
        int before = host.Sets;
        Step();
        Equal(host.Sets - before, 1, "the sends of the first step before an adoption");
        Step(); Step();
        Equal(host.Sets - before, 1, "the sends of the steps with nothing changed");
        hovered = 4; changed = true;
        Step();
        Equal(host.Sets - before, 3, "the sends after the hover moved");
        host.Stall = false;
        Equal(Step(), Ahead(), "revision 3's first frame, after the hover moved");
        Check(Ahead().Split(',')[4] == StyleSends.Hovered.ToString(System.Globalization.CultureInfo.InvariantCulture), "the moved hover in the held bytes");
        Equal(host.Refused, 0, "a send the host refused");
        // A refusal counts as tried: the record keeps the revision and the code, and no second send is planned.
        var refused = new HeldSend(); int asked = 0;
        refused.Send(7, StyleSends.Held(pieces, null, null, Array.Empty<int>(), false), (_, _) => { asked++; return 5; });
        Check(refused.For == 7 && refused.Code == 5 && asked == 1 && !StyleSends.Plan(6, 7, 6, refused.For, false).Held && StyleSends.Plan(6, 7, 6, refused.For, true).Held, "a refused held send");
    }

    // C17 (ADR-D03.10): where the host turns two axes on, a panel's content (empty, loading, error, ready, stale) and
    // its activity (idle, busy) are kept apart, so stale and busy are set together. Off, the one state is as it was.
    private static void D03C17APanelsContentAndActivityAreTwoAxes()
    {
        var one = new PanelStates(); one.Register("tasks");
        one.Set("tasks", PanelCondition.Stale, "older than r 12"); one.Set("tasks", PanelCondition.Busy, "a run works here");
        Check(!one.TwoAxes && one.Of("tasks") == new PanelState(PanelCondition.Busy, "a run works here") && one.BusyOf("tasks") == null, "one axis: busy did not take the state");
        Equal(one.Says("tasks"), "busy", "one axis, as a dump reads it");

        var states = new PanelStates { TwoAxes = true }; int changes = 0; states.Changed += () => changes++;
        states.Register("tasks"); states.Register("scripts");
        states.Set("tasks", PanelCondition.Stale, "older than r 12"); states.Set("tasks", PanelCondition.Busy, " a run works here ");
        Check(states.Of("tasks") == new PanelState(PanelCondition.Stale, "older than r 12") && states.BusyOf("tasks") == new PanelBusy("a run works here") && changes == 2,
            "busy replaced the stale content, or was not kept");
        Equal(states.Says("tasks"), "stale+busy", "stale and busy together");
        states.SetBusy("tasks", "a run works here"); Equal(changes, 2, "an unchanged activity raised a change");
        Refuse(() => states.SetBusy("tasks", " "), "says why");
        // The content changes under the activity, and the activity ends under the content.
        states.Set("tasks", PanelCondition.Ready); Equal(states.Says("tasks"), "ready+busy", "the content went ready under a busy panel");
        states.Set("tasks", PanelCondition.Error, "the file could not be read"); Equal(states.Says("tasks"), "error+busy", "an error under a busy panel");
        states.SetBusy("tasks", null); states.SetBusy("tasks", null);
        Check(states.Says("tasks") == "error" && states.BusyOf("tasks") == null && changes == 5, "idle let the content go, or raised a change twice");
        // The armed stop is of the panel that is busy with that job, and of no other.
        states.SetBusy("tasks", "Sample task", 7); states.SetBusy("scripts", "sweep.6cs"); changes = 0;
        states.ArmedJob = 7; states.ArmedJob = 7;
        Check(states.Armed("tasks") && !states.Armed("scripts") && changes == 1, "the armed job's panel");
        Equal(states.Says("tasks"), "error+" + EscArm.Word, "an armed panel, as a dump reads it"); Equal(states.Says("scripts"), "ready+busy", "a busy panel with no job");
        states.ArmedJob = null; Check(!states.Armed("tasks"), "the arm stayed");
        states.Clear(); states.Clear();
        Check(states.Says("tasks") == "ready" && states.Says("scripts") == "ready" && changes == 3, "Clear left an axis, or raised a change twice");
        // The source's own lines: the box draws stripes and the plate only with two axes, and the tab's ring by its slot.
        string box = Repo("tools/looklab/app/Chrome/Ui/PanelStateBox.cs");
        foreach (string line in new[] { "banner.Visible = two ? stale : !ready;", "if (two) Layers(state, hides, stale);", "public const string Slot = \"panel.stale\";",
            "BusySlot = \"panel.ring.busy\", ArmedSlot = \"panel.ring.armed\"", "public const string PlateSlot = \"panel.plate.\";", "() => states.Ask(id, PanelStates.Cancel)" })
            Check(box.Contains(line, StringComparison.Ordinal), "PanelStateBox.cs lost: " + line);
    }

    // C17 (ADR-D03.11): a tool slot on its panel's two axes. Only a slot in error is the error plate: a refusal and a
    // spent budget are answers, so the panel reads ready and idle; a pending slot is busy over what the panel shows.
    private static void D03C17ARefusedOrBudgetStoppedSlotIsNeverTheErrorPlate()
    {
        foreach (SlotState slot in Enum.GetValues<SlotState>())
        {
            (PanelCondition? content, bool busy) = PanelStates.OfSlot(slot);
            Check((content == PanelCondition.Error) == (slot == SlotState.Error), slot + ": the error plate");
            Check(busy == (slot == SlotState.Pending) && (content == null) == busy, slot + ": the activity");
            var panel = new PanelStates { TwoAxes = true }; panel.SetSlot("tool", slot, "the slot's own sentence");
            Check((panel.Of("tool").Condition == PanelCondition.Error) == (slot == SlotState.Error), slot + ": the panel's content");
            Check(panel.Of("tool").Condition == PanelCondition.Ready || panel.Of("tool").Text == "the slot's own sentence", slot + ": a state that shows says why");
        }
        var states = new PanelStates { TwoAxes = true };
        foreach (SlotState answer in new[] { SlotState.Refused, SlotState.BudgetStopped, SlotState.Ready })
        {
            states.Set("tool", PanelCondition.Error, "an earlier fault"); states.SetBusy("tool", "an earlier run");
            states.SetSlot("tool", answer, "refused: the cap is 4");
            Equal(states.Says("tool"), "ready", answer + " on a panel");
        }
        states.SetSlot("tool", SlotState.Stale, "older than r 12"); states.SetSlot("tool", SlotState.Pending, "searching", 3);
        Check(states.Of("tool") == new PanelState(PanelCondition.Stale, "older than r 12") && states.BusyOf("tool") == new PanelBusy("searching", 3), "a pending slot replaced what the panel shows");
        states.SetSlot("tool", SlotState.Empty, "nothing asked yet"); Equal(states.Says("tool"), "empty", "an empty slot");
        Refuse(() => states.SetSlot("tool", SlotState.Error, null), "says why");
    }

    // C17 (ADR-D03.10, .53): a host's jobs on the panels. A panel is busy with its origin's running job that started
    // last; the armed stop is that panel's; Cancel on the panel stops its job, and a busy state with no job is let go.
    private static void D03C17TheJobsShowOnTheirPanels()
    {
        var states = new PanelStates { TwoAxes = true }; var jobs = new FeedbackModel();
        var panels = new Dictionary<string, string>(StringComparer.Ordinal) { ["tasks"] = "tasks", ["script"] = "scripts" };
        jobs.Changed += () => PanelJobs.Show(states, jobs, panels);
        TaskItem first = jobs.Start("Sample task", "tasks", true), script = jobs.Start("sweep.6cs", "script", false), second = jobs.Start("Second task", "tasks", true);
        Check(states.BusyOf("tasks") == new PanelBusy("Second task", second.Id) && states.BusyOf("scripts") == new PanelBusy("sweep.6cs", script.Id), "each origin's last running job");
        Check(EscArm.Press(jobs) == EscStep.Armed && states.Armed("tasks") && !states.Armed("scripts"), "the armed stop is not on the job's panel");
        Check(PanelJobs.Cancel(states, jobs, "scripts") == null && jobs.Tasks.Single(t => t.Id == script.Id).State == TaskState.Cancelled && states.BusyOf("scripts") == null,
            "Cancel on Scripts did not stop its job");
        Check(states.Armed("tasks"), "another panel's Cancel let the arm go");
        Check(PanelJobs.Cancel(states, jobs, "tasks") == null && states.BusyOf("tasks") == new PanelBusy("Sample task", first.Id) && states.ArmedJob == null,
            "Cancel on Tasks did not stop the armed job and show the one before it");
        jobs.Finish(first.Id, true); Equal(states.Says("tasks"), "ready", "a finished job left its panel busy");
        Equal(PanelJobs.Cancel(states, jobs, "tasks"), null, "Cancel on an idle panel");
        // A busy state that names no job is not the jobs' to end, and Cancel lets it go with its sentence.
        states.SetBusy("tasks", "a specimen works here"); jobs.Log("a change of the jobs");
        PanelJobs.Show(states, jobs, panels);
        Equal(states.Says("tasks"), "ready+busy", "the jobs ended a busy state that was not theirs");
        Equal(PanelJobs.Cancel(states, jobs, "tasks"), "cancelled a specimen works here", "Cancel on a busy state with no job");
        Equal(states.Says("tasks"), "ready", "the cancelled state stayed");
        // A busy state whose job has ended elsewhere is let go the same way.
        states.SetBusy("scripts", "an old run", script.Id);
        Equal(PanelJobs.Cancel(states, jobs, "scripts"), "cancelled an old run", "Cancel on a job that had ended");
        // The shell turns the axes on with D02, shows the sample's jobs and answers Cancel; the demo leaves Cancel alone.
        string shell = Repo("renderer/shell/project/ShellChrome.cs");
        foreach (string line in new[] { "frame.PanelStates.TwoAxes = ShellJumble.On;", "{ [\"tasks\"] = \"tasks\", [\"script\"] = \"scripts\" }",
            "jobs.Changed += () => PanelJobs.Show(panelStates, jobs, jobPanels);", "if (action == PanelStates.Cancel && PanelJobs.Cancel(panelStates, jobs, id) is { } cancelled) frame.Say(cancelled);" })
            Check(shell.Contains(line, StringComparison.Ordinal), "ShellChrome.cs lost: " + line);
        Check(Repo("tools/looklab/app/Live/SampleMount.cs").Contains("if (action == PanelStates.Cancel) return; frame.PanelStates.Set(id, PanelCondition.Ready);", StringComparison.Ordinal),
            "the demo answers a panel's Cancel");
        Check(Repo("tools/looklab/app/Live/LabFrame.cs").IndexOf("TwoAxes", StringComparison.Ordinal) < 0, "Look Lab's own host turns two axes on");
    }

    // C18 (ADR-D03.3): the model says why a drop would be refused without making it, and that reason is the one the
    // drop itself gives, for every pane, target and zone; a drop it has no reason against is made.
    private static void D03C18ADropSaysItsReasonBeforeItIsMade()
    {
        var model = new FrameModel(); int changes = 0;
        Check(model.Drop("editor", FrameModel.Pair, DropZone.Right) && model.Drop("log", "editor", DropZone.Tab), "the arrangement could not be made");
        model.Changed += () => changes++;
        string before = model.Store();
        foreach (string pane in new[] { FrameModel.Pair, "editor", "log", "canvas" })
            foreach (string target in new[] { FrameModel.Pair, "editor", "log", "closed" })
                foreach (DropZone zone in PaneDrops.Zones)
                {
                    string? reason = model.DropReason(pane, target, zone);
                    Check(changes == 0 && model.Store() == before && model.Refusal == null, $"asking about {pane} on {target} changed the frame");
                    var copy = new FrameModel(); Check(copy.Apply(before), "the stored arrangement was refused");
                    bool made = copy.Drop(pane, target, zone);
                    Check(made == (reason == null) && copy.Refusal == reason, $"{pane} on {target} at {zone}: the reason before ({reason}) is not the drop's ({copy.Refusal})");
                    if (!made) Equal(copy.Store(), before, "a refused drop changed the frame");
                }
        Equal(model.DropReason(FrameModel.Pair, "editor", DropZone.Left), "the main pair stays where the workspace puts it; arrange other panes around it", "the pair by a drag");
        Equal(model.DropReason("editor", FrameModel.Pair, DropZone.Tab), "a tab here would hide the Global and Local views; drop beside the pair instead", "a tab on the pair");
        Equal(model.DropReason("editor", "editor", DropZone.Left), "a pane cannot be dropped on itself", "a pane on itself");
        Equal(model.DropReason("canvas", "closed", DropZone.Left), "closed is not open", "a target that is not open");
        Equal(model.DropReason("canvas", FrameModel.Pair, DropZone.Bottom), null, "a pane that opens below the pair");
    }

    // C18 (ADR-D03.3): the zones a drag draws over the pane under the pointer. Each edge's outer quarter is that
    // edge's zone, by the nearest edge; the middle is the tab zone; a zone draws where the dropped pane would lie.
    private static void D03C18TheDropZonesOfATarget()
    {
        Sequence(PaneDrops.Zones, new[] { DropZone.Left, DropZone.Right, DropZone.Top, DropZone.Bottom, DropZone.Tab });
        const double w = 400, h = 200;
        foreach ((double x, double y, DropZone zone) in new[] { (10.0, 100.0, DropZone.Left), (99, 100, DropZone.Left), (390, 100, DropZone.Right), (301, 100, DropZone.Right), (200, 5, DropZone.Top),
            (200, 49, DropZone.Top), (200, 195, DropZone.Bottom), (200, 151, DropZone.Bottom), (200, 100, DropZone.Tab), (101, 51, DropZone.Tab), (299, 149, DropZone.Tab),
            // A corner is the nearer edge's, by its share of the side.
            (20, 5, DropZone.Top), (5, 20, DropZone.Left), (395, 180, DropZone.Right), (380, 199, DropZone.Bottom), (0, 0, DropZone.Left), (400, 200, DropZone.Right) })
            Equal(PaneDrops.ZoneAt(w, h, x, y), zone, $"the zone at {x}, {y}");
        foreach ((double x, double y) in new[] { (-1.0, 100.0), (401, 100), (200, -1), (200, 201), (double.NaN, 100) })
            Equal(PaneDrops.ZoneAt(w, h, x, y), null, $"a point outside the target, {x}, {y}");
        Check(PaneDrops.ZoneAt(0, h, 0, 10) == null && PaneDrops.ZoneAt(w, 0, 10, 0) == null, "a target with no size has a zone");
        // Each zone draws the part a dropped pane takes: the model's split gives it two fifths of the target.
        Equal(PaneDrops.Rect(DropZone.Left, w, h), (0, 0, 160, 200), "left"); Equal(PaneDrops.Rect(DropZone.Right, w, h), (240, 0, 160, 200), "right");
        Equal(PaneDrops.Rect(DropZone.Top, w, h), (0, 0, 400, 80), "top"); Equal(PaneDrops.Rect(DropZone.Bottom, w, h), (0, 120, 400, 80), "bottom");
        Equal(PaneDrops.Rect(DropZone.Tab, w, h), (0, 0, 400, 200), "tab");
        var model = new FrameModel(); model.Drop("editor", FrameModel.Pair, DropZone.Left);
        Check(model.Centre.IsSplit && model.Centre.Ratio == PaneDrops.Share && model.Centre.A!.Tabs.Contains("editor"), "the zone's share is not the split's");
        // The hint: where the pane would go, or "Not here" with the model's reason.
        Equal(PaneDrops.Hint("Editor", DropZone.Left, "the views", null), "Editor: left of the views", "left"); Equal(PaneDrops.Hint("Editor", DropZone.Right, "Log", null), "Editor: right of Log", "right");
        Equal(PaneDrops.Hint("Editor", DropZone.Top, "Log", null), "Editor: above Log", "top"); Equal(PaneDrops.Hint("Editor", DropZone.Bottom, "Log", null), "Editor: below Log", "bottom");
        Equal(PaneDrops.Hint("Editor", DropZone.Tab, "Log", null), "Editor: a tab with Log", "tab");
        Equal(PaneDrops.Hint("Editor", DropZone.Tab, "the views", "a tab here would hide the views"), "Not here: a tab here would hide the views", "a refused zone");
    }

    // C18 (ADR-D03.3): "Move pane" (the draft row pane.move, CR-D03-11). A call takes one pane to an edge of the
    // centre; with no edge it steps the pane to the next one; with no pane it moves the free pane used last; the locked
    // pair moves this way, as "views", and keeps the larger share. The pair is never closed, tabbed or doubled by it.
    private static void D03C18MovePaneTakesAPaneToAnEdge()
    {
        string Title(string pane) => pane == FrameModel.Pair ? "the views" : char.ToUpperInvariant(pane[0]) + pane.Substring(1);
        var model = new FrameModel();
        Equal(PaneMoves.Describe(model.Centre), "pair", "the centre with the pair alone");
        Equal(PaneMoves.Reason(model, null), PaneMoves.NoPane, "no free pane"); Equal(PaneMoves.Reason(model, ":views"), "no other pane is open: the views fill the centre", "the pair alone");
        Check(PaneMoves.Run(model, null, Title) == null && PaneMoves.Run(model, "left:views", Title) == null && PaneMoves.Describe(model.Centre) == "pair", "a refused call moved a pane");
        foreach (string bad in new[] { "sideways", "left:", "left:editor:more", "tab", "Left" }) Equal(PaneMoves.Reason(model, bad), PaneMoves.ArgumentWords, "the argument " + bad);
        model.Drop("editor", FrameModel.Pair, DropZone.Right);
        Equal(PaneMoves.Describe(model.Centre), "[pair | editor]", "a pane opened beside the pair"); Equal(PaneMoves.EdgeOf(model, "editor"), DropZone.Right, "the edge it lies along");
        Equal(PaneMoves.Reason(model, "left:canvas"), "canvas is not open", "a pane that is not open"); Equal(PaneMoves.Reason(model, "right"), PaneMoves.There, "the edge it lies along already");
        Check(PaneMoves.Run(model, "right", Title) == null && PaneMoves.Describe(model.Centre) == "[pair | editor]", "a move to its own edge changed the frame");
        // The row alone, run again, takes the pane round the centre: after the right come the bottom, the left and the top.
        var said = new List<string?>(); var shown = new List<string>();
        for (int i = 0; i < 4; i++) { said.Add(PaneMoves.Run(model, null, Title)); shown.Add(PaneMoves.Describe(model.Centre)); }
        Sequence(said, new[] { "Editor: moved to the bottom edge", "Editor: moved to the left edge", "Editor: moved to the top edge", "Editor: moved to the right edge" }, "what the steps said");
        Sequence(shown, new[] { "[pair / editor]", "[editor | pair]", "[editor / pair]", "[pair | editor]" }, "where the steps took the pane");
        Check(model.Centre.Ratio == 1 - FrameModel.MovedShare, "a moved free pane does not take the smaller share");
        // The pair moves the same way, by its name, and keeps the larger share.
        Equal(PaneMoves.Run(model, "down:views", Title), "the views: moved to the bottom edge", "the pair by the keyboard");
        Check(PaneMoves.Describe(model.Centre) == "[editor / pair]" && model.Centre.Ratio == FrameModel.MovedShare, "the pair did not move below with the larger share");
        Equal(PaneMoves.Run(model, ":views", Title), "the views: moved to the left edge", "the pair stepped to its next edge");
        Check(PaneMoves.Describe(model.Centre) == "[pair | editor]" && model.Centre.Ratio == 1 - FrameModel.MovedShare, "the pair did not move left with the larger share");
        // With more panes: the one used last moves where none is named; a named one moves across the whole side.
        model.Drop("log", "editor", DropZone.Tab); model.Drop("canvas", "editor", DropZone.Bottom);
        Equal(PaneMoves.Describe(model.Centre), "[pair | [editor+log / canvas]]", "three free panes"); Equal(model.LastFree, "canvas", "the pane used last");
        Equal(PaneMoves.EdgeOf(model, "canvas"), null, "a pane inside the arrangement lies along no edge");
        Equal(PaneMoves.Run(model, null, Title), "Canvas: moved to the right edge", "a pane at no edge goes to the right");
        Equal(PaneMoves.Describe(model.Centre), "[[pair | editor+log] | canvas]", "the pane used last, moved");
        Equal(PaneMoves.Run(model, "up:log", Title), "Log: moved to the top edge", "a tab by its name");
        Equal(PaneMoves.Describe(model.Centre), "[log / [[pair | editor] | canvas]]", "a tab left its group"); Equal(model.LastFree, "log", "the moved pane is the one used last");
        model.Activate("editor"); Equal(PaneMoves.Pane(model, null), "editor", "an activated pane is the one used last");
        model.Close("editor"); Check(model.LastFree == null && PaneMoves.Pane(model, null) == "canvas", "a closed pane stayed the one used last");
        Equal(PaneMoves.Run(model, "down:views", Title), "the views: moved to the bottom edge", "the pair past two panes");
        Equal(PaneMoves.Describe(model.Centre), "[[log / canvas] / pair]", "the pair below the rest");
        Check(model.Centre.Panes().Count(pane => pane == FrameModel.Pair) == 1 && new FrameModel().Apply(model.Store()), "the moves left an arrangement the frame does not take");
        Check(!model.MoveToEdge("log", DropZone.Tab) && model.Refusal == "a pane moves to an edge: left, right, up or down", "a move to the tab zone");
        // The shell carries the row, turns the drag on with D02 and dumps the arrangement; Look Lab's own host does not.
        string rows = Repo("renderer/shell/project/D03/RowsC.cs"), shell = Repo("renderer/shell/project/ShellChrome.cs");
        foreach (string line in new[] { "|| (command == PaneMoves.Row && Frame?.Invoke() != null)", "PaneMoves.Row => Frame?.Invoke() is { } framed ? PaneMoves.Reason(framed.Model, argument) : PaneMoves.NoPane,",
            "if (Frame?.Invoke() is { } framed && PaneMoves.Run(framed.Model, argument, framed.PaneTitle) is { } moved) framed.Say(moved);", "PaneMoves.Describe(arranged.Model.Centre)" })
            Check(rows.Contains(line, StringComparison.Ordinal), "RowsC.cs lost: " + line);
        Check(shell.Contains("frame.PaneDrags = ShellJumble.On;", StringComparison.Ordinal), "the shell does not turn the pane drag on with D02");
        Check(Repo("tools/looklab/app/Live/LabFrame.cs").IndexOf("PaneDrags", StringComparison.Ordinal) < 0, "Look Lab's own host turns the pane drag on");
        string layer = Repo("tools/looklab/app/Chrome/Ui/PaneDrag.cs");
        foreach (string line in new[] { "Reason = own != null ? own.Reason(target, zone) : frame.Model.DropReason(pane, target, zone);", "return drop && pane != null && target != null && zone is { } to && (with != null ? with.Drop(target, to) : frame.Model.Drop(pane, target, to));",
            "hint.Text = PaneDrops.Hint(own?.Title ?? frame.PaneTitle(pane), shown, frame.PaneTitle(Target!), Reason);" })
            Check(layer.Contains(line, StringComparison.Ordinal), "PaneDrag.cs lost: " + line);
    }

    // C25 (LV1; D03-C-17): the table's camera.zoom and camera.center, read for a host with a zoom and a pan: in, out
    // or a factor of the opening zoom, after the view's name where one is named; the notches by the wheel's own step;
    // and each row's reason before the press.
    private static void D03C25TheCameraRowsReadAZoomAndACentre()
    {
        Check(CameraRows.Zoom("in") == new ZoomAsk(null, 1, null) && CameraRows.Zoom("out") == new ZoomAsk(null, -1, null), "in and out are not one notch");
        Check(CameraRows.Zoom("2") == new ZoomAsk(null, 0, 2) && CameraRows.Zoom("1.5") == new ZoomAsk(null, 0, 1.5), "a factor is not read");
        Check(CameraRows.Zoom("local in") == new ZoomAsk(ViewPresets.Local, 1, null) && CameraRows.Zoom("local:in") == CameraRows.Zoom("Local In")
            && CameraRows.Zoom("global:2") == new ZoomAsk(ViewPresets.Global, 0, 2), "a named view is not read, by a space or as a typed line joins its words");
        foreach (string? bad in new[] { null, "", "  ", "near", "0", "-2", "2x", "1e3", "local", "left in", "local in out", "in local" })
            Check(CameraRows.Zoom(bad) == null, $"\"{bad}\" was read as a zoom");

        const double step = 1.1, min = .5, max = 16;
        Equal(CameraRows.Notches(new ZoomAsk(null, 1, null), 3, step), 1.0, "in is one notch"); Equal(CameraRows.Notches(new ZoomAsk(null, -1, null), 3, step), -1.0, "out is one notch");
        double notches = CameraRows.Notches(new ZoomAsk(null, 0, 2), 1, step);
        Check(Math.Abs(Math.Pow(step, notches) - 2) < 1e-12 && Math.Abs(CameraRows.Notches(new ZoomAsk(null, 0, 1), 2, step) + notches) < 1e-12, "the notches to a factor are not the wheel's");

        var zooms = new Dictionary<string, double> { [ViewPresets.Global] = 1, [ViewPresets.Local] = 16 };
        string? Why(string? argument, string routed = ViewPresets.Global) => CameraRows.ZoomReason(argument, routed, view => zooms[view], min, max);
        Equal(Why(null), CameraRows.ZoomForm, "no argument"); Equal(Why("near"), CameraRows.ZoomForm, "a word that is no zoom");
        Check(Why("in") == null && Why("2") == null && Why("local:out") == null && Why("global out") == null, "a zoom the view can make is refused");
        Equal(Why("1"), "Global is at 1 times its opening zoom already", "the factor the view has");
        Equal(Why("in", ViewPresets.Local), "Local is at its largest zoom, 16 times its opening zoom", "a notch past the largest zoom, on the routed view");
        Equal(Why("local in"), "Local is at its largest zoom, 16 times its opening zoom", "a notch past the largest zoom, on the named view");
        zooms[ViewPresets.Global] = .5;
        Equal(Why("out"), "Global is at its smallest zoom, 0.5 times its opening zoom", "a notch past the smallest zoom");
        Equal(Why("17"), "the zoom stays between 0.5 and 16 times the opening zoom", "a factor past the largest"); Equal(Why("0.4"), Why("17"), "a factor past the smallest");
        Equal(CameraRows.Zoomed(ViewPresets.Local, 1.2100000001), "Local: zoom 1.21 times its opening zoom", "what the row says");

        Check(CameraRows.Center(null, out string? none) && none == null && CameraRows.Center("local", out string? local) && local == ViewPresets.Local
            && CameraRows.Center("Global", out string? global) && global == ViewPresets.Global, "the centre row's forms");
        Check(!CameraRows.Center("c12", out _) && !CameraRows.Center("local c12", out _), "a cell to centre on is read, and no view turns to one");
        var moved = new HashSet<string> { ViewPresets.Local };
        Equal(CameraRows.CenterReason("c12", ViewPresets.Global, moved.Contains), CameraRows.CenterForm, "a cell");
        Equal(CameraRows.CenterReason(null, ViewPresets.Global, moved.Contains), "Global's picture is in the middle of its pane already", "a picture that was not moved");
        Check(CameraRows.CenterReason(null, ViewPresets.Local, moved.Contains) == null && CameraRows.CenterReason("local", ViewPresets.Global, moved.Contains) == null, "a moved picture is not centred");
        Equal(CameraRows.Centred(ViewPresets.Local), "Local: the picture is back in the middle of its pane", "what the row says");

        // The table has both rows with their typed arguments, and the shell carries them out by the wheel's zoom and
        // the pan's reset; Look Lab's own host has neither a zoom nor a pan and does not.
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Sequence(registry.Commands[CameraRows.ZoomRow].Arguments.Select(a => a.Kind), new[] { "ViewId", "DisplayScale" }, "camera.zoom's typed arguments");
        Sequence(registry.Commands[CameraRows.CenterRow].Arguments.Select(a => a.Kind), new[] { "ViewId", "CellId" }, "camera.center's typed arguments");
        string rows = Repo("renderer/shell/project/D03/RowsC.cs"), zoom = Repo("renderer/shell/project/D02/ShellZoom.cs");
        foreach (string line in new[] { "|| command == CameraRows.ZoomRow || command == CameraRows.CenterRow",
            "CameraRows.ZoomRow => CameraRows.ZoomReason(argument, Routed().Id, ZoomOf, ShellZoom.MinFactor, ShellZoom.MaxFactor),",
            "CameraRows.CenterRow => CameraRows.CenterReason(argument, Routed().Id, Panned),",
            "if (ShellJumble.Zoom.Wheel(CoreView(view), CameraRows.Notches(ask, ZoomOf(view), ShellZoom.Step)))",
            "ShellJumble.Pan.Reset(CoreView(view));",
            "private static double ZoomOf(string view) => ShellJumble.Zoom.Target(CoreView(view));",
            "private static bool Panned(string view) => ShellJumble.Pan.Offset(CoreView(view)) != Vector2.Zero;" })
            Check(rows.Contains(line, StringComparison.Ordinal), "RowsC.cs lost: " + line);
        foreach (string line in new[] { "public const double Step = 1.1;", "public const double MinFactor = .5;", "public const double MaxFactor = 16;",
            "public double Target(ulong view) => _views.TryGetValue(view, out var ease) ? ease.Target : 1;" })
            Check(zoom.Contains(line, StringComparison.Ordinal), "ShellZoom.cs lost: " + line);
        Check(Repo("tools/looklab/app/Live/LabFrame.cs").IndexOf("CameraRows", StringComparison.Ordinal) < 0 && Repo("tools/looklab/app/Live/LabSolve.cs").IndexOf("CameraRows", StringComparison.Ordinal) < 0,
            "Look Lab's own host carries out a camera row");
    }

    // C25 (LV1; D03-C-17): object.locate's object on sample data: a piece or a position of the working orbit, the line
    // object.inspect says of it, and its box in a view's block map.
    private static void D03C25LocateSelectsAPieceOrAPositionOfTheWorkingOrbit()
    {
        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State;
        Equal(state.Orbit, 25, "the sample's working orbit");
        Check(ObjectRows.Read(state, "pc1372") == new LocatedObject(25, true, 1372) && ObjectRows.Read(state, " p2745 ") == new LocatedObject(25, false, 2745), "a piece and a position are not read");
        Check(ObjectRows.Read(state, "pc0000") is { IsPiece: true, Index: 0 } && ObjectRows.Read(state, "p3599") is { IsPiece: false, Index: 3599 }, "the first piece and the last position");
        foreach (string? bad in new[] { null, "", " ", "pc", "p", "1372", "pc3600", "p3600", "pc-1", "pc13x2", "PC1372", "O25", "c12", "pc1372 left", "pc1372 local p2745", "local pc1372" })
            Check(ObjectRows.Read(state, bad) == null, $"\"{bad}\" was read as an object");
        Check(ObjectRows.Reason(state, "pc1372") == null && ObjectRows.Reason(state, "p0000") == null, "an object of the orbit is refused");
        // The table's row takes a view after the object; both views outline it, so the view's name is read and not needed.
        Check(ObjectRows.Read(state, "pc1372 local") == new LocatedObject(25, true, 1372) && ObjectRows.Read(state, "p2745:Global") == new LocatedObject(25, false, 2745), "a view after the object is not read");
        Equal(ObjectRows.Reason(state, null), ObjectRows.Form, "no argument"); Equal(ObjectRows.Reason(state, "  "), ObjectRows.Form, "spaces");
        Equal(ObjectRows.Reason(state, "pc3600"), "O25 has no pc3600; " + ObjectRows.Form, "a piece past the orbit's count");

        // The line: a piece away from Home and one at Home; a position that holds another piece and one that holds its own.
        LocatedObject piece = ObjectRows.Read(state, "pc1372")!, position = ObjectRows.Read(state, "p2745")!;
        Check(piece.Name == "pc1372" && piece.Place(state) == 2745 && position.Name == "p2745" && position.Place(state) == 2745, "the names and the places");
        Equal(ObjectRows.Line(state, piece), "pc1372 of O25 is at p2745; its Home is p1372", "a piece away from Home");
        Equal(ObjectRows.Said(state, piece), "Located: pc1372 of O25 is at p2745; its Home is p1372", "what the locate row says");
        Equal(ObjectRows.Line(state, ObjectRows.Read(state, "pc0007")!), "pc0007 of O25 is at Home, p0007", "a piece at Home");
        Equal(ObjectRows.Line(state, position), "p2745 of O25 holds pc1372; its own piece is at p0518", "a position that holds another piece");
        Equal(ObjectRows.Line(state, ObjectRows.Read(state, "p0007")!), "p0007 of O25 holds its own piece, pc0007", "a position that holds its own piece");
        Check(ObjectRows.Held(state, 25, 2745) == 1372 && ObjectRows.Held(state, 25, 7) == 7, "the piece a position holds");

        // The mark: one box under its own name, with the placeholder of a named block's outline, where the view's
        // projection shows the place; a piece is marked where it is and a position where it lies.
        Func<int, int, (double X, double Y)?> shows = (orbit, at) => orbit == 25 && at == 2745 ? (.25, .75) : null;
        Check(ObjectRows.MarkOf(state, piece, shows) == new BlockMark(ObjectRows.Mark, BlockKind.Named, true, 1372, .25, .75), "the piece's mark");
        Check(ObjectRows.MarkOf(state, position, shows) is { Piece: 2745, X: .25, Y: .75, Outlined: true }, "the position's mark");
        Check(ObjectRows.MarkOf(state, piece, (_, _) => null) == null && ObjectRows.MarkOf(state, piece, null) == null && ObjectRows.MarkOf(state, null, shows) == null, "a mark with no place, no projection or no object");
        Equal(BlockPlaces.Role(BlockKind.Named), "block.outline.referenced", "the outline's placeholder");
        BlockBox box = BlockPlaces.Boxes(new[] { new BlockMark("Pair A", BlockKind.Named, true, 3, .1, .1), ObjectRows.MarkOf(state, piece, shows)! }).Single(b => b.Block == ObjectRows.Mark);
        Check(box.X == .25 && box.Y == .75 && box.Width == 0 && box.Height == 0, "the located object's box is not its own");
        Check(new LibraryModel().NameReason(ObjectRows.Mark) == LibraryModel.NameRule, "a Library record can take the mark's name");
        // The object keeps its orbit: in another state the line still reads that orbit.
        demo.NextState();
        Check(demo.State.Orbit != 25 && ObjectRows.Line(demo.State, piece).StartsWith("pc1372 of O25 is at ", StringComparison.Ordinal), "the located piece lost its orbit with the state");

        // The sample carries the three rows out, and both hosts read their reasons before the press.
        string lab = Repo("tools/looklab/app/Live/LabSolve.cs");
        foreach (string line in new[] { "ObjectRows.LocateRow or ObjectRows.InspectRow or ObjectRows.ClearRow or",
            "ObjectRows.MarkOf(Demo.State, Located, project) is { } mark ? marks.Append(mark).ToArray() : marks;",
            "if (why == null) { Located = ObjectRows.Read(Demo.State, argument); said = ObjectRows.Said(Demo.State, Located!); GlobalBlocks?.Again(); LocalBlocks?.Again(); }",
            "if (why == null) said = ObjectRows.Line(Demo.State, argument != null ? ObjectRows.Read(Demo.State, argument)! : Located!);",
            "ObjectRows.InspectRow => argument != null ? ObjectRows.Reason(Demo.State, argument) : Located == null ? ObjectRows.Nothing : null," })
            Check(lab.Contains(line, StringComparison.Ordinal), "LabSolve.cs lost: " + line);
        Check(Repo("tools/looklab/app/Live/SampleMount.cs").Contains("ObjectRows.LocateRow or ObjectRows.InspectRow or ObjectRows.ClearRow => Solve.ObjectReason(command, argument),", StringComparison.Ordinal),
            "the shell's sample does not read the object rows' reasons before the press");
        Check(Repo("tools/looklab/app/Live/LabFrame.cs").Contains("ObjectRows.LocateRow or ObjectRows.InspectRow or ObjectRows.ClearRow => Solves.TryGetValue(frame, out LabSolve? looking) ? looking.ObjectReason(command, argument) : NotInSample,", StringComparison.Ordinal),
            "Look Lab's host does not read the object rows' reasons before the press");
        // A typed line reaches the row with the object's name whole.
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        TypedCall? call = CallLine.Read("> " + ObjectRows.LocateRow + " pc1372", registry);
        Check(call != null && call.Command == ObjectRows.LocateRow && call.Argument == "pc1372", $"the typed locate row reads as {call?.Command} with {call?.Argument ?? "no argument"}");
        TypedCall? zoomed = CallLine.Read("> " + CameraRows.ZoomRow + " local in", registry);
        Check(zoomed != null && CameraRows.Zoom(zoomed.Argument) == new ZoomAsk(ViewPresets.Local, 1, null), $"the typed zoom row reads as {zoomed?.Argument ?? "no argument"}");
    }

    // ADR-D03 C22 (ADR-D03.23; ADR-D01.69; D03-C-14, the marks): a block's attained, protected and selected marks are
    // three separate facts, each read from what sample data says, and none claimed where the sample cannot tell.
    private static void D03C22BlockMarksAreThreeSeparateFacts()
    {
        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State; int orbit = state.Orbit;
        IReadOnlyDictionary<int, int> displaced = state.Displaced(orbit);
        Check(displaced.Count > 0, "the sample state has no displaced piece");
        int away = displaced.First().Value, at = BlockPlaces.Where(state, orbit, away);
        Check(at != away, "the displaced piece is at its own position");
        int[] still = Enumerable.Range(0, state.Facts.Pieces).Where(piece => !displaced.ContainsKey(piece) && !displaced.Values.Contains(piece)).Take(4).ToArray();
        Equal(still.Length, 4, "the sample orbit's pieces at home");

        // The marks are the design system's three placeholder glyphs, in the order drawn.
        Equal(string.Join(" ", BlockStates.Marks.Select(mark => mark.Role)), "block.mark.attained block.mark.protected block.mark.selected", "the marks' roles");
        Equal(string.Join(" ", BlockStates.Marks.Select(mark => mark.Word)), "attained protected selected", "the marks' words");
        foreach ((_, string role, _) in BlockStates.Marks)
            Check(InstrumentPlaceholders.Resolve(role) is { Form: PlaceholderForm.Glyph }, role + " is not a placeholder glyph");
        Equal(string.Join(" ", BlockStates.Roles(BlockState.Attained | BlockState.Selected)), "block.mark.attained block.mark.selected", "two facts draw two marks");
        Equal(BlockStates.Roles(BlockState.None).Count(), 0, "a block in none of the three states draws no mark");

        var set = new BlockSet(state.Atlas); var locks = new PositionLocks();
        Block home = set.Home(orbit), named = set.Define("Corner block", orbit, still[0], still[1]);
        state.Residual.Protection = ProtectionKinds.None;

        // Selected: the active block alone (ADR-D03.22), with members or without.
        Check(ReferenceEquals(set.Active(null, orbit), home) && ReferenceEquals(set.Active("Corner block", orbit), named), "the active block");
        Equal(BlockStates.Of(home, state, locks, home), BlockState.Selected, "an empty active block is selected and nothing else");
        Equal(BlockStates.Of(home, state, locks, named), BlockState.None, "an empty block that is not active");
        Equal(BlockStates.Of(named, state, locks, named), BlockState.Selected, "the selected block");
        Equal(BlockStates.Of(named, state, locks, home), BlockState.None, "a named block that is not selected");

        // Attained: a Home block whose members are all home, in an orbit whose orientation and frame counts are known
        // and zero. The sample says orientation as an orbit's count only, so any other count tells nothing of a piece.
        Equal(set.Add(home, orbit, still[2]), null, "a home piece joins the Home block");
        Equal(set.Add(home, orbit, still[3]), null, "a second home piece joins");
        (state.Residual.Orientation, state.Residual.UnknownFrames) = (3, 0);
        Check(!BlockStates.Attained(home, state), "an orbit with misoriented pieces: the sample cannot tell which, and the block is told as attained");
        (state.Residual.Orientation, state.Residual.UnknownFrames) = (null, 0);
        Check(!BlockStates.Attained(home, state), "an unknown orientation count tells the block as attained");
        (state.Residual.Orientation, state.Residual.UnknownFrames) = (0, 2);
        Check(!BlockStates.Attained(home, state), "unknown frames tell the block as attained");
        (state.Residual.Orientation, state.Residual.UnknownFrames) = (0, 0);
        Check(BlockStates.Attained(home, state), "every member is home and the orbit's counts are zero: the Home block is not attained");
        Equal(set.Add(home, orbit, away), null, "a displaced piece joins the Home block");
        Check(!BlockStates.Attained(home, state), "a member is away from home and the block is attained");
        Equal(set.Remove(home, orbit, away), null, "the displaced piece leaves");
        Check(BlockStates.Attained(home, state), "the block is attained again");
        // A named (referenced) block's condition is relations the sample does not hold.
        Check(!BlockStates.Attained(named, state), "a named block is told as attained");

        // Protected: every position the members sit at now is one the solver protected.
        Check(!BlockStates.Protected(named, state, locks), "nothing is protected");
        Equal(locks.Protect(state, still[0]), null, "one member's position is protected");
        Check(!BlockStates.Protected(named, state, locks), "one of two members' positions protects the block");
        Equal(locks.Protect(state, still[1]), null, "the other member's position is protected");
        Check(BlockStates.Protected(named, state, locks), "both members' positions are protected and the block is not");
        Block moved = set.Define("Moved block", orbit, away);
        Equal(locks.Protect(state, away), null, "the displaced piece's Home position is protected");
        Check(!BlockStates.Protected(moved, state, locks), "a member's Home position protects a member that is elsewhere");
        Equal(locks.Protect(state, at), null, "the position the displaced piece sits at is protected");
        Check(BlockStates.Protected(moved, state, locks), "the position a member sits at now is protected and the block is not");
        foreach (int position in new[] { still[0], still[1], away, at }) Equal(locks.Release(state, position), null, "a release");
        Check(!BlockStates.Protected(named, state, locks) && !BlockStates.Protected(moved, state, locks), "a released block stays protected");
        // The orbit's identity and block locks name no piece and no block: they protect no block here.
        state.Residual.Protection = ProtectionKinds.Position | ProtectionKinds.Identity | ProtectionKinds.Block;
        Check(!BlockStates.Protected(named, state, locks) && !BlockStates.Protected(home, state, locks), "an orbit's partial flags protect a block");
        // The orbit locked whole protects each of its blocks that has a member.
        state.Residual.Protection |= ProtectionKinds.Orbit;
        Check(BlockStates.Protected(named, state, locks) && BlockStates.Protected(home, state, locks), "a whole lock protects no block");
        Block empty = set.Define("Empty block", orbit);
        Check(!BlockStates.Protected(empty, state, locks) && !BlockStates.Attained(empty, state), "an empty block is protected or attained");

        // The three are separate: a block carries all of them at once, and each leaves alone.
        Equal(BlockStates.Of(home, state, locks, home), BlockState.Attained | BlockState.Protected | BlockState.Selected, "a block in all three states");
        Equal(BlockStates.Of(home, state, locks, named), BlockState.Attained | BlockState.Protected, "attained and protected, not selected");
        Equal(BlockStates.Of(named, state, locks, named), BlockState.Protected | BlockState.Selected, "protected and selected, not attained");
        state.Residual.Protection &= ~ProtectionKinds.Orbit;
        Equal(BlockStates.Of(home, state, locks, named), BlockState.Attained, "attained alone");
    }

    // C23 (ADR-D01.36, .45; D03-F-02): a main view's gestures as icons with their words, on a row of their own under
    // the line's cap, and the view's set and effective values where the two differ.
    private static void D03C23TheViewLinesGesturesAndValues()
    {
        // The icon follows what the hand does: a drag, the wheel or a click. Anything else is a key.
        Equal(ViewGestures.Of("drag: turn"), new ViewGesture(ViewGestures.Drag, "drag: turn"));
        Equal(ViewGestures.Of("right drag: turn in 4D").Icon, ViewGestures.Drag);
        Equal(ViewGestures.Of("Ctrl+drag: pan").Icon, ViewGestures.Drag);
        Equal(ViewGestures.Of("wheel: zoom").Icon, ViewGestures.Wheel);
        Equal(ViewGestures.Of("click: select").Icon, ViewGestures.Click);
        Equal(ViewGestures.Of("right click: menu").Icon, ViewGestures.Click);
        Equal(ViewGestures.Of("J K L: twist").Icon, ViewGestures.Keys);
        Equal(ViewGestures.Of("Shift: inverse").Icon, ViewGestures.Keys);
        Equal(ViewGestures.Of(" wheel : zoom ").Words, "wheel : zoom");
        Equal(ViewGestures.Of("drag").Icon, ViewGestures.Drag);
        Equal(ViewGestures.Of(new[] { "drag: turn", " ", "wheel: zoom" }).Count, 2);
        // Each icon is in the icon set with a glyph of its own, and a key has the key binding's icon.
        IconSet icons = IconSet.Parse(Read("data/design/icons.json"));
        Equal(icons.Icons[ViewGestures.Drag], new IconEntry("hand-grab", "d"));
        Equal(icons.Icons[ViewGestures.Wheel], new IconEntry("mouse", "w"));
        Equal(icons.Icons[ViewGestures.Click], new IconEntry("pointer", "c"));
        Equal(ViewGestures.Keys, "bind.key"); Check(icons.Icons.ContainsKey(ViewGestures.Keys), "the key binding's icon is not in the icon set");
        // The row keeps gestures from the first while their words stay under the line's cap; the tooltip's line has all.
        ViewGesture[] shell = ViewGestures.Of(new[] { "drag: turn view", "right drag: turn in 4D", "wheel: zoom", "Ctrl+drag: pan", "click: select", "right click: menu", "J K L: twist", "Shift: inverse" }).ToArray();
        Equal(ViewGestures.Kept(shell), 5);
        Check(ViewGestures.Line(shell.Take(5)).Length <= StatusLine.Cap && ViewGestures.Line(shell.Take(6)).Length > StatusLine.Cap, "the row's cap is not the status line's");
        Equal(ViewGestures.Kept(shell, 4096), 8);
        Equal(ViewGestures.Kept(Array.Empty<ViewGesture>()), 0);
        Equal(ViewGestures.Kept(new[] { new ViewGesture(ViewGestures.Keys, new string('x', StatusLine.Cap + 1)) }), 0);
        Equal(ViewGestures.Kept(shell, 15), 1); Equal(ViewGestures.Kept(shell, 14), 0);
        Refuse(() => ViewGestures.Kept(shell, 7), "cap");
        Equal(ViewGestures.Line(shell.Take(2)), "drag: turn view  ·  right drag: turn in 4D");
        // A zoom is a set and an effective value. Nothing at the opening zoom; one factor where the view draws what
        // was asked; both where the view's limit allows less.
        Equal<string?>(ViewValues.Zoom(1, null), null); Equal<string?>(ViewValues.Zoom(1, 14.2), null); Equal<string?>(ViewValues.Zoom(1.002, 55), null);
        Equal<string?>(ViewValues.Zoom(2, null), "zoom ×2"); Equal<string?>(ViewValues.Zoom(1.21, 55.65), "zoom ×1.21"); Equal<string?>(ViewValues.Zoom(.5, 14.2), "zoom ×0.5");
        Equal<string?>(ViewValues.Zoom(16, 14.222), "zoom ×16 asked, ×14.2 drawn");
        Equal<string?>(ViewValues.Zoom(16, 16), "zoom ×16"); Equal<string?>(ViewValues.Zoom(16, 55.6), "zoom ×16");
        Equal<string?>(ViewValues.Zoom(14.3, 14.222), "zoom ×14.3 asked, ×14.2 drawn");
        Equal<string?>(ViewValues.Zoom(1, .5), "zoom ×1 asked, ×0.5 drawn");
        Equal<string?>(ViewValues.Join("revision 3", null, "zoom ×2"), "revision 3  zoom ×2");
        Equal<string?>(ViewValues.Join(null, " "), null); Equal<string?>(ViewValues.Join("revision 3"), "revision 3");
        // The status line keeps the hovered element, the pick layer and the values; the gestures are not in it.
        Equal(StatusLine.Compose(null, new[] { "picks stickers" }, ViewValues.Join("revision 3", ViewValues.Zoom(16, 14.222))),
            "nothing hovered  ·  picks stickers  ·  revision 3  zoom ×16 asked, ×14.2 drawn");
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        Check(frame.Contains("IReadOnlyList<string> named = pickLayer == null ? Array.Empty<string>() : new[] { pickLayer };", StringComparison.Ordinal) &&
            frame.Contains("Status.Text = FullText.Line(keyNote, fullText, StatusLine.Compose(head, named, status.Values));", StringComparison.Ordinal), "the status line still composes the gestures");
        // The row: the kept gestures, an icon only where the font has its glyph, every gesture on the tooltip, and no row with no gesture.
        Check(frame.Contains("int kept = ViewGestures.Kept(status.Gestures);", StringComparison.Ordinal) && frame.Contains("foreach (ViewGesture gesture in status.Gestures.Take(kept))", StringComparison.Ordinal) &&
            frame.Contains("if (ChromeIcons.Glyph(gesture.Icon) != null) { Label icon = ChromeWidgets.Text(\"\", \"DimLabel\"); ChromeIcons.Apply(icon, gesture.Icon, tokens.Px(\"icon.small\")); chip.AddChild(icon); }", StringComparison.Ordinal) &&
            frame.Contains("Gestures.TooltipText = ViewGestures.Line(status.Gestures);", StringComparison.Ordinal) &&
            frame.Contains("if (Gestures.GetParent() is Control row) row.Visible = kept > 0;", StringComparison.Ordinal), "the gesture row is not built from the kept gestures");
    }
}
