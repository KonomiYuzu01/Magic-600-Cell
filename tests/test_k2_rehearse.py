"""Tests for unit.py, rehearse.py, rehearse.json, and channel 'script' on fakes: no window, network, API key, or ledger.

Covers every 'What must never happen' guard plus unit creation, step-to-keys, private-record verification,
failure continuation, report sanitization, and execution without PYTHONUTF8.
Standard library only.
"""
from __future__ import annotations

import hashlib
import http.client
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
K2 = ROOT / "renderer" / "shell" / "k2_reference"
sys.path[:0] = [str(K2), str(ROOT / "tests")]

import check  # noqa: E402
import driver  # noqa: E402
import facts  # noqa: E402
import fakes  # noqa: E402
import fixtures  # noqa: E402
import paid  # noqa: E402
import play  # noqa: E402
import private_record  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import window  # noqa: E402

SECRET = "Ada Lovelace"
DRIVE_RE = re.compile(r"[A-Za-z]:[\\/]|(?:/Users/|/home/|\\\\Users\\\\)", re.I)


def sha(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def make_product(folder: Path, *, with_overlay: bool = True) -> Path:
    fakes.product(folder)
    if with_overlay:
        ov = folder / facts.OVERLAY
        ov.mkdir(parents=True, exist_ok=True)
        (ov / "overlay.json").write_text('{"name":"named"}\n', encoding="utf-8", newline="\n")
    return folder


def make_start(root: Path, task_id: str, *, session: str = "session-5c1e") -> tuple[Path, dict]:
    """Minimal start state matching fixtures.py's format and fakes.product's model identity."""
    tasks, scripts = check.load_all()
    task = next(t for t in tasks["tasks"] if t["id"] == task_id)
    script = next(s for s in scripts if s["task"] == task_id)
    folder = root / task_id
    (folder / "session").mkdir(parents=True, exist_ok=True)
    genesis = fakes.frame(record="command_session", identity=fakes.FULL, session=session, start="0" * 64)
    (folder / "session" / "journal").write_bytes(genesis)
    if task_id == "M6":
        (folder / "practice").mkdir(parents=True, exist_ok=True)
        (folder / "practice" / "fixture.json").write_text('{"state":"ok"}\n', encoding="utf-8", newline="\n")
    if task_id in ("M9", "M10"):
        (folder / "files").mkdir(parents=True, exist_ok=True)
        for name in ("log-1.c600log", "log-2.c600log"):
            (folder / "files" / name).write_text('{"log":1}\n', encoding="utf-8", newline="\n")
    operands = {}
    for name, spec in script["operands"].items():
        if spec["value"] is None:
            ty = spec["type"]
            if ty == "PieceId":
                operands[name] = 12
            elif ty == "PositionId":
                operands[name] = 12 if name.endswith(".home") else 34 if name == "A" else 56
            elif ty == "OrbitId":
                operands[name] = 7
            elif ty == "CapId":
                operands[name] = 0
            elif ty == "ExactRotationRef":
                operands[name] = 2
            elif ty == "MacroRevisionRef":
                operands[name] = "macro/m1@1"
            elif ty == "SetupRow":
                operands[name] = {"node": 1, "setup": [1]}
            elif ty == "TermOrCommandId":
                operands[name] = fixtures.CONTROL
            elif ty == "JournalEntry":
                operands[name] = "ev-1"
            else:
                operands[name] = "val"
    completed = fixtures.complete(script, operands)
    written = {name: ("@" if spec["type"] == "PositionId" else "") + "O33.C2.b" for name, spec in completed["operands"].items()
               if spec["type"] in ("PieceId", "PositionId")}
    named = fixtures.names(task, completed, written)
    state = {
        "format": fixtures.FORMAT,
        "task": task_id,
        "session": f"{task_id}/session",
        "puzzle": "full",
        "state_digest": "0" * 64,
        "history": 0,
        "prepared": [],
        "locks": [],
        "library": [],
        "documents": [],
        "operands": operands,
        "named": named,
        "files_digest": fixtures.digest(folder),
    }
    if task_id == "M6":
        state["practice_fixture"] = f"{task_id}/practice/fixture.json"
    (root / f"{task_id}.json").write_text(json.dumps(state, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    return root, state


class ScriptHostWindow:
    """Fake window adhering to driver.py's contract and writing real private_record host rows + journal frames."""

    def __init__(
        self,
        world: Path,
        clock: fakes.Clock,
        *,
        build: str,
        session: str = "session-5c1e",
        services: list[str] | None = None,
        refuse_rows: dict[str, str] | None = None,
        crash_at_do: int | None = None,
        interrupt_at_do: int | None = None,
        hold_key_on_do: bool = False,
        drop_record: bool = False,
        look: dict | None = None,
        laid: dict | None = None,
    ) -> None:
        self.world = world
        self.journal = world / "session" / "journal"
        self.clock = clock
        self.ready = {
            "build": build,
            "session": session,
            "epoch": 1,
            "sample": False,
            "services": services if services is not None else ["documents", "modules", "provenance", "recording", "views"],
        }
        self.refuse_rows = refuse_rows or {}
        self.crash_at_do = crash_at_do
        self.interrupt_at_do = interrupt_at_do
        self.hold_key_on_do = hold_key_on_do
        self.drop_record = drop_record
        self.look, self.laid = look, laid  # what differs in its rows of the customisations; {} for no row
        self.record = None
        self.running = False
        self.down: list[str] = []
        self.sent: list = []
        self.done: list[dict] = []
        self.do_count = 0
        self.launch_no = 0
        self.seq = 0
        self.host_written = 0
        self.last_digest = "0" * 64
        self.work_id = 0
        self.state_stack = ["0" * 64]
        self.redo_stack: list[str] = []
        self.has_preview = False
        self.preview_count = 0
        self.draft_mode = False
        self.explore_on = False
        self.palette_open = False
        self.typed = ""
        self.line = None

    def _emit_host(self, kind: str, **fields: object) -> None:
        if not self.record or self.record.lost or self.drop_record:
            return
        self.seq += 1
        body = {"at": int(self.clock.monotonic() * 1e9) + self.seq, "from": "host", "kind": kind,
                "launch": self.launch_no, "seq": self.seq, **fields}
        raw_body = private_record.canonical(body)
        self.last_digest = hashlib.sha256(raw_body).hexdigest()
        raw = raw_body + b"\n"
        if self.line is not None:
            os.write(self.line.end, raw)
            self.host_written += 1

    def _finish_pipe(self) -> None:
        if self.line is not None:
            if not self.drop_record:
                end_word = {"last": self.last_digest, "rows": self.seq, "works": {"dispatch": self.work_id, "job": 0}}
                try:
                    os.write(self.line.end, private_record.canonical(end_word) + b"\n")
                except OSError:
                    pass
            self.line = None

    def _append_journal(self, post: str) -> None:
        frame = fakes.frame(record="command_action", transaction={"post": post})
        with open(self.journal, "ab") as fh:
            fh.write(frame)

    def _dispatch(self, row: str, *, commit: bool = False, undo: bool = False, redo: bool = False,
                  preview: bool = False, force_refuse: str | None = None) -> None:
        self.work_id += 1
        wid = self.work_id
        self._emit_host("begin", work="dispatch", id=wid, opening=1, command=sha(row))
        self._emit_host("dispatch", id=wid, press=self.do_count, events=0, row=sha(row),
                        previews=self.preview_count, look=0, decision=0)
        code = force_refuse or self.refuse_rows.get(row)
        if code:
            self._emit_host("refused", work="dispatch", id=wid, press=self.do_count, command=sha(code), actions=0)
            self._emit_host("end", work="dispatch", id=wid, fate="refused")
            return
        if undo:
            if len(self.state_stack) <= 1:
                self._emit_host("refused", work="dispatch", id=wid, press=self.do_count,
                                command=sha("KN5:history.empty"), actions=0)
                self._emit_host("end", work="dispatch", id=wid, fate="refused")
                return
            popped = self.state_stack.pop()
            self.redo_stack.append(popped)
            post = self.state_stack[-1]
            self._append_journal(post)
            self._emit_host("action", work="dispatch", id=wid, order=len(self.state_stack), state=post)
            self._emit_host("end", work="dispatch", id=wid, fate="committed")
            return
        if redo:
            if not self.redo_stack:
                self._emit_host("refused", work="dispatch", id=wid, press=self.do_count,
                                command=sha("KN5:history.empty"), actions=0)
                self._emit_host("end", work="dispatch", id=wid, fate="refused")
                return
            post = self.redo_stack.pop()
            self.state_stack.append(post)
            self._append_journal(post)
            self._emit_host("action", work="dispatch", id=wid, order=len(self.state_stack), state=post)
            self._emit_host("end", work="dispatch", id=wid, fate="committed")
            return
        if preview:
            self.has_preview = True
            self.preview_count += 1
            self._emit_host("end", work="dispatch", id=wid, fate="completed")
            return
        if commit:
            post = sha(f"state-{wid}")
            self.state_stack.append(post)
            self.redo_stack.clear()
            self.has_preview = False
            self._append_journal(post)
            self._emit_host("action", work="dispatch", id=wid, order=len(self.state_stack), state=post)
            self._emit_host("end", work="dispatch", id=wid, fate="committed")
            return
        self._emit_host("end", work="dispatch", id=wid, fate="completed")

    def open(self) -> dict:
        self.running = True
        self.launch_no += 1
        self.seq = 0
        if self.record:
            self.line = self.record.launch()
            file = private_record.customised(self.world)
            found = {"look": int(file is not None), "last": file or "0" * 64, "state": "0" * 64, "rows": 0} | (self.look or {})
            if self.look != {}:
                self._emit_host("overlay", **found)  # what was found, and then what was laid from it
                laid = found | {"state": sha("settings"), "rows": 3 if found["look"] == 1 else 0} | (self.laid or {})
                if self.laid != {} and found["look"] != 4:
                    self._emit_host("overlay", **laid)
            self._emit_host("opening", opening=1, genesis=sha("genesis"), epoch=1)
        return dict(self.ready)

    def facts(self) -> dict:
        return {"card": fakes.CARD, "screen": fakes.SCREEN}

    def previews(self) -> int:
        return self.preview_count

    def see(self) -> tuple[bytes, dict]:
        if not self.running:
            raise driver.Exited(0)
        self.clock.sleep(0.05)
        # Wait deterministically for the pipe reader thread to commit all host rows written so far.
        if self.record and self.line is not None and not self.drop_record:
            import time as _t
            want = self.host_written + self.launch_no
            deadline = _t.monotonic() + 5.0
            while self.record.stream.n < want and not self.record.lost and _t.monotonic() < deadline:
                _t.sleep(0.001)
        pic = fakes.picture(f"s{self.do_count}-{self.state_stack[-1][:6]}")
        return pic, {"answer": 0.05, "row": [], "previews": self.preview_count}

    def went(self) -> list:
        out, self.sent = self.sent, []
        return out

    def do(self, action: dict, until: float) -> str:
        if not self.running:
            raise driver.Exited(0)
        self.do_count += 1
        self.done.append(action)
        if self.hold_key_on_do:
            self.down.append("Shift")
        if self.crash_at_do == self.do_count:
            self.running = False
            self._finish_pipe()
            if self.record:
                self.record.exit(1)
            raise driver.Exited(1)
        if self.interrupt_at_do == self.do_count:
            raise KeyboardInterrupt
        self.sent.append(["event", action["do"], self.clock.time()])
        kind = action["do"]
        if kind == "hold":
            self.down.append(action["key"])
        elif kind == "release":
            if action["key"] in self.down:
                self.down.remove(action["key"])
        elif kind == "press":
            key, mods = action["key"], set(action.get("with", ()))
            if key == "F4" and "Alt" in mods:
                self.running = False
                self._finish_pipe()
                if self.record:
                    self.record.exit(0)
                return driver.DONE
            if key == "Space" and not mods:
                self.palette_open = True
                self.typed = ""
            elif key == "Enter" and not mods and self.palette_open:
                self.palette_open = False
                line = self.typed.lstrip("> ").strip()
                cmd = line.split()[0] if line else ""
                if cmd == "input.destination.set":
                    self.draft_mode = "draft" in line
                    self._dispatch(cmd)
                elif cmd == "explore.set":
                    self.explore_on = "on" in line
                    self._dispatch(cmd)
                elif cmd == "operation.preview":
                    self._dispatch(cmd, preview=True)
                elif cmd:
                    self._dispatch(cmd)
            elif key == "Z" and mods == {"Ctrl", "Alt"}:
                self._dispatch("layout.undo")
            elif key == "Y" and mods == {"Ctrl", "Alt"}:
                self._dispatch("layout.redo")
            elif key == "Z" and mods == {"Ctrl"}:
                self._dispatch("session.undo", undo=True)
            elif key == "Y" and mods == {"Ctrl"}:
                self._dispatch("session.redo", redo=True)
            elif key == "Enter" and mods == {"Ctrl"}:
                if self.has_preview:
                    self._dispatch("operation.execute", commit=True)
                else:
                    self._dispatch("operation.execute", force_refuse="KN5:preview.none")
            elif key in ("J", "K", "L"):
                if self.draft_mode:
                    self._dispatch("operation.phase.append_twist")
                elif self.explore_on:
                    self._dispatch("twist.apply", force_refuse="KN5:explore.paused")
                else:
                    self._dispatch("twist.apply", commit=True)
        elif kind == "type" and self.palette_open:
            self.typed += action["text"]
        return driver.DONE

    def neutral(self) -> list:
        self.sent += [["key", k, False, self.clock.time()] for k in self.down]
        self.down.clear()
        return []

    def close(self) -> dict:
        self.running = False
        self._finish_pipe()
        if self.record:
            self.record.exit(0)
        return {"code": 0, "ended": False}


class RehearseTest(unittest.TestCase):
    """Tests for unit.py, rehearse.py, rehearse.json, and all 'What must never happen' rules."""

    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.root = Path(self._tmp.name)
        self.program = make_product(self.root / "program")
        self.start = self.root / "start"
        self.start.mkdir()
        self.private = self.root / "private.txt"
        self.private.write_text(SECRET + "\n", encoding="utf-8", newline="\n")
        self.build_id = facts.read(self.program)["build"]

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def _run_rehearse(self, task_ids: list[str], out: Path, *, win_factory=None, api=None, ledger_path: Path | None = None):
        import rehearse
        for tid in task_ids:
            if tid.startswith("M") and not (self.start / f"{tid}.json").exists():
                make_start(self.start, tid)
        clock = fakes.Clock()
        fake_api = api or fakes.Windows()
        fake_ledger = ledger_path or (self.root / "no-ledger-here" / "ledger.jsonl")
        with mock.patch.object(spend, "LEDGER", fake_ledger), \
                mock.patch.object(surroundings, "private", lambda path: path.read_text(encoding="utf-8").splitlines() if path else []):
            return rehearse.rehearse(
                task_ids,
                self.program,
                out,
                start=self.start,
                private=self.private,
                api=fake_api,
                clock=clock,
                window_factory=win_factory,
            )

    # ---- "What must never happen" tests (each must be seen failing before passing) ----

    def test_never_a_paid_request(self) -> None:
        """Channel 'script' never calls paid.py, spend.send, or HTTPSConnection, even if ANTHROPIC_API_KEY is set."""
        out = self.root / "out_paid"
        win_box: list[ScriptHostWindow] = []

        def factory(world, clock):
            w = ScriptHostWindow(world, clock, build=self.build_id)
            win_box.append(w)
            return w

        with mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sk-ant-test-never-used"}), \
                mock.patch.object(paid, "channel", side_effect=AssertionError("paid.channel called")), \
                mock.patch.object(paid, "play", side_effect=AssertionError("paid.play called")), \
                mock.patch.object(spend, "send", side_effect=AssertionError("spend.send called")), \
                mock.patch.object(http.client, "HTTPSConnection", side_effect=AssertionError("HTTPSConnection called")):
            report = self._run_rehearse(["M1"], out, win_factory=factory)
        self.assertEqual(report["tasks"][0]["task"], "M1")
        cfg = check.load(out / "M1" / "unit" / "unit.json")
        self.assertEqual(cfg["channel"], "script")

    def test_never_uses_ledger_or_formal_run_folder(self) -> None:
        """Rehearsal never touches spend.LEDGER or run1/run2 seals, and rehearse/M#/n is refused on paid/subscription."""
        import unit
        out = self.root / "out_ledger"
        ledger_dir = self.root / "ledger_zone"
        ledger_file = ledger_dir / "ledger.jsonl"
        report = self._run_rehearse(["M1"], out, win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id), ledger_path=ledger_file)
        self.assertFalse(ledger_dir.exists())
        self.assertEqual(report["tasks"][0]["unit"], "rehearse/M1/1")
        # Formal/paid channels must reject rehearse/M#/n; script channel must reject run1/M#/n
        cfg_path = out / "M1" / "unit" / "unit.json"
        cfg = check.load(cfg_path)
        for bad_channel in ("paid", "subscription"):
            bad = dict(cfg, channel=bad_channel)
            p = self.root / f"bad_{bad_channel}.json"
            p.write_text(json.dumps(bad), encoding="utf-8")
            with self.assertRaises(driver.Stop):
                play.read(p)
        bad_script = dict(cfg, unit="run1/M1/1")
        p_run1 = self.root / "bad_run1.json"
        p_run1.write_text(json.dumps(bad_script), encoding="utf-8")
        with self.assertRaises(driver.Stop):
            play.read(p_run1)
        # unit.make refuses non-rehearse name on script channel
        with self.assertRaises(driver.Stop):
            unit.make("M1", self.program, self.root / "out_bad_name", start=self.start, channel="script", name="run1/M1/1")

    def test_never_refused_step_shown_as_ok(self) -> None:
        """A step the window refused when 'done' was expected is 'failed' with before/after pictures, never 'ok'."""
        out = self.root / "out_refused"
        report = self._run_rehearse(
            ["M1"],
            out,
            win_factory=lambda w, c: ScriptHostWindow(
                w, c, build=self.build_id, refuse_rows={"operation.preview": "KN5:preview.refused"}
            ),
        )
        task = report["tasks"][0]
        self.assertFalse(task["playable"])
        step4 = next(s for s in task["steps"] if s["id"] == "4")
        self.assertEqual(step4["status"], "failed")
        self.assertTrue(step4.get("before_picture"))
        self.assertTrue(step4.get("after_picture"))
        # Step 5 depends on 4.preview, so task must stop at step 4
        self.assertEqual(task["status"], "stopped at step 4")
        self.assertNotIn("5", [s["id"] for s in task["steps"]])
        # UI-only step (help.open) has no host dispatch: must be 'not compared', never 'ok'
        step2a = next(s for s in task["steps"] if s["id"] == "2a")
        self.assertEqual(step2a["status"], "not compared")

    def test_never_damaged_or_missing_record_shown_as_playable(self) -> None:
        """A task with a lost, missing, or tampered private record is never shown as playable."""
        import rehearse
        out = self.root / "out_damaged"
        report = self._run_rehearse(
            ["M1"],
            out,
            win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id, drop_record=True),
        )
        self.assertFalse(report["tasks"][0]["playable"])
        self.assertEqual(report["playable"], 0)
        # Now run a clean M1, then tamper stream.jsonl on disk and verify verify_record rejects it
        out2 = self.root / "out_tamper"
        rep2 = self._run_rehearse(["M1"], out2, win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id))
        self.assertTrue(rep2["tasks"][0]["playable"])
        stream = next((out2 / "M1" / "records").rglob("stream.jsonl"))
        stream.write_bytes(stream.read_bytes()[:-10])
        ok, why = rehearse.verify_record(out2 / "M1" / "unit" / "evidence", out2 / "M1" / "records")
        self.assertFalse(ok)
        self.assertTrue(why)

    def test_never_key_sent_to_another_window(self) -> None:
        """Keys from rehearse never go to another window (OTHER); practice copy (COPY) is allowed."""
        out = self.root / "out_focus"
        make_start(self.start, "M1")
        api = fakes.Windows()
        api.pixels = [b"\x20\x30\x40\xff\x50\x60\x70\xff" * (1280 * 720 // 2)]
        api.focus = api.OTHER
        api.faults = {"bring to front 1": True, "bring to front 2": True, "bring to front 3": True}

        def start_fake(command, env, folder):
            ev = Path(env["M600_EVENTS_DIR"])
            (ev / "previews").write_text("", encoding="utf-8")
            (ev / "godot.log").write_text(fakes.LOG.format(fakes.CARD), encoding="utf-8")
            ready = {
                "build": self.build_id,
                "session": "session-5c1e",
                "epoch": 1,
                "sample": False,
                "services": ["documents", "modules", "provenance", "recording", "views"],
            }
            (ev / "ready.json").write_text(json.dumps(ready), encoding="utf-8")
            api.log.append(("start", command, env, folder))
            return api

        api.start = start_fake
        report = self._run_rehearse(["M1"], out, api=api)
        # Focus stayed on OTHER, so zero key events were sent and unit stopped
        sent_keys = [e for e in api.log if isinstance(e, list) and e[0] in ("key", "button")]
        self.assertEqual(sent_keys, [])
        self.assertFalse(report["tasks"][0]["playable"])
        # Practice copy COPY is allowed by window.Window
        clock = fakes.Clock()
        api2 = fakes.Windows()
        api2.pixels = [b"\x20\x30\x40\xff\x50\x60\x70\xff" * (1280 * 720 // 2)]
        ev2 = self.root / "ev_copy"
        ev2.mkdir()
        (ev2 / "previews").write_text("", encoding="utf-8")
        (ev2 / "godot.log").write_text(fakes.LOG.format(fakes.CARD), encoding="utf-8")
        (ev2 / "ready.json").write_text(json.dumps(fakes.READY), encoding="utf-8")
        (ev2 / "practice-1").mkdir()
        (ev2 / "practice-1" / "ready.json").write_text(json.dumps(fakes.READY), encoding="utf-8")
        (ev2 / "practice-1" / "previews").write_text("", encoding="utf-8")
        win = window.Window(lambda: (["game.exe"], {}, self.root, ev2 / "ready.json"), api2, clock)
        win.open()
        api2.found = [api2.OURS, api2.COPY]
        api2.focus = api2.COPY
        win.see()
        self.assertEqual(win.do({"do": "press", "key": "Space", "with": []}, clock.monotonic() + 10), driver.DONE)
        win.close()

    def test_never_held_key_or_running_program_left(self) -> None:
        """After normal end, crash, or Ctrl+C, no key stays down and no program stays running."""
        for label, kwargs in (
            ("normal", {"hold_key_on_do": True}),
            ("crash", {"hold_key_on_do": True, "crash_at_do": 2}),
            ("ctrl_c", {"hold_key_on_do": True, "interrupt_at_do": 2}),
        ):
            with self.subTest(label):
                out = self.root / f"out_{label}"
                box: list[ScriptHostWindow] = []

                def factory(world, clock, kw=kwargs):
                    w = ScriptHostWindow(world, clock, build=self.build_id, **kw)
                    box.append(w)
                    return w

                self._run_rehearse(["M1"], out, win_factory=factory)
                self.assertEqual(len(box), 1)
                self.assertFalse(box[0].running)
                self.assertEqual(box[0].down, [])

    def test_never_persons_solve_settings_or_folders_touched(self) -> None:
        """Environment points home/settings/overlay inside world; M4/M6/M8/M10 use safe mode; each M600_* set once."""
        import unit
        make_start(self.start, "M4")
        make_start(self.start, "M1")
        out_m4 = self.root / "out_m4"
        out_m1 = self.root / "out_m1"
        p4 = unit.make("M4", self.program, out_m4, start=self.start, private=self.private)
        p1 = unit.make("M1", self.program, out_m1, start=self.start, private=self.private)
        c4, c1 = check.load(p4), check.load(p1)
        self.assertTrue(c4["safe"])
        self.assertFalse(c1["safe"])
        self.assertNotIn("DOTNET_ROOT", c1["environment"])
        (self.program / "runtime" / "shared").mkdir(parents=True)
        (self.program / "runtime" / "shared" / "createdump.exe").write_bytes(b"not the engine")
        own = check.load(unit.make("M1", self.program, self.root / "out_own", start=self.start, private=self.private))
        self.assertEqual((own["environment"]["DOTNET_ROOT"], own["command"]), ("{program}/runtime", c1["command"]))
        # No M600_* overlap between unit.py, play.OURS, and private_record.VARIABLE
        for cfg in (c4, c1):
            env_keys = {k.upper() for k in cfg["environment"]}
            self.assertEqual(env_keys & set(play.OURS), set())
            self.assertNotIn(private_record.VARIABLE, env_keys)
        # Environment built for world redirects HOME, USERPROFILE, APPDATA, LOCALAPPDATA, TEMP, TMP inside world
        world = Path(c1["world"])
        built = surroundings.environment(world, {})
        for var in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP"):
            self.assertTrue(Path(built[var]).resolve().is_relative_to(world.resolve()), f"{var}={built[var]}")
        # play.read accepts both configs and rejects any duplicate M600_*
        play.read(p4)
        play.read(p1)

    def test_never_script_text_given_to_solver(self) -> None:
        """No text from scripts/B#.json leaks into the solver prompt, told rows, or world files."""
        out = self.root / "out_noleak"
        self._run_rehearse(["M1"], out, win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id))
        script_text = (K2 / "scripts" / "B1.json").read_text(encoding="utf-8")
        marker = "operation.phase.append_twist"
        self.assertIn(marker, script_text)
        # Check evidence told rows and solver prompt never mention script commands or script words
        rows, _, _ = play.record.read(out / "M1" / "unit" / "evidence")
        for row in rows:
            if row["kind"] == "told":
                self.assertNotIn(marker, row["text"])
                self.assertNotIn("B1.json", row["text"])
        # Check world holds no script file or text
        world = out / "M1" / "worlds" / "world"
        for path in world.rglob("*"):
            if path.is_file():
                data = path.read_bytes()
                self.assertNotIn(marker.encode("utf-8"), data)

    def test_never_local_path_in_report(self) -> None:
        """Neither report.json nor report.md contains any local path, drive letter, home, or checkout path."""
        out = self.root / "out_report"
        self._run_rehearse(
            ["M1"],
            out,
            win_factory=lambda w, c: ScriptHostWindow(
                w, c, build=self.build_id, refuse_rows={"operation.preview": "KN5:preview.refused"}
            ),
        )
        for name in ("report.json", "report.md"):
            text = (out / name).read_text(encoding="utf-8")
            self.assertIsNone(DRIVE_RE.search(text), f"local path in {name}: {DRIVE_RE.search(text)}")
            for forbidden in (str(self.root), str(self.program), str(self.start), str(ROOT), str(Path.home())):
                self.assertNotIn(forbidden, text, f"path {forbidden!r} leaked into {name}")
                self.assertNotIn(forbidden.replace("\\", "/"), text)

    # ---- Core functional tests ----

    def test_a_programs_folder_holds_the_build_and_no_trace_of_its_making(self) -> None:
        import program
        built, engine, out = self.root / "made", self.root / "godot", self.root / "laid"
        fakes.product(built)
        build = built / "build"
        parts = {"format": "f", "identity": "c9", "head": "0" * 40, "dirty": False, "parts": {"kernel:kernel.json": {"path": "kernel.json"}}}
        (build / "product.json").write_text(json.dumps(parts | {"godot": "D:/people/grace-private/engine"}), encoding="utf-8")
        for place in ("logs/core.log", "native/CMakeFiles/log.yaml", "shell/dotnet/packages/a.metadata",
                      "shell/project/.godot/mono/temp/obj/a.json"):
            (build / place).parent.mkdir(parents=True, exist_ok=True)
            (build / place).write_text("made in D:/people/grace-private/x", encoding="utf-8")
        engine.mkdir()
        dotnet = self.root / "dotnet"
        for place in ("host/fxr/10.0.1/hostfxr.dll", "shared/Microsoft.NETCore.App/10.0.1/System.dll", "sdk/10.0.1/csc.dll"):
            (dotnet / place).parent.mkdir(parents=True, exist_ok=True)
            (dotnet / place).write_bytes(b"dotnet")
        listed = self.root / "listed.txt"
        listed.write_text("grace-private\n", encoding="utf-8")
        with self.assertRaises(driver.Stop):  # no engine
            program.make(build, engine, dotnet, out, private=listed)
        for name in ("Engine.exe", "Engine_console.exe"):
            (engine / name).write_bytes(b"engine")
        with self.assertRaises(driver.Stop):  # no runtime
            program.make(build, engine, engine, out, private=listed)
        found = program.make(build, engine, dotnet, out, private=listed)
        self.assertEqual(found, facts.read(out))
        self.assertEqual(sorted(p.name for p in out.iterdir()), ["build", "engine", "overlay", "runtime"])
        self.assertEqual(sorted(p.name for p in (out / "runtime").iterdir()), ["host", "shared"])  # not the compiler
        self.assertEqual([p.name for p in (out / "engine").iterdir()], ["Engine.exe"])
        self.assertEqual(json.loads((out / "build" / "product.json").read_text(encoding="utf-8")), parts)
        self.assertFalse([p for p in out.rglob("*") if p.is_file() and b"grace-private" in p.read_bytes()])
        with self.assertRaises(driver.Stop):  # never over another one
            program.make(build, engine, dotnet, out, private=listed)
        (build / "shell" / "note.txt").write_text("grace-private", encoding="utf-8")
        with self.assertRaisesRegex(driver.Stop, "private text in reach"):
            program.make(build, engine, dotnet, self.root / "laid2", private=listed)

    def test_never_beside_another_driver(self) -> None:
        """While a scored unit holds the driver's lock, nothing is sent and the task is not started."""
        ledger = self.root / "ledger_zone" / "ledger.jsonl"
        ledger.parent.mkdir()
        with mock.patch.object(spend, "LEDGER", ledger), spend.locked(ledger.with_name("driver"), 0):
            code = ("import sys; sys.path.insert(0, sys.argv[1]); import spend; from pathlib import Path\n"
                    "with spend.locked(Path(sys.argv[2]), 0): pass")
            other = subprocess.run([sys.executable, "-B", "-c", code, str(K2), str(ledger.with_name("driver"))], capture_output=True)
            self.assertNotEqual(other.returncode, 0)  # the lock holds against another process
            boxes: list = []
            report = self._run_rehearse(["M1"], self.root / "out_beside", ledger_path=ledger,
                                        win_factory=lambda w, c: boxes.append(1) or ScriptHostWindow(w, c, build=self.build_id))
        self.assertEqual((report["tasks"][0]["status"], report["playable"], boxes), ("not started", 0, []))

    def test_never_a_solve_that_came_back_in_another_state(self) -> None:
        import rehearse
        table, step = rehearse.load_table(), {"id": "8c", "command": "session.resume", "expect": {"state": "solved"}}

        def verify(last: str) -> str:
            after = {"frames": 3, "last": last, "length": 2, "session": "s"}
            return rehearse.verify_step("B3", step, [{"body": {"kind": "opening"}}], after, after, 1, 2, {"solved": "b" * 64}, {}, table, [])[0]
        self.assertEqual((verify("b" * 64), verify("a" * 64)), ("ok", "failed"))

    def test_never_an_action_that_was_not_done(self) -> None:
        import rehearse
        table, still = rehearse.load_table(), {"frames": 1, "last": "a", "length": 0, "session": "s"}
        step = {"id": "2a", "command": "camera.rotate", "expect": {"state": "a"}}

        def verify(outcome: str) -> str:
            return rehearse.verify_step("B2", step, [], still, still, 1, 1, {}, {}, table, [{"kind": "became", "outcome": outcome}])[0]
        self.assertEqual((verify(driver.DONE), verify(driver.NOTHING), verify(driver.PART)), ("not compared", "failed", "failed"))

    def test_work_beside_the_window_is_judged_by_its_own_end(self) -> None:
        import rehearse
        table = rehearse.load_table()
        name = rehearse.sha("operation.preview")
        step = {"id": "4", "command": "operation.preview", "expect": {"outcome": "done", "state": "d0"}}

        def row(**body):
            return {"body": {"from": "host"} | body}
        begun = [row(kind="begin", work="dispatch", id=5, command="c"), row(kind="dispatch", id=5, row=name),
                 row(kind="end", work="dispatch", id=5, fate="running"), row(kind="begin", work="job", id=1, command="c")]
        still = {"last": "a", "length": 1, "session": "s"}

        def judged(*more):
            return rehearse.verify_step("B1", step, [*begun, *more], still, still, 1, 1, {}, {"state": "d0"}, table, [])[0]
        self.assertTrue(rehearse.at_work(begun))
        self.assertEqual(judged(), "failed")
        other = [row(kind="begin", work="job", id=2, command="x"), row(kind="end", work="job", id=2, fate="completed")]
        self.assertEqual(judged(*other), "failed")  # the end of something else
        for fate, status in (("completed", "ok"), ("cancelled", "failed")):
            end = row(kind="end", work="job", id=1, fate=fate)
            self.assertFalse(rehearse.at_work([*begun, end]))
            self.assertEqual(judged(end), status)

    def test_a_refusal_before_the_host_is_shown_and_not_counted_as_proven(self) -> None:
        import rehearse
        table, still = rehearse.load_table(), {"last": "a", "length": 1, "session": "s"}
        step = {"id": "1", "command": "session.undo", "expect": {"outcome": "refused", "state": "d0"}}
        self.assertEqual(rehearse.verify_step("B1", step, [], still, still, 1, 1, {}, {"state": "d0"}, table, [])[0], "not compared")
        self.assertEqual(rehearse.verify_step("B1", step, [], still, still | {"last": "b", "length": 2}, 1, 1, {}, {"state": "d0"}, table, [])[0], "failed")

    def test_what_leads_to_a_step_is_done_first(self) -> None:
        import rehearse
        table = rehearse.load_table()
        script = next(one for one in rehearse.check.load_all()[1] if one["id"] == "B1")
        batches, _ = rehearse.plan_batches("B1", next(s for s in script["steps"] if s["id"] == "7b"), script["operands"], table)
        self.assertEqual([[one["key"] for one in batch] for batch in batches], [["F2"], ["R"]])
        batches, _ = rehearse.plan_batches("B1", next(s for s in script["steps"] if s["id"] == "3"), script["operands"], table)
        self.assertEqual(batches[-1][0], rehearse.VIEW_KEY)
        self.assertIn("> operation.phase.select Core", [one.get("text") for batch in batches for one in batch])

    def test_a_step_in_the_practice_copy_is_held_against_its_own_journal(self) -> None:
        import rehearse
        world = self.root / "copy_world"
        for name in ("session", "session-practice-2", "session-practice-10", "session-practice-x"):
            (world / name).mkdir(parents=True)
            (world / name / "journal").write_bytes(fakes.frame(record="command_session", session=name, start="0"))
        self.assertEqual(rehearse.journal_state(world)["session"], "session")
        self.assertEqual(rehearse.journal_state(world, True)["session"], "session-practice-10")

    def test_an_opening_is_no_entry_and_a_step_of_the_layout_no_move(self) -> None:
        import rehearse
        world, entries = self.root / "kinds_world", [
            ("commit", "twist.apply", 1), ("workspace", "work.layout.set", 0), ("undo", "layout.undo", 0), ("redo", "layout.redo", 0),
            ("protection", "protect.lock", 0), ("record", "macro.save", 0), ("undo", "session.undo", 1), ("redo", "session.redo", 1),
            ("jumble_word", "jumble.word.commit", 1), ("crossing", "jumble.on", 1)]
        (world / "session").mkdir(parents=True)
        path = world / "session" / "journal"
        path.write_bytes(fakes.frame(record="command_session", session="s", start="0") + fakes.frame(record="command_epoch", epoch=2))
        moves = 0
        for number, (kind, row, move) in enumerate(entries, 1):
            path.write_bytes(path.read_bytes() + fakes.frame(record="command_action", transaction={"kind": kind, "row": row, "post": "p"}))
            moves += move
            found = rehearse.journal_state(world)
            self.assertEqual((found["length"], found["moves"]), (number, moves), row)

    def test_going_back_to_the_solve_is_held_against_the_solve(self) -> None:
        import rehearse
        table, step = rehearse.load_table(), {"id": "6", "command": "session.practice", "expect": {"state": "o0", "moves": ["prepared"]}}
        rows = [{"body": {"from": "host", "kind": "dispatch", "id": 1, "row": rehearse.sha("session.practice")}},
                {"body": {"from": "host", "kind": "end", "id": 1, "fate": "completed"}}]

        def verify(last: str) -> str:
            solve = {"frames": 1, "last": last, "length": 0, "session": "s"}
            return rehearse.verify_step("B6", step, rows, solve, solve, 1, 1, {"o0": "a", "o1": "b"}, {"state": "o1", "moves": ["own word"]}, table, [])[0]
        self.assertEqual((verify("a"), verify("b")), ("ok", "failed"))

    def test_every_step_without_a_command_says_why_nothing_is_compared(self) -> None:
        import rehearse
        table = rehearse.load_table()
        for script in check.load_all()[1]:
            for step in script["steps"]:
                sid = f"{script['id']}.{step['id']}"
                if not step.get("command") and step.get("act") not in (rehearse.START_ACT, rehearse.RESTART_ACT) and sid not in table["missing"]:
                    self.assertIn(sid, table["uncompared"])

    def test_rehearse_plays_m1_and_reports_playable(self) -> None:
        """Full M1 rehearsal on fake window finishes cleanly, keeps private record, and counts playable: 1 of 1."""
        out = self.root / "out_ok"
        report = self._run_rehearse(["M1"], out, win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id))
        self.assertEqual(report["playable"], 1)
        self.assertEqual(report["total"], 1)
        self.assertEqual(report["summary_line"], "playable: 1 of 1")
        self.assertEqual(report["tasks"][0]["status"], "played")
        self.assertTrue(report["tasks"][0]["playable"])
        md = (out / "report.md").read_text(encoding="utf-8")
        self.assertTrue(md.rstrip().endswith("playable: 1 of 1"))

    def test_a_walk_is_played_from_its_tasks_start_and_never_moves_the_solve(self) -> None:
        """K2 C5: a walk of rehearse.json has actions of its own; what it shows is in its pictures, and a turn in it is a failure."""
        import rehearse
        make_start(self.start, "M1")
        window = lambda w, c: ScriptHostWindow(w, c, build=self.build_id)
        table = rehearse.load_table()
        for name, walk in table["walks"].items():
            self.assertTrue(all(0 < len(step["actions"]) <= driver.ACTIONS and step["reason"] for step in walk["steps"]), name)
            self.assertEqual(len({step["id"] for step in walk["steps"]} | {"0"}), len(walk["steps"]) + 1, name)
            self.assertEqual(json.loads((K2 / "overlays" / name / "overlay.json").read_text(encoding="utf-8"))["format"], "magic600-overlay", name)
        report = self._run_rehearse(["C5"], self.root / "walk", win_factory=window)["tasks"][0]
        self.assertEqual((report["task"], report["status"], report["playable"], report["safe"]), ("C5", "played", True, False))
        self.assertEqual([(step["status"], step["why"]) for step in report["steps"][1:]], [("not compared", step["reason"]) for step in table["walks"]["C5"]["steps"]])
        self.assertTrue(all((self.root / "walk" / step["after_picture"]).is_file() for step in report["steps"][1:]))
        turn = {"id": "a", "reason": "a turn", "actions": [{"do": "press", "key": "J", "with": []}]}
        with mock.patch.object(rehearse, "load_table", lambda: table | {"walks": {"C5": {"task": "M1", "steps": [turn]}}}):
            report = self._run_rehearse(["C5"], self.root / "turn", win_factory=window)["tasks"][0]
        self.assertEqual((report["steps"][1]["status"], report["steps"][1]["why"], report["playable"]), ("failed", "the solve moved in a walk", False))

    def test_never_a_play_whose_customisations_are_not_those_of_its_file(self) -> None:
        """K2 C5: every start says what is in force of the program folder's overlay, and a play that says another file is none."""
        own = self.program / "overlay" / "overlay.json"
        own.unlink()
        report = self._run_rehearse(["M1"], self.root / "bare", win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id))
        self.assertEqual(report["tasks"][0]["customisations"], [{"launch": 1, "file": None, "look": "none", "state": sha("settings"), "left_out": 0}])
        self.assertEqual(report["playable"], 1)
        report = self._run_rehearse(["M1"], self.root / "safe", win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id, look={"look": 4}))
        self.assertEqual(report["tasks"][0]["customisations"], [{"launch": 1, "file": None, "look": "safe mode", "state": "0" * 64, "left_out": 0}])
        self.assertEqual(report["playable"], 1)
        own.write_bytes(b"{}")
        file = sha("{}")
        none, settings = {"last": "0" * 64}, sha("settings")[:12]
        other, silent = "launch 1 ran with another customisation file than it was given", "launch 1 did not say which customisations it laid"
        plays = [(None, None, 1, "used", f"customisations: launch 1 used {file[:12]}, settings {settings}, 3 entries left out"),
                 (none | {"look": 2}, None, 1, "set aside", f"customisations: launch 1 set aside, settings {settings}, 0 entries left out"),
                 (none | {"look": 4}, None, 0, "safe mode", other),
                 ({"last": sha("another")}, None, 0, "used", other),
                 (none | {"look": 0}, None, 0, "none", other),
                 # The host reads the file again when it lays it: another one by then, or one that it cannot read any more.
                 (None, {"last": sha("another")}, 0, "used", f"used {sha('another')[:12]}, settings {settings}, 3 entries left out; {other}"),
                 (None, none | {"look": 3}, 0, "unreadable", other),
                 (None, {}, 0, "used", silent),
                 ({}, None, 0, None, silent)]
        for number, (look, laid, playable, found, words) in enumerate(plays):
            with self.subTest(look=look, laid=laid):
                out = self.root / f"play{number}"
                report = self._run_rehearse(["M1"], out, win_factory=lambda w, c, look=look, laid=laid: ScriptHostWindow(w, c, build=self.build_id, look=look, laid=laid))
                self.assertEqual((report["playable"], [one["look"] for one in report["tasks"][0]["customisations"]]), (playable, [found] if found else []))
                self.assertIn(words, (out / "report.md").read_text(encoding="utf-8"))

    def test_a_later_change_of_the_customisations_keeps_its_own_file_and_settings(self) -> None:
        """K2 C5: each entry of the report is one row of the host's, never the file of one with the settings of another."""
        import rehearse
        stream = self.root / "stream.jsonl"
        def told(look: int, last: str, state: str, rows: int) -> dict:
            return {"body": {"from": "host", "kind": "overlay", "launch": 1, "look": look, "last": last, "state": state, "rows": rows}}
        a, b, zeros = sha("a"), sha("b"), "0" * 64
        rows = [told(1, a, zeros, 0), told(1, a, sha("of a"), 2), told(1, b, sha("of b"), 1), told(0, zeros, sha("shipped"), 0)]
        stream.write_text("\n".join(["{}", *map(json.dumps, rows)]) + "\n", encoding="utf-8")
        entry = {"launch": 1, "file": a, "look": "used", "state": sha("of a"), "left_out": 2}
        self.assertEqual(rehearse.in_force(SimpleNamespace(paths={"stream": stream}, launches=[{"overlay": a}])),
                         ([entry, entry | {"file": b, "state": sha("of b"), "left_out": 1}, entry | {"file": None, "look": "none", "state": sha("shipped"), "left_out": 0}], None))

    def test_rehearse_json_holds_no_script_answer_and_covers_all_142_steps(self) -> None:
        """rehearse.json is pure ASCII, holds no script answers, and step classification accounts for all 142 steps."""
        import rehearse
        raw = (K2 / "rehearse.json").read_bytes()
        self.assertTrue(raw.isascii())
        self.assertNotIn(b"\r", raw)
        table = json.loads(raw.decode("utf-8"))
        # Must not contain any puzzle word, piece/position id, or script operand answer
        text = raw.decode("utf-8")
        for _, scripts in [check.load_all()]:
            for script in scripts:
                self.assertEqual(check.leaks(script, text), [], f"rehearse.json leaked {script['id']}")
        counts = rehearse.classify_all_steps(table)
        self.assertEqual(sum(counts.values()), 142)

    def test_unit_cli_runs_without_pythonutf8(self) -> None:
        """unit.py CLI runs cleanly even when PYTHONUTF8 is removed from the environment."""
        make_start(self.start, "M4")
        out = self.root / "out_cli"
        env = {k: v for k, v in os.environ.items() if k.upper() != "PYTHONUTF8"}
        done = subprocess.run(
            [sys.executable, "-B", str(K2 / "unit.py"), "M4",
             "--program", str(self.program), "--out", str(out),
             "--start", str(self.start), "--private", str(self.private)],
            env=env, capture_output=True, text=True, timeout=60,
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        cfg = check.load(out / "unit" / "unit.json")
        self.assertTrue(cfg["safe"])
        self.assertEqual(cfg["unit"], "rehearse/M4/1")
        self.assertEqual(cfg["channel"], "script")

    def test_rehearse_continues_after_independent_failure_and_handles_restart(self) -> None:
        """An independent missing step (B2.3) lets later steps run, and app.exit restarts via driver.come_back."""
        import rehearse
        out, table = self.root / "out_b2", rehearse.load_table()
        table["missing"]["B2.3"] = "nothing answers it here"
        with mock.patch.object(rehearse, "load_table", lambda: table):
            report = self._run_rehearse(["M2"], out, win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id))
        t = report["tasks"][0]
        self.assertFalse(t["playable"])
        by_id = {s["id"]: s for s in t["steps"]}
        self.assertEqual(by_id["3"]["status"], "failed")
        # Step 4 (density.preset.set) does not depend on B2.3, so rehearsal continued past step 3
        self.assertIn("4", by_id)
        self.assertEqual(by_id["4"]["status"], "ok")
        # Step 12a/12b/12c (app.exit + restart + session.resume) all executed cleanly through driver.come_back
        self.assertEqual(by_id["12a"]["status"], "ok")
        self.assertEqual(by_id["12b"]["status"], "ok")
        self.assertEqual(by_id["12c"]["status"], "ok")


if __name__ == "__main__":
    unittest.main()
