using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

// LL (k2-round/LL.md): the old laboratory pages LL3 to LL8 go, with their lanes and tests, and what guards the program stays.
// These tests hold the package's "Must never happen" to the sources: the live lab no longer stands on a page, the A5 lane's
// counts are the counts of the source, nothing of a page is left that a lane or a mode could still call, and every test that
// guarded core or the harness is still registered under its new name.
internal static partial class Program
{
    private static IEnumerable<(string, Action)> LabPagesTests()
    {
        foreach (Action test in new Action[] { LabPagesLocalViewLivesInLive, LabPagesPanelKeepsParametersAndStatus, LabPagesA5CountsAreTheSources,
            LabPagesGoneWithTheirModesAndLanes, LabPagesKeptTestsUnderNewNames, LabPagesHarnessNamesTheLanesLeft })
            yield return (test.Method.Name, test);
    }

    private static readonly Regex PageName = new(@"\bLL[3-8]\b|\bLL[3-8][A-Z.]|\bll[3-8][-_]|lane_ll", RegexOptions.CultureInvariant);

    // The Local view and what app/Live reads of it (LL.1): its own file in app/Live, no layouts, no command table, no colour vision preview.
    private static void LabPagesLocalViewLivesInLive()
    {
        string views = Read("app/Live/LabViews.cs"), app = Read("app/LabApp.cs"), frame = Read("app/Live/LabFrame.cs");
        Check(Regex.IsMatch(views, @"internal sealed class LabViews\b"), "app/Live/LabViews.cs has no class LabViews");
        foreach (string member in new[] { "Local", "LocalStage", "LocalChoice", "LocalChoices", "Shape", "FocusCells" })
            Check(Regex.IsMatch(views, @"public [^\n;=]*\b" + member + @"\b\s*(\{|=>)"), "LabViews lost the member app/Live reads: " + member);
        foreach (string gone in new[] { "LayoutSpec", "CommandCatalogue", "command-table", "data/layouts", "Cvd", "LL5", "LL6" })
            Check(!views.Contains(gone, StringComparison.Ordinal), "LabViews still names " + gone);
        Check(app.Contains("public Live.LabViews Linked { get; }", StringComparison.Ordinal), "LabApp.Linked is not the Local view of app/Live");
        Check(frame.Contains("frame.HostKeys[\"Ctrl+F7\"] = () => { app.Linked.LocalChoice = (app.Linked.LocalChoice + 1) % Math.Max(1, app.Linked.LocalChoices); Describe(); };", StringComparison.Ordinal),
            "Ctrl+F7 no longer steps through the Local shapes");
        Check(!File.Exists(FileAt("app/LL6/LinkedViews.cs")), "the page's LinkedViews.cs is still there");
    }

    // The lab's panel keeps the parameters and the status (LL.2): no mode controls, no greybox, no lab controls, and no frame pane for them.
    private static void LabPagesPanelKeepsParametersAndStatus()
    {
        string app = Read("app/LabApp.cs");
        Check(!PageName.IsMatch(app), "LabApp.cs still names a page");
        foreach (string gone in new[] { "ModeControls", "GreyboxControls", "LabControls", "Greybox", "CvdPreview" })
            Check(!app.Contains(gone, StringComparison.Ordinal), "LabApp.cs still attaches " + gone);
        Check(app.Contains("Panels = new ParameterPanels(State)", StringComparison.Ordinal) && app.Contains("column.AddChild(status);", StringComparison.Ordinal) &&
            app.Contains("View.Status = ", StringComparison.Ordinal), "the lab's panel lost its parameters or its status");
        foreach (string file in new[] { "app/Live/LabFrame.cs", "app/Live/Sweep.cs", "app/Live/LiveSession.cs", "app/Live/K2SightUi.cs", "app/Live/LabInspect.cs" })
        {
            string text = Read(file);
            Check(!Regex.IsMatch(text, "Greybox|greybox\\.", RegexOptions.CultureInvariant), file + " still names the greybox");
            Check(!PageName.IsMatch(text), file + " still names a page");
        }
    }

    // The A5 lane (LL.3): its counts are those of the source, the reload names a file that stays, and each fault has its own place.
    private static void LabPagesA5CountsAreTheSources()
    {
        string lane = Read("lane_a5.py"), session = Read("app/Live/LiveSession.cs");
        var parts = new HashSet<string>(StringComparer.Ordinal);
        foreach (string file in new[] { "app/LabApp.cs", "app/Live/LabFrame.cs" })
            foreach (Match m in Regex.Matches(Read(file), @"ViewParts\[""([a-z.]+)""\] = \(")) parts.Add(m.Groups[1].Value);
        Match line = Regex.Match(lane, @"LOOKLAB_A5_LIVE_PASS reloads=1 refusals=1 restart=kept parts=(\d+) checks=(\d+)""");
        Check(line.Success, "lane_a5.py has no A5 live result");
        Equal(int.Parse(line.Groups[1].Value, System.Globalization.CultureInfo.InvariantCulture), parts.Count, "parts= of lane_a5.py is not the number of kept view parts");
        Check(session.Contains("checks=" + line.Groups[2].Value + "\");", StringComparison.Ordinal), "checks= of lane_a5.py is not the one LiveSession prints");
        Match reload = Regex.Match(session, @"session\.Reload\(new\[\] \{ ""(tools/looklab/data/[^""]+)"" \}\) && !ReferenceEquals");
        Check(reload.Success && File.Exists(Path.Combine(Root, reload.Groups[1].Value)), "the valid reload names no file on disk");
        foreach (string gone in new[] { "data/layouts/", "data/flows/", "data/shots/", "data/cost.json", "presets/g1-" })
            Check(!reload.Groups[1].Value.Contains(gone, StringComparison.Ordinal), "the valid reload names data that goes: " + reload.Groups[1].Value);
        string live = session + Read("app/Live/Sweep.cs");
        foreach (Match fault in Regex.Matches(lane, @"\(""a5-(?:live|sweep)"", ""(a5-[a-z-]+)""\)"))
            Check(Regex.Matches(live, "\"" + Regex.Escape(fault.Groups[1].Value) + "\"").Count >= 1, "a fault of lane_a5.py has no place in the source: " + fault.Groups[1].Value);
    }

    // The pages, their modes and their lanes (LL.4 to LL.6): nothing is left that a lane or a mode could still call.
    private static void LabPagesGoneWithTheirModesAndLanes()
    {
        foreach (string page in new[] { "LL3", "LL4", "LL5", "LL6", "LL7", "LL8" })
        {
            Check(!Directory.Exists(FileAt("app/" + page)), "the page's folder is still there: app/" + page);
            Check(!File.Exists(FileAt("lane_" + page.ToLowerInvariant() + ".py")), "the page's lane is still there: lane_" + page.ToLowerInvariant() + ".py");
        }
        // LookViewport.cs keeps a comment on LL5's controls until LL.12 rewrites the words (piece 3 of LL).
        foreach (string file in Directory.GetFiles(FileAt("app"), "*.cs", SearchOption.AllDirectories).Where(f => !f.Contains(Path.DirectorySeparatorChar + "Chrome" + Path.DirectorySeparatorChar, StringComparison.Ordinal) && Path.GetFileName(f) != "LookViewport.cs"))
            Check(!PageName.IsMatch(File.ReadAllText(file)), "a source of the lab still names a page: " + Path.GetRelativePath(Lab, file));
        string entry = Read("app/Entry.cs");
        foreach (string gone in new[] { "\"stills\"", "\"shot\"", "\"ll8-capture\"" })
            Check(!entry.Contains(gone, StringComparison.Ordinal), "Entry.cs still has the mode " + gone);
        Check(entry.Contains("throw new Exception(\"unknown mode \" + mode)", StringComparison.Ordinal), "a mode that ends up nowhere does not answer unknown mode");
        string check = Read("check.py");
        foreach (string gone in new[] { "--stills", "--shot", "stills_report", "stems", "lane_ll", "G1 preset" })
            Check(!check.Contains(gone, StringComparison.Ordinal), "check.py still has " + gone);
        foreach (string mode in new[] { "--stills", "--shot" })
        {
            var run = Run("python", new[] { "-B", FileAt("check.py"), mode });
            Equal(run.Code, 2, "check.py " + mode + " is not refused as usage");
            Check(run.Error.Contains("looklab usage: check.py [--godot | --godot-gpu | --run]", StringComparison.Ordinal), "check.py's usage still offers a page's lane: " + run.Error);
        }
    }

    // The tests (LL.9, LL.10): the pages' tests are gone, and what guarded core and the harness is registered under its new name.
    private static readonly string[] KeptFromThePages =
    {
        "HarnessIsolationAndRefusals",
        "LocalShaderProjectionAndMovingRestAnchors", "LocalFocusNearPlaneAndDenominatorRegressions", "LocalSeededFocusSweepAndEmptyTransitions",
        "LocalSeededCrossingsOfEveryGuard", "LocalFollowerCapsConvergenceAndBadDt",
        "GlobalHopfFactsCoversPathPhasesScrewsAndBead", "GlobalHopfFixtureAgreesWithKeptScript", "GlobalChartsOrthonormalPositiveAndOneBead",
        "GlobalOrientationEveryCellAndLayout", "GlobalSeparationUnshrunkRingsAndSheet", "GlobalFitCornersAllAnchorsAndSeededRotations",
        "GlobalTurnTargetsFullW3AndInconsistentTable", "GlobalBlendHandoffRetainedInputResidualBounds", "GlobalProjectOverloadLegacyIdentityAndLayouts",
        "GlobalCellLayoutRowsMatchPlacement", "GlobalLayoutFramingAndLegacyIdentity", "GlobalDragSignsCameraOrderAndOrthonormalSpin",
        "GlobalSharedColouringEquitableClassesAndReports", "GlobalStereographicCapHidesPoleAndFitsFrame",
        "LayoutDefaultsCoverEveryCommandContext", "LayoutValidationRefusals",
    };

    private static void LabPagesKeptTestsUnderNewNames()
    {
        foreach (string gone in new[] { "LL3Tests.cs", "LL4FlowTests.cs", "LL5Tests.cs", "LL6Tests.cs", "LL7Tests.cs", "LL8Tests.cs", "ll3_capture_test.py",
            "ll4_harness_test.py", "ll5_harness_test.py", "ll6_harness_test.py", "ll7_harness_test.py", "ll8_harness_test.py" })
            Check(!File.Exists(FileAt("tests/" + gone)), "a page's test file is still there: " + gone);
        foreach (string kept in new[] { "HarnessTests.cs", "LocalShapeTests.cs", "GlobalLayoutTests.cs", "LayoutTests.cs" })
            Check(File.Exists(FileAt("tests/" + kept)), "a kept test file is missing: " + kept);
        string program = Read("tests/Program.cs"), project = Read("tests/LookLab.Tests.csproj");
        foreach (string name in KeptFromThePages)
            Equal(Regex.Matches(program, @"\(""" + name + @""", [A-Za-z]+\),").Count, 1, "a kept test is not registered once: " + name);
        Check(!PageName.IsMatch(program) && !project.Contains("app/LL", StringComparison.Ordinal), "Program.cs or the test project still names a page");
        foreach (string file in Directory.GetFiles(FileAt("tests"), "*.*").Where(f => f.EndsWith(".cs", StringComparison.Ordinal) || f.EndsWith(".py", StringComparison.Ordinal)))
            if (Path.GetFileName(file) != "LabPagesTests.cs") Check(!PageName.IsMatch(File.ReadAllText(file)), "a test still names a page: " + Path.GetFileName(file));
    }

    // The harness (LL.11): it names the lanes that are left, each of them there, and the workflow offers no page's lane.
    private static void LabPagesHarnessNamesTheLanesLeft()
    {
        string harness = Read("tests/harness_test.py"), check = Read("check.py");
        var called = Regex.Matches(check, @"LAB / ""(lane_[a-z0-9]+\.py)""\)\)\[""([a-z]+)""\]").Select(m => (m.Groups[1].Value, m.Groups[2].Value)).ToList();
        Check(called.Count > 0, "check.py calls no lane");
        foreach (var (lane, _) in called) Check(File.Exists(FileAt(lane)), "check.py calls a lane that is not there: " + lane);
        string named = string.Join(", ", called.Where(c => c.Item2 != "graphics").Select(c => $"(\"{c.Item1}\", \"{c.Item2}\")"));
        Check(harness.Contains("self.assertEqual(lanes, [" + named + "])", StringComparison.Ordinal), "harness_test.py does not name the headless lanes that are left: " + named);
        string graphics = string.Join(", ", called.Where(c => c.Item2 == "graphics").Select(c => $"(\"{c.Item1}\", \"{c.Item2}\")"));
        Check(harness.Contains("self.assertEqual(lanes, [" + graphics + "])", StringComparison.Ordinal), "harness_test.py does not name the graphics lanes that are left: " + graphics);
        string workflow = File.ReadAllText(Path.Combine(Root, ".github/workflows/windows-headless.yml")).Replace("\r\n", "\n", StringComparison.Ordinal);
        Check(workflow.Contains("run: python tools/looklab/check.py --godot\n", StringComparison.Ordinal) && !workflow.Contains("--stills", StringComparison.Ordinal),
            "the workflow does not run check.py --godot, or offers a lane that is gone");
    }
}
