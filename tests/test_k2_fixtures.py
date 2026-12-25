"""The start states of K2's solver-agent benchmark (renderer/shell/k2_reference/fixtures.py): the same twice, complete, opened
again by the host, and nothing in their visible part that the solver is asked to find.

It builds `c600-k2-fixtures` (cargo, offline) and makes every start state twice, in about a minute. Headless source evidence:
no window, no GPU. renderer/bridge/host/tests/k2_fixtures.rs judges the states themselves.
"""
import contextlib
import copy
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "renderer" / "shell" / "k2_reference"))

import check  # noqa: E402
import fixtures  # noqa: E402

TASKS, SCRIPTS = check.load_all()
BY_TASK = {script["task"]: script for script in SCRIPTS}


def build(*, release: bool = False) -> Path:
    cargo = shutil.which("cargo")
    if cargo is None:
        raise RuntimeError("cargo is not on PATH")
    command = [cargo, "build", "--locked", "--offline", "-p", "c600-shell-host", "--bin", "c600-k2-fixtures"]
    if release:
        command.insert(2, "--release")
    done = subprocess.run(command, cwd=fixtures.BRIDGE, capture_output=True, encoding="utf-8", errors="replace", timeout=1800)
    if done.returncode:
        raise RuntimeError(f"cargo build exited with {done.returncode}\n{done.stderr[-4000:]}")
    profile = "release" if release else "debug"
    return fixtures.BRIDGE / os.environ.get("CARGO_TARGET_DIR", "target") / profile / fixtures.BINARY.name


class Fixtures(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.binary = build()
        temp = tempfile.TemporaryDirectory(prefix="k2-fixtures-")
        cls.addClassCleanup(temp.cleanup)
        cls.folder = Path(temp.name).resolve()
        cls.records, cls.missing = fixtures.make(cls.binary, cls.folder / "one")
        cls.again = fixtures.make(cls.binary, cls.folder / "two")

    def test_the_same_input_gives_the_same_bytes(self):
        self.assertEqual((self.records, self.missing), self.again)
        self.assertEqual(fixtures.digest(self.folder / "one"), fixtures.digest(self.folder / "two"))

    def test_every_task_is_made_or_names_its_missing_packages(self):
        self.assertEqual(sorted([*self.records, *self.missing]), sorted(TASKS["order"]))
        self.assertLessEqual({"M1", "M3", "M4", "M6", "M7", "M8", "M11"}, set(self.records))
        for name, needs in self.missing.items():
            self.assertTrue(needs, name)
            self.assertLessEqual({row["package"] for row in needs}, set(check.PACKAGES), name)
        left = {path.name for path in (self.folder / "one").iterdir()}
        self.assertEqual(left, {*self.records, *(f"{name}.json" for name in self.records)}, "no copy and no refused task")

    def test_a_record_describes_the_start_of_its_script(self):
        digests = {}
        for name, record in self.records.items():
            with self.subTest(name):
                folder = self.folder / "one"
                self.assertEqual(json.loads((folder / f"{name}.json").read_text(encoding="utf-8")), record)
                self.assertEqual(record["files_digest"], fixtures.digest(folder / name))
                self.assertTrue((folder / record["session"] / "journal").is_file())
                self.assertFalse(list((folder / name).rglob(f"{name}.json")), "the record lies beside the folder")
                start = BY_TASK[name]["start"]["sessions"]["solve"]
                self.assertEqual(record["puzzle"], "jumble-on" if start.get("jumble") else "jumble-off")
                self.assertEqual(record["history"], len(record["prepared"]))
                self.assertEqual(record["history"], len(start["moves"]), "every prepared entry has its name in the script")
                self.assertEqual([row["order"] for row in record["prepared"]], [*range(1, record["history"] + 1)])
                if record["prepared"]:
                    self.assertEqual(record["prepared"][-1]["post"], record["state_digest"])
                digests.setdefault(start["state"], set()).add(record["state_digest"])
        self.assertEqual({state for state, found in digests.items() if len(found) != 1}, set())
        self.assertEqual(self.records["M6"]["state_digest"], self.records["M11"]["state_digest"])
        self.assertEqual(digests["d0"], digests["s0"])

    def test_the_practice_copy_starts_with_its_opening_and_the_same_turns(self):
        self.assertEqual([name for name, record in self.records.items() if "practice_fixture" in record], ["M6"])
        path = self.folder / "one" / self.records["M6"]["practice_fixture"]
        self.assertTrue(path.is_relative_to(self.folder / "one" / "M6"))
        copied = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(copied["digest"], self.records["M6"]["state_digest"])
        moves = BY_TASK["M6"]["start"]["sessions"]
        self.assertEqual(moves["practice"]["moves"], ["opening", *moves["solve"]["moves"]])
        self.assertEqual(len(copied["committed"]), self.records["M6"]["history"])

    def test_the_solver_of_the_practice_task_is_told_both_boundaries(self):
        prompt = check.marked((check.HERE / "solver_prompt.md").read_text(encoding="utf-8"), "prompt")
        task = next(task for task in TASKS["tasks"] if task["id"] == "M6")
        sent = prompt.replace("{brief}", check.solver_view(task)["brief"]).replace("{n}", str(self.records["M6"]["history"]))
        self.assertIn("The first 3 move history entries are the starting\nposition", sent)
        self.assertIn("In the practice copy, every move history entry that is there right after it opens stays.", sent)

    def test_the_earlier_entry_is_a_name_of_the_journal(self):
        record = self.records["M11"]
        first, *_, last = record["prepared"]
        self.assertEqual((record["operands"]["earlier"], first["event"]), ("e1", "e1"))
        self.assertEqual(last["post"], record["state_digest"])
        self.assertNotEqual(first["post"], record["state_digest"])
        # A saved macro and a lock leave the state alone, so the journal's tree has no event of them.
        self.assertEqual([row.get("event") for row in self.records["M3"]["prepared"]], [None] * 4 + ["e5"])

    def test_the_driver_gets_every_name_of_the_brief(self):
        for task in TASKS["tasks"]:
            if task["id"] in self.records:
                record = self.records[task["id"]]
                self.assertEqual(set(record["named"]), set(check.solver_view(task).get("named", {})))
                self.assertTrue(all(isinstance(text, str) and text for text in record["named"].values()))
        operands = self.records["M3"]["operands"]
        self.assertEqual(self.records["M3"]["named"], {
            "X": f"pc{operands['X']:04}", "Z": f"pc{operands['Z']:04}",
            "the two buffer places": f"p{operands['A']:04} and p{operands['B']:04}"})
        self.assertEqual(self.records["M11"]["named"], {"this control": "Unlock orbit"})

    def test_the_locked_orbit_comes_first_in_the_certified_order(self):
        atlas = json.loads((ROOT / "assets" / "seed_atlas.json").read_text(encoding="utf-8"))
        stages = {row["orbit"]: row["stage"] for row in atlas}
        record = self.records["M3"]
        self.assertEqual(record["locks"], [record["operands"]["P"]])
        self.assertLess(stages[record["operands"]["P"]], stages[33])
        self.assertEqual([record["operands"][name] for name in "AB"], next(row["buffers"] for row in atlas if row["orbit"] == 33))

    def test_the_visible_part_gives_nothing_away(self):
        for name, record in self.records.items():
            self.assertEqual(fixtures.leaks(BY_TASK[name], record), [], name)

    def test_a_planted_solution_is_found(self):
        for name, record in self.records.items():
            script = fixtures.complete(BY_TASK[name], record["operands"])
            for operand, spec in script["operands"].items():
                if spec["given_by"] == "script":
                    with self.subTest(task=name, operand=operand):
                        ty, value = spec["type"], spec["value"]
                        said = f"{check.NOUNS[ty].split('|')[0]} {value}" if ty in check.NOUNS else str(value)
                        planted = copy.deepcopy(record)
                        planted["named"]["a hint"] = said
                        self.assertIn(f"{script['id']} {operand}", fixtures.leaks(BY_TASK[name], planted))
        for words in (self.records["M3"]["library"][1]["letters"], self.records["M3"]["prepared"][-1]["letters"],
                      json.loads(self.records["M3"]["operands"]["K"])["setup"]):
            planted = copy.deepcopy(self.records["M3"])
            planted["library"][0]["name"] = f"word {words}"
            self.assertTrue(fixtures.leaks(BY_TASK["M3"], planted))

    def test_the_shown_name_of_the_chosen_macro_is_a_hint(self):
        # The library lists all three names; only a text that is addressed to the solver gives one of them away.
        record = self.records["M3"]
        self.assertEqual(record["operands"]["S"], "macro/second")
        self.assertEqual([row["name"] for row in record["library"]], ["first", "second", "third"])
        for said in ("use second", "the macro 'Second'", "setup 32", "setup letter 32", "the setup is [32]", "Prepare -32",
                     "Cleanup: 32", "node 2", "setup +32", "setup letter +32", "the setup is [+32]", "Cleanup: +32"):
            planted = copy.deepcopy(record)
            planted["named"]["a hint"] = said
            self.assertTrue(fixtures.leaks(BY_TASK["M3"], planted), said)
        for said in ("the first of them", "a third place", "seconds", "setup 320", "32 places", "setup +320", "+32 places"):
            planted = copy.deepcopy(record)
            planted["named"]["a hint"] = said
            self.assertEqual(fixtures.leaks(BY_TASK["M3"], planted), [], said)

    def test_an_incomplete_answer_makes_no_record(self):
        made = {"task": "M1", "session": "M1/session", "puzzle": "jumble-off", "state_digest": "0" * 64, "history": 0,
                "prepared": [], "locks": [], "library": [], "documents": [], "operands": {}}
        lacks = {"task": "M2", "missing": [{"needs": "view.open", "package": "P3", "code": "x"}]}

        def answer(*rows):
            text = "".join(json.dumps(row) + "\n" for row in rows)
            return mock.patch.object(fixtures.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, text, ""))
        out = self.folder / "mocked"
        (out / "M1").mkdir(parents=True)
        for wanted, rows in ((("M1", "M2"), ()), (("M1", "M2"), (made,)), (("M1",), (made, made)), (("M1",), (made, lacks)),
                             (("M1",), (lacks,)), (("M2",), (lacks | {"missing": []},)), (("M2",), (made | lacks,)),
                             (("M1",), ({"task": "M1"},)), (("M1",), ("M1",)), ((), (made, lacks)), (("M2", "M1"), (made, lacks))):
            with self.subTest(wanted=wanted, rows=rows), answer(*rows), self.assertRaises(ValueError):
                fixtures.make(self.binary, out, wanted)
        self.assertEqual([path.name for path in out.iterdir()], ["M1"], "nothing is written before the whole answer is read")
        with answer(made, lacks):
            records, missing = fixtures.make(self.binary, out, ("M1", "M2"))
        self.assertEqual((list(records), list(missing)), (["M1"], ["M2"]))

    def test_an_operand_that_is_missing_or_malformed_is_refused(self):
        operands = self.records["M3"]["operands"]
        for wrong in ({name: value for name, value in operands.items() if name != "Z"}, operands | {"Z": 177_120},
                      operands | {"orbit": 33}):
            with self.assertRaises(ValueError):
                fixtures.complete(BY_TASK["M3"], wrong)

    def test_a_used_folder_is_never_touched(self):
        used = self.folder / "used"
        used.mkdir()
        (used / "mine.txt").write_text("mine", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "not empty"):
            fixtures.make(self.binary, used, ("M1",))
        self.assertEqual([path.name for path in used.iterdir()], ["mine.txt"])

    def test_the_command_line(self):
        def run(*args):
            """The exit code and all the text of one call."""
            said = io.StringIO()
            before, sys.argv = sys.argv, ["fixtures.py", *map(str, args)]
            try:
                with contextlib.redirect_stdout(said), contextlib.redirect_stderr(said):
                    return fixtures.main(), said.getvalue()
            except SystemExit as end:
                return end.code, said.getvalue()
            finally:
                sys.argv = before

        code, said = run(ROOT / "work" / "k2-fixtures", "--binary", self.binary)
        self.assertEqual((code, "inside the checkout" in said), (2, True))
        self.assertFalse((ROOT / "work" / "k2-fixtures").exists())
        code, said = run(self.folder / "chosen", "--binary", self.binary, "--task", "M1")
        self.assertEqual((code, said.splitlines()[0][:8]), (0, "M1: made"))
        self.assertEqual(run(self.folder / "unknown", "--binary", self.binary, "--task", "M12")[0], 1)
        if self.missing:
            wanted = [part for name in self.missing for part in ("--task", name)]
            code, said = run(self.folder / "refused", "--binary", self.binary, *wanted)
            self.assertEqual(code, 1)
            for name, needs in self.missing.items():
                self.assertIn(f"{name}: refused, waits for {needs[0]['package']} ({needs[0]['needs']})", said)

    def test_ej_words_has_twelve_states_and_default_run_makes_none(self):
        self.assertTrue(fixtures.EJ_WORDS.is_file(), "ej_words.json must exist")
        raw = fixtures.EJ_WORDS.read_bytes()
        self.assertTrue(raw.isascii())
        self.assertNotIn(b"\r", raw)
        doc = json.loads(raw.decode("utf-8"))
        self.assertEqual(doc["format"], "m600-k2-ej-words/1")
        self.assertEqual(doc["order"], list(fixtures.EJ_TASKS))
        by_name = {row["name"]: row for row in doc["states"]}
        self.assertEqual(list(by_name), list(fixtures.EJ_TASKS))
        for name, row in by_name.items():
            with self.subTest(name):
                expected_len = 1227 if name.startswith("EJ8") else 500
                self.assertEqual(len(row["word"]), expected_len)
                self.assertTrue(all(
                    isinstance(pair, list) and len(pair) == 2
                    and 0 <= pair[0] < 600 and 0 <= pair[1] < 60
                    for pair in row["word"]
                ))
                heights = {int(k): v for k, v in row["heights"].items()}
                self.assertEqual(sum(heights.values()), 177_120)
                self.assertEqual(row["off"], 177_120 - heights.get(0, 0))
                if name.startswith("EJ4"):
                    self.assertEqual(max(heights), 4)
                elif name.startswith("EJ6"):
                    self.assertEqual(max(heights), 6)
                else:
                    self.assertGreaterEqual(heights.get(8, 0), 1)
        self.assertEqual(by_name["EJ4"]["off"], 122_499)
        self.assertEqual(by_name["EJ4"]["heights"], {"0": 54_621, "2": 121_744, "4": 755})
        self.assertEqual(by_name["EJ6"]["off"], 120_259)
        self.assertEqual(by_name["EJ6"]["heights"], {"0": 56_861, "2": 119_983, "4": 189, "6": 87})
        self.assertTrue(doc["seeds_tried"])
        # Default run makes none of the EJ states.
        self.assertTrue(set(fixtures.EJ_TASKS).isdisjoint(self.records))
        self.assertTrue(set(fixtures.EJ_TASKS).isdisjoint(self.missing))
        self.assertTrue(set(fixtures.EJ_TASKS).isdisjoint(p.name for p in (self.folder / "one").iterdir()))
        # No hidden EJ name appears in solver-visible files.
        hidden = [name for name in fixtures.EJ_TASKS if "-h" in name]
        visible_files = [
            check.HERE / "tasks.json",
            check.HERE / "solver_prompt.md",
            ROOT / "tools" / "tastelab" / "cards.py",
        ]
        for path in visible_files:
            text = path.read_text(encoding="utf-8")
            for name in hidden:
                self.assertNotIn(name, text, f"{name} leaked into {path.name}")

    @unittest.skipUnless(os.environ.get("C600_SLOW") == "1", "set C600_SLOW=1 to make and verify all twelve EJ sessions")
    def test_all_twelve_ej_sessions_match_words_and_heights(self):
        t0 = time.monotonic()
        binary = build(release=True)
        doc = json.loads(fixtures.EJ_WORDS.read_text(encoding="utf-8"))
        by_name = {row["name"]: row for row in doc["states"]}
        out = self.folder / "ej_all"
        records, missing = fixtures.make(binary, out, fixtures.EJ_TASKS)
        self.assertEqual(missing, {})
        self.assertEqual(list(records), list(fixtures.EJ_TASKS))
        for name in fixtures.EJ_TASKS:
            with self.subTest(name):
                entry = by_name[name]
                record = records[name]
                self.assertEqual(json.loads((out / f"{name}.json").read_text(encoding="utf-8")), record)
                self.assertEqual(record["puzzle"], "jumble-on")
                self.assertEqual(record["state_digest"], entry["state_digest"])
                self.assertEqual(record["off"], entry["off"])
                self.assertEqual(record["heights"], entry["heights"])
                self.assertEqual(record["history"], 1 + len(entry["word"]))
                self.assertEqual(len(record["prepared"]), record["history"])
                self.assertEqual(record["prepared"][-1]["post"], record["state_digest"])
                folder = out / name
                before_digest = fixtures.digest(folder)
                self.assertEqual(record["files_digest"], before_digest)
                self.assertFalse(list(folder.rglob(f"{name}.json")), "record must not be inside session folder")
                if "-h" in name:
                    needle = name.encode("utf-8")
                    for file in folder.rglob("*"):
                        if file.is_file():
                            self.assertNotIn(needle, file.read_bytes(), f"{name} leaked into {file}")
                # Verify `heights` subcommand matches and changes nothing.
                done = subprocess.run(
                    [str(binary), "heights", "--assets", str(ROOT / "assets"), "--menu", str(check.MENU),
                     "--session", str(out / record["session"])],
                    capture_output=True, encoding="utf-8", check=False,
                )
                self.assertEqual(done.returncode, 0, done.stderr)
                lines = [line for line in done.stdout.splitlines() if line.strip()]
                self.assertEqual(len(lines), 1)
                replayed = json.loads(lines[0])
                self.assertEqual(replayed["state_digest"], entry["state_digest"])
                self.assertEqual(replayed["off"], entry["off"])
                self.assertEqual(replayed["heights"], entry["heights"])
                self.assertEqual(fixtures.digest(folder), before_digest)
        elapsed = time.monotonic() - t0
        print(f"\nC600_SLOW=1: all 12 EJ sessions built, resumed, and height-checked in {elapsed:.1f}s", file=sys.stderr)


if __name__ == "__main__":
    unittest.main()
