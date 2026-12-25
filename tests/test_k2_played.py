"""Tests of the judge of K2's played short tasks (played.py, played_tasks.py).

`Game` is an honest recorder: it plays a unit and writes what the six writers would write. It keeps its own two histories, so
that the judge's are checked against another hand. Each unit M1 to M11 has one whole valid play. `wrong` changes one thing in
it, for the twin of a condition; the counterexamples of the findings K2-01 to K2-18 change the finished records.
Standard library only.
"""
from __future__ import annotations

import copy
import hashlib
import io
import json
import re
import struct
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from typing import Any, Callable

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "renderer" / "shell" / "k2_reference"
sys.path.insert(0, str(FOLDER))

import played  # noqa: E402
import played_tasks  # noqa: E402

IDENTITY = {"build": "build-1", "model": "600-cell-full/1", "kernel": "c600-kernel/1", "policy": "net/1", "menu": "I_a/1",
            "overlay": "ov-5/1", "display": "2560x1440@120", "gpu": "adapter-a", "sample_mode": False}
FILES = {"J": "journal.json", "R": "host.json", "V": "screen.json", "I": "input.json", "O": "driver.json", "C": "checker.json",
         "F": "feel.json"}
PASSED = "passed"


def h(name: str) -> str:
    return hashlib.sha256(name.encode()).hexdigest()


def literal(letters: tuple[int, ...]) -> str:
    return hashlib.sha256(b"".join(struct.pack("<i", letter) for letter in letters)).hexdigest()


class Session:
    def __init__(self, name: str, genesis: str, locks: tuple[int, ...] = ()) -> None:
        self.name, self.state, self.locks, self.epoch = name, h(genesis), list(locks), 1
        self.actions: list[dict[str, Any]] = []
        self.done: dict[str, list[dict[str, Any]]] = {"move": [], "layout": []}
        self.undone: dict[str, list[dict[str, Any]]] = {"move": [], "layout": []}
        self.poses = False
        self.layout, self.preferences, self.documents = h("layout"), h("preferences"), {}

    def snap(self) -> dict[str, Any]:
        def place(name: str) -> dict[str, Any]:
            done, undone = self.done[name], self.undone[name]
            return {"cursor": len(done), "length": len(done) + len(undone), "undo": done[-1]["order"] if done else None,
                    "redo": undone[-1]["order"] if undone else None}
        return {"digest": self.state, "locks": list(self.locks), "move_history": place("move"), "layout_history": place("layout")}

    def full(self) -> dict[str, Any]:
        return self.snap() | {"layout": self.layout, "documents": dict(self.documents), "preferences": self.preferences}


class Game:
    """One played unit. The clock runs in nanoseconds, one millisecond at each record."""

    def __init__(self, unit: str, genesis: str, locks: tuple[int, ...] = (), **fixture: Any) -> None:
        self.unit, self.fixture, self.clock = unit, fixture, 0
        self.lists: dict[str, dict[str, list[dict[str, Any]]]] = {
            writer: {name: [] for name, schema in played.SECTIONS[writer].items() if isinstance(schema, played.Rows)}
            for writer in played.WRITERS}
        self.single: dict[str, dict[str, Any]] = {"O": {}}
        self.launches = self.revision = self.frame = self.made = 0
        self.camera, self.density = [1, 0, 0, 0], 2
        self.sessions: dict[str, Session] = {}
        self.open: dict[str, Session] = {}
        self.here = self.main = self.session("solve", genesis, locks=locks)

    # Records.

    def add(self, writer: str, section: str, **row: Any) -> dict[str, Any]:
        rows = self.lists[writer][section]
        self.clock += 1_000_000
        rows.append({"seq": len(rows) + 1, **({"at": self.clock} if writer in played.TIMED else {}), **row})
        return rows[-1]

    def session(self, name: str, genesis: str, profile: str = "solving", parent: str | None = None,
                locks: tuple[int, ...] = ()) -> Session:
        session = self.sessions[name] = Session(name, genesis, locks)
        self.add("J", "sessions", session=name, profile=profile, parent=parent, genesis=h(genesis))
        session.genesis = h(genesis)
        return session

    def where(self) -> dict[str, Any]:
        return {"launch": self.launches, "session": self.here.name, "epoch": self.here.epoch}

    def entry(self, row: str, kind: str, post: str | None = None, *, history: str | None = "move", records: tuple[str, ...] = (),
              letters: tuple[int, ...] | None = None, rotations: tuple[tuple[int, int], ...] = (), partial: int | None = None,
              locks: tuple[int, ...] | None = None, command: str | None = None) -> dict[str, Any]:
        """One journal action, with what it does to both histories."""
        s, target = self.here, None
        action = {"session": s.name, "order": len(s.actions) + 1, "epoch": s.epoch, "row": row, "kind": kind,
                  "records": list(records), "pre": s.state, "partial": partial, "literal": literal(letters) if letters else None,
                  "rotations": [{"cap": cap, "item": item} for cap, item in rotations]}
        if kind in ("undo", "redo"):
            source, goal = (s.done, s.undone) if kind == "undo" else (s.undone, s.done)
            step = source[history].pop()
            goal[history].append(step)
            target = step["order"]
            if step["pre"] != step["post"] or step["kind"] in ("crossing", "exit"):
                s.state, s.poses = (step["pre"], step["poses"][0]) if kind == "undo" else (step["post"], step["poses"][1])
        else:
            for name in ("move", "layout"):
                if records and name != history:
                    s.done[name], s.undone[name] = cut(s.done[name], records), cut(s.undone[name], records)
            if history:
                s.done[history].append(action)
                s.undone[history].clear()
            s.state = h(post) if post else s.state
        before = s.poses
        s.poses = {"crossing": True, "exit": False}.get(kind, s.poses)
        s.locks = sorted(locks) if locks is not None else s.locks
        self.made += 1
        action |= {"target": target, "post": s.state, "orbits": list(s.locks), "command": command or f"c{self.made}",
                   "poses": (before, s.poses)}
        s.actions.append(action)
        self.add("J", "actions", **{key: value for key, value in action.items() if key != "poses"})
        return action

    # The program and the solver.

    def launch(self, clean: bool = True, receipt: int | None = None) -> None:
        if not self.launches:
            self.single["O"]["preflight"] = {"at": self.clock, **IDENTITY}
        self.launches, self.clean, self.revision = self.launches + 1, clean, 0
        self.add("R", "launches", launch=self.launches, **IDENTITY)
        self.enter(self.main)

    def enter(self, session: Session, receipt: int | None = None) -> None:
        """Opens a session, which gives it a new epoch, and shows it."""
        self.here = self.open[session.name] = session
        session.epoch += 1
        self.add("R", "openings", **self.where(), receipt=receipt, entries=len(session.actions), snapshot=session.full())
        self.adopt(None)

    def leave(self, session: Session) -> None:
        self.here = self.open.pop(session.name)
        self.add("R", "closings", **self.where(), snapshot=session.full())

    def quit(self) -> None:
        for session in list(self.open.values()):
            self.leave(session)
        self.add("O", "process_exits", launch=self.launches, clean=self.clean)
        self.here = self.main

    def press(self, row: str | None, value: Any = None, confirm: bool | None = None) -> int:
        deliveries = self.lists["O"]["deliveries"]
        self.add("O", "decisions", delivery=len(deliveries) or None, inputs=[len(self.lists["I"]["events"]) + 1])
        return self.add("I", "events", launch=self.launches, session=self.here.name, row=row, value=value, confirm=confirm)["seq"]

    def send(self, row: str, outcome: str = "no_effect", *entries: dict[str, Any], value: Any = None, role: str | None = None,
             listed: int | None = None, named: Any = None, confirm: bool | None = None, code: str | None = None,
             preview: dict[str, Any] | None = None, checked: str | None = None, press: bool = True,
             between: Callable[[int], Any] | None = None) -> dict[str, Any]:
        """One command of the solver: its decision, its input, its journal entries and its receipt."""
        event = self.press(row, value, confirm) if press else None
        number = len(self.lists["R"]["receipts"]) + 1
        if between:
            between(number)
        self.made += 1
        command, before = f"g{self.made}", self.here.snap()
        many = len(entries) > 1
        made = [self.entry(row, command=f"{command}#{n}/{len(entries)}" if many else command, **entry)
                for n, entry in enumerate(entries, 1)]
        choice = value if named is None else named
        receipt = self.add(
            "R", "receipts", **self.where(), command=command, row=row, outcome=outcome, code=code, input=event,
            entries=[action["order"] for action in made],
            preview=preview and {"preview": preview["preview"], "generation": preview["generation"]},
            choice=None if choice is None else {"value": choice, "role": role, "list": listed}, checked=checked, before=before,
            after=self.here.snap())
        if before["digest"] != receipt["after"]["digest"]:
            self.adopt(receipt["seq"])
        return receipt

    def do(self, row: str, kind: str, post: str | None = None, *, value: Any = None, role: str | None = None,
           listed: int | None = None, named: Any = None, confirm: bool | None = None, preview: dict[str, Any] | None = None,
           checked: str | None = None, press: bool = True, between: Callable[[int], Any] | None = None,
           **entry: Any) -> dict[str, Any]:
        """A command that makes one journal entry; answers that action."""
        self.send(row, "committed", {"kind": kind, "post": post, **entry}, value=value, role=role, listed=listed, named=named,
                  confirm=confirm, preview=preview, checked=checked, press=press, between=between)
        return self.here.actions[-1]

    def undo(self, history: str = "move") -> dict[str, Any]:
        return self.do("session.undo" if history == "move" else "layout.undo", "undo", history=history)

    def redo(self, history: str = "move") -> dict[str, Any]:
        return self.do("session.redo" if history == "move" else "layout.redo", "redo", history=history)

    # The host's previews and the display.

    def word(self, letters: tuple[int, ...], effect: str | None = None) -> dict[str, Any]:
        name = literal(letters)
        found = [row for row in self.lists["C"]["words"] if row["literal"] == name]
        return found[0] if found else self.add("C", "words", literal=name, turns=len(letters),
                                               effect=h(effect or f"effect {letters}"))

    def preview(self, letters: tuple[int, ...], *, show: bool = True, omitted: int = 0, macro: tuple[str, int] | None = None,
                setup: tuple[int, int] | None = None, run: str | None = None) -> dict[str, Any]:
        self.send("operation.preview")
        word, number = self.word(letters), len(self.lists["R"]["previews"]) + 1
        made = self.add("R", "previews", **self.where(), preview=number, generation=1, base=self.here.state,
                        literal=word["literal"], effect=word["effect"], replaced_at=None,
                        macro=macro and {"macro": macro[0], "version": macro[1]},
                        setup=setup and {"list": setup[0], "row": setup[1]}, run=run)
        if show:
            self.show(preview={key: made[key] for key in ("preview", "generation", "base", "literal",
                                                          "effect")} | {"omitted": omitted})
        return made

    def adopt(self, receipt: int | None) -> None:
        self.revision += 1
        self.here.revision = self.revision
        self.add("R", "adoptions", **self.where(), receipt=receipt, engine_revision=self.revision, state_digest=self.here.state)
        self.show()

    def view(self, name: str, kind: str = "global", order: int | None = None, piece: tuple[int, int] | None = None,
             visible: bool = True) -> dict[str, Any]:
        state = self.here.state if order is None else self.here.actions[order - 1]["post"]
        return {"view": name, "kind": kind, "visible": visible, "order": order, "state_digest": state,
                "piece": piece and {"piece": piece[0], "place": piece[1]}}

    def show(self, surface: int = 1, frame: int | None = None, **content: Any) -> dict[str, Any]:
        """One frame: drawn, presented, seen by the recorder and given to the solver."""
        self.frame += 1
        key = {"launch": self.launches, "device_epoch": 1, "surface": surface, "surface_generation": 1,
               "frame": self.frame if frame is None else frame}
        self.add("R", "frames", **key, session=self.here.name, epoch=self.here.epoch, engine_revision=self.here.revision)
        self.add("R", "presented", **key)
        blank = dict.fromkeys(("preview", "filter", "repairs", "repair_delta", "report", "refusal", "help"))
        screen = self.add("V", "presentations", **key, **{
            "visible": True, "clipped": False, "occluded": False, "camera": list(self.camera), **blank, "research_leaks": 0,
            "views": [self.view("global"), self.view("local", "local")], "density": self.density, **content})
        self.add("O", "deliveries", presentations=[screen["seq"]])
        return screen

    def finish(self, **claims: Any) -> None:
        self.clock += 1_000_000
        self.single["O"]["finish"] = {"at": self.clock, "delivery": len(self.lists["O"]["deliveries"]), "claims": claims}

    def spec(self) -> dict[str, Any]:
        """The records as the writers hand them in, with the checker's replay."""
        for session in self.sessions.values():
            opened = next(row for row in self.lists["R"]["openings"] if row["session"] == session.name)
            self.add("C", "prepared", session=session.name, count=opened["entries"])
            self.add("C", "replay", session=session.name, genesis=session.genesis, head=session.state, actions=[
                {"order": a["order"], "domain": "poses" if a["poses"][1] else "labels", "literal": a["literal"], "pre": a["pre"],
                 "post": a["post"]} for a in session.actions])
        first = next(row for row in self.lists["R"]["openings"] if row["session"] == "solve")
        start = {"start_digest": first["snapshot"]["digest"], "prepared": first["entries"], "locks": first["snapshot"]["locks"]}
        return json.loads(json.dumps({  # No two writers share a list.
            "manifest": {"format": played.EVIDENCE_FORMAT, "unit": self.unit, "attempt": "run1/1", "session": "solve",
                         "extra_sessions": [name for name in self.sessions if name != "solve"], "expected": IDENTITY,
                         "fixture": start | self.fixture},
            "writers": {writer: self.lists[writer] | self.single.get(writer, {}) for writer in played.WRITERS} | {"F": feel()},
            "counts": {}}))


def cut(stack: list[dict[str, Any]], names: tuple[str, ...]) -> list[dict[str, Any]]:
    gone, kept = set(names), []
    for action in stack[::-1]:
        if gone.isdisjoint(action["records"]):
            kept.insert(0, action)
        else:
            gone.update(action["records"])
    return kept


def feel() -> dict[str, Any]:
    note = {"expected": "a turn", "happened": "a turn", "felt": "light", "next": "undo it"}
    idea = {"moment": "entry", "evidence": "picture 1", "feeling": "lost", "cause": "no name", "change": "name it",
            "helped_if": "the first turn comes sooner"}
    return {"measures": [{"measure": name, "first": 5, "second": 3, "fifth": None} for name in played.FEEL_MEASURES],
            "notes": [{"moment": moment, **note} for moment in ("entry", "task", "end")],
            "keep": ["the undo key"], "suggestions": [idea], "second_reader": []}


def seal(root: Path, spec: dict[str, Any], written: dict[str, bytes] | None = None) -> str:
    """Writes the folder as the driver seals it, and answers the digest that the driver prints. `written` is what the folder
    holds already."""
    written = {} if written is None else written
    manifest, files = spec["manifest"], {}
    for writer, sections in spec["writers"].items():
        doc = {"format": played.WRITER_FORMAT, "writer": writer, "unit": manifest["unit"], "attempt": manifest["attempt"],
               "session": manifest["session"], **sections}
        if writer != "F":
            doc["counts"] = {name: len(rows) for name, rows in sections.items() if isinstance(rows, list)} \
                | spec["counts"].get(writer, {})
        raw = json.dumps(doc).encode()
        if written.get(writer) != raw:
            (root / FILES[writer]).write_bytes(raw)
            written[writer] = raw
        files[writer] = {"file": FILES[writer], "sha256": hashlib.sha256(raw).hexdigest()}
    raw = json.dumps({**manifest, "files": files}).encode()
    (root / "manifest.json").write_bytes(raw)
    return hashlib.sha256(raw).hexdigest()


def score(spec: dict[str, Any]) -> dict[str, Any]:
    with tempfile.TemporaryDirectory() as folder:
        return played.score_unit(folder, seal(Path(folder), spec))


def failing(result: dict[str, Any]) -> dict[str, str]:
    return {row["id"]: f"{row['status']}: {row['reason']}" for row in result["rows"] if row["status"] != "holds"}


# --- One whole valid play of each unit ---


def play_m1(wrong: str = "") -> Game:
    g = Game("M1", "d0")
    g.launch()
    g.send("session.undo", "refused", code="KN5:input.nothing_to_undo")
    letters = (2, 3) if wrong == "two turns" else (2,)
    g.do("operation.phase.append_twist", "workspace", records=("draft/core",), value=2)
    if wrong == "no preview":
        g.do("twist.apply", "commit", "d1", letters=letters, value=2)
    else:
        preview = g.preview(letters, omitted=int(wrong == "effect left out"))
        g.do("operation.execute", "commit", "d1", letters=letters, preview=preview)
    g.undo()
    if wrong != "no redo":
        g.redo()
    if wrong == "camera makes an entry":
        g.do("camera.rotate", "workspace", history=None, records=("camera/global",))
    else:
        g.send("camera.rotate")
    g.camera = [0, 1, 0, 0]
    g.show()
    g.send("view.reset")
    if wrong != "camera not back":
        g.camera = [1, 0, 0, 0]
        g.show()
    g.quit()
    return g


def play_m2(wrong: str = "") -> Game:
    g = Game("M2", "S")
    g.main.documents = {"notes": h("unsaved")}
    g.launch(clean=wrong != "a crash")
    a = g.do("twist.apply", "commit", "a", letters=(2,), value=2)
    g.do("density.preset.set", "workspace", history="layout", records=("layout/density",))
    if wrong == "two layout steps":
        g.do("density.preset.set", "workspace", history="layout", records=("layout/density",))
    b = g.do("twist.apply", "commit", "ab", letters=(3,), value=3)
    g.send("view.open")
    source = b if wrong == "a view of b" else a
    g.show(views=[g.view("global"), g.view("past", order=source["order"])])
    g.send("twist.apply", "refused", value=2, code="KN5:input.commits_paused")
    g.undo()
    if wrong != "layout stays":
        g.undo("layout")
    g.quit()
    if wrong == "text lost":
        g.main.documents = {}
    g.launch()
    if wrong not in ("layout stays", "no layout redo"):
        g.redo("layout")
    g.redo()
    g.undo()
    g.undo()
    g.quit()
    return g


X, Z, A, B, P = 11, 12, 101, 102, 7


def play_m3(wrong: str = "") -> Game:
    g = Game("M3", "solved", piece_x=X, piece_z=Z, place_a=A, place_b=B,
             target_digest=h("other" if wrong == "other head" else "solved"))
    core, path = (5, -8, 9), (4, 6)
    for name, letters in (("one", (3, 3)), ("two", core), ("three", (12,))):
        action = g.entry("macro.save", "workspace", records=(f"macro/{name}",))
        g.add("J", "macros", session="solve", order=action["order"], macro=f"macro/{name}", version=1, recording=None,
              letters=list(letters), literal=literal(letters))
    g.entry("protection.orbit.set", "protection", locks=(P,))
    g.entry("operation.execute", "commit", "prepared", letters=(1, 2, 3))
    g.launch()

    def target(value: int | None) -> None:
        receipt = g.do("target.current.set", "workspace", records=("roles/target",),
                       value=value) and len(g.lists["R"]["receipts"])
        g.add("R", "targets", session="solve", target=value, receipt=receipt)

    g.send("target.current.set", "refused", code="KN5:input.argument_form")
    g.do("orbit.switch", "workspace", records=("roles/orbit",), value=33)
    g.do("buffer.assign", "workspace", records=("roles/a",), value=A, role="A")
    if wrong != "buffer B missing":
        g.do("buffer.assign", "workspace", records=("roles/b",), value=B, role="B")
    target(X)
    g.send("setup.search")
    g.add("R", "setup_lists", session="solve", list=1, base=g.here.state, target=X,
          rows=[{"row": 1, "path": [2]}, {"row": 2, "path": list(path)}])
    g.show()
    if wrong == "lock released":
        g.do("protection.orbit.unlock", "protection", locks=(), value=P)
        g.do("protection.orbit.set", "protection", locks=(P,), value=P)
    g.do("macro.add", "workspace", records=("draft/core",), value="macro/two", role="Core")
    g.do("setup.row.use", "workspace", records=("draft/prepare", "draft/cleanup"), value=1 if wrong == "another row" else 2,
         listed=1)
    word = (-6, -4, *core, 4, 6)
    if wrong == "reversed":
        word = (4, 6, *core, -6, -4)
    preview = g.preview(word, macro=("macro/two", 1), setup=(1, 2))
    g.do("operation.execute", "commit", "solved", letters=word, preview=preview)
    if wrong == "next target":
        g.add("R", "targets", session="solve", target=13, receipt=None)
    g.quit()
    g.launch()
    g.quit()
    for piece, home in ((X, 201), (Z, 202)):
        g.add("C", "homes", piece=piece, place=home)
        for state in ("prepared", "solved"):
            g.add("C", "places", state_digest=h(state), piece=piece, place=B if (piece, state) == (X, "prepared") else home)
    g.add("C", "locked_labels", state_digest=h("prepared"), labels=h("labels"))
    g.add("C", "locked_labels", state_digest=h("solved"), labels=h("others" if wrong == "locked orbit moved" else "labels"))
    return g


def play_m4(wrong: str = "") -> Game:
    g = Game("M4", "s0")
    g.launch()
    letters = (2, 2, 5) if wrong == "one letter" else (2, 3, 5)
    letters = (2, 2) if wrong == "one letter" else letters

    def recorded(event: str, letter: int | None = None) -> None:
        g.add("R", "recordings", session="solve", recording="first", event=event, letter=letter,
              receipt=len(g.lists["R"]["receipts"]))

    g.send("macro.save", "refused", code="KN5:input.argument_form")
    g.send("recording.start")
    recorded("start")
    for n, letter in enumerate(letters, 1):
        g.do("twist.apply", "commit", f"s{n}", letters=(letter,), value=letter)
        if (wrong, n) != ("a turn left out", 2):
            recorded("turn", letter)
    g.send("recording.stop")
    recorded("stop")
    g.word(letters)
    g.do("recording.convert", "workspace", records=("draft/core",))
    g.preview(letters)
    g.send("operation.preview.cancel")
    saved = g.do("macro.save", "workspace", "moved" if wrong == "saving moves" else None, records=("macro/mine",), confirm=True)
    kept = (2, 3) if wrong == "other letters" else letters
    g.add("J", "macros", session="solve", order=saved["order"], macro="macro/mine", version=1, recording="first",
          letters=list(kept), literal=literal(kept))
    g.quit()
    g.launch()
    if wrong != "not loaded":
        g.do("macro.add", "workspace", records=("draft/core",), value="macro/mine", role="Core")
    preview = g.preview(letters, macro=None if wrong == "typed again" else ("macro/mine", 1))
    g.do("operation.execute", "commit", "s9", letters=letters, preview=preview)
    g.quit()
    return g


Q, CELL, LAYER = 21, 1, 2


def play_m5(wrong: str = "") -> Game:
    g = Game("M5", "S", piece_q=Q, cell=CELL, layer=LAYER)
    g.entry("twist.apply", "commit", "q0", letters=(9,))
    after = 40 if wrong == "Q stays" else 90
    layers = {"q0": [40, 41, 42], "q1": [40, 41, 42]}
    for state, place in (("q0", 40), ("q1", after)):
        g.add("C", "places", state_digest=h(state), piece=Q, place=place)
        g.add("C", "layers", state_digest=h(state), cell=CELL, layer=LAYER, members=layers[state])

    def rule(row: str, record: str) -> None:
        action = g.do(row, "workspace", records=(record,))
        g.add("J", "filters", session="solve", order=action["order"], digest=h("near"),
              layer={"cell": CELL, "layer": LAYER})

    def counted(state: str, count: int = 3) -> None:
        g.send("filter.preview")
        g.show(filter={"digest": h("near"), "state_digest": h(state), "members": layers[state], "count": count})

    g.launch()
    g.show(views=[g.view("global", piece=(Q, 40))])
    if wrong != "only global":
        g.show(views=[g.view("local", "local", piece=(Q, 40))])
    rule("structure.layer", "filter/draft")
    counted("q0", 4 if wrong == "wrong count" else 3)
    if wrong == "write without entry":
        g.send("filter.save")
    rule("filter.save", "filter/near")
    if wrong == "two entries":
        g.send("filter.apply", "committed", {"kind": "workspace", "records": ("filter/live",)},
               {"kind": "workspace", "records": ("filter/live",)})
    g.do("twist.apply", "commit", "q1", letters=(7,), value=7)
    g.send("filter.apply", "refused", code="KN5:stale.filter_preview")
    rule("filter.load", "filter/draft")
    if wrong != "old count kept":
        counted("q1")
    rule("filter.apply", "filter/live")
    if wrong != "never shown":
        g.show(views=[g.view("global", piece=(Q, after))])
    g.finish(place=after, in_layer=wrong == "wrong finish" or after == 40)
    g.quit()
    return g


SOURCE = 'edition "6cs-1";\nmodule mine requires [];\n'


def play_m6(wrong: str = "") -> Game:
    g = Game("M6", "S", practice_prepared=4)
    for n, letter in enumerate((1, 2, 5), 1):
        g.entry("twist.apply", "commit", f"o{n}", letters=(letter,))
    g.launch()
    if wrong == "a turn in the solve":
        g.do("twist.apply", "commit", "elsewhere", letters=(9,), value=9, preview=g.preview((9,)))
        g.undo()
    copy_ = g.session("practice", "S", parent="solve")
    g.here = copy_
    g.entry("session.practice", "record")
    for n, letter in enumerate((1, 2, 5), 1):
        g.entry("twist.apply", "commit", f"o{n}", letters=(letter,))
    g.here = g.main
    if wrong == "opened by itself":
        g.leave(g.main)
        g.enter(copy_)
    else:
        opened = g.send("session.practice", "committed", confirm=True)
        g.leave(g.main)
        g.enter(copy_, opened["seq"])

    def document(name: str, event: str, text: str) -> None:
        g.add("R", "documents", session="practice", document=name, event=event, digest=h(text))

    def typed(name: str, position: int, removed: int, text: str) -> None:
        g.add("I", "edits", input=g.press(None), session="practice", document=name, position=position, removed=removed, text=text)

    document("mine", "open" if wrong == "from a file" else "new", "")
    typed("mine", 0, 0, SOURCE.replace("mine", "mime"))
    typed("mine", SOURCE.index("mine"), 4, "mine")
    if wrong == "notes edited":
        document("notes", "new", "")
        typed("notes", 0, 0, "think")
    source = h(SOURCE)
    g.send("file.document.compile")
    g.add("R", "compiles", session="practice", source=source, edition="6cs-1", passed=True, module=h("module"),
          entries=["tryword"])
    g.send("file.document.save_as")
    document("mine", "save", SOURCE)
    if wrong != "not opened again":
        g.send("file.document.close")
        document("mine", "close", SOURCE)
        g.send("file.document.open")
        document("mine again", "open", SOURCE)
    if wrong == "notes edited":
        typed("notes", 5, 0, " again")
    letters = (1, 3, 4) if wrong == "three turns" else (1, 3)
    g.add("R", "program_runs", session="practice", run="run 1", module=h("module"), entry="tryword",
          author="imported" if wrong == "imported" else "own", genuine=wrong != "sample run", letters=list(letters))
    preview = g.preview(letters, run="run 1")
    g.do("operation.execute", "commit", "o4", letters=letters, preview=preview)
    back = g.send("session.practice", "committed", confirm=True)
    g.leave(copy_)
    g.enter(g.main, back["seq"])
    g.quit()
    return g


def play_m7(wrong: str = "") -> Game:
    g = Game("M7", "d0")
    g.launch()
    g.do("jumble.on", "crossing", "j0")
    g.do("jumble.twist.menu", "jumble_move", "j1", value=17)
    code = "KN5:stale.revision_changed" if wrong == "another reason" else "KN5:input.jumble_off_pieces_off_lattice"
    refused = g.send("jumble.off", "refused", code=code)
    if wrong != "reason hidden":
        g.show(refusal={"receipt": refused["seq"], "code": code})
    g.undo()
    g.do("jumble.off", "exit", "relabelled" if wrong == "other labels" else "d0")
    g.quit()
    g.launch()
    g.quit()
    for state, off in (("j0", 0), ("j1", 0 if wrong == "on the lattice" else 12)):
        g.add("C", "poses", state_digest=h(state), off_lattice=off, nu=0)
    return g


REPAIRS = [{"x": 3, "d": 10, "y": 4, "z": None, "delta": -2}, {"x": 3, "d": 12, "y": 1, "z": 8, "delta": -1},
           {"x": 5, "d": 2, "y": 6, "z": 9, "delta": -3}]


def play_m8(wrong: str = "") -> Game:
    g = Game("M8", "d0", cap=57)
    g.entry("jumble.on", "crossing", "j0")
    g.entry("jumble.twist.menu", "jumble_move", "j1")
    g.entry("jumble.twist.menu", "jumble_move", "j2")
    g.launch()

    def listing() -> None:
        g.send("jumble.repair.list")
        number = len(g.lists["R"]["repair_lists"]) + 1
        g.add("R", "repair_lists", session="solve", list=number, base=h("j2"), cap=57, rows=REPAIRS)
        rows = [row | {"marked": wrong == "a row marked" and n == 1} for n, row in enumerate(REPAIRS)]
        g.show(repairs={"list": number, "rows": rows[:-1] if wrong == "a row dropped" else rows})

    g.send("jumble.repair.list", "refused", code="KN5:input.argument_form")
    if wrong == "list first":
        listing()
    g.send("jumble.cap.name", value=57)
    listing()
    g.send("jumble.repair.stage", value=3, listed=len(g.lists["R"]["repair_lists"]))
    turns = ((57, 3), (12, 1), (57, 8)) if wrong == "another row" else ((57, 5), (2, 6), (57, 9))
    g.do("jumble.word.commit", "jumble_word", "j3", rotations=turns)
    g.show(repair_delta=-2 if wrong == "another number" else -3)
    g.undo()
    if wrong != "no redo":
        g.redo()
    g.quit()
    g.add("C", "repairs", state_digest=h("j2"), cap=57, rows=REPAIRS)
    g.add("C", "blockers", state_digest=h("j2"), cap=57, blocking=9)
    g.add("C", "blockers", state_digest=h("j3"), cap=57, blocking=6)
    return g


CLAIM_FILES = {"manifest": h("archive"), "R01.json": h("claim")}


def play_m9(wrong: str = "") -> Game:
    g = Game("M9", "S", claim="R01", files=CLAIM_FILES)
    g.entry("twist.apply", "commit", "w0", letters=(4,))
    g.launch()
    research = g.session("research", "r0", "research", "solve")
    g.here = research
    g.enter(research)
    g.send("research.archive.import")
    for name, digest in CLAIM_FILES.items():
        g.add("R", "research_imports", session="research", name=name,
              digest=h("other") if (wrong, name) == ("another file", "R01.json") else digest)

    def run(name: str, reproduces: str | None = None) -> None:
        genuine = not (wrong == "sample reproduction" and reproduces)
        g.add("R", "research_runs", session="research", run=name, claim="R01", genuine=genuine, inputs=CLAIM_FILES, seed=7,
              result=h("result"), verdict="pass", reproduces=reproduces, answer="same" if reproduces else None)
        g.add("C", "research_runs", run=name, result=h("result"), verdict="pass")

    g.send("research.check.run")
    run("first")
    g.send("research.check.report")
    if wrong != "report closed":
        g.show(report={"run": "first", "verdict": "pass"})
    g.send("research.run.reproduce")
    run("second", "first")
    g.show()
    g.leave(research)
    g.here = g.main
    g.press(None)
    g.add("R", "isolation", **g.where(), grants=int(wrong == "a grant stays"), previews=0, outputs=0)
    g.show(research_leaks=int(wrong == "a leak"))
    if wrong == "a turn in the solve":
        g.do("twist.apply", "commit", "w1", letters=(5,), value=5)
        g.undo()
    g.finish(verdict="open" if wrong == "another verdict" else "pass")
    g.quit()
    return g


GOOD, DAMAGED = h("good bytes"), h("damaged bytes")


def play_m10(wrong: str = "") -> Game:
    g = Game("M10", "S", good=GOOD, damaged=DAMAGED, import_head=h("[1, 2]"))
    g.entry("twist.apply", "commit", "[5]", letters=(5,))
    g.main.documents, g.main.preferences = {"draft.6cs": h("unsaved")}, h("unusual")
    g.launch()

    def about(section: str, **row: Any) -> None:
        g.add("R", section, receipt=len(g.lists["R"]["receipts"]), **row)

    g.send("file.log.export")
    about("exports", digest=h("backup"))
    g.add("C", "decoded", digest=h("backup"), state_digest=h("S" if wrong == "another export" else "[5]"))
    g.send("file.log.check")
    about("log_checks", digest=DAMAGED, passed=False,
          code="KN1:input.identity_mismatch" if wrong == "another reason" else "PS1:input.digest_mismatch")
    g.send("file.log.import", "refused", code="KN5:input.check_not_passed", confirm=True, checked=DAMAGED)
    g.send("file.log.check")
    about("log_checks", digest=GOOD, passed=True, code=None)
    g.send("file.log.import", "refused", code="KN5:input.confirmation_required", checked=GOOD)
    g.send("file.log.import", "cancelled", checked=GOOD)

    def checkpoint(receipt: int) -> None:
        if wrong != "no checkpoint":
            g.add("R", "checkpoints", receipt=receipt, digest=h("checkpoint"))

    if wrong == "confirmed elsewhere":
        g.press(None, confirm=True)
    g.do("file.log.import", "commit", "[1, 2]", letters=(-5, 1, 2), checked=h("changed") if wrong == "other bytes" else GOOD,
         confirm=wrong != "confirmed elsewhere", between=checkpoint)
    g.add("C", "decoded", digest=h("checkpoint"), state_digest=h("[5]"))
    g.add("C", "decoded", digest=GOOD, state_digest=h("[1, 2]"))
    if wrong == "preferences lost":
        g.main.preferences = h("usual")
    g.quit()
    g.launch()
    g.undo()
    if wrong != "no redo":
        g.redo()
    g.quit()
    return g


CONTROL = "protection.orbit.unlock"


def play_m11(wrong: str = "") -> Game:
    g = Game("M11", "S", control=CONTROL)
    for n in (1, 2, 3):
        g.entry("twist.apply", "commit", f"h{n}", letters=(n,))
    g.launch()
    g.send("help.open")
    g.show(help="session.undo" if wrong == "another help" else CONTROL)
    if wrong != "as before":
        g.do("density.preset.set", "workspace", history="layout", records=("layout/density",))
        g.density = 3
    if wrong == "a turn":
        g.do("twist.apply", "commit", "h4", letters=(4,), value=4)
        g.undo()
    g.send("view.open")
    g.show(views=[g.view("past", order=1)] if wrong == "one view" else [g.view("global"), g.view("past", order=1)])
    g.quit()
    return g


PLAYS: dict[str, Callable[..., Game]] = {
    "M1": play_m1, "M2": play_m2, "M3": play_m3, "M4": play_m4, "M5": play_m5, "M6": play_m6, "M7": play_m7, "M8": play_m8,
    "M9": play_m9, "M10": play_m10, "M11": play_m11}


def honest(unit: str) -> dict[str, Any]:
    return PLAYS[unit]().spec()


Spec = dict[str, Any]


def rows(spec: Spec, name: str) -> Any:
    writer, section = name.split(".")
    return spec["writers"][writer][section]


def renumber(items: list[dict[str, Any]]) -> None:
    for n, row in enumerate(items, 1):
        row["seq"] = n


def pick(spec: Spec, name: str, **match: Any) -> dict[str, Any]:
    """The first row of a section with these members."""
    return next(row for row in rows(spec, name) if all(row[key] == value for key, value in match.items()))


def change(name: str, match: dict[str, Any], **values: Any) -> Callable[[Spec], None]:
    return lambda spec: pick(spec, name, **match).update(values)


def drop(name: str, **match: Any) -> Callable[[Spec], None]:
    """A writer that never wrote these rows, and that counts and numbers what it wrote."""
    def edit(spec: Spec) -> None:
        items = rows(spec, name)
        items[:] = [row for row in items if not all(row[key] == value for key, value in match.items())]
        renumber(items)
    return edit


def silent(name: str) -> Callable[[Spec], None]:
    """A writer that says nothing about a section."""
    writer, section = name.split(".")
    return lambda spec: spec["writers"][writer].pop(section) and None


def altered(unit: str, *edits: Callable[[Spec], None], wrong: str = "") -> dict[str, Any]:
    spec = PLAYS[unit](wrong).spec()
    for edit in edits:
        edit(spec)
    return score(spec)


# --- One forged twin of each condition: everything else in the unit stays as it is ---


def changed_after(outcome: str) -> Callable[[Spec], None]:
    """The unit's last receipt with this outcome took a lock away."""
    def edit(spec: Spec) -> None:
        receipt = [row for row in rows(spec, "R.receipts") if row["outcome"] == outcome][-1]
        receipt["after"] = {**receipt["after"], "locks": [999]}
    return edit


def hidden_state(state: str) -> Callable[[Spec], None]:
    """No frame that anybody saw shows this state."""
    def edit(spec: Spec) -> None:
        revisions = {row["engine_revision"] for row in rows(spec, "R.adoptions") if row["state_digest"] == h(state)}
        frames = {row["frame"] for row in rows(spec, "R.frames") if row["engine_revision"] in revisions}
        for screen in rows(spec, "V.presentations"):
            if screen["frame"] in frames:
                screen["visible"] = False
    return edit


def practice_undo(count: int) -> Callable[[], Game]:
    """In the practice copy the solver takes back one entry more than they made."""
    def play() -> Game:
        g = Game("M6", "S", practice_prepared=2)
        g.launch()
        copy_ = g.session("practice", "S", parent="solve")
        g.here = copy_
        g.entry("session.practice", "record")
        g.entry("twist.apply", "commit", "o1", letters=(1,))
        g.here = g.main
        opened = g.send("session.practice", "committed", confirm=True)
        g.leave(g.main)
        g.enter(copy_, opened["seq"])
        g.do("twist.apply", "commit", "o2", letters=(2,), value=2, preview=g.preview((2,)))
        g.send("session.rollback", "committed", *[{"kind": "undo"}] * count)
        g.quit()
        return g
    return play


TWINS: dict[str, tuple[str, str, tuple[Callable[[Spec], None], ...]]] = {
    "G1": ("M1", "", (change("R.launches", {"launch": 1}, gpu="adapter-b"),)),
    "G2": ("M1", "", (lambda spec: rows(spec, "C.replay")[0]["actions"][1].update(post=h("elsewhere")),)),
    "G4": ("M1", "no preview", ()),
    "G5": ("M1", "", (changed_after("refused"),)),
    "G6": ("M3", "next target", ()),
    "G7": ("M1", "", (hidden_state("d1"),)),
    "G8": ("M5", "never shown", ()),
    "M1.1": ("M1", "two turns", ()), "M1.2": ("M1", "no redo", ()), "M1.3": ("M1", "camera makes an entry", ()),
    "M2.1": ("M2", "two layout steps", ()), "M2.2": ("M2", "a view of b", ()), "M2.3": ("M2", "layout stays", ()),
    "M2.4": ("M2", "text lost", ()), "M2.5": ("M2", "no layout redo", ()),
    "M3.1": ("M3", "another row", ()), "M3.2": ("M3", "reversed", ()), "M3.3": ("M3", "locked orbit moved", ()),
    "M3.4": ("M3", "next target", ()), "M3.5": ("M3", "other head", ()),
    "M4.1": ("M4", "one letter", ()), "M4.2": ("M4", "saving moves", ()), "M4.3": ("M4", "other letters", ()),
    "M4.4": ("M4", "not loaded", ()), "M4.5": ("M4", "typed again", ()),
    "M5.1": ("M5", "only global", ()), "M5.2": ("M5", "Q stays", ()), "M5.3": ("M5", "wrong count", ()),
    "M5.4": ("M5", "old count kept", ()), "M5.5": ("M5", "wrong finish", ()), "M5.6": ("M5", "write without entry", ()),
    "M6.1": ("M6", "opened by itself", ()), "M6.2": ("M6", "from a file", ()), "M6.3": ("M6", "not opened again", ()),
    "M6.4": ("M6", "sample run", ()), "M6.5": ("M6", "three turns", ()), "M6.6": ("M6", "a turn in the solve", ()),
    "M7.1": ("M7", "on the lattice", ()), "M7.2": ("M7", "reason hidden", ()), "M7.3": ("M7", "other labels", ()),
    "M8.1": ("M8", "list first", ()), "M8.2": ("M8", "a row dropped", ()), "M8.3": ("M8", "another row", ()),
    "M8.4": ("M8", "another number", ()), "M8.5": ("M8", "no redo", ()),
    "M9.1": ("M9", "another file", ()), "M9.2": ("M9", "report closed", ()), "M9.3": ("M9", "sample reproduction", ()),
    "M9.4": ("M9", "a grant stays", ()), "M9.5": ("M9", "another verdict", ()),
    "M10.1": ("M10", "another export", ()), "M10.2": ("M10", "another reason", ()), "M10.3": ("M10", "no checkpoint", ()),
    "M10.4": ("M10", "preferences lost", ()), "M10.5": ("M10", "no redo", ()),
    "M10.6": ("M10", "", (changed_after("cancelled"),)),
    "M11.1": ("M11", "another help", ()), "M11.2": ("M11", "as before", ()), "M11.3": ("M11", "one view", ()),
    "M11.4": ("M11", "a turn", ()),
}
# More plays that fail, beside the one twin of each condition.
MORE = (("M1", "effect left out", "M1.1"), ("M1", "camera not back", "M1.3"), ("M2", "a crash", "M2.4"),
        ("M3", "buffer B missing", "M3.1"), ("M3", "lock released", "M3.3"), ("M4", "a turn left out", "M4.1"),
        ("M5", "two entries", "M5.6"), ("M6", "imported", "M6.4"), ("M7", "another reason", "M7.2"), ("M8", "a row marked",
                                                                                                      "M8.2"),
        ("M9", "report closed", "G8"), ("M9", "a leak", "M9.4"), ("M9", "a turn in the solve", "M9.4"),
        ("M10", "other bytes", "M10.3"), ("M10", "confirmed elsewhere", "M10.3"))


# --- The findings of the sixth reading ---
#
# The judge before this one (commit eac9f01) answered "passed" to each of these, in its own format, but for the four that are
# marked: they stand here because they are the other ways to break the same link.


def disagree(spec: Spec) -> None:
    """All writers share one gap: the undo ends at another state than the redo starts from."""
    for action in (rows(spec, "J.actions")[2], rows(spec, "C.replay")[0]["actions"][2]):
        action["post"] = h("a gap")


def swapped(spec: Spec) -> None:
    receipts = rows(spec, "R.receipts")
    a, b = [n for n, row in enumerate(receipts) if row["row"] in ("session.undo", "session.redo") and row["entries"]]
    for name in set(receipts[a]) - {"seq", "at"}:
        receipts[a][name], receipts[b][name] = receipts[b][name], receipts[a][name]


def twice(spec: Spec) -> None:
    receipts = rows(spec, "R.receipts")
    receipts.append({**[row for row in receipts if row["entries"]][-1], "at": receipts[-1]["at"]})
    renumber(receipts)


def second_preview(**values: Any) -> Callable[[Spec], None]:
    """The commit names a second preview, which nobody saw; the one that was shown is of another word, state or epoch."""
    def edit(spec: Spec) -> None:
        shown = rows(spec, "R.previews")[0]
        rows(spec, "R.previews").append({**shown, "seq": 2, "preview": 2, **values})
        pick(spec, "R.receipts", row="operation.execute")["preview"] = {"preview": 2, "generation": 1}
    return edit


def recording(*order: int, other: int | None = None) -> Callable[[Spec], None]:
    """The recording's events in another order, or one of them from another recording."""
    def edit(spec: Spec) -> None:
        items = rows(spec, "R.recordings")
        events = [(row["event"], row["letter"]) for row in items]
        for row, n in zip(items, order):
            row["event"], row["letter"] = events[n]
        if other is not None:
            items[other]["recording"] = "second"
    return edit


REFUSED, FAILED, NOT_PROVABLE = "refused", "failed", "not provable"
FINDINGS: tuple[tuple[str, str, str, tuple[Callable[[Spec], None], ...], str], ...] = (
    ("K2-04 no session declared", "M1", "", (drop("J.sessions"),), NOT_PROVABLE),
    ("K2-04 a gap that all writers share", "M1", "", (disagree,), REFUSED),
    ("K2-04 no replay of a session (before: not provable)", "M6", "", (drop("C.replay", session="practice"),), NOT_PROVABLE),
    ("K2-05 no count of the prepared actions", "M6", "", (drop("C.prepared", session="practice"),), NOT_PROVABLE),
    ("K2-05 another count of them", "M6", "", (change("C.prepared", {"session": "practice"}, count=3),), REFUSED),
    ("K2-06 a receipt left out", "M8", "", (drop("R.receipts", row="session.undo"),), NOT_PROVABLE),
    ("K2-06 the last receipt left out", "M8", "", (drop("R.receipts", row="session.redo"),), NOT_PROVABLE),
    ("K2-06 a receipt twice", "M1", "", (twice,), REFUSED),
    ("K2-06 receipts in another order", "M1", "", (swapped,), REFUSED),
    ("K2-06 the input of another command", "M1", "", (change("I.events", {"row": "session.redo"}, row="view.reset"),), REFUSED),
    ("K2-06 an input that no decision holds", "M1", "", (drop("O.decisions", inputs=[3]),), NOT_PROVABLE),
    ("K2-06 a commit without an input", "M1", "", (change("R.receipts", {"row": "session.redo"}, input=None),
                                                   change("I.events", {"row": "session.redo"}, row=None)), FAILED),
    ("K2-06 a refusal left out", "M2", "", (drop("R.receipts", outcome="refused"),), NOT_PROVABLE),
    ("K2-07 the preview of another word", "M1", "", (second_preview(literal=literal((3,))),), FAILED),
    ("K2-07 the preview of another state (before: failed)", "M1", "", (second_preview(base=h("d7")),), FAILED),
    ("K2-07 the preview of another epoch", "M1", "", (second_preview(epoch=3),), REFUSED),
    ("K2-07 a screen that shows another word", "M1", "",
     (lambda spec: next(r for r in rows(spec, "V.presentations") if r["preview"])["preview"].update(literal=literal((3,))),
      ), REFUSED),
    ("K2-08 the state after the turn in no frame", "M1", "", (hidden_state("d1"),), FAILED),
    ("K2-08 the state adopted, and not recorded (before: not provable)", "M1", "", (silent("R.adoptions"),), NOT_PROVABLE),
    ("K2-09 the import's own answer is no", "M10", "",
     (lambda spec: [r for r in rows(spec, "I.events") if r["row"] == "file.log.import"][-1].update(confirm=False),), FAILED),
    ("K2-10 opened again at another head", "M10", "",
     (lambda spec: rows(spec, "R.openings")[1]["snapshot"].update(digest=h("[5]")),), REFUSED),
    ("K2-10 only the second launch ends", "M2", "", (drop("O.process_exits", launch=1),), NOT_PROVABLE),
    ("K2-10 a redo of another entry (before: failed)", "M2", "", (change("J.actions", {"row": "layout.redo"}, target=1),), REFUSED),
    ("K2-11 the first row picked, the last one committed", "M8", "",
     (change("R.receipts", {"row": "jumble.repair.stage"}, choice={"value": 1, "role": None, "list": 1}),
      change("I.events", {"row": "jumble.repair.stage"}, value=1)), FAILED),
    ("K2-11 a row that is not complete", "M8", "",
     (lambda spec: next(r for r in rows(spec, "V.presentations") if r["repairs"])["repairs"]["rows"].append({"x": 9, "d": 9}),),
     REFUSED),
    ("K2-11 a repair without its turns", "M8", "", (change("J.actions", {"kind": "jumble_word"}, rotations=[]),), FAILED),
    ("K2-12 another macro than the picked one", "M3", "",
     (change("R.receipts", {"row": "macro.add"}, choice={"value": "macro/one", "role": "Core", "list": None}),
      change("I.events", {"row": "macro.add"}, value="macro/one")), FAILED),
    ("K2-12 no place of X and Z", "M3", "", (drop("C.places"),), NOT_PROVABLE),
    ("K2-12 the replay has another head", "M3", "", (lambda spec: rows(spec, "C.replay")[0].update(head=h("another")),), FAILED),
    ("K2-13 the stop before the start", "M4", "", (recording(4, 1, 2, 3, 0),), FAILED),
    ("K2-13 the turns of two recordings", "M4", "", (recording(0, 1, 2, 3, 4, other=2),), FAILED),
    ("K2-14 the proposal of another run", "M6", "",
     (lambda spec: rows(spec, "R.program_runs").append({**rows(spec, "R.program_runs")[0], "seq": 2, "run": "run 2",
                                                        "module": h("another module")}),
      lambda spec: next(r for r in rows(spec, "R.previews") if r["run"]).update(run="run 2")), FAILED),
    ("K2-14 the module of another source", "M6", "", (change("R.compiles", {"seq": 1}, source=h("another source")),), FAILED),
    ("K2-15 no real run", "M9", "", (change("R.research_runs", {"run": "first"}, genuine=False),), FAILED),
    ("K2-15 the files in the solve", "M9", "", (change("R.research_imports", {"seq": 1}, session="solve"),), FAILED),
    ("K2-15 nothing on what the solve shows", "M9", "",
     (lambda spec: rows(spec, "V.presentations")[-1].update(research_leaks=None),), NOT_PROVABLE),
    ("K2-16 no entry for a durable write", "M5", "write without entry", (), FAILED),
    ("K2-16 a finish against the model", "M5", "",
     (change("C.layers", {"state_digest": h("q1")}, members=[40, 41, 42, 90]),), FAILED),
    ("K2-17 a view of the first state", "M2", "",
     (lambda spec: next(v for r in rows(spec, "V.presentations") for v in r["views"] if v["order"]).update(state_digest=h("S")),),
     FAILED),
    ("K2-17 one view for both states", "M11", "",
     (lambda spec: rows(spec, "V.presentations")[-1]["views"][0].update(view="past"),), FAILED),
    ("K2-17 an unrelated reason", "M7", "another reason", (), FAILED),
    ("K2-17 other labels at the exit", "M7", "other labels", (), FAILED),
)


class HonestTests(unittest.TestCase):
    def test_a_whole_valid_play_of_every_unit_passes(self) -> None:
        for unit, play in PLAYS.items():
            with self.subTest(unit=unit):
                result = score(play().spec())
                self.assertEqual((result.get("refusal"), failing(result)), (None, {}))
                self.assertEqual((result["verdict"], result["passed"], result["complete"]), (PASSED, True, True))
                self.assertEqual([row["id"] for row in result["rows"]],
                                 [row.id for row in played_tasks.rows_for_unit(unit)])
                self.assertTrue(all(row["observed"] for row in result["observed"]), result["observed"])


    def passes(self, spec: Spec) -> dict[str, Any]:
        result = score(spec)
        self.assertEqual((result.get("refusal"), failing(result), result["verdict"]), (None, {}, PASSED))
        return result

    def test_a_second_surface_has_frame_numbers_of_its_own(self) -> None:
        """Refused before: the judge joined frames by their number alone."""
        g = Game("M1", "d0")
        g.launch()
        g.show(surface=2, frame=1)
        g.do("operation.execute", "commit", "d1", letters=(2,), preview=g.preview((2,)))
        g.show(surface=2, frame=2)
        g.undo()
        g.redo()
        for camera in ([0, 1, 0, 0], [1, 0, 0, 0]):
            g.camera = camera
            g.show()
        g.quit()
        self.passes(g.spec())

    def test_other_notes_do_not_break_the_chain_of_the_tool(self) -> None:
        """Failed before: any edit after the source was opened again broke M6.3."""
        self.passes(play_m6("notes edited").spec())

    def test_a_write_cuts_the_other_history_and_a_restart_changes_nothing(self) -> None:
        g = Game("M11", "S", control=CONTROL)
        g.launch()
        g.do("orbit.switch", "workspace", records=("roles/orbit", "layout/focus"))
        g.do("buffer.assign", "workspace", records=("roles/a",), value=3, role="A")
        g.undo()
        g.redo()
        g.quit()
        g.launch()
        kept = g.do("density.preset.set", "workspace", history="layout", records=("layout/density",))
        g.do("density.preset.set", "workspace", history="layout", records=("layout/focus",))
        g.do("view.reason", "workspace", history=None, records=("roles/a", "layout/density"))
        g.quit()
        spec = g.spec()
        closing = rows(spec, "R.closings")[-1]["snapshot"]
        self.assertEqual((closing["move_history"], closing["layout_history"]),
                         ({"cursor": 0, "length": 0, "undo": None, "redo": None},
                          {"cursor": 1, "length": 1, "undo": kept["order"] + 1, "redo": None}))
        self.assertEqual({row[:5] for name, row in failing(score(spec)).items() if name.startswith("G")}, set())

    def test_a_first_try_that_was_taken_back_is_no_fault(self) -> None:
        g = Game("M8", "d0", cap=57)
        for n in range(3):
            g.entry("jumble.twist.menu" if n else "jumble.on", "jumble_move" if n else "crossing", f"j{n}")
        g.launch()
        other = [{"x": 1, "d": 1, "y": 1, "z": 1, "delta": 0}]
        for n, (cap, repairs, turns) in enumerate(((4, other, ((4, 1), (1, 1), (4, 1))), (57, REPAIRS, ((57, 3), (10, 4)))), 1):
            g.send("jumble.cap.name", value=cap)
            g.send("jumble.repair.list")
            g.add("R", "repair_lists", session="solve", list=n, base=h("j2"), cap=cap, rows=repairs)
            g.show(repairs={"list": n, "rows": [row | {"marked": False} for row in repairs]})
            g.send("jumble.repair.stage", value=1, listed=n)
            word = g.do("jumble.word.commit", "jumble_word", f"try{n}", rotations=turns)
            g.show(repair_delta=repairs[0]["delta"])
            g.undo()
            g.add("C", "repairs", state_digest=h("j2"), cap=cap, rows=repairs)
            g.add("C", "blockers", state_digest=h(f"try{n}"), cap=cap, blocking=7)
        self.assertEqual(g.redo()["target"], word["order"])
        g.add("C", "blockers", state_digest=h("j2"), cap=57, blocking=9)
        g.quit()
        g.launch()
        g.quit()
        self.passes(g.spec())


class ConditionTests(unittest.TestCase):
    def test_every_condition_fails_on_its_own_twin(self) -> None:
        for name, (unit, wrong, edits) in TWINS.items():
            with self.subTest(row=name):
                result = altered(unit, *edits, wrong=wrong)
                self.assertIn(name, failing(result), result.get("refusal"))
                self.assertEqual((result["verdict"], failing(result)[name][:5]), (FAILED, "fails"), failing(result))
        self.assertEqual({"G3", *TWINS}, {row.id for row in played_tasks.ALL_ROWS})  # G3 has the next test.
        for unit, wrong, name in MORE:
            with self.subTest(unit=unit, wrong=wrong):
                self.assertEqual(failing(altered(unit, wrong=wrong)).get(name, "")[:5], "fails")

    def test_a_prepared_action_is_protected_in_every_session(self) -> None:
        for count, wrong in ((1, "a rollback goes back to a prepared action"), (2, "an undo takes back a prepared action")):
            self.assertIn(wrong, failing(score(practice_undo(count)().spec()))["G3"])

    def test_a_partial_undo_names_its_entry(self) -> None:
        for partial, verdict in ((2, PASSED), (1, FAILED), (None, NOT_PROVABLE), (9, REFUSED)):
            g = Game("M11", "S", control=CONTROL)
            g.entry("twist.apply", "commit", "s1", letters=(1,))
            g.launch()
            g.do("twist.apply", "commit", "s2", letters=(2,), value=2)
            g.do("session.undo.partial", "commit", "s3", letters=(-2,), partial=partial)
            g.quit()
            result = score(g.spec())
            if verdict in (FAILED, PASSED):  # The rest of the unit is not played.
                self.assertEqual("G3" in failing(result), verdict == FAILED)
            else:
                self.assertEqual(result["verdict"], verdict)

    def test_the_sentences_are_those_of_the_tasks(self) -> None:
        tasks = json.loads(played.TASKS_PATH.read_bytes())
        self.assertEqual([row.sentence for row in played_tasks.ALL_ROWS],
                         [row["text"] for row in tasks["common"]] + [s for task in tasks["tasks"] for s in task["passed"]])
        self.assertEqual([row[2] for row in played_tasks.OBSERVATIONS],
                         [s for task in tasks["tasks"] for s in task.get("observed", [])])
        self.assertEqual((len(played_tasks.ALL_ROWS), len(played_tasks.OBSERVATIONS)), (61, 6))


class FindingTests(unittest.TestCase):
    def test_no_broken_link_passes(self) -> None:
        for name, unit, wrong, edits, verdict in FINDINGS:
            with self.subTest(finding=name):
                result = altered(unit, *edits, wrong=wrong)
                self.assertEqual((result["verdict"], result["passed"]), (verdict, False),
                                 result.get("refusal") or failing(result))


def leaves(value: Any, schema: Any, path: tuple[Any, ...] = ()) -> Any:
    """Each member of a record, at every depth, with its schema and whether it may be null."""
    if type(schema) is tuple and schema[0] == "null":
        for found, inner, null in leaves(value, schema[1], path) if value is not None else ():
            yield found, inner, null or found == path
        if value is None:
            yield path, schema[1], True
        return
    yield path, schema, False
    if type(schema) is dict:
        for name, inner in schema.items():
            yield from leaves(value[name], inner, (*path, name))
    elif type(schema) is list and value:
        yield from leaves(value[-1], schema[0], (*path, -1))
    elif type(schema) is tuple and value:
        last = next(iter(value)) if schema[0] == "map" else -1
        yield from leaves(value[last], schema[1], (*path, last))


def put(row: Any, path: tuple[Any, ...], value: Any) -> None:
    for name in path[:-1]:
        row = row[name]
    row[path[-1]] = value


def fields(specs: dict[str, Spec]) -> dict[str, list[tuple[str, int, tuple[Any, ...], Any, bool]]]:
    """Every field of every section, with the places where a valid play has it: unit, row, path, schema, nullable."""
    found: dict[str, list[tuple[str, int, tuple[Any, ...], Any, bool]]] = {}
    for unit, spec in specs.items():
        for writer in played.WRITERS:
            for section, schema in played.SECTIONS[writer].items():
                if section not in spec["writers"][writer]:  # Only M5 and M9 end with a statement.
                    continue
                many = isinstance(schema, played.Rows)
                extra = {"seq": "id"} if many else {}
                shape = {**extra, **({"at": "count"} if writer in played.TIMED else {}), **(schema.row if many else schema)}
                shape = {name: played.CLAIMS[unit] if inner == "claims" else inner for name, inner in shape.items()}
                for n, row in enumerate(rows(spec, f"{writer}.{section}") if many else [rows(spec, f"{writer}.{section}")]):
                    for path, inner, null in leaves(row, shape):
                        if path:
                            name = ".".join("[]" if type(part) is int else part for part in path)
                            if name.startswith(("inputs.", "snapshot.documents.", "claims.")):
                                name = name.rsplit(".", 1)[0] + ".*"
                            found.setdefault(f"{writer}.{section}.{name}", []).append((unit, n, path, inner, null))
    return found


def value_at(row: Any, path: tuple[Any, ...]) -> Any:
    for name in path:
        row = row[name]
    return row


def record(spec: Spec, name: str, n: int) -> Any:
    writer, section = name.split(".")[:2]
    found = spec["writers"][writer][section]
    return found[n] if isinstance(found, list) else found


def others(value: Any, schema: Any, null: bool, timed: bool) -> list[Any]:
    """Other valid values of a field."""
    if timed:
        return [value + 10**15, 0]
    if type(schema) is frozenset:
        return sorted(schema - {value})
    found: list[Any] = []
    if type(schema) is str and value is not None:
        found = {"id": [1, 2], "count": [0, 1], "int": [0], "letter": [1], "flag": [value is False], "number": [7],
                 "text": ["other"],
                 "string": ["other"], "scalar": [1, "other"], "hex": [h("other")],
                 "session": ["solve", "practice", "research"]}[schema]
        found += [value + 1] if type(value) is int else []
    elif type(schema) is str:
        found = {"id": [1], "count": [1], "text": ["other"], "hex": [h("other")]}.get(schema, [])
    elif type(value) is list and (value or schema[0] == "set"):
        found = [value[:-1] if value else [999]]
    return [other for other in [*found, *([None] if null else [])] if other != value or type(other) is not type(value)]


# Read, and no other name costs a pass here: what a write cuts has a test of its own, and M11 needs two different views.
SEEN_ELSEWHERE = {"J.actions.records.[]", "V.presentations.views.[].view"}
OUT_OF_RANGE = 2**63
BAD: dict[str, tuple[Any, ...]] = {
    **dict.fromkeys(("id", "count", "int", "letter"), (True, 1.0, "1", OUT_OF_RANGE)), "flag": (1, 0.0, "true"),
    "number": (True, "1", float("nan")), "text": (1, "", "\ud800"), "string": (1, "\ud800"), "scalar": (True, 1.0, "",
                                                                                                        OUT_OF_RANGE),
    "hex": (1, "ab", "G" * 64), "session": (1, "another", "")}


class ReaderTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.specs = {unit: honest(unit) for unit in PLAYS}
        cls.size = {unit: len(json.dumps(spec)) for unit, spec in cls.specs.items()}
        cls.fields = fields(cls.specs)
        cls.folder = Path(cls.enterClassContext(tempfile.TemporaryDirectory()))
        cls.written = {}
        for unit in PLAYS:
            (cls.folder / unit).mkdir()

    def scored(self, unit: str, name: str, n: int, act: Callable[[Any], None]) -> dict[str, Any]:
        spec = copy.deepcopy(self.specs[unit])
        act(record(spec, name, n))
        folder = self.folder / unit
        return played.score_unit(folder, seal(folder, spec, self.written.setdefault(unit, {})))

    def test_a_malformed_member_is_refused_at_every_depth(self) -> None:
        known = set()
        for name, places in self.fields.items():
            unit, n, path, schema, null = min(places, key=lambda place: self.size[place[0]])
            bad = BAD[schema][:1 if schema in known else None] if type(schema) is str else (1, "another")
            known.add(schema if type(schema) is str else "")
            for value in (*bad, *(() if null else (None,)), [] if type(schema) is dict else {}):
                if value == [] and (type(schema) is list or type(schema) is tuple and schema[0] == "set") \
                        or value == {} and type(schema) is tuple and schema[0] == "map":
                    continue
                with self.subTest(field=name, value=repr(value)[:20]):
                    result = self.scored(unit, name, n, lambda row: put(row, path, copy.deepcopy(value)))
                    self.assertEqual((result["verdict"], result["passed"]), (REFUSED, False))
            if type(path[-1]) is str and "*" not in name:
                with self.subTest(field=name, value="left out"):
                    def leave_out(row: Any) -> None:
                        for part in path[:-1]:
                            row = row[part]
                        del row[path[-1]]
                        self.assertNotIn(path[-1], row)
                    self.assertEqual(self.scored(unit, name, n, leave_out)["verdict"], REFUSED)

    def test_every_member_is_read(self) -> None:
        """The recorder's contract asks for nothing that no condition reads: some other value of each member costs the pass."""
        for name, places in self.fields.items():
            schema = places[0][3]
            alone = schema == "session" and not any(self.specs[place[0]]["manifest"]["extra_sessions"] for place in places)
            if type(schema) is dict or type(schema) is tuple and schema[0] == "map" or name in SEEN_ELSEWHERE or alone:
                continue  # Its members have a turn of their own, or no unit with this record has a second session.
            with self.subTest(field=name):
                places = sorted(places, key=lambda place: (self.size[place[0]], -place[1]))
                self.assertTrue(any(
                    not self.scored(unit, name, n, lambda row: put(row, path, other))["passed"]
                    for unit, n, path, inner, null in places
                    for other in others(value_at(record(self.specs[unit], name, n), path), inner, null, path == ("at",))
                    if inner != "session" or other in ("solve", *self.specs[unit]["manifest"]["extra_sessions"])))

    def test_missing_evidence_is_never_a_pass(self) -> None:
        """A section that the writer does not mention, one that lost rows, and a file that is not there."""
        for unit, spec in self.specs.items():
            for writer in played.WRITERS:
                gone = copy.deepcopy(spec)
                del gone["writers"][writer]
                with self.subTest(unit=unit, writer=writer):
                    self.assertEqual(score(gone)["verdict"], NOT_PROVABLE)
        for section in ("J.actions", "R.receipts", "V.presentations", "I.events", "O.decisions", "C.replay"):
            for count, verdict in ((1, NOT_PROVABLE), (-1, REFUSED)):
                spec = copy.deepcopy(self.specs["M1"])
                writer, name = section.split(".")
                spec["counts"][writer] = {name: len(rows(spec, section)) + count}
                with self.subTest(section=section, count=count):
                    self.assertEqual(score(spec)["verdict"], verdict)

    def test_the_folder_is_the_one_that_the_driver_sealed(self) -> None:
        """K2-01: a bundle that was built again, with all its digests, passed."""
        def tamper(act: Callable[[Path], Any]) -> tuple[str, str | None]:
            with tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                digest = seal(root, self.specs["M1"])
                digest = act(root) or digest
                result = played.score_unit(root, digest)
                self.assertFalse(result["passed"])
                return result["verdict"], result.get("refusal", {}).get("code")

        def replaced(name: str, old: bytes, new: bytes, sealed: bool = False) -> Callable[[Path], str | None]:
            def act(root: Path) -> str | None:
                raw = (root / name).read_bytes()
                self.assertIn(old, raw)
                (root / name).write_bytes(raw.replace(old, new, 1))
                if sealed:
                    manifest = (root / "manifest.json").read_bytes().replace(
                        hashlib.sha256(raw).hexdigest().encode(), hashlib.sha256(raw.replace(old, new, 1)).hexdigest().encode())
                    (root / "manifest.json").write_bytes(manifest)
                    return hashlib.sha256(manifest).hexdigest()
                return None
            return act

        self.assertEqual(tamper(lambda root: seal(root, self.specs["M7"]) and None), (REFUSED, "digest_mismatch"))
        self.assertEqual(tamper(replaced("host.json", b"launch", b"lunch")), (REFUSED, "digest_mismatch"))
        self.assertEqual(tamper(lambda root: (root / "extra.json").write_text("{}") and None), (REFUSED, "unknown_file"))
        self.assertEqual(tamper(lambda root: (root / "host.json").unlink()), (NOT_PROVABLE, None))
        for name, old, new, code in (
                ("host.json", b'"launch": 1', b'"launch": 1, "launch": 1', "malformed_json"),
                ("host.json", b'"launch": 1', b'"launch": 1, "more": 1', "unknown_field"),
                ("screen.json", b'"camera": [1', b'"camera": [1e999', "bad_value"),
                ("screen.json", b'"camera": [1', b'"camera": [NaN', "malformed_json"),
                ("host.json", b'"attempt": "run1/1"', b'"attempt": "run1/2"', "foreign_evidence"),
                ("host.json", b'"writer": "R"', b'"writer": "J"', "foreign_evidence"),
                ("journal.json", b'"seq": 1', b'"seq": 2', "sequence"),
                ("screen.json", b"{", b"[" * 100_000, "malformed_json")):
            with self.subTest(new=new[:30]):
                self.assertEqual(tamper(replaced(name, old, new, sealed=True)), (REFUSED, code))


class FeelTests(unittest.TestCase):
    """The part on how the program feels (k2-first-feel.md): each report has it, and it never changes a verdict."""

    def test_it_completes_the_report_and_decides_nothing(self) -> None:
        for wrong, complete in ((lambda form: None, True), (lambda form: form.pop("keep"), False),
                                (lambda form: form["measures"].pop(), False), (lambda form: form["notes"].pop(), False),
                                (lambda form: form["measures"][0].update(first=-1), False),
                                (lambda form: form.update(suggestions=form["suggestions"] * 11), False)):
            spec = honest("M1")
            wrong(spec["writers"]["F"])
            result = score(spec)
            self.assertEqual((result["verdict"], result["complete"], result["first_feel"]["complete"]),
                             (PASSED, complete, complete))
            self.assertEqual("report" in result["first_feel"], complete)
        spec = honest("M1")
        del spec["writers"]["F"]
        result = score(spec)
        self.assertEqual((result["passed"], result["complete"]), (True, False))
        self.assertEqual(result["first_feel"]["missing"], "no report on the feel was handed in")
        self.assertEqual(result["first_feel"]["measured_by_the_judge"]["refused"], 1)

    def test_the_command_says_what_came_out(self) -> None:
        for wrong, feels, code in (("", True, 0), ("no redo", True, 1), ("", False, 3)):
            spec = play_m1(wrong).spec()
            if not feels:
                del spec["writers"]["F"]
            with tempfile.TemporaryDirectory() as folder, redirect_stdout(io.StringIO()) as out:
                digest = seal(Path(folder), spec)
                self.assertEqual(played.main([folder, "--manifest-sha256", digest]), code)
            self.assertEqual(json.loads(out.getvalue())["passed"], not wrong)


class FileTests(unittest.TestCase):
    def test_the_files_are_plain_text_without_private_paths(self) -> None:
        for path in (FOLDER / "played.py", FOLDER / "played_tasks.py", Path(__file__)):
            raw = path.read_bytes()
            self.assertTrue(raw.isascii() and b"\r" not in raw, path.name)
            self.assertIsNone(re.search(rb"[A-Za-z]:\\\\|/hom[e]/|/User[s]/|/[a-z]/m600", raw), path.name)


if __name__ == "__main__":
    unittest.main()
