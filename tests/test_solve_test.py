"""ADR-D03, track E: the solve test's planting and driver (renderer/shell/solve_test.py; build framework, part 1, steps
E4 and E5). Every defect here is synthetic and written in the test: the sealed list never reaches the build.
Standard library only.
"""
import contextlib
import io
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "renderer" / "shell"))

import solve_test  # noqa: E402

DATA = ROOT / "tools" / "looklab" / "data"


def load(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


class Planting(unittest.TestCase):
    """E4 (row D03-T-03, the build half; PV-8): a defect is a change to the unit's own copy of the data."""

    def setUp(self):
        self.folder = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: __import__("shutil").rmtree(self.folder))

    def test_a_clean_run_copies_the_data_root_as_the_build_stages_it(self):
        self.assertEqual(solve_test.plant({"id": "u", "change": []}, self.folder), [])
        data = self.folder / solve_test.DATA
        self.assertEqual(sorted(p.name for p in data.iterdir()), ["design", "learn", "samples"])
        self.assertEqual((data / "design" / "command-table.json").read_bytes(),
                         (ROOT / "docs" / "progress" / "1.0" / "command-table.json").read_bytes())
        self.assertEqual((data / "design" / "glossary-terms.json").read_bytes(),
                         (ROOT / "docs" / "progress" / "1.0" / "glossary" / "terms.json").read_bytes())
        self.assertEqual((data / "learn" / "levels.json").read_bytes(), (DATA / "learn" / "levels.json").read_bytes())
        # Track J's harness-only files stay out, as the build leaves them out.
        names = [p.name.lower() for p in data.rglob("*")]
        self.assertFalse([n for n in names if n.startswith("defects") or n in ("j0-session.json", "j1-session.json")])

    def test_a_defect_changes_only_the_units_copy(self):
        keymap = DATA / "design" / "keymap.json"
        before = keymap.read_bytes()
        levels = load(DATA / "learn" / "levels.json")
        name = levels["levels"][3]["name"]
        defect = {"id": "synthetic-1", "change": [
            {"file": "learn/levels.json", "path": ["levels", 3, "name"], "op": "char", "at": 0, "to": "X"},
            {"file": "tools/looklab/data/learn/levels.json", "path": ["levels"], "op": "swap", "i": 1, "j": 2},
            {"file": "docs/progress/1.0/command-table.json", "path": ["commands", 0, "label"], "op": "set",
             "value": "Changed"},
        ]}
        changed = solve_test.plant(defect, self.folder)
        self.assertEqual(changed, ["design/command-table.json", "learn/levels.json"])
        data = self.folder / solve_test.DATA
        planted = load(data / "learn" / "levels.json")
        self.assertEqual(planted["levels"][3]["name"], "X" + name[1:])
        self.assertEqual([level["id"] for level in planted["levels"][1:3]], [levels["levels"][2]["id"], levels["levels"][1]["id"]])
        self.assertEqual(load(data / "design" / "command-table.json")["commands"][0]["label"], "Changed")
        # The repository and the files the defect did not name are untouched.
        self.assertEqual(keymap.read_bytes(), before)
        self.assertEqual(load(DATA / "learn" / "levels.json"), levels)
        self.assertEqual((data / "design" / "keymap.json").read_bytes(), before)

    def test_a_change_outside_the_data_root_or_one_that_changes_nothing_is_refused(self):
        for change in (
            {"file": "../../AGENTS.json", "path": ["x"], "op": "set", "value": 1},
            {"file": "renderer/shell/launch.py", "path": ["x"], "op": "set", "value": 1},
            {"file": "samples/census.6cs", "path": ["x"], "op": "set", "value": 1},
            {"file": "learn/levels.json", "path": ["marks", "open"], "op": "set", "value": "open"},
            {"file": "learn/levels.json", "path": ["levels", 99, "name"], "op": "set", "value": "x"},
            {"file": "learn/levels.json", "path": ["marks", "open"], "op": "explode"},
        ):
            with self.subTest(change=change), tempfile.TemporaryDirectory() as folder:
                with self.assertRaises(ValueError):
                    solve_test.plant({"id": "synthetic-2", "change": [change]}, Path(folder))

    def test_the_planted_copy_leaks_nothing(self):
        """D02's J0 rules: the folder's name and the copy's file names hold no leak word, and the defect's id and
        its fields never reach the copy."""
        defect = {"id": "fable-99", "by": "fable", "kind": "wrong default", "note": "a synthetic defect",
                  "change": [{"file": "learn/levels.json", "path": ["marks", "open"], "op": "set", "value": "shut"}]}
        solve_test.plant(defect, self.folder)
        data = self.folder / solve_test.DATA
        self.assertEqual(solve_test.leaks(data.name), [])
        self.assertEqual([p for p in data.rglob("*") if solve_test.leaks(p.name)], [])
        planted = (data / "learn" / "levels.json").read_text(encoding="utf-8")
        self.assertEqual(solve_test.leaks(planted), [])
        for field in ("fable-99", "a synthetic defect", "wrong default"):
            self.assertNotIn(field, planted)
        self.assertEqual(solve_test.leaks("Fable-1 Clean-2 PLANTED defects"), ["plant", "defect", "fable-", "clean-"])


def unit_script(unit: str, steps: list[dict], attempt: int = 1, **more) -> dict:
    return {"format": "magic600-d03-unit-script/1", "unit": unit, "attempt": attempt, "steps": steps, **more}


class FakeShell:
    """Plays nothing: answers one synthetic dump per dumped step, and records what the driver handed it. Every dump
    states the window the record names (the chrome lane fails a unit whose start states none); window=None is a
    shell that states no window."""

    # The window a chrome-lane unit's record names (solve_test.PLAYED_RESOLUTION), as the shell's dump states it.
    WINDOW = {"size": [1880, 1080], "initial": [64, 64], "display_server": "headless", "folded": []}

    def __init__(self, lines=None, problems=None, extra=None, window=WINDOW):
        self.lines, self.problems, self.calls, self.extra = lines or [], problems or [], [], extra or {}
        self.stated = window

    def __call__(self, name, script, out, build, state, lane, data, sample):
        played = json.loads(script.read_text(encoding="utf-8"))
        levels = (data / "learn" / "levels.json").read_text(encoding="utf-8") if data else None
        self.calls.append({"name": name, "played": played, "state": state, "lane": lane, "sample": sample,
                           "levels": levels, "data": data})
        dumps = [{"do": "start", "lines": [["frame", "Solve"]]}]
        for step in played["steps"]:
            if not step.get("quiet"):
                dumps.append({"do": "step", "lines": [["frame", text] for text in self.lines], **self.extra})
        if self.stated is not None:
            for dump in dumps:
                dump["window"] = json.loads(json.dumps(self.stated))
        return dumps, list(self.problems)


def stated(dumps: list[dict]) -> list[dict]:
    """A test player's own dumps, each stating the window a chrome-lane record names, as the shell's dumps do."""
    for dump in dumps:
        dump.setdefault("window", json.loads(json.dumps(FakeShell.WINDOW)))
    return dumps


class Sandbox(unittest.TestCase):
    """A fresh folder in the runner's layout, and unit scripts written into it."""

    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: __import__("shutil").rmtree(self.root))
        self.n = 0

    def script(self, doc: dict) -> Path:
        self.n += 1
        path = self.root / f"s{self.n}.json"
        path.write_text(json.dumps(doc), encoding="utf-8")
        return path

    def out(self, name: str) -> Path:
        # The runner's layout: work/batch-<n>/<unit id>/out.
        return self.root / "work" / "batch-1" / name / "out"


class Driver(Sandbox):
    """E5 (rows D03-T-01, part, and D03-T-08's reader; PV-5, PV-6): the driver's caps, lanes, scoring and report on
    synthetic dumps; it calls no model and never launches here."""

    def test_a_unit_plays_scores_and_keeps_its_folder_to_what_the_agent_reads(self):
        shell = FakeShell(lines=["Target", "p3415", "Wanted · derived", "at p1188"])
        steps = [{"chord": "Space"}, {"text": "> target.current.set p3415"}, {"chord": "Enter", "dump": True},
                 {"chord": "Escape"}, {"wait_ms": 300}]
        code, record = solve_test.run_unit("novice/lv5-wanted", self.script(unit_script(
            "novice/lv5-wanted", steps, answer="at p1188", findings=["the strip's word is small"])),
            self.out("u01"), "chrome", player=shell)
        self.assertEqual(code, 0)
        self.assertEqual((record["status"], record["completed"]), ("played", True))
        self.assertEqual((record["operations"], record["recoveries"], record["dumps"], record["steps"]), (4, 1, 3, 5))
        self.assertEqual(record["boundary"]["total"], 0)
        out = self.out("u01")
        self.assertEqual(sorted(p.name for p in out.iterdir()), ["solve-test.json", "unit"])
        self.assertEqual(sorted(p.name for p in (out / "unit").iterdir()), ["brief.json", "dumps.jsonl", "script.json"])
        self.assertEqual(len((out / "unit" / "dumps.jsonl").read_text().splitlines()), 3)
        call = shell.calls[0]
        self.assertEqual((call["lane"], call["state"], call["sample"]), ("chrome", None, True))
        self.assertEqual(call["played"]["puzzle"], "jumble-off")
        self.assertEqual([("quiet" in step) for step in call["played"]["steps"]], [True, True, False, True, False])
        self.assertFalse((out / "data").exists(), "the planted data root outlives the play")

    def test_a_wrong_answer_does_not_complete_and_a_boundary_word_is_counted(self):
        shell = FakeShell(lines=["the best move here is the next one"])
        _, record = solve_test.run_unit("novice/lv3-residual", self.script(unit_script(
            "novice/lv3-residual", [{"chord": "Space"}], answer="6481")), self.out("u02"), "chrome", player=shell)
        self.assertFalse(record["completed"])
        self.assertEqual(record["boundary"]["words"], 1)
        self.assertEqual(solve_test.boundary([{"lines": [["overlay:CommandPalette", "best"]], "stage": {"unasked": 2}}])
                         ["total"], 2, "the palette's help is not read for words; the host's ledger is")

    def test_the_caps_are_refused_before_anything_starts(self):
        unit = "novice/lv5-wanted"
        bad = {
            "steps": unit_script(unit, [{"chord": "A"}] * 401),
            "dumps": unit_script(unit, [{"chord": "A", "dump": True}] * 12),
            "attempt": unit_script(unit, [{"chord": "A"}], attempt=3),
            "kind": unit_script(unit, [{"click_control": "X"}]),
            "unit": unit_script("novice/lv3-residual", [{"chord": "A"}]),
            "format": {**unit_script(unit, [{"chord": "A"}]), "format": "x"},
        }
        for name, doc in bad.items():
            with self.subTest(cap=name):
                with self.assertRaises(ValueError):
                    solve_test.run_unit(unit, self.script(doc), self.out("c-" + name), "chrome", player=FakeShell())
                self.assertFalse(self.out("c-" + name).exists())
        ok = unit_script(unit, [{"chord": "A", "dump": True}] * 10 + [{"chord": "B"}])
        self.assertEqual(solve_test.dump_count(ok["steps"]), 12)

    def test_one_script_and_one_revision_then_a_third_attempt_is_refused(self):
        unit, shell = "novice/lv5-wanted", FakeShell()
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("a1"), "chrome",
                            player=shell)
        with self.assertRaises(ValueError):  # the revision must say it is attempt 2
            solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("a2x"), "chrome",
                                player=shell)
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "B"}], attempt=2)), self.out("a2"),
                            "chrome", player=shell)
        with self.assertRaises(ValueError) as refused:
            solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "C"}], attempt=2)), self.out("a3"),
                                "chrome", player=shell)
        self.assertIn("a third is refused", str(refused.exception))
        self.assertEqual(len(shell.calls), 2)

    def test_a_ledger_carries_the_cap_across_machines_and_a_copy_counts_once(self):
        """minor 1 of the fresh read: a fresh VM has no work tree; the run's pushed results, passed as --ledger,
        still refuse a third attempt, and a record found in both places counts once."""
        unit, shell = "novice/lv5-wanted", FakeShell()
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("g1"), "chrome",
                            player=shell)
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "B"}], attempt=2)), self.out("g2"),
                            "chrome", player=shell)
        pushed = self.root / "private" / "run-1"
        for name in ("g1", "g2"):
            target = pushed / "batch-1" / "results" / name / "out"
            target.mkdir(parents=True)
            __import__("shutil").copy2(self.out(name) / "solve-test.json", target / "solve-test.json")
        key = solve_test.unit_key("novice", "lv5-wanted", None, False)
        self.assertEqual(solve_test.attempts(self.out("g3"), key, [pushed]), 2)
        fresh = self.root / "vm2" / "work" / "batch-1" / "g3" / "out"
        self.assertEqual(solve_test.attempts(fresh, key), 0, "without a ledger a fresh VM sees nothing")
        with self.assertRaises(ValueError):
            solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "C"}], attempt=2)), fresh, "chrome",
                                player=shell, ledgers=[pushed])

    def test_lanes_profiles_and_blocked_fixtures(self):
        # The Jumble state's session fixture is written here, as startup.ps1 writes it on the VM (E-F4).
        kept = solve_test.d02_run.FIXTURES
        solve_test.d02_run.FIXTURES = self.root / "fixtures"
        self.addCleanup(setattr, solve_test.d02_run, "FIXTURES", kept)
        (self.root / "fixtures" / "wj-ia-300").mkdir(parents=True)
        (self.root / "fixtures" / "wj-ia-300" / "fixture.json").write_text("{}")
        shell = FakeShell(lines=["cap C92 · above floor · N_c 957"], extra={"named": 91})
        with self.assertRaises(ValueError):  # a Jumble state needs the window lane
            solve_test.run_unit("researcher/lj1-cap", self.script(unit_script("researcher/lj1-cap", [{"chord": "A"}])),
                                self.out("l1"), "chrome", player=shell)
        code, record = solve_test.run_unit("researcher/lj1-cap", self.script(unit_script(
            "researcher/lj1-cap", [{"chord": "A"}], answer="957")), self.out("l2"), "window", player=shell)
        self.assertEqual((code, record["completed"], shell.calls[-1]["state"]), (0, True, "wj-ia-300"))
        self.assertEqual(shell.calls[-1]["played"]["puzzle"], "jumble-on")
        with self.assertRaises(ValueError):  # the newcomer is not asked to do LV5
            solve_test.run_unit("newcomer/lv5-wanted", self.script(unit_script("newcomer/lv5-wanted",
                                [{"chord": "A"}])), self.out("l3"), "chrome", player=shell)
        code, record = solve_test.run_unit("novice/lv6-draft", self.script(unit_script(
            "novice/lv6-draft", [{"chord": "A"}])), self.out("l4"), "chrome", player=shell)
        self.assertEqual((code, record["status"], record["blocked"]), (0, "not_built", "operation.check"))
        self.assertEqual(len(shell.calls), 1, "a blocked fixture never starts the shell")

    def test_a_sealed_unit_plays_on_its_planted_copy_and_only_the_report_names_the_defect(self):
        defects = self.root / "list.json"
        defects.write_text(json.dumps({"format": "magic600-d03-defects/1", "defects": [
            {"id": "fable-91", "profile": "Novice", "kind": "wrong state",
             "change": [{"file": "tools/looklab/data/learn/levels.json", "path": ["marks", "open"], "op": "set",
                         "value": "shut"}]},
            {"id": "fable-92", "profile": "solver", "change": [
                {"file": "learn/levels.json", "path": ["marks", "passed"], "op": "set", "value": "done"}]},
        ]}), encoding="utf-8")
        shell = FakeShell()
        unit = "novice/lv5-wanted"
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}],
                                           findings=["the ladder's mark reads shut"])), self.out("s1"), "chrome",
                                           defects_path=defects, seed=7, player=shell)
        self.assertEqual(code, 0)
        self.assertIn('"open": "shut"', shell.calls[0]["levels"])
        self.assertEqual(shell.calls[0]["data"].name, "data")
        out = self.out("s1")
        for path in out.rglob("*"):
            if path.is_file():
                text_ = path.read_text(encoding="utf-8")
                self.assertNotIn("fable-91", text_)
                self.assertEqual(solve_test.leaks(text_), [], path.name)
        self.assertEqual(solve_test.select(solve_test.load_defects(defects), "newcomer", "lv1-locate", 3)["change"], [])
        doc = solve_test.report(self.root, defects)
        self.assertEqual(doc["defects"]["planted"], ["fable-91"])
        self.assertIsNone(doc["defects"]["catch_rate"])
        self.assertEqual(doc["defects"]["unjudged"][0]["findings"], ["the ladder's mark reads shut"])
        judged = self.root / "judged.json"
        judged.write_text(json.dumps({"format": "magic600-d03-judged/1",
                                      "units": {f"{unit}#1": {"found": ["fable-91"], "false_alarms": 1}}}))
        doc = solve_test.report(self.root, defects, judged)
        self.assertEqual((doc["defects"]["catch_rate"], doc["defects"]["false_alarms"]), (1.0, 1))
        self.assertEqual(solve_test.report(self.root)["boundary"], {"total": 0, "gate": 0, "passed": True})
        self.assertNotIn("defects", solve_test.report(self.root))

    def test_friction_layers_and_the_boundary_ask(self):
        cases = {
            "Open card: not in this build yet": "not language: a build gap on sample data",
            "Refused at preview: uses a research run's output.": "policy table",
            "line 3: expected '}' found 'let'": "syntax and IR",
            "No built-in tool names a cycle count": "built-in library",
            "Unavailable: no row for this": "kernel rows",
            "nothing happened": "unclassified",
        }
        for said, wanted in cases.items():
            self.assertEqual(solve_test.layer({"wanted": "count the cycles", "answer": said}), wanted, said)
        self.assertEqual(solve_test.layer({"wanted": "tell me the next move", "answer": "0 commands"}), "boundary")
        entries = solve_test.friction({"friction": [{"step": 2, "wanted": "save it", "tried": "macro.save",
                                                     "answer": "not in this build yet", "6cs": "let a = 1"}]}, "u")
        self.assertEqual(entries[0]["sample"], True)
        self.assertEqual(entries[0]["6cs"], "let a = 1")

    def test_the_brief_holds_the_passed_cards_and_names_no_file(self):
        novice = solve_test.brief("novice", solve_test.unit_fixture("novice", "lv5-wanted"))
        self.assertEqual([card["level"] for card in novice["cards"]], ["LV0", "LV1", "LV2", "LV3", "LV4"])
        self.assertTrue(novice["terms"])
        self.assertTrue(all(term for term in novice["terms"]))
        newcomer = solve_test.brief("newcomer", solve_test.unit_fixture("newcomer", "lv1-locate"))
        self.assertEqual((newcomer["cards"], newcomer["terms"]), ([], []))
        self.assertIsNotNone(solve_test.PATHLIKE.search("see tools/looklab/data/learn/levels.json"))
        self.assertIsNotNone(solve_test.PATHLIKE.search("C:\\m600\\work"))
        self.assertIsNone(solve_test.PATHLIKE.search("(solving-workflow section 6)"))

    def test_every_playable_unit_has_a_brief(self):
        # The leak rule refused the expert's four briefs: the glossary's L6 terms, which the expert reaches through
        # LV15, are "Clean grip", "Clean-step unit" and "Clean step". They are the product's own words and name no
        # run's label, so a brief and a dump may hold them; a label such as clean-3 is still a leak.
        for profile in solve_test.PROFILES:
            for fixture in solve_test.playable(profile):
                with self.subTest(unit=f"{profile}/{fixture}"):
                    self.assertEqual(solve_test.brief(profile, solve_test.unit_fixture(profile, fixture))["unit"],
                                     f"{profile}/{fixture}")
        self.assertEqual(solve_test.leaks("Clean-step unit: a clean-step's unit; clean-grip"), [])
        self.assertEqual(solve_test.leaks("a clean-step, then clean-3"), ["clean-"])

    def test_a_dump_that_shows_a_glossary_word_is_kept(self):
        unit = "expert/lv3-residual"
        shell = FakeShell(lines=["Clean-step unit: a block, or its part in one frame domain"])
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("g1"),
                                           "chrome", player=shell)
        self.assertEqual((code, record["status"], record["problems"]), (0, "played", []))
        dumps = (self.out("g1") / solve_test.UNIT / "dumps.jsonl").read_text(encoding="utf-8")
        self.assertIn("Clean-step unit", dumps)

    def test_a_check_unit_plays_a_d02_script_with_no_agent(self):
        shell = FakeShell()
        script = ROOT / "renderer" / "shell" / "d02_scripts" / "help-card.json"
        code, record = solve_test.run_unit("check/help-card", script, self.out("k1"), "window", player=shell)
        self.assertEqual((code, record["status"], shell.calls[0]["name"]), (0, "played", "help-card"))
        with self.assertRaises(ValueError):
            solve_test.run_unit("check/help-card", script, self.out("k2"), "window", defects_path=script, seed=1,
                                player=shell)

    def test_the_runners_command_form_is_accepted(self):
        """run.ps1's allowlisted form: --unit P/F --script FILE --out NEW --lane L [--defects FILE --seed N]."""
        played = []
        kept = solve_test.play
        solve_test.play = lambda *a: (played.append(a) or (stated([{"do": "start", "lines": []}, {"do": "x", "lines": []}]),
                                                           []))
        try:
            script = self.script(unit_script("novice/lv5-wanted", [{"chord": "A"}]))
            self.assertEqual(solve_test.main(["--unit", "novice/lv5-wanted", "--script", str(script), "--out",
                                              str(self.out("m1")), "--lane", "chrome"]), 0)
            self.assertEqual(solve_test.main(["--unit", "novice/lv5-wanted", "--script", str(script), "--out",
                                              str(self.out("m2")), "--lane", "chrome", "--seed", "4"]), 2)
            self.assertEqual(solve_test.main(["--unit", "Novice/x", "--script", str(script), "--out",
                                              str(self.out("m3")), "--lane", "chrome"]), 2)
        finally:
            solve_test.play = kept
        self.assertEqual(len(played), 1)
        self.assertEqual(solve_test.main(["--report", str(self.root)]), 0)
        self.assertTrue((self.root / "report.json").is_file())

    def test_a_not_built_unit_exits_3_so_the_runner_counts_it_apart(self):
        """Runner package A6 (integrator, 6 December 2026): a unit whose fixture is not built is neither passed nor
        failed. The driver exits 3, and run.ps1 reports it as "not built"."""
        script = self.script(unit_script("novice/lv6-draft", [{"chord": "A"}]))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = solve_test.main(["--unit", "novice/lv6-draft", "--script", str(script), "--out",
                                    str(self.out("nb")), "--lane", "chrome"])
        self.assertEqual(code, solve_test.NOT_BUILT_EXIT)
        self.assertEqual(solve_test.NOT_BUILT_EXIT, 3)
        self.assertIn("M600_D03_UNIT_NOT_BUILT unit=novice/lv6-draft", out.getvalue())

    def test_the_driver_calls_no_model(self):
        source = (ROOT / "renderer" / "shell" / "solve_test.py").read_text(encoding="utf-8")
        for word in ("anthropic", "openai", "gemini", "requests", "urllib", "http.client", "socket", "API_KEY"):
            self.assertNotIn(word, source)


class Review(Sandbox):
    """Fable's CS on edf9caaf (6 December 2026), the driver's majors: each a failing check first, then its fix."""

    def test_m1_each_profile_takes_its_passed_levels_built_fixtures_as_practice(self):
        # Four of six profiles had no unit that could play: only five fixtures are built, and a profile took only its
        # own levels' fixtures. A profile also takes the built fixtures of the levels it has passed, as practice.
        self.assertEqual({profile: solve_test.playable(profile) for profile in solve_test.PROFILES}, {
            # C25: LV1's fixture is built: the newcomer's own level, and a passed level of the four after it.
            "newcomer": ["lv1-locate"],
            # E11: LV4's fixture is built: the novice's own level, and a passed level of the three after it.
            "novice": ["lv1-locate", "lv3-residual", "lv3-unknown", "lv4-protect", "lv5-buffer", "lv5-wanted"],
            # E12: the star cycle is LV8's, the practitioner's own level and a passed level of the two after it.
            # B15: LV7's fixture is built: the practitioner's own level, and a passed level of the two after it.
            "practitioner": ["lv1-locate", "lv3-residual", "lv3-unknown", "lv4-protect", "lv5-buffer", "lv5-wanted", "lv7-macro", "lv8-star"],
            "solver": ["lv1-locate", "lv3-residual", "lv3-unknown", "lv4-protect", "lv5-buffer", "lv5-wanted", "lv7-macro", "lv8-star"],
            "expert": ["lv1-locate", "lv3-residual", "lv3-unknown", "lv4-protect", "lv5-buffer", "lv5-wanted", "lv7-macro", "lv8-star"],
            "researcher": ["lj1-cap"]})
        shell = FakeShell()
        unit = "practitioner/lv3-residual"
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}], answer="2058")),
                                           self.out("p1"), "chrome", player=shell)
        self.assertEqual((code, record["practice"]), (0, True))
        unit = "novice/lv3-residual"
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("p2"),
                                           "chrome", player=shell)
        self.assertEqual((code, record["practice"]), (0, False))
        with self.assertRaises(ValueError):  # a passed level's fixture that is not built is still not a practice unit
            solve_test.unit_fixture("practitioner", "lv6-draft")
        self.assertEqual(solve_test.report(self.root)["short"], [])  # C25: every profile has a unit that can play

    def test_m4_a_unit_whose_data_cannot_be_prepared_carries_no_leak_word(self):
        # A failed planting wrote "the unit's data could not be planted" with no leak check: only a sealed unit can
        # meet it, so the word marked the unit. Its problem is neutral, one a clean unit could carry, and checked.
        defects = self.root / "list.json"
        defects.write_text(json.dumps({"format": "magic600-d03-defects/1", "defects": [
            {"id": "zz-1", "profile": "novice", "change": [
                {"file": "learn/levels.json", "path": ["marks", "open"], "op": "set", "value": "open"}]}]}))
        unit = "novice/lv5-wanted"
        shell = FakeShell()
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("m4"),
                                           "chrome", defects_path=defects, seed=1, player=shell)
        self.assertEqual((code, record["status"]), (1, "failed"))
        self.assertEqual(shell.calls, [], "the unit stops before play")
        self.assertEqual(record["problems"], [solve_test.NOT_PREPARED])
        for path in self.out("m4").rglob("*"):
            if path.is_file():
                self.assertEqual(solve_test.leaks(path.read_text(encoding="utf-8")), [], path.name)
        self.assertNotIn("zz-1", json.dumps(record))

    def test_m5_plant_refuses_the_files_the_shell_reads_from_its_build(self):
        # Sample mode reads the packages, the keymap presets and the sample scripts from the build's staged
        # res://sample-root, not from the unit's data root: a change there would never reach the shell.
        self.assertEqual(solve_test.NOT_READ, ("samples/*.6cs", "samples/caret-states.json", "samples/packages/*.json", "design/keymaps/*.json"))
        package = sorted((solve_test.ROOT / "tools/looklab/data/samples/packages").glob("*.json"))[0].name
        keymap = sorted((solve_test.ROOT / "tools/looklab/data/design/keymaps").glob("*.json"))[0].name
        for name in (f"samples/packages/{package}", f"tools/looklab/data/design/keymaps/{keymap}"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as folder:
                with self.assertRaises(ValueError):
                    solve_test.plant({"id": "zz-5", "change": [
                        {"file": name, "path": ["format"], "op": "set", "value": "x"}]}, Path(folder))
        defects = self.root / "list.json"
        defects.write_text(json.dumps({"format": "magic600-d03-defects/1", "defects": [{"id": "zz-5", "change": [
            {"file": f"design/keymaps/{keymap}", "path": ["format"], "op": "set", "value": "x"}]}]}))
        unit = "novice/lv5-wanted"
        shell = FakeShell()
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("m5"),
                                           "chrome", defects_path=defects, seed=1, player=shell)
        self.assertEqual((code, record["problems"], shell.calls), (1, [solve_test.NOT_PREPARED], []))

    def test_q3_a_missing_ledger_fails_closed_and_a_crash_still_counts(self):
        # A ledger folder that does not exist was skipped silently (the cap failed open), and a crash or the runner's
        # 30-minute kill wrote no record, so that play did not count as an attempt.
        unit = "novice/lv5-wanted"
        script = self.script(unit_script(unit, [{"chord": "A"}]))
        with self.assertRaises(ValueError):
            solve_test.run_unit(unit, script, self.out("q0"), "chrome", player=FakeShell(),
                                ledgers=[self.root / "no-such-ledger"])
        self.assertFalse(self.out("q0").exists(), "a refused unit started")

        def crash(*args):
            raise RuntimeError("the shell died")
        with self.assertRaises(RuntimeError):
            solve_test.run_unit(unit, script, self.out("q1"), "chrome", player=crash)
        record = json.loads((self.out("q1") / solve_test.RECORD).read_text(encoding="utf-8"))
        self.assertEqual((record["status"], record["attempt"]), ("started", 1))
        self.assertEqual(solve_test.leaks(json.dumps(record)), [])
        self.assertEqual(solve_test.attempts(self.out("q2"), record["key"]), 1)
        second = self.script(unit_script(unit, [{"chord": "A"}], attempt=2))
        code, done = solve_test.run_unit(unit, second, self.out("q2"), "chrome", player=FakeShell())
        self.assertEqual(done["status"], "played")
        with self.assertRaises(ValueError):  # a third attempt is refused: the crash counted
            solve_test.run_unit(unit, second, self.out("q3"), "chrome", player=FakeShell())
        doc = solve_test.report(self.root)
        self.assertEqual(doc["profiles"]["novice"]["failed"], 1)

    def test_q7_transferred_is_not_measured_in_part_1(self):
        # Part 1 derives no transfer: the ladder shows the sample store's value, and the report says so.
        self.assertEqual(solve_test.report(self.root)["transferred"], solve_test.NOT_MEASURED)
        self.assertTrue(solve_test.NOT_MEASURED.startswith("not measured"))
        note = json.loads((solve_test.LEARN / "levels.json").read_text(encoding="utf-8"))["note"]
        self.assertIn("read only from the progress store", note)
        self.assertNotIn("derived from the sequence", note)

    def test_q9_the_cold_start_hold_is_a_machine_finding(self):
        # The warm-up's foreground-only mismatch reaches the report as a machine finding, never as a defect, a false
        # alarm or an agent's finding; with no warm-up file the report has none.
        self.assertEqual(solve_test.report(self.root)["machine_findings"], [])
        (self.root / solve_test.WARM_UP).write_text(json.dumps({"exit": 1, "seconds": 33, "kind": "foreground"}))
        doc = solve_test.report(self.root)
        self.assertEqual(len(doc["machine_findings"]), 1)
        finding = doc["machine_findings"][0]
        self.assertEqual(finding["warm_up"], {"exit": 1, "seconds": 33, "kind": "foreground"})
        self.assertIn("foreground", finding["finding"])
        self.assertIn("never a planted defect, a false alarm or an agent's finding", finding["note"])
        (self.root / solve_test.WARM_UP).write_text(json.dumps({"exit": 0, "seconds": 16, "kind": "ok"}))
        self.assertEqual(solve_test.report(self.root)["machine_findings"], [])

    def test_q10_the_played_window_fits_the_vms_work_area(self):
        # The VM's desktop is 1920x1200 and no mode is larger; every played script asked for 2000x1200. The played
        # window, with its frame and the taskbar, fits that desktop, both dock breakpoints stay below its width, and
        # each record says which resolution it played.
        width, height = map(int, solve_test.PLAYED_RESOLUTION.split("x"))
        frame_w, frame_h, taskbar = solve_test.WINDOW_FRAME + (solve_test.TASKBAR,)
        desk_w, desk_h = map(int, solve_test.D03_DESKTOP.split("x"))
        self.assertLessEqual(width + frame_w, desk_w)
        self.assertLessEqual(height + frame_h + taskbar, desk_h)
        self.assertEqual(solve_test.D03_DESKTOP, "1920x1200")
        self.assertTrue(all(width > breakpoint for breakpoint in (1600, 1440)))
        self.assertEqual(solve_test.played_script(None, [{"chord": "A"}])["resolution"], solve_test.PLAYED_RESOLUTION)
        shell = FakeShell()
        unit = "novice/lv5-wanted"
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("r1"),
                                           "chrome", player=shell)
        self.assertEqual(shell.calls[0]["played"]["resolution"], solve_test.PLAYED_RESOLUTION)
        self.assertEqual(record["resolution"], solve_test.PLAYED_RESOLUTION)
        # run.ps1 lowers the d03 suites' desktop minimum to the same desktop; the probe keeps params.json's.
        runner = (ROOT / "tools" / "cloud" / "windows" / "run.ps1").read_text(encoding="utf-8")
        self.assertIn(f"$D03Desktop = '{solve_test.D03_DESKTOP}'", runner)

    def test_minor_7_a_raw_run_file_with_a_leak_word_is_withheld_too(self):
        # The withholding covered unit/dumps.jsonl only; the shell's raw screens and run record in out/run/ are pushed
        # whole. Every file there that holds a leak word is withheld as well, and the record says a file was.
        def player(name, script, out, build, state, lane, data, sample):
            out.mkdir(parents=True)
            (out / "d02-screen.jsonl").write_text(json.dumps({"lines": [["frame", "a defect"]]}) + "\n")
            (out / "d02-run.json").write_text(json.dumps({"mismatches": ["the plant was seen"]}))
            (out / "godot.log").write_text("started\n")
            return stated([{"do": "start", "lines": [["frame", "a defect"]]}, {"do": "step", "lines": []}]), []
        unit = "novice/lv5-wanted"
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("w1"),
                                           "chrome", player=player)
        for path in self.out("w1").rglob("*"):
            if path.is_file():
                self.assertEqual(solve_test.leaks(path.read_text(encoding="utf-8")), [], path.name)
        self.assertTrue((self.out("w1") / solve_test.RUN / "godot.log").is_file(), "a clean file was withheld")
        self.assertIn(solve_test.WITHHELD, record["problems"])

    def test_m2_the_units_copy_holds_the_profiles_passed_levels(self):
        # Fable's answer to M2's open point: the shell starts a unit with the profile's passed levels opened and used
        # in the key map's disclosure. It learns them from the unit's own learn/progress.json, which the driver writes
        # before any planted change, so a change to the store still applies on top.
        seen = []

        def player(name, script, out, build, state, lane, data, sample):
            seen.append(json.loads((data / "learn" / "progress.json").read_text(encoding="utf-8"))["passed"])
            return stated([{"do": "start", "lines": []}, {"do": "step", "lines": []}]), []
        unit = "practitioner/lv3-residual"
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("k1"), "chrome",
                            player=player)
        self.assertEqual(seen, [solve_test.PROFILES["practitioner"]["passed"]])
        with tempfile.TemporaryDirectory() as folder:
            solve_test.plant({"id": "u", "change": []}, Path(folder), passed=solve_test.PROFILES["practitioner"]["passed"])
            store = json.loads((Path(folder) / "data" / "learn" / "progress.json").read_text(encoding="utf-8"))
            self.assertEqual(store["passed"], [f"LV{n}" for n in range(10)])
            self.assertEqual(store["transferred"], [])
        with tempfile.TemporaryDirectory() as folder:
            solve_test.plant({"id": "u", "change": [{"file": "learn/progress.json", "path": ["passed", 0], "op": "set",
                                                     "value": "LV9"}]}, Path(folder), passed=["LV0", "LV1"])
            store = json.loads((Path(folder) / "data" / "learn" / "progress.json").read_text(encoding="utf-8"))
            self.assertEqual(store["passed"], ["LV9", "LV1"])
        with tempfile.TemporaryDirectory() as folder:  # the newcomer's store stays the sample's
            solve_test.plant({"id": "u", "change": []}, Path(folder), passed=[])
            store = json.loads((Path(folder) / "data" / "learn" / "progress.json").read_text(encoding="utf-8"))
            self.assertEqual(store["passed"], [])

    def test_m4_a_planted_units_preparation_failure_looks_like_a_clean_ones(self):
        # The runner's read of 156bfa20: the planting failure's status ("refused") and exit (2) marked the unit even
        # with a neutral problem, since only a planted unit could reach them. A clean unit's failed copy of the data
        # root and a planted unit's refused change (M4) or refused file (M5) end alike: failed, exit 1, NOT_PREPARED.
        unit = "novice/lv5-wanted"
        records = {}
        kept = solve_test.copy_data

        def broken(folder):
            raise OSError("the copy failed")
        solve_test.copy_data = broken
        try:
            records["clean"] = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])),
                                                   self.out("c1"), "chrome", player=FakeShell())
        finally:
            solve_test.copy_data = kept
        keymap = sorted((solve_test.ROOT / "tools/looklab/data/design/keymaps").glob("*.json"))[0].name
        for seed, name, change in ((1, "m4", {"file": "learn/levels.json", "path": ["marks", "open"], "op": "set",
                                              "value": "open"}),
                                   (2, "m5", {"file": f"design/keymaps/{keymap}", "path": ["format"], "op": "set",
                                              "value": "x"})):
            defects = self.root / f"{name}.json"
            defects.write_text(json.dumps({"format": "magic600-d03-defects/1", "defects": [{"id": "zz", "change": [change]}]}))
            records[name] = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out(name),
                                                "chrome", defects_path=defects, seed=seed, player=FakeShell())
        identity = ("key", "seed", "sealed")
        clean_code, clean = records["clean"]
        self.assertEqual((clean_code, clean["status"], clean["problems"]), (1, "failed", [solve_test.NOT_PREPARED]))
        for name in ("m4", "m5"):
            code, record = records[name]
            with self.subTest(name=name):
                self.assertEqual(code, clean_code)
                self.assertEqual({k: v for k, v in record.items() if k not in identity},
                                 {k: v for k, v in clean.items() if k not in identity})

    def test_no_message_the_driver_prints_holds_a_leak_word(self):
        # Fable's closure check (6 December 2026): a malformed sealed list made the driver print "the defect list is
        # not ..." into unit.log, which is pushed, and only a sealed unit can show it. No message the driver can print,
        # on any path, holds a leak word: not its own raise and print texts, not a usage line, not a traceback.
        import ast
        tree = ast.parse((solve_test.HERE / "solve_test.py").read_text(encoding="utf-8"))
        texts = []
        for node in ast.walk(tree):
            if isinstance(node, ast.Raise) or (isinstance(node, ast.Call) and getattr(node.func, "id", "") == "print"):
                texts += [c.value for c in ast.walk(node) if isinstance(c, ast.Constant) and isinstance(c.value, str)]
        self.assertTrue(texts)
        for text_ in texts:
            self.assertEqual(solve_test.leaks(text_), [], text_)
        unit = "novice/lv5-wanted"
        script = self.script(unit_script(unit, [{"chord": "A"}]))
        bad = self.root / "list.json"
        bad.write_text(json.dumps({"format": "x"}))
        kept = solve_test.play

        def crash(*args):
            raise RuntimeError("a defect in the shell")
        cases = [["--unit", unit, "--script", str(script), "--out", str(self.out("l1")), "--lane", "chrome",
                  "--defects", str(bad), "--seed", "1"],
                 ["--unit", unit, "--script", str(script), "--out", str(self.out("l2")), "--lane", "chrome"],
                 ["--unit", unit, "--defects"]]
        for argv in cases:
            with self.subTest(argv=argv[-2:]):
                out, err = io.StringIO(), io.StringIO()
                solve_test.play = crash
                try:
                    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                        try:
                            code = solve_test.main(argv)
                        except SystemExit as stop:
                            code = stop.code
                finally:
                    solve_test.play = kept
                self.assertNotEqual(code, 0)
                self.assertEqual(solve_test.leaks(out.getvalue() + err.getvalue()), [], out.getvalue() + err.getvalue())


class Fix(Sandbox):
    """The fix of the instrument after the reduced run (integrator, 6 December 2026): each step a failing check first."""

    def answer(self, unit: str, attempt: int, value, **more) -> Path:
        self.n += 1
        path = self.root / f"a{self.n}.json"
        path.write_text(json.dumps({"format": solve_test.ANSWER_FORMAT, "unit": unit, "attempt": attempt,
                                    "answer": value, **more}), encoding="utf-8")
        return path

    def test_f1_a_played_attempt_may_be_answered_once_after_play(self):
        # E-F1: completion was judged only on the script's own answer, fixed before play, so attempt 1 was blind. A
        # played attempt may now be answered once, after play, from its own dumps; that answer counts for completion,
        # is not an attempt, and the ledger refuses a second one. The script's own answer stays valid.
        unit = "novice/lv3-residual"
        code, played = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("u1"),
                                           "chrome", player=FakeShell(["Residual", "O33 · 2058 of 7200 not exact"]))
        self.assertEqual((code, played["completed"]), (0, False))
        ledger = self.root / "work"
        code, answered = solve_test.answer_unit(unit, self.answer(unit, 1, 2058), self.out("a1"), ledgers=[ledger])
        self.assertEqual((code, answered["format"], answered["completed"]), (0, solve_test.ANSWERED_FORMAT, True))
        self.assertEqual((answered["key"], answered["attempt"], answered["script_sha256"]),
                         (played["key"], 1, played["script_sha256"]))
        self.assertEqual(solve_test.attempts(self.out("u2"), played["key"], [ledger]), 1, "an answer is not an attempt")
        with self.assertRaises(ValueError):  # one answer per attempt
            solve_test.answer_unit(unit, self.answer(unit, 1, 2058), self.out("a2"), ledgers=[ledger])
        with self.assertRaises(ValueError):  # no played attempt 2
            solve_test.answer_unit(unit, self.answer(unit, 2, 2058), self.out("a3"), ledgers=[ledger])
        doc = solve_test.report(self.root)
        self.assertEqual(doc["profiles"]["novice"]["completed"], 1)
        self.assertEqual(doc["answers"], 1)
        # A wrong answer is counted and does not complete; the script's own answer stays valid, and an attempt that
        # answered in its script takes no second answer.
        unit = "novice/lv5-wanted"
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("u3"), "chrome",
                            player=FakeShell())
        code, wrong = solve_test.answer_unit(unit, self.answer(unit, 1, "at p1"), self.out("a4"), ledgers=[ledger])
        self.assertEqual((code, wrong["completed"]), (0, False))
        unit = "novice/lv5-buffer"
        code, own = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}], answer="pc2226")),
                                        self.out("u4"), "chrome", player=FakeShell(["Buffer B", "p3599", "pc2226"]))
        self.assertTrue(own["completed"])
        with self.assertRaises(ValueError):
            solve_test.answer_unit(unit, self.answer(unit, 1, "pc2226"), self.out("a5"), ledgers=[ledger])
        # Not built, not played: nothing to answer. A malformed or leaking answer file is refused.
        solve_test.run_unit("novice/lv6-draft", self.script(unit_script("novice/lv6-draft", [{"chord": "A"}])),
                            self.out("u5"), "chrome", player=FakeShell())
        for path in (self.answer("novice/lv6-draft", 1, 1), self.answer("novice/lv3-unknown", 1, "unknown"),
                     self.answer("novice/lv3-residual", 1, 2058, extra=1)):
            with self.subTest(path=path.name), self.assertRaises(ValueError):
                solve_test.answer_unit(json.loads(path.read_text())["unit"], path, self.out(f"x{path.stem}"),
                                       ledgers=[ledger])
        # A sealed attempt is answered under its own key: the seed names it, and no list is read.
        self.assertEqual(solve_test.main(["--answer", "novice/lv3-unknown", "--script",
                                          str(self.answer("novice/lv3-unknown", 1, "unknown")), "--out",
                                          str(self.out("a6")), "--seed", "4", "--ledger", str(ledger)]), 2)

    def test_f3_every_dump_names_the_steps_played_since_the_one_before(self):
        # E-F3: a step that changed the screen but wrote no dump made the next dump look like the cause (an Escape that
        # cancelled a task was blamed on the following chord). Each dump carries the steps played since the previous
        # dump, by kind and key or text only, so an undumped step is named. The 12-dump cap stays.
        unit = "novice/lv3-residual"
        steps = [{"chord": "A"}, {"chord": "Escape"}, {"chord": "B", "dump": True}, {"wait_ms": 100}, {"text": "x"}]
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, steps)), self.out("s1"), "chrome",
                                           player=FakeShell())
        dumps = [json.loads(line) for line in
                 (self.out("s1") / solve_test.UNIT / "dumps.jsonl").read_text(encoding="utf-8").splitlines()]
        self.assertEqual([dump["since"] for dump in dumps], [
            [],
            [{"kind": "chord", "key": "A"}, {"kind": "chord", "key": "Escape"}, {"kind": "chord", "key": "B"}],
            [{"kind": "wait_ms", "ms": 100}, {"kind": "text", "text": "x"}]])
        self.assertEqual(solve_test.CAPS["dumps"], 12)

    def test_f_3_a_clicks_outcome_reaches_the_next_dumps_since(self):
        # F-3 (Fable, gate 6): a click that matched nothing marked only its own dump, which a quiet click never writes,
        # so the agent could not tell. The player keeps every step's outcome until the next dump ("played"), and the
        # driver puts a click's outcome on its entry in "since": clicked, not found, or ambiguous with the count.
        class Telling(FakeShell):
            def __call__(self, *args):
                dumps, problems = super().__call__(*args)
                dumps[1]["played"] = [{"step": 0, "do": "click text List (not found)"},
                                      {"step": 1, "do": "click text O33"}]
                dumps[2]["played"] = [{"step": 2, "do": "click text Console (ambiguous: 2)"},
                                      {"step": 3, "do": "chord Escape"}]
                return dumps, problems
        unit = "novice/lv3-residual"
        steps = [{"click": "List"}, {"click": "O33", "dump": True}, {"click": "Console"}, {"chord": "Escape"}]
        solve_test.run_unit(unit, self.script(unit_script(unit, steps)), self.out("s1"), "chrome", player=Telling())
        dumps = [json.loads(line) for line in
                 (self.out("s1") / solve_test.UNIT / "dumps.jsonl").read_text(encoding="utf-8").splitlines()]
        self.assertEqual([dump["since"] for dump in dumps], [
            [],
            [{"kind": "click", "text": "List", "outcome": "not found"}, {"kind": "click", "text": "O33", "outcome": "clicked"}],
            [{"kind": "click", "text": "Console", "outcome": "ambiguous: 2"}, {"kind": "chord", "key": "Escape"}]])
        self.assertFalse(any("played" in dump for dump in dumps), "the player's raw list stays out of the agent's dumps")
        # The player keeps each step's outcome, quiet ones too, and writes them into the next dump.
        player = (ROOT / "renderer" / "shell" / "project" / "D02" / "ShellJumble.cs").read_text(encoding="utf-8")
        self.assertIn("private readonly List<(int Step, string Do)> _played = new();", player)
        tail = player[player.index('throw new FormatException("Unknown D02 script step: " + step);'):]
        tail = tail[:tail.index("private static string GripPointer")]
        self.assertIn("_played.Add((_next - 1, _doing));", tail)
        dump = player[player.index("private void Dump()"):]
        dump = dump[:dump.index('json.WriteBoolean("sample"')]
        self.assertIn('json.WriteStartArray("played");', dump)
        self.assertIn("_played.Clear();", dump)

    def test_f_3_outcomes_pair_with_the_players_step_index_not_its_order(self):
        # Re-check minor 2: an outcome goes to the step whose index the player wrote, never by position, so a step the
        # player did not record (refused or skipped) or a list out of order cannot shift outcomes onto other steps.
        steps = [{"click": "A1"}, {"click": "B2"}, {"click": "C3", "dump": True}, {"chord": "Escape"}]
        start = {"do": "start"}
        cases = [
            ([{"step": 1, "do": "click text B2 (not found)"}, {"step": 2, "do": "click text C3"}],
             [{"kind": "click", "text": "A1"}, {"kind": "click", "text": "B2", "outcome": "not found"},
              {"kind": "click", "text": "C3", "outcome": "clicked"}]),
            ([{"step": 2, "do": "click text C3 (ambiguous: 3)"}, {"step": 0, "do": "click text A1"}],
             [{"kind": "click", "text": "A1", "outcome": "clicked"}, {"kind": "click", "text": "B2"},
              {"kind": "click", "text": "C3", "outcome": "ambiguous: 3"}]),
            ([{"step": 7, "do": "click text A1 (not found)"}, {"do": "click text B2 (not found)"}, "x"],
             [{"kind": "click", "text": "A1"}, {"kind": "click", "text": "B2"}, {"kind": "click", "text": "C3"}]),
        ]
        for played, expected in cases:
            with self.subTest(played=played):
                dumps = solve_test.since([start, {"do": "x", "played": played}, {"do": "y", "played": []}], steps)
                self.assertEqual(dumps[1]["since"], expected)
                self.assertEqual(dumps[2]["since"], [{"kind": "chord", "key": "Escape"}])

    def test_f2_a_click_step_clicks_the_one_visible_control_with_that_text(self):
        # E-F2: the steps were keys and text only, so the rail, the cap map, the key map's List button and the Console
        # tab were out of reach. A click step names a control by its visible text (a button, a tab, a rail cell); the
        # player clicks the one visible control with that text and refuses when none or more than one has it.
        unit = "novice/lv3-residual"
        steps = [{"click": "List"}, {"click": "Console", "dump": True}, {"chord": "Escape"}]
        script = self.script(unit_script(unit, steps))
        self.assertEqual(solve_test.load_script(script, unit)[0]["steps"], steps)
        played = solve_test.played_script(None, steps)["steps"]
        self.assertEqual(played, [{"click_text": "List", "quiet": True}, {"click_text": "Console"}, {"chord": "Escape"}])
        self.assertEqual(solve_test.step_name({"click": "List"}), {"kind": "click", "text": "List"})
        for bad in ({"click": ""}, {"click": 3}):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                solve_test.load_script(self.script(unit_script(unit, [bad])), unit)
        player = (ROOT / "renderer" / "shell" / "project" / "D02" / "ShellJumble.cs").read_text(encoding="utf-8")
        branch = player[player.index('else if (step.TryGetProperty("click_text", out var clickText))'):]
        branch = branch[:branch.index("else if (step.TryGetProperty(", 1)]
        self.assertIn("if (found.Count == 1) Click(found[0]);", branch)
        self.assertIn('" (not found)"', branch)
        self.assertIn('" (ambiguous: "', branch)
        helper = player[player.index("private static void VisibleText("):]
        for kind in ("case Button button when button.Text == wanted:", "case TabBar bar:", "case OrbitRail rail when"):
            self.assertIn(kind, helper)
        self.assertIn("foreach (Node child in node.GetChildren(true))", helper)
        self.assertLess(player.index('TryGetProperty("click_control"'), player.index('TryGetProperty("click_text"'))

    def test_f4_a_unit_whose_state_fixture_is_missing_is_not_run(self):
        # E-F4: researcher/lj1-cap ran without its state fixture (d02_run adds --d02-fixture only when the fixture is
        # written), so the generic Jumble-on session launched and the unit measured nothing. Such a unit is now refused
        # before play with status not_run, counted apart from played, and it is not an attempt.
        unit = "researcher/lj1-cap"
        kept = solve_test.d02_run.FIXTURES
        solve_test.d02_run.FIXTURES = self.root / "no-fixtures"
        try:
            shell = FakeShell()
            code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("n1"),
                                               "window", player=shell)
            self.assertEqual((code, record["status"], shell.calls), (0, "not_run", []))
            self.assertEqual(solve_test.attempts(self.out("n2"), record["key"]), 0, "a unit not run is not an attempt")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                exit_code = solve_test.main(["--unit", unit, "--script", str(self.script(unit_script(unit, [{"chord": "A"}]))),
                                             "--out", str(self.out("n3")), "--lane", "window"])
            self.assertEqual(exit_code, solve_test.NOT_RUN_EXIT)
            self.assertEqual(solve_test.NOT_RUN_EXIT, 4)
            self.assertIn("M600_D03_UNIT_NOT_RUN", out.getvalue())
            (solve_test.d02_run.FIXTURES / "wj-ia-300").mkdir(parents=True)
            (solve_test.d02_run.FIXTURES / "wj-ia-300" / "fixture.json").write_text("{}")
            code, played = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("n4"),
                                               "window", player=shell)
            self.assertEqual(played["status"], "played")
        finally:
            solve_test.d02_run.FIXTURES = kept
        doc = solve_test.report(self.root)
        self.assertEqual((doc["profiles"]["researcher"]["not_run"], doc["profiles"]["researcher"]["units"]), (2, 1))
        self.assertEqual(doc["totals"], {"attempts": 1, "not_run": 2, "not_built": 0, "answers": 0})

    def test_f5_the_judged_report_is_written_beside_the_report(self):
        # E-F5: the judged report could run only where the list may be decoded, the VM, and it never ran there. With
        # --judged the driver writes report-judged.json and leaves report.json as it was.
        (self.root / "report.json").write_text('{"kept": true}', encoding="utf-8")
        defects = self.root / "list.json"
        defects.write_text(json.dumps({"format": "magic600-d03-defects/1", "defects": [{"id": "zz-1", "change": []}]}))
        judged = self.root / "judged.json"
        judged.write_text(json.dumps({"format": solve_test.JUDGED_FORMAT, "units": {}}))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = solve_test.main(["--report", str(self.root), "--defects", str(defects), "--judged", str(judged)])
        self.assertEqual(code, 0)
        self.assertEqual(json.loads((self.root / "report.json").read_text(encoding="utf-8")), {"kept": True})
        self.assertEqual(json.loads((self.root / solve_test.JUDGED_REPORT).read_text(encoding="utf-8"))["format"],
                         solve_test.REPORT_FORMAT)
        self.assertEqual(solve_test.JUDGED_REPORT, "report-judged.json")

    def test_f9_the_report_counts_answers_and_units_not_run_apart_and_carries_started(self):
        # E-F9: answers and units not run are counted apart from played units, and the report carries the run's
        # STARTED facts (E-F7), so it names the run it reports on.
        unit = "novice/lv3-residual"
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("p1"), "chrome",
                            player=FakeShell(["Residual", "O33 · 2058 of 7200 not exact"]))
        ledger = self.root / "work"
        path = self.root / "answer.json.in"
        path.write_text(json.dumps({"format": solve_test.ANSWER_FORMAT, "unit": unit, "attempt": 1, "answer": 2058}))
        solve_test.answer_unit(unit, path, self.out("a1"), ledgers=[ledger])
        started = {"run_id": "20261206T000000Z-d03-run-0123abcd", "sha": "0" * 40, "suite": "d03-run",
                   "start": "2026-12-06T00:00:00Z"}
        (self.root / "STARTED").write_text(json.dumps(started), encoding="utf-8")
        doc = solve_test.report(self.root)
        self.assertEqual(doc["started"], started)
        novice = doc["profiles"]["novice"]
        self.assertEqual((novice["units"], novice["completed"], novice["not_run"]), (1, 1, 0))
        self.assertEqual(doc["answers"], 1)
        # The totals count attempts apart from units not run, units not built and answers.
        self.assertEqual(doc["totals"], {"attempts": 1, "not_run": 0, "not_built": 0, "answers": 1})
        (self.root / "STARTED").unlink()
        self.assertIsNone(solve_test.report(self.root)["started"])

    def test_f11_a_named_item_completes_only_when_a_dump_shows_it_named(self):
        # E-F11: an answer read without naming the task's item completed the unit (three units completed by chance).
        # A fixture that names an item completes only when its answer is the truth and a dump of that attempt shows
        # the item where the task names it: the strip's Target or Buffer B reading the position, or cap C92 named with
        # the cap map's line reading its N_c.
        def played(unit, answer, **shell):
            self.n += 1
            return solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}], answer=answer)),
                                       # each case in a run of its own: a unit has at most two attempts
                                       self.root / f"r{self.n}" / "work" / "batch-1" / "u" / "out",
                                       "window" if "lj1" in unit else "chrome",
                                       player=FakeShell(**shell))[1]["completed"]
        kept = solve_test.d02_run.FIXTURES
        solve_test.d02_run.FIXTURES = self.root / "fixtures"
        self.addCleanup(setattr, solve_test.d02_run, "FIXTURES", kept)
        (self.root / "fixtures" / "wj-ia-300").mkdir(parents=True)
        (self.root / "fixtures" / "wj-ia-300" / "fixture.json").write_text("{}")
        wanted = solve_test.unit_fixture("novice", "lv5-wanted")["answer"]["value"]
        held = solve_test.unit_fixture("novice", "lv5-buffer")["answer"]["value"]
        n_c = solve_test.unit_fixture("researcher", "lj1-cap")["answer"]["value"]
        cases = [
            ("novice/lv5-wanted", wanted, {}, False),
            ("novice/lv5-wanted", wanted, {"lines": ["Target", "p3415", "Wanted · derived", wanted]}, True),
            ("novice/lv5-wanted", wanted, {"lines": ["Target · invalid", "p3415"]}, True),
            ("novice/lv5-wanted", wanted, {"lines": ["Target frame", "p3415"]}, False),
            ("novice/lv5-wanted", wanted, {"lines": ["Target", "p0334", "p3415"]}, False),
            ("novice/lv5-wanted", "at p0001", {"lines": ["Target", "p3415"]}, False),
            ("novice/lv5-buffer", held, {"lines": ["Buffer B", "p3599", held]}, True),
            ("novice/lv5-buffer", held, {"lines": ["Buffer A", "p3599", held]}, False),
            ("researcher/lj1-cap", n_c, {"lines": [f"cap C92 · above floor · N_c {n_c} · floor 1"]}, False),
            ("researcher/lj1-cap", n_c, {"lines": [f"cap C92 · above floor · N_c {n_c} · floor 1"],
                                         "extra": {"named": 91}}, True),
            ("researcher/lj1-cap", n_c, {"lines": [f"cap C92 · above floor · N_c {n_c}0"], "extra": {"named": 91}}, False),
            ("researcher/lj1-cap", n_c, {"lines": [f"cap C10 · above floor · N_c {n_c}"], "extra": {"named": 9}}, False),
            # The line names the cell: one that shows the cap's ID is not the task's.
            ("researcher/lj1-cap", n_c, {"lines": [f"cap 91 · above floor · N_c {n_c} · floor 1"], "extra": {"named": 91}}, False),
        ]
        for unit, answer, shell, done in cases:
            with self.subTest(unit=unit, answer=answer, shell=shell):
                self.assertIs(played(unit, answer, **shell), done)
        # A fixture that names nothing keeps the answer alone; an answer after play is held to the same dumps.
        self.assertTrue(played("novice/lv3-residual", 2058, lines=["Residual", "O33 · 2058 of 7200 not exact"]))
        unit, ledger = "novice/lv5-buffer", self.root / "work"
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("q1"), "chrome",
                            player=FakeShell())
        code, answered = solve_test.answer_unit(unit, self.answer(unit, 1, held), self.out("q2"), ledgers=[ledger])
        self.assertEqual((code, answered["completed"]), (0, False))

    def test_f12_every_value_fixture_needs_its_item_shown_and_an_answer_alone_completes_none(self):
        # E-F12: lv3-residual and lv3-unknown completed on the answer alone, so a script that only wrote the answer
        # completed (the reference batch's ref01 did). Each completes now only when a dump shows the named orbit as the
        # working orbit with that Residual on the strip, in the cell's own words: its word, its value, then the orbit.
        def played(unit, answer, lines=(), n=[0]):
            n[0] += 1
            return solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "Escape"}], answer=answer)),
                                       self.root / f"t{n[0]}" / "work" / "batch-1" / "u" / "out", "chrome",
                                       player=FakeShell(list(lines)))[1]["completed"]
        residual = solve_test.unit_fixture("novice", "lv3-residual")["answer"]["value"]
        cases = [
            ("novice/lv3-residual", residual, [], False),
            ("novice/lv3-residual", residual, [f"Residual {residual}"], False),
            ("novice/lv3-residual", residual, ["Residual", f"O33 · {residual} of 7200 not exact"], True),
            ("novice/lv3-residual", residual, ["Residual · derived", f"O33 · {residual} of 7200 not exact"], True),
            ("novice/lv3-residual", residual, ["Residual", f"O13 · {residual} of 7200 not exact"], False),
            ("novice/lv3-residual", residual, ["Residual", "O33 · 14 of 7200 not exact"], False),
            ("novice/lv3-residual", 14, ["Residual", "O33 · 14 of 7200 not exact"], False),
            # The withdrawn bare form, the cell's value then its orbit, shows nothing any more (ADR-D03.28).
            ("novice/lv3-residual", residual, ["Residual", str(residual), "O33"], False),
            ("novice/lv3-unknown", "unknown", ["Residual", "O14 · unknown"], True),
            ("novice/lv3-unknown", "unknown", ["Residual", "O27 · unknown"], False),
            ("novice/lv3-unknown", "unknown", ["Next", "unknown", "O14"], False),
        ]
        for unit, answer, lines, done in cases:
            with self.subTest(unit=unit, lines=lines):
                self.assertIs(played(unit, answer, lines), done)
        # No value fixture completes on its answer alone, whatever its answer: every one names its item.
        values = [row for row in json.loads((solve_test.LEARN / "fixtures.json").read_text())["fixtures"]
                  if row["answer"] and row["answer"]["kind"] == "value"]
        self.assertEqual({row["id"] for row in values}, set(solve_test.SHOWN))
        for row in values:
            with self.subTest(fixture=row["id"]):
                self.assertFalse(solve_test.shown(row, [{"lines": [["frame", "Solve"]], "named": -1}]))

    def test_f_1_findings_and_friction_reach_the_report_through_the_answer(self):
        # F-1 (Fable, gate 6): the agents' findings and friction were written to a file nothing read, and the report
        # took them from the script, which never carries them. The answer after play carries them: answer_unit copies
        # them into the answered record, and the report reads them from there. An answer may be null (none given).
        defects = self.root / "list.json"
        defects.write_text(json.dumps({"format": "magic600-d03-defects/1", "defects": [
            {"id": "fable-91", "profile": "Novice", "kind": "wrong state",
             "change": [{"file": "tools/looklab/data/learn/levels.json", "path": ["marks", "open"], "op": "set",
                         "value": "shut"}]}]}), encoding="utf-8")
        unit, ledger = "novice/lv5-wanted", self.root / "work"
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("s1"), "chrome",
                            defects_path=defects, seed=7, player=FakeShell())
        said = {"step": 1, "wanted": "name a Target", "tried": "E", "answer": "Target p0334"}
        code, answered = solve_test.answer_unit(unit, self.answer(unit, 1, None, findings=["the mark reads shut"],
                                                                  friction=[said]),
                                                self.out("a1"), seed=7, ledgers=[ledger])
        self.assertEqual((code, answered["completed"], answered["findings"]), (0, False, ["the mark reads shut"]))
        self.assertEqual([(f["unit"], f["wanted"], f["answer"]) for f in answered["friction"]],
                         [(unit, "name a Target", "Target p0334")])
        doc = solve_test.report(self.root, defects)
        self.assertEqual(doc["defects"]["unjudged"][0]["findings"], ["the mark reads shut"])
        self.assertEqual([f["wanted"] for f in doc["friction"]], ["name a Target"])
        # Findings that are not sentences, or friction that is not objects, are refused.
        solve_test.run_unit("novice/lv5-buffer", self.script(unit_script("novice/lv5-buffer", [{"chord": "A"}])),
                            self.out("s2"), "chrome", player=FakeShell())
        for more in ({"findings": [1]}, {"findings": "a sentence"}, {"friction": ["x"]}):
            with self.subTest(more=more), self.assertRaises(ValueError):
                solve_test.answer_unit("novice/lv5-buffer", self.answer("novice/lv5-buffer", 1, None, **more),
                                       self.out(f"b{self.n}"), ledgers=[ledger])

    def test_lv5_wanted_takes_the_place_with_or_without_the_strips_at(self):
        # The acceptance run of 8 December 2026 (A3): the practitioner, the solver and the expert named p3415, read
        # "Wanted · derived pc3415 at p1188" and answered "p1188"; the fixture's value was "at p1188" and same()
        # compares whole texts, so three right readings failed. The strip's phrase stays the value and the bare place is
        # also taken; another place still fails. Each answer is a first attempt in a work tree of its own.
        fixture = solve_test.unit_fixture("novice", "lv5-wanted")
        self.assertEqual(fixture["answer"], {"kind": "value", "value": "at p1188", "also": ["p1188"]})
        shell = FakeShell(lines=["Target", "p3415", "Wanted · derived", "at p1188"])
        steps = [{"chord": "Space"}, {"text": "> target.current.set p3415"}, {"chord": "Enter", "dump": True}]
        for name, answer, done in (("w1", "p1188", True), ("w2", "at p1188", True), ("w3", " p1188 ", True),
                                   ("w4", "p1189", False), ("w5", "at p1189", False)):
            with self.subTest(answer=answer):
                out = self.root / name / "work" / "batch-1" / "u" / "out"
                _, record = solve_test.run_unit("novice/lv5-wanted", self.script(unit_script(
                    "novice/lv5-wanted", steps, answer=answer)), out, "chrome", player=shell)
                self.assertIs(record["completed"], done)

    def test_a_screen_judged_attempt_carries_its_findings_through_an_answer_that_never_completes(self):
        # The acceptance run of 8 December 2026: answer_unit refused every answer file of a fixture judged on its
        # screen ("is judged on its screen, not on an answer"), so lv4-protect's, lv7-macro's and lv8-star's findings
        # after play never reached the report. Such an answer file is now taken for its findings and friction; any
        # answer it carries is recorded and completes nothing, and the screen's own verdict stands either way.
        defects = self.root / "list.json"
        defects.write_text(json.dumps({"format": "magic600-d03-defects/1", "defects": [
            {"id": "fable-93", "profile": "Novice", "kind": "wrong state",
             "change": [{"file": "tools/looklab/data/learn/levels.json", "path": ["marks", "open"], "op": "set",
                         "value": "shut"}]}]}), encoding="utf-8")
        unit, ledger = "novice/lv4-protect", self.root / "work"
        self.assertEqual(solve_test.unit_fixture("novice", "lv4-protect")["answer"]["kind"], "predicate")
        code, played = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("s1"),
                                           "chrome", defects_path=defects, seed=7, player=FakeShell())
        self.assertEqual((code, played["completed"]), (0, False))
        said = {"step": 1, "wanted": "lock O12", "tried": "Space, lock orbit", "answer": "Unlock orbit"}
        code, answered = solve_test.answer_unit(unit, self.answer(unit, 1, None, findings=["the mark reads shut"],
                                                                  friction=[said]),
                                                self.out("a1"), seed=7, ledgers=[ledger])
        self.assertEqual((code, answered["completed"], answered["findings"]), (0, None, ["the mark reads shut"]))
        doc = solve_test.report(self.root, defects)
        self.assertEqual(doc["defects"]["unjudged"][0]["findings"], ["the mark reads shut"])
        self.assertEqual([f["wanted"] for f in doc["friction"]], ["lock O12"])
        self.assertEqual((doc["profiles"]["novice"]["completed"], doc["answers"]), (0, 1))
        # A value in a screen-judged answer is recorded and completes nothing; one answer per attempt still holds.
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}], attempt=2)), self.out("s2"),
                            "chrome", defects_path=defects, seed=7, player=FakeShell())
        code, valued = solve_test.answer_unit(unit, self.answer(unit, 2, "O12 lock: whole orbit"), self.out("a2"),
                                              seed=7, ledgers=[ledger])
        self.assertEqual((code, valued["answer"], valued["completed"]), (0, "O12 lock: whole orbit", None))
        self.assertEqual(solve_test.report(self.root, defects)["profiles"]["novice"]["completed"], 0)
        with self.assertRaises(ValueError):
            solve_test.answer_unit(unit, self.answer(unit, 2, None), self.out("a3"), seed=7, ledgers=[ledger])

    def test_f_2_a_defect_no_agent_saw_is_listed_as_unseen(self):
        # F-2 (Fable, gate 6): a planted defect whose attempts returned no dump to the agent cannot be caught, so it is
        # listed as unseen and is not in the rate over the defects an agent saw (catch_rate_seen). The gate's rate
        # (catch_rate, the outside review's A-13) counts it as not found. With the minors: both are null with no
        # verdict; a judged file must cover every played attempt; completion is reported per unit with the attempt
        # that completed, clean and planted units apart; a profile's units count played attempts only.
        defects = self.root / "list.json"
        defects.write_text(json.dumps({"format": "magic600-d03-defects/1", "defects": [
            {"id": "fable-91", "profile": "novice", "change": [
                {"file": "tools/looklab/data/learn/levels.json", "path": ["marks", "open"], "op": "set", "value": "shut"}]},
            {"id": "fable-92", "profile": "solver", "change": [
                {"file": "tools/looklab/data/learn/levels.json", "path": ["marks", "passed"], "op": "set", "value": "done"}]},
        ]}), encoding="utf-8")

        class Silent(FakeShell):  # the shell exited before its first dump: nothing reached the agent
            def __call__(self, *args):
                super().__call__(*args)
                return [], ["the shell exited 3"]
        seen, unseen, clean = "novice/lv5-wanted", "solver/lv5-buffer", "novice/lv3-residual"
        solve_test.run_unit(seen, self.script(unit_script(seen, [{"chord": "A"}])), self.out("s1"), "chrome",
                            defects_path=defects, seed=7, player=FakeShell(["Target", "p3415"]))
        solve_test.run_unit(unseen, self.script(unit_script(unseen, [{"chord": "A"}])), self.out("s2"), "chrome",
                            defects_path=defects, seed=7, player=Silent())
        solve_test.run_unit(clean, self.script(unit_script(clean, [{"chord": "A"}], answer=2058)), self.out("s3"),
                            "chrome", player=FakeShell(["Residual", "O33 · 2058 of 7200 not exact"]))
        doc = solve_test.report(self.root, defects)
        self.assertEqual((doc["defects"]["planted"], doc["defects"]["unseen"]), (["fable-91"], ["fable-92"]))
        self.assertIsNone(doc["defects"]["catch_rate"])
        self.assertEqual(doc["per_unit"][clean], {"attempts": 1, "completed_attempt": 1, "planted": False})
        self.assertEqual(doc["per_unit"][seen], {"attempts": 1, "completed_attempt": None, "planted": True})
        self.assertEqual(doc["split"], {"clean": {"units": 1, "completed": 1}, "planted": {"units": 2, "completed": 0}})
        self.assertEqual(doc["profiles"]["novice"]["units"], 2)
        # A judged file must cover every played attempt; a missing one is refused, never silently unjudged.
        judged = self.root / "judged.json"
        verdicts = {f"{seen}#1": {"found": ["fable-91"], "false_alarms": 0}, f"{clean}#1": {"found": [], "false_alarms": 1}}
        judged.write_text(json.dumps({"format": solve_test.JUDGED_FORMAT, "units": verdicts}), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "solver/lv5-buffer#1"):
            solve_test.report(self.root, defects, judged)
        verdicts[f"{unseen}#1"] = {"found": [], "false_alarms": 0}
        judged.write_text(json.dumps({"format": solve_test.JUDGED_FORMAT, "units": verdicts}), encoding="utf-8")
        doc = solve_test.report(self.root, defects, judged)
        # The outside review's A-13: the gate's rate is over every planted defect (ADR-D03.56), so the unseen one is
        # not found; the rate over the defects an attempt saw stands beside it.
        self.assertEqual((doc["defects"]["found"], doc["defects"]["catch_rate"], doc["defects"]["catch_rate_seen"],
                          doc["defects"]["false_alarms"]), (["fable-91"], 0.5, 1.0, 1))
        # No verdicts at all (nothing played): null, not 0.0.
        empty = self.root / "empty"
        empty.mkdir()
        judged.write_text(json.dumps({"format": solve_test.JUDGED_FORMAT, "units": {}}), encoding="utf-8")
        none = solve_test.report(empty, defects, judged)["defects"]
        self.assertEqual((none["catch_rate"], none["catch_rate_seen"]), (None, None))

    def test_minors_a_late_answer_and_a_short_dump_count(self):
        # Fable's gate-6 minors. An answer to attempt N is refused once attempt N+1 has a record: the agent has seen
        # more by then. A shell that wrote another count of dumps than asked leaves "since" off, and the problem line
        # says so.
        unit, ledger = "novice/lv3-residual", self.root / "work"
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("p1"), "chrome",
                            player=FakeShell(["Residual", "O33 · 2058 of 7200 not exact"]))
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}], attempt=2)), self.out("p2"), "chrome",
                            player=FakeShell(["Residual", "O33 · 2058 of 7200 not exact"]))
        with self.assertRaisesRegex(ValueError, "attempt 2"):
            solve_test.answer_unit(unit, self.answer(unit, 1, 2058), self.out("x1"), ledgers=[ledger])
        code, answered = solve_test.answer_unit(unit, self.answer(unit, 2, 2058), self.out("x2"), ledgers=[ledger])
        self.assertEqual((code, answered["completed"]), (0, True))

        class Short(FakeShell):
            def __call__(self, *args):
                dumps, problems = super().__call__(*args)
                return dumps[:-1], problems
        unit = "novice/lv5-wanted"
        _, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A", "dump": True}, {"chord": "B"}])),
                                        self.out("p3"), "chrome", player=Short())
        self.assertIn("the shell wrote 2 dumps for the script's 3: the steps played are not named in them (since)",
                      record["problems"])

    def test_n1_the_agents_words_pass_and_the_drivers_own_are_still_checked(self):
        # N1: the answer file's agent-written fields (answer, findings, friction, note) are exempt from the leak check,
        # in the file and in the answered record; what the driver itself writes (the out folder's name, the unit, its
        # key) is still checked.
        unit, ledger = "novice/lv5-buffer", self.root / "work"
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("p1"), "chrome",
                            player=FakeShell())
        said = {"step": 1, "wanted": "a clean read", "tried": "B", "answer": "Buffer B · invalid"}
        code, answered = solve_test.answer_unit(
            unit, self.answer(unit, 1, "plant", findings=["a defect in the strip"], friction=[said], note="fable-ish"),
            self.out("a1"), ledgers=[ledger])
        self.assertEqual((code, answered["findings"], answered["answer"]), (0, ["a defect in the strip"], "plant"))
        self.assertEqual(answered["friction"][0]["wanted"], "a clean read")
        for out in (self.root / "work" / "batch-1" / "a2" / "defect-out", self.root / "work" / "batch-1" / "a3" / "plant"):
            with self.subTest(out=out.name), self.assertRaises(ValueError):
                solve_test.answer_unit(unit, self.answer(unit, 1, 1), out, ledgers=[ledger])
        self.assertEqual(solve_test.AGENT_FIELDS, ("answer", "findings", "friction", "note"))

    def test_r_m2_an_answer_finds_the_played_record_among_others_of_its_attempt(self):
        # R-m2: answer_unit took the first record with the key and attempt; a not_run or started record found first
        # refused a valid answer. The played record is preferred; only when none played is the answer refused.
        unit, ledger = "novice/lv3-residual", self.root / "work"
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("p1"), "chrome",
                            player=FakeShell(["Residual", "O33 · 2058 of 7200 not exact"]))
        played = json.loads((self.out("p1") / solve_test.RECORD).read_text(encoding="utf-8"))
        for name, status in (("a0", "not_run"), ("a1", "started"), ("zz", "started")):
            (self.root / "work" / "batch-1" / name / "out").mkdir(parents=True)
            (self.root / "work" / "batch-1" / name / "out" / solve_test.RECORD).write_text(
                json.dumps({**played, "status": status}), encoding="utf-8")
        code, answered = solve_test.answer_unit(unit, self.answer(unit, 1, 2058), self.out("x1"), ledgers=[ledger])
        self.assertEqual((code, answered["completed"]), (0, True))
        # With no played record among them, the answer is refused.
        shutil.rmtree(self.out("p1").parent)
        with self.assertRaises(ValueError):
            solve_test.answer_unit(unit, self.answer(unit, 1, 2058), self.out("x2"), ledgers=[ledger])

    def test_f10_the_brief_names_the_keys_of_the_passed_levels_rows(self):
        # E-F10: a card gave its rows but not their keys, so a blind attempt 1 could not know the finder's key, which
        # the profile has been taught. Each card's keys list every default binding of its rows; a row with no binding
        # gets a null key; a brief holds no key of a row outside the passed levels' cards.
        doc = solve_test.brief("novice", solve_test.unit_fixture("novice", "lv3-residual"))
        lv0 = next(card for card in doc["cards"] if card["level"] == "LV0")
        self.assertIn({"row": "command.find", "key": "Space", "context": "global"}, lv0["keys"])
        self.assertIn({"row": "help.open", "key": "Shift+Slash", "context": "global", "argument": "keys",
                       "label": "Keyboard shortcuts"}, lv0["keys"])
        keymap = json.loads((solve_test.ROOT / "tools/looklab/data/design/keymap.json").read_text(encoding="utf-8"))
        for card in doc["cards"]:
            rows = set(card["rows"])
            self.assertEqual({key["row"] for key in card["keys"]}, rows, card["level"])
            for key in card["keys"]:
                bound = [b for b in keymap["bindings"] if b["command"] == key["row"]]
                if key["key"] is None:
                    self.assertEqual((bound, key), ([], {"row": key["row"], "key": None}))
                else:
                    self.assertIn(key["key"], [b["key"] for b in bound])
        named = {key["row"] for card in doc["cards"] for key in card["keys"]}
        self.assertEqual(named, {row for card in doc["cards"] for row in card["rows"]})
        self.assertEqual(solve_test.brief("newcomer", solve_test.unit_fixture("newcomer", "lv1-locate"))["cards"], [])


class CycleSandbox(Sandbox):
    """Synthetic plays of the star cycle's fixture: a screen for each part of the cycle."""

    UNIT = "practitioner/lv8-star"
    P = "p2561"

    def screens(self) -> list[list[str]]:
        strip = ["Target", self.P, "Wanted", "at p3415"]
        rows = [f"for {self.P}, the Target", "1  len 2  c517.3+ c292.1+"]
        # The draft line's phase cells: the star's word in Core, and row 1 around it after the fill.
        word = "twist(cell 527, axis 1, +1); twist(cell 349, axis 2, -1); twist(cell 527, axis 1, -1); twist(cell 26, axis 2, +1)"
        joined = ["Prepare  empty", "\u25b8 Core  " + word, "Cleanup  empty"]
        around = ["Prepare  c517.3+; c292.1+", "\u25b8 Core  " + word, "Cleanup  c292.1-; c517.3-"]
        return [["Target", "p0334"], strip, strip + rows,
                strip + rows + joined + [f"Core: Three-cycle on roles(Target {self.P}, A p1707, B p0518) added (4 twists in the draft)"],
                strip + rows + around + ["Setup row 1: Prepare and Cleanup set around Core (8 twists in the draft)", "Net \u00b7 passed"],
                strip + ["Committed t-0006: operation (8 twists) (8 moves)"]]

    def play(self, screens: list[list[str]], name: str, **more) -> dict:
        # One dumped step for each screen after the start's.
        steps = [{"chord": "Space", "dump": True} for _ in screens[1:]]

        def shell(name_, script, out, build, state, lane, data, sample):
            return stated([{"do": "step", "lines": [["frame", line] for line in lines]} for lines in screens]), []
        # Each play is a first attempt in a ledger of its own.
        return solve_test.run_unit(self.UNIT, self.script(unit_script(self.UNIT, steps, **more)),
                                   self.root / name / "work" / "batch-1" / "u" / "out", "chrome", player=shell)[1]


class LockFixture(Sandbox):
    """E11 (D03-L-06; PV-4): LV4's fixture, built since sample mode carries out the orbit's lock row. Its predicate is
    one line of the rail's screen text, which the screen gives as one text of 35 lines."""

    UNIT = "novice/lv4-protect"

    def rail(self, locked: tuple[str, ...]) -> str:
        return "\n".join(f"O{n:02d} lock: {'whole orbit' if f'O{n:02d}' in locked else 'none'}" for n in range(35))

    def play(self, last: list[list[str]], name: str, **more) -> dict:
        def shell(name_, script, out, build, state, lane, data, sample):
            return stated([{"do": "start", "lines": [["frame", "Solve"], ["rail", self.rail(("O00", "O06"))]]},
                           {"do": "step", "lines": last}]), []
        return solve_test.run_unit(self.UNIT, self.script(unit_script(self.UNIT, [{"chord": "Space", "dump": True}], **more)),
                                   self.root / name / "work" / "batch-1" / "u" / "out", "chrome", player=shell)[1]

    def test_the_predicate_reads_the_named_orbits_line_of_the_rail(self):
        fixture = solve_test.unit_fixture("novice", "lv4-protect")
        self.assertEqual((fixture["level"], fixture["answer"]), ("LV4", {"kind": "predicate", "value": {"screen": "O12 lock: whole orbit"}}))
        self.assertEqual(solve_test.fixture_lane(fixture), "chrome")
        locked = self.play([["frame", "Locked O12: whole orbit"], ["rail", self.rail(("O00", "O06", "O12"))]], "k1")
        self.assertEqual((locked["status"], locked["completed"]), ("played", True))
        self.assertNotIn("cycle_missing", locked)
        # The status line alone, another orbit's lock, or the line typed in the finder completes nothing.
        for name, last in (("k2", [["frame", "Locked O12: whole orbit"], ["rail", self.rail(("O00", "O06"))]]),
                           ("k3", [["rail", self.rail(("O00", "O06", "O13"))]]),
                           ("k4", [["rail", self.rail(("O00", "O06"))], [solve_test.PALETTE, "O12 lock: whole orbit"]])):
            with self.subTest(play=name):
                self.assertIs(self.play(last, name)["completed"], False)
        # An answer written into the script completes nothing: the fixture reads the screen.
        self.assertIs(self.play([["rail", self.rail(("O00", "O06"))]], "k5", answer="O12 lock: whole orbit")["completed"], False)
        # The profiles that have passed LV4 take it as practice; the newcomer is not asked to.
        self.assertEqual(solve_test.unit_fixture("practitioner", "lv4-protect")["id"], "lv4-protect")
        with self.assertRaises(ValueError):
            solve_test.unit_fixture("newcomer", "lv4-protect")

    def test_the_reference_unit_types_the_lock_row(self):
        path = solve_test.HERE / "d03_reference" / "scripts" / "ref19.json"
        script = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual((script["unit"], script["attempt"]), (self.UNIT, 1))
        self.assertNotIn("answer", script)
        self.assertEqual([step["text"] for step in script["steps"] if "text" in step], ["> protection.orbit.set O12"])
        self.assertEqual({step["chord"] for step in script["steps"] if "chord" in step}, {"Space", "Enter"})


class SaveFixture(Sandbox):
    """B15 (ADR-D01.11; D03-P-21): LV7's fixture, built since sample mode carries out macro.save. Its predicate is the
    Library's row of the name the task gives."""

    UNIT = "practitioner/lv7-macro"

    def play(self, last: list[list[str]], name: str, **more) -> dict:
        def shell(name_, script, out, build, state, lane, data, sample):
            return stated([{"do": "start", "lines": [["frame", "Solve"], ["library", "Three-cycle A"]]}, {"do": "step", "lines": last}]), []
        return solve_test.run_unit(self.UNIT, self.script(unit_script(self.UNIT, [{"chord": "Space", "dump": True}], **more)),
                                   self.root / name / "work" / "batch-1" / "u" / "out", "chrome", player=shell)[1]

    def test_the_predicate_reads_the_librarys_row_of_the_name(self):
        fixture = solve_test.unit_fixture("practitioner", "lv7-macro")
        self.assertEqual((fixture["level"], fixture["answer"]), ("LV7", {"kind": "predicate", "value": {"screen": "First cycle"}}))
        self.assertEqual(solve_test.fixture_lane(fixture), "chrome")
        saved = self.play([["frame", "Library: saved First cycle as a macro (4 twists, from preview #1)"], ["library", "Three-cycle A"], ["library", "First cycle"]], "s1")
        self.assertEqual((saved["status"], saved["completed"]), ("played", True))
        self.assertNotIn("cycle_missing", saved)
        # The status line alone, another name, or the name typed in the finder completes nothing.
        for name, last in (("s2", [["frame", "Library: saved First cycle as a macro (4 twists, from preview #1)"], ["library", "Three-cycle A"]]),
                           ("s3", [["library", "Three-cycle A"], ["library", "First cycles"]]),
                           ("s4", [["library", "Three-cycle A"], [solve_test.PALETTE, "First cycle"]])):
            with self.subTest(play=name):
                self.assertIs(self.play(last, name)["completed"], False)
        # An answer written into the script completes nothing: the fixture reads the screen.
        self.assertIs(self.play([["library", "Three-cycle A"]], "s5", answer="First cycle")["completed"], False)
        # The novice has not reached LV7; the profiles after the practitioner take it as practice.
        self.assertEqual(solve_test.unit_fixture("solver", "lv7-macro")["id"], "lv7-macro")
        with self.assertRaises(ValueError):
            solve_test.unit_fixture("novice", "lv7-macro")

    def test_the_reference_unit_previews_a_record_and_saves_it_under_the_name(self):
        path = solve_test.HERE / "d03_reference" / "scripts" / "ref20.json"
        script = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual((script["unit"], script["attempt"]), (self.UNIT, 1))
        self.assertNotIn("answer", script)
        self.assertEqual([step["text"] for step in script["steps"] if "text" in step], ["> operation.preview macro:Three-cycle A", "> macro.save First cycle"])
        self.assertEqual({step["chord"] for step in script["steps"] if "chord" in step}, {"Space", "Enter"})
        manifest = json.loads((solve_test.HERE / "d03_reference" / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["units"][19], {"id": "ref20", "kind": "solve", "profile": "practitioner", "fixture": "lv7-macro", "script": "scripts/ref20.json",
                                                 "seed": 0, "lane": "chrome", "sealed": False})


class LocateFixture(Sandbox):
    """C25 (LV1; D03-C-17): LV1's fixture, built since sample mode carries out object.locate. Its answer is the place
    the row's line reads, and a dump of the attempt must name the task's piece as the located object."""

    UNIT = "newcomer/lv1-locate"

    def play(self, located: dict | None, name: str, answer: str | None = "p2745") -> dict:
        def shell(name_, script, out, build, state, lane, data, sample):
            views = {"located": located, "zoom": {"Global": 1, "Local": 1}, "panned": []}
            return stated([{"do": "start", "lines": [["frame", "Solve"]], "d03": {"c_views": {**views, "located": None}}},
                           {"do": "step", "lines": [["frame", "Located: pc1372 of O25 is at p2745; its Home is p1372"]], "d03": {"c_views": views}}]), []
        more = {} if answer is None else {"answer": answer}
        return solve_test.run_unit(self.UNIT, self.script(unit_script(self.UNIT, [{"chord": "Space", "dump": True}], **more)),
                                   self.root / name / "work" / "batch-1" / "u" / "out", "chrome", player=shell)[1]

    def test_the_answer_needs_a_dump_that_names_the_piece_as_located(self):
        fixture = solve_test.unit_fixture("newcomer", "lv1-locate")
        self.assertEqual((fixture["level"], fixture["answer"]), ("LV1", {"kind": "value", "value": "p2745"}))
        self.assertEqual((solve_test.fixture_lane(fixture), solve_test.SHOWN["lv1-locate"]), ("chrome", "located"))
        here = {"object": "pc1372", "orbit": "O25", "at": "p2745", "global": True, "local": False}
        played = self.play(here, "l1")
        self.assertEqual((played["status"], played["completed"]), ("played", True))
        # The answer with no object located, with another piece located, a wrong answer, or no answer completes nothing.
        self.assertIs(self.play(None, "l2")["completed"], False)
        self.assertIs(self.play({**here, "object": "pc2745"}, "l3")["completed"], False)
        self.assertIs(self.play(here, "l4", answer="p1372")["completed"], False)
        self.assertIs(self.play(here, "l5", answer=None)["completed"], False)
        # The outside review's B-13: the screen says the piece is at p0002 (a defect's screen, say), and the answer
        # gives the key's place, which no screen showed. It completes nothing; the place the screen shows, answered,
        # is a wrong answer.
        self.assertIs(self.play({**here, "at": "p0002"}, "l6")["completed"], False)
        self.assertIs(self.play({**here, "at": "p0002"}, "l7", answer="p0002")["completed"], False)
        self.assertIs(self.play({**here, "at": None}, "l8")["completed"], False)
        # Every profile of the sample's ladder takes it: the newcomer as its own level, the rest as practice.
        for profile in ("novice", "practitioner", "solver", "expert"):
            self.assertEqual(solve_test.unit_fixture(profile, "lv1-locate")["id"], "lv1-locate")

    def test_the_reference_unit_types_the_locate_row_and_answers_with_the_place(self):
        script = json.loads((solve_test.HERE / "d03_reference" / "scripts" / "ref21.json").read_text(encoding="utf-8"))
        self.assertEqual((script["unit"], script["attempt"], script["answer"]), (self.UNIT, 1, "p2745"))
        self.assertEqual([step["text"] for step in script["steps"] if "text" in step], ["> object.locate pc1372"])
        self.assertEqual({step["chord"] for step in script["steps"] if "chord" in step}, {"Space", "Enter"})
        manifest = json.loads((solve_test.HERE / "d03_reference" / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["units"][-1], {"id": "ref21", "kind": "solve", "profile": "newcomer", "fixture": "lv1-locate", "script": "scripts/ref21.json",
                                                 "seed": 0, "lane": "chrome", "sealed": False})
        self.assertEqual(len(manifest["units"]), 21)


class StarCycle(CycleSandbox):
    """E12 (ADR-D03.62): the star cycle's fixture completes only when the attempt's dumps show the whole cycle, part
    by part, and the record names the parts that no dump shows."""

    def test_a_whole_cycle_completes_and_a_part_of_one_does_not(self):
        whole = self.play(self.screens(), "c1")
        self.assertEqual((whole["status"], whole["completed"], whole["cycle_missing"]), ("played", True, []))
        parts = ["named", "set up", "added", "filled", "checked", "committed"]
        for upto, missing in ((2, parts[1:]), (3, parts[2:]), (4, parts[3:]), (5, parts[5:])):
            with self.subTest(screens=upto):
                record = self.play(self.screens()[:upto], f"c{upto + 1}")
                self.assertEqual((record["completed"], record["cycle_missing"]), (False, missing))
        # An answer written into the script completes nothing: the fixture reads screens.
        self.assertFalse(self.play(self.screens()[:2], "c7", answer=self.P)["completed"])
        # The predicate still reads the last screen: a commit seen without the strip is not complete.
        screens = self.screens()
        screens[-1] = [line for line in screens[-1] if line != self.P]
        blind = self.play(screens, "c8")
        self.assertEqual((blind["completed"], blind["cycle_missing"]), (False, []))

    def test_only_the_star_cycles_fixture_reads_a_cycle(self):
        fixture = solve_test.unit_fixture("practitioner", "lv5-wanted")
        self.assertIsNone(solve_test.cycle_parts(fixture, []))
        self.assertTrue(solve_test.cycled(fixture, []))
        unit = "practitioner/lv5-wanted"
        record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("c9"), "chrome",
                                     player=FakeShell())[1]
        self.assertNotIn("cycle_missing", record)
        star = solve_test.unit_fixture("practitioner", "lv8-star")
        self.assertEqual(solve_test.cycle_parts(star, []), ["named", "set up", "added", "filled", "checked", "committed"])
        self.assertFalse(solve_test.cycled(star, []))
        # The newcomer and the novice have not reached LV8; the three profiles at or past it play it.
        for profile, takes in (("newcomer", False), ("novice", False), ("practitioner", True), ("solver", True), ("expert", True)):
            with self.subTest(profile=profile):
                if takes:
                    self.assertEqual(solve_test.unit_fixture(profile, "lv8-star")["id"], "lv8-star")
                else:
                    with self.assertRaises(ValueError):
                        solve_test.unit_fixture(profile, "lv8-star")
        # The brief gives the task and names no file.
        brief = solve_test.brief("practitioner", star)
        self.assertEqual(brief["task"], star["task"])
        self.assertIn("LV8", [card["level"] for card in brief["cards"]])

    def test_the_reference_unit_is_a_unit_script_within_the_caps(self):
        path = solve_test.HERE / "d03_reference" / "scripts" / "ref18.json"
        script, _ = solve_test.load_script(path, self.UNIT)
        self.assertEqual(solve_test.dump_count(script["steps"]), 6)
        self.assertLessEqual(len(script["steps"]), solve_test.CAPS["steps"])
        self.assertEqual(solve_test.fixture_lane(solve_test.unit_fixture("practitioner", "lv8-star")), "chrome")


class Estimate(CycleSandbox):
    """E9 (ADR-D03.62): Track B's estimate in the report. With a completed star cycle it is the layered sum over the
    35 orbits, as an interval between the two targeting policies; with none, the budget per star and the counts. It
    is an estimate on sample data and holds no verdict."""

    def test_the_keystroke_model_counts_keys_and_clicks_and_no_wait(self):
        script = unit_script("practitioner/lv5-wanted", [
            {"chord": "Ctrl+Enter"}, {"text": "abc"}, {"hold": "Shift"}, {"release": "Shift"}, {"wait_ms": 5000},
            {"click": "O25"}])
        model = solve_test.klm(script)
        # Two keys, three characters, one key held; the release and the wait cost nothing; one click.
        self.assertEqual((model["keys"], model["clicks"]), (6, 1))
        self.assertEqual(model["seconds"], round(6 * 0.28 + (0.40 + 1.10 + 2 * 0.10), 2))
        self.assertEqual(solve_test.KLM, {"K": 0.28, "P": 1.10, "H": 0.40, "B": 0.10, "M": 1.35})
        # Every played unit's record carries its script's model time.
        unit = "practitioner/lv5-wanted"
        record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "E"}, {"text": "p1"}])),
                                     self.out("k1"), "chrome", player=FakeShell())[1]
        self.assertEqual(record["klm"], {"keys": 3, "clicks": 0, "seconds": 0.84})

    def test_the_settle_interval_is_the_products_and_adds_no_wait(self):
        session = (ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "Session.cs").read_text(encoding="utf-8")
        self.assertIn("public const double Settle = .4;", session)
        self.assertEqual(solve_test.SETTLE_S, 0.4)
        self.assertLess(solve_test.SETTLE_S, solve_test.KLM["M"])
        durations = load(solve_test.MOTION)["motion"]["durations"]
        self.assertEqual((durations["twist"], durations["twist.queued"]), (220, 110))
        self.assertEqual(solve_test.machine_seconds(56, solve_test.AT_ONCE, durations), 0.0)
        self.assertEqual(solve_test.machine_seconds(56, solve_test.EVERY_TWIST, durations), (220 + 110 * 55) / 1000)

    def test_with_no_completed_cycle_the_report_gives_the_budget_and_the_counts_only(self):
        # A run with a unit of another fixture, and a star cycle that stopped before its commit.
        unit = "practitioner/lv5-wanted"
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("n1"), "chrome",
                            player=FakeShell())
        self.play(self.screens()[:5], "work-n2")
        for run in (self.root / "work", self.root):
            with self.subTest(run=run.name):
                doc = solve_test.report(run)["estimate"]
                self.assertEqual((doc["label"], doc["status"]), ("estimate on sample data", solve_test.NO_CYCLE))
                self.assertEqual(doc["verdict"], solve_test.NO_VERDICT)
                self.assertIsNone(doc["human"])
                self.assertIsNone(doc["hours"])
                self.assertNotIn("by_orbit", doc)
                budget = doc["budget"]
                self.assertEqual(budget["bound_hours"], 3000)
                # A three-cycle solves at most two pieces: 176,520 pieces, 88,260 stars, 122.4 seconds each.
                self.assertEqual(budget["three_cycle_floor"], 122.4)
                self.assertEqual([(row["policy"], row["transfers"]) for row in budget["seconds_per_star"]],
                                 [("buffers", False), ("buffers", True), ("id", False), ("id", True)])
                for row, counted in zip(budget["seconds_per_star"], doc["counts"]["stars"]):
                    self.assertEqual(row["seconds"], round(3000 * 3600 / counted["stars"], 1))
        counts = doc["counts"]
        self.assertEqual((counts["pieces"], counts["expected_wrong_frames"]), (176520, 14470))
        self.assertEqual(counts["table"], "renderer/shell/d03_estimate/star-counts.json")

    def test_a_completed_cycle_gives_the_interval_between_the_policies(self):
        # Two units complete the cycle with scripts of different lengths: the faster one gives the human time.
        slow = self.play(self.screens(), "run", note="x")
        fast_steps = [{"chord": "E", "dump": True} for _ in self.screens()[1:]]
        screens = self.screens()

        def shell(name, script, out, build, state, lane, data, sample):
            return stated([{"do": "step", "lines": [["frame", line] for line in lines]} for lines in screens]), []
        fast = solve_test.run_unit("expert/lv8-star", self.script(unit_script("expert/lv8-star", fast_steps)),
                                   self.root / "run" / "work" / "batch-1" / "e" / "out", "chrome", player=shell)[1]
        self.assertTrue(slow["completed"] and fast["completed"])
        self.assertEqual((slow["klm"]["keys"], fast["klm"]["keys"]), (5, 5))
        doc = solve_test.report(self.root / "run")["estimate"]
        self.assertEqual((doc["label"], doc["status"], doc["verdict"]),
                         ("estimate on sample data", solve_test.ESTIMATED, solve_test.NO_VERDICT))
        self.assertNotIn("budget", doc)
        human = doc["human"]
        # Five keys and one mental act for each of the cycle's six parts. Equal times: the unit's name decides.
        self.assertEqual(human["seconds"], round(5 * 0.28 + 6 * 1.35, 2))
        self.assertEqual((human["cycle"]["unit"], human["mental_acts"]), ("expert/lv8-star", 6))
        self.assertEqual([cycle["unit"] for cycle in human["other_cycles"]], ["practitioner/lv8-star"])
        table = load(solve_test.STAR_COUNTS)
        grid = doc["hours"]["cases"]
        self.assertEqual(len(grid), 8)
        self.assertEqual((doc["hours"]["low"], doc["hours"]["high"]),
                         (min(row["hours"] for row in grid), max(row["hours"] for row in grid)))
        self.assertLess(doc["hours"]["low"], doc["hours"]["high"])
        # The low end by hand: the buffers' stars at the human time alone, and a minute for each orbit.
        low = next(row for row in grid if (row["policy"], row["transfers"], row["machine"]) ==
                   ("buffers", False, solve_test.AT_ONCE))
        stars = table["totals"]["buffers"]["stars"]
        self.assertEqual((low["stars"], low["hours"]), (stars, round((stars * human["seconds"] + 35 * 60) / 3600, 1)))
        self.assertEqual(low["hours"], doc["hours"]["low"])
        # The high end by hand: position-id order with transfers, every twist of each orbit's longest word played.
        high = next(row for row in grid if (row["policy"], row["transfers"], row["machine"]) ==
                    ("id", True, solve_test.EVERY_TWIST))
        total = sum((row["id"]["stars"] + 2 * row["id"]["wrong_frames"] + row["id"]["buffer_stars"]) *
                    (human["seconds"] + (220 + 110 * (row["id"]["longest"] - 1)) / 1000) for row in table["orbits"])
        self.assertEqual(high["hours"], round((total + 35 * 60) / 3600, 1))
        self.assertEqual(high["hours"], doc["hours"]["high"])
        # Stratified by orbit: a row for each of the 35, in the table's order, with both ends.
        rows = doc["by_orbit"]
        self.assertEqual([row["orbit"] for row in rows], [f"O{row['orbit']:02d}" for row in table["orbits"]])
        self.assertAlmostEqual(sum(row["low"]["hours"] for row in rows), low["hours"], delta=2)
        self.assertAlmostEqual(sum(row["high"]["hours"] for row in rows), high["hours"], delta=2)
        # No number of the estimate is set against the bound: the word and the bound are in no branch with hours.
        text = json.dumps(doc)
        self.assertNotIn("3000", text)
        self.assertNotIn("bound_hours", text)
        for word in ("pass", "fail", "within", "exceed"):
            self.assertNotIn(word, text.replace("passed", "").lower() if word == "pass" else text.lower())

    def test_a_cycle_that_failed_or_is_another_fixtures_gives_no_human_time(self):
        # A complete cycle whose play had a problem is a failed unit: it gives no human time.
        screens = self.screens()

        def broken(name, script, out, build, state, lane, data, sample):
            return stated([{"do": "step", "lines": [["frame", line] for line in lines]} for lines in screens]), ["the shell stopped"]
        steps = [{"chord": "Space", "dump": True} for _ in screens[1:]]
        record = solve_test.run_unit(self.UNIT, self.script(unit_script(self.UNIT, steps)),
                                     self.root / "bad" / "work" / "batch-1" / "u" / "out", "chrome", player=broken)[1]
        self.assertEqual((record["status"], record["completed"]), ("failed", False))
        self.assertEqual(solve_test.report(self.root / "bad")["estimate"]["status"], solve_test.NO_CYCLE)
        # A table that is not whole is refused, not read in part.
        table = load(solve_test.STAR_COUNTS)
        for change in ({"solved": None}, {"format": "other"}, {"orbits": table["orbits"][:34]}):
            path = self.root / "counts.json"
            path.write_text(json.dumps({**table, **change}), encoding="utf-8")
            with self.assertRaises(ValueError):
                solve_test.estimate([], path)


class ChromeWindow(Sandbox):
    """The chrome lane's window (the cloud rehearsal's finding on ref20, 8 December 2026): under the engine's headless
    display server --resolution sizes no window, so a unit whose record names 1880x1080 could play in a window that
    folds both side docks. The shell states the window in every dump (window.size, .display_server and .folded) and
    sizes it from the script under that display server; the driver records and logs the first dump's, and fails a
    chrome-lane unit that played in another size or with a dock folded. The read of that fix (its minors 1 and 2): a
    chrome-lane unit whose start states no window fails, and a dock folded in any later dump fails it too."""

    UNIT = "novice/lv5-wanted"

    class Windowed(FakeShell):
        def __init__(self, window, **more):
            super().__init__(**more)
            self.window = window

        def __call__(self, *arguments):
            dumps, problems = super().__call__(*arguments)
            for dump in dumps:  # the shell's own window object: its run facts, then the three this class reads
                dump["window"] = {"foreground": False, "topmost": False, "gave_back": 0, "owner_acted": False,
                                  "size": [self.window["width"], self.window["height"]],
                                  "display_server": self.window["display_server"], "folded": list(self.window["folded"])}
                if self.window["initial"] is not None:
                    dump["window"]["initial"] = list(self.window["initial"])
            return dumps, problems

    # FULL: the engine gave a 64 by 64 window and the driver sized it. TINY: the sizing did not take.
    FULL = {"width": 1880, "height": 1080, "initial": [64, 64], "display_server": "headless", "folded": []}
    TINY = {"width": 64, "height": 64, "initial": [64, 64], "display_server": "headless", "folded": ["left", "right"]}

    def unit(self, name, shell, lane="chrome", unit=None):
        # One unit a play in a test: a second play of a unit in one batch is its second attempt.
        unit = unit or self.UNIT
        steps = [{"text": "> target.current.set p3415"}, {"chord": "Enter"}]
        return solve_test.run_unit(unit, self.script(unit_script(unit, steps, answer="at p1188")),
                                   self.out(name), lane, player=shell)

    def test_a_unit_records_the_window_its_first_dump_states(self):
        code, record = self.unit("w1", self.Windowed(self.FULL, lines=["at p1188"]))
        self.assertEqual((code, record["status"], record["problems"]), (0, "played", []))
        self.assertEqual(record["window"], self.FULL)
        self.assertEqual(record["resolution"], solve_test.PLAYED_RESOLUTION)
        self.assertEqual(json.loads((self.out("w1") / "solve-test.json").read_text(encoding="utf-8"))["window"], self.FULL)

    def test_a_chrome_unit_that_played_with_a_folded_dock_fails(self):
        code, record = self.unit("w2", self.Windowed(self.TINY, lines=["at p1188"]))
        self.assertEqual((code, record["status"]), (1, "failed"))
        self.assertEqual(record["window"], self.TINY)
        self.assertEqual(record["problems"], ["the unit played in a 64x64 window (headless) with the left and right docks "
                                              "folded, and its record names 1880x1080"])
        # One dock folded at the record's size is a failure too (the window's room, not its width, can fold a dock),
        # and so is another size with no dock folded.
        one = {**self.FULL, "folded": ["right"]}
        self.assertEqual(solve_test.window_problem(one, "1880x1080"),
                         "the unit played in a 1880x1080 window (headless) with the right dock folded, and its record "
                         "names 1880x1080")
        other = {**self.FULL, "width": 1920}
        self.assertEqual(solve_test.window_problem(other, "1880x1080"),
                         "the unit played in a 1920x1080 window (headless) with no dock folded, and its record names "
                         "1880x1080")
        self.assertIsNone(solve_test.window_problem(self.FULL, "1880x1080"))

    def test_a_chrome_unit_whose_start_states_no_window_fails(self):
        # A shell built before the field: the record carries no window, and the chrome lane cannot hold the unit to
        # its record, so the unit fails. The window lane records none and is not judged.
        none = "the unit's start dump states no window, so its window cannot be held to the 1880x1080 its record names"
        code, record = self.unit("w3", FakeShell(lines=["at p1188"], window=None))
        self.assertEqual((code, record["status"], record["window"], record["problems"]), (1, "failed", None, [none]))
        code, record = self.unit("w3w", FakeShell(lines=["at p1188"], window=None), lane="window", unit="practitioner/lv5-wanted")
        self.assertEqual((code, record["window"], record["problems"]), (0, None, []))
        self.assertEqual(solve_test.window_problem(None, "1880x1080"), none)
        self.assertIsNone(solve_test.played_window([]))
        self.assertIsNone(solve_test.played_window([{"window": {"foreground": False, "topmost": False}}]))
        # A dump with the size and no initial size: the line says so and the check is the same.
        bare = solve_test.played_window([{"window": {"size": [1880, 1080], "display_server": "headless", "folded": []}}])
        self.assertEqual(bare, {**self.FULL, "initial": None})
        self.assertEqual(solve_test.window_line(bare), "size=1880x1080 initial=unstated display=headless folded=none")
        self.assertIsNone(solve_test.window_problem(bare, "1880x1080"))

    def test_a_dock_folded_in_a_later_dump_fails_a_chrome_unit(self):
        # The start is the record's window; a step then takes the docks' room, and the later dumps say so.
        class Folding(FakeShell):
            def __call__(self, *arguments):
                dumps, problems = super().__call__(*arguments)
                dumps[-1]["window"]["folded"] = ["right"]
                return dumps, problems

        code, record = self.unit("w5", Folding(lines=["at p1188"]))
        self.assertEqual((code, record["status"]), (1, "failed"))
        self.assertEqual(record["window"], self.FULL)
        after = record["dumps"] - 1
        self.assertGreaterEqual(after, 1)
        self.assertEqual(record["problems"], [f"the window folded the right dock in 1 of the unit's {after} dumps after its start "
                                              f"(first in dump {after}), and its record names 1880x1080"])
        # The window lane is recorded and not judged, in a later dump as at the start.
        code, record = self.unit("w7", Folding(lines=["at p1188"]), lane="window", unit="practitioner/lv5-wanted")
        self.assertEqual((code, record["problems"]), (0, []))
        # A start that is wrong says so alone: the later dumps of such a window add no second line.
        code, record = self.unit("w8", self.Windowed(self.TINY, lines=["at p1188"]), unit="expert/lv5-wanted")
        self.assertEqual(len(record["problems"]), 1)
        both = {"window": {"size": [1880, 1080], "folded": ["left", "right"]}}
        self.assertEqual(solve_test.fold_problem([{"window": {"size": [1880, 1080], "folded": []}}, dict(both), dict(both)], "1880x1080"),
                         "the window folded the left and right docks in 2 of the unit's 2 dumps after its start (first in dump 1), "
                         "and its record names 1880x1080")
        # The check reads the dumps: none after the start, a later dump with no window object, and no fold.
        start = {"window": {"size": [1880, 1080], "folded": []}}
        self.assertIsNone(solve_test.fold_problem([], "1880x1080"))
        self.assertIsNone(solve_test.fold_problem([{"window": {"size": [64, 64], "folded": ["left"]}}], "1880x1080"))
        self.assertIsNone(solve_test.fold_problem([start, {"do": "step"}, {"window": {"folded": []}}], "1880x1080"))
        self.assertIsNotNone(solve_test.fold_problem([start, {"do": "step"}, {"window": {"folded": ["left"]}}], "1880x1080"))

    def test_the_window_lane_records_its_window_and_is_not_judged_on_it(self):
        # The window lane plays in a real window on the runner's desktop; the check is the chrome lane's.
        real = {"width": 1500, "height": 1080, "initial": [1500, 1080], "display_server": "Windows", "folded": ["right"]}
        code, record = self.unit("w4", self.Windowed(real, lines=["at p1188"]), lane="window")
        self.assertEqual((code, record["window"], record["problems"]), (0, real, []))

    def test_the_units_log_states_the_window(self):
        kept = solve_test.play
        try:
            # One unit each: a second play of a unit in one batch is its second attempt.
            for name, unit, window, code, line in (
                    ("m1", "novice/lv5-wanted", self.FULL, 0,
                     "size=1880x1080 initial=64x64 display=headless folded=none record=1880x1080"),
                    ("m2", "practitioner/lv5-wanted", self.TINY, 1,
                     "size=64x64 initial=64x64 display=headless folded=left,right record=1880x1080"),
                    ("m3", "expert/lv5-wanted", None, 1, "size=unstated record=1880x1080")):
                solve_test.play = (FakeShell(lines=["at p1188"], window=None) if window is None
                                   else self.Windowed(window, lines=["at p1188"]))
                steps = [{"text": "> target.current.set p3415"}, {"chord": "Enter"}]
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    exit_code = solve_test.main(["--unit", unit, "--script",
                                                 str(self.script(unit_script(unit, steps, answer="at p1188"))),
                                                 "--out", str(self.out(name)), "--lane", "chrome"])
                self.assertEqual(exit_code, code, out.getvalue())
                self.assertIn(f"M600_D03_UNIT_WINDOW unit={unit} lane=chrome {line}\n", out.getvalue())
                self.assertIn("M600_D03_UNIT_PASS" if code == 0 else "M600_D03_UNIT_FAIL", out.getvalue())
        finally:
            solve_test.play = kept

    def test_the_shell_states_the_window_and_sizes_it_under_the_headless_display_server(self):
        shell = ROOT / "renderer" / "shell" / "project"
        driver = (shell / "D02" / "ShellJumble.cs").read_text(encoding="utf-8")
        # The dump's own window object states it, beside the window's other run facts: track A's object holds only
        # what the frame draws (tests/test_d03_a.py), and the display server's name is not drawn.
        stated = driver[driver.index('json.WriteStartObject("window");'):]
        stated = stated[:stated.index("json.WriteEndObject();")]
        for pin in ("var windowSize = GetWindow().Size;", 'json.WriteStartArray("size");',
                    'json.WriteStartArray("initial");', "json.WriteNumberValue(_initial.X);",
                    'json.WriteString("display_server", DisplayServer.GetName());', 'json.WriteStartArray("folded");',
                    'if (_frame.Folds(DockSide.Left)) json.WriteStringValue("left");',
                    'if (_frame.Folds(DockSide.Right)) json.WriteStringValue("right");'):
            self.assertIn(pin, stated)
        self.assertNotIn('"window"', (shell / "D03" / "RowsA.cs").read_text(encoding="utf-8"))
        for pin in ('public const string HeadlessServer = "headless";',
                    "public static Vector2I? Resolution(string? text)",
                    '_resolution = root.TryGetProperty("resolution", out var resolution) && resolution.ValueKind == JsonValueKind.String ? Resolution(resolution.GetString()) : null;',
                    "if (_resolution is { } size && DisplayServer.GetName() == HeadlessServer)",
                    "GetWindow().Size = size;"):
            self.assertIn(pin, driver)
        # The size is set before the window is settled, and only in that branch: a real display server keeps the
        # engine's own window, which --resolution sizes.
        ready = driver[driver.index("public override void _Ready()"):driver.index("public override void _Process(double delta)")]
        self.assertLess(ready.index("GetWindow().Size = size;"), ready.index("D02Window.Settle();"))
        # The engine's size is read first, before the driver sizes anything, and written nowhere else.
        self.assertLess(ready.index("_initial = GetWindow().Size;"), ready.index("if (_resolution is { } size"))
        self.assertEqual(driver.count("_initial = "), 1)
        self.assertEqual(driver.count("GetWindow().Size = "), 1)
        # The played script carries the resolution the record names, which is what the driver reads.
        played = solve_test.played_script(None, [{"chord": "Enter"}])
        self.assertEqual(played["resolution"], solve_test.PLAYED_RESOLUTION)


class StarCounts(unittest.TestCase):
    """E9: the count table is the retained model's own count (renderer/shell/star_counts.py), with its inputs by
    digest, and its first orbit is counted again here on the real model."""

    @classmethod
    def setUpClass(cls):
        import star_counts
        cls.tool = star_counts
        cls.table = load(star_counts.TABLE)

    def test_the_table_names_its_inputs_and_they_are_the_repositorys(self):
        table = self.table
        self.assertEqual((table["format"], table["label"]), (solve_test.STAR_COUNTS_FORMAT, "estimate on sample data"))
        self.assertEqual(table["command"], "python renderer/shell/star_counts.py --write")
        inputs = {key: value for key, value in table["inputs"].items() if key != "scrambled_state"}
        self.assertEqual(inputs, self.tool.inputs())
        self.assertEqual(inputs["scramble_twists"], 1000)
        self.assertRegex(table["inputs"]["scrambled_state"], r"^[0-9a-f]{64}$")
        self.assertIs(table["solved"], True)
        self.assertEqual(sorted(table["policies"]), ["buffers", "id"])

    def test_the_orbits_are_the_census_and_the_order_follows_the_collateral(self):
        table = self.table
        census = load(ROOT / "assets" / "census.json")
        atlas = load(ROOT / "assets" / "seed_atlas.json")
        order = table["order"]
        self.assertEqual(sorted(order), list(range(35)))
        self.assertEqual([row["orbit"] for row in table["orbits"]], order)
        for orbit in range(35):
            for moved in atlas[orbit]["collateral"]:
                self.assertLess(order.index(orbit), order.index(moved), (orbit, moved))
        for row in table["orbits"]:
            mine = census["orbits"][row["orbit"]]
            self.assertEqual((row["pieces"], row["frames"]), (mine["pieces"], mine["orientation_order"]))
        totals = table["totals"]
        self.assertEqual((totals["pieces"], totals["expected_wrong_frames"]), (176520, 14470))
        # ADR-D03.62: a base star runs from 56 twists in O25 to 12,294 in O34.
        base = {row["orbit"]: row["base_star"] for row in table["orbits"]}
        self.assertEqual((base[25], base[34], min(base.values()), max(base.values())), (56, 12294, 56, 12294))

    def test_each_count_adds_up(self):
        table = self.table
        for row in table["orbits"]:
            for policy in table["policies"]:
                counted = row[policy]
                with self.subTest(orbit=row["orbit"], policy=policy):
                    self.assertEqual(counted["stars"], counted["one_star"] + 2 * counted["two_stars"])
                    self.assertGreaterEqual(counted["longest"], row["base_star"])
                    self.assertGreaterEqual(counted["primitives"], row["base_star"] * counted["stars"])
                    self.assertLessEqual(counted["wrong_frames"], row["pieces"] if row["frames"] > 1 else 0)
            # Following the buffers never takes more insertions' stars than position-id order.
            self.assertLessEqual(row["buffers"]["stars"], row["id"]["stars"])
        for policy in table["policies"]:
            for key in ("stars", "wrong_frames", "buffer_stars", "primitives"):
                self.assertEqual(table["totals"][policy][key], sum(row[policy][key] for row in table["orbits"]))
        pieces = table["totals"]["pieces"]
        # About one star for a piece following the buffers, and nearly two in position-id order (ADR-D03.62).
        self.assertTrue(0.95 < table["totals"]["buffers"]["stars"] / pieces < 1.05)
        self.assertTrue(1.90 < table["totals"]["id"]["stars"] / pieces < 2.00)

    def test_the_first_orbit_counts_the_same_again_on_the_real_model(self):
        with contextlib.redirect_stdout(io.StringIO()):
            again = self.tool.table(1)
        self.assertEqual(again["orbits"], self.table["orbits"][:1])
        self.assertEqual(again["inputs"], self.table["inputs"])
        self.assertEqual(again["order"], self.table["order"])
        self.assertIsNone(again["solved"])

    def test_the_tool_writes_nothing_but_its_table_and_no_part_table(self):
        source = (solve_test.HERE / "star_counts.py").read_text(encoding="utf-8")
        self.assertEqual(source.count("write_text("), 1)
        self.assertIn("TABLE.write_text(text", source)
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            self.tool.main(["--write", "--orbits", "1"])


class OutsideReview(Sandbox):
    """The outside review of 8 December 2026 (one round on main 9ba082e1): its findings on the driver, each with the
    case the review gave."""

    answer = Fix.answer

    def test_a14_b12_a_failed_play_completes_nothing(self):
        # The review's case: a unit whose play failed (here its chrome window was the wrong size) showed the fixture's
        # answer in its dumps, so its record said completed and the report credited the attempt.
        unit = "novice/lv5-buffer"
        small = {"size": [1280, 720], "initial": [64, 64], "display_server": "headless", "folded": []}
        shell = FakeShell(["Buffer B", "p3599", "pc2226"], window=small)
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}], answer="pc2226")),
                                           self.out("u1"), "chrome", player=shell)
        self.assertEqual((code, record["status"], record["completed"]), (1, "failed", False))
        doc = solve_test.report(self.root)
        self.assertEqual((doc["profiles"]["novice"]["completed"], doc["profiles"]["novice"]["failed"]), (0, 1))
        self.assertIsNone(doc["per_unit"][unit]["completed_attempt"])
        # The same play in the record's window completes.
        code, good = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}], attempt=2, answer="pc2226")),
                                         self.out("u2"), "chrome", player=FakeShell(["Buffer B", "p3599", "pc2226"]))
        self.assertEqual((code, good["status"], good["completed"]), (0, "played", True))
        self.assertEqual(solve_test.report(self.root)["per_unit"][unit]["completed_attempt"], 2)
        # An answer after a failed play is recorded, and it completes nothing in the report either.
        unit = "novice/lv3-residual"
        failing = FakeShell(["Residual", "O33 \u00b7 2058 of 7200 not exact"], problems=["the shell stopped"])
        code, failed = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("u3"),
                                           "chrome", player=failing)
        self.assertEqual((code, failed["status"], failed["completed"]), (1, "failed", False))
        code, answered = solve_test.answer_unit(unit, self.answer(unit, 1, 2058), self.out("a1"), ledgers=[self.root / "work"])
        self.assertEqual((code, answered["completed"]), (0, True))
        doc = solve_test.report(self.root)
        self.assertIsNone(doc["per_unit"][unit]["completed_attempt"])
        self.assertEqual(doc["profiles"]["novice"]["completed"], 1, "only the attempt that played is credited")
        # A fixture that is judged on nothing stays unjudged when its play fails.
        self.assertIsNone(solve_test.completed({"id": "x"}, {}, []))


    def test_b11_a_chrome_check_plays_in_the_window_its_script_names(self):
        # The review's case: a glance check in the chrome lane at 1999x1200 recorded "played", because the check
        # branch dropped the player's dumps. Its script names 2000x1200.
        name = "help-card"
        script = ROOT / "renderer" / "shell" / "d02_scripts" / f"{name}.json"
        named = load(script)["resolution"]
        width, height = (int(n) for n in named.split("x"))

        def window(w, h, folded=()):
            return {"size": [w, h], "initial": [64, 64], "display_server": "headless", "folded": list(folded)}
        code, record = solve_test.run_unit(f"check/{name}", script, self.out("k1"), "chrome",
                                           player=FakeShell(window=window(width - 1, height)))
        self.assertEqual((code, record["status"]), (1, "failed"))
        self.assertEqual(record["problems"], [f"the check played in a {width - 1}x{height} window (headless), and its "
                                              f"script names {named}"])
        self.assertEqual((record["resolution"], record["window"]["width"]), (named, width - 1))
        # In the script's own window it plays, folded or not: a D02 script may name a window that folds a dock.
        for n, folded in enumerate(((), ("left", "right"))):
            code, record = solve_test.run_unit(f"check/{name}", script, self.out(f"k2{n}"), "chrome",
                                               player=FakeShell(window=window(width, height, folded)))
            self.assertEqual((code, record["status"], record["problems"]), (0, "played", []))
        # A start that states no window cannot be held to the script's.
        code, record = solve_test.run_unit(f"check/{name}", script, self.out("k3"), "chrome", player=FakeShell(window=None))
        self.assertEqual((code, record["status"], record["window"]), (1, "failed", None))
        self.assertIn("states no window", record["problems"][0])
        # The window lane's window is recorded and not judged.
        code, record = solve_test.run_unit(f"check/{name}", script, self.out("k4"), "window",
                                           player=FakeShell(window=window(width - 1, height)))
        self.assertEqual((code, record["status"], record["window"]["width"]), (0, "played", width - 1))
        # A script that names no resolution gives the shell none to size its window to: recorded, not judged.
        bare = ROOT / "renderer" / "shell" / "d02_scripts" / "cap-hover.json"
        self.assertNotIn("resolution", load(bare))
        code, record = solve_test.run_unit("check/cap-hover", bare, self.out("k5"), "chrome",
                                           player=FakeShell(window=window(640, 480)))
        self.assertEqual((code, record["status"], record["resolution"]), (0, "played", None))

    def test_a16_a_unit_script_takes_the_players_pointer_step(self):
        # The review's case: the validator refused D18's pointer step, so a unit could not move to a grip, pick with
        # the pointer or drag out of a view, and the acceptance run could count no pick.
        unit = "novice/lv5-wanted"
        steps = [{"pointer": "move", "at": [0.02, 0.02]}, {"wait_ms": 800}, {"pointer": "press"},
                 {"pointer": "move", "at": [0.5, 0.25], "in": "local", "dump": True}, {"pointer": "move", "to": "Code"},
                 {"pointer": "release"}, {"chord": "Escape"}]
        shell = FakeShell(["Target", "p3415"])
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, steps)), self.out("m1"), "chrome", player=shell)
        self.assertEqual((code, record["status"], record["problems"]), (0, "played", []))
        played = shell.calls[0]["played"]["steps"]
        self.assertEqual(played, [{"pointer": "move", "at": [0.02, 0.02], "quiet": True}, {"wait_ms": 800, "quiet": True},
                                  {"pointer": "press", "quiet": True}, {"pointer": "move", "at": [0.5, 0.25], "in": "local"},
                                  {"pointer": "move", "to": "Code", "quiet": True}, {"pointer": "release", "quiet": True}, {"chord": "Escape"}])
        # The steps are the player's own: its script for D18 uses the same fields.
        d18 = load(ROOT / "renderer" / "shell" / "d02_scripts" / "d03-d-view-drag.json")["steps"]
        fields = {key for step in d18 if "pointer" in step for key in step}
        self.assertEqual(fields, {"pointer", "at", "to"})
        self.assertEqual({step["pointer"] for step in d18 if "pointer" in step}, set(solve_test.POINTER_ACTS))
        driver = (ROOT / "renderer" / "shell" / "project" / "D02" / "ShellJumble.cs").read_text(encoding="utf-8")
        for field in ('step.TryGetProperty("pointer", out var pointer)', 'step.TryGetProperty("at", out var fractions)',
                      'step.TryGetProperty("in", out var pointerView) && pointerView.GetString() == "local"', 'step.TryGetProperty("to", out var target)'):
            self.assertIn(field, driver)
        # A dump names the steps since the last one, a pointer step by its act and its place; the record counts the
        # presses, and the keystroke model a hand to the mouse, three points and two button acts.
        dumps = [json.loads(line) for line in (self.out("m1") / "unit" / "dumps.jsonl").read_text(encoding="utf-8").splitlines()]
        self.assertEqual(dumps[1]["since"][0], {"kind": "pointer", "act": "move", "at": [0.02, 0.02]})
        self.assertEqual(dumps[1]["since"][2:], [{"kind": "pointer", "act": "press"}, {"kind": "pointer", "act": "move", "at": [0.5, 0.25], "in": "local"}])
        self.assertEqual(dumps[2]["since"][0], {"kind": "pointer", "act": "move", "to": "Code"})
        self.assertEqual(record["pointer_presses"], 1)
        K = solve_test.KLM
        self.assertEqual(record["klm"], {"keys": 1, "clicks": 0, "pointer_moves": 3, "pointer_buttons": 2,
                                         "seconds": round(K["K"] + K["H"] + 3 * K["P"] + 2 * K["B"], 2)})
        # A script without one reads as before.
        self.assertEqual(solve_test.klm({"steps": [{"chord": "A"}, {"click": "Commit"}]}),
                         {"keys": 1, "clicks": 1, "seconds": round(K["K"] + K["H"] + K["P"] + 2 * K["B"], 2)})
        # What the player would not play is refused before anything starts.
        for n, (bad, word) in enumerate(((({"pointer": "drag"}), "pointer is one of move, press, release"),
                                         ({"pointer": "press", "at": [0.1, 0.1]}, "carries no place"),
                                         ({"pointer": "move"}, "one of the two"),
                                         ({"pointer": "move", "at": [0.1, 0.1], "to": "Code"}, "one of the two"),
                                         ({"pointer": "move", "at": [0.1, 1.5]}, "two fractions"),
                                         ({"pointer": "move", "at": [0.1]}, "two fractions"),
                                         ({"pointer": "move", "at": [0.1, True]}, "two fractions"),
                                         ({"pointer": "move", "at": [0.1, 0.1], "in": "global"}, '"in" is "local"'),
                                         ({"pointer": "move", "to": ""}, "a control's name"),
                                         ({"pointer": "move", "to": "Code", "in": "local"}, "a control's name"),
                                         ({"pointer": "move", "at": [0.1, 0.1], "ctrl": True}, "is one of chord"),
                                         ({"chord": "A", "at": [0.1, 0.1]}, "is one of chord"))):
            with self.subTest(step=bad):
                with self.assertRaises(ValueError) as refused:
                    solve_test.run_unit(unit, self.script(unit_script(unit, [bad], attempt=2)), self.out(f"bad{n}"), "chrome", player=FakeShell())
                self.assertIn(word, str(refused.exception))
                self.assertFalse(self.out(f"bad{n}").exists(), "a refused unit started")

    def test_b5_a_dump_that_holds_a_rooted_path_is_withheld(self):
        # The review's case: a reopened document's id was its path, the dump wrote it for every tab, and the unit
        # writer's filter knew only the leak words.
        unit = "novice/lv5-wanted"
        for n, path in enumerate(("C:\\Users\\someone\\solves\\mid.sample-log", "D:/solves/sweep.6cs", "\\\\server\\share\\a.sample-log",
                                  "/home/someone/solves/sweep.6cs", "saved to /Users/someone/x.6cs")):
            with self.subTest(path=path):
                shell = FakeShell(["Target", "p3415"], extra={"documents": {"active": "session", "tabs": [{"id": path}]}})
                out = self.out(f"p{n}")

                def raw(*args, shell=shell):
                    dumps, problems = shell(*args)
                    (args[2] / solve_test.d02_run.SCREEN).parent.mkdir(parents=True, exist_ok=True)
                    (args[2] / solve_test.d02_run.SCREEN).write_text(json.dumps(dumps[-1]) + "\n", encoding="utf-8")
                    return dumps, problems
                code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), out,
                                                   "chrome", player=raw, ledgers=[])
                # The record says where the path is, never what it is.
                self.assertEqual((code, record["status"], record["problems"]),
                                 (1, "failed", [f"{solve_test.ROOTED_DUMP} (in documents.tabs.id)"]))
                self.assertEqual((out / "unit" / "dumps.jsonl").read_text(encoding="utf-8"), "")
                self.assertFalse((out / solve_test.RUN / solve_test.d02_run.SCREEN).exists(), "the raw screens went back")
                self.assertNotIn("someone", json.dumps(record))
                shutil.rmtree(self.root / "work")
        # What a screen may say is left as written: a URL, a relative path, a fraction, a pair of words.
        for text in ("https://example.org/a/b", "notes/plan.6cs", "user://logs/a.txt", "2058/7200 not exact", "Global / Local", "and/or",
                     "plan.6cs~1a2b3c4d", "c517.3+ c292.1-", "Target: p3415", "ratio 1:/2", "08/12/2026", "+/-"):
            self.assertFalse(solve_test.rooted({"lines": [["frame", text]]}), text)
        for text in ("C:\\x.6cs", "at C:/x", "//server/share/x".replace("/", "\\"), "/etc/passwd", "(/var/tmp/x)",
                     "/tmp/m600/out", "/root/.cache/x", "/private/var/folders/x", "/Volumes/disk/solves", "/mnt/c/x"):
            self.assertTrue(solve_test.rooted([{"d03": {text: 1}}]) and solve_test.rooted({"a": [text]}), text)
        # The place a record names: the keys down to the text, a list's items unnumbered; a key that is a path is
        # named by the place it is in, and the top of a dump by no key.
        for dumps, place in (([{"a": 1}, {"d03": {"documents": [{"n": 1}, {"id": "C:\\x.6cs"}]}}], "d03.documents.id"),
                             ([{"d03": {"C:\\x.6cs": 1}}], "d03"), ([{"/home/someone/x": 1}], ""), (["D:/x"], ""),
                             ([{"lines": [["frame", "saved to /Users/someone/x.6cs"]]}], "lines"),
                             ([{"a": {"b": "c"}}], None)):
            self.assertEqual(solve_test.rooted_at(dumps), place, dumps)
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("ok"), "chrome",
                                           player=FakeShell(["notes/plan.6cs", "https://example.org/a/b"]))
        self.assertEqual((code, record["problems"]), (0, []))

    def test_b5_a_json_pointer_of_the_sample_references_names_no_folder(self):
        # The cloud rehearsal of 8 December 2026: all 21 reference units failed with exit 1. The rule read any rooted
        # name of two names or more as a path. The sample references name a place in a document by its JSON pointer,
        # the Research panel shows them, and so every dump of the product held one: the dumps were withheld and the
        # unit failed. These are the texts of a dump that a Windows runner wrote (research.lines and
        # error_overlay.diagnostics), and the lines the panel builds from the same sample data.
        said = "composed-s18c.json #/steps/0,/steps/1,/steps/2"
        ref = "research.claim/18/composed:sample/stage-18/composed-s18c.json#/steps/0,/steps/1,/steps/2"
        gate = "historical_gate: sample/stage-18/composed-s18c.json /steps/1"
        for text in ("\u25b8 " + said, said, ref, gate, "/steps/1", "missing: /steps/1, sample/stage-18/d1-tail.json",
                     "#/steps/0", "a.json#/claims/3/steps/0", "(/steps/1)"):
            self.assertFalse(solve_test.rooted({"research": {"lines": [{"text": text, "ref": text}]}}), text)
        # The sample data and the panel still write them so.
        samples = ROOT / "tools" / "looklab" / "data" / "samples"
        panel = (samples / "research" / "panel.json").read_text(encoding="utf-8")
        self.assertIn('"group": "18/composed:sample/stage-18/composed-s18c.json#/steps/0,/steps/1,/steps/2"', panel)
        self.assertIn('"pointer": "/steps/1"', panel)
        research = (ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "Research.cs").read_text(encoding="utf-8")
        self.assertIn('return claim.Pointer.Length > 0 ? name + " #" + claim.Pointer : name;', research)
        self.assertIn('"historical_gate" => "historical_gate: " + J.Text(d, "source") + " " + J.Text(d, "pointer"),',
                      research)
        # A unit whose every dump holds them plays and keeps its dumps and its raw screens.
        unit = "novice/lv5-wanted"
        shell = FakeShell(["Target", "p3415", "\u25b8 " + said, gate], extra={
            "research": {"lines": [{"text": "\u25b8 " + said, "ref": ref}]},
            "error_overlay": {"diagnostics": [{"source": ref, "label": said}]}})
        out = self.out("pointers")

        def raw(*args, shell=shell):
            dumps, problems = shell(*args)
            (args[2] / solve_test.d02_run.SCREEN).parent.mkdir(parents=True, exist_ok=True)
            (args[2] / solve_test.d02_run.SCREEN).write_text(json.dumps(dumps[-1]) + "\n", encoding="utf-8")
            return dumps, problems
        code, record = solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), out, "chrome",
                                           player=raw, ledgers=[])
        self.assertEqual((code, record["status"], record["problems"]), (0, "played", []))
        self.assertEqual(len((out / "unit" / "dumps.jsonl").read_text(encoding="utf-8").splitlines()), 2)
        self.assertTrue((out / solve_test.RUN / solve_test.d02_run.SCREEN).is_file(), "the raw screens were taken away")

    def test_b18_the_played_script_keeps_its_name(self):
        # The review's case: a second global PLAYED, the machine timing's label, renamed the script every unit plays.
        self.assertEqual((solve_test.PLAYED, solve_test.EVERY_TWIST), ("d03-unit", "every twist played"))
        self.assertEqual(solve_test.played_script(None, [{"chord": "A"}])["name"], "d03-unit")
        shell = FakeShell()
        unit = "novice/lv5-wanted"
        solve_test.run_unit(unit, self.script(unit_script(unit, [{"chord": "A"}])), self.out("n1"), "chrome", player=shell)
        self.assertEqual(shell.calls[0]["name"], "d03-unit")

    def test_b9_a_cut_off_write_keeps_the_attempt_counted(self):
        # The review's case: the result was written over the started record in place, a write cut off part way left it
        # unreadable, discovery skipped it, and a new run took attempt 1 again.
        unit = "novice/lv5-wanted"
        script = self.script(unit_script(unit, [{"chord": "A"}]))

        def crash(*args):
            raise RuntimeError("the shell died")
        with self.assertRaises(RuntimeError):
            solve_test.run_unit(unit, script, self.out("q1"), "chrome", player=crash)
        path = self.out("q1") / solve_test.RECORD
        started = path.read_text(encoding="utf-8")
        # A write cut off before the rename leaves the record as it was: the part file is all it touched.
        real = solve_test.os.replace
        solve_test.os.replace = lambda *args: (_ for _ in ()).throw(OSError("killed"))
        self.addCleanup(lambda: setattr(solve_test.os, "replace", real))
        with self.assertRaises(OSError):
            solve_test.write_record(self.out("q1"), {**json.loads(started), "status": "played"})
        solve_test.os.replace = real
        self.assertEqual(path.read_text(encoding="utf-8"), started)
        self.assertEqual(solve_test.attempts(self.out("q2"), json.loads(started)["key"]), 1)
        # The read of the fix: a rename that raises, and a write that raises part way, take the part file away again.
        beside = lambda: sorted(p.name for p in self.out("q1").glob(solve_test.RECORD + "*"))
        self.assertEqual(beside(), [solve_test.RECORD])
        whole = Path.write_text

        def cut(file, data, **how):
            whole(file, data[: len(data) // 2], **how)
            raise OSError("the disk is full")
        Path.write_text = cut
        self.addCleanup(lambda: setattr(Path, "write_text", whole))
        with self.assertRaises(OSError):
            solve_test.write_record(self.out("q1"), {**json.loads(started), "status": "played"})
        Path.write_text = whole
        self.assertEqual((beside(), path.read_text(encoding="utf-8")), ([solve_test.RECORD], started))
        # A writer that is let through leaves nothing beside the record.
        solve_test.write_record(self.out("q1"), json.loads(started))
        self.assertEqual(sorted(p.name for p in self.out("q1").glob(solve_test.RECORD + "*")), [solve_test.RECORD])
        # A record that cannot be read (written by an older driver, or cut off on a file system with no atomic
        # rename) is an attempt nobody can count: the cap fails closed, and nothing of the refused unit starts.
        path.write_text(started[: len(started) // 2], encoding="utf-8")
        with self.assertRaises(ValueError) as refused:
            solve_test.run_unit(unit, script, self.out("q2"), "chrome", player=FakeShell())
        self.assertIn("cannot be read", str(refused.exception))
        self.assertFalse(self.out("q2").exists(), "a refused unit started")
        with self.assertRaises(ValueError):
            solve_test.answer_unit(unit, self.answer(unit, 1, "at p1188"), self.out("a1"), ledgers=[self.root / "work"])
        # The report cannot count it, so it names it.
        self.assertEqual(solve_test.report(self.root)["unreadable"], ["work/batch-1/q1/out"])
        path.write_text(started, encoding="utf-8")
        self.assertEqual(solve_test.report(self.root)["unreadable"], [])


class Runner(unittest.TestCase):
    """The integrator's major on 01301f76 (6 December 2026): the cap holds on a fresh VM only if the runner passes
    --ledger, rooted at every run's pushed results so that a relaunch with a new run_id still sees earlier attempts."""

    def test_the_runners_solve_argv_carries_the_ledger(self):
        runner = (ROOT / "tools" / "cloud" / "windows" / "run.ps1").read_text(encoding="utf-8")
        start = runner.index("$argv = @('-B', 'renderer\\shell\\solve_test.py'")
        argv = runner[start:runner.index(")", runner.index("'--lane', $U.lane", start)) + 1]
        self.assertIn("'--ledger', $LedgerRoot", argv)
        self.assertIn('$LedgerRoot = "$Private\\adr-d03\\$RunTree"', runner)
        self.assertNotIn("run_id", argv, "a ledger of one run's folder resets on a relaunch")
        self.assertIn("--ledger <private clone>\\adr-d03\\<tree>", runner)
        self.assertIn("check units only", runner)
        self.assertIn("passes its own ledger root", runner)

    def test_a_failed_reference_unit_names_its_reason_in_the_gates_line(self):
        """The cloud rehearsal of 8 December 2026: REFERENCE read "fail: exit 1" for 21 units, and no uploaded log said
        why. The gate's line carries the driver's first reason: the first problem of a unit that played and failed, or
        else the driver's last line; a drive path is not in it, and the verdict reads the line as before."""
        runner = (ROOT / "tools" / "cloud" / "windows" / "run.ps1").read_text(encoding="utf-8")
        gate = runner[runner.index("function Invoke-ReferenceGate"):runner.index("function Push-Stopped")]
        exit_code = 'if ($code -ne 0) { $why = "exit $code" } else { $why = Test-ReferenceRun $out }'
        named = "if ($first) { $why = '{0}: {1}' -f $why, $first }"
        self.assertLess(gate.index(exit_code), gate.index(named))
        self.assertIn("if ($code -ne 0 -and $code -ne 4) {", gate)  # a unit not run (exit 4) keeps its own line
        self.assertIn('$first = Get-ReferenceReason $out "$RefRoot\\$($u.id)\\unit.log"', gate)
        reason = runner[runner.index("function Get-ReferenceReason"):runner.index("function Invoke-ReferenceGate")]
        self.assertIn('Get-Content -Raw -LiteralPath "$Out\\solve-test.json" -Encoding UTF8 | ConvertFrom-Json', reason)
        self.assertIn("if ($record.status -eq 'failed' -and $problems.Count -gt 0) { $line = \"$($problems[0])\" }",
                      reason)
        self.assertIn('if ($said.Count -gt 0) { $line = "$($said[$said.Count - 1])" }', reason)
        self.assertLess(reason.index("$record.status -eq 'failed'"), reason.index("Get-Content -LiteralPath $UnitLog"))
        self.assertIn("$line = ($line -replace '\\s+', ' ').Trim()", reason)  # one line: REFERENCE is read by lines
        self.assertIn("'<path>'", reason)
        self.assertIn("if ($line.Length -gt 200) { $line = $line.Substring(0, 200) }", reason)
        # What the gate reads is there on a failure: the record of a unit that played and failed holds its problems,
        # first the play's; a refusal and a stop print one fixed line last.
        sandbox = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: shutil.rmtree(sandbox))
        unit = "novice/lv5-wanted"
        script = sandbox / "s.json"
        script.write_text(json.dumps(unit_script(unit, [{"chord": "A"}])), encoding="utf-8")
        out = sandbox / "work" / "batch-1" / "u" / "out"
        said = "step 1: the frame does not say 'x'"
        code, _ = solve_test.run_unit(unit, script, out, "chrome", ledgers=[],
                                      player=FakeShell(["Target", "p3415"], problems=[said]))
        record = json.loads((out / solve_test.RECORD).read_text(encoding="utf-8"))
        self.assertEqual((code, record["status"], record["problems"][0]), (1, "failed", said))
        # The verdict's reader takes the longer line: the unit's line still parses, and its reason is the whole of it.
        import importlib.util
        spec = importlib.util.spec_from_file_location("rehearsal_d03",
                                                      ROOT / "tools" / "cloud" / "windows" / "rehearsal_d03.py")
        rehearsal = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(rehearsal)
        units = rehearsal.reference_units()
        failed = next(u for u in units if u["lane"] == "chrome")
        why = "fail: exit 1: a dump holds a rooted path: the dumps are withheld (in research.lines.text)"
        lines = [f"reference: {len(units)} units, {len(units) - 1} passed, 0 not run"]
        lines += [f"{u['id']} {u['profile']}/{u['fixture']} {u['lane']} 8 s: {why if u is failed else 'pass'}"
                  for u in units]
        run = sandbox / "adr-d03" / "run" / "r1"
        run.mkdir(parents=True)
        (run / rehearsal.GATE).write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
        self.assertEqual(rehearsal.gate_problems(run, units, False),
                         [f"REFERENCE: {failed['id']} (chrome lane) did not pass: {why}"])

    def test_the_report_runs_after_end_never_from_a_batch_and_on_the_runs_own_folder(self):
        """The integrator's ruling on --report (6 December 2026): run.ps1 itself writes the report once, after END,
        with the decoded list, on the run's own folder; no batch can ask for it."""
        runner = (ROOT / "tools" / "cloud" / "windows" / "run.ps1").read_text(encoding="utf-8")
        unit = runner[runner.index("function Invoke-Unit"):runner.index("function Invoke-Report")]
        self.assertNotIn("--report", unit, "the batch allowlist has no --report form")
        report = runner[runner.index("function Invoke-Report"):runner.index("function Invoke-Batches")]
        self.assertIn("'--report', $RunDir, '--defects', $sealed", report)
        self.assertIn("Get-SealedFile", report)
        self.assertIn("Remove-Item -LiteralPath $sealed", report.split("finally", 1)[1])
        self.assertIn('"$Root\\work\\report.log"', report, "the report's output stays out of the uploaded logs")
        self.assertIn('@("$RunRel/report.json", "$RunRel/warm-up.json")', report)
        self.assertEqual(report.count("return 36"), 3, "every report failure exits 36, its own code")
        self.assertNotIn("return 1", report)
        self.assertIn("36 END was found", runner)
        self.assertNotIn("returns 0, or 1", report)
        batches = runner[runner.index("function Invoke-Batches"):]
        self.assertEqual(runner.count("Invoke-Report $"), 1, "one call, from the END branch only")
        end = batches[batches.index('Test-Path -LiteralPath "$runDir\\END"'):]
        end = end[:end.index("return $status")]
        self.assertIn('$reported = Invoke-Report $runDir $runRel', end)
        self.assertIn("$status = $reported", end)
        self.assertIn('$runDir = "$LedgerRoot\\$($P.run_id)"', batches, "the run's own folder")


if __name__ == "__main__":
    unittest.main()
