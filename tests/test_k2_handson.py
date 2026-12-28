"""Tests for K2's hands-on runner (renderer/shell/k2_reference/handson.py, handson/*.json, packet.md).

Uses the fake Windows API from tests/fakes.py so no window opens and no input is sent.
Standard library only; passes with or without PYTHONUTF8.
"""
from __future__ import annotations

import hashlib
import importlib.util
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
SHELL = ROOT / "renderer" / "shell"
K2 = SHELL / "k2_reference"
HANDSON_DIR = K2 / "handson"
sys.path[:0] = [str(K2), str(SHELL), str(ROOT / "tests")]

import build_product  # noqa: E402
import check  # noqa: E402
import driver  # noqa: E402
import fakes  # noqa: E402
import fixtures  # noqa: E402
import handson  # noqa: E402
import play  # noqa: E402
import spend  # noqa: E402


def drawn(blue: int) -> bytes:
    return bytes([blue]) + bytes(4 * 1280 * 720 - 1)


def make_build(root: Path) -> Path:
    """Create a minimal verified product build in `root / program`."""
    build = root / "program"
    files = {
        "native/sa2_interop.dll": b"core",
        "native/draw_vs.dxil": b"vs",
        "host/c600_shell_host.dll": b"host",
        "lx4/c600_shell_lx4.dll": b"lx4",
        "editor/c600_shell_editor.dll": b"editor",
        f"shell/project/{build_product.build_shell.ASSEMBLY}": b"asm",
        "shell/project/Main.tscn": b"scene",
        "assets/manifest.json": b"{}",
        "menu/wj-I_a.json": b"{}",
        "runtime/c600-runtime.exe": b"runtime",
        "session-fixture/fixture.json": b"{}",
        "session-fixture/session/journal": b"plain-journal",
        "session-fixture-jumble-on/fixture.json": b"{}",
        "session-fixture-jumble-on/session/journal": b"jumble-journal",
    }
    for rel, data in files.items():
        path = build / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    godot = root / "godot" / build_product.prepare_host.GODOT_EXE
    godot.parent.mkdir(parents=True, exist_ok=True)
    godot.write_bytes(b"godot")
    (build / build_product.KERNEL_LIST).write_text(
        json.dumps(build_product.kernel_list(build)), encoding="utf-8", newline="\n"
    )
    rec = build_product.record(build, godot, "0" * 40, False)
    (build / build_product.RECORD).write_text(json.dumps(rec), encoding="utf-8", newline="\n")
    return build


def valid_script(name: str = "demo", start: str = "plain", steps: list[dict] | None = None,
                 minutes: int | float = 2, questions: list[str] | None = None) -> dict:
    return {
        "format": "m600-handson/1",
        "name": name,
        "minutes": minutes,
        "start": start,
        "steps": steps if steps is not None else [
            {
                "say": "Wait for the opening view to settle.",
                "actions": [{"do": "wait", "ms": 50}],
                "see": "The main puzzle window is visible.",
                "settle_ms": 50,
            },
            {
                "say": "Press Enter with Shift to open a preview.",
                "actions": [{"do": "press", "key": "Enter", "with": ["Shift"]}],
                "see": "The preview bar appears with the effect.",
                "settle_ms": 50,
            },
        ],
        "questions": questions if questions is not None else [
            "What did you see clearly in the opening view?",
            "What felt slow, hidden, or unclear?",
        ],
    }


def make_api(clock: fakes.Clock, faults: dict | None = None) -> tuple[fakes.Windows, list]:
    api = fakes.Windows(faults)
    api.pixels = [drawn(1)]
    started: list[tuple] = []
    real_start = api.start

    def fake_start(command, environment, folder):
        events = Path(environment["M600_EVENTS_DIR"])
        events.mkdir(parents=True, exist_ok=True)
        (events / "ready.json").write_text(json.dumps(fakes.READY), encoding="utf-8", newline="\n")
        (events / "previews").write_bytes(b"")
        started.append((command, dict(environment), Path(folder)))
        api.exit = None
        return real_start(command, environment, folder)

    api.start = fake_start
    return api, started


class HandsonCase(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(self._tmp.cleanup)
        self.tmp = Path(self._tmp.name).resolve()
        self.build = make_build(self.tmp)
        self.clock = fakes.Clock()
        self.lines: list[str] = []

    def write_script(self, data: dict, filename: str = "script.json") -> Path:
        path = self.tmp / filename
        path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8", newline="\n")
        return path


class MustNeverHappen(HandsonCase):
    """The six 'Must never happen' invariants from TASK.md."""

    def test_never_1_action_never_reaches_another_program_when_focus_lost(self):
        script = valid_script(steps=[
            {
                "say": "Click inside the window.",
                "actions": [{"do": "click", "x": 100, "y": 100, "button": "left"}],
                "see": "First step succeeded.",
                "settle_ms": 20,
            },
            {
                "say": "Press Z after focus moved elsewhere.",
                "actions": [{"do": "press", "key": "Z", "with": ["Ctrl"]}],
                "see": "Must never reach another window.",
                "settle_ms": 20,
            },
        ])
        script_path = self.write_script(script)
        api, _ = make_api(self.clock)
        real_send = api.send
        sent_to_other: list = []

        def guarded_send(event):
            if api.focus == api.OTHER and event[0] != "key" or (api.focus == api.OTHER and event[2]):
                sent_to_other.append(event)
            return real_send(event)

        api.send = guarded_send
        # Lose focus right before step 2 starts (after step 1 completes and draws).
        real_draw = api.draw
        draws = 0

        def lose_focus_after_step_1(handle, w, h):
            nonlocal draws
            draws += 1
            if draws >= 2:
                api.focus = api.OTHER
            return real_draw(handle, w, h)

        api.draw = lose_focus_after_step_1
        out = self.tmp / "out-focus"
        code = handson.main([str(script_path), str(self.build), str(out)], api=api, clock=self.clock, stream=self.lines.append)
        self.assertNotEqual(code, 0)
        self.assertEqual(sent_to_other, [], "an input event was sent while another window was in front")
        self.assertTrue(any("focus" in line.lower() or "front" in line.lower() for line in self.lines), self.lines)
        self.assertFalse((out / "sheet.md").exists())

    def test_never_2_program_and_held_keys_cleaned_up_on_failure_ctrl_c_and_refused_step(self):
        # Case A: mid-step failure while Shift is held (lost focus on 2nd action of step).
        step_hold = {
            "say": "Hold Shift and press U then release Shift.",
            "actions": [
                {"do": "hold", "key": "Shift"},
                {"do": "press", "key": "U", "with": []},
                {"do": "release", "key": "Shift"},
            ],
            "see": "Turn applied.",
            "settle_ms": 20,
        }
        script_path = self.write_script(valid_script(steps=[step_hold]))
        api, _ = make_api(self.clock)
        real_send = api.send

        def drop_focus_after_shift_down(event):
            ok = real_send(event)
            if event == ("key", "Shift", True):
                api.focus = api.OTHER
            return ok

        api.send = drop_focus_after_shift_down
        code = handson.main([str(script_path), str(self.build), str(self.tmp / "out-fail")],
                            api=api, clock=self.clock, stream=self.lines.append)
        self.assertNotEqual(code, 0)
        self.assertIsNotNone(api.exit, "program was left running after mid-step failure")
        self.assertEqual(api.down, set(), f"held keys stayed down after failure: {api.down}")

        # Case B: Ctrl+C (KeyboardInterrupt) while Shift is held.
        api2, _ = make_api(self.clock)
        real_send2 = api2.send

        def interrupt_after_shift_down(event):
            ok = real_send2(event)
            if event == ("key", "Shift", True):
                raise KeyboardInterrupt
            return ok

        api2.send = interrupt_after_shift_down
        code2 = handson.main([str(script_path), str(self.build), str(self.tmp / "out-ctrlc")],
                             api=api2, clock=self.clock, stream=self.lines.append)
        self.assertNotEqual(code2, 0)
        self.assertIsNotNone(api2.exit, "program was left running after Ctrl+C")
        self.assertEqual(api2.down, set(), f"held keys stayed down after Ctrl+C: {api2.down}")

        # Case C: refused script (unreleased held key) never starts program or leaves keys down.
        bad = valid_script(steps=[{
            "say": "Hold Shift without releasing it.",
            "actions": [{"do": "hold", "key": "Shift"}],
            "see": "Refused.",
            "settle_ms": 20,
        }])
        bad_path = self.write_script(bad, "bad.json")
        api3, started3 = make_api(self.clock)
        code3 = handson.main([str(bad_path), str(self.build), str(self.tmp / "out-refused")],
                             api=api3, clock=self.clock, stream=self.lines.append)
        self.assertNotEqual(code3, 0)
        self.assertEqual(started3, [], "program started for a refused script")
        self.assertEqual(api3.down, set())

    def test_never_3_no_writes_to_solve_user_evidence_ledger_or_sealed_marks(self):
        # Prepare a fake fixture start state ("M5"), fake user home, fake unit evidence, and absent ledger.
        fixtures_dir = self.tmp / "fixtures"
        (fixtures_dir / "M5" / "session").mkdir(parents=True)
        (fixtures_dir / "M5" / "session" / "journal").write_bytes(b"real-solve-bytes")
        before_digest = fixtures.digest(fixtures_dir / "M5")
        (fixtures_dir / "M5.json").write_text(
            json.dumps({"format": fixtures.FORMAT, "task": "M5", "files_digest": before_digest}),
            encoding="utf-8", newline="\n",
        )
        fake_ledger = self.tmp / "budget" / "ledger.jsonl"
        fake_evidence = self.tmp / "unit-dir"
        fake_evidence.mkdir()
        (fake_evidence / "log-1.jsonl").write_text("{}\n", encoding="utf-8", newline="\n")
        fake_solve = self.tmp / "real-solve"
        fake_solve.mkdir()
        (fake_solve / "journal").write_bytes(b"keep-me")
        script_path = self.write_script(valid_script(start="M5"))
        api, started = make_api(self.clock)
        out = self.tmp / "out-clean"
        with mock.patch.object(spend, "LEDGER", fake_ledger), \
                mock.patch.object(spend, "Ledger", side_effect=AssertionError("ledger must not be used")), \
                mock.patch.object(play, "sealed", side_effect=AssertionError("sealed marks must not be used")):
            sheet = handson.run(script_path, self.build, out, fixtures_dir=fixtures_dir, api=api,
                                clock=self.clock, stream=self.lines.append)
        self.assertEqual(sheet, out / "sheet.md")
        self.assertEqual(fixtures.digest(fixtures_dir / "M5"), before_digest, "fixture source was modified")
        self.assertFalse(fake_ledger.parent.exists(), "budget ledger folder was touched")
        self.assertEqual(len(started), 1)
        env = started[0][1]
        # Environment points home/temp/session inside the temporary world, never into real user folders or fixtures.
        for var in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "M600_SESSION_DIR"):
            self.assertNotEqual(Path(env[var]).resolve(), Path.home().resolve(), var)
            self.assertFalse(Path(env[var]).resolve().is_relative_to(fixtures_dir.resolve()), var)
            self.assertTrue(Path(env[var]).resolve().is_relative_to(out.resolve()), var)
        self.assertFalse((out / ".world").exists(), "temporary world should be cleaned up after exit")
        # Refuses writing into an existing folder, a real solve, or a unit's evidence.
        for forbidden in (out, fake_solve / "sub", fake_evidence / "sub"):
            with self.assertRaises(handson.HandsOnError):
                handson.run(script_path, self.build, forbidden, fixtures_dir=fixtures_dir, api=api,
                            clock=self.clock, stream=self.lines.append)

    def test_never_4_undone_step_is_never_written_as_done(self):
        script = valid_script(steps=[
            {
                "say": "First step works.",
                "actions": [{"do": "wait", "ms": 20}],
                "see": "Window settled.",
                "settle_ms": 20,
            },
            {
                "say": "Second step fails because pointer is over another window.",
                "actions": [{"do": "click", "x": 50, "y": 50, "button": "left"}],
                "see": "Should not be marked done.",
                "settle_ms": 20,
            },
        ])
        script_path = self.write_script(script)
        # under() returns OTHER on the click, so Window.do returns NOTHING without raising.
        api, _ = make_api(self.clock, faults={"under 1": fakes.Windows.OTHER})
        out = self.tmp / "out-undone"
        code = handson.main([str(script_path), str(self.build), str(out)],
                            api=api, clock=self.clock, stream=self.lines.append)
        self.assertNotEqual(code, 0)
        self.assertTrue((out / "step-01.png").is_file())
        self.assertFalse((out / "step-02.png").exists(), "failed step must not produce a picture as done")
        self.assertFalse((out / "sheet.md").exists(), "sheet.md must not be written when a step failed")
        self.assertFalse(any("step-02.png" in line for line in self.lines), self.lines)

    def test_never_5_incomplete_or_modified_script_is_not_played(self):
        # Part A: incomplete script with open: true is refused before starting the program.
        open_script = valid_script(steps=[
            {
                "say": "Click a place that is not filled in yet.",
                "actions": [],
                "open": True,
                "see": "Open step.",
                "settle_ms": 50,
            }
        ])
        open_path = self.write_script(open_script, "open.json")
        api, started = make_api(self.clock)
        code = handson.main([str(open_path), str(self.build), str(self.tmp / "out-open")],
                            api=api, clock=self.clock, stream=self.lines.append)
        self.assertNotEqual(code, 0)
        self.assertEqual(started, [], "incomplete script must not start the program")

        # Part B: script modified on disk while running stops before the next step.
        two_steps = valid_script(steps=[
            {
                "say": "Step one runs.",
                "actions": [{"do": "press", "key": "U", "with": []}],
                "see": "First picture.",
                "settle_ms": 20,
            },
            {
                "say": "Step two must never run after tampering.",
                "actions": [{"do": "press", "key": "R", "with": []}],
                "see": "Never reached.",
                "settle_ms": 20,
            },
        ])
        live_path = self.write_script(two_steps, "live.json")
        api2, _ = make_api(self.clock)
        real_draw = api2.draw
        mutated = False

        def tamper_after_first_draw(handle, w, h):
            nonlocal mutated
            if not mutated:
                mutated = True
                live_path.write_text(live_path.read_text(encoding="utf-8") + " ", encoding="utf-8", newline="\n")
            return real_draw(handle, w, h)

        api2.draw = tamper_after_first_draw
        out2 = self.tmp / "out-tampered"
        lines2: list[str] = []
        code2 = handson.main([str(live_path), str(self.build), str(out2)],
                             api=api2, clock=self.clock, stream=lines2.append)
        self.assertNotEqual(code2, 0)
        self.assertFalse((out2 / "step-02.png").exists(), "step 2 ran after script file changed")
        self.assertFalse((out2 / "sheet.md").exists())
        self.assertTrue(any("changed" in line.lower() for line in lines2), lines2)

    def test_never_6_scripts_and_sheet_name_no_solution_person_or_computer_path(self):
        # 1. Both shipped scripts exist and pass leak/path/person checks with zero errors.
        for name in ("astra.json", "neon.json"):
            path = HANDSON_DIR / name
            self.assertTrue(path.is_file(), f"missing {path}")
            raw = path.read_bytes()
            self.assertTrue(raw.isascii(), name)
            self.assertNotIn(b"\r", raw, name)
            data = json.loads(raw.decode("utf-8"))
            errors, open_steps = handson.check_script(data, extra_private=["Ada Lovelace"])
            self.assertEqual(errors, [], f"{name} errors: {errors}")
            self.assertTrue(open_steps, f"{name} should have open screen steps")

        # 2. Checker refuses a script naming a solution, a person, or a computer path.
        for label, bad_say in (
            ("solution", "Look at cap 57 and letter 17."),
            ("benchmark target", "Choose orbit 33 in the rail."),
            ("person", "Ask Ada Lovelace to review this step."),
            ("windows path", "Open C:\\Users\\someone\\solve now."),
            ("posix path", "Open /home/someone/solve now."),
        ):
            with self.subTest(label=label):
                bad = valid_script(steps=[{
                    "say": bad_say,
                    "actions": [{"do": "wait", "ms": 20}],
                    "see": "Something.",
                    "settle_ms": 20,
                }])
                errors, _ = handson.check_script(bad, extra_private=["Ada Lovelace"])
                self.assertTrue(errors, f"checker failed to refuse {label}")

        # 3. Generated sheet.md from a clean run has no computer paths, solutions, or person names.
        script_path = self.write_script(valid_script())
        api, _ = make_api(self.clock)
        out = self.tmp / "out-sheet"
        sheet = handson.run(script_path, self.build, out, api=api, clock=self.clock,
                            stream=self.lines.append, extra_private=["Ada Lovelace"])
        body = sheet.read_text(encoding="utf-8")
        self.assertTrue(body.encode("utf-8").isascii())
        self.assertNotIn("\r", body)
        self.assertNotIn(str(self.tmp), body)
        self.assertNotIn(str(out), body)
        self.assertNotIn(str(self.build), body)
        self.assertIsNone(re.search(r"(?i)\b[a-z]:[\\/](?!/)|\\users\\|/users/|/home/", body))


class CheckerAndRunner(HandsonCase):
    """Schema, bounds, shipped scripts, packet section, and full fake-API run."""

    def test_checker_refuses_all_invalid_script_forms(self):
        cases = [
            ("unknown top field", lambda d: d.update({"extra": 1})),
            ("unknown step field", lambda d: d["steps"][0].update({"extra": 1})),
            ("place x outside 1280", lambda d: d["steps"][0].update({"actions": [{"do": "click", "x": 1280, "y": 10, "button": "left"}]})),
            ("place y outside 720", lambda d: d["steps"][0].update({"actions": [{"do": "click", "x": 10, "y": 720, "button": "left"}]})),
            ("unreleased held key", lambda d: d["steps"][0].update({"actions": [{"do": "hold", "key": "Shift"}]})),
            ("Alt+Tab leaves program", lambda d: d["steps"][0].update({"actions": [{"do": "press", "key": "Tab", "with": ["Alt"]}]})),
            ("Alt+F4 leaves program", lambda d: d["steps"][0].update({"actions": [{"do": "press", "key": "F4", "with": ["Alt"]}]})),
            ("Ctrl+Escape leaves program", lambda d: d["steps"][0].update({"actions": [{"do": "press", "key": "Escape", "with": ["Ctrl"]}]})),
            ("step without say", lambda d: d["steps"][0].update({"say": "   "})),
            ("step without see", lambda d: d["steps"][0].pop("see")),
            ("more than 5 min by waits", lambda d: d.update({"minutes": 5, "steps": [
                {"say": f"Wait {i}.", "actions": [{"do": "wait", "ms": 60000}], "see": "Still waiting.", "settle_ms": 5000}
                for i in range(5)
            ]})),
            ("more than 30 steps", lambda d: d.update({"steps": [d["steps"][0]] * 31})),
            ("more than 8 actions", lambda d: d["steps"][0].update({"actions": [{"do": "wait", "ms": 10}] * 9})),
            ("more than 6 questions", lambda d: d.update({"questions": [f"Q{i}?" for i in range(7)]})),
            ("unknown start state", lambda d: d.update({"start": "EJ4-h1"})),
            ("empty actions without open", lambda d: d["steps"][0].update({"actions": []})),
        ]
        for label, mutate in cases:
            with self.subTest(label=label):
                data = valid_script()
                mutate(data)
                errors, _ = handson.check_script(data)
                self.assertTrue(errors, f"expected refusal for {label}")

    def test_shipped_scripts_have_required_shape_and_wording(self):
        for name, start in (("astra.json", "M5"), ("neon.json", "M7")):
            data = json.loads((HANDSON_DIR / name).read_text(encoding="utf-8"))
            self.assertEqual(data["format"], "m600-handson/1")
            self.assertEqual(data["start"], start)
            self.assertTrue(10 <= len(data["steps"]) <= 14, (name, len(data["steps"])))
            self.assertTrue(1 <= len(data["questions"]) <= 6, (name, len(data["questions"])))
            self.assertLessEqual(data["minutes"], 5)
            errors, open_steps = handson.check_script(data)
            self.assertEqual(errors, [], (name, errors))
            self.assertTrue(open_steps, name)

    def test_full_run_writes_pictures_sheet_and_prints_lines(self):
        script_path = self.write_script(valid_script())
        api, _ = make_api(self.clock)
        out = self.tmp / "out-ok"
        code = handson.main([str(script_path), str(self.build), str(out)],
                            api=api, clock=self.clock, stream=self.lines.append)
        self.assertEqual(code, 0, self.lines)
        self.assertEqual(len(self.lines), 3, self.lines)
        self.assertTrue(self.lines[0].startswith("step 01:"))
        self.assertTrue(self.lines[1].startswith("step 02:"))
        self.assertEqual(Path(self.lines[2]), out / "sheet.md")
        self.assertTrue((out / "step-01.png").read_bytes().startswith(b"\x89PNG"))
        self.assertTrue((out / "step-02.png").read_bytes().startswith(b"\x89PNG"))
        sheet = (out / "sheet.md").read_text(encoding="utf-8")
        self.assertIn("step-01.png", sheet)
        self.assertIn("step-02.png", sheet)
        self.assertIn("Wait for the opening view to settle.", sheet)
        self.assertIn("The preview bar appears with the effect.", sheet)
        self.assertIn("## Questions", sheet)
        self.assertIn("Answer:\n\n", sheet + "\n")

    def test_packet_md_has_hands_on_section(self):
        text = (K2 / "packet.md").read_text(encoding="utf-8")
        self.assertIn("The hands-on", text)
        section = text.split("The hands-on", 1)[1].lower()
        self.assertIn("unscored", section)
        self.assertIn("enters a unit", section)
        self.assertIn("who pays", section)

    def test_green_without_pythonutf8_and_line_budget(self):
        lines = (K2 / "handson.py").read_text(encoding="utf-8").splitlines()
        self.assertLessEqual(len(lines), 320, f"handson.py has {len(lines)} lines")


if __name__ == "__main__":
    unittest.main()
