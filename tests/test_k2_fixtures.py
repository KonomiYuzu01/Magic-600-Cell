"""The start states of K2's solver-agent benchmark (renderer/shell/k2_reference/fixtures.py): the same twice, complete, opened
again by the host, and nothing in their visible part that the solver is asked to find.

It builds `c600-k2-fixtures` (cargo, offline) and makes every start state twice, in about a minute. Headless source evidence:
no window, no GPU. renderer/bridge/host/tests/k2_fixtures.rs judges the states themselves.
"""
import base64
import contextlib
import copy
import hashlib
import io
import json
import os
import re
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

# Below the CI runner's limit for this check (LONG_CHECK_SECONDS in tools/ci/run_headless.py).
TIME_LIMIT_SECONDS = 2100
EJ_MANIFEST_SHA256 = "0dcea4208b8b6a4f3ba97c12b35caf0eac1ed3e84f67cb3de07670f3da5ecf4e"
EJ_FULL_SESSIONS = (*fixtures.EJ_VISIBLE, "EJ8-h1")

TASKS, SCRIPTS = check.load_all()
BY_TASK = {script["task"]: script for script in SCRIPTS}


def hidden_needles(doc: dict) -> tuple[list[str], list[str], list[str]]:
    """All hidden EJ names, seeds and digests (state digests and canonical word digests)."""
    names, seeds, digests = [], [], []
    for row in doc["states"]:
        if row["hidden"]:
            names.append(row["name"])
            seeds.append(str(row["how"]["seed"]))
            digests.append(row["state_digest"])
            word_bytes = json.dumps(row["word"], separators=(",", ":")).encode("ascii")
            digests.append(hashlib.sha256(word_bytes).hexdigest())
    return names, seeds, digests


def find_hidden_leaks(
    text: str,
    names: list[str],
    seeds: list[str],
    digests: list[str],
    *,
    exclude_digests: set[str] = frozenset(),
) -> list[str]:
    """Finds any hidden EJ name, word-bounded seed, or digest in `text`."""
    hits: list[str] = []
    for name in names:
        if name in text:
            hits.append(f"name:{name}")
    for seed in seeds:
        if re.search(rf"(?<![0-9A-Fa-f]){re.escape(seed)}(?![0-9A-Fa-f])", text):
            hits.append(f"seed:{seed}")
    lower = text.lower()
    for digest in digests:
        if digest not in exclude_digests and digest.lower() in lower:
            hits.append(f"digest:{digest[:12]}")
    return hits


def scan_tree_for_hidden(
    folder: Path,
    names: list[str],
    seeds: list[str],
    digests: list[str],
    *,
    exclude_digests: set[str] = frozenset(),
) -> list[str]:
    """Scans every relative path and file content under `folder` for hidden EJ identifiers."""
    found: list[str] = []
    for path in sorted(folder.rglob("*")):
        rel = path.relative_to(folder).as_posix()
        for hit in find_hidden_leaks(rel, names, seeds, digests, exclude_digests=exclude_digests):
            found.append(f"path {rel}: {hit}")
        if path.is_file():
            body = path.read_bytes().decode("latin-1")
            for hit in find_hidden_leaks(body, names, seeds, digests, exclude_digests=exclude_digests):
                found.append(f"file {rel}: {hit}")
    return found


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
        self.assertEqual((sorted(self.records), self.missing), (sorted(TASKS["order"]), {}), "every task has its recipe")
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
                table = json.loads((ROOT / "docs" / "progress" / "1.0" / "command-table.json").read_text(encoding="utf-8"))
                # An arrangement that no hand made is a step of the layout history, though its row says `none` of one by hand.
                undo = {row["id"]: row["undo"] for row in table["commands"]} | {"work.layout.set": "layout"}
                rows = {kind: [row["row"] for row in record["prepared"] if undo[row["row"]] == kind]
                        for kind in ("journal", "workspace", "layout", "none")}
                self.assertEqual(record["history"], len(start["moves"]), "every prepared move has its name in the script")
                self.assertEqual(len(rows["journal"]), record["history"])
                self.assertEqual(len(rows["workspace"]), len(start["desk"]), "and so has every step of the desk's history")
                self.assertEqual(rows["layout"], ["work.layout.set"] * len(start["layout"]), "and every step of the layout history")
                self.assertEqual(rows["none"], ["protection.orbit.set"] * len(record["locks"]), "a lock stands in no history")
                self.assertEqual([row["order"] for row in record["prepared"]], [*range(1, len(record["prepared"]) + 1)])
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

    def test_the_files_of_the_research_session_lie_beside_the_solve(self):
        self.assertEqual([name for name, record in self.records.items() if record["documents"]], ["M9", "M10"])
        folder = self.folder / "one" / "M9"
        files = {path.relative_to(folder / "files").as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
                 for path in (folder / "files").rglob("*") if path.is_file()}
        self.assertEqual({row["name"]: row["sha256"] for row in self.records["M9"]["documents"]}, files)
        self.assertEqual(sorted(path.name for path in folder.iterdir()), ["files", "session"], "the script opens the research")
        operands = {name: spec["value"] for name, spec in BY_TASK["M9"]["operands"].items()}
        self.assertLessEqual({operands["manifest"], *operands["members"], *operands["inputs"].values()}, set(files))

    def test_the_window_opens_the_second_day_with_the_history_in_its_layout(self):
        # B2 counts one layout step, and opening the history would be one. A solve keeps a layout only as steps of its layout
        # history, which is empty, so the window opens with the first shipped one (`ShellChrome.cs`).
        self.assertEqual(BY_TASK["M2"]["start"]["sessions"]["solve"]["layout"], [])
        shipped = json.loads((ROOT / "tools/looklab/data/design/workspaces.json").read_text(encoding="utf-8"))["workspaces"]
        self.assertIn("history", shipped[0]["arrangement"]["docks"].values())
        window = (ROOT / "renderer/shell/project/ShellChrome.cs").read_text(encoding="utf-8")
        self.assertIn("frame.SelectWorkspace(frame.Workspaces.Order[0]);", window)
        folder = self.folder / "one" / "M2"
        self.assertEqual([path.name for path in folder.iterdir()], ["session"], "no solve that made the script is left")
        self.assertTrue((folder / "session" / "saves" / "session.c600log").is_file(), "the unsaved script")

    def test_the_window_opens_the_tools_task_one_preset_from_the_densest(self):
        self.assertEqual([name for name, script in BY_TASK.items() if script["start"]["sessions"].get("solve", {}).get("layout")], ["M11"])
        design = ROOT / "tools/looklab/data/design"
        shipped = json.loads((design / "workspaces.json").read_text(encoding="utf-8"))["workspaces"][0]
        found = []
        contents = [path.read_bytes() for path in (self.folder / "one" / "M11" / "session" / "objects").iterdir()]
        for record in [json.loads(content) for content in contents if content.startswith(b"{")]:
            payload = record.get("payload")
            if isinstance(payload, str) and len(payload) > 100:
                found.append(base64.b64decode(payload, validate=True))
        self.assertEqual(len(found), 1)
        plain = found[0][3:-1]
        self.assertEqual(int.from_bytes(found[0][:3], "little"), (len(plain) - 1) << 4 | 1 << 20, "one uncompressed Brotli block")
        name, *parts = plain.decode("utf-8").split("\n\x1e\n")
        looks = [dict(line.split("=") for line in parts[at].split("\n")) for at in (0, 6)]
        self.assertEqual((name, [look["density"] for look in looks]), ("Appearance: density default", ["compact", "default"]))
        self.assertEqual({**looks[0], "density": "default"}, looks[1])
        self.assertEqual(parts[1:6], parts[7:12])
        self.assertEqual((parts[1], json.loads(parts[2])), (shipped["id"], shipped["arrangement"]), "the window's first layout")
        system = json.loads((design / "system.json").read_text(encoding="utf-8"))["density"]
        self.assertEqual((system["shipped"], system["presets"][:2]), ("compact", ["compact", "default"]), "from the densest on")

    def test_the_two_logs_lie_beside_the_solve_and_differ_in_one_digit(self):
        folder = self.folder / "one" / "M10"
        files = {path.relative_to(folder / "files").as_posix(): path.read_bytes()
                 for path in (folder / "files").rglob("*") if path.is_file()}
        self.assertEqual({row["name"]: row["sha256"] for row in self.records["M10"]["documents"]},
                         {name: hashlib.sha256(log).hexdigest() for name, log in files.items()})
        self.assertEqual(sorted(path.name for path in folder.iterdir()), ["files", "session"], "no solve that made them is left")
        operands = {name: spec["value"] for name, spec in BY_TASK["M10"]["operands"].items() if spec["given_by"] == "fixture"}
        # In the program a file's name begins with the name of the folder that the solver opened.
        logs = {f"files/{name}": log for name, log in files.items()}
        self.assertEqual(set(operands.values()), set(logs))
        # Neither what the solver is told nor the time of a file says which log is which.
        self.assertEqual(self.records["M10"]["named"], {"the two logs": "files/log-1.c600log and files/log-2.c600log"})
        self.assertEqual(len({(folder / name).stat().st_mtime for name in logs}), 1)
        damaged, good = logs[operands["damaged"]], logs[operands["good"]]
        self.assertEqual((len(damaged), sum(one != other for one, other in zip(damaged, good))), (len(good), 1))
        bad, record = json.loads(damaged), json.loads(good)
        states = [log["payload"]["log"]["saved"]["state"].pop("sha256") for log in (bad, record)]
        self.assertNotEqual(*states)
        self.assertRegex(states[0], r"\A[0-9a-f]{64}\Z")
        self.assertEqual(states[1], record["payload"]["log"]["history"]["moves"][-1]["post"]["sha256"])
        self.assertEqual(bad, record, "nothing but the state that the log records for its end")

    def test_the_solver_of_the_practice_task_is_told_both_boundaries(self):
        prompt = check.marked((check.HERE / "solver_prompt.md").read_text(encoding="utf-8"), "prompt")
        task = next(task for task in TASKS["tasks"] if task["id"] == "M6")
        sent = prompt.replace("{brief}", check.solver_view(task)["brief"]).replace("{n}", str(self.records["M6"]["history"]))
        self.assertIn("The first 3 move history entries are the starting\nposition", sent)
        self.assertIn("In the practice copy, every move history entry that is there right after it opens stays.", sent)

    def test_the_earlier_entry_is_a_name_of_the_journal(self):
        record = self.records["M11"]
        first, *_, last = record["prepared"][:record["history"]]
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
        # The names that the program shows and reads back, never a number: a solver types what it is told.
        written = self.records["M3"]["names"]
        self.assertEqual(self.records["M3"]["named"], {
            "X": written["X"], "Z": written["Z"], "the two buffer places": f"{written['A']} and {written['B']}"})
        for operand, name in [*written.items(), *self.records["M5"]["names"].items()]:
            self.assertRegex(name, r"\A@?O\d\d\.C\d+(\.[a-d]+)?\Z")
            self.assertEqual(name.startswith("@"), operand in ("A", "B", "X.home"))
        self.assertEqual(written["X.home"], "@" + written["X"])
        self.assertEqual(self.records["M11"]["named"], {"this control": "Unlock orbit"})
        given = {name: spec["value"] for name, spec in BY_TASK["M9"]["operands"].items() if spec["given_by"] == "fixture"}
        self.assertEqual(self.records["M9"]["named"], {
            "the archive manifest": given["manifest"], "the claim files": " and ".join(given["members"])})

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
                        value, noun = spec["value"], check.NOUNS.get(spec["type"], operand.rsplit(".", 1)[-1]).split("|")[0]
                        said = f"{noun} {value}" if isinstance(value, int) else str(value)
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

    def test_the_part_that_a_file_plays_is_a_hint(self):
        # The program's list has every file, and the task names the claim files itself; no text may single out another one.
        record, inputs = self.records["M9"], BY_TASK["M9"]["operands"]["inputs"]["value"]
        named = {inputs[role]: role for role in inputs if inputs[role] in BY_TASK["M9"]["operands"]["members"]["value"]}
        self.assertEqual(set(named.values()), {"jams"})
        for role, name in inputs.items():
            planted = copy.deepcopy(record)
            planted["named"]["a hint"] = f"use {name}"
            self.assertEqual(fixtures.leaks(BY_TASK["M9"], planted), [] if name in named else ["B9 inputs"], role)
        planted = copy.deepcopy(record)
        planted["documents"][0]["name"] = f"the {BY_TASK['M9']['operands']['checker']['value']} table"
        self.assertEqual(fixtures.leaks(BY_TASK["M9"], planted), ["B9 checker"])

    def test_an_incomplete_answer_makes_no_record(self):
        made = {"task": "M1", "session": "M1/session", "puzzle": "jumble-off", "state_digest": "0" * 64, "history": 0,
                "prepared": [], "locks": [], "library": [], "documents": [], "operands": {}, "names": {}}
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
        canon = json.dumps(doc, separators=(",", ":"), sort_keys=True).encode("ascii")
        self.assertEqual(hashlib.sha256(canon).hexdigest(), EJ_MANIFEST_SHA256)
        self.assertEqual(doc["format"], "m600-k2-ej-words/1")
        self.assertEqual(doc["order"], list(fixtures.EJ_TASKS))
        by_name = {row["name"]: row for row in doc["states"]}
        self.assertEqual(list(by_name), list(fixtures.EJ_TASKS))
        for name, row in by_name.items():
            with self.subTest(name):
                expected_height = 4 if name.startswith("EJ4") else 6 if name.startswith("EJ6") else 8
                expected_len = 1227 if expected_height == 8 else 500
                self.assertEqual(row["height"], expected_height)
                self.assertEqual(row["hidden"], "-h" in name)
                self.assertEqual(len(row["word"]), expected_len)
                self.assertTrue(all(
                    isinstance(pair, list) and len(pair) == 2
                    and 0 <= pair[0] < 600 and 0 <= pair[1] < 60
                    for pair in row["word"]
                ))
                heights = {int(k): v for k, v in row["heights"].items()}
                self.assertEqual(sum(heights.values()), 177_120)
                self.assertEqual(row["off"], 177_120 - heights.get(0, 0))
                self.assertEqual(max(heights), expected_height)
        self.assertEqual(by_name["EJ4"]["off"], 122_499)
        self.assertEqual(by_name["EJ4"]["heights"], {"0": 54_621, "2": 121_744, "4": 755})
        self.assertEqual(by_name["EJ6"]["off"], 120_259)
        self.assertEqual(by_name["EJ6"]["heights"], {"0": 56_861, "2": 119_983, "4": 189, "6": 87})
        self.assertTrue(doc["seeds_tried"])
        # Default run makes none of the EJ states.
        self.assertTrue(set(fixtures.EJ_TASKS).isdisjoint(self.records))
        self.assertTrue(set(fixtures.EJ_TASKS).isdisjoint(self.missing))
        self.assertTrue(set(fixtures.EJ_TASKS).isdisjoint(p.name for p in (self.folder / "one").iterdir()))

    def test_ej_leak_checks_cover_packet_visible_sessions_errors_and_private_output(self):
        doc = json.loads(fixtures.EJ_WORDS.read_text(encoding="utf-8"))
        names, seeds, digests = hidden_needles(doc)
        self.assertEqual(len(names), 9)
        self.assertEqual(len(seeds), 9)
        self.assertEqual(len(digests), 18)

        # 1. Texts of the packet and solver-facing projections.
        for path in (check.HERE / "tasks.json", check.HERE / "solver_prompt.md", check.HERE / "packet.md"):
            self.assertEqual(find_hidden_leaks(path.read_text(encoding="utf-8"), names, seeds, digests), [], path.name)
        for task in TASKS["tasks"]:
            view = json.dumps(check.solver_view(task), sort_keys=True)
            self.assertEqual(find_hidden_leaks(view, names, seeds, digests), [], task["id"])

        # 2. Every visible made session (relative paths and file contents).
        for name in self.records:
            self.assertEqual(scan_tree_for_hidden(self.folder / "one" / name, names, seeds, digests), [], name)

        # 3. Checker error messages with injected hidden metadata stay sanitized.
        tampered = copy.deepcopy(doc)
        tampered["states"][0]["how"]["seed"] = int(seeds[0])
        tampered["states"][0]["state_digest"] = digests[0]
        bad_words = self.folder / "injected_hidden.json"
        bad_words.write_text(json.dumps(tampered, separators=(",", ":"), sort_keys=True) + "\n", encoding="utf-8")
        err_out = self.folder / "err_out"
        done = subprocess.run(
            [str(self.binary), "--assets", str(ROOT / "assets"), "--menu", str(check.MENU),
             "--words", str(bad_words), "--out", str(err_out), "--task", "EJ4"],
            capture_output=True, encoding="utf-8", check=False,
        )
        self.assertNotEqual(done.returncode, 0)
        self.assertEqual(done.stdout, "")
        self.assertFalse(err_out.exists())
        self.assertEqual(find_hidden_leaks(done.stdout + done.stderr, names, seeds, digests), [])

        missing_hidden = subprocess.run(
            [str(self.binary), "heights", "--assets", str(ROOT / "assets"), "--menu", str(check.MENU),
             "--session", str(self.folder / names[0])],
            capture_output=True, encoding="utf-8", check=False,
        )
        self.assertNotEqual(missing_hidden.returncode, 0)
        self.assertEqual(missing_hidden.stdout, "")
        self.assertEqual(find_hidden_leaks(missing_hidden.stdout + missing_hidden.stderr, names, seeds, digests), [])

        # 4. Private output stays private: fixtures.main writes hidden task lines only to --log, not stdout/stderr.
        private_log = self.folder / "private.log"
        fake_records = {
            "EJ4": {"history": 501, "state_digest": doc["states"][0]["state_digest"]},
            names[0]: {"history": 501, "state_digest": digests[0]},
        }
        said = io.StringIO()
        before_argv = sys.argv
        sys.argv = ["fixtures.py", str(self.folder / "priv_out"), "--log", str(private_log), "--task", "EJ4", "--task", names[0]]
        try:
            with mock.patch.object(fixtures, "make", return_value=(fake_records, {})), \
                    contextlib.redirect_stdout(said), contextlib.redirect_stderr(said):
                code = fixtures.main()
        finally:
            sys.argv = before_argv
        self.assertEqual(code, 0)
        self.assertEqual(find_hidden_leaks(said.getvalue(), names, seeds, digests), [])
        self.assertIn("hidden EJ tasks: 1 made", said.getvalue())
        log_text = private_log.read_text(encoding="utf-8")
        self.assertIn(names[0], log_text)
        self.assertIn(digests[0], log_text)

        # The checks of a made state name no hidden task when they fail.
        row = {"task": names[0], "off": -1, "heights": {}}
        broken = {"files_digest": "", "session": f"{names[0]}/session", "state_digest": digests[0]}
        for refused in (
            lambda: fixtures.ej_record_of(row, self.folder),
            lambda: fixtures.ej_record_of(row | {"off": 0, "heights": {names[0]: digests[0]}}, self.folder),
            lambda: fixtures.answers("", [names[0]]),
            lambda: fixtures.answers(json.dumps({"task": names[0]}), [names[0]]),
            lambda: fixtures.verify_ej(self.binary, self.folder, {names[0]: broken}),
        ):
            with self.assertRaises(ValueError) as caught:
                refused()
            self.assertEqual(find_hidden_leaks(str(caught.exception), names, seeds, digests), [])
        # 5. Positive controls: planted hidden name, seed, or digest in text or relative path is caught.
        plant_dir = self.folder / "planted_leak"
        (plant_dir / f"note-{seeds[0]}.txt").parent.mkdir(parents=True)
        (plant_dir / f"note-{seeds[0]}.txt").write_text(f"{names[0]} {digests[0]}", encoding="utf-8")
        hits = scan_tree_for_hidden(plant_dir, names, seeds, digests)
        self.assertTrue(any(f"seed:{seeds[0]}" in h and h.startswith("path ") for h in hits), hits)
        self.assertTrue(any(f"name:{names[0]}" in h for h in hits), hits)
        self.assertTrue(any(f"digest:{digests[0][:12]}" in h for h in hits), hits)

    def test_ci_plan_schedules_full_ej_with_own_limit_and_excludes_from_fast(self):
        sys.path.insert(0, str(ROOT / "tools" / "ci"))
        import run_headless as rh  # noqa: E402
        key = "tests/test_k2_fixtures.py"
        self.assertIn(key, rh.LONG_CHECK_SECONDS)
        self.assertLess(rh.SECONDS[key], TIME_LIMIT_SECONDS)
        self.assertLess(TIME_LIMIT_SECONDS, rh.LONG_CHECK_SECONDS[key])
        self.assertEqual(rh.check_env([key], "full", {}).get("C600_K2_EJ"), "1")
        self.assertNotIn("C600_K2_EJ", rh.check_env([key], "pr", {}))
        mode, _, checks, deferred = rh.plan(["renderer/shell/k2_reference/fixtures.py"], set())
        self.assertEqual(mode, "pr")
        self.assertNotIn([key], checks)
        self.assertIn([key], deferred)
        full_mode, _, full_checks, full_deferred = rh.plan(None, set())
        self.assertEqual((full_mode, full_deferred), ("full", []))
        self.assertIn([key], full_checks)

    @unittest.skipUnless(os.environ.get("C600_K2_EJ") == "1", "full-tier CI sets C600_K2_EJ=1 for EJ replay and sessions")
    def test_ej_full_replay_and_visible_plus_h8_sessions(self):
        t0 = time.monotonic()
        deadline = t0 + TIME_LIMIT_SECONDS
        binary = build(release=True)
        doc = json.loads(fixtures.EJ_WORDS.read_text(encoding="utf-8"))
        by_name = {row["name"]: row for row in doc["states"]}
        names, seeds, digests = hidden_needles(doc)

        # 1. Replay all twelve canonical EJ words in release without making sessions.
        t_replay = time.monotonic()
        replayed = fixtures.replay_ej(binary, timeout=max(1.0, deadline - time.monotonic()))
        replay_s = time.monotonic() - t_replay
        self.assertEqual(replayed, {
            "format": "m600-k2-ej-words/1",
            "manifest_sha256": EJ_MANIFEST_SHA256,
            "replayed": 12,
        })

        # 2. Make only the three visible sessions (EJ4, EJ6, EJ8) and one of height 8 (EJ8-h1).
        out = self.folder / "ej_full"
        records, missing = fixtures.make(binary, out, EJ_FULL_SESSIONS)
        self.assertEqual(missing, {})
        self.assertEqual(list(records), list(EJ_FULL_SESSIONS))
        for name in EJ_FULL_SESSIONS:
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
                self.assertFalse(list((out / name).rglob(f"{name}.json")), "record must not be inside session folder")
                # Leak scan: visible sessions must contain zero hidden names, seeds or digests.
                own = {entry["state_digest"]} if entry["hidden"] else frozenset()
                self.assertEqual(scan_tree_for_hidden(out / name, names, seeds, digests, exclude_digests=own), [], name)
        fixtures.verify_ej(binary, out, records, timeout=max(1.0, deadline - time.monotonic()))
        elapsed = time.monotonic() - t0
        self.assertLessEqual(elapsed, TIME_LIMIT_SECONDS, f"exceeded TIME_LIMIT_SECONDS ({elapsed:.1f}s)")
        print(f"\nC600_K2_EJ=1: 12-word replay {replay_s:.1f}s; 4 sessions + heights total {elapsed:.1f}s", file=sys.stderr)


class LongFixtures(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.binary = build()
        temp = tempfile.TemporaryDirectory(prefix="k2-es-fixtures-")
        cls.addClassCleanup(temp.cleanup)
        cls.folder = Path(temp.name).resolve()

    def test_es_start_state_is_made_checked_reproducible_and_hides_seed(self):
        es_seed = str(check.es_seed())
        one_dir, two_dir = self.folder / "es_one", self.folder / "es_two"
        rec_one, miss_one = fixtures.make(self.binary, one_dir, ("ES",))
        rec_two, miss_two = fixtures.make(self.binary, two_dir, ("ES",))
        self.assertEqual((miss_one, miss_two), ({}, {}))
        self.assertEqual(rec_one, rec_two)
        self.assertEqual(fixtures.digest(one_dir), fixtures.digest(two_dir))
        rec = rec_one["ES"]
        self.assertEqual(json.loads((one_dir / "ES.json").read_text(encoding="utf-8")), rec)
        self.assertEqual(rec["puzzle"], "jumble-off")
        self.assertEqual((rec["locks"], rec["library"], rec["documents"], rec["named"], rec["operands"]), ([], [], [], {}, {}))
        self.assertEqual(rec["history"], 1, "the scramble and the cleared draft are steps of the desk")
        self.assertEqual([row["row"] for row in rec["prepared"]], ["session.scramble", "operation.execute", "operation.phase.edit"])
        self.assertEqual(rec["prepared"][-1]["post"], rec["state_digest"])
        self.assertEqual(rec["files_digest"], fixtures.digest(one_dir / "ES"))
        self.assertFalse(list((one_dir / "ES").rglob("ES.json")))
        # CLI makes ES and prints no seed.
        said = io.StringIO()
        before, sys.argv = sys.argv, ["fixtures.py", str(self.folder / "es_cli"), "--binary", str(self.binary), "--task", "ES"]
        try:
            with contextlib.redirect_stdout(said), contextlib.redirect_stderr(said):
                code = fixtures.main()
        finally:
            sys.argv = before
        self.assertEqual(code, 0, said.getvalue())
        self.assertIn("ES: made,", said.getvalue())
        self.assertNotIn(es_seed, said.getvalue())
        # The ES seed never stands in any text that a solver reads or in packet.md.
        for path in (check.HERE / "long_units.json", check.HERE / "tasks.json", check.HERE / "solver_prompt.md", check.HERE / "packet.md"):
            self.assertNotIn(es_seed, path.read_text(encoding="utf-8"), path.name)
        self.assertNotIn(es_seed, fixtures.told(rec))
        for unit in check.load_long()["tasks"]:
            self.assertNotIn(es_seed, json.dumps(check.solver_view(unit), sort_keys=True))


if __name__ == "__main__":
    unittest.main()
