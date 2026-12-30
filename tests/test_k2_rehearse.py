"""Tests for unit.py, rehearse.py, rehearse.json, and channel 'script' on fakes: no window, network, API key, or ledger.

Covers every 'What must never happen' guard plus unit creation, step-to-keys, private-record verification,
failure continuation, report sanitization, and execution without PYTHONUTF8.
Standard library only.
"""
from __future__ import annotations

import contextlib
import hashlib
import http.client
import io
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

import beside  # noqa: E402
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


def research_files(operands: dict, *names: str) -> list[str]:
    """The files that these operands of a research step name, each once."""
    found = []
    for name in names:
        value = operands[name]["value"]
        found += value.values() if isinstance(value, dict) else value if isinstance(value, list) else [value]
    return list(dict.fromkeys(found))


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
    if task_id == "M9":
        for name in research_files(script["operands"], "manifest", "members", "certificate", "inputs"):
            path = folder / "files" / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(f"what stands in {name}\n", encoding="utf-8", newline="\n")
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
        self.later, self.sleeps = [], clock.sleep  # what the program does by itself, and when
        clock.sleep = self._sleep

    def _sleep(self, seconds: float) -> None:
        self.sleeps(seconds)
        for due in [one for one in self.later if one[0] <= self.clock.monotonic()]:
            self.later.remove(due)
            due[1]()
            self._written()

    def _written(self) -> None:
        """Until the record has the rows: the pipe is read beside."""
        import time as _t
        deadline = _t.monotonic() + 5.0
        while self.record.stream.n < self.host_written + self.launch_no and not self.record.lost and _t.monotonic() < deadline:
            _t.sleep(0.001)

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
            self._emit_host("action", work="dispatch", id=wid, order=private_record.solve(self.journal.read_bytes())["length"], state=post)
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
            self._emit_host("action", work="dispatch", id=wid, order=private_record.solve(self.journal.read_bytes())["length"], state=post)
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
            self._emit_host("action", work="dispatch", id=wid, order=private_record.solve(self.journal.read_bytes())["length"], state=post)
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
            self._emit_host("opening", opening=1, genesis=private_record.solve(self.journal.read_bytes())["genesis"], epoch=1)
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


class CopyWindow(ScriptHostWindow):
    """The fake with a practice copy: another process with a window, a session, rows and numbers of its own. `fault` is what goes wrong."""

    OWN = ("launch_no", "seq", "last_digest", "work_id", "state_stack", "redo_stack", "journal")

    def __init__(self, *given, fault: str = "", **more) -> None:
        super().__init__(*given, **more)
        self.fault, self.home, self.asked, self.copies, self.behind = fault, None, False, 0, []
        import rehearse
        self.new = rehearse.load_table()["steps"]["B6.2a"]["actions"][-2]

    def _in(self, own: dict) -> dict:
        was = {name: getattr(self, name) for name in self.OWN}
        vars(self).update(own)
        return was

    def _open_copy(self) -> None:
        self._dispatch("session.practice")
        if self.fault == "no copy":
            return
        self.copies += 1
        folder = self.world / f"session-practice-{self.copies}"
        folder.mkdir()
        (folder / "journal").write_bytes(fakes.frame(record="command_session", identity=fakes.FULL, session="copy", start=self.state_stack[-1]))
        launch = self.launch_no << 32 | self.copies
        self._emit_host("copy", id=launch)
        self.home = self._in({"launch_no": launch, "seq": 0, "last_digest": "", "work_id": 0, "state_stack": list(self.state_stack), "redo_stack": [],
                              "journal": folder / "journal"})
        self._emit_host("opening", opening=1, genesis=private_record.solve(self.journal.read_bytes())["genesis"], epoch=1)

    def _close_copy(self, whole: bool = True) -> None:
        if whole:
            self._emit_host("closing", opening=1)
            self._emit_host("stop", lost=1 if self.fault == "lost rows" else 0)
            if self.fault != "no last word":
                word = {"last": self.last_digest, "launch": self.launch_no, "rows": self.seq, "works": {"dispatch": self.work_id, "job": 0}}
                os.write(self.line.end, private_record.canonical(word) + b"\n")
        self._in(self.home)
        self.home = None

    def _finish_pipe(self) -> None:
        if self.home:
            self._close_copy(whole=False)
        super()._finish_pipe()

    def see(self) -> tuple[bytes, dict]:
        copy = self._in(self.home) if self.home else None  # the driver's rows are counted by the program's own launch
        picture, facts = super().see()
        if copy:
            self._in(copy)
        now = int(self.clock.monotonic() * 1e9)
        if self.behind:  # drawn right behind the picture
            self.behind.pop()()
            self._written()
        return picture, facts | {"capture": [now, now + 1]} | ({"copy": True} if copy and self.fault != "not in front" else {})

    def do(self, action: dict, until: float) -> str:
        key, mods = action.get("key"), set(action.get("with", ()))
        if action["do"] == "press" and key == "Enter" and self.palette_open and "session.practice" in self.typed:
            self.palette_open, self.asked, self.do_count = False, True, self.do_count + 1
            return driver.DONE
        if action["do"] == "press" and key == "Enter" and not mods and self.asked:
            self.asked = False
            self._open_copy()
            return driver.DONE
        if not self.home:
            return super().do(action, until)
        if (action["do"], action.get("x"), action.get("y")) == ("click", self.new["x"], self.new["y"]):
            self._dispatch("file.document.new")
        elif action["do"] != "press":
            return super().do(action, until)
        elif (key, mods) == ("B", {"Ctrl"}):
            self._dispatch("file.document.compile")
        elif (key, mods) == ("Enter", {"Ctrl"}):
            self._preview()
        elif (key, mods) == ("Enter", {"Ctrl", "Shift"}):
            self._commit()
        elif (key, mods) == ("F4", {"Alt"}):
            if self.fault != "stays":
                self._close_copy()
            if self.fault == "solve moved":
                self._append_journal(sha("moved"))
        else:
            return super().do(action, until)
        self.do_count += 1
        return driver.DONE

    def _preview(self) -> None:
        self._dispatch("tool.other.tryword" if self.fault == "another tool" else "tool.mine.tryword")

        if self.fault != "not told":
            self._emit_host("previews", opening=1, id=7, order=0, state=self.state_stack[-1], command=sha("draft"), last=sha("steps"), actions=6493)

        def drawn() -> None:
            self.preview_count += 1
            shown = {"epoch": 1, "id": 1, "row": 1, "frame": self.do_count}
            self._emit_host("frame", **shown, order=0, previews={"not drawn": 0, "an older one": 6}.get(self.fault, 7), state=sha("camera"), actions=1)
            self._emit_host("delivery", **shown | ({"frame": 0} if self.fault == "not on the screen" else {}))
        if self.fault == "drawn late":
            self.later.append((self.clock.monotonic() + 1.5, drawn))
        elif self.fault == "drawn behind the picture":
            self.behind.append(drawn)
        else:
            drawn()

    def _commit(self) -> None:
        if self.fault == "crash":
            self._close_copy(whole=False)
        elif self.fault == "nothing":
            pass
        elif self.fault == "in the solve":
            copy = self._in(self.home)
            self._dispatch("operation.execute", commit=True)
            self.home = self._in(copy)
        elif self.fault == "pressed there":
            copy = self._in(self.home)
            self._emit_host("press", id=self.do_count)
            self.home = self._in(copy)
            self._dispatch("operation.execute", commit=True)
        else:
            before = self.journal.read_bytes()
            self._dispatch("operation.execute", commit=True)
            if self.fault == "not in the journal":
                self.journal.write_bytes(before)


class ResearchWindow(ScriptHostWindow):
    """The fake with a research session, which the solve's own process holds. It knows its script's steps by the last thing that each one
    does, and answers then as the host does. `fault` is what goes wrong."""

    def __init__(self, world: Path, clock: fakes.Clock, *, fault: str = "", **more) -> None:
        super().__init__(world, clock, **more)
        import rehearse
        script = next(one for one in check.load_all()[1] if one["id"] == "B9")
        self.named = script["operands"]
        self.plan = [(step["id"], action) for step in script["steps"][1:]
                     for batch in rehearse.plan_batches("B9", step, script["operands"], rehearse.load_table())[0] for action in batch
                     if action["do"] != "wait"]  # the driver waits by itself
        self.fault, self.at, self.number = fault, 0, 0

    def _command(self, row: str, wait: float = 0, files: tuple = (), **end) -> None:
        self.number += 1
        number = self.number
        self._emit_host("rbegin", opening=1, id=number, row=sha(row), command=sha("c"))
        told = {"opening": 1, "id": number, "fate": "completed", "order": 0, "last": sha("manifest"), "actions": 0, "state": sha(f"data {number}")} | end

        def ends() -> None:
            for place, file in enumerate(files):
                data = (self.world / "files" / file).read_bytes()
                self._emit_host("rfile", opening=1, id=number, order=place, state=hashlib.sha256(data).hexdigest(), actions=len(data))
            self._emit_host("rend", **told)
            if row == "research.check.report" and self.fault != "not shown":
                self._emit_host("rread", opening=1, id=number, row=sha(row), state=told["state"], order=1, actions=0,
                                last=sha("other") if self.fault == "another report shown" else told["last"],
                                look=1 if self.fault == "of an earlier state" else 0)
        if wait:
            self.later.append((self.clock.monotonic() + wait, ends))
        else:
            ends()

    def _step(self, name: str) -> None:
        fault, run = self.fault, {"order": 1, "last": sha("run")}
        if name == "1b" and fault != "no session":
            self._emit_host("ropen", opening=1, epoch=0)
            self._command("research.open", fate="failed" if fault == "not opened" else "completed")
        elif name == "2a":
            files = research_files(self.named, "manifest", "members")
            self._command("research.archive.import", files=tuple(files[:2] if fault == "one file only" else files), actions=0 if fault == "nothing imported" else 5)
        elif name == "2b":
            self._command("research.claims", order=510, actions=0 if fault == "not ready" else 1)
        elif name == "3a" and fault != "no check":
            files = research_files(self.named, "certificate", "inputs")
            self._command("research.check.run", 999 if fault == "no end" else 0 if fault == "at once" else 1.5,
                          tuple(files[:1] if fault == "no input" else [self.named["manifest"]["value"], *files[1:]] if fault == "another file" else files),
                          **run | ({"order": 2} if fault == "it fails" else {"fate": "cancelled"} if fault == "stopped" else {}))
        elif name == "4a":
            self._command("research.check.report", **run | ({"last": sha("other")} if fault == "report of another run" else {}))
            if fault == "closed early":
                self._emit_host("rclose", opening=1)
        elif name == "4b":
            self._command("research.run.reproduce", **run | ({"order": 0} if fault == "another answer" else {"last": sha("other")} if fault == "another run" else {}))
        elif name == "5" and fault != "still open":
            self._emit_host("rclose", opening=1)
        if (name, fault) in (("3a", "solve moved"), ("5", "solve moved at the end")):
            self._append_journal(sha("moved"))

    def do(self, action: dict, until: float) -> str:
        if not self.running:
            raise driver.Exited(0)
        self.do_count += 1
        self.done.append(action)
        self.sent.append(["event", action["do"], self.clock.time()])
        if self.at < len(self.plan) and action == self.plan[self.at][1]:
            name, self.at = self.plan[self.at][0], self.at + 1
            if self.at == len(self.plan) or self.plan[self.at][0] != name:
                self._step(name)
        return driver.DONE

    def see(self) -> tuple[bytes, dict]:
        self.clock.sleep(0.01)
        picture, facts = super().see()
        now = int(self.clock.monotonic() * 1e9)
        return picture, facts | {"capture": [now, now + 1]}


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
        # A folder that a driver left before the evidence knew of it is no segment, wherever its name stands in the order.
        (stream.parent.parent / f"left-{stream.parent.name}").mkdir()
        self.assertEqual(rehearse.verify_record(out2 / "M1" / "unit" / "evidence", out2 / "M1" / "records")[0], True)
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

    # ---- unit.py for the units of a solver: the two long ones, and no hidden state in their reach ----

    def _long_start(self, *names: str) -> Path:
        """A folder as fixtures.py leaves it: the visible states and, for EJ, the hidden ones beside them."""
        folder = self.root / "made"
        for name in names:
            session = folder / name / "session"
            session.mkdir(parents=True)
            (session / "journal").write_bytes(fakes.frame(record="command_session", identity=fakes.FULL, session=f"session-{name.lower()}", start="0" * 64))
            (folder / f"{name}.json").write_text(json.dumps({
                "format": fixtures.FORMAT, "task": name, "named": {}, "history": 3, "state_digest": "d", "session": f"{name}/session",
                "files_digest": fixtures.digest(folder / name)}), encoding="utf-8")
        return folder

    def _solver_unit(self, task: str, out: str, **more) -> Path:
        import unit
        login = self.root / "login"
        login.mkdir(exist_ok=True)
        given = {"channel": "subscription", "name": f"run1/{task}/1", "private": self.private, "client": ["claude.exe"], "login": str(login)} | more
        return unit.make(task, self.program, self.root / out, **given)

    def test_the_long_units_are_made_with_their_own_start_state_alone(self) -> None:
        made = self._long_start("ES", *fixtures.EJ_TASKS)
        for task, state in (("ES", "ES"), ("EJ", "EJ4")):
            with self.subTest(task):
                path = self._solver_unit(task, f"out_{task}", start=made)
                config, read, record = play.read(path)
                self.assertEqual((config["long"], config["channel"], config["safe"], read["id"], record["task"]), (True, "subscription", False, task, state))
                self.assertEqual((config["ready"]["session"], config["client"]), (f"session-{state.lower()}", ["claude.exe"]))
                self.assertEqual(sorted(p.name for p in Path(config["start"]).iterdir()), [state, f"{state}.json"])
                self.assertEqual(fixtures.digest(Path(config["start"]) / state), fixtures.digest(made / state))
                # Neither the file nor anything under the unit's folder names a hidden state or the folder that holds them.
                self.assertNotIn(json.dumps(str(made))[1:-1], path.read_text(encoding="utf-8"))
                everything = [p.relative_to(self.root / f"out_{task}").as_posix() for p in (self.root / f"out_{task}").rglob("*")]
                self.assertFalse([p for p in everything if "-h" in p], everything)
                surroundings.prepare(Path(config["world"]), Path(config["start"]) / state, record)
                self.assertFalse([p.name for p in Path(config["world"]).rglob("*") if p.suffix == ".json" or p.name.startswith("EJ")])

    def test_a_long_unit_makes_its_own_state_when_none_is_given(self) -> None:
        asked = []

        def fake(binary, out, wanted):
            asked.append(wanted)
            made = self._long_start(*wanted)
            for one in made.iterdir():
                one.rename(out / one.name)
            return {wanted[0]: check.load(out / f"{wanted[0]}.json")}, {}
        with mock.patch.object(fixtures, "make", fake):
            config = check.load(self._solver_unit("EJ", "out_made"))
        self.assertEqual((asked, sorted(p.name for p in Path(config["start"]).iterdir())), ([("EJ4",)], ["EJ4", "EJ4.json"]))

    def test_what_unit_py_refuses_of_a_solvers_unit(self) -> None:
        made = self._long_start("ES", *fixtures.EJ_TASKS)
        make_start(self.start, "M1")
        for number, (task, more, why) in enumerate((
                ("EJ", {"long": False}, "`long` must be true"), ("ES", {"long": False}, "`long` must be true"), ("M1", {"long": True, "start": self.start}, "`long` must be false"),
                ("EJ", {"channel": "paid"}, "subscription"), ("ES", {"channel": "script", "name": None}, "subscription"),
                ("EJ", {"name": "run1/ES/1"}, "name of its own"), ("EJ", {"name": None}, "name of its own"), ("EJ", {"name": "run1/EJ4/1"}, "name of its own"),
                ("EJ", {"start": self.start}, "is not there"), ("EJ4", {}, "unknown task"), ("EJ4-h1", {}, "unknown task: a hidden EJ task"),
                ("EJ", {"name": "run2/EJ/1"}, "must be decided by the owner"))):
            with self.subTest(task=task, more=more), self.assertRaises(driver.Stop) as raised:
                self._solver_unit(task, f"out_no_{number}", **({"start": made} | more))
            self.assertIn(why, raised.exception.note)
            self.assertNotIn("-h", raised.exception.note)
        with self.assertRaisesRegex(driver.Stop, "among the start states"):
            self._solver_unit("EJ", "made/out", start=made)
        (made / "EJ4" / "session" / "journal").write_bytes(b"another one")
        with self.assertRaisesRegex(driver.Stop, "not the one of its record"):
            self._solver_unit("EJ", "out_changed", start=made)

    def test_no_unit_plays_from_a_folder_that_holds_a_hidden_state(self) -> None:
        """Also not one whose file was written by hand; and what is said of it names none."""
        made = self._long_start("EJ4")
        config = check.load(self._solver_unit("EJ", "out_hand", start=made))
        hand = self.root / "hand"  # a unit's file lies apart from its record
        hand.mkdir()
        by_hand = hand / "by_hand.json"
        by_hand.write_text(json.dumps(config | {"start": str(made)}), encoding="utf-8")
        self.assertEqual(play.read(by_hand)[1]["id"], "EJ")
        make_start(self.start, "M1")
        short = hand / "short.json"
        short.write_text(json.dumps(check.load(self._solver_unit("M1", "out_short", start=self.start))), encoding="utf-8")
        self.assertEqual(play.read(short)[1]["id"], "M1")
        for folder, path in ((made, by_hand), (self.start, short)):
            for name in ("EJ4-h2", "EJ8-h3.json"):
                (folder / name).mkdir()
                with self.subTest(path.name, name=name), self.assertRaises(driver.Stop) as raised:
                    play.read(path)
                self.assertIn("holds a hidden one", raised.exception.note)
                self.assertNotIn("-h", raised.exception.note)
                (folder / name).rmdir()

    def test_the_command_line_makes_a_long_unit(self) -> None:
        import unit
        made, login, out = self._long_start("ES", *fixtures.EJ_TASKS), self.root / "login", self.root / "out_line"
        login.mkdir()
        given = ["EJ", "--program", str(self.program), "--out", str(out), "--start", str(made), "--private", str(self.private), "--channel", "subscription"]
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()) as err:
            self.assertEqual(unit.main(given), 1)
            self.assertIn("name of its own", err.getvalue())
            self.assertEqual(unit.main([*given, "--unit", "run1/EJ/1", "--client", "claude.exe", "--client=--verbose", "--login", str(login), "--service", "engine"]), 0)
        config = check.load(out / "unit" / "unit.json")
        self.assertEqual((config["unit"], config["long"], config["client"], config["login"], config["ready"]["services"]),
                         ("run1/EJ/1", True, ["claude.exe", "--verbose"], str(login), ["engine"]))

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

        def verify(*rows: dict) -> str:
            return rehearse.verify_step("B2", step, [], still, still, 1, 1, {}, {}, table, [{"kind": "became", "outcome": driver.DONE}, *rows])[0]
        self.assertEqual([verify({"kind": "became", "outcome": one}) for one in (driver.DONE, driver.NOTHING, driver.PART)], ["not compared", "failed", "failed"])
        for left, status in (([click := {"do": "click", "x": 1, "y": 2, "button": "left"}], "failed"), ([{"do": "wait", "ms": 300}, click], "failed"),
                             ([{"do": "wait", "ms": 300}], "not compared")):  # the driver left the rest of the list out at a preview
            self.assertEqual(verify({"kind": "left out", "actions": left}), status, left)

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
        self.assertTrue(beside.at_work(begun))
        self.assertEqual(judged(), "failed")
        other = [row(kind="begin", work="job", id=2, command="x"), row(kind="end", work="job", id=2, fate="completed")]
        self.assertEqual(judged(*other), "failed")  # the end of something else
        for fate, status in (("completed", "ok"), ("cancelled", "failed")):
            end = row(kind="end", work="job", id=1, fate=fate)
            self.assertFalse(beside.at_work([*begun, end]))
            self.assertEqual(judged(end), status)

    def test_a_refusal_before_the_host_is_shown_and_not_counted_as_proven(self) -> None:
        import rehearse
        table, still = rehearse.load_table(), {"last": "a", "length": 1, "session": "s"}
        pressed = [{"body": {"from": "host", "kind": "press", "id": 1}}]
        other = [{"body": {"from": "host", "kind": "dispatch", "id": 1, "row": sha("orbit.switch")}}, {"body": {"from": "host", "kind": "end", "id": 1, "fate": "completed"}}]
        for outcome in ("refused", "cancelled"):
            step = {"id": "1", "command": "session.undo", "expect": {"outcome": outcome, "state": "d0"}}

            def verify(rows: list[dict], after: dict = still) -> tuple[str, str]:
                return rehearse.verify_step("B1", step, rows, still, after, 1, 1, {}, {"state": "d0"}, table, [])
            self.assertEqual(verify(pressed), ("not compared", table["uncompared"][outcome]))
            self.assertEqual(verify(pressed, still | {"last": "b", "length": 2})[0], "failed")
            self.assertEqual(verify([]), ("failed", "the program heard no key or click of the step"))  # so it cannot have refused anything
            self.assertEqual(verify([*pressed, *other]), ("failed", "the host was sent another command than session.undo"))

    def test_what_leads_to_a_step_is_done_first(self) -> None:
        import rehearse
        table = rehearse.load_table()
        script = next(one for one in rehearse.check.load_all()[1] if one["id"] == "B1")
        batches, _ = rehearse.plan_batches("B1", next(s for s in script["steps"] if s["id"] == "7b"), script["operands"], table)
        self.assertEqual([[one["key"] for one in batch] for batch in batches], [["F2"], ["R"]])
        batches, _ = rehearse.plan_batches("B1", next(s for s in script["steps"] if s["id"] == "3"), script["operands"], table)
        self.assertEqual(batches[-1][0], rehearse.VIEW_KEY)
        self.assertIn("> operation.phase.select Core", [one.get("text") for batch in batches for one in batch])

    def test_a_row_of_the_table_comes_before_the_key_of_the_script(self) -> None:
        """The key of a layout acts only once a view is chosen, and then the table says what a person does in its place."""
        import rehearse
        table = rehearse.load_table()
        script = next(one for one in check.load_all()[1] if one["id"] == "B9")
        step = next(one for one in script["steps"] if one["id"] == "1a")
        self.assertEqual(rehearse.plan_batches("B9", step, script["operands"], table), ([table["steps"]["B9.1a"]["actions"]], None))
        self.assertEqual(rehearse.plan_batches("B9", step, script["operands"], table | {"steps": {}})[0], [[rehearse.parse_key(step["key"])]])

    def test_the_help_of_the_named_control_is_asked_for_by_its_name(self) -> None:
        """F1 answers for what is under the pointer, so the play names the control that the task names."""
        import rehearse
        script = next(one for one in check.load_all()[1] if one["id"] == "B11")
        step = next(one for one in script["steps"] if one["id"] == "1")
        control = {"control": script["operands"]["control"] | {"value": "protection.orbit.unlock"}}
        self.assertEqual(rehearse.plan_batches("B11", step, control, rehearse.load_table()),
                         ([rehearse.palette_call("> help.open protection.orbit.unlock")], None))

    def test_a_long_row_of_actions_is_cut_behind_an_enter(self) -> None:
        import rehearse
        table = rehearse.load_table()
        script = next(one for one in check.load_all()[1] if one["id"] == "B9")
        step = next(one for one in script["steps"] if one["id"] == "2a")
        batches, _ = rehearse.plan_batches("B9", step, script["operands"], table)
        whole = [action["do"] for batch in batches for action in batch]
        self.assertEqual(whole, [action["do"] for action in table["steps"]["B9.2a"]["actions"]])
        self.assertTrue(all(0 < len(batch) <= driver.ACTIONS and batch[-1]["do"] != "type" for batch in batches), batches)
        typed = [action["text"].split(" ", 2)[1:] for batch in batches for action in batch if action["do"] == "type"]
        named = script["operands"]
        self.assertEqual(typed, [["research.files.add", one] for one in named["members"]["value"]] + [["research.archive.import", named["manifest"]["value"]]])

    def test_a_step_in_the_practice_copy_is_held_against_its_own_journal(self) -> None:
        import rehearse
        world = self.root / "copy_world"
        for name in ("session", "session-practice-2", "session-practice-10", "session-practice-x"):
            (world / name).mkdir(parents=True)
            (world / name / "journal").write_bytes(fakes.frame(record="command_session", session=name, start="0"))
        self.assertEqual(rehearse.journal_state(world)["session"], "session")
        side = beside.Beside(world)
        self.assertEqual(side.folder(), "")
        for name in ("session-practice-2", "session-practice-10"):  # the one that the copy names itself, and not the newest
            side.genesis = private_record.solve((world / name / "journal").read_bytes())["genesis"]
            self.assertEqual(rehearse.journal_state(world, side.folder())["session"], name)
        side.genesis = private_record.solve((world / "session" / "journal").read_bytes())["genesis"]
        self.assertEqual(side.folder(), "")  # and never the solve's

    def _m6(self, fault: str = "", **more) -> dict:
        out = self.root / f"out_m6_{fault or 'whole'}".replace(" ", "_")
        report = self._run_rehearse(["M6"], out, win_factory=lambda w, c: CopyWindow(w, c, build=self.build_id, fault=fault, **more))
        return report["tasks"][0]

    def test_a_practice_copy_is_played_and_held_against_its_own_record(self) -> None:
        task = self._m6()
        self.assertEqual((task["status"], task["record"], task["playable"]), ("played", "kept", True), task["steps"])
        found = {step["id"]: (step["status"], step["why"]) for step in task["steps"]}
        self.assertEqual({name for name, (status, _) in found.items() if status != "ok"}, {"2b"})
        self.assertIn("operation.preview", found["4"][1])
        self.assertEqual(found["6"][1], "the practice copy closed, and the solve stands in front as it was left")

    def test_a_preview_that_comes_after_the_picture_is_looked_at(self) -> None:
        """A busy machine draws it a moment after the tool's work ended, and nobody commits what no picture has shown."""
        for slow in ("drawn late", "drawn behind the picture"):
            with self.subTest(slow):
                task = self._m6(slow)
                self.assertEqual((task["status"], task["record"], task["playable"]), ("played", "kept", True), task["steps"])

    def test_never_a_step_in_the_copy_that_its_own_record_does_not_bear_out(self) -> None:
        """What the solve did, what the copy only says, what nobody drew, and a window that is not the copy's: each is a failed step."""
        for fault, step, why in (
                ("no copy", "1", "told of 0 new practice copies"), ("not in front", "1", "not the window in front"),
                ("another tool", "4", "of the practice copy showed no dispatch"), ("not drawn", "4", "no frame on the screen"),
                ("an older one", "4", "no frame on the screen"), ("not told", "4", "no frame on the screen"),
                ("not on the screen", "4", "no frame on the screen"), ("nothing", "5", "of the practice copy showed no dispatch"),
                ("in the solve", "5", "did not stay as it was left"), ("pressed there", "5", "the solve's own window took a part"),
                ("not in the journal", "5", "does not hold what the copy told"), ("crash", "5", "not the window in front"),
                ("solve moved", "6", "did not stay as it was left"), ("stays", "6", "did not say that it closed"), ("lost rows", "6", "lost rows")):
            with self.subTest(fault):
                task = self._m6(fault)
                self.assertEqual((task["status"], task["playable"]), (f"stopped at step {step}", False), task["steps"])
                self.assertIn(why, task["steps"][-1]["why"])
                self.assertEqual(task["steps"][-1]["id"], step)

    def test_never_a_copy_that_crashed_told_as_whole(self) -> None:
        for fault in ("crash", "no last word", "lost rows"):
            with self.subTest(fault):
                task = self._m6(fault)
                self.assertFalse(task["playable"])
                self.assertEqual(task["record"], "a practice copy did not say how it ended, or lost rows")

    def test_nothing_is_pressed_into_the_wrong_one_of_two_windows(self) -> None:
        side = beside.Beside(self.root)
        for place, turn, copy, right in (("", "", False, True), ("", "", True, False), ("practice", "opens", False, True), ("practice", "opens", True, False),
                                         ("practice", "stays", True, True), ("practice", "stays", False, False), ("practice", "back", True, True),
                                         ("practice", "back", False, False), ("research", "stays", True, False), ("research", "back", False, True)):
            seen = [{"copy": True}, {}] if not copy else [{}, {"copy": True}]
            self.assertEqual(side.ready(place, turn, seen) is None, right, (place, turn, copy))

    def test_never_a_row_of_the_copy_counted_for_the_solve(self) -> None:
        import rehearse
        table, still = rehearse.load_table(), {"frames": 1, "last": "a", "length": 0, "session": "s"}
        step = {"id": "3b", "command": "file.document.save_as", "expect": {"state": "o0"}}

        def verify(told: int, launch: int | None) -> str:
            rows = [{"body": {"from": "host", "kind": "dispatch", "launch": told, "id": 1, "row": sha("file.document.save_as")}},
                    {"body": {"from": "host", "kind": "end", "work": "dispatch", "launch": told, "id": 1, "fate": "completed"}}]
            return rehearse.verify_step("B6", step, rows, still, still, 1, 1, {}, {"state": "o0"}, table, [], launch)[0]
        first, second = 1 << 32 | 1, 1 << 32 | 2
        for told, launch, status in ((1, None, "ok"), (first, None, "failed"), (first, first, "ok"), (1, first, "failed"), (second, first, "failed")):
            self.assertEqual(verify(told, launch), status, (told, launch))
        side = beside.Beside(self.root)  # not even where the step finds what it looks for beside it
        with self.assertRaisesRegex(beside.Wrong, "in a step that is not its own"):
            side.after("", "", step, [{"body": {"from": "host", "kind": "dispatch", "launch": first, "id": 1, "row": ""}}], 0, 0, [])

    def test_a_row_that_came_late_belongs_to_the_step_before(self) -> None:
        import rehearse
        table, launch = rehearse.load_table(), 1 << 32 | 1
        world = self.root / "late_world"
        for name in ("session", "session-practice-1"):
            (world / name).mkdir(parents=True)
            (world / name / "journal").write_bytes(fakes.frame(record="command_session", session=name, start="0"))
        side = beside.Beside(world)
        side.launch, side.genesis = launch, private_record.solve((world / "session-practice-1" / "journal").read_bytes())["genesis"]
        side.before(beside.OPENS)
        rows = [{"body": {"from": "host", "kind": "dispatch", "at": 90, "launch": launch, "id": 1, "row": sha("file.document.close")}},
                {"body": {"from": "host", "kind": "end", "work": "dispatch", "at": 110, "launch": launch, "id": 1, "fate": "completed"}}]
        step, still = {"id": "3c", "in": "practice", "command": "file.document.close"}, rehearse.journal_state(world, "session-practice-1")
        looks = [{"kind": "seen", "copy": True}]
        for since, status in ((80, "ok"), (100, "failed")):
            self.assertEqual(rehearse.verify_place(side, "practice", "stays", "B6", step, rows, 0, since, still, (1, 1), {}, {}, table, looks, None)[0], status)
        (world / "files").mkdir()
        (world / "files" / "R01").write_text("R01", encoding="utf-8")
        side.opening, side.operands = 1, {"certificate": {"value": "R01"}, "inputs": {"value": {}}}  # and so does a command of the research session
        about = {"from": "host", "launch": 1, "opening": 1, "id": 4}
        step = {"id": "3a", "in": "research", "command": "research.check.run", "arguments": {name: {"operand": name} for name in side.operands}}
        rows = [{"body": about | {"kind": "rbegin", "at": 90, "row": sha("research.check.run")}},
                {"body": about | {"kind": "rfile", "at": 105, "state": sha("R01")}},
                {"body": about | {"kind": "rend", "at": 110, "fate": "completed", "order": 1, "last": sha("run")}}]
        for since, held in ((80, ("ok", "the research session completed research.check.run")), (100, ("failed", "the research session began no research.check.run"))):
            self.assertEqual(rehearse.verify_place(side, "research", "stays", "B9", step, rows, 0, since, still, (1, 1), {}, {}, table, [], None), held)
        # What the step expects is asked of a research command too.
        for wanted, fate, held in (("refused", "completed", ("failed", "research.check.run ended as completed")), ("done", "refused", ("failed", "research.check.run ended as refused")),
                                   ("refused", "refused", ("ok", "the research session told research.check.run as refused")),
                                   ("cancelled", "cancelled", ("ok", "the research session told research.check.run as cancelled"))):
            rows[-1]["body"]["fate"] = fate
            asked = step | {"expect": {"outcome": wanted}}
            self.assertEqual(rehearse.verify_place(side, "research", "stays", "B9", asked, rows, 0, 80, still, (1, 1), {}, {}, table, [], None), held)

    def test_what_goes_on_beside_the_window_is_waited_for(self) -> None:
        copy = 1 << 32 | 1

        def works(*bodies) -> bool:
            return beside.at_work([{"body": {"from": "host", "launch": 1} | body} for body in bodies])
        begun, ended = {"kind": "rbegin", "opening": 1, "id": 4}, {"kind": "rend", "opening": 1, "id": 4}
        job = {"kind": "begin", "work": "job", "id": 1}
        for going, over in (
                ([begun], ended), ([begun, ended | {"id": 3}], ended), ([begun, ended | {"opening": 2}], {"kind": "rclose", "opening": 1}),
                ([{"kind": "copy", "id": copy}], {"kind": "opening", "launch": copy}), ([{"kind": "closing", "launch": copy}], {"kind": "stop", "launch": copy}),
                ([job | {"launch": copy}, job | {"kind": "end"}], job | {"kind": "end", "launch": copy})):  # the same number in another process
            self.assertEqual((works(*going), works(*going, over)), (True, False), going)
            told = [{"body": {"from": "host", "launch": 1, "at": at} | body} for at, body in enumerate([*going, over, {"kind": "end", "work": "dispatch"}], 1)]
            self.assertEqual(beside.last_end(told), len(going) + 1, over)  # the picture has to be younger than this
        self.assertEqual(beside.last_end([{"body": {"from": "host", "launch": 1, "at": 5} | begun}]), 0)

    def _m9(self, fault: str = "") -> dict:
        out = self.root / f"out_m9_{fault or 'whole'}".replace(" ", "_")
        report = self._run_rehearse(["M9"], out, win_factory=lambda w, c: ResearchWindow(w, c, build=self.build_id, fault=fault))
        return report["tasks"][0]

    def test_a_research_session_is_played_and_held_against_its_own_rows(self) -> None:
        import rehearse
        task = self._m9()
        self.assertEqual((task["status"], task["record"], task["playable"]), ("played", "kept", True), task["steps"])
        found = {step["id"]: (step["status"], step["why"]) for step in task["steps"]}
        self.assertEqual({name: why for name, (status, why) in found.items() if status != "ok"},
                         {name: rehearse.load_table()["uncompared"][f"B9.{name}"] for name in ("1a", "3b")})
        self.assertEqual(found["3a"][1], "the research session completed research.check.run")
        self.assertEqual(found["5"][1], "the research session closed, and the solve stands as it was left")

    def test_never_a_step_of_the_research_that_its_own_rows_do_not_bear_out(self) -> None:
        """What did not begin, did not end, ended otherwise, is about another run or stands on no screen: each is a failed step."""
        for fault, step, why in (
                ("no session", "1b", "told of 0 new research sessions"), ("not opened", "1b", "research.open ended as failed"),
                ("nothing imported", "2a", "found nothing"), ("one file only", "2a", "did not read the files that the step names"), ("not ready", "2b", "found nothing"), ("no check", "3a", "began no research.check.run"),
                ("no end", "3a", "told no end"), ("stopped", "3a", "ended as cancelled"), ("it fails", "3a", "did not end in a pass"),
                ("another file", "3a", "did not read the files that the step names"), ("no input", "3a", "did not read the files that the step names"),
                ("solve moved", "3a", "did not stay as it was left"), ("at once", "3b", "no picture was taken while the check ran"),
                ("report of another run", "4a", "is about another run"), ("not shown", "4a", "did not show the report"),
                ("another report shown", "4a", "did not show the report"), ("of an earlier state", "4a", "did not show the report"), ("closed early", "4a", "the research session has closed"),
                ("another answer", "4b", "did not end in the same answer"), ("another run", "4b", "is about another run"),
                ("still open", "5", "was not closed"), ("solve moved at the end", "5", "did not stay as it was left")):
            with self.subTest(fault):
                task = self._m9(fault)
                self.assertEqual((task["status"], task["playable"]), (f"stopped at step {step}", False), task["steps"])
                failed = next(one for one in task["steps"] if one["status"] == "failed")
                self.assertEqual(failed["id"], step)
                self.assertIn(why, failed["why"])

    def test_the_solve_stays_as_it_was_but_for_its_layout(self) -> None:
        """Its layout is written a moment after it changed, which may be in the next step. Anything else in its journal is a change."""
        world, step = self.root / "stood_world", {"id": "1b"}
        journal = world / "session" / "journal"
        journal.parent.mkdir(parents=True)
        opened = [{"body": {"from": "host", "launch": 1, "opening": 1} | body} for body in (
            {"kind": "ropen"}, {"kind": "rbegin", "id": 1, "row": sha("research.open")}, {"kind": "rend", "id": 1, "fate": "completed"})]
        for kind, post, stands in (("workspace", "0", True), ("protection", "0", False), ("record", "0", False), ("commit", "1", False),
                                   ("workspace", "1", False)):
            journal.write_bytes(fakes.frame(record="command_session", session="s", start="0"))
            side = beside.Beside(world)
            side.before(beside.OPENS)
            journal.write_bytes(journal.read_bytes() + fakes.frame(record="command_action", transaction={"kind": kind, "post": post}))
            with self.subTest((kind, post)):
                if stands:
                    self.assertIn("opened beside the solve", side.after("research", "opens", step, opened, 0, 0, []))
                else:
                    with self.assertRaisesRegex(beside.Wrong, "did not stay as it was left"):
                        side.after("research", "opens", step, opened, 0, 0, [])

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
                held = beside.places(script["steps"])[step["id"]][1] in (beside.OPENS, beside.BACK)  # by the record of the place itself
                if not step.get("command") and not held and step.get("act") not in (rehearse.START_ACT, rehearse.RESTART_ACT) and sid not in table["missing"]:
                    self.assertIn(sid, table["uncompared"])

    def _decisions(self, out: Path) -> tuple[list[tuple[int, int]], list[dict], list[dict]]:
        """What each decision had for certain and what was handed over before it, the pictures of the requests, and the pins."""
        rows = [json.loads(line) for line in (out / "M1/unit/evidence/log-1.jsonl").read_text(encoding="utf-8").splitlines()]
        choices = next((out / "M1").rglob("choices.jsonl")).read_text(encoding="utf-8").splitlines()[1:]
        bodies = [json.loads(line)["body"] for line in choices]
        return [(b["delivery"], b["handed"]) for b in bodies if b["kind"] == "decision"], [r for r in rows if r["kind"] == "asked"], \
            [r["pins"] for r in rows if r["kind"] == "began"]

    def test_the_script_confirms_each_picture_that_it_got(self) -> None:
        """At its next decision the rehearsal says which picture it holds, by the function of the model's channel, and the log names the
        channel, so that nobody takes the unit for a solver's."""
        out = self.root / "out_seen"
        with mock.patch.object(paid, "picture", side_effect=paid.picture) as read_back:
            self._run_rehearse(["M1"], out, win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id))
        had, asked, pins = self._decisions(out)
        self.assertGreater(len(had), 3)
        self.assertEqual([one for one in had if one[0] != one[1]], [])
        self.assertEqual((len(asked), read_back.call_count), (len(had), len(had)))
        self.assertEqual([one["channel"] for one in pins], ["script"])

    def test_never_a_picture_confirmed_that_the_script_did_not_get(self) -> None:
        """The third answer comes without its picture, and the fifth with another one: the decision after each has the one before."""
        out, serve, count = self.root / "out_unseen", driver.Unit.serve, iter(range(1, 99))

        def lossy(unit, name):
            said, refused = serve(unit, name)
            number = next(count)
            if number == 3:
                said = [one for one in said if isinstance(one, str)]
            if number == 5:
                said = [b"another picture" if isinstance(one, bytes) else one for one in said]
            return said, refused
        with mock.patch.object(driver.Unit, "serve", lossy):
            self._run_rehearse(["M1"], out, win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id))
        had = self._decisions(out)[0]
        self.assertEqual([one[1] - one[0] for one in had[:7]], [0, 0, 0, 1, 0, 1, 0], had)

    def test_the_judges_verdict_goes_into_the_report(self) -> None:
        import judge_runs
        out = self.root / "out_judged"
        self._run_rehearse(["M1"], out, win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id))
        before, calls = (out / "report.md").read_text(encoding="utf-8"), []
        held = {p: p.read_bytes() for p in (out / "M1").rglob("*") if p.is_file()}

        def judged(answer: dict | None, code: int) -> str:
            def run(command, **_):
                calls.append(command)
                if answer is not None:
                    Path(command[command.index("--out") + 1]).write_text(json.dumps(answer), encoding="utf-8")
                return subprocess.CompletedProcess(command, code, "", "usage")
            with mock.patch.object(judge_runs.subprocess, "run", run), contextlib.redirect_stdout(io.StringIO()):
                status = judge_runs.main([str(out), "--judge", "judge.exe"])
            text = (out / "report.md").read_text(encoding="utf-8")
            line = [one for one in text.splitlines() if one.startswith("- judge")]
            self.assertEqual(len(line), 1, "one line for each unit, also after another judging")
            self.assertEqual("".join(one for one in text.splitlines(keepends=True) if one != line[0] + "\n"), before)
            self.assertEqual(status, 0 if answer and answer["verdict"] == "Passed" else 1)
            return line[0]
        whole = {"channel": "script", "end": "finish", "lines": [], "missing": [], "reasons": [], "task": "M1", "verdict": "Passed"}
        self.assertEqual(judged(whole, 0), "- judge: Passed (channel script)")
        first = next(one for one in check.load(K2 / "tasks.json")["tasks"] if one["id"] == "M1")["passed"][1]
        self.assertEqual(judged(whole | {"verdict": "Failed", "lines": ["Passed", "Failed", "Failed"], "reasons": ["why"]}, 2),
                         f'- judge: Failed (channel script) - line 2, "{first}": why')
        self.assertEqual(judged(whole | {"verdict": "Unprovable", "missing": ["no look row", "more"]}, 4),
                         "- judge: Unprovable (channel script) - no look row; more")
        self.assertEqual(judged(whole | {"verdict": "Unprovable", "channel": None, "missing": ["missing start facts"]}, 4),
                         "- judge: Unprovable (channel not known) - missing start facts")
        self.assertEqual(judged(None, 64), "- judge: no verdict - the judge ended with 64")
        command = calls[0]
        self.assertEqual(command[:3], ["judge.exe", "unit", str(out.resolve() / "M1/unit")])
        self.assertEqual(command[command.index("--start") + 1], str(self.start.resolve() / "M1.json"))
        self.assertEqual({p: p.read_bytes() for p in (out / "M1").rglob("*") if p.is_file()}, held, "the played unit was changed")
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(judge_runs.main([str(self.root / "nothing"), "--judge", "judge.exe"]), 2)
            # A walk from M1's start is not the task M1, and its heading says so.
            walk = before.replace("## M1 (", "## C5 (")
            (out / "report.md").write_text(walk, encoding="utf-8", newline="\n")
            self.assertEqual(judge_runs.main([str(out), "--judge", "judge.exe"]), 2)
        self.assertEqual((out / "report.md").read_text(encoding="utf-8"), walk)

    def test_the_last_words_of_a_play_are_read_against_the_judges_facts(self) -> None:
        """M9's verdict is known before. M5 is judged once for the place and the layer at the end, and then with the statement."""
        import judge_runs
        whole = {"channel": "script", "end": "finish", "lines": [], "missing": [], "reasons": [], "verdict": "Passed"}

        def pictures(unit, **_):  # the fake window writes no record that its pictures could be held against
            seen = [row for row in judge_runs.handoff.record.read(unit / "evidence")[0] if row["kind"] == "seen"]
            return [dict.fromkeys(("frame", "image", "launch", "look", "reason"))] * len(seen)
        said, place = [], "@O33.C18.c"
        for task, facts_, rounds in (("M9", {}, 1), ("M5", {"in_layer": True, "name": place, "place": 7415}, 2),
                                     ("M5", {"in_layer": False, "name": "@O33.C3.b", "place": 7416}, 2), ("M5", {}, 1)):
            out, had = self.root / f"out_said_{len(said)}", []
            self._run_rehearse([task], out, win_factory=lambda w, c: ScriptHostWindow(w, c, build=self.build_id))

            def run(command, **_):
                read = json.loads(Path(command[command.index("--handoff") + 1]).read_text(encoding="utf-8"))
                had.append([(one["item"], one["verdict"]) for one in read.get("statement") or []])
                Path(command[command.index("--out") + 1]).write_text(json.dumps(whole | {"task": task, "facts": facts_}), encoding="utf-8")
                return subprocess.CompletedProcess(command, 0, "", "")
            with mock.patch.object(judge_runs.subprocess, "run", run), mock.patch.object(judge_runs.handoff.pictures, "match_unit", pictures), \
                    contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(judge_runs.main([str(out), "--judge", "judge.exe"]), 0)
            self.assertEqual(len(had), rounds)
            said.append(had[-1])
        self.assertEqual(said, [[("verdict", "said")], [("place 7415", "said"), ("in the layer: yes", "said")],
                                [("place 7416", "said otherwise"), ("in the layer: no", "said otherwise")], []])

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
