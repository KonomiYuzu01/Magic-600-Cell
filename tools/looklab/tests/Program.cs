using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using LookLab.Core;

internal sealed class SkipException : Exception
{
    public SkipException(string message) : base(message) { }
}

internal sealed class TestFolder : IDisposable
{
    public string Path { get; } = System.IO.Path.Combine(System.IO.Path.GetTempPath(), "looklab-test-" + Guid.NewGuid().ToString("N"));
    public TestFolder() => Directory.CreateDirectory(Path);
    public void Dispose() => Directory.Delete(Path, true);
}

internal static partial class Program
{
    private static string Root = "", Lab = "";
    private static Geometry? geometry;
    private static TurnData? turn;
    private static ParameterSchema? schema;
    private static CommandCatalogue? commands;
    private static Geometry Mesh => geometry ??= new Geometry(Root);
    private static TurnData Turn => turn ??= new TurnData(FileAt("fixtures/w3-turn.json"));
    private static ParameterSchema Schema => schema ??= ParameterSchema.Load(FileAt("data/parameters.json"));
    private static CommandCatalogue Commands => commands ??= CommandCatalogue.Load(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json"));
    private static string FileAt(string path) => System.IO.Path.Combine(Lab, path.Replace('/', System.IO.Path.DirectorySeparatorChar));
    private static bool d02StatusCommandLabels;

    private static string Read(string path)
    {
        string text = File.ReadAllText(FileAt(path));
        return d02StatusCommandLabels && path == "data/design/command-icons.json"
            ? Magic600.Chrome.StatusPatterns.AddCommandLabels(text) : text;
    }

    private static int Main(string[] args)
    {
        // While a change is made, only its own tests: `LookLab.Tests <root> AdrP2,K2Names` runs those whose names begin so.
        if (args.Length is < 1 or > 2) { Console.Error.WriteLine("LookLab.Tests: expected repository root, and beginnings of test names"); return 2; }
        Root = System.IO.Path.GetFullPath(args[0]); Lab = System.IO.Path.Combine(Root, "tools/looklab");
        var tests = new List<(string Name, Action Run)>
        {
            ("HarnessIsolationAndRefusals", LL5HarnessTests),
            ("LL5CvdPreviewCoefficientsAgainstCore", LL5CvdReference),
            ("LL5DrawingFragmentProbeAndWrongMatrixBinding", LL5ShaderProbe),
            ("LL5PaletteValuesCallerMarksAndGamutReasons", LL5PalettePresentation),
            ("LL5CostTableNullMeasuredSourceAndMappings", LL5CostPresentation),
            ("OfflineBuildContract", BuildContract),
            ("ManifestMissingFileEntryAndMismatch", ManifestFailures),
            ("NpyDtypeShapeAndOrderRefusals", NpyRefusals),
            ("SbReferenceAll2700Samples", SbReference),
            ("VerifiedUploadInputsReproduce2700Projections", UploadInputs),
            ("LookStateValidatedSetterAndTransactionalLoad", LookStateValidation),
            ("PresetPrivatePathBoundaryAndFirstSave", PresetPathBoundary),
            ("DrawingShaderBodiesAndBindingPacking", ShaderAdapter),
            ("DrawingShaderAdapterRefusals", ShaderAdapterRefusals),
            ("LL3SeededCandidatesAndReplay", LL3Candidates),
            ("LL3SwipeRecordsAndPromotion", LL3SwipeRecords),
            ("LL3CompareSharedCameraAndClock", LL3Compare),
            ("LL3CaptureBoundsEncodingAndGalleryCopy", LL3CaptureRules),
            ("LL3CaptureValidationAndGalleryScanner", LL3PythonChecks),
            ("FixtureProvenanceAndTurnDigest", FixtureProvenance),
            ("StickerAnchorsAreaCentroidAndPin", StickerAnchorRule),
            ("SbFixtureRequiredInputAndPortableOutput", SbFixturePortable),
            ("ProjectionKindsAndCameraOrder", ProjectionKinds),
            ("FullCellAdjacencyAndVertexIncidence", CellIncidence),
            ("RingsExactCoverClosedChainsAndPinnedGraph", RingFixture),
            ("RingColouring4Through8Deterministic", RingColouring),
            ("RingColouringTasteJsOracle", RingColouringJs),
            ("SlotToCellFullBoundary", SlotCells),
            ("TurnSnapshotsGeneratorAndInverse", TurnSnapshots),
            ("TurnSyntheticThreeCycleInverseAndDigest", TurnCycle),
            ("TurnClockBeforeAndAtDAnd2D", TurnBoundaries),
            ("TurnClockFractionalDurationPhaseAndBoundary", TurnFractionalBoundary),
            ("TurnClockMidpointAndStaleBindingRefusal", TurnMidpoint),
            ("ParameterSchemaAllKindsAndTasteRanges", ParameterContract),
            ("ParameterSchemaRefusals", ParameterRefusals),
            ("DefaultPresetCanonicalBytes", DefaultRoundTrip),
            ("GeneratedPresetCanonicalBytes", GeneratedRoundTrips),
            ("PresetStrictLoadRefusals", PresetRefusals),
            ("PresetCultureInvariantDeAndFr", PresetCultures),
            ("PresetExplicitMigrationHook", PresetMigration),
            ("PresetParseUsesMigratedText", PresetParseMigration),
            ("PresetVersionGateBeforeChangedKeys", PresetVersionGate),
            ("TasteImportOnePopulatedFiveNull", ImportNulls),
            ("TasteImportMalformedAndVersionRefusals", ImportRefusals),
            ("TasteImportSmallerSetAndInvalidExportLeaveOtherFiles", ImportReplacement),
            ("ColourRoundTripsAndGamutMapping", ColourConversions),
            ("PaletteClassPairsSameRingAndThresholdInputs", PaletteGraph),
            ("PaletteGamutFailureIsStructuredAndFailsCheck", PaletteGamutFailure),
            ("PaletteGamutFailureTasteJsOracle", PaletteGamutFailureJs),
            ("ColourAndPaletteTasteJsOracle", ColourJs),
            ("EasingEndpointsMonotonicityAndTurnClamp", EaseTests),
            ("EasingTasteJsOracle", EaseJs),
            ("LayoutDefaultsCoverEveryCommandContext", LayoutDefaults),
            ("A5ViewStateRoundTripAndRefusals", A5ViewStateRoundTripAndRefusals),
            ("A5KeptLookFollowsTheDefaultOnDisk", A5KeptLookFollowsTheDefaultOnDisk),
            ("A5DataWatchReportsAddedChangedAndRemoved", A5DataWatchReportsAddedChangedAndRemoved),
            ("A5OpeningLookAppliesInRangeValuesOnly", A5OpeningLookAppliesInRangeValuesOnly),
            ("A5LocalShapeCentresTheFocusCells", A5LocalShapeCentresTheFocusCells),
            ("A5TokensEveryThemeAssignsEveryRoleAndPassesContrast", A5TokensEveryThemeAssignsEveryRoleAndPassesContrast),
            ("A5TokensDensityFromOneUnitAndDisplayScale", A5TokensDensityFromOneUnitAndDisplayScale),
            ("A5TokensKnobsMoveSeedsInsideTheirRanges", A5TokensKnobsMoveSeedsInsideTheirRanges),
            ("A5TokensOverridesFlagNonStandardStateColours", A5TokensOverridesFlagNonStandardStateColours),
            ("D01ColourMarkTracksStateAndEncodingOverrides", D01ColourMarkTracksStateAndEncodingOverrides),
            ("D01ContextMenusUseRegisteredRowsInOrder", D01ContextMenusUseRegisteredRowsInOrder),
            ("D01ExploreOnlyAddsCommitRefusals", D01ExploreOnlyAddsCommitRefusals),
            ("D01ExploreArgumentsSetOrToggle", D01ExploreArgumentsSetOrToggle),
            ("A5TokensFileRefusals", A5TokensFileRefusals),
            ("A5AppearanceResolvesStoresAndRefuses", A5AppearanceResolvesStoresAndRefuses),
            ("A5IconSetNamesSignsAndLabels", A5IconSetNamesSignsAndLabels),
            ("A5CommandsRegistryKeymapAndPalette", A5CommandsRegistryKeymapAndPalette),
            ("A5SessionPreviewAndTwoHistories", A5SessionPreviewAndTwoHistories),
            ("A5InspectorFieldsAndFeedbackIndex", A5InspectorFieldsAndFeedbackIndex),
            ("A5ScriptsEntriesKeysAndSlots", A5ScriptsEntriesKeysAndSlots),
            ("A5EditorServiceDiagnosesFixesAndRegions", A5EditorServiceDiagnosesFixesAndRegions),
            ("A5EditorQueueResultsAndKeyRules", A5EditorQueueResultsAndKeyRules),
            ("A5EditorPackagesMountsSlotsAndConsole", A5EditorPackagesMountsSlotsAndConsole),
            ("A5GalleryMotionTableAndCharacters", A5GalleryMotionTableAndCharacters),
            ("A5GalleryPalettesIconsAndTokenLint", A5GalleryPalettesIconsAndTokenLint),
            ("A5GalleryFocusLayersAndVirtualRows", A5GalleryFocusLayersAndVirtualRows),
            ("A5SolvingStripFactsAndInvalidTuple", A5SolvingStripFactsAndInvalidTuple),
            ("A5SolvingRailOrderMarksAndJump", A5SolvingRailOrderMarksAndJump),
            ("A5SolvingDraftLineGoalAndRoute", A5SolvingDraftLineGoalAndRoute),
            ("A5SolvingKeyMapHeldPinnedAndNamed", A5SolvingKeyMapHeldPinnedAndNamed),
            ("D01KeySetsSayEveryChangedKey", D01KeySetsSayEveryChangedKey),
            ("D01RadialHeldReleaseRunsThePointedEntry", D01RadialHeldReleaseRunsThePointedEntry),
            ("D01FreeViewsNameTheirSource", D01FreeViewsNameTheirSource),
            ("D01RailLocksNameTheirKinds", D01RailLocksNameTheirKinds),
            ("D01FrameHasTwoLayers", D01FrameHasTwoLayers),
            ("A5CommitBarInlineParameters", A5CommitBarInlineParameters),
            ("A5ScreenChecksKeyboardAndWords", A5ScreenChecksKeyboardAndWords),
            ("A5HistoryBranchesInFull", A5HistoryBranchesInFull),
            ("A5PaletteReadoutsAndPanelStates", A5PaletteReadoutsAndPanelStates),
            ("A5InspectorLadderAndPreviewRange", A5InspectorLadderAndPreviewRange),
            ("A6DraftFailedCheckStopsAtThePreview", A6DraftFailedCheckStopsAtThePreview),
            ("A6TypedLineNeverCommits", A6TypedLineNeverCommits),
            ("A6PrefixRecheckedAsItsOwnPreview", A6PrefixRecheckedAsItsOwnPreview),
            ("A6HeadMoveMakesAReadyPreviewStale", A6HeadMoveMakesAReadyPreviewStale),
            ("A6EditedStatementGetsItsOwnWitness", A6EditedStatementGetsItsOwnWitness),
            ("A6BranchConfirmOnlyForTheOpenQuestion", A6BranchConfirmOnlyForTheOpenQuestion),
            ("A6OnlyEvaluatedEffectsSayUntouched", A6OnlyEvaluatedEffectsSayUntouched),
            ("A6NextAcrossOrbitsCarriesEachDraft", A6NextAcrossOrbitsCarriesEachDraft),
            ("A6ReplayAndSidesResolveThroughTheRegistry", A6ReplayAndSidesResolveThroughTheRegistry),
            ("A6GalleryPaneStatesAreTheDocks", A6GalleryPaneStatesAreTheDocks),
            ("A6ScriptFramesByAuthorClass", A6ScriptFramesByAuthorClass),
            ("A6AnchorsFollowTheViewsProjection", A6AnchorsFollowTheViewsProjection),
            ("A6LibraryInSolve", A6LibraryInSolve),
            ("A6NumericGesturesStayOnTheGrid", A6NumericGesturesStayOnTheGrid),
            ("A6NonexistentAddressesAreNoWitness", A6NonexistentAddressesAreNoWitness),
            ("A6OneWitnessOneCollateral", A6OneWitnessOneCollateral),
            ("A6EmptyLibrarySelectionPreviewsNothing", A6EmptyLibrarySelectionPreviewsNothing),
            ("A6SurfaceActionsResolveThroughTheRegistry", A6SurfaceActionsResolveThroughTheRegistry),
            ("A6SignatureHas35SlotsInRailOrder", A6SignatureHas35SlotsInRailOrder),
            ("A6TemplateBindsItsRoles", A6TemplateBindsItsRoles),
            ("A5FrameLockedPairRefusesHidingAMainView", A5FrameLockedPairRefusesHidingAMainView),
            ("A5FrameStoredArrangementRoundTripAndWorkspaces", A5FrameStoredArrangementRoundTripAndWorkspaces),
            ("LayoutValidationRefusals", LayoutRefusals),
            ("LL6PairedLayoutRulesAndStageRouting", PairedLayoutRefusals),
            ("LL6ArrangementSingleSplitAndInset", LL6Arrangement),
            ("LL6ShaderProjectionAndMovingRestAnchors", LL6ProjectionAndRestAnchors),
            ("LL6FocusNearPlaneAndDenominatorRegressions", LL6FocusRegressions),
            ("LL6SeededFocusSweepAndEmptyTransitions", LL6FocusSweep),
            ("LL6SeededCrossingsOfEveryGuard", LL6GuardContinuity),
            ("LL6FollowerCapsConvergenceAndBadDt", LL6Follower),
            ("LL7HopfFactsCoversPathPhasesScrewsAndBead", LL7HopfFacts),
            ("LL7HopfFixtureAgreesWithKeptScript", LL7HopfFixture),
            ("LL7ChartsOrthonormalPositiveAndOneBead", LL7Charts),
            ("LL7OrientationEveryCellAndLayout", LL7Orientation),
            ("LL7SeparationUnshrunkRingsAndSheet", LL7Separation),
            ("LL7FitCornersAllAnchorsAndSeededRotations", LL7Fit),
            ("LL7TurnTargetsFullW3AndInconsistentTable", LL7TurnTargets),
            ("LL7BlendHandoffRetainedInputResidualBounds", LL7BlendHandoff),
            ("LL7ProjectOverloadLegacyIdentityAndLayouts", LL7ProjectOverload),
            ("LL7CellLayoutRowsMatchPlacement", LL7CellLayout),
            ("LL7LayoutFramingAndLegacyIdentity", LL7LayoutFraming),
            ("LL7DragSignsCameraOrderAndOrthonormalSpin", LL7Drag),
            ("LL7SharedColouringEquitableClassesAndReports", LL7Colouring),
            ("LL7G1PresetsCanonicalAndOnlyStatedChanges", LL7G1Presets),
            ("LL7StereographicCapHidesPoleAndFitsFrame", LL7StereographicCap),
            ("LL8CommittedShot", LL8Committed),
            ("LL8TrackCameraTurnsAndBindings", LL8Track),
            ("LL8TrackDigestRepeatableAndSensitive", LL8Digest),
            ("LL8ShotParseRules", LL8ParseRules),
            ("LL8IntegerFramesNearBoundary", LL8IntegerFrames),
            ("LL8HeroMustShowTurnInEveryLook", LL8Spots),
            ("LL8ManifestAndStrictContext", LL8ManifestContext),
            ("LL8ReadmeFormatsAndCommand", LL8Readme),
            ("DraftCoreFlowsAndLayoutReports", FlowDefaults),
            ("FlowFormatUnknownCommandAndUnreachableRefusals", FlowRefusals),
            ("FlowHandComputedTravelAndShannonTime", FlowTiny),
            ("LL4KnownFlowReportsMatchEveryCoreNumber", LL4KnownFlowReports),
            ("LL4UnreachableTailClearsReportAndStep", LL4RefusalAndReset),
            ("LL4ReportJsonExactNumbersAndPrivateWrites", LL4ReportJsonAndPrivateWrites),
            ("LL4HeadlessHarnessResultsAndFaultRequirements", LL4HeadlessHarness),
            ("CostAllNullAndMeasuredSource", CostDefaults),
            ("CostValidationRefusals", CostRefusals),
            ("ThemeSetAllStructureMatchesAndDiffers", ThemeSets),
            ("ThemeSetFieldOfViewIsStructure", ThemeFieldOfView),
            ("ReadmeFormatsParametersAndPrivacy", ReadmeContract),
            ("D02RolesExistInBothThemes", D02RolesExistInBothThemes),
            ("D02MotionRowsStaticUnderReducedMotion", D02MotionRowsStaticUnderReducedMotion),
            ("D01MotionUsesMatchTable", D01MotionUsesMatchTable),
            ("D01MotionQueueKeepsEventsAndSpeedsUp", D01MotionQueueKeepsEventsAndSpeedsUp),
            ("K2P4HeadKeysDependOnThePlace", K2P4HeadKeysDependOnThePlace),
            ("K2P4QueuedKeysKeepTheirOrderAndFacts", K2P4QueuedKeysKeepTheirOrderAndFacts),
            ("K2P4PreviewKeysWaitBehindAQueuedCommit", K2P4PreviewKeysWaitBehindAQueuedCommit),
            ("K2P4ExploreRefusesTheCommitKeyOfEachPlace", K2P4ExploreRefusesTheCommitKeyOfEachPlace),
            ("D01MotionViewRetargetsFromTheDrawnValue", D01MotionViewRetargetsFromTheDrawnValue),
            ("D01MotionAppearanceKeepsTheSwitches", D01MotionAppearanceKeepsTheSwitches),
            ("D01MotionDragValuesAndRelease", D01MotionDragValuesAndRelease),
            ("D02DraftRowsAbsentFromTable", D02DraftRowsWithStatusRequests),
            ("D02WordsMatchRecord", D02WordsMatchRecord),
            ("D02SlotLateResultIgnored", D02SlotLateResultIgnored),
            ("D02SlotCancelLatestRestores", D02SlotCancelLatestRestores),
            ("D02SlotCancelOlderChangesNothing", D02SlotCancelOlderChangesNothing),
            ("D02SlotCompletedWithoutCoverageIsError", D02SlotCompletedWithoutCoverageIsError),
            ("D02SlotWordsCoverSevenStates", D02SlotWordsCoverSevenStates),
            ("D02NumeralKindsStayApart", D02NumeralKindsStayApart),
            ("D02EntryRevertsOnlyUnchanged", D02EntryRevertsOnlyUnchanged),
            ("D02EntryFollowsUndoRedoBranchReopen", D02EntryFollowsUndoRedoBranchReopen),
            ("D02EntryIsChromeOnly", D02EntryIsChromeOnly),
            ("D02UndefinedSwitchesOnLatticeFlagNotPendingN", D02UndefinedSwitchesOnLatticeFlagNotPendingN),
            ("D02MarkOnEveryViewBorder", D02MarkOnEveryViewBorder),
            ("D02PanelsMoveFreely", D02PanelsMoveFreely),
            ("D02TotalNPendingUntilSeamFactsAll", D02TotalNPendingUntilSeamFactsAll),
            ("D02TotalNIncompleteAfterCutOff", D02TotalNIncompleteAfterCutOff),
            ("D02TotalNIsNotSumOfCaps", D02TotalNIsNotSumOfCaps),
            ("D02BlockedCapReadoutUndefined", D02BlockedCapReadoutUndefined),
            ("D02ErrorOverlayTracksFailedSources", D02ErrorOverlayTracksFailedSources),
            ("D02ErrorOverlayUsesBlockedCapRecord", D02ErrorOverlayUsesBlockedCapRecord),
            ("D02ErrorOverlayKeepsResearchLocations", D02ErrorOverlayKeepsResearchLocations),
            ("D02ErrorOverlayIsViewOnly", D02ErrorOverlayIsViewOnly),
            ("D02Above6MaxUndefinedAtZero", D02Above6MaxUndefinedAtZero),
            ("D02TotalsMatchSample", D02TotalsMatchSample),
            ("D02CapClassesExclusiveAndExhaustive", D02CapClassesExclusiveAndExhaustive),
            ("D02PendingRingKeepsItsGeometry", D02PendingRingKeepsItsGeometry),
            ("D02NoNumeralAtBlockedCap", D02NoNumeralAtBlockedCap),
            ("D02UncertainRimRowIsPending", D02UncertainRimRowIsPending),
            ("D02CapMapMatchesRim", D02CapMapMatchesRim),
            ("D02CapLayoutIsRingSheet", D02CapLayoutIsRingSheet),
            ("D02NoDefaultThreshold", D02NoDefaultThreshold),
            ("D02ThresholdCountsBlockedApart", D02ThresholdCountsBlockedApart),
            ("D02ThresholdNeverReorders", D02ThresholdNeverReorders),
            ("D02NoJobBeforeNaming", D02NoJobBeforeNaming),
            ("D02HoverNamesNothing", D02HoverNamesNothing),
            ("D02MeetingCapsAre80", D02MeetingCapsAre80),
            ("D02Q3bTwelveTwists", D02Q3bTwelveTwists),
            ("D02CancelledJobNeverCompletes", D02CancelledJobNeverCompletes),
            ("D02SeatHoldMakesNoUnreleasedTrial", D02SeatHoldMakesNoUnreleasedTrial),
            ("D02C2SmallFixes", D02C2SmallFixes),
            ("D02FocusLayerValidatesWhole", D02FocusLayerValidatesWhole),
            ("D02FocusLayerCountsExact", D02FocusLayerCountsExact),
            ("D02FocusLayerComposes", D02FocusLayerComposes),
            ("D02FocusLayerPreviewBeforeApply", D02FocusLayerPreviewBeforeApply),
            ("D02FocusLayerKindsApart", D02FocusLayerKindsApart),
            ("D02FocusLayerPresetsSaveLoad", D02FocusLayerPresetsSaveLoad),
            ("D02WordLengthIsExpanded", D02WordLengthIsExpanded),
            ("D02PlaybackStepsByPartThenTwist", D02PlaybackStepsByPartThenTwist),
            ("D02OffLatticeWordSignatureUndefined", D02OffLatticeWordSignatureUndefined),
            ("D02CrossingSentenceNeedsReachability", D02CrossingSentenceNeedsReachability),
            ("D02LogTabShowsRailResidualLevels", D02LogTabShowsRailResidualLevels),
            ("D02WordPanelCrossingNeedsReachabilityEvidence", D02WordPanelCrossingNeedsReachabilityEvidence),
            ("D02NuBandAlignsWith35Cells", D02NuBandAlignsWith35Cells),
            ("D02C5ValuesAreDialsNotBars", D02C5ValuesAreDialsNotBars),
            ("D02NuBandUndefinedOffLattice", D02NuBandUndefinedOffLattice),
            ("D02CorrectionsAre36InIdOrder", D02CorrectionsAre36InIdOrder),
            ("D02CorrectionSetCheckMatchesSample", D02CorrectionSetCheckMatchesSample),
            ("D02CorrectionMultiplicityLimits", D02CorrectionMultiplicityLimits),
            ("D02CoversUndefinedIsListed", D02CoversUndefinedIsListed),
            ("D02CoversTableHas80RowsBothDirections", D02CoversTableHas80RowsBothDirections),
            ("D02HoverInCoversMarksNoCapMapCell", D02HoverInCoversMarksNoCapMapCell),
            ("D02FocusLayerCountsMatchSample", D02FocusLayerCountsMatchSample),
            ("D02RepairOrderEqualsSample", D02RepairOrderEqualsSample),
            ("D02RepairModelHasNoSortMember", D02RepairModelHasNoSortMember),
            ("D02RepairNoFocusOnOpen", D02RepairNoFocusOnOpen),
            ("D02RepairDigitsOnlyInContext", D02RepairDigitsOnlyInContext),
            ("D02RepairEmptyNamesCapRevisionAndCoverage", D02RepairEmptyNamesCapRevisionAndCoverage),
            ("D02RepairCutOffIsNotEmpty", D02RepairCutOffIsNotEmpty),
            ("D02RepairTwoTwistRowHasTwoSteps", D02RepairTwoTwistRowHasTwoSteps),
            ("D02StageOnlyFromPick", D02StageOnlyFromPick),
            ("D02SealedSpanRemovedWhole", D02SealedSpanRemovedWhole),
            ("D02TypedTwistsAreOrdinaryWord", D02TypedTwistsAreOrdinaryWord),
            ("D02ResearchOriginRefusedInSolvingSession", D02ResearchOriginRefusedInSolvingSession),
            ("D02BoundaryCountZeroOverScriptedSession", D02BoundaryCountZeroOverScriptedSession),
            ("D02SolveRefusesResearchReference", D02SolveRefusesResearchReference),
            ("D02PreviewFollowsOnlyTheStagedWord", D02PreviewFollowsOnlyTheStagedWord),
            ("D02PreviewScrubCancelAndCommitRefusals", D02PreviewScrubCancelAndCommitRefusals),
            ("D02PreviewComparisonUsesFourPanes", D02PreviewComparisonUsesFourPanes),
            ("D02A1RepairCommitsAsOneTransaction", D02A1RepairCommitsAsOneTransaction),
            ("D02A1WitnessComesFromThePickedTuple", D02A1WitnessComesFromThePickedTuple),
            ("D02A1SecondPickReplacesThePendingRepair", D02A1SecondPickReplacesThePendingRepair),
            ("D02A1ProtectionConflictDisablesCommit", D02A1ProtectionConflictDisablesCommit),
            ("D02A1UnreadMovedSetFailsClosed", D02A1UnreadMovedSetFailsClosed),
            ("D02A1RepairResultAnswersTheRequest", D02A1RepairResultAnswersTheRequest),
            ("D02PaneLayoutIsBoundingBox", D02PaneLayoutIsBoundingBox),
            ("D02PanesNeverOverlap", D02PanesNeverOverlap),
            ("D02FifthPaneRefused", D02FifthPaneRefused),
            ("D02HitResolvesItsView", D02HitResolvesItsView),
            ("D02GroundCutsBothOpenings", D02GroundCutsBothOpenings),
            ("D02PortErrorLogShowsEachFailureOnce", D02PortErrorLogShowsEachFailureOnce),
            ("D02PortCaughtListenerReachesTheLog", D02PortCaughtListenerReachesTheLog),
            ("D02PortPlacesMapPositionsAsLookLab", D02PortPlacesMapPositionsAsLookLab),
            ("D02PortPlacesFollowTheCoresProjection", D02PortPlacesFollowTheCoresProjection),
            ("D02PortPlacesFocusAsTheCore", D02PortPlacesFocusAsTheCore),
            ("D02GripFrameCyclesOrdersAndKeys", D02GripFrameCyclesOrdersAndKeys),
            ("D02GripRowsCarryTheExistingCommand", D02GripRowsCarryTheExistingCommand),
            ("D02GripPointsFollowTheCoreClip", D02GripPointsFollowTheCoreClip),
            ("D02GripKeycapsShareTheMarks", D02GripKeycapsShareTheMarks),
            ("D02LocalHideDropsAndRestoresLocalPane", D02LocalHideDropsAndRestoresLocalPane),
            ("D02PortLayoutTrackerNamesAndRestoresSteps", D02PortLayoutTrackerNamesAndRestoresSteps),
            ("D02PortAppearanceRestoresInPlace", D02PortAppearanceRestoresInPlace),
            ("D02PortViewFieldsKeepEachViewAndWriteTheScope", D02PortViewFieldsKeepEachViewAndWriteTheScope),
            ("D02PortViewLinkMarksEachState", D02PortViewLinkMarksEachState),
            ("D02PortDocumentsSessionTab", D02PortDocumentsSessionTab),
            ("D02PortDocumentsDirtyAndSave", D02PortDocumentsDirtyAndSave),
            ("D02PortDocumentsLampAndStaleProblems", D02PortDocumentsLampAndStaleProblems),
            ("D02PortDocumentsVerifiedLogUsesRail", D02PortDocumentsVerifiedLogUsesRail),
            ("D02PortDocumentsOverflowAndSearch", D02PortDocumentsOverflowAndSearch),
            ("D02PortDocumentsInventoryKeepsBothVersions", D02PortDocumentsInventoryKeepsBothVersions),
            ("D02PortDocumentsCommands", D02PortDocumentsCommands),
            ("D02PortSessionTimerAccumulates", D02PortSessionTimerAccumulates),
            ("D02PortSessionCellShowsFacts", D02PortSessionCellShowsFacts),
            ("D02PortPracticeMarkFollowsEachView", D02PortPracticeMarkFollowsEachView),
            ("D02PortCompletionLogChecksEveryLabel", D02PortCompletionLogChecksEveryLabel),
            ("D02PortSignatureFromEffectsMatchesWord", D02PortSignatureFromEffectsMatchesWord),
            ("D02PortSignatureMountedInPreviewAndHistory", D02PortSignatureMountedInPreviewAndHistory),
            ("D02PortSetupDeclaration", D02PortSetupDeclaration),
            ("D02PortSetupRefusals", D02PortSetupRefusals),
            ("D02PortSetupCoverageAndOrder", D02PortSetupCoverageAndOrder),
            ("D02PortSetupFill", D02PortSetupFill),
            ("D02PortSetupStale", D02PortSetupStale),
            ("D02PortSetupMounted", D02PortSetupMounted),
            ("D02HelpResolvesGlossaryAndCommands", D02HelpResolvesGlossaryAndCommands),
            ("D02HelpDrawsTheUnit600Cell", D02HelpDrawsTheUnit600Cell),
            ("D02HelpFigureMapUsesKnownTermsAndKinds", D02HelpFigureMapUsesKnownTermsAndKinds),
            ("D02HelpCardAndLearnFitTheirBudgets", D02HelpCardAndLearnFitTheirBudgets),
            ("D02HelpUsesNearestTopicUnderCursor", D02HelpUsesNearestTopicUnderCursor),
            ("D01PinnedCardsCapAndUnpin", D01PinnedCardsCapAndUnpin),
            ("D01PinnedCardsReferenceRows", D01PinnedCardsReferenceRows),
            ("D01PinnedCardsInPlaceControls", D01PinnedCardsInPlaceControls),
            ("D01PinnedCardsStoreAndRestore", D01PinnedCardsStoreAndRestore),
            ("D02HeldSeatShowsTwelveTwistsWithOrders", D02HeldSeatShowsTwelveTwistsWithOrders),
            ("D02NoDuplicateChordAmongD02Bindings", D02NoDuplicateChordAmongD02Bindings),
            ("D02GlobalNamesItsChain", D02GlobalNamesItsChain),
            ("D02ExposedFacesUnavailableOnBorderAndTier1", D02ExposedFacesUnavailableOnBorderAndTier1),
            ("D02CapPromptListsCapsInIdOrder", D02CapPromptListsCapsInIdOrder),
            ("D02CapPromptEnterNamesTheChosenCap", D02CapPromptEnterNamesTheChosenCap),
            ("D02CapMapClickSaysWhy", D02CapMapClickSaysWhy),
            ("D02LocalCapDrawsTheLowestCapUntilOneIsNamed", D02LocalCapDrawsTheLowestCapUntilOneIsNamed),
            ("D02SliceNamesTwistOnReleaseOnly", D02SliceNamesTwistOnReleaseOnly),
            ("D02ChosenSliceAndRepairStatus", D02ChosenSliceAndRepairStatus),
            ("D02CutCellsUnavailableOnSlice", D02CutCellsUnavailableOnSlice),
            ("D02RawSubmitsUnitShrinks", D02RawSubmitsUnitShrinks),
            ("D02RingSheetFitsAtOpening", D02RingSheetFitsAtOpening),
            ("D02PieceFieldsUseMasksAndSavedSets", D02PieceFieldsUseMasksAndSavedSets),
            ("D02BlockedCapHasNoGhost", D02BlockedCapHasNoGhost),
            ("D02SplitCopiesShareRotationScaleShell", D02SplitCopiesShareRotationScaleShell),
            ("D02RawCaptionAlwaysShown", D02RawCaptionAlwaysShown),
            ("D02AntipodeNeverSaysMirrored", D02AntipodeNeverSaysMirrored),
            ("D02AntipodeSharesClipAndHandedness", D02AntipodeSharesClipAndHandedness),
            ("D02VerdictWordsExact", D02VerdictWordsExact),
            ("D02NotApplicableCountsAsNoCheck", D02NotApplicableCountsAsNoCheck),
            ("D02CutOffIsNeverAVerdict", D02CutOffIsNeverAVerdict),
            ("D02PinnedInputNeverStaleOnCommit", D02PinnedInputNeverStaleOnCommit),
            ("D02RenameChangesNoDigest", D02RenameChangesNoDigest),
            ("D02EveryResearchControlInvokesARow", D02EveryResearchControlInvokesARow),
            ("D02RunNeedsDeclaredBudget", D02RunNeedsDeclaredBudget),
            ("D02RunAtBudgetIsCutOffNotVerdict", D02RunAtBudgetIsCutOffNotVerdict),
            ("D02SeedOutsidePoolRefused", D02SeedOutsidePoolRefused),
            ("D02HistoryShowsNoResearchRuns", D02HistoryShowsNoResearchRuns),
            ("D02Cr17ControlsUnavailableWithReason", D02Cr17ControlsUnavailableWithReason),
            ("D02NullVerdictIsNeverAPass", D02NullVerdictIsNeverAPass),
            ("D02RunLineIsTheClaimsLine", D02RunLineIsTheClaimsLine),
            ("D02CancelledRunIsNeverAVerdict", D02CancelledRunIsNeverAVerdict),
            ("D02DependenciesWordForWord", D02DependenciesWordForWord),
            ("D02SaveOnTheSampleSavesNothing", D02SaveOnTheSampleSavesNothing),
            ("D02LocalPlanDrawsCellZeroOnTheBasePuzzle", D02LocalPlanDrawsCellZeroOnTheBasePuzzle),
            ("D02LocalPlanKeepsTheJumbleRule", D02LocalPlanKeepsTheJumbleRule),
            ("D02TintModesExclusive", D02TintModesExclusive),
            ("D02ContactColouringIsProper", D02ContactColouringIsProper),
            ("D02FourClassesAtWj300AndDeepExports", D02FourClassesAtWj300AndDeepExports),
            ("D02OneClassAtIa40", D02OneClassAtIa40),
            ("D02FourStateSessionAgainstRecords", D02FourStateSessionAgainstRecords),
            ("D02LegendRowKeepsItsHeight", D02LegendRowKeepsItsHeight),
            ("D02TintLegendNeverBlankWhileOn", D02TintLegendNeverBlankWhileOn),
            ("D02SweepHeadsBindAndTint", D02SweepHeadsBindAndTint),
            ("D02ClassStickyAcrossCommitUndoRedoBranchReopen", D02ClassStickyAcrossCommitUndoRedoBranchReopen),
            ("D02OverflowNeverReusesAcrossContact", D02OverflowNeverReusesAcrossContact),
            ("D02OffLatticeFromFlagNotHeights", D02OffLatticeFromFlagNotHeights),
            ("D02StraddlerLayerOnlyAtBlockedCap", D02StraddlerLayerOnlyAtBlockedCap),
            ("D02OverlayStepMovingSetReplacesTheTrace", D02OverlayStepMovingSetReplacesTheTrace),
            ("D02OverlayBlockedCapKeepsStraddlersAndCountsPoints", D02OverlayBlockedCapKeepsStraddlersAndCountsPoints),
            ("D02AdmissibleCutKeepsTintAndFocus", D02AdmissibleCutKeepsTintAndFocus),
            ("D02PreviewCollateralBreaksThroughHide", D02PreviewCollateralBreaksThroughHide),
            ("D02MissingRepairStepShowsUnavailable", D02MissingRepairStepShowsUnavailable),
            ("D02HoveredBlockedCapKeepsItsStraddlers", D02HoveredBlockedCapKeepsItsStraddlers),
            ("D02FocusModesAreIndependent", D02FocusModesAreIndependent),
            ("D02ApplyingExpressionDimsFocusedPane", D02ApplyingExpressionDimsFocusedPane),
            ("D02FoldingRepairClearsFocusAndScrub", D02FoldingRepairClearsFocusAndScrub),
            ("D02ShownDocksRevealAndFocus", D02ShownDocksRevealAndFocus),
            ("D02ClassMemoryRestoresOnBinding", D02ClassMemoryRestoresOnBinding),
            ("D02PieceInspectorShowsStableDomainId", D02PieceInspectorShowsStableDomainId),
            ("D02FiltersFollowBindings", D02FiltersFollowBindings),
            ("D02GlobalKeepsClearedThresholdField", D02GlobalKeepsClearedThresholdField),
            ("D02CoversUndefinedHasDirection", D02CoversUndefinedHasDirection),
            ("D02UnboundOffLatticeNuShowsUndefined", D02UnboundOffLatticeNuShowsUndefined),
            ("D02NuRebindClearsCheck", D02NuRebindClearsCheck),
            ("D02FailedRunShowsRecordedDetails", D02FailedRunShowsRecordedDetails),
            ("D02ResearchCopyTransfersShownRow", D02ResearchCopyTransfersShownRow),
            ("D02UnavailableSectionsAndTwistReadouts", D02UnavailableSectionsAndTwistReadouts),
            ("D02RepairRebuildKeepsKeyFocus", D02RepairRebuildKeepsKeyFocus),
            ("D02TrackJTracePreservesTintAndFocus", D02TrackJTracePreservesTintAndFocus),
            ("D02ObsoleteOverlayTestsAreRemoved", D02ObsoleteOverlayTestsAreRemoved),
            ("D02DockRebuildKeepsPanelFocus", D02DockRebuildKeepsPanelFocus),
            ("D02NamingCapClearsRepairOverlay", D02NamingCapClearsRepairOverlay),
            ("D02DrawnPreviewKeepsMainViewOpenings", D02DrawnPreviewKeepsMainViewOpenings),
            ("D02SliceDumpKeepsHeldAngle", D02SliceDumpKeepsHeldAngle),
            ("D02StatusScriptScrubsWithUserEvent", D02StatusScriptScrubsWithUserEvent),
            ("D02CorrectionRowsRevealWithoutTakingFocus", D02CorrectionRowsRevealWithoutTakingFocus),
            ("D02StyleRequiresTheBoundRevision", D02StyleRequiresTheBoundRevision),
            ("D02TuningOpensInRightDockOfCurrentLayout", D02TuningOpensInRightDockOfCurrentLayout),
            ("D02KnobChangeTouchesNoState", D02KnobChangeTouchesNoState),
            ("D02SwapIsAnInvolution", D02SwapIsAnInvolution),
            ("D02HeldCompareRestoresOnRelease", D02HeldCompareRestoresOnRelease),
            ("D02BothThemesPassSaveAsShipped", D02BothThemesPassSaveAsShipped),
            ("D02ShippedPresetForksOnEdit", D02ShippedPresetForksOnEdit),
            ("D02SaveFailsOnNonMonotoneHeightRamp", D02SaveFailsOnNonMonotoneHeightRamp),
            ("D02SaveFailsOnCollidingClassesUnderSimulation", D02SaveFailsOnCollidingClassesUnderSimulation),
            ("D02SaveFailsOnContrastRule", D02SaveFailsOnContrastRule),
            ("D02SimulationAndRevealedDock", D02SimulationAndRevealedDock),
            ("D02TuningRevertRestoresExactly", D02TuningRevertRestoresExactly),
            ("D02TuningSelectionEndsKept", D02TuningSelectionEndsKept),
            ("D02TuningRevertRefusedWhileHeld", D02TuningRevertRefusedWhileHeld),
            ("D02TuningRevertTouchesNoState", D02TuningRevertTouchesNoState),
            ("D02TuningDiffRoundTrips", D02TuningDiffRoundTrips),
            ("D02TuningExportPlace", D02TuningExportPlace),
            ("D02TuningRevertRowsWired", D02TuningRevertRowsWired),
            ("D02SceneLookBackgrounds", D02SceneLookBackgrounds),
            ("D02StickerPaletteChoice", D02StickerPaletteChoice),
            ("D02StickerColouring", D02StickerColouring),
            ("D02SceneLookDraftRequests", D02SceneLookDraftRequests),
            ("D02StatusPatterns", D02StatusPatterns),
            ("D02StatusJustMovedAndRoles", D02StatusJustMovedAndRoles),
            ("D02InstrumentPlaceholders", D02InstrumentPlaceholders),
            ("D02FrameFitHeights", D02FrameFitHeights),
            ("D02FrameFitAnnotationArea", D02FrameFitAnnotationArea),
            ("D02FrameFitWired", D02FrameFitWired),
            ("D03HandOpenedSideDock", D03HandOpenedSideDock)
        };
        // ADR-D03 (A0): one registration per track; each track adds its tests in its own D03<track>Tests.cs.
        tests.AddRange(D03ATests());
        tests.AddRange(D03BTests());
        tests.AddRange(D03CTests());
        tests.AddRange(D03DTests());
        tests.AddRange(D03ETests());
        // The acceptance run of 8 December 2026 (A1, A2, A4, A6): the palette's fixes, across tracks A and E.
        tests.AddRange(D03RunFixTests());
        // The acceptance run of 8 December 2026 (A9 to A13, A15): the lock rows, cap map, readouts and sample text.
        tests.AddRange(D03RunFixCTests());
        // The acceptance run of 8 December 2026 (A8, A14): the fixes' own list.
        tests.AddRange(D03RunFixBTests());
        // K2 wiring package P0: R1 to R7 of ADR-D03's acceptance.
        tests.AddRange(K2P0Tests());
        // K2 wiring package P1: the host's receipts and jobs in the window's model.
        tests.AddRange(K2P1Tests());
        // K2 packages C1 and C2: the customisation overlay in the shell.
        tests.AddRange(K2C1Tests());
        tests.AddRange(K2C5Tests());
        tests.AddRange(HandTests());
        tests.AddRange(PartsTests());
        // K2 wiring package P2: the solve's lifecycle in the window.
        tests.AddRange(K2P2Tests());
        // K2 wiring package P3: the session's documents, recorder and views in the window.
        tests.AddRange(K2P3ModelTests());
        tests.AddRange(K2P3Tests());
        tests.AddRange(K2FilesTests());
        tests.AddRange(K2FaultsATests());
        // K2, D-088, D-089 and D-106: what a crash, an unknown end or an undo across a new solve leaves.
        tests.AddRange(K2LeftMixTests());
        // K2, bug round 2: panels, settings and the palette.
        tests.AddRange(K2BugD5Tests());
        // K2 wiring package P7-05: cap cell notation and named repair columns.
        tests.AddRange(K2P7NameTests());
        // K2 wiring package P4: the view, the lost focus, and what the window lets go of.
        tests.AddRange(K2P4ViewTests());
        tests.AddRange(K2P4WindowTests());
        // K2's packages SM-07 and SM-12: the choice of the puzzle, and the table of sound events.
        tests.AddRange(K2SmTests());
        tests.AddRange(K2SoundTests());
        // K2's package SM-02: the one stream of what happened in the open solve.
        tests.AddRange(K2EventsTests());
        // K2 SM-01 and SM-12: the settings of sound and of the small marks, and the file that keeps them.
        tests.AddRange(K2SettingsTests());
        // K2 package V1: the panel of the solver's own views.
        tests.AddRange(K2V1Tests());
        tests.AddRange(K2P5Tests());
        tests.AddRange(K2P4PreviewTests());
        tests.AddRange(K2P4AnswerTests());
        // K2 wiring package P2: keys and pointer as the owner picked them.
        tests.AddRange(K2KeysTests());
        // K2 wiring package P4: the window's readings of the open solve.
        tests.AddRange(K2ReadingsTests());
        // K2 wiring package P7: the cut slice that was let go, until its check.
        tests.AddRange(K2P7SliceTests());
        // K2 wiring package P7: what the window knows of the open jumbled solve.
        tests.AddRange(K2P7LiveTests());
        // K2 wiring package P4: the history of the open solve.
        tests.AddRange(K2HistoryTests());
        tests.AddRange(K2UndoTests());
        // K2 wiring package P4: the macro library of the open solve and the draft.
        tests.AddRange(K2MacroTests());
        // K2 gap package 22b: the tile of a macro, what its row says, its blocks, and a macro from the history.
        tests.AddRange(K2MacroWindowTests());
        // K2: the solver's start shows the surfaces on the live solve, and nothing of a sample.
        tests.AddRange(K2StartTests());
        tests.AddRange(K2InsteadTests());
        // K2: where a piece is now, the buttons beside the selected one, and the working orbit.
        tests.AddRange(K2PieceTests());
        // K2: the owner's answers of 31 December on the solving window.
        tests.AddRange(K2SolvingTests());
        tests.AddRange(K2SignsTests());
        // K2: the places for the live solve's missing parts, which leave the window as it is while nothing is in them.
        tests.AddRange(K2PlacesTests());
        tests.AddRange(K2ResearchTests());
        // K2 gap package 5: the orbit rail of the open solve.
        tests.AddRange(K2RailTests());
        // K2 gap package 8: the strip of the open solve and the ways under its Target.
        tests.AddRange(K2StripTests());
        // K2: what a solver could not see or read in a small window.
        tests.AddRange(K2RoomTests());
        tests.AddRange(K2PanelsTests());
        tests.AddRange(K2NumbersTests());
        tests.AddRange(K2NoticeTests());
        tests.AddRange(K2FrameTests());
        tests.AddRange(A8Tests());
        // K2 gap package 6: one orbit of the open solve, opened on the rail.
        tests.AddRange(K2OrbitPageTests());
        tests.AddRange(K2FindTests());
        // The answers of 31 December 2026 that the program says in words: the filter as a sentence, the record, the two names of a cap.
        tests.AddRange(K2SayTests());
        // K2: a command opens the panel that it needs, and the fields that take plain keys.
        tests.AddRange(K2RevealTests());
        // K2 gap package 7: the draft of the open solve.
        tests.AddRange(K2DraftTests());
        // K2 gap package 10: the live editor in the frame.
        tests.AddRange(K2EditorTests());
        tests.AddRange(K2EditorPanelTests());
        // K2: the inputs of a script are controls, and what was active is active again after a restart.
        tests.AddRange(K2ScriptInputsTests());
        tests.AddRange(K2ScriptsBackTests());
        // K2 gap package 11: mistakes in a script and what it printed have their places.
        tests.AddRange(K2ProblemsTests());
        tests.AddRange(K2RunLeftTests());
        // K2 gap package 17: a checked log comes into the solve.
        tests.AddRange(K2LogImportTests());
        tests.AddRange(K2PracticeTests());
        tests.AddRange(K2ComesAlongTests());
        // K2 gap package 18: the list of the user's solves.
        tests.AddRange(K2SolvesTests());
        tests.AddRange(K2RescueTests());
        // K2 gap package 9a: one of four surfaces in a second window.
        tests.AddRange(K2SurfacesTests());
        tests.AddRange(K2LastTests());
        tests.AddRange(K2ResumeTests());
        tests.AddRange(K2LongActTests());
        // A close and a switch of the solve ask about the same things, and before anything is done.
        tests.AddRange(K2LeavingTests());
        // K2 gap package 8a: the fifth layout, Finish, with the plain map of the orbits.
        tests.AddRange(K2FinishTests());
        // K2 gap package 11w: the window of a solve's record.
        tests.AddRange(K2RecordTests());
        // K2 gap 26w: the solver's own copies of the program's modules, and the editor's line and buttons.
        tests.AddRange(K2ModulesTests());
        // K2 hooks: command row faces, scene value, and unified keyboard-aware motion.
        tests.AddRange(K2HooksTests());
        tests.AddRange(K2UnitTests());
        // K2: the kept time of a solve in the window.
        tests.AddRange(K2TimeTests());
        // K2: a solver's own tool draws on the puzzle itself.
        tests.AddRange(K2MarksTests());
        // K2: a script gets the piece that the solver clicks, one key runs it again, and one press goes to the next unfinished piece.
        tests.AddRange(K2ClickTests());
        // K2: into Jumble and out again, in the window.
        tests.AddRange(K2CrossingTests());
        // K2: look at an earlier state of the solve in the window.
        tests.AddRange(K2PastViewTests());
        // K2 step 5: stages of the solver's own in the solver's own 3D view.
        tests.AddRange(K2OwnStageTests());
        // K2: macros go into a file and come back, the window's half.
        tests.AddRange(K2MacroFilesTests());
        // K2: the live list of repairs in the window (Jumble).
        tests.AddRange(K2RepairListTests());
        // K2 M9 and M11: research typed paths, folder file list, and F1 button help.
        tests.AddRange(K2M9M11Tests());
        // K2 M4: a recording becomes a macro in the window.
        tests.AddRange(K2RecordingTests());
        // k2-jturn: jumbling turns by hand in the live window.
        tests.AddRange(K2JTurnTests());
        // K2: small faults of an ordinary solve, before the solver run.
        tests.AddRange(K2TidyTests());
        tests.AddRange(K2WholeWordsTests());
        // K2 pose tree in the window.
        tests.AddRange(K2PoseTreeTests());
        // K2 (run 1, A-12 and A-13): no key that Local takes does nothing and says nothing.
        tests.AddRange(K2SilentKeysTests());
        tests.AddRange(BarWayBackTests());
        // The keys that wait: each does its one thing once, or the window says why not.
        tests.AddRange(K2WaitingKeysTests());
        // k2-truewords: six small untrue words (A-40 to A-45).
        tests.AddRange(K2TrueWordsTests());
        // K2 tips (A-38, A-39): one placement rule and list instructions in the head.
        tests.AddRange(K2TipsTests());
        // K2 group B (Q9.4): F1 cursor reference, wrong-name suggestions, find/replace, wrapping.
        tests.AddRange(K2LookupTests());
        // k2-small: six small things in the window.
        tests.AddRange(K2SmallTests());
        tests.AddRange(BarBackTests());
        // k2-b-finder: Q3.3 (in-place forms, prerequisites, CallLine round-trip) and Q3.2 (unified finder, Ctrl+K).
        tests.AddRange(K2FinderTests());
        // k2-b-names (Q3.1): short names under icon buttons until used five times, setting, deferral, fallback, and orbit rail words.
        tests.AddRange(K2NamesTests());
        // k2-b-days: Q13.4, B-41, B-42, B-40, B-22.
        tests.AddRange(K2DaysTests());
        // K0 of the ADR round: rooms, seats, parts, floor plans and the plain style.
        tests.AddRange(K2SkeletonTests());
        tests.AddRange(K2ViewSeatsTests());
        tests.AddRange(AdrTests());
        // S1 of the styles: the reader of a style file, its resolver, and plain as data.
        tests.AddRange(K2StyleS1Tests());
        tests.AddRange(K2StyleS2Tests());
        tests.AddRange(K2StyleS3Tests());
        tests.AddRange(K2StyleGB1Tests());
        tests.AddRange(K2StyleS4Tests());
        tests.AddRange(K2StyleS5Tests());
        tests.AddRange(K2StyleS6Tests());
        tests.AddRange(K2StyleS7Tests());
        tests.AddRange(K2StyleG1Tests());
        tests.AddRange(K2StyleS7bTests());
        tests.AddRange(K2StyleG1bTests());
        tests.AddRange(K2StyleG1cTests());
        tests.AddRange(GraphiteBarFailTests());
        // K2 W3: the marks on the pieces that are left when only the colours are restored.
        tests.AddRange(K2LeftTests());
        tests.AddRange(K2CapFactsTests());
        tests.AddRange(PlacesTests());
        tests.AddRange(WindowTests());
        // A list that is added twice runs twice: a join of two lines does that without a word.
        if (tests.GroupBy(t => t.Item1).FirstOrDefault(g => g.Count() > 1) is { } twice) { Console.WriteLine($"FAIL {twice.Key}: added {twice.Count()} times"); return 1; }
        int passed = 0, failed = 0, skipped = 0, all = tests.Count;
        if (args.Length == 2)
        {
            string[] begins = args[1].Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
            string[] empty = begins.Where(one => !tests.Any(t => t.Name.StartsWith(one, StringComparison.Ordinal))).ToArray();
            if (begins.Length == 0 || empty.Length > 0) { Console.Error.WriteLine("LookLab.Tests: no test begins with " + string.Join(", ", empty)); return 2; }
            tests.RemoveAll(t => !begins.Any(one => t.Name.StartsWith(one, StringComparison.Ordinal)));
        }
        var times = new List<(string Name, double Seconds)>();
        foreach (var (name, run) in tests)
        {
            long began = System.Diagnostics.Stopwatch.GetTimestamp();
            try { run(); Console.WriteLine("PASS " + name); passed++; }
            catch (SkipException ex) { Console.WriteLine("SKIP " + name + ": " + ex.Message); skipped++; }
            catch (Exception ex) { Console.WriteLine("FAIL " + name + ": " + ex); failed++; }
            times.Add((name, System.Diagnostics.Stopwatch.GetElapsedTime(began).TotalSeconds));
        }
        Console.WriteLine("Slowest: " + string.Join(", ", times.OrderByDescending(t => t.Seconds).Take(8).Select(t => $"{t.Name} {t.Seconds:F1} s")));
        Console.WriteLine($"LookLab.Tests: {tests.Count} tests{(tests.Count < all ? $" of {all}" : "")}; {passed} passed, {skipped} skipped, {failed} failed");
        return failed == 0 ? 0 : 1;
    }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new Exception(message);
    }
    private static void Equal<T>(T actual, T expected, string message = "values differ") => Check(EqualityComparer<T>.Default.Equals(actual, expected), message + $": {actual} != {expected}");
    private static void Sequence<T>(IEnumerable<T> actual, IEnumerable<T> expected, string message = "sequences differ") => Check(actual.SequenceEqual(expected), message);
    private static void Near(double actual, double expected, double absolute = 1e-12, double relative = 0)
    {
        Check(double.IsFinite(actual) && double.IsFinite(expected) && Math.Abs(actual - expected) <= absolute + relative * Math.Abs(expected), $"{actual:R} != {expected:R}");
    }
    private static void Refuse(Action action, string id)
    {
        try { action(); }
        catch (FormatException ex) { Check(ex.Message.Contains(id, StringComparison.Ordinal), "refusal did not name " + id + ": " + ex.Message); return; }
        throw new Exception("expected refusal naming " + id);
    }

    private static (int Code, string Out, string Error) Run(string executable, IEnumerable<string> args, string input = "", string? workingDirectory = null)
    {
        if (executable == "python") executable = Environment.GetEnvironmentVariable("LOOKLAB_PYTHON") ?? executable;
        var info = new ProcessStartInfo(executable) { WorkingDirectory = workingDirectory ?? Root, UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true };
        foreach (string arg in args) info.ArgumentList.Add(arg);
        foreach (string key in info.Environment.Keys.ToArray())
            if (System.Text.RegularExpressions.Regex.IsMatch(key, "KEY|SECRET|TOKEN", System.Text.RegularExpressions.RegexOptions.IgnoreCase))
                info.Environment.Remove(key);
        using Process process = Process.Start(info) ?? throw new Exception("could not start " + executable);
        Task<string> output = process.StandardOutput.ReadToEndAsync(), error = process.StandardError.ReadToEndAsync();
        process.StandardInput.Write(input); process.StandardInput.Close();
        if (!process.WaitForExit(60000)) { process.Kill(true); throw new Exception(executable + " timed out"); }
        return (process.ExitCode, output.GetAwaiter().GetResult(), error.GetAwaiter().GetResult());
    }

    private static JsonDocument Node(object input)
    {
        (int Code, string Out, string Error) result;
        try { result = Run("node", new[] { FileAt("tests/taste_oracle.mjs"), Root }, JsonSerializer.Serialize(input)); }
        catch (Win32Exception ex) when (ex.NativeErrorCode == 2 || ex.NativeErrorCode == 3) { throw new SkipException("node is not on PATH"); }
        Check(result.Code == 0, "Taste Lab JS oracle failed: " + result.Error + result.Out);
        return JsonDocument.Parse(result.Out);
    }
}
