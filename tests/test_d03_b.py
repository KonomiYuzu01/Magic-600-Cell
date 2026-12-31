"""ADR-D03, track B (the preview and session model): the track's static pins (build framework, part 1).

Build step A0 adds this file with one pin: the track's stubs exist and are registered. The track adds its own pins here,
never to tests/test_renderer_shell.py. Standard library only.
"""
import copy
import json
import re
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
SHELL = ROOT / "renderer" / "shell"
PROJECT = SHELL / "project"
LAB = ROOT / "tools" / "looklab"
TRACK = "B"


def text(path: Path) -> str:
    return path.read_text(encoding="utf-8")


class Stubs(unittest.TestCase):
    def test_the_tracks_stubs_exist_and_are_registered(self):
        """A0: the track's rows, console tests, headless UI check and script sidecar exist, each registered once."""
        rows = text(PROJECT / "D03" / f"Rows{TRACK}.cs")
        self.assertRegex(rows, rf"public sealed class Rows{TRACK} : IShellRows")
        listed = re.search(r"List = new IShellRows\[\]\s*\{([^}]*)\}", text(PROJECT / "D03" / "ShellRows.cs")).group(1)
        self.assertEqual(re.findall(r"new Rows([A-E])\(\)", listed), list("ABCDE"))
        self.assertIn(f"private static IEnumerable<(string Name, Action Run)> D03{TRACK}Tests()",
                      text(LAB / "tests" / f"D03{TRACK}Tests.cs"))
        self.assertEqual(text(LAB / "tests" / "Program.cs").count(f"tests.AddRange(D03{TRACK}Tests());"), 1)
        self.assertIn(f"internal static class D03Ui{TRACK}", text(LAB / "app" / "Live" / f"D03Ui{TRACK}.cs"))
        self.assertEqual(text(LAB / "app" / "Entry.cs").count(f'("{TRACK}", Live.D03Ui{TRACK}.Run)'), 1)
        sidecar = text(SHELL / f"d03_{TRACK.lower()}.py")
        self.assertIn("def register(run) -> None:", sidecar)
        self.assertIn('D03_SIDECARS = ("d03_a", "d03_b", "d03_c", "d03_d", "d03_e")', text(SHELL / "d02_run.py"))


CHROME = LAB / "app" / "Chrome"
TESTS = LAB / "tests" / "D03BTests.cs"


def registered(name: str) -> bool:
    """Whether the track's console test list registers this test once."""
    return text(TESTS).count(f'("{name}", {name}),') == 1


class Releases(unittest.TestCase):
    def test_b1_previews_take_numbers_from_the_one_release_sequence(self):
        """B1, D03-P-18 (R6 J-4, N-1): a preview and its prefix recheck take a release from the session's one sequence,
        and a check result is taken only for the latest release at the current head."""
        self.assertTrue(registered("D03PreviewLateResultDiscarded"))
        session = text(CHROME / "Model" / "Session.cs")
        self.assertIn("public long Release { get; init; }", session)
        self.assertIn("public ReleaseRecord Releases { get; set; } = new();", session)
        self.assertEqual(session.count("Release = Releases.Next()"), 2)
        self.assertIn("public bool Finish(long release, PreviewCheck check, double now)", session)
        self.assertIn("p.Release != release || (Head != null && p.Head != Now)", session)



class Provenance(unittest.TestCase):
    def test_b2_admission_checks_the_whole_provenance_chain(self):
        """B2, D03-P-16 (R6 J-8): the preview request and the preview carry the word's provenance chain, admission refuses
        any chain with a research input in a solving session, and the refusal sentence stays as it was."""
        self.assertTrue(registered("D03ResearchRefusedThroughLibrary"))
        boundary = text(CHROME / "Model" / "Boundary.cs")
        self.assertIn('public const string ResearchRefused = "Refused at preview: uses a research run\'s output.";', boundary)
        self.assertIn("(origin == Origin.Research || provenance.Contains(Origin.Research)) ? ResearchRefused : null", boundary)
        self.assertIn("public IReadOnlyList<Origin> Provenance { get; init; } = Array.Empty<Origin>();",
                      text(CHROME / "Model" / "PreviewRequest.cs"))
        session = text(CHROME / "Model" / "Session.cs")
        self.assertIn("IReadOnlyList<Origin>? provenance = null,", session)
        self.assertIn("if (chain.Contains(Origin.Research)) origin = Origin.Research;\n"
                      "        if (Admit(origin, SolvingSession?.Invoke() ?? true) is string refused)", session)
        self.assertIn("Provenance = taken.Provenance", session)



def imported(name: str):
    sys.path.insert(0, str(SHELL))
    try:
        return __import__(name)
    finally:
        sys.path.remove(str(SHELL))


class SamplePreview(unittest.TestCase):
    """B3, gate row 3 (D03-P-14, D03-P-19 part, D03-P-22, D03-P-06 part)."""

    def test_b3_sources_name_their_chain_and_author_class(self):
        self.assertTrue(registered("D03LibraryMacroPreviewChainAndPrefix"))
        self.assertTrue(registered("D03SampleSourcesNameTheirAuthor"))
        session = text(CHROME / "Model" / "Session.cs")
        self.assertIn("public AuthorClass? Author { get; init; }", session)
        self.assertIn("public string? Frame => Author is { } author ? ScriptMarks.Frame(author) : null;", session)
        self.assertIn("public Func<string, string, PreviewOrigin?>? SourceOf { get; set; }", session)
        self.assertIn("if (provenance == null && author == null && SourceOf?.Invoke(source, statement) is { } named)", session)
        self.assertIn("Provenance = taken.Provenance, Author = taken.Author", session)
        library = text(CHROME / "Model" / "Library.cs")
        self.assertIn('public const string Source = "library";', library)
        self.assertIn("public PreviewOrigin OriginOf(string statement)", library)
        self.assertIn("{ Provenance = template.Provenance }", library)
        samples = text(CHROME / "Model" / "SampleCheck.cs")
        self.assertEqual(samples.count("{ Author = AuthorClass.Own }"), 3)
        self.assertEqual(samples.count("{ Author = AuthorClass.Other }"), 1)
        # The hook is set in LabSolve.cs (assigned to track B for it); LabDemo.cs, track A's, is untouched.
        solve = text(LAB / "app" / "Live" / "LabSolve.cs")
        self.assertEqual(solve.count("session.Preview.SourceOf = "), 1)
        self.assertNotIn("SourceOf", text(LAB / "app" / "Live" / "LabDemo.cs"))

    def test_b3_the_shell_reads_the_sample_preview_and_the_frame(self):
        shell_session = text(PROJECT / "D02" / "ShellSession.cs")
        self.assertIn("SamplePreview = sample?.Demo.Preview;", shell_session)
        self.assertIn("internal static bool SamplePreviewShown => frame?.Model.IsOpen(LabDemo.PreviewPane) == true;", shell_session)
        # Track B handles no row: B9's reward switch is the table's reward.set (K2 SM-01; D03/RowsSettings.cs).
        self.assertIn("public bool Handles(string command, string? argument) => false;",
                      text(PROJECT / "D03" / "RowsB.cs"))
        self.assertIn("script.ThemeTypeVariation = Model.Pending?.Frame ?? ScriptMarks.Frame(AuthorClass.Own);",
                      text(PROJECT / "D02" / "ShellPreview.cs"))

    def test_b3_the_shell_preview_never_mounts_in_sample_mode(self):
        """The product's ShellPreview (the host's repair preview) mounts only without sample mode, where previews are
        the sample's (SampleMount's LabDemo) and RowsB.Dump reads them. ShellChrome attaches it behind one guard."""
        chrome = text(PROJECT / "ShellChrome.cs")
        guard = chrome.index("if (sample == null && parent is Shell owner)")
        attach = chrome.index("owner.AttachPreview(frame, host, bar,")
        self.assertLess(guard, attach)
        self.assertNotIn("}", chrome[guard:attach].replace("{", "", 1))
        self.assertEqual(chrome.count("AttachPreview("), 1)
        self.assertEqual(text(PROJECT / "D02" / "ShellPreview.cs").count("new D02.ShellPreview("), 1)

    def test_b3_the_dump_holds_only_what_is_drawn(self):
        """A dump holds only what is on screen (section 2, D1): RowsB.Dump writes one object, while the sample preview
        pane is open, with the fields the pane and the commit bar draw, each named beside the control that draws it. It
        writes no release, chain, author class, frame or count the model alone holds, and it only reads."""
        rows = text(PROJECT / "D03" / "RowsB.cs")
        dump = rows[rows.index("public void Dump(IDictionary<string, object?> line)"):]
        dump = dump[:dump.index("\n    }") + 6]
        self.assertEqual(re.findall(r'line\["([a-z_]+)"\]', dump), ["sample_preview"])
        self.assertIn("!ShellSession.SamplePreviewShown", dump)
        fields = re.findall(r'\["([a-z_]+)"\] = [^\n]*// the (?:pane|commit bar)', dump)
        self.assertEqual(set(fields), imported("d03_b").PREVIEW_FIELDS)
        self.assertEqual(len(re.findall(r'^\s+\["[a-z_]+"\] = ', dump, re.M)), len(fields), "a field names no control that draws it")
        for undrawn in ("Release", "Provenance", "Author", "Frame", "Presenter", "AtPrefix", "Effects", "Moved", "SampleMoves"):
            self.assertNotIn(undrawn, dump)
        for writes in ("Show(", "Take(", "Discard(", "SetScrub(", "Commit(", "Finish(", "MarkStale("):
            self.assertNotIn(writes, dump)

    def test_b3_the_script_and_its_expectation(self):
        script = json.loads(text(SHELL / "d02_scripts" / "d03-b-preview.json"))
        self.assertEqual(script["format"], "magic600-d02-script/1")
        self.assertEqual((script["name"], script["puzzle"]), ("d03-b-preview", "jumble-off"))
        self.assertIn("Drawn pose: K2", script["note"])
        sidecar = imported("d03_b")
        self.assertIn("drawn pose: K2", text(SHELL / "d03_b.py"))
        steps = ["start"] + [f"wait {step['wait_ms']} ms" if "wait_ms" in step
                             else " ".join(filter(None, ("command", step["command"], step.get("argument"))))
                             for step in script["steps"]]
        self.assertEqual(steps, sidecar.PREVIEW_STEPS)
        run = imported("d02_run")
        # d02_run loads the sidecar by path (load_d03_sidecars), so its function is the sidecar's expect_preview, from
        # renderer/shell/d03_b.py, under the loaded module's name; the imported module is another load of the same file.
        registered_expect = run.EXPECT["d03-b-preview"]
        self.assertEqual(registered_expect.__name__, sidecar.expect_preview.__name__)
        self.assertEqual(registered_expect.__module__, "m600_d03_b")
        self.assertEqual(Path(registered_expect.__code__.co_filename).resolve(), (SHELL / "d03_b.py").resolve())
        self.assertEqual(registered_expect.__code__.co_code, sidecar.expect_preview.__code__.co_code)
        self.assertIn("d03-b-preview", run.IN_SAMPLE_MODE)
        self.assertNotIn("d03-b-preview", run.ON_FIXTURE)

    @staticmethod
    def dumps() -> list:
        """Synthetic dumps of a good run, one per step, as RowsB.Dump and the screen text write them."""
        staged = {"id": 1, "statement": "preview Three-cycle A", "source": "library", "status": "ready", "reason": None,
                  "moves": 4, "scrub": 4}
        scrubbed = dict(staged, scrub=3)
        previews = [None, None, staged, staged, scrubbed, scrubbed, None, None]
        said = "Committed t-0007: Three-cycle A (3 moves, a prefix rechecked as its own preview)"
        errors = {"lamp": True, "count": 0, "failures": 0}
        steps = imported("d03_b").PREVIEW_STEPS
        return [{"do": do, "errors": errors, "d03": {"sample_preview": copy.deepcopy(preview)},
                 "lines": [["frame", said]] if index >= 6 else []}
                for index, (do, preview) in enumerate(zip(steps, previews))]

    def test_b3_the_expectation_passes_a_good_run_and_names_each_fault(self):
        expect = imported("d03_b").expect_preview
        self.assertEqual(expect(self.dumps(), {}, None), [])
        faults = {
            "beyond what is drawn": lambda d: d[2]["d03"]["sample_preview"].update(release=1),
            "the preview's source": lambda d: d[2]["d03"]["sample_preview"].update(source="own macro"),
            "step 4: the scrub is 4 of 4": lambda d: d[4]["d03"]["sample_preview"].update(scrub=4),
            "step 4: the scrub staged another preview": lambda d: d[4]["d03"]["sample_preview"].update(id=2),
            "step 6: a preview is still pending": lambda d: d[6]["d03"].update(sample_preview=dict(d[5]["d03"]["sample_preview"])),
            "the frame does not say": lambda d: [dump.update(lines=[["frame", "Committed t-0007: Three-cycle A (4 moves)"]]) for dump in d[6:]],
            "error lamp": lambda d: d[5]["errors"].update(count=1),
            "the steps written": lambda d: d.pop(),
        }
        for words, fault in faults.items():
            with self.subTest(words):
                dumps = self.dumps()
                fault(dumps)
                problems = expect(dumps, {}, None)
                self.assertTrue(problems and any(words in problem for problem in problems), problems)



# C1, M1: every call that shows a preview, and where its word's chain comes from. A call that passes no chain gets it from
# PreviewModel.SourceOf, which the lab sets in LabSolve.cs: the Library's record (LibraryModel.OriginOf) or a sample
# (PreviewSamples.OriginOf). A source the hook does not know has no inputs: a typed twist, a draft, a kept branch's
# committed moves, a setup row the solver picked, a repair the solver picked from the repair list, or a refusal that
# shows no word.
SHOW_CALLS = {
    "tools/looklab/app/Live/LabDemo.cs": 5,
    # K2 P4-05: the second one shows a word that the host previewed (Take).
    "tools/looklab/app/Chrome/Model/RepairPreview.cs": 2,
    # Track A's headless UI check (A1): a standalone PreviewModel of its own, which no session reads; no chain.
    "tools/looklab/app/Live/D03UiA.cs": 1,
    # K2 gap package 7b: the width of the preview's pane, with a standalone model of its own too.
    "tools/looklab/app/Live/K2DraftUi.cs": 1,
}
# The sources LabDemo's ShowChecked calls name, and where each word's chain comes from.
SHOWCHECKED_SOURCES = {
    '"kept branch"': "none: the committed moves of an old line",
    # B16: entries of the line replayed as a preview, as a kept branch's are.
    '"history " + HistoryWord.Said(entries)': "none: the committed moves of entries of the line",
    "p.Source": "the edited preview's own source, through the hook; a rebuilt word is a typed twist",
    '"typed twist"': "none: a typed twist has no inputs",
    '"library"': "the hook: the Library and the record's own inputs (LibraryModel.OriginOf)",
    '"setup search"': "none: the solver's picked setup row",
}
CHAIN_BY_HOOK = {"LabDemo.cs:Stage": "the hook: PreviewSamples.OriginOf", "LabDemo.cs:Refuse": "none: a refusal shows no word",
                 "LabDemo.cs:SetParameter": "none: a refused rebuild shows no word", "LabDemo.cs:StageDraft": "none: a draft",
                 "RepairPreview.cs:Rebuild": "none: a repair the solver picked",
                 "RepairPreview.cs:Take": "none: the host names the word's source and previews no research record; a source that the window does "
                                          "not know cannot be committed (HostWord.UnknownSource, K2P4OnlyTheSolverCommits)",
                 "D03UiA.cs:DockAndBarReadRows": "none: track A's check on a standalone model",
                 "K2DraftUi.cs:Narrow": "none: a check on a standalone model"}


class EveryShowCall(unittest.TestCase):
    def test_c1_every_preview_call_and_its_chain(self):
        """C1, M1: the preview calls are the ones listed, none passes a chain of its own, the hook is set where the lab
        makes its previews, and every source of LabDemo's checked previews is accounted for."""
        found = {}
        for folder in (LAB / "app", PROJECT):
            for path in folder.rglob("*.cs"):
                count = len(re.findall(r"\.Show\(Origin\.", text(path)))
                if count:
                    found[path.relative_to(ROOT).as_posix()] = count
        self.assertEqual(found, SHOW_CALLS)
        for name in SHOW_CALLS:
            self.assertNotIn("provenance:", text(ROOT / name), name)
        demo = text(LAB / "app" / "Live" / "LabDemo.cs")
        sources = re.findall(r"ShowChecked\([^,]+, ([^,]+),", demo)
        self.assertEqual(sorted(set(sources) - {"string statement"} - {"string source"}), sorted(SHOWCHECKED_SOURCES))
        self.assertEqual(len(CHAIN_BY_HOOK), 8)
        self.assertIn('"Repair list"', text(LAB / "app" / "Chrome" / "Model" / "RepairPreview.cs"))
        # The hook knows the samples' sources and the Library's; none of them is a source listed as having no inputs.
        samples = set(re.findall(r'new\("preview (?:[^"\\]|\\.)*", "([^"]+)"', text(CHROME / "Model" / "SampleCheck.cs")))
        self.assertEqual(samples, {"own macro", "own program", "typed twist", "package by another author"})
        self.assertTrue(samples.isdisjoint({"Repair list", "draft", "kept branch", "setup search", "library"}))
        self.assertEqual(text(LAB / "app" / "Live" / "LabSolve.cs").count("session.Preview.SourceOf = "), 1)


class OneReleaseSequence(unittest.TestCase):
    def test_c1_previews_checks_and_tool_jobs_share_one_release_record(self):
        """C1, minor 2 (R6 N-1): the shell's preview takes the Jumble host's release record, which its twist checks use;
        the sample preview takes the sample setup slot's. The accessors expose the existing records and change nothing."""
        host = text(CHROME / "Ui" / "JumbleHost.cs")
        self.assertIn("public ReleaseRecord Releases => releases;", host)
        self.assertEqual(host.count("new ReleaseRecord()") + host.count("ReleaseRecord releases = new();"), 1)
        self.assertIn("new KeptChecks(releases, named, revision)", host)
        setup = text(CHROME / "Model" / "SetupSearch.cs")
        self.assertIn("public ReleaseRecord Releases => releases;", setup)
        self.assertIn("long release = releases.Next();", setup)
        self.assertIn("bar.Model.Releases = jumble.Releases;", text(PROJECT / "D02" / "ShellPreview.cs"))
        self.assertEqual(text(LAB / "app" / "Live" / "LabSolve.cs").count("session.Preview.Releases = Setup.Releases;"), 1)


class WholeSignatureDigest(unittest.TestCase):
    """B4: D03-P-23, D03-S-13 (part), D03-S-15."""

    def test_b4_console_tests_are_registered(self):
        for name in ("D03TwoTwistRepairIsWholeOnly", "D03OneSignatureInLibraryPreviewHistory", "D03SessionCellShowsSampleStateHash"):
            self.assertTrue(registered(name), name)

    def test_b4_the_cell_shows_the_sample_state_hash_on_the_base_puzzle_only(self):
        cells = text(CHROME / "Model" / "SessionCells.cs")
        self.assertIn("public static string? SampleStateHash(bool sample, bool basePuzzle, string? digest) =>", cells)
        self.assertIn("sample && basePuzzle && !string.IsNullOrWhiteSpace(digest) ? digest : null;", cells)
        session = text(PROJECT / "D02" / "ShellSession.cs")
        self.assertIn('BasePuzzle = System.Environment.GetEnvironmentVariable("M600_PUZZLE") != EventLog.Puzzles[1];', session)
        self.assertIn("SessionCellModel.SampleStateHash(sampleOn, BasePuzzle, ShellJumble.StateDigest)", session)
        # D02's timer script runs on the jumbled puzzle in sample mode, where the state hash still waits for its row.
        run = text(SHELL / "d02_run.py")
        self.assertIn('facts[5].get("waiting") is not True', run)
        self.assertIn('IN_SAMPLE_MODE.add("timer")\nON_FIXTURE.add("timer")', run)



class AdvancedNeverHides(unittest.TestCase):
    def test_b5_the_panel_draws_the_models_role_list(self):
        """B5, D03-F-17 (ADR-D01.44): Tuning.VisibleRoles lists the overridden roles with Advanced off, and the panel
        draws only what it returns; the twelve-row cap never cuts an overridden role."""
        self.assertTrue(registered("D03TuningOverrideShownWhenAdvancedOff"))
        model = text(CHROME / "Model" / "Tuning.cs")
        self.assertIn("public IReadOnlyList<string> VisibleRoles(string? query)", model)
        self.assertIn("if (!Advanced) return changed.Keys.OrderBy(r => r, StringComparer.Ordinal).ToArray();", model)
        panel = text(CHROME / "Ui" / "TuningPanel.cs")
        self.assertIn("IReadOnlyList<string> found = Model.VisibleRoles(search);", panel)
        self.assertIn("roles.Visible = found.Count > 0;", panel)
        self.assertIn("int shown = Math.Max(12, these.Count(r => Model.Look.Overrides.ContainsKey(r)));", panel)
        self.assertNotIn("Model.AdvancedRoles(", panel)
        self.assertNotIn("if (!Model.Advanced) return;", panel)



# B6, D03-S-19: R4's ADR-D01.78, word for word: "The frame gives no surface to these 0.4 functions: a suggestion of the
# following orbit, candidate lists with reasons, likely-use scoring of macros, the Word A operand, continuation planning
# after a commit, and acknowledging the completion summary." The phrases below are taken from that clause; "Word A" is
# matched as written, the others in any case.
SIX_CUTS = ADR_D01_78 = (r"suggest", r"following orbit", r"candidate list", r"with reasons", r"likely[- ]use", r"scoring",
                         r"\bWord A\b", r"continuation planning", r"completion summary", r"acknowledg")
R4 = ROOT / "docs" / "architecture" / "1.0" / "design" / "adr" / "ADR-D01-rev4-solving-surface.md"


def cut_named(words: str):
    """The phrase of the six cuts that these words name, or None."""
    for phrase in SIX_CUTS:
        if re.search(phrase, words, 0 if "Word A" in phrase else re.IGNORECASE):
            return phrase
    return None


def strings(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for inner in value.values():
            yield from strings(inner)
    elif isinstance(value, list):
        for inner in value:
            yield from strings(inner)


class NoSurfaceForTheSixCuts(unittest.TestCase):
    def test_b6_the_phrases_come_from_the_clause(self):
        clause = next(line for line in text(R4).splitlines() if line.startswith("- **ADR-D01.78**"))
        for words in ("suggestion of the following orbit", "candidate lists with reasons", "likely-use scoring of macros",
                      "the Word A operand", "continuation planning after a commit", "acknowledging the completion summary"):
            self.assertIn(words, clause)
            self.assertTrue(cut_named(words), words)

    def test_b6_no_row_label_or_screen_word_names_a_cut(self):
        """B6, D03-S-19 (R4 .78): no command row's id or label, no draft row, no screen word and no string literal of
        the chrome's controls, its model (whose words reach the screen through them) or the shell names one of the six
        cuts."""
        table = json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))
        rows = [(row["id"], row["label"]) for row in table["commands"]]
        for path in sorted((LAB / "data" / "design").glob("command-rows*.json")):
            def walk(value):
                if isinstance(value, dict):
                    if "id" in value and "label" in value:
                        rows.append((value["id"], value["label"]))
                    for inner in value.values():
                        walk(inner)
                elif isinstance(value, list):
                    for inner in value:
                        walk(inner)
            walk(json.loads(text(path)))
        self.assertGreater(len(rows), 250)  # the table and the draft files: 281 rows on 6 December 2026
        for row_id, label in rows:
            self.assertIsNone(cut_named(row_id) or cut_named(label), f"{row_id} ({label})")
        for words in strings(json.loads(text(LAB / "data" / "design" / "screen-words.json"))):
            self.assertIsNone(cut_named(words), words)
        literal = re.compile(r'"((?:[^"\\]|\\.)*)"')
        for folder in (CHROME / "Ui", CHROME / "Model", PROJECT):
            for path in sorted(folder.rglob("*.cs")):
                for words in literal.findall(text(path)):
                    self.assertIsNone(cut_named(words), f"{path.relative_to(ROOT)}: {words}")

    def test_b6_the_check_sees_a_cut(self):
        for words in ("Suggest the next step", "Candidate lists", "Plan: continuation planning", "Acknowledge", "Word A"):
            self.assertTrue(cut_named(words), words)
        self.assertIsNone(cut_named("Compare candidates"))  # Compare macros, D03-S-17: not a cut
        self.assertIsNone(cut_named("the menu word at the snapshot"))


class TruthAndScriptWidgets(unittest.TestCase):
    def test_b6_the_round_trip_and_the_widget_checks_are_registered(self):
        """B6, D03-T-06 (part): TruthText writes the rail's and the strip's cells as text and reads them back; D03-P-36
        and D03-P-37: the headless UI check builds a table, a tree and a missing program's panel."""
        self.assertTrue(registered("D03TruthRoundTripOnModelText"))
        # TruthText has its own file so that Solving.cs, whose digest track E's fixtures record, stays main's (integrator).
        solving = text(CHROME / "Model" / "TruthText.cs")
        self.assertIn("public static class TruthText", solving)
        self.assertNotIn("TruthText", text(CHROME / "Model" / "Solving.cs"))
        self.assertIn("public static string Write(SolvingState state, bool byId)", solving)
        self.assertIn("public static (IReadOnlyList<RailCell> Rail, IReadOnlyList<StripCell> Strip) Read(string text)", solving)
        ui = text(LAB / "app" / "Live" / "D03UiB.cs")
        self.assertIn("ScriptTablesTreesAndPlaceholder(host, frame, fault);", ui)
        for needs in ("new TableWidget(", "new TreeWidget(", 'new ScriptPanelHost("gone.panel", null,', '"Program missing, slot kept"',
                      "restored.Restore(stored);", "panel.QueueFree();", "missing.QueueFree();"):
            self.assertIn(needs, ui)
        # The placeholder's words are the panel's own (ScriptPanels.cs), not new ones.
        self.assertIn('ChromeWidgets.Empty("panel.scripts", "Program missing, slot kept")', text(CHROME / "Ui" / "ScriptPanels.cs"))


class B7(unittest.TestCase):
    def test_b7_the_residual_reads_its_orbit_its_count_and_its_unit(self):
        """B7 (ADR-D03.28; T3-Q2 (i)): the strip's Residual reads "<orbit> · <n> of <N> not exact"; n is the count the
        rail's length is drawn from; unknown is said; the solve test reads the same sentence on the screen."""
        self.assertTrue(registered("D03B7ResidualReadsItsUnit"))
        solving = text(CHROME / "Model" / "Solving.cs")
        for needs in ("public string? Reading { get; init; }", "public string ResidualReading(int orbit)",
                      '{ Reading = ResidualReading(Orbit) });', 'return name + " \\u00b7 unknown";',
                      '" not at Home, not exact" : " not exact"'):
            self.assertIn(needs, solving)
        # The outside review's A-2: n counts pieces not exact, a piece at Home in a wrong orientation among them. The
        # state's provider gives that count, and where it is not known the words state positions.
        self.assertIn("(nameof(D03ReviewA2TheResidualCountsPiecesNotExact), D03ReviewA2TheResidualCountsPiecesNotExact),", text(TESTS))
        for needs in ("public int? HomeNotExact { get; set; }", "public int? Quantity => NotExact ?? NotHome;",
                      "public int? Solved(int pieces) => NotExact is { } n ? pieces - n : null;",
                      "public double? Level(int pieces) => Quantity is { } n ? Math.Clamp(n / (double)pieces, 0, 1) : null;",
                      "bool positions = r.NotExact == null || n == 0 && !r.ExactlySolved;",
                      "if (residual.NotHome != null) residual.HomeNotExact = 0;"):
            self.assertIn(needs, solving)
        view = text(CHROME / "Ui" / "SolvingSurface.cs")
        self.assertIn("value.Text = undefined ? Numeral.Undefined.Word : reads ? cell.Reading! : cell.Value;", view)
        self.assertIn("detail.Visible = !reads;", view)
        # The reading shows only where the host turns it on: the shell does with D02 on, and Look Lab's strip stays
        # ADR-D01's.
        self.assertIn("bool reads = readings && !undefined && cell.Reading != null;", view)
        self.assertIn("cells[cell.Slot].Set(cell, Undefined, Reads);", view)
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)")
        self.assertIn("sample.Solve.Strip.Reads = true;", chrome[on:on + 700])
        self.assertEqual(chrome.count(".Reads = true"), 1)
        self.assertNotIn(".Reads = true", "".join(text(path) for path in (LAB / "app").rglob("*.cs")))
        # The truth text carries the reading, so its round trip holds the whole cell.
        truth = text(CHROME / "Model" / "TruthText.cs")
        self.assertIn("RailFields = 11, StripFields = 7;", truth)
        self.assertIn('c.Reading ?? ""', truth)
        # The solve test's reader takes the sentence and no bare numeral.
        solve = imported("solve_test")
        for line, reads in (("O33 · 2058 of 7200 not exact", ("O33", None, "2058")), ("O14 · unknown", ("O14", "unknown", None)),
                            ("O07 · 0 of 600 not at Home, not exact", ("O07", None, "0")), ("2058", None), ("O33", None),
                            ("O33 · 2058", None), ("O33 · 2058 of 7200", None), ("Residual 14", None)):
            read = solve.RESIDUAL_READING.match(line)
            self.assertEqual(read.groups() if read else None, reads, line)


class B8(unittest.TestCase):
    def test_b8_a_strip_change_says_who_made_it(self):
        """B8 (ADR-D03.29; T3-Q3 (A)): each strip command leaves a record of the cells it changed, with their old and new
        words and who asked; the notice says it; a changed cell keeps a static edge and holds the record in its hover
        readout until the next command."""
        self.assertTrue(registered("D03B8StripChangeSaysWhoMadeIt"))
        delta = text(CHROME / "Model" / "StripDelta.cs")
        for needs in ("public sealed record StripChange(string Slot, string Word, string Before, string After, string Was, string Now)",
                      "public sealed record StripDelta(string? By, string OrbitBefore, string OrbitAfter, IReadOnlyList<StripChange> Cells)",
                      "public static StripDelta Between(", "public string Words()", "public string? Fact(string slot)"):
            self.assertIn(needs, delta)
        # The record reports; it holds no word that chooses, ranks or suggests.
        self.assertIsNone(re.search(r"\b(best|suggest|recommend|should|try|better)\b", delta, re.I))
        solving = text(CHROME / "Model" / "Solving.cs")
        self.assertIn("public StripDelta? Delta { get; private set; }", solving)
        self.assertIn("public void Settle() { if (Delta == null) return; Delta = null; Safe.Raise(Settled); }", solving)
        # Every command of the strip takes its reading first: seven handlers.
        demo = solving[solving.index("public sealed class SolvingDemo"):solving.index("public sealed record RailCell")]
        self.assertEqual(demo.count("Before();"), 7)
        for handler in ("SetTarget", "AssignBuffer", "SetFrame", "SwitchOrbit", "SetNext", "ActivateNext"):
            body = demo[demo.index(f"public string? {handler}("):]
            self.assertLess(body.index("Before();"), body.index("Tell("), handler)
        self.assertIn("public string? ClearNext() { Before(); ", demo)
        # A change of demo state leaves no record.
        self.assertEqual(demo.count("Swapped("), 3)
        view = text(CHROME / "Ui" / "SolvingSurface.cs")
        for needs in ("cells[cell.Slot].Hold(Reads ? Demo.Delta?.Fact(cell.Slot) : null);", "if (flash > 0 || held)",
                      "demo.Settled += () => { if (IsInstanceValid(this)) Refresh(false); };", "view.Tip = view.TooltipText = cell.Slot switch"):
            self.assertIn(needs, view)
        host = text(LAB / "app" / "Live" / "LabSolve.cs")
        for needs in ("Demo.By = key == null ? label : key + KeyNotice.Separator + label;", "finally { Demo.By = key; }",
                      "string said = !Strip.Reads ? (s.Wanted != null"):
            self.assertIn(needs, host)
        # The shell: a key names itself in the record, and the next command of any kind settles it.
        chrome = text(PROJECT / "ShellChrome.cs")
        run = chrome[chrome.index("void ExecuteAt(string command, string? argument, Vector2? pointer, UserEvent? asked = null)"):]
        self.assertLess(run.index("_strip?.Settle();"), run.index("if (gated(command, argument) is { } why)"))
        key = chrome[chrome.index("void RunKey(string key, string command, string? argument, string? label, UserEvent? asked)"):]
        self.assertLess(key.index("if (_strip != null) _strip.By = key;"), key.index("try { ExecuteAt(command, argument, null, asked); }"))
        # C21 names the key of a layout change the same way, and lets it go in the same finally.
        self.assertIn("finally { if (_strip != null) _strip.By = null; if (frame.Changes is { } ran) ran.By = null; }", key[:1100])
        self.assertIn("_strip = sample.Solve.Demo;", chrome)


class B9(unittest.TestCase):
    """Part 2, B9 (ADR-D03.35; T3-Q9 (A), T3-K2, T5-Q3 (1); D03-S-18): rewards."""

    ROW = "reward.set"

    def test_a_completion_stands_only_while_its_step_is_applied(self):
        self.assertTrue(registered("D03B9UndoWithdrawsTheCompletion"))
        cells = text(CHROME / "Model" / "SessionCells.cs")
        self.assertIn("public IReadOnlyList<CompletionEntry> Standing(Func<string, bool> applied) =>", cells)
        self.assertIn("public static string? Earner(IEnumerable<CompletionEntry> standing) =>", cells)
        self.assertIn("public bool Applied(string id)", text(CHROME / "Model" / "Session.cs"))
        # The shell's session reads the entries that stand: the cell's count, the row that reads one, and the dump.
        session = text(PROJECT / "D02" / "ShellSession.cs")
        self.assertIn("history is { EarnedMarks: true } panel ? completions.Standing(panel.Moves.Applied) : completions.Entries;", session)
        self.assertEqual(session.count("Standing()"), 4)  # its definition and three reads
        self.assertNotIn("completions.Find(", session)

    def test_rewards_off_hides_only_the_drawing(self):
        panel = text(CHROME / "Ui" / "SessionPanels.cs")
        self.assertIn("public bool EarnedMarks { get; set; }", panel)
        self.assertIn("IReadOnlyList<CompletionEntry> standing = EarnedMarks ? log.Standing(Moves.Applied) : log.Entries;", panel)
        # The mark sits on the History entry that earned it; its slot stays, and only the drawing follows the switch.
        self.assertIn("if (earner == entry.Id && row.GetChild(0) is HBoxContainer line)", panel)
        self.assertEqual(panel.count("MomentMark(t, MotionSettings.Shows(MotionUses.OrbitComplete, Rewards))"), 2)
        mark = panel[panel.index("private Control MomentMark(TokenSet t, bool drawn)"):]
        mark = mark[:mark.index("\n    }\n") + 1]
        self.assertIn('Name = "MomentSlot"', mark)
        self.assertIn('CustomMinimumSize = new Vector2(t.Px("icon.small"), 0)', mark)
        self.assertLess(mark.index("if (!drawn) return moment;"), mark.index("ChromeIcons.Apply(moment,"))
        # Rewards are on by default wherever the setting is held.
        for path in ("Model/Appearance.cs", "Model/Gallery.cs", "Ui/SessionPanels.cs"):
            self.assertIn("public bool Rewards { get; set; } = true;", text(CHROME / path))
        # Only the shell turns the rule on, with D02 on, before the session loads.
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("history.EarnedMarks = ShellJumble.On;", chrome)
        self.assertLess(chrome.index("history.EarnedMarks = ShellJumble.On;"), chrome.index("ShellSession.Load("))
        self.assertNotIn("EarnedMarks = ", "".join(text(path) for path in (LAB / "app").rglob("*.cs")))

    def test_the_switch_is_a_row_of_the_table_with_no_key(self):
        # K2 SM-01 (owner, 25 December 2026): the draft row of CR-D03-7 is the table's row now, and no second name is left.
        design = LAB / "data" / "design"
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertEqual((table[self.ROW]["kind"], table[self.ROW]["undo"]), ("workspace", "layout"))
        for keys in ("keymap.json", "keymap-d03.json"):
            self.assertNotIn(self.ROW, text(design / keys))
        self.assertNotIn("appearance.rewards.set", text(design / "command-rows-d03.json"))
        for path in [*PROJECT.rglob("*.cs"), *CHROME.rglob("*.cs")]:
            self.assertNotIn("appearance.rewards.set", text(path), path.name)
        self.assertIn(f'MarksRow = "{self.ROW}"', text(PROJECT / "OwnSettings.cs"))
        # As the gallery's own switch does: one appearance edit, kept in the layout history.
        self.assertIn("RowsA.Look!.Edit(change, true, false);", text(PROJECT / "D03" / "RowsSettings.cs"))


class B10(unittest.TestCase):
    """Part 2, B10 (ADR-D03.21, .22; T2-Q5 (1), T2-Q6 (1); D03-C-14, the model half): blocks."""

    def test_blocks_are_the_solvers_lists_and_read_no_state(self):
        self.assertTrue(registered("D03B10BlocksAreTheSolversLists"))
        model = text(CHROME / "Model" / "Blocks.cs")
        for needs in ("public Block Active(string? selected, int workingOrbit) =>",
                      "Find(selected) is { Kind: BlockKind.Named } named ? named : Home(workingOrbit);",
                      "public string? Add(Block block, int orbit, int piece)", "public string? Remove(Block block, int orbit, int piece)",
                      "public BlockMap Local(Func<int, int, bool> inFocus) =>", "public BlockMap Global(Block active) =>",
                      "public static int? After(Block block, int? piece)"):
            self.assertIn(needs, model)
        # The active block is never chosen from the residual, and no block changes the state: the model names neither.
        for word in ("SolvingState", "OrbitResidual", "Residuals", "NotHome", ".Target", "Unfinished", "Displaced"):
            self.assertNotIn(word, model)
        # The sample blocks are the Library's block records; the Library's sample is as ADR-D01.69 left it.
        self.assertIn("library.Where(record => record.Kind == LibraryKind.Block)", model)
        self.assertEqual(text(CHROME / "Model" / "Library.cs").count("LibraryKind.Block, "), 1)


class B11(unittest.TestCase):
    """Part 2, B11 (ADR-D03.34; T3-Q8 (A); D03-P-32, part): pinned cards."""

    def test_the_cap_is_four_by_default_and_set_from_one_to_eight(self):
        self.assertTrue(registered("D03B11CardsCapAndRemoveAll"))
        model = text(CHROME / "Model" / "PinnedCards.cs")
        self.assertIn("public const int SolveCap = 4, MinCap = 1, MaxCap = 8;", model)
        self.assertIn("public string? SetCap(int cap)", model)
        self.assertIn("public int UnpinAll()", model)
        # ADR-D01.24's own default stands for a host that names no cap.
        self.assertIn("public const int DefaultCap = 6;", model)
        # The shell's cards take the cap of 4 and show the cap's controls; ShellCards is made only with D02 on.
        cards = text(PROJECT / "D02" / "ShellCards.cs")
        self.assertIn("private readonly PinnedCards _cards = new(PinnedCards.SolveCap);", cards)
        self.assertIn("{ CapControls = true };", cards)
        chrome = text(PROJECT / "ShellChrome.cs")
        made = chrome.index("cards = new ShellCards(")
        self.assertLess(chrome.rindex("        if (ShellJumble.On)\n", 0, made), made)

    def test_the_panel_sets_the_cap_and_removes_all(self):
        panel = text(CHROME / "Ui" / "PinnedCardsPanel.cs")
        self.assertIn("public bool CapControls { get => capControls; set { if (capControls == value) return; capControls = value; Refresh(); } }", panel)
        head = panel[panel.index("private Control Head()"):]
        for needs in ('Name = "CardsHead"', "model.CountWords", "model.SetCap(model.Cap - 1)", "model.SetCap(model.Cap + 1)",
                      "model.UnpinAll()", 'ChromeWidgets.Tool("Remove all", "Unpin every card; the reference state stays")',
                      "fewer.Disabled = model.Cap <= PinnedCards.MinCap;", "more.Disabled = model.Cap >= PinnedCards.MaxCap;",
                      "all.Disabled = model.Cards.Count == 0;"):
            self.assertIn(needs, head)
        # The head shows with no card pinned too, so the cap can be set first.
        self.assertLess(panel.index("if (CapControls) AddChild(Head());"), panel.index("if (model.Cards.Count == 0)"))
        # No line of the head begins as a card's title does (the pinned-cards row counts cards by those words).
        self.assertNotIn('"Cap ', head)


class B12(unittest.TestCase):
    """Part 2, B12 (ADR-D03.32; T3-Q6 (A); D03-S-09, D03-S-08): one commit bar."""

    def test_the_bar_is_one_line_and_folds_at_the_compact_density(self):
        self.assertTrue(registered("D03B12OneCommitBar"))
        rule = text(CHROME / "Model" / "CommitLines.cs")
        self.assertIn('public const string FoldsAt = "compact";', rule)
        self.assertIn("public static int Of(string density) => density == FoldsAt ? 2 : 1;", rule)
        # The folding density is one of the design system's presets (it is the shipped one).
        density = json.loads(text(LAB / "data" / "design" / "system.json"))["density"]
        self.assertIn("compact", density["presets"])
        line = text(CHROME / "Ui" / "DraftLine.cs")
        bar = line[line.index("public sealed partial class CommitLine : BoxContainer"):]
        bar = bar[:bar.index("\n}\n") + 2]
        self.assertIn("public int Lines => OneLine ? CommitLines.Of(tokens().Density) : 2;", bar)
        self.assertIn("Vertical = Lines == 2;", bar)
        self.assertIn('Name = "DraftAndCommit";', bar)

    def test_only_the_shell_asks_for_one_line(self):
        solve = text(LAB / "app" / "Live" / "LabSolve.cs")
        self.assertIn("Both = new CommitLine(Line, commitBar, () => frame.Tokens);", solve)
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)")
        self.assertIn("if (sample.Solve.Both is { } commitLine) commitLine.OneLine = true;", chrome[on:on + 1800])
        self.assertNotIn("OneLine = ", "".join(text(path) for path in (LAB / "app").rglob("*.cs") if path.name != "DraftLine.cs"))

    def test_the_chip_reads_unchecked_where_no_check_ran(self):
        # A5 of part 1 built it: the frame-mode bar shows the chip, and without a check source it reads unchecked.
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("bar.ShowCheck = ShellJumble.Watched;", chrome)
        self.assertNotIn("bar.Check = ", chrome)
        self.assertIn("CheckChipWords.None", text(CHROME / "Ui" / "SessionPanels.cs"))


class B9EarnedAgain(unittest.TestCase):
    """B9 after the read of block 2: a completion whose step was undone is earned again by another step.

    The behaviour is tested by D03B9AnotherStepEarnsItAgain (console), which runs only in CI's LookLab lane.
    """

    def test_the_log_ignores_entries_that_do_not_stand(self):
        cells = text(LAB / "app" / "Chrome" / "Model" / "SessionCells.cs")
        self.assertIn("public IReadOnlyList<CompletionEntry> Check(SolvingState state, int revision, string? afterEntry, bool sample, "
                      "Func<string, bool>? applied = null, bool opening = false)", cells)
        # A step that does not stand never blocks a later step, and the revision tells no completions apart: the
        # sample's never changes with a step.
        self.assertIn("if (applied != null && afterEntry == null && !opening) return Array.Empty<CompletionEntry>();", cells)
        self.assertIn("bool Bars(CompletionEntry kept) => Stands(kept) || (afterEntry != null && kept.AfterEntry != null && !MoveHistory.MadeAfter(afterEntry, kept.AfterEntry));", cells)
        self.assertIn("if (entries.Any(kept => kept.Orbit == orbit && Bars(kept))) continue;", cells)
        self.assertNotIn("kept.Revision == revision", cells)
        self.assertIn("!entries.Any(kept => kept.Moment && Stands(kept))", cells)
        # One orbit, one standing entry.
        self.assertIn(".GroupBy(entry => entry.Orbit).Select(orbit => orbit.First()).ToArray();", cells)

    def test_the_shell_earns_by_the_last_applied_entry(self):
        session = text(PROJECT / "D02" / "ShellSession.cs")
        cells = text(LAB / "app" / "Chrome" / "Model" / "SessionCells.cs")
        # The shell keeps the model's watch, which holds the call.
        self.assertIn("if (sample?.Solve.Demo is { } demo && history != null) _ = new CompletionWatch(demo, history.Moves, log, () => history.EarnedMarks);", session)
        self.assertNotIn("log.Check(", session)
        self.assertIn("string? earnedBy = rule ? moves.LastApplied : moves.Entries.LastOrDefault()?.Id;", cells)
        self.assertIn("log.Check(state, state.Revision, earnedBy, sample: true, rule ? moves.Applied : null, opening: moves.Entries.Count == 0);", cells)
        history = text(LAB / "app" / "Chrome" / "Model" / "Session.cs")
        # The earning entry and Applied share one rule.
        self.assertIn("get { int full = Cursor - (Inner > 0 ? 1 : 0); return full > 0 ? entries[full - 1].Id : null; }", history)
        self.assertIn("return at >= 0 && at < Cursor - (Inner > 0 ? 1 : 0);", history)
        self.assertIn("public static bool MadeAfter(string a, string b) => a.Length != b.Length ? a.Length > b.Length : string.CompareOrdinal(a, b) > 0;", history)

    def test_the_console_test_drives_the_shells_call_at_one_revision(self):
        tests = text(LAB / "tests" / "D03BTests.cs")
        self.assertEqual(tests.count("D03B9TheShellsCheckAtOneRevision"), 3)
        self.assertIn("var watch = new CompletionWatch(demo, moves, log, () => true);", tests)
        self.assertNotIn("log.Check(solved, 9,", tests)

    def test_the_watch_follows_the_history_as_well_as_the_sample_state(self):
        # A step, an undo and a redo change the History and leave the sample state as it is (the read of 1bc08305).
        cells = text(LAB / "app" / "Chrome" / "Model" / "SessionCells.cs")
        self.assertIn("demo.Changed += Look; moves.Changed += Look; Look();", cells)
        tests = text(LAB / "tests" / "D03BTests.cs")
        for needs in ('"the entries that stand after another step"', '"the entries that stand after the second undo"',
                      '"the entries that stand after redo"'):
            self.assertIn(needs, tests)

    def test_the_frames_two_switches_are_tied_to_the_d03_overlay(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("// Both are set only here, with D02 on, because the D03 key overlay (keymap-d03.json) loads only with D02 on", chrome)


class B13Cycles(unittest.TestCase):
    """B13 (ADR-D03.33; ADR-D01.76; T3-Q7 (A); D03-S-17): the Cycles tool, on the sample rule. The behaviour is the
    console test's (D03B13*), the Look Lab check's and the window script's; these pin the three panes on one layout,
    that only Operation has arrows and that they are chrome lines, that the tool reads and changes nothing, that
    unknown is never zero, how the panel mounts, and the script's expectation."""

    MODEL = LAB / "app" / "Chrome" / "Model" / "Cycles.cs"
    PANEL = LAB / "app" / "Chrome" / "Ui" / "CyclesPanel.cs"
    HOST = LAB / "app" / "Live" / "LabScripts.cs"
    SOLVE = LAB / "app" / "Live" / "LabSolve.cs"

    @staticmethod
    def code(source: str) -> str:
        return "\n".join(line for line in source.splitlines() if not line.lstrip().startswith("//"))

    def test_three_panes_side_by_side_on_one_layout(self):
        model, panel = text(self.MODEL), text(self.PANEL)
        self.assertIn('(CyclesPane.Before, "Before"), (CyclesPane.Operation, "Operation"), (CyclesPane.After, "After"),', model)
        # The layout reads the cycles and nothing else, and the panel builds it once for the three panes.
        self.assertIn("public static IReadOnlyList<CyclePlace> Places(CyclesRead read)", model)
        places = model.split("public static IReadOnlyList<CyclePlace> Places(CyclesRead read)")[1].split("    // What a pane says")[0]
        for word in ("Before", "After", "pane", "Random", "DateTime"):
            self.assertNotIn(word, places, word)
        self.assertEqual(panel.count("CyclesTool.Places("), 1)
        self.assertIn("IReadOnlyList<CyclePlace> places = CyclesTool.Places(read);", panel)
        self.assertIn("var row = new HBoxContainer { Name = PanesName };", panel)
        self.assertIn("foreach ((CyclesPane pane, string word) in CyclesTool.Panes)", panel)
        self.assertIn("column.AddChild(new CyclesPaneView(pane, read, places, tokens) { Name = PaneName(pane) });", panel)

    def test_only_operation_draws_arrows_and_they_are_chrome_lines(self):
        model, panel = text(self.MODEL), text(self.PANEL)
        self.assertIn("if (pane != CyclesPane.Operation) return arrows;", model)
        self.assertIn("Arrows = CyclesTool.Arrows(read, pane);", panel)
        self.assertIn('foreach ((int from, int to) in Arrows) InstrumentGlyphs.Arrow(this, at[from], at[to], "arrow.operation", t);', panel)
        self.assertEqual(self.code(panel).count("InstrumentGlyphs.Arrow("), 1)
        # The placeholder instrument exists, and nothing here reaches the scene, the core or a view.
        self.assertIn('("arrow", "arrows", PlaceholderForm.Arrow, new[] { ("state", "S"), ("operation", "O") }),',
                      text(LAB / "app" / "Chrome" / "Model" / "InstrumentPlaceholders.cs"))
        for word in ("ViewFrame", "Camera", "Node3D", "SubViewport", "ArrowLayer", "Renderer", "Bridge"):
            self.assertNotIn(word, self.code(panel), word)

    def test_the_tool_reads_and_changes_nothing(self):
        model, panel, solve = self.code(text(self.MODEL)), self.code(text(self.PANEL)), text(self.SOLVE)
        for word in ("using Godot", "Commit", "Stage", "Preview(", ".Select(\"", "SetTarget", "Revision", "Enqueue", "Rank", "OrderByDescending"):
            self.assertNotIn(word, model, word)
        self.assertIn("MouseFilter = MouseFilterEnum.Ignore;", panel)
        for word in ("LineEdit", "TextEdit", "GuiInput", "_Input(", "_UnhandledInput("):
            self.assertNotIn(word, panel, word)
        # The host's part: the panel's only word is its orbit, and the Library's selection is read.
        self.assertIn("public CyclesShown CyclesNow() => CyclesTool.For(Library, Demo.State, cyclesOrbit);", solve)
        used = solve.split("public void ToolUsed(string panel, string widget, string value)")[1].split("    // The scripts host mounts")[0]
        self.assertEqual(used.count(" = "), 1)
        self.assertIn("cyclesOrbit = orbit;", used)
        self.assertNotIn("Library.Select", solve.split("public CyclesShown CyclesNow()")[1].split("public void PreviewMacro")[0])

    def test_unknown_is_never_zero_and_a_bad_read_is_refused(self):
        model = text(self.MODEL)
        self.assertIn("if (sample < 0 || SampleCheck.Reduce(word) is not { } twists || SampleCheck.Effects(word) is not { } effects) return null;", model)
        self.assertIn('public static string NotCovered(int orbit) => "the read does not cover " + OrbitAtlas.Name(orbit) + ": unknown";', model)
        self.assertIn('public const string UnknownPiece = "?";', model)
        self.assertIn("if (state != null && state.Residuals.TryGetValue(orbit, out OrbitResidual? residual) && residual.Known)", model)
        self.assertIn('if (Cycles.Count == 0) return "No piece of " + OrbitAtlas.Name(Orbit) + " goes to another slot"', model)
        self.assertIn("public string? Refusal => Tool.Refusal() ?? Read?.Problem() ?? (Read == null ? Why ?? CyclesTool.NoRead : null);", model)
        self.assertIn("public CyclesRead? Drawn => Refusal == null ? Read : null;", model)
        self.assertIn('" not shown");', model)
        # The sample read moves what the sample check counts, so it agrees with the effect signature.
        self.assertIn("int total = SampleCheck.Totals[sample], moved = effects[sample].Moved;", model)
        self.assertIn("public const string Mark = SampleCheck.Mark;", model)

    def test_the_tool_ships_with_its_class_and_record_and_mounts_as_a_programs_panel(self):
        model, host, solve = text(self.MODEL), text(self.HOST), text(self.SOLVE)
        self.assertIn("public static readonly ToolDeclaration Declared = new(Name, BoundaryClass.Analysis, SamplePrinciple);", model)
        self.assertIn('public const string PanelId = "tools.cycles", Name = "Cycles", Program = "built-in";', model)
        self.assertIn("        if (toolSpec?.Invoke(id) is { } tool) return tool;\n", host)
        self.assertIn("builtIn ? AuthorClass.BuiltIn : AuthorOf(Spec(id)?.Program)", host)
        self.assertIn("if (toolSpec?.Invoke(panel) != null) { toolUsed?.Invoke(panel, widget, value); ToolChanged(panel); return; }", host)
        # A tool's panel alone is drawn again when the state or the Library changes.
        changed = host.split("public void ToolChanged(string panel)")[1].split("    public bool Mount(string panel)")[0]
        self.assertIn("host.Take(Spec(panel)); host.Refresh();", changed)
        self.assertNotIn("ShowSlots", changed)
        self.assertIn("scripts.HostTools(ToolPanel, ToolUsed);", solve)
        self.assertIn("            scripts.ToolChanged(CyclesTool.PanelId);\n", solve)
        self.assertIn("        Demo.Changed += Follow; Library.Changed += Follow;\n", solve)
        for frame in ("LabFrame.cs", "SampleMount.cs"):
            self.assertRegex(text(LAB / "app" / "Live" / frame), r"\b[Ss]olve\.MountTools\([Ss]cripts\);")
        self.assertIn("case CyclesWidget cycles:", text(LAB / "app" / "Chrome" / "Ui" / "ScriptWidgets.cs"))
        # The default screens hold no Cycles panel: it shows only where it is mounted.
        self.assertNotIn("tools.cycles", text(LAB / "data" / "design" / "workspaces.json"))

    def test_the_cycles_script_and_its_expectation(self):
        b = imported("d03_b")
        script = json.loads(text(SHELL / "d02_scripts" / "d03-b-cycles.json"))
        self.assertEqual(script["name"], b.CYCLES)
        steps = ["start"] + [f"wait {step['wait_ms']} ms" if "wait_ms" in step else f"click {step['click_control']}" if "click_control" in step
                             else " ".join(filter(None, ("command", step["command"], step.get("argument")))) for step in script["steps"]]
        self.assertEqual(steps, b.CYCLES_STEPS)
        self.assertIn(b.CYCLES, b.IN_SAMPLE_MODE)
        self.assertNotIn(b.CYCLES, b.ON_FIXTURE)
        self.assertIs(b.EXPECT[b.CYCLES], b.expect_cycles)
        # The script's names and the expectation's words are the panel's, the model's and the sample's.
        model, panel = text(self.MODEL), text(self.PANEL)
        self.assertIn(f'PanelId = "{b.CYCLES_PANEL}", Name = "{b.CYCLES_NAME}"', model)
        self.assertIn('public static string OrbitName(int orbit) => "CyclesOrbit_" + OrbitAtlas.Name(orbit);', panel)
        self.assertIn(f'public const string Legend = "{b.CYCLES_LEGEND}";', model)
        self.assertIn(f'public const string Mark = "{b.CYCLES_MARK}";', text(LAB / "app" / "Chrome" / "Model" / "SampleCheck.cs"))
        self.assertIn("public static readonly IReadOnlyList<int> RailOrbits = Array.AsReadOnly(new[] { 34, 28, 11, 17, 33 });",
                      text(LAB / "app" / "Chrome" / "Model" / "SampleCheck.cs"))
        self.assertEqual(b.CYCLES_ORBITS, [f"O{orbit:02d}" for orbit in sorted((34, 28, 11, 17, 33))])
        slot = "panel:slot.1"
        head = [[slot, b.CYCLES_NAME]]
        buttons = [[slot, orbit] for orbit in b.CYCLES_ORBITS]
        end = [[slot, b.CYCLES_DECLARATION]]
        zero = head + [[slot, f"{b.PREVIEW_MACRO} on O11"]] + buttons + [[slot, "8 pieces in 3 cycles: 1 of length 2, 2 of length 3" + b.CYCLES_MARK]] \
            + [[slot, word] for word in b.CYCLES_PANES] + [[slot, "Cycle 1: (85 91 97)"], [slot, "Cycle 2: (1 2 3)"], [slot, "Cycle 3: (7 8)"],
                                                          [slot, b.CYCLES_LEGEND]] + end
        six = head + [[slot, b.CYCLES_SIX[0]]] + buttons + [[slot, b.CYCLES_SIX[1]]] + [[slot, word] for word in b.CYCLES_PANES] \
            + [[slot, f"Cycle {i + 1}: ({3 * i + 10} {3 * i + 11} {3 * i + 12})"] for i in range(4)] + [[slot, b.CYCLES_LEGEND]] + end
        locked = head + [[slot, b.CYCLES_LOCKED[0]]] + buttons + [[slot, b.CYCLES_LOCKED[1]]] + end
        shown = {2: zero, 3: six, 4: locked}

        def dumps(change=None):
            out = [{"do": do, "sample": True, "errors": {"count": 0, "failures": 0}, "d03": {"sample_preview": None},
                    "lines": [["frame", "Ready"], ["panel:library", "Cycles"]] + [list(line) for line in shown.get(i, [])]}
                   for i, do in enumerate(b.CYCLES_STEPS)]
            if change:
                change(out)
            return out

        self.assertEqual(b.expect_cycles(dumps(), {}, None), [])

        def drop(i, line): return lambda out: out[i]["lines"].remove([slot, line])
        def put(i, at, line): return lambda out: out[i]["lines"].__setitem__(out[i]["lines"].index([slot, at]), [slot, line])
        for name, change in (("early", lambda out: out[1]["lines"].extend(six)), ("stays", lambda out: out[5]["lines"].extend(locked)),
                             ("no button", drop(2, "O17")), ("no declaration", drop(3, b.CYCLES_DECLARATION)),
                             ("other operation", put(2, f"{b.PREVIEW_MACRO} on O11", "Swap pair B on O11")),
                             ("other orbit", put(3, b.CYCLES_SIX[0], f"{b.PREVIEW_MACRO} on O11")),
                             ("other count", put(3, b.CYCLES_SIX[1], "9 pieces in 3 cycles: 3 of length 3" + b.CYCLES_MARK)),
                             ("no pane", drop(3, "Operation")), ("a slot twice", put(3, "Cycle 2: (13 14 15)", "Cycle 2: (10 14 15)")),
                             ("a cycle short", put(3, "Cycle 4: (19 20 21)", "Cycle 4: (19 20)")), ("no legend", drop(3, b.CYCLES_LEGEND)),
                             ("unknown as zero", put(4, b.CYCLES_LOCKED[1], "unknown")),
                             ("panes at zero", lambda out: out[4]["lines"].append([slot, "Before"])),
                             ("a preview", lambda out: out[3]["d03"].update(sample_preview={"id": 1})),
                             ("an error", lambda out: out[4]["errors"].update(count=1)),
                             ("outside", lambda out: out[0].update(sample=False))):
            self.assertEqual(len(b.expect_cycles(dumps(change), {}, None)), 1, name)
        self.assertEqual(len(b.expect_cycles(dumps()[:-1], {}, None)), 1)

    def test_console_and_look_lab_checks_carry_b13(self):
        name = "D03B13CyclesSharesOneLayoutAndOnlyOperationDrawsArrows"
        self.assertIn(f"(nameof({name}), {name})", text(LAB / "tests" / "D03BTests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiB.cs")
        self.assertIn("        CyclesDrawsThreePanesOnOneLayout(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_CYCLES panes=" + panes.Count + " arrows=" + panes[1].Arrows.Count + " cycles=" + read.Cycles.Count);', lane)


class B14Tools(unittest.TestCase):
    """B14 (ADR-D01.76; ADR-D01.61; ADR-D01.70; D03-S-17, D03-S-02, D03-S-13): Residuals, Protection check, Macro
    facts, Compare macros and Structure, on sample results. The behaviour is the console test's (D03B14*), the Look
    Lab check's and the window script's; these pin the five tools and their classes, that each fills a slot of the
    one slot model on the session's one release sequence, the one effect signature, that the tools read and rank
    nothing, that unknown is never zero, how the panels mount, and the script's expectation."""

    MODEL = LAB / "app" / "Chrome" / "Model" / "BuiltInTools.cs"
    PANEL = LAB / "app" / "Chrome" / "Ui" / "ToolPanel.cs"
    SOLVE = LAB / "app" / "Live" / "LabSolve.cs"

    code = staticmethod(B13Cycles.code)

    def test_the_five_tools_with_their_classes_and_records(self):
        model = text(self.MODEL)
        for row in ('(BuiltInTool.Residuals, "Residuals", "tools.residuals", BoundaryClass.Analysis),',
                    '(BuiltInTool.ProtectionCheck, "Protection check", "tools.protection-check", BoundaryClass.Protection),',
                    '(BuiltInTool.MacroFacts, "Macro facts", "tools.macro-facts", BoundaryClass.Analysis),',
                    '(BuiltInTool.CompareMacros, "Compare macros", "tools.compare-macros", BoundaryClass.Analysis),',
                    '(BuiltInTool.Structure, "Structure", "tools.structure", BoundaryClass.Analysis),'):
            self.assertIn(row, model)
        self.assertIn("public enum BuiltInTool { Residuals, ProtectionCheck, MacroFacts, CompareMacros, Structure }", model)
        # A tool without its class or its record is refused before it reads anything.
        run = model.split("public string? Run(BuiltInTool kind, SolvingState state, LibraryModel library)")[1].split("    // The state or the Library changed")[0]
        self.assertIn("string? refused = declared[kind].Refusal();", run)
        self.assertLess(run.index("declared[kind].Refusal()"), run.index("Result(kind, state, library)"))
        # With Setup search and Cycles they are the Library's seven built-in tools.
        library = text(LAB / "app" / "Chrome" / "Model" / "Library.cs")
        for name in ("Residuals", "Protection check", "Macro facts", "Compare macros", "Structure", "Setup search", "Cycles"):
            self.assertIn(f'R("{name}", LibraryKind.BuiltInTool, "a shipped tool")', library)
        self.assertEqual(library.count("LibraryKind.BuiltInTool, "), 7)

    def test_each_tool_fills_a_slot_of_the_slot_model_on_one_release_sequence(self):
        model, panel, solve = text(self.MODEL), text(self.PANEL), text(self.SOLVE)
        self.assertIn("public BuiltInTools Tools => tools ??= new BuiltInTools(Setup.Releases);", solve)
        self.assertIn("            slots[kind] = new ToolSlot(panel); declared[kind] = declare?.Invoke(kind) ?? Declared(kind);\n", model)
        run = model.split("public string? Run(BuiltInTool kind, SolvingState state, LibraryModel library)")[1].split("    // The state or the Library changed")[0]
        for line in ("long release = releases.Next();", "slot.Request(release, digest, parameters);", "slot.Finish(new ToolResult(release, digest, parameters, JobEnd.Completed,",
                     "slot.Refuse(refused ?? "):
            self.assertIn(line, run)
        self.assertIn("slot.Invalidate(now);", model)
        # No slot state, word or glyph of its own: the panel draws the slot with the slot box.
        for word in ("enum SlotState", "class ToolSlot", "DrawGlyph"):
            self.assertNotIn(word, model + panel, word)
        self.assertIn("head.AddChild(new ToolSlotBox(shown.Slot, shown.Name, null, tokens, () => Shown.Word));", panel)
        # A panel that is drawn again leaves no handler on the tool's slot.
        self.assertIn("public override void _Notification(int what) { if (what == NotificationPredelete) Slot.Changed -= changed; }",
                      text(LAB / "app" / "Chrome" / "Ui" / "ToolSlotBox.cs"))

    def test_one_effect_signature(self):
        model, panel = self.code(text(self.MODEL)), self.code(text(self.PANEL))
        self.assertEqual(model.count("LibraryModel.Signature("), 2)
        self.assertIn("signatures.Add((macro!.Name, LibraryModel.Signature(macro.Word, state.Atlas.StageOrder)));", model)
        self.assertIn("row.AddChild(SessionWidgets.Signature(tokens(), signature, macro));", panel)
        for word in ("new EffectSignature", "SignatureMarks(", "_Draw"):
            self.assertNotIn(word, model + panel, word)

    def test_the_tools_read_and_rank_nothing(self):
        b = imported("d03_b")
        model, panel, solve = self.code(text(self.MODEL)), self.code(text(self.PANEL)), text(self.SOLVE)
        for word in ("using Godot", "Commit", ".Select(\"", "library.Select(", "SetTarget", "Enqueue", "Rank", "OrderByDescending", "NextState", "Preview(",
                     "StageMacro", "Undo", "Redo", "Apply("):
            self.assertNotIn(word, model, word)
        for word in ("LineEdit", "TextEdit", "GuiInput", "_Input(", "_UnhandledInput(", "Demo", ".Run("):
            self.assertNotIn(word, panel, word)
        # The result's lines hold no ranking word, and the orbits are in orbit-id order.
        result = model.split("private (IReadOnlyList<string>? Lines, int Examined, string? Why) Result(")[1].split("private static (int Reduced")[0]
        for word in b.TOOLS_NO_RANKING:
            self.assertNotIn(word, result.lower(), word)
        self.assertIn(".OrderBy(o => o.Orbit).ToArray());", model)
        # The host's part: Run, and the macro to compare with. Neither changes the Library's selection or the state.
        used = solve.split("public void ToolUsed(string panel, string widget, string value)")[1].split("    // The scripts host mounts")[0]
        self.assertIn("if (value == BuiltInTools.RunWord) Tools.Run(kind, Demo.State, Library);", used)
        self.assertIn("Tools.Compare(value.Substring(BuiltInTools.WithPrefix.Length), Library); Tools.Follow(Demo.State, Library);", used)
        for word in ("Library.Select", "Demo.Next", "session.", "Stage"):
            self.assertNotIn(word, used, word)

    def test_unknown_is_never_zero_and_a_refusal_is_no_result(self):
        b = imported("d03_b")
        model = text(self.MODEL)
        self.assertIn(f'public const string OtherOrbits = "{b.TOOLS_UNKNOWN}";', model)
        self.assertEqual(model.count("lines.Add(OtherOrbits); lines.Add(SampleCheck.Mark.Trim());"), 2)
        self.assertIn("lines.AddRange(orbits.Select(o => LogView.OrbitWords(o.Orbit, o.Residual)).Where(words => words != null)!);", model)
        self.assertIn(f'public const string NeedsOther = "{b.TOOLS_NEEDS_OTHER}";', model)
        self.assertIn("if (check.Status == PreviewStatus.Refused) return (null, 0, check.Reason ?? SampleCheck.NotTwists);", model)
        self.assertIn("if (Second(library, macro) is not { } other) return (null, \"\", NeedsOther);", model)
        # A macro is never compared with itself.
        self.assertIn("record.Name == Other && record.Name != first.Name", model)

    def test_the_panels_mount_as_a_programs_panel_does(self):
        solve = text(self.SOLVE)
        self.assertIn(': BuiltInTools.Of(id) is { } kind ? new ToolWidget(ToolWidgetId, "", Tools.Shown(kind, Demo.State, Library)) : null;', solve)
        self.assertIn("            foreach ((_, _, string panel, _) in BuiltInTools.Table) scripts.ToolChanged(panel);\n", solve)
        self.assertIn("            Tools.Follow(Demo.State, Library);\n", solve)
        widgets = text(LAB / "app" / "Chrome" / "Ui" / "ScriptWidgets.cs")
        self.assertIn("case ToolWidget tool:", widgets)
        self.assertIn("panel.Run += () => changed(tool.Id, BuiltInTools.RunWord);", widgets)
        self.assertIn("panel.OtherChosen += macro => changed(tool.Id, BuiltInTools.WithPrefix + macro);", widgets)
        # The default screens hold no tool's panel: one shows only where it is mounted.
        self.assertNotIn('"tools.', text(LAB / "data" / "design" / "workspaces.json"))

    def test_the_tools_script_and_its_expectation(self):
        b = imported("d03_b")
        script = json.loads(text(SHELL / "d02_scripts" / "d03-b-tools.json"))
        self.assertEqual(script["name"], b.TOOLS)
        steps = ["start"] + [f"wait {step['wait_ms']} ms" if "wait_ms" in step else f"click {step['click_control']}" if "click_control" in step
                             else " ".join(filter(None, ("command", step["command"], step.get("argument")))) for step in script["steps"]]
        self.assertEqual(steps, b.TOOLS_STEPS)
        self.assertIn(b.TOOLS, b.IN_SAMPLE_MODE)
        self.assertNotIn(b.TOOLS, b.ON_FIXTURE)
        self.assertIs(b.EXPECT[b.TOOLS], b.expect_tools)
        # The script's names and the expectation's words are the panel's and the model's.
        model, panel = text(self.MODEL), text(self.PANEL)
        for name, panel_id in b.TOOLS_PANELS.items():
            self.assertIn(f'"{name}", "{panel_id}", BoundaryClass.', model)
        self.assertIn('RunName = "ToolRun"', panel)
        self.assertIn("""public static string OtherName(string macro) => "ToolOther_" + macro.Replace(' ', '_');""", panel)
        self.assertIn('Button run = ChromeWidgets.Tool("Run", BuiltInTools.RunTip(shown.Name)); run.Name = RunName;', panel)
        for word in ('SlotState.Empty => ("not run", mark),', 'SlotState.Stale => ("stale", mark),', 'SlotState.Pending => ("pending", mark),',
                     'SlotState.Ready => (LogCompare.Count(slot.Result?.Lines?.Count ?? 0, "line"), mark),'):
            self.assertIn(word, model)
        self.assertEqual(b.TOOLS_MARK, b.CYCLES_MARK.strip())
        slot = "panel:slot.1"

        def shown(name, word, result=(), others=(), macros=()):
            return [[slot, name], [slot, name], [slot, word], [slot, "Run"]] + ([[slot, "with"]] + [[slot, other] for other in others] if others else []) \
                + [[slot, line] for line in result] + [[slot, macro] for macro in macros] + [[slot, b.TOOLS_DECLARATION[name]]]

        facts = [b.TOOLS_FACTS_HEAD, "O11: 8 of 3600 pieces moved", "O17: no piece moved", "O28: 12 of 1440 pieces moved", "O33: 8 of 2400 pieces moved",
                 "O34: 8 of 120 pieces moved", b.TOOLS_UNKNOWN, b.TOOLS_MARK]
        compare = [b.TOOLS_COMPARE_HEAD, "Twists: 4 and 3", "O11: 8 and 10 pieces moved", "O17: no piece moved by either", "O28: 12 and 6 pieces moved",
                   "O33: 8 and 10 pieces moved", "O34: 8 and 10 pieces moved", "Effect signatures: different in 1 orbit", b.TOOLS_UNKNOWN, b.TOOLS_MARK]
        self.assertEqual((len(facts), len(compare), len(b.TOOLS_PROTECTION_LINES)), (8, 10, 2))
        one, two = [b.PREVIEW_MACRO], [b.PREVIEW_MACRO, b.TOOLS_OTHER]
        panels = {2: shown(b.TOOLS_FACTS, "not run", macros=one), 3: shown(b.TOOLS_FACTS, "8 lines", facts, macros=one),
                  5: shown(b.TOOLS_COMPARE, "not run", others=b.TOOLS_OTHERS, macros=one),
                  6: shown(b.TOOLS_COMPARE, b.TOOLS_NEEDS_OTHER, others=b.TOOLS_OTHERS, macros=one),
                  7: shown(b.TOOLS_COMPARE, "stale", others=b.TOOLS_OTHERS, macros=two),
                  8: shown(b.TOOLS_COMPARE, "10 lines", compare, others=b.TOOLS_OTHERS, macros=two),
                  10: shown(b.TOOLS_PROTECTION, "not run", macros=one),
                  11: shown(b.TOOLS_PROTECTION, "2 lines", b.TOOLS_PROTECTION_LINES, macros=one)}
        self.assertEqual(sorted(panels), sorted(b.TOOLS_SHOWN))

        def dumps(change=None):
            out = [{"do": do, "sample": True, "errors": {"count": 0, "failures": 0}, "d03": {"sample_preview": None},
                    "lines": [["frame", "Ready"], ["panel:library", "Macro facts"], ["panel:library", "Compare macros"]] + [list(line) for line in panels.get(i, [])]}
                   for i, do in enumerate(b.TOOLS_STEPS)]
            if change:
                change(out)
            return out

        self.assertEqual(b.expect_tools(dumps(), {}, None), [])

        def drop(i, line): return lambda out: out[i]["lines"].remove([slot, line])
        def put(i, at, line): return lambda out: out[i]["lines"].__setitem__(out[i]["lines"].index([slot, at]), [slot, line])
        for name, change in (("early", lambda out: out[1]["lines"].extend(panels[2])), ("stays", lambda out: out[4]["lines"].extend(panels[3])),
                             ("two tools", lambda out: out[6]["lines"].extend([["panel:slot.2", b.TOOLS_FACTS]])),
                             ("no run", drop(2, "Run")), ("no declaration", drop(3, b.TOOLS_DECLARATION[b.TOOLS_FACTS])),
                             ("another class", put(11, b.TOOLS_PROTECTION_DECLARATION, b.CYCLES_DECLARATION)),
                             ("a result before the run", lambda out: out[2]["lines"].append([slot, b.TOOLS_FACTS_HEAD])),
                             ("ran without a word", put(3, "8 lines", "not run")), ("two words", lambda out: out[3]["lines"].append([slot, "stale"])),
                             ("an orbit short", drop(3, "O34: 8 of 120 pieces moved")), ("unknown as untouched", drop(3, b.TOOLS_UNKNOWN)),
                             ("zero for the locked orbit", put(3, "O17: no piece moved", "O17: 2 of 1440 pieces moved")),
                             ("no signature's macro", lambda out: out[3]["lines"].remove([slot, b.PREVIEW_MACRO])),
                             ("no others", drop(5, "Orient twin")), ("ran with one macro", put(6, b.TOOLS_NEEDS_OTHER, "10 lines")),
                             ("a result with one macro", lambda out: out[6]["lines"].append([slot, b.TOOLS_COMPARE_HEAD])),
                             ("not stale", put(7, "stale", b.TOOLS_NEEDS_OTHER)), ("other macros", put(8, b.TOOLS_COMPARE_HEAD, f"{b.PREVIEW_MACRO} and Orient twin")),
                             ("two signature lines", lambda out: out[8]["lines"].append([slot, "Effect signatures: equal"])),
                             ("orbits out of order", lambda out: (out[8]["lines"].remove([slot, "O34: 8 and 10 pieces moved"]),
                                                                  out[8]["lines"].insert(3, [slot, "O34: 8 and 10 pieces moved"]))),
                             ("ranks", lambda out: out[8]["lines"].append([slot, f"{b.PREVIEW_MACRO} is the shorter one"])),
                             ("protection short", drop(11, b.TOOLS_PROTECTION_LINES[1])),
                             ("protection before the run", lambda out: out[10]["lines"].append([slot, b.TOOLS_PROTECTION_LINES[0]])),
                             ("a preview", lambda out: out[3]["d03"].update(sample_preview={"id": 1})),
                             ("an error", lambda out: out[8]["errors"].update(failures=1)),
                             ("outside", lambda out: out[0].update(sample=False))):
            self.assertEqual(len(b.expect_tools(dumps(change), {}, None)), 1, name)
        self.assertEqual(len(b.expect_tools(dumps()[:-1], {}, None)), 1)

    def test_console_and_look_lab_checks_carry_b14(self):
        name = "D03B14EachBuiltInToolFillsItsSlotAndOnlyReads"
        self.assertIn(f"(nameof({name}), {name})", text(LAB / "tests" / "D03BTests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiB.cs")
        self.assertIn("        EachToolFillsItsSlotInItsPanel(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_TOOLS tools=" + results + " signatures=" + signatures);', lane)


class B15Promote(unittest.TestCase):
    """B15 (ADR-D01.11, .69; D03-P-21): Promote saves the preview as a macro. The behaviour is the console test's
    (D03B15PromoteSavesThePreviewsWordAsAMacro) and the Look Lab check's; these pin the row's note in the table, the
    model's rule, the host's arm and its state before the press, the bar's name field and the step's record."""

    def test_saving_does_not_select_insert_or_execute(self):
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        row = table["macro.save"]
        self.assertEqual((row["label"], row["key_0_4"], row["arguments"]), ("Save as macro", None, {"word": "WordRef", "name": "Text"}))
        self.assertTrue(row["note"].startswith("Saving does not select, insert or execute."))
        model = text(LAB / "app" / "Chrome" / "Model" / "Library.cs")
        save = model[model.index("    public string? Save(string? name"):model.index("    public bool Unsave(string? name)")]
        self.assertIn("        if (word == null || word.Count == 0) return NoWord;\n        if (NameReason(name) is { } why) return why;\n", save)
        self.assertIn("saved.Add(name.Trim()); folded.Remove(BranchOf(LibraryKind.Macro));", save)
        for word in ("Selected", "Filter", "Insert"):
            self.assertNotIn(word, save)
        self.assertIn('    public const string SaveRow = "macro.save";\n', model)
        self.assertIn("        if (name == null || !saved.Remove(name.Trim()) || Find(name) is not { } record) return false;\n", model)
        # The sample's shipped list is never the Library's own list.
        self.assertIn("        this.records = (records ?? Sample).ToList();\n", model)
        self.assertNotIn("Records = records ?? Sample;", model)

    def test_the_sample_saves_the_pending_previews_word(self):
        solve = text(LAB / "app" / "Live" / "LabSolve.cs")
        self.assertIn("        LibraryModel.SaveRow or SetupSearch.Search or SetupSearch.Use;\n", solve)
        self.assertIn('    public const string NoPreview = "there is no preview to save", WholeRepair = "a whole repair is not saved as a macro";\n', solve)
        reason = solve[solve.index("    public string? SaveReason(string? name)"):]
        reason = reason[:reason.index("    };") + 6]
        # A preview that is not ready is refused before the name is read (the read of the wave's first part), and a
        # name of spaces alone is no name: the row is open and asks for one.
        arms = ("        null => NoPreview,\n", "        { WholeOnly: true } => WholeRepair,\n", "        { Moves.Count: 0 } => LibraryModel.NoWord,\n",
                "        { Status: not PreviewStatus.Ready } unready => NotReady(unready),\n",
                "        _ => string.IsNullOrWhiteSpace(name) ? null : Library.NameReason(name),\n")
        for arm in arms:
            self.assertIn(arm, reason)
        self.assertEqual(sorted(arms, key=reason.index), list(arms))
        self.assertIn('    public static string NotReady(Preview preview) => $"the preview is {SessionWidgets.Status[preview.Status].Text}, '
                      'and only a ready preview is saved as a macro";\n', solve)
        self.assertIn('why ??= Library.Save(argument, kept!.Moves, $"saved from preview #{kept.Id} ({kept.Source})", kept.Provenance);', solve)
        # The row with no name asks for one in the bar and saves nothing; after a save the host lets the field go.
        self.assertIn("if (why == null && string.IsNullOrWhiteSpace(argument)) { session.Bar.AskName(); return true; }", solve)
        save = solve[solve.index("            case LibraryModel.SaveRow:"):solve.index('            case "macro.filter":')]
        self.assertLess(save.index("session.Bar.AskName()"), save.index("Library.Save("))
        self.assertIn("                    session.Bar.LetNameGo();\n", save)
        # The saved row shows in the Library's dock, over the fold in a window that folds the dock to its rail (the
        # solve test's chrome lane plays in one): the frame's Reveal, not a plain open.
        self.assertIn('if (frame.Reveal(DockSide.Left, "library")) frame.Flush();', save)
        self.assertNotIn("ShowDock(DockSide.Left", solve)
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("    public bool Reveal(DockSide side, string id)\n", frame)
        self.assertIn("        if (!Model.FocusMode && dock.Open == id && (!folded || dock.Revealed == id || Sizes.Pinned(Workspace, id)) && !away.Contains(side)) return false;\n", frame)
        self.assertIn('"in a narrow window the saved macro\'s row is not shown over the fold"', text(LAB / "app" / "Live" / "D03UiB.cs"))
        # Both hosts read the row's state before the press.
        self.assertIn("        LibraryModel.SaveRow => Solve.SaveReason(argument),\n", text(LAB / "app" / "Live" / "SampleMount.cs"))
        lab = text(LAB / "app" / "Live" / "LabFrame.cs")
        self.assertIn("            LibraryModel.SaveRow => Solves.TryGetValue(frame, out LabSolve? surface) ? surface.SaveReason(argument) : NotInSample,\n", lab)
        # The lab's bar is not gated by the lab: its rows answer after the press, as before this step.
        self.assertNotIn("demo.Bar.Unavailable", lab)
        # The shell's own code names no macro.save: outside sample mode the row is a build gap.
        for path in sorted(PROJECT.rglob("*.cs")):
            self.assertNotIn('"macro.save"', text(path), path.name)
            self.assertNotIn("LibraryModel.SaveRow", text(path), path.name)

    def test_promote_asks_for_the_name_in_the_bar(self):
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        bar = panels[panels.index("public sealed partial class CommitBar"):panels.index("public sealed partial class PreviewPanel")]
        self.assertIn('    public const string PromoteField = "PromoteName";\n', bar)
        # Promote raises the row (A6 re-check N-7: a control sends a row and never acts by itself); the host asks for
        # the name through AskName, and Enter raises the row with the name. The field stays until the host lets it go.
        self.assertIn('row.AddChild(Gate(SessionWidgets.FaceTool(LibraryModel.SaveRow, "Promote: name this preview and save it as a macro", t, () => Send(LibraryModel.SaveRow)), LibraryModel.SaveRow));', bar)
        self.assertNotIn(", t, AskName)", bar)
        self.assertIn("        if (Model.Pending is { WholeOnly: false } p) { naming = p; named = \"\"; }\n", bar)
        self.assertIn("        if (naming != null && text.Trim() is { Length: > 0 } name) Safe.Raise(Command, LibraryModel.SaveRow, name);\n", bar)
        submit = bar[bar.index("    public void SubmitName(string text)"):bar.index("    public void LetNameGo()")]
        self.assertNotIn("naming = null", submit)
        self.assertIn('        if (!ReferenceEquals(naming, p)) { naming = null; named = ""; }\n', bar)
        self.assertIn("field.GuiInput += e => { if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { field.AcceptEvent(); Callable.From(LetNameGo).CallDeferred(); } };", bar)
        self.assertIn("MaxLength = LibraryModel.NameLength", bar)

    def test_the_checks_are_registered_and_the_step_is_recorded(self):
        self.assertIn("(nameof(D03B15PromoteSavesThePreviewsWordAsAMacro), D03B15PromoteSavesThePreviewsWordAsAMacro),", text(LAB / "tests" / "D03BTests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiB.cs")
        self.assertIn("        PromoteNamesAndSavesThePreview(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_PROMOTE records=" + solve.Library.Records.Count + " twists=" + saved.Word.Count);', lane)
        self.assertIn("            solve.Library.Unsave(name);\n", lane)
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**B15. Promote saves the preview as a macro.**"):framework.index("**B16. ")]
        for words in ("ADR-D01.11, .69; D03-P-21", "Saving does not select, insert or execute", "- **As built:**", "`lv7-macro` is built", "ref20", "the save has no undo"):
            self.assertIn(words, step)
        self.assertIn("| 71 | With `--d02 --sample`: select Three-cycle A in the Library and press Shift+Enter", framework)


class B16HistoryTools(unittest.TestCase):
    """B16 (ADR-D01.15; D03-P-27): the History dock's copy, save and replay. The behaviour is the console test's
    (D03B16HistoryEntriesAreAWordAndScriptText) and the Look Lab check's; these pin the draft row, the reference's
    spelling, the dock's three tools, the hosts' arms and the step's record."""

    def test_the_copy_row_is_a_draft_row_with_no_key(self):
        rows = {row["id"]: row for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]}
        row = rows["history.copy"]
        self.assertEqual((row["label"], row["kind"], row["contexts"], row["request"]), ("Copy history entries as script", "app", ["any"], "CR-D03-21"))
        self.assertIn("and changes nothing. Argument: history: and entry ids with commas between;", row["note"])
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertNotIn("history.copy", table)
        # ADR-D01 fixes no key for it, so none is bound, in the lab's key map or in a key set.
        for path in sorted((LAB / "data" / "design").rglob("*.json")):
            if "keymap" in path.name or path.parent.name == "keymaps":
                self.assertNotIn("history.copy", text(path), path.name)
        icons = json.loads(text(LAB / "data" / "design" / "icons.json"))["icons"]
        self.assertEqual((icons["history.copy"], icons["history.replay"]), ({"glyph": "copy", "fallback": "C"}, {"glyph": "repeat-2", "fallback": "R"}))
        self.assertEqual(json.loads(text(LAB / "data" / "design" / "command-icons.json"))["icons"]["history.copy"], "history.copy")
        # The lab's registry takes the one row from ADR-D03's file; the shell registers the file whole with D02 on.
        self.assertIn('        HistoryRows.AddDrafts(registry, File.ReadAllText(Path.Combine(folder, "command-rows-d03.json")));\n', text(LAB / "app" / "Live" / "LabFrame.cs"))
        # The lab takes the one row from the file by its id (A22 takes the palette's row the same way).
        search = text(LAB / "app" / "Chrome" / "Model" / "SetupSearch.cs")
        self.assertIn("    public static void AddDrafts(CommandRegistry registry, string d03Rows) => Take(registry, d03Rows, HistoryWord.CopyRow);\n", search)
        self.assertIn("Where(r => J.Text(r, \"id\") == id)", search)

    def test_a_reference_names_entries_of_the_line_in_their_order(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "Session.cs")
        word = model[model.index("public static class HistoryWord"):model.index("public sealed class MoveHistory")]
        for line in ('    public const string CopyRow = "history.copy";\n', '    public const string Prefix = "history:";\n',
                     '    public const string NoEntry = "it needs an entry of the move history, such as history:t-0001";\n',
                     '    public static string NoSuch(string id) => $"the move history has no entry {id}";\n',
                     "        return moves.Entries.Where(entry => ids.Contains(entry.Id)).ToArray();\n",
                     "        return ids.FirstOrDefault(id => moves.Entries.All(entry => entry.Id != id)) is { } missing ? NoSuch(missing) : null;\n",
                     '        $"# {entry.Id}: {entry.Name} ({entry.Origin}, {entry.Time})\\n" + string.Concat(entry.Moves.Select(move => move + ";\\n"));\n'):
            self.assertIn(line, word)
        # Reading only: the reference's class calls nothing that writes the history, and never looks into a kept branch.
        for writes in ("Commit(", "Undo(", "Redo(", "RollTo(", "StepBack(", ".Branches"):
            self.assertNotIn(writes, word)

    def test_an_open_entry_carries_three_tools_that_raise_rows(self):
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        dock = panels[panels.index("public sealed partial class HistoryPanel"):panels.index("    private static Control CursorLine")]
        self.assertIn("            if (!PlainList && IsOpen(entry.Id)) List.AddChild(EntryTools(t, entry));\n", dock)
        tools = dock[dock.index("    private Control EntryTools(TokenSet t, HistoryEntry entry)"):dock.index("    // A press raises its row when the host can carry it out")]
        for raised in ('t, () => Send(HistoryWord.CopyRow, word)), HistoryWord.CopyRow, word));', 't, () => Send(LibraryModel.SaveRow, word)), LibraryModel.SaveRow, word));',
                       't, () => Send("operation.preview", word)), "operation.preview", word));'):
            self.assertIn(raised, tools)
        self.assertEqual(tools.count("() =>"), 3)
        self.assertIn('PlaceholderText = "Macro name", MaxLength = LibraryModel.NameLength', tools)
        # The name is asked by the host and sent as the row's argument; the dock saves nothing by itself.
        self.assertIn('        if (Naming is { } ids && text.Trim() is { Length: > 0 } name) Send(LibraryModel.SaveRow, $"{HistoryWord.Prefix}{ids} {name}");\n', dock)
        self.assertIn('        if (Naming != null && command != LibraryModel.SaveRow) { Naming = null; named = ""; Refresh(); }\n', dock)
        self.assertIn('        if (!open.Add(entry)) { open.Remove(entry); if (NamingAt(entry)) { Naming = null; named = ""; } }\n', dock)
        self.assertIn('        if (Naming is { } asked && !NamesTheLine(asked)) { Naming = null; named = ""; }\n', dock)
        self.assertNotIn("Library.", dock.replace("LibraryModel.", ""))

    def test_the_sample_carries_out_the_three_rows(self):
        demo = text(LAB / "app" / "Live" / "LabDemo.cs")
        self.assertIn('"preview.side.next"\n        or HistoryWord.CopyRow;\n', demo)
        self.assertIn('            case "operation.preview" when HistoryWord.Names(argument): ReplayEntries(argument); break;\n            case "operation.preview":\n', demo)
        self.assertIn("            case HistoryWord.CopyRow: CopyEntries(argument); break;\n", demo)
        replay = demo[demo.index("    public void ReplayEntries(string? reference)"):demo.index("    // B16: the id of the dock panel that shows History")]
        self.assertIn('ShowChecked("preview " + name, "history " + HistoryWord.Said(entries), moves, SampleCheck.Check(moves),', replay)
        for writes in ("Moves.Commit(", "Preview.Take("):
            self.assertNotIn(writes, replay)
        copy = demo[demo.index("    public void CopyEntries(string? reference)"):demo.index("    // A host part that owns a preview's source rebuilds it itself")]
        self.assertIn("        else if (DisplayServer.HasFeature(DisplayServer.Feature.Clipboard)) DisplayServer.ClipboardSet(Copied);\n", copy)
        self.assertNotIn("Moves.Commit(", copy)
        solve = text(LAB / "app" / "Live" / "LabSolve.cs")
        self.assertIn("    public string? SaveReason(string? name) => HistoryWord.Names(name) ? SaveFromHistoryReason(name) : session.Preview.Pending switch\n", solve)
        save = solve[solve.index("            case LibraryModel.SaveRow when HistoryWord.Names(argument):"):solve.index("            case LibraryModel.SaveRow:\n")]
        self.assertLess(save.index("session.History.AskName(argument!); return true;"), save.index("Library.Save("))
        self.assertIn('why ??= Library.Save(given, word, $"saved from history {HistoryWord.Said(entries)}");', save)
        self.assertIn("                    session.History.LetNameGo();\n", save)
        # The name field and the saved row show over the fold in a narrow window (the frame's Reveal).
        self.assertIn("if (frame.Reveal(DockSide.Right, session.HistoryDock)) frame.Flush();", save)
        self.assertIn('if (frame.Reveal(DockSide.Left, "library")) frame.Flush();', save)
        # Both hosts read the rows' entries before the press, and the shell's sample dock is named to the session.
        mount = text(LAB / "app" / "Live" / "SampleMount.cs")
        for arm in ("        HistoryWord.CopyRow => Solve.CopyReason(argument),\n", '        "operation.preview" when HistoryWord.Names(argument) => Solve.ReplayReason(argument),\n',
                    "        Demo.HistoryDock = HistoryPanel;\n"):
            self.assertIn(arm, mount)
        lab = text(LAB / "app" / "Live" / "LabFrame.cs")
        for arm in ("            HistoryWord.CopyRow => Solves.TryGetValue(frame, out LabSolve? copying) ? copying.CopyReason(argument) : NotInSample,\n",
                    '            "operation.preview" when HistoryWord.Names(argument) => Solves.TryGetValue(frame, out LabSolve? replaying) ? replaying.ReplayReason(argument) : NotInSample,\n'):
            self.assertIn(arm, lab)
        # The shell's own code reads no entry of the sample's history: outside sample mode the row is the open solve's
        # (SolveHistory, K2 P4).
        for path in sorted(PROJECT.rglob("*.cs")):
            self.assertNotIn('"history.copy"', text(path), path.name)
            self.assertNotRegex(text(path), r"\bHistoryWord\b", path.name)

    def test_the_checks_are_registered_and_the_step_is_recorded(self):
        self.assertIn("(nameof(D03B16HistoryEntriesAreAWordAndScriptText), D03B16HistoryEntriesAreAWordAndScriptText),", text(LAB / "tests" / "D03BTests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiB.cs")
        self.assertIn("        HistoryEntriesCopySaveAndReplay(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_HISTORY_TOOLS copies=" + copies.Count + " saved=" + (solve.Library.Records.Count - records) + " twists=" + saved.Word.Count);', lane)
        self.assertIn("            solve.Library.Unsave(name); solve.Library.Unsave(both);\n", lane)
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**B16. The History dock's copy, save and replay.**"):framework.index("**A22. ")]
        for words in ("ADR-D01.15; D03-P-27", "- **As built:**", "`history.copy` is a draft row with no key", "CR-D03-21", "It never commits", "Different from the step's text",
                      "the save has no undo"):
            self.assertIn(words, step)
        self.assertIn("| CR-D03-21 | `history.copy`, \"Copy history entries as script\" (kind app)", framework)
        self.assertIn("| 72 | With `--d02 --sample`: open the sample's History dock and click an entry's header", framework)


class B17TimerRow(unittest.TestCase):
    """B17 (ADR-D01.71; D03-S-14): the Timer's one row. The clause gives the Timer cell one key to start or pause; the
    table has a row for each half, so the toggle is a draft row (CR-D03-23) with no key bound."""

    def good(self) -> list[dict]:
        b = imported("d03_b")
        times = ["0:00", "0:00", "0:00", "0:02", "0:02", "0:02", "0:02", "0:02", "0:02", "0:02"]
        return [{"do": do, "lines": [["frame", b.TIMER_REFUSED[8]]] if i == 8 else [["frame", "Ready"]],
                 "session": {"timer": {"cell": True, "running": runs, "text": time,
                                       "row": "session.timer.stop" if runs else "session.timer.start"}}}
                for i, (do, runs, time) in enumerate(zip(b.TIMER_STEPS, b.TIMER_RUNS, times))]

    def test_the_row_is_one_draft_row_with_no_key(self):
        rows = [row for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"] if row["id"] == "session.timer.toggle"]
        self.assertEqual(rows, [{"id": "session.timer.toggle", "label": "Start or pause timer", "kind": "workspace", "contexts": ["any"],
                                 "note": "Starts the timer when it is paused and pauses it when it runs, so that one key can carry both. "
                                         "The timer certifies nothing. Argument: none.", "request": "CR-D03-23"}])
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertNotIn("session.timer.toggle", table)
        # The two rows it stands for are the table's, of the same kind and context.
        for half in ("session.timer.start", "session.timer.stop"):
            self.assertEqual((table[half]["kind"], table[half]["contexts"]), (rows[0]["kind"], rows[0]["contexts"]))
        # No key: ADR-D01.71 says "one key" and names none, so neither key overlay binds the row.
        for keymap in sorted((LAB / "data" / "design").glob("keymap*.json")):
            self.assertNotIn("session.timer.toggle", text(keymap), keymap.name)
        self.assertIn("one key to start or pause", text(ROOT / "docs" / "architecture" / "1.0" / "design" / "adr" / "ADR-D01-rev4-solving-surface.md"))

    def test_the_model_and_the_shell_carry_it_out(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "SessionCells.cs")
        self.assertIn('public const string ToggleRow = "session.timer.toggle";', model)
        self.assertIn("        if (Running) Stop(now); else Start(now);\n        return Running;\n", model)
        session = text(PROJECT / "D02" / "ShellSession.cs")
        self.assertIn('"session.timer.toggle" or "session.practice" or "session.completion"));', session)
        arm = session[session.index('            case "session.timer.toggle":'):session.index('            case "session.practice":')]
        self.assertIn("                timer.Toggle(Now());\n                break;\n", arm)
        # The toggle has no refusal and says nothing, as a start or a pause that worked says nothing.
        self.assertNotIn("frame.Say", arm)
        # The cell's own button keeps the table's rows: it works where the draft rows are not registered.
        self.assertIn("key.Pressed += () => Safe.Raise(Command, timer.Row);", text(LAB / "app" / "Chrome" / "Ui" / "SessionCells.cs"))
        self.assertIn('public string Row => Running ? "session.timer.stop" : "session.timer.start";', model)

    def test_the_script_and_its_expectation(self):
        b = imported("d03_b")
        script = json.loads(text(SHELL / "d02_scripts" / "d03-b-timer.json"))
        self.assertEqual((script["name"], script["puzzle"], script["format"]), (b.TIMER, "jumble-off", "magic600-d02-script/1"))
        steps = ["start"] + [f"wait {step['wait_ms']} ms" if "wait_ms" in step else " ".join(filter(None, ("command", step["command"], step.get("argument"))))
                             for step in script["steps"]]
        self.assertEqual(steps, b.TIMER_STEPS)
        self.assertEqual(len(b.TIMER_RUNS), len(b.TIMER_STEPS))
        self.assertIn(b.TIMER, b.IN_SAMPLE_MODE)
        self.assertNotIn(b.TIMER, b.ON_FIXTURE)
        self.assertIs(b.EXPECT[b.TIMER], b.expect_timer_row)
        # The runner loads the sidecar by path, so its function is another load of the same code (see B3's test).
        run = imported("d02_run")
        registered_expect = run.EXPECT[b.TIMER]
        self.assertEqual((registered_expect.__name__, registered_expect.__module__), ("expect_timer_row", "m600_d03_b"))
        self.assertEqual(registered_expect.__code__.co_code, b.expect_timer_row.__code__.co_code)
        self.assertIn(b.TIMER, run.IN_SAMPLE_MODE)
        self.assertNotIn(b.TIMER, run.ON_FIXTURE)
        # D02's own timer script and its expectation are as they were: it clicks the cell's button.
        self.assertIsNot(run.EXPECT["timer"], registered_expect)
        self.assertEqual(run.TIMER_STEPS[2], "click TimerKey")
        # The refusals are the model's words, and the dump's timer object is the shell's.
        model = text(LAB / "app" / "Chrome" / "Model" / "SessionCells.cs")
        self.assertIn('public const string AlreadyRunning = "the timer is already running", AlreadyPaused = "the timer is already paused";',
                      model)
        self.assertEqual(b.TIMER_REFUSALS, ("the timer is already running", "the timer is already paused"))
        self.assertIn("if (Running) return AlreadyRunning;", model)
        self.assertIn("if (!Running) return AlreadyPaused;", model)
        dump = text(PROJECT / "D02" / "ShellSession.cs")
        for field in ('json.WriteBoolean("running", timer.Running);', 'json.WriteString("text", SessionTimer.Text(timer.Elapsed(Now())));',
                      'json.WriteString("row", timer.Row);'):
            self.assertIn(field, dump)
        self.assertEqual([b.timer_seconds(t) for t in ("0:00", "0:02", "1:04", "1:01:01", "0:60", "2", None, "1:2")],
                         [0, 2, 64, 3661, None, None, None, None])

        self.assertEqual(b.expect_timer_row(self.good(), {}, None), [])
        self.assertEqual(b.expect_timer_row(self.good(), {}, "wj-ia-300"), [])

        def fault(change) -> list[str]:
            dumps = self.good()
            change(dumps)
            return b.expect_timer_row(dumps, {}, None)
        self.assertTrue(fault(lambda d: d.pop())[0].startswith("the steps written were"))
        self.assertTrue(any("step 2: the timer should run" in p for p in fault(lambda d: d[2]["session"]["timer"].update(running=False))))
        self.assertTrue(any("step 4: the timer should be paused" in p for p in fault(lambda d: d[4]["session"]["timer"].update(row="session.timer.stop"))))
        self.assertTrue(any("step 9: the timer should be paused" in p for p in fault(lambda d: d[9]["session"]["timer"].update(running=True))))
        self.assertTrue(any("step 0: the timer should be paused" in p for p in fault(lambda d: d[0]["session"]["timer"].update(cell=False))))
        self.assertTrue(any("step 5: the timer should run" in p for p in fault(lambda d: d[5].pop("session"))))
        # The toggle is never refused: a refusal on the status line before the table's row is refused is a fault,
        # and so is that row running without its refusal.
        self.assertTrue(any("step 4: the frame says ['the timer is already paused']" in p
                            for p in fault(lambda d: d[4]["lines"].append(["frame", "the timer is already paused"]))))
        self.assertTrue(any("step 8: the frame says [] of the timer's refusals, not ['the timer is already running']" in p
                            for p in fault(lambda d: d[8].update(lines=[["frame", "Ready"]]))))
        # U-12: the refusal goes when the timer changes, so it is a fault beside the paused timer of the next step.
        self.assertTrue(any("step 9: the frame says ['the timer is already running'] of the timer's refusals, not []" in p
                            for p in fault(lambda d: d[9]["lines"].append(["frame", "the timer is already running"]))))
        session = text(PROJECT / "D02" / "ShellSession.cs")
        self.assertIn("timer.Changed += () => { if (GodotObject.IsInstanceValid(frame)) frame.Unsay(SessionTimer.IsRefusal); };", session)
        self.assertIn("public static bool IsRefusal(string notice) => notice is AlreadyRunning or AlreadyPaused;", model)
        # A refusal's word in a pane is not the status line's.
        self.assertEqual(fault(lambda d: d[3]["lines"].append(["pane:history", "the timer is already paused"])), [])
        # The time: it opens at zero, shows the run after the first pause, and never goes back.
        self.assertTrue(any("opens at [1, 0] seconds" in p for p in fault(lambda d: d[0]["session"]["timer"].update(text="0:01"))))
        self.assertTrue(any("shows 1 seconds after a 2.5 second run" in p
                            for p in fault(lambda d: [dump["session"]["timer"].update(text="0:01") for dump in d[3:]])))
        self.assertTrue(any("time went back" in p for p in fault(lambda d: d[6]["session"]["timer"].update(text="0:01"))))
        self.assertTrue(any("times do not read" in p for p in fault(lambda d: d[7]["session"]["timer"].update(text="soon"))))

    def test_the_checks_are_registered_and_the_step_is_recorded(self):
        self.assertIn("(nameof(D03B17TheTimersOneRowStartsAndPauses), D03B17TheTimersOneRowStartsAndPauses),", text(LAB / "tests" / "D03BTests.cs"))
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**B17. The Timer's one row.**"):framework.index("**C24. ")]
        for words in ("ADR-D01.71; D03-S-14", "- **As built:**", "`session.timer.toggle`", "CR-D03-23", "No key is bound", "`d03-b-timer`", "Not built"):
            self.assertIn(words, step)
        self.assertIn('| CR-D03-23 | `session.timer.toggle`, "Start or pause timer" (kind workspace)', framework)
        self.assertIn("| 78 | With `--d02 --sample`: open the finder and run \"Start or pause timer\"", framework)


if __name__ == "__main__":
    unittest.main()
