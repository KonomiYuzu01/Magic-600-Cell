"""Tests for K2's hands-on runner (renderer/shell/k2_reference/handson.py, handson/*.json, packet.md section 13).

The whole way of a run is played on fakes: no window opens, no input is sent and nothing is asked over the network.
Standard library only; passes with or without PYTHONUTF8.
"""
from __future__ import annotations

import http.client
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
K2 = ROOT / "renderer" / "shell" / "k2_reference"
SHIPPED = {"astra": "M5", "neon": "M7"}
sys.path[:0] = [str(K2), str(ROOT / "tests")]

import beside  # noqa: E402
import check  # noqa: E402
import facts  # noqa: E402
import fakes  # noqa: E402
import fixtures  # noqa: E402
import handson  # noqa: E402
import paid  # noqa: E402
import record  # noqa: E402
import rehearse  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import test_k2_rehearse as played  # noqa: E402

SECRET = "Ada Lovelace"


def press(key: str, *mods: str) -> dict:
    return {"do": "press", "key": key, "with": list(mods)}


def typed(row: str) -> list[dict]:
    return [press("Space"), {"do": "type", "text": f"> {row}"}, press("Enter")]


def step(actions: list[dict], *rows: str, changes: bool = False, **over: object) -> dict:
    """A step; its rows are `row` for one that is done, and `row:refused` for one that is not."""
    return {"say": "Press the keys.", "actions": actions, "see": "The window shows it.",
            "host": [{"row": row, "outcome": outcome or "done"} for row, _, outcome in (one.partition(":") for one in rows)],
            "changes": changes} | over


LOOK = step([press("F2")])
PREVIEW = step(typed("operation.preview"), "operation.preview")
COMMIT = step([press("Enter", "Ctrl")], "operation.execute", changes=True)
UNDO = step([press("Z", "Ctrl")], "session.undo", changes=True)


def script(*steps: dict, **over: object) -> dict:
    return {"format": handson.FORMAT, "name": "demo", "minutes": 2, "start": "M5", "steps": list(steps) or [LOOK, PREVIEW, COMMIT, UNDO],
            "questions": ["What was unclear?"]} | over


class HandsonCase(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.program = played.make_product(self.root / "program")
        self.start = self.root / "start"
        self.start.mkdir()
        played.make_start(self.start, "M5")
        self.private = self.root / "private.txt"
        self.private.write_text(SECRET + "\n", encoding="utf-8", newline="\n")
        self.out, self.ledger = self.root / "for-reader", self.root / "no-ledger-here" / "ledger.jsonl"
        self.lines: list[str] = []
        self.windows: list[played.ScriptHostWindow] = []

    def play(self, data: object, out: Path | None = None, *, stream=None, kind=played.ScriptHostWindow, **window: object) -> int:
        path = self.root / "script.json"
        path.write_text(json.dumps(data) + "\n", encoding="utf-8", newline="\n")
        build = facts.read(self.program)["build"]

        def factory(world, clock):
            self.windows.append(kind(world, clock, build=build, **window))
            return self.windows[-1]

        with mock.patch.object(spend, "LEDGER", self.ledger), \
                mock.patch.object(surroundings, "private", lambda path: path.read_text(encoding="utf-8").splitlines() if path else []):
            return handson.main([str(path), str(self.program), str(out or self.out), "--start", str(self.start), "--private", str(self.private)],
                                api=fakes.Windows(), clock=fakes.Clock(), window_factory=factory, stream=stream or self.lines.append)

    def assertNothingForAReader(self, code: int, *words: str) -> None:
        """The run says in a word why it ended, names no folder, and leaves no reader's folder."""
        told = "\n".join(self.lines)
        self.assertEqual(code, 1, told)
        self.assertFalse(self.out.exists())
        for word in words:
            self.assertIn(word, self.lines[-1])
        self.assertNotRegex(told, played.DRIVE_RE)
        self.assertNotIn(self.root.name, told)
        self.assertNotIn("Traceback", told)


class MustNeverHappen(HandsonCase):
    def test_never_a_step_told_as_done_that_was_only_sent(self) -> None:
        for label, steps, window, word in (
                ("nothing was started", [step([press("F2")], "operation.preview")], {}, "step 01"),
                ("another row", [step(typed("operation.check"), "operation.preview")], {}, "step 01"),
                ("refused", [LOOK, PREVIEW], {"refuse_rows": {"operation.preview": "KN5:preview.refused"}}, "step 02"),
                ("done, though a refusal was told", [step(typed("operation.preview"), "operation.preview:refused")], {}, "step 01"),
                ("the state changed", [PREVIEW, COMMIT | {"changes": False}], {}, "the puzzle's state changed"),
                ("the state did not change", [PREVIEW | {"changes": True}], {}, "did not change"),
                ("the state changed beside a look", [PREVIEW, step([press("Enter", "Ctrl")])], {}, "step 02"),
                ("the record is lost", [LOOK, PREVIEW], {"drop_record": True}, "handson")):
            with self.subTest(label):
                self.assertNothingForAReader(self.play(script(*steps), self.out, **window), word)
            self.out = self.root / label.replace(" ", "-")
        self.assertEqual(self.play(script()), 0, self.lines)
        text = (self.out / "sheet.md").read_text(encoding="utf-8")
        self.assertEqual(text.count("- Sent: "), 4)
        self.assertNotIn("Done:", text)
        self.assertIn("- Written down: operation.execute was done; the puzzle's state changed.", text)
        self.assertIn("- Written down: nothing, so that only the picture tells; the puzzle's state stayed as it was.", text)

    def test_never_a_row_that_the_sheet_keeps_silent_about(self) -> None:
        """What the program writes down of a step is what the script names: no row more, whenever it comes, and each in its place."""
        layout = typed("work.layout.set")
        for label, steps, word in (("a step told as writing nothing", [LOOK, step(layout)], "step 02"),
                                   ("one row more", [step([*layout, *typed("operation.preview")], "operation.preview")], "step 01"),
                                   ("the other order", [step([*layout, *typed("operation.preview")], "operation.preview", "work.layout.set")], "step 01")):
            with self.subTest(label):
                self.out = self.root / label.replace(" ", "-")
                self.assertNothingForAReader(self.play(script(*steps)), word, "work.layout.set")
        for label, at, word in (("between two steps", "step 01", "step 02"), ("after the last step", "step 02", "after the last step")):
            with self.subTest(label):
                self.out = self.root / label.replace(" ", "-")

                def late(line: str, at: str = at) -> None:
                    self.lines.append(line)
                    if line.startswith(at + ": nothing"):
                        self.windows[-1]._dispatch("work.layout.set")
                        self.windows[-1].see()  # until the record has it

                self.assertNothingForAReader(self.play(script(LOOK, LOOK), stream=late), word, "work.layout.set")
        self.out = self.root / "named"
        self.assertEqual(self.play(script(step([*layout, *typed("operation.preview")], "work.layout.set", "operation.preview"))), 0, self.lines)
        self.assertIn("- Written down: work.layout.set was done, operation.preview was done; the puzzle's",
                      (self.out / "sheet.md").read_text(encoding="utf-8"))

    def test_never_two_rows_of_one_command_checked_as_one(self) -> None:
        class SecondRefused(played.ScriptHostWindow):
            def _dispatch(self, row, **given):
                super()._dispatch(row, **given)
                self.refuse_rows = {row: "KN5:buffer.refused"}

        class FirstRefused(played.ScriptHostWindow):
            def _dispatch(self, row, **given):
                super()._dispatch(row, **given)
                self.refuse_rows = {}

        twice = step([*typed("buffer.assign A"), *typed("buffer.assign B")], "buffer.assign", "buffer.assign")
        for label, one, given in (("the second refused", twice, {"kind": SecondRefused}),
                                  ("the first refused", twice, {"kind": FirstRefused, "refuse_rows": {"buffer.assign": "KN5:buffer.refused"}}),
                                  ("only one", twice | {"actions": typed("buffer.assign A")}, {}),
                                  ("two, and one is named", twice | {"host": twice["host"][:1]}, {})):
            with self.subTest(label):
                self.out = self.root / label.replace(" ", "-").replace(",", "")
                self.assertNothingForAReader(self.play(script(one), **given), "step 01", "buffer.assign")
        self.out = self.root / "both"
        self.assertEqual(self.play(script(twice)), 0, self.lines)
        self.out = self.root / "one-of-two"
        mixed = twice | {"host": [twice["host"][0], {"row": "buffer.assign", "outcome": "refused"}]}
        self.assertEqual(self.play(script(mixed), kind=SecondRefused), 0, self.lines)

    def test_a_refusal_that_the_script_expects_is_told_as_one(self) -> None:
        self.assertEqual(self.play(script(step([press("Enter", "Ctrl")], "operation.execute:refused"))), 0, self.lines)
        self.assertIn("operation.execute was refused; the puzzle's state stayed", (self.out / "sheet.md").read_text(encoding="utf-8"))

    def test_never_a_picture_of_another_state_than_the_sheet_names(self) -> None:
        self.assertEqual(self.play(script()), 0, self.lines)
        window = self.windows[0]
        # One picture after the last action of each step: 1, 3, 1 and 1 actions, and the state that the step left.
        states = [window.state_stack[0], window.state_stack[0], window.redo_stack[0], window.state_stack[0]]
        for number, (actions, state) in enumerate(zip((1, 4, 5, 6), states), 1):
            self.assertEqual((self.out / f"step-{number:02d}.png").read_bytes(), fakes.picture(f"s{actions}-{state[:6]}"), number)

    def test_a_picture_shows_the_end_of_work_beside_the_window(self) -> None:
        with mock.patch.object(beside, "at_work", side_effect=[True, True, False]):
            self.assertEqual(self.play(script(LOOK)), 0, self.lines)
        evidence = record.read(self.root / "for-reader-run" / "unit" / "evidence")[0]
        self.assertEqual(sum(row["kind"] == "decision" for row in evidence), 3, "the step, one more look and the end")
        self.out = self.root / "endless"
        with mock.patch.object(beside, "at_work", return_value=True):
            self.assertNothingForAReader(self.play(script(LOOK)), "does not end")

    def test_never_a_private_text_a_path_or_a_name_for_a_reader(self) -> None:
        for bad in (f"Ask {SECRET}.", "Open C:\\Users\\someone\\solve.", "Open /home/someone/solve.", "See \\\\server\\share."):
            with self.subTest(bad):
                self.assertNothingForAReader(self.play(script(LOOK | {"say": bad})))
        self.assertEqual(self.windows, [], "a script with a private text was played")
        for late in (SECRET, "C:\\Users\\someone"):  # what only the finished sheet holds
            with self.subTest(late), mock.patch.object(handson, "sheet", return_value=f"# Hands-on\n\n{late}\n"):
                self.assertNothingForAReader(self.play(script(LOOK), self.root / f"late-{len(late)}"), "private text in reach")
                self.assertFalse((self.root / f"late-{len(late)}").exists())
        self.assertEqual(self.play(script()), 0, self.lines)
        for text in (*self.lines, (self.out / "sheet.md").read_text(encoding="utf-8")):
            self.assertNotRegex(text, played.DRIVE_RE)
            self.assertNotIn(self.root.name, text)

    def test_never_a_folder_of_this_computer_in_an_error(self) -> None:
        broken = self.root / "broken.json"
        broken.write_text("{", encoding="utf-8")
        gone = self.root / "gone"
        for label, args in (("no script", [gone, self.program, self.out, "--start", self.start]),
                            ("a broken script", [broken, self.program, self.out, "--start", self.start]),
                            ("no start states", [K2 / "handson" / "astra.json", self.program, self.out]),
                            ("no such start state", [K2 / "handson" / "astra.json", self.program, self.out, "--start", gone]),
                            ("no program", [K2 / "handson" / "astra.json", gone, self.out, "--start", self.start])):
            with self.subTest(label), mock.patch.object(surroundings, "private", lambda path: []):
                self.assertNothingForAReader(handson.main([str(one) for one in args], stream=self.lines.append), "handson: ")

    def test_never_a_session_or_a_build_in_the_readers_folder(self) -> None:
        self.assertEqual(self.play(script()), 0, self.lines)
        self.assertEqual(sorted(p.relative_to(self.out).as_posix() for p in self.out.rglob("*")),
                         ["sheet.md", *(f"step-{n:02d}.png" for n in range(1, 5))])
        self.assertTrue((self.root / "for-reader-run" / "unit" / "evidence").is_dir())
        solve, evidence = self.root / "solve", self.root / "evidence"
        for folder, name in ((solve, "journal"), (evidence, "log-1.jsonl")):
            folder.mkdir()
            (folder / name).write_bytes(b"keep")
        for place in (self.out, self.program / "x", self.start / "x", solve / "x", evidence / "x", ROOT / "x"):
            with self.subTest(place.parent.name):
                count = len(self.windows)
                self.assertEqual(self.play(script(), place), 1)
                self.assertRegex(self.lines[-1], "reader's folder")
                self.assertEqual(len(self.windows), count)
                self.assertFalse(place != self.out and place.exists())

    def test_never_a_hint_at_a_solution(self) -> None:
        state = check.load(self.start / "M5.json") | {"names": {"Q": "O08.C31.b", "A": "@O09.C44.a"}}
        (self.start / "M5.json").write_text(json.dumps(state), encoding="utf-8", newline="\n")
        for bad in ("Look at cap 57 and letter 17.", "Choose orbit 33.", "Take O08.C31.b.", "Name @O09.C44.a."):
            with self.subTest(bad):
                self.assertTrue(handson.names_solution(bad, self.start))
                self.assertNothingForAReader(self.play(script(LOOK | {"see": bad})))
        for hidden in fixtures.EJ_HIDDEN:
            self.assertTrue(handson.names_solution(f"Look at {hidden}."))
        self.assertEqual(handson.names_solution("Take O08.C31.ba and look at the rail.", self.start), [])
        self.assertEqual(self.windows, [])

    def test_never_a_call_or_a_line_in_the_ledger(self) -> None:
        nothing = AssertionError("a hands-on asked for something")
        with mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sk-ant-test-never-used"}), \
                mock.patch.object(paid, "channel", side_effect=nothing), mock.patch.object(spend, "send", side_effect=nothing), \
                mock.patch.object(spend, "Ledger", side_effect=nothing), mock.patch.object(http.client, "HTTPSConnection", side_effect=nothing):
            self.assertEqual(self.play(script()), 0, self.lines)
        self.assertFalse(self.ledger.parent.exists())
        self.assertEqual(check.load(self.root / "for-reader-run" / "unit" / "unit.json")["channel"], "script")

    def test_the_packet_tells_from_which_share_each_call_is_paid(self) -> None:
        """What it names is there: units that the ledger takes, and the two pools of the solver runs."""
        section = (K2 / "packet.md").read_text(encoding="utf-8").split("## 13. The hands-on of the two readers", 1)[1]
        units = re.findall(r"calls\.py call (\S+)", section) + re.findall(r"`(run2/M\d+/\d+)`", section)
        self.assertTrue(units)
        self.assertEqual({unit.split("/")[0] for unit in units}, {"run1", "run2"})
        for unit in units:
            self.assertTrue(re.fullmatch(spend.UNIT, unit), unit)
        models = (ROOT / "tools" / "agents" / "gemini_models.json").read_text(encoding="utf-8")
        for pool in ("solver-run1", "solver-run2"):
            self.assertIn(pool, section)
            self.assertIn(f'"{pool}"', models)
        for word in ("--hard-cap-gbp", "**Unscored.**", "enters a unit", "solver_prompt.md", "looks at every picture for one before it goes out"):
            self.assertIn(word, " ".join(section.split()))

    def test_never_a_held_key_a_running_program_or_a_touched_start_state(self) -> None:
        before = fixtures.digest(self.start / "M5")
        for label, given, code in (("whole", {}, 0), ("crash", {"crash_at_do": 3}, 1), ("Ctrl+C", {"interrupt_at_do": 3}, 1)):
            with self.subTest(label):
                self.out = self.root / f"out-{label}"
                self.assertEqual(self.play(script(), hold_key_on_do=True, **given), code, self.lines)
                self.assertEqual((self.windows[-1].running, self.windows[-1].down, self.out.exists()), (False, [], not code))
                self.assertEqual(fixtures.digest(self.start / "M5"), before)

    def test_never_beside_another_driver(self) -> None:
        self.ledger.parent.mkdir()
        holder = subprocess.Popen([sys.executable, "-B", "-c", "import sys; sys.path.insert(0, sys.argv[1]); import spend; from pathlib import Path\n"
                                   "with spend.locked(Path(sys.argv[2]), 0): print('held', flush=True); sys.stdin.read()",
                                   str(K2), str(self.ledger.with_name("driver"))], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        try:
            self.assertEqual(holder.stdout.readline().strip(), b"held")
            self.assertNothingForAReader(self.play(script()))
            self.assertEqual(self.windows, [])
            self.assertFalse((self.root / "for-reader-run").exists())
        finally:
            holder.communicate()
        self.assertEqual(self.play(script()), 0, self.lines)  # under the same name

    def test_a_start_that_fails_leaves_nothing_in_the_way(self) -> None:
        def broken(world, *_):
            Path(world).mkdir(parents=True)
            raise OSError("no room")

        before = fixtures.digest(self.start / "M5")
        with mock.patch.object(surroundings, "prepare", side_effect=broken):
            self.assertNothingForAReader(self.play(script()))
        self.assertFalse((self.root / "for-reader-run").exists())
        self.assertEqual(self.play(script()), 0, self.lines)
        self.assertEqual(self.play(script()), 1)  # a run that is there stays
        self.assertTrue((self.out / "sheet.md").is_file() and (self.root / "for-reader-run" / "unit" / "evidence").is_dir())
        self.assertEqual(fixtures.digest(self.start / "M5"), before)


class Scripts(HandsonCase):
    def test_a_script_that_cannot_be_played_is_refused_before_anything_starts(self) -> None:
        def one(**over):
            return lambda d: d["steps"].__setitem__(0, d["steps"][0] | over)

        def does(*actions):
            return one(actions=list(actions))

        for label, mutate in {
            "an old format": lambda d: d.update(format="m600-handson/2"),
            "an unknown field": lambda d: d.update(extra=1),
            "an open place": one(open=True),
            "no say": one(say="   "),
            "a say of two lines": one(say="One\ntwo"),
            "no see": lambda d: d["steps"][0].pop("see"),
            "no actions": does(),
            "nine actions": does(*[{"do": "wait", "ms": 10}] * 9),
            "a place outside the window": does({"do": "click", "x": 1280, "y": 10, "button": "left"}),
            "a key held on": does({"do": "hold", "key": "Shift"}),
            "Alt+Tab": does(press("Tab", "Alt")),
            "Alt+F4": does(press("F4", "Alt")),
            "Alt held, then F4": does({"do": "hold", "key": "Alt"}, press("F4"), {"do": "release", "key": "Alt"}),
            "Ctrl+Escape": does(press("Escape", "Ctrl")),
            "an unknown outcome": one(host=[{"row": "session.undo", "outcome": "sent"}]),
            "no list of rows": one(host=None),
            "a change without a row": one(changes=True),
            "a change by a refusal": one(host=[{"row": "session.undo", "outcome": "refused"}], changes=True),
            "waits as long as its minutes": lambda d: d.update(minutes=1, steps=[step([{"do": "wait", "ms": 10_000}])] * 6),
            "thirty-one steps": lambda d: d.update(steps=[LOOK] * 31),
            "no step": lambda d: d.update(steps=[]),
            "six minutes": lambda d: d.update(minutes=6),
            "true as minutes": lambda d: d.update(minutes=True),
            "seven questions": lambda d: d.update(questions=["Why?"] * 7),
            "no such start": lambda d: d.update(start="plain"),
        }.items():
            with self.subTest(label):
                data = script(LOOK | {})
                mutate(data)
                self.assertTrue(handson.check_script(data))
                self.assertNothingForAReader(self.play(data))
        self.assertTrue(handson.check_script([]))
        self.assertEqual(self.windows, [])

    def test_the_shipped_scripts_are_whole(self) -> None:
        self.assertEqual(sorted(p.name for p in (K2 / "handson").iterdir()), [f"{name}.json" for name in sorted(SHIPPED)])
        known = {*check.Table().rows, *check.Table().drafts}
        for name, start in SHIPPED.items():
            raw = (K2 / "handson" / f"{name}.json").read_bytes()
            self.assertTrue(raw.isascii(), name)
            self.assertNotIn(b"\r", raw)
            data = json.loads(raw)
            self.assertEqual((data["name"], data["start"], handson.check_script(data)), (name, start, []))
            self.assertTrue(10 <= len(data["steps"]) <= 20, len(data["steps"]))
            self.assertTrue(any(one["changes"] for one in data["steps"]))
            for one in data["steps"]:
                self.assertNotRegex(one["say"], r"(?i)\bdone\b")
                # A row that is not the program's own is one that this script itself has made.
                for row in (told["row"] for told in one["host"]):
                    self.assertTrue(row in known or row.startswith("tool."), row)

    def test_the_command_line_checks_a_script_without_pythonutf8(self) -> None:
        environment = {name: value for name, value in os.environ.items() if name.upper() not in ("PYTHONUTF8", "PYTHONIOENCODING")}
        for name in SHIPPED:
            run = subprocess.run([sys.executable, "-B", str(K2 / "handson.py"), "--check", str(K2 / "handson" / f"{name}.json")],
                                 capture_output=True, env=environment, timeout=60)
            self.assertEqual((run.returncode, run.stdout.strip()), (0, b"ok"), run.stderr)

    def test_the_runner_stays_small(self) -> None:
        self.assertLessEqual(len((K2 / "handson.py").read_text(encoding="utf-8").splitlines()), 320)


if __name__ == "__main__":
    unittest.main()
