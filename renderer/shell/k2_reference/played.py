"""The strict reader and the one chain of K2's played short tasks.

    python -B renderer/shell/k2_reference/played.py EVIDENCE_DIR --manifest-sha256 HEX

A unit's evidence is a closed folder: a manifest and one file for each writer. The SHA-256 of the manifest comes from outside
the folder, from the driver that sealed it. The recorder is trusted not to lie. It is not trusted to be complete, to have run
to its end, or to have joined two things that belong together. So nothing is scored that is missing, doubled, out of order or
contradictory: absent evidence is "not provable", malformed or contradictory evidence is a refusal, and neither ever passes.

The reader checks every member against `SECTIONS`, a closed schema at every depth. Then one pass builds the chain: launch,
session, epoch, input, receipt, journal action, adopted state, presented frame. The conditions in played_tasks.py read the
chain and the tables, and never search the raw lists again. What each record is and who writes it stands in the recorder's
contract, which follows `SECTIONS`. Standard library only.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import sys
from collections import defaultdict
from functools import cache
from pathlib import Path
from types import SimpleNamespace
from typing import Any, NamedTuple

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from share import unique_object  # noqa: E402

TASKS_PATH = HERE / "tasks.json"
TABLE_PATH = HERE.parents[2] / "docs" / "progress" / "1.0" / "command-table.json"

EVIDENCE_FORMAT = "m600-k2-evidence/2"
WRITER_FORMAT = "m600-k2-writer/2"
RESULT_FORMAT = "m600-k2-played-result/2"
WRITERS = ("J", "R", "V", "I", "O", "C")
FEEL = "F"  # The report on the feel. It decides nothing about the task (k2-first-feel.md, section 5).
UNITS = tuple(f"M{n}" for n in range(1, 12))
HOLDS, FAILS, NOT_PROVABLE = "holds", "fails", "not provable"
IDENTITY_EFFECT = hashlib.sha256(b"").hexdigest()

LAYOUT_STEPS = ("layout.undo", "layout.redo")
STEPS = ("undo", "redo")
RECORD_KINDS = ("record", "workspace")  # Only these write records, and only what they wrote can be cut.
STILL_KINDS = ("protection", "policy", *RECORD_KINDS)  # These move no piece.
PARTIAL = "session.undo.partial"
OPENERS = ("session.practice", "session.new", "session.reset", "session.resume")


class EvidenceRefusal(Exception):
    """The evidence is malformed or contradicts itself."""

    def __init__(self, code: str, message: str, place: str) -> None:
        super().__init__(f"{code}: {message} ({place})")
        self.code, self.message, self.place = code, message, place


class Unproven(Exception):
    """Evidence that a condition needs is absent."""

    def __init__(self, message: str, place: str) -> None:
        super().__init__(f"{message} ({place})")
        self.message, self.place = message, place


def refuse(ok: Any, code: str, message: str, place: str) -> None:
    if not ok:
        raise EvidenceRefusal(code, message, place)


def prove(ok: Any, message: str, place: str) -> None:
    if not ok:
        raise Unproven(message, place)


# --- The schemas ---
#
# A name is a primitive. A dict is an object with exactly these members, a list holds one schema for all its rows, and a
# frozenset lists the values. ("null", s) may be null, ("map", s) has free names, and ("set", s) is strictly ascending.

INT = 2**63 - 1


def whole(low: int, high: int = INT) -> Any:
    return lambda value: type(value) is int and low <= value <= high


def written(value: Any) -> bool:
    return type(value) is str and not re.search("[\ud800-\udfff]", value)


PRIMITIVES = {
    "id": whole(1), "count": whole(0), "int": whole(-INT), "letter": whole(-2**31, 2**31 - 1),
    "flag": lambda value: type(value) is bool,
    "number": lambda value: type(value) in (int, float) and math.isfinite(value),
    "text": lambda value: written(value) and value != "", "string": written,
    "scalar": lambda value: whole(-INT)(value) or written(value) and value != "",
    "hex": lambda value: type(value) is str and re.fullmatch("[0-9a-f]{64}", value) is not None,
}

IDENTITY = {**dict.fromkeys(("build", "model", "kernel", "policy", "menu", "overlay", "display", "gpu"), "text"),
            "sample_mode": "flag"}
WHERE = {"launch": "id", "session": "session", "epoch": "id"}
STACK = {"cursor": "count", "length": "count", "undo": ("null", "id"), "redo": ("null", "id")}
SNAP = {"digest": "hex", "locks": ("set", "count"), "move_history": STACK, "layout_history": STACK}
FULL = {**SNAP, "layout": "hex", "documents": ("map", "hex"), "preferences": "hex"}
FRAME = {"launch": "id", "device_epoch": "count", "surface": "count", "surface_generation": "count", "frame": "count"}
INSTANCE = {"preview": "id", "generation": "id"}
WORD = {"base": "hex", "literal": "hex", "effect": "hex"}
REPAIR = {"x": "count", "d": "count", "y": "count", "z": ("null", "count"), "delta": "int"}


class Rows(NamedTuple):
    """A numbered list of records. No two of them may agree in all members of `key`."""

    row: dict[str, Any]
    key: str = ""


SECTIONS: dict[str, dict[str, Any]] = {
    "J": {  # the journal
        "sessions": Rows({"session": "session", "profile": frozenset({"solving", "research"}),
                          "parent": ("null", "session"), "genesis": "hex"}, "session"),
        "actions": Rows({
            "session": "session", "order": "id", "epoch": "id", "command": "text", "row": "text",
            "kind": frozenset({"commit", "crossing", "exit", "jumble_move", "jumble_word", *STEPS, *STILL_KINDS}),
            "target": ("null", "id"), "partial": ("null", "id"), "records": ["text"], "pre": "hex", "post": "hex",
            "literal": ("null", "hex"), "orbits": ("set", "count"), "rotations": [{"cap": "count", "item": "count"}],
        }, "session order"),
        "macros": Rows({"session": "session", "order": "id", "macro": "text", "version": "id",
                        "recording": ("null", "text"), "letters": ["letter"], "literal": "hex"}, "session macro version"),
        "filters": Rows({"session": "session", "order": "id", "digest": "hex",
                         "layer": ("null", {"cell": "count", "layer": "count"})}, "session order"),
    },
    "R": {  # the host
        "launches": Rows({"launch": "id", **IDENTITY}, "launch"),
        "openings": Rows({**WHERE, "receipt": ("null", "id"), "entries": "count", "snapshot": FULL}, "session epoch"),
        "closings": Rows({**WHERE, "snapshot": FULL}, "session epoch"),
        "receipts": Rows({
            **WHERE, "command": ("null", "text"), "row": "text",
            "outcome": frozenset({"committed", "no_effect", "refused", "cancelled", "unknown"}), "code": ("null", "text"),
            "input": ("null", "id"), "entries": ["id"], "preview": ("null", INSTANCE),
            "choice": ("null", {"value": "scalar", "role": ("null", "text"), "list": ("null", "id")}),
            "checked": ("null", "hex"), "before": SNAP, "after": SNAP,
        }),
        "previews": Rows({**WHERE, **INSTANCE, **WORD, "replaced_at": ("null", "count"),
                          "macro": ("null", {"macro": "text", "version": "id"}),
                          "setup": ("null", {"list": "id", "row": "id"}), "run": ("null", "text")},
                         "launch session epoch preview generation"),
        "adoptions": Rows({**WHERE, "receipt": ("null", "id"), "engine_revision": "id", "state_digest": "hex"},
                          "launch engine_revision"),
        "frames": Rows({**FRAME, "session": "session", "epoch": "id", "engine_revision": "id"}, " ".join(FRAME)),
        "presented": Rows(FRAME, " ".join(FRAME)),
        "targets": Rows({"session": "session", "target": ("null", "count"), "receipt": ("null", "id")}),
        "setup_lists": Rows({"session": "session", "list": "id", "base": "hex", "target": "count",
                             "rows": [{"row": "id", "path": ["letter"]}]}, "session list"),
        "repair_lists": Rows({"session": "session", "list": "id", "base": "hex", "cap": "count", "rows": [REPAIR]},
                             "session list"),
        "recordings": Rows({"session": "session", "recording": "text", "event": frozenset({"start", "turn", "stop"}),
                            "letter": ("null", "letter"), "receipt": "id"}, "receipt"),
        "documents": Rows({"session": "session", "document": "text",
                           "event": frozenset({"new", "open", "save", "close"}), "digest": "hex"}),
        "compiles": Rows({"session": "session", "source": "hex", "edition": "text", "passed": "flag",
                          "module": ("null", "hex"), "entries": ["text"]}),
        "program_runs": Rows({"session": "session", "run": "text", "module": "hex", "entry": "text", "author": "text",
                              "genuine": "flag", "letters": ["letter"]}, "run"),
        "research_imports": Rows({"session": "session", "name": "text", "digest": "hex"}, "session name digest"),
        "research_runs": Rows({"session": "session", "run": "text", "claim": "text", "genuine": "flag",
                               "inputs": ("map", "hex"), "seed": "int", "result": "hex", "verdict": "text",
                               "reproduces": ("null", "text"), "answer": ("null", "text")}, "run"),
        "isolation": Rows({**WHERE, "grants": "count", "previews": "count", "outputs": "count"}),
        "exports": Rows({"receipt": "id", "digest": "hex"}, "receipt"),
        "log_checks": Rows({"receipt": "id", "digest": "hex", "passed": "flag", "code": ("null", "text")}, "receipt"),
        "checkpoints": Rows({"receipt": "id", "digest": "hex"}, "receipt"),
    },
    "V": {  # what the window showed
        "presentations": Rows({
            **FRAME, "visible": "flag", "clipped": "flag", "occluded": "flag", "camera": ("null", ["number"]),
            "preview": ("null", {**INSTANCE, **WORD, "omitted": "count"}),
            "views": [{"view": "text", "kind": frozenset({"local", "global"}), "visible": "flag", "order": ("null", "id"),
                       "state_digest": "hex", "piece": ("null", {"piece": "count", "place": "count"})}],
            "filter": ("null", {"digest": "hex", "state_digest": "hex", "members": ("set", "count"), "count": "count"}),
            "repairs": ("null", {"list": "id", "rows": [{**REPAIR, "marked": "flag"}]}), "repair_delta": ("null", "int"),
            "report": ("null", {"run": "text", "verdict": "text"}),
            "refusal": ("null", {"receipt": "id", "code": "text"}), "research_leaks": ("null", "count"),
            "help": ("null", "text"), "density": ("null", "count"),
        }, " ".join(FRAME)),
        "selections": Rows({"presentation": "id", "value": ("null", "scalar"), "preselected": "flag",
                            "input": ("null", "id")}),
    },
    "I": {  # the routed input
        "events": Rows({"launch": "id", "session": "session", "row": ("null", "text"), "value": ("null", "scalar"),
                        "confirm": ("null", "flag")}),
        "edits": Rows({"input": "id", "session": "session", "document": "text", "position": "count", "removed": "count",
                       "text": "string"}, "input"),
    },
    "O": {  # the driver
        "preflight": IDENTITY,
        "deliveries": Rows({"presentations": ["id"]}),
        "decisions": Rows({"delivery": ("null", "id"), "inputs": ["id"]}),
        "process_exits": Rows({"launch": "id", "clean": "flag"}, "launch"),
        "finish": {"delivery": ("null", "id"), "claims": "claims"},
    },
    "C": {  # the independent checker
        "replay": Rows({"session": "session", "genesis": "hex", "head": "hex",
                        "actions": [{"order": "id", "domain": frozenset({"labels", "poses"}), "literal": ("null", "hex"),
                                     "pre": "hex", "post": "hex"}]}, "session"),
        "prepared": Rows({"session": "session", "count": "count"}, "session"),
        "words": Rows({"literal": "hex", "turns": "count", "effect": "hex"}, "literal"),
        "homes": Rows({"piece": "count", "place": "count"}, "piece"),
        "places": Rows({"state_digest": "hex", "piece": "count", "place": "count"}, "state_digest piece"),
        "locked_labels": Rows({"state_digest": "hex", "labels": "hex"}, "state_digest"),
        "layers": Rows({"state_digest": "hex", "cell": "count", "layer": "count", "members": ("set", "count")},
                       "state_digest cell layer"),
        "poses": Rows({"state_digest": "hex", "off_lattice": "count", "nu": "count"}, "state_digest"),
        "repairs": Rows({"state_digest": "hex", "cap": "count", "rows": [REPAIR]}, "state_digest cap"),
        "blockers": Rows({"state_digest": "hex", "cap": "count", "blocking": "count"}, "state_digest cap"),
        "research_runs": Rows({"run": "text", "result": "hex", "verdict": "text"}, "run"),
        "decoded": Rows({"digest": "hex", "state_digest": "hex"}, "digest"),
    },
}
TIMED = ("R", "V", "I", "O")  # Their records carry `at`, in nanoseconds of one system-wide clock.
HEADER = {"format": "text", "writer": "text", "unit": "text", "attempt": "text", "session": "text"}

START = {"start_digest": "hex", "prepared": "count", "locks": ("set", "count")}
FIXTURES: dict[str, dict[str, Any]] = {unit: START for unit in UNITS} | {
    "M3": {**START, "piece_x": "count", "piece_z": "count", "place_a": "count", "place_b": "count", "target_digest": "hex"},
    "M5": {**START, "piece_q": "count", "cell": "count", "layer": "count"},
    "M6": {**START, "practice_prepared": "count"},
    "M8": {**START, "cap": "count"},
    "M9": {**START, "claim": "text", "files": ("map", "hex")},
    "M10": {**START, "good": "hex", "damaged": "hex", "import_head": "hex"},
    "M11": {**START, "control": "text"},
}
CLAIMS: dict[str, dict[str, Any]] = {unit: {} for unit in UNITS} | {
    "M5": {"place": "count", "in_layer": "flag"}, "M9": {"verdict": "text"}}

MANIFEST = {"format": "text", "unit": frozenset(UNITS), "attempt": "text", "session": "text", "extra_sessions": ["text"],
            "expected": IDENTITY, "fixture": "fixture", "files": ("map", {"file": "text", "sha256": "hex"})}

SUGGESTION = {**dict.fromkeys(("moment", "evidence", "cause", "change", "helped_if"), "text"),
              "feeling": frozenset({"lost", "slowed", "tired", "bored", "pleased"})}
FEEL_MEASURES = ("ms_to_first_own_turn", "ms_to_first_wanted_result", "words_on_screen", "words_read", "wrong_tries",
                 "refused", "look_ups", "ways_back", "device_changes", "ms_to_first_answer")
FEEL_MOMENTS = ("entry", "first_turn", "surprise", "task", "end")
FEEL_FORM = {
    "measures": [{"measure": frozenset(FEEL_MEASURES), "first": ("null", "count"), "second": ("null", "count"),
                  "fifth": ("null", "count")}],
    "notes": [{"moment": frozenset(FEEL_MOMENTS), **dict.fromkeys(("expected", "happened", "felt", "next"), "text")}],
    "keep": ["text"], "suggestions": [SUGGESTION], "second_reader": [SUGGESTION],
}


class Row(SimpleNamespace):
    """One checked record: its members are those of its schema. A top-level row also has `where`, its place."""


class Shaper:
    """Turns parsed JSON into rows, and refuses whatever its schema does not name."""

    def __init__(self, sessions: tuple[str, ...], unit: str) -> None:
        self.sessions = sessions
        self.named = {"fixture": FIXTURES.get(unit), "claims": CLAIMS.get(unit)}

    def __call__(self, value: Any, schema: Any, place: str) -> Any:
        if type(schema) is str:
            if schema in self.named:
                return self(value, self.named[schema], place)
            if schema == "session":
                refuse(type(value) is str and value in self.sessions, "foreign_evidence", "a session that is not declared", place)
            else:
                refuse(PRIMITIVES[schema](value), "bad_value", f"this is no {schema}", place)
            return value
        if type(schema) is frozenset:
            refuse(type(value) is str and value in schema, "bad_value", "this value is not one of the known ones", place)
            return value
        if type(schema) is dict:
            refuse(type(value) is dict, "bad_type", "an object belongs here", place)
            refuse(value.keys() >= schema.keys(), "missing_field", f"missing: {', '.join(sorted(schema.keys() - value.keys()))}",
                   place)
            refuse(value.keys() <= schema.keys(), "unknown_field", "a member that the schema does not name", place)
            return Row(**{key: self(value[key], schema[key], f"{place}.{key}") for key in schema})
        if type(schema) is list:
            refuse(type(value) is list, "bad_type", "a list belongs here", place)
            return tuple(self(item, schema[0], f"{place}[{n}]") for n, item in enumerate(value, 1))
        form, inner = schema
        if form == "null":
            return None if value is None else self(value, inner, place)
        if form == "map":
            refuse(type(value) is dict and all(map(written, value)), "bad_type", "an object belongs here", place)
            return {key: self(item, inner, f"{place}[{n}]") for n, (key, item) in enumerate(value.items(), 1)}
        items = self(value, [inner], place)
        refuse(all(a < b for a, b in zip(items, items[1:])), "sequence", "the values do not ascend", place)
        return items


# --- The reader ---


def parse(raw: bytes, place: str) -> Any:
    def constant(_: str) -> None:
        raise ValueError
    try:
        return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object, parse_constant=constant)
    except (ValueError, RecursionError):  # Neither the text nor a name of it is repeated: it can be private.
        raise EvidenceRefusal("malformed_json", "invalid JSON, or a member that stands twice", place) from None


class Evidence:
    """The checked records of one unit: `rows` gives a list, `table` the same rows by their key, `find` one of them."""

    def __init__(self, manifest: Row) -> None:
        self.unit, self.attempt, self.session = manifest.unit, manifest.attempt, manifest.session
        self.sessions = (manifest.session, *manifest.extra_sessions)
        self.expected, self.fixture = manifest.expected, manifest.fixture
        self.names = {writer: spec.file for writer, spec in manifest.files.items()}
        self.sections: dict[tuple[str, str], Any] = {}

    def place(self, writer: str, section: str) -> str:
        return f"{self.names.get(writer, f'the missing file of {writer}')}:{section}"

    def rows(self, writer: str, section: str) -> Any:
        """A section: its rows in order, or its one record."""
        prove((writer, section) in self.sections, f"{writer}.{section} is missing", self.place(writer, section))
        return self.sections[writer, section]

    @cache
    def _table(self, writer: str, section: str) -> dict[Any, Row]:
        names = SECTIONS[writer][section].key.split()
        return {key_of(row, names): row for row in self.sections[writer, section]}

    def table(self, writer: str, section: str) -> dict[Any, Row]:
        self.rows(writer, section)
        return self._table(writer, section)

    def find(self, writer: str, section: str, *key: Any) -> Row:
        """The row with this key. The checker owes an answer for each state, word and piece that a condition asks for."""
        row = self.table(writer, section).get(key if len(key) > 1 else key[0])
        prove(row is not None, f"{writer}.{section} has no row for this key", self.place(writer, section))
        return row


def key_of(row: Row, names: list[str]) -> Any:
    values = tuple(getattr(row, name) for name in names)
    return values if len(values) > 1 else values[0]


def read_manifest(root: Path, manifest_sha256: str) -> Row:
    path = root / "manifest.json"
    refuse(path.is_file(), "missing_file", "the evidence folder has no manifest", "manifest.json")
    raw = path.read_bytes()
    refuse(hashlib.sha256(raw).hexdigest() == manifest_sha256, "digest_mismatch",
           "this is not the manifest that the driver sealed", "manifest.json")
    value = parse(raw, "manifest.json")
    unit = value.get("unit") if type(value) is dict else None
    manifest = Shaper((), unit if type(unit) is str else "")(value, MANIFEST, "manifest.json")
    refuse(manifest.format == EVIDENCE_FORMAT, "bad_format", f"the format is not {EVIDENCE_FORMAT}", "manifest.json.format")
    sessions = (manifest.session, *manifest.extra_sessions)
    refuse(len(set(sessions)) == len(sessions), "doubled", "a session is declared twice", "manifest.json.extra_sessions")
    refuse(manifest.files.keys() <= {*WRITERS, FEEL}, "unknown_field", "a file of an unknown writer", "manifest.json.files")
    names = ["manifest.json", *(spec.file for spec in manifest.files.values())]
    refuse(all(re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9._-]*", name) for name in names), "bad_value",
           "a file name is one plain segment", "manifest.json.files")
    refuse(len({name.lower() for name in names}) == len(names), "doubled", "two writers name one file", "manifest.json.files")
    refuse({entry.name for entry in root.iterdir()} <= set(names), "unknown_file",
           "the folder holds something that the manifest does not name", "manifest.json.files")
    return manifest


def read_file(root: Path, spec: Row) -> Any:
    """The parsed content of a declared file. It is read once: the bytes that are hashed are the bytes that are parsed."""
    try:
        raw = (root / spec.file).read_bytes()
    except FileNotFoundError:
        raise Unproven("a declared file is missing", spec.file) from None
    except OSError:
        raise EvidenceRefusal("missing_file", "the file cannot be read", spec.file) from None
    refuse(hashlib.sha256(raw).hexdigest() == spec.sha256, "digest_mismatch", "the bytes are not the declared ones", spec.file)
    return parse(raw, spec.file)


def read_header(doc: Any, writer: str, name: str, manifest: Row, shaper: Shaper) -> None:
    refuse(type(doc) is dict, "bad_type", "an object belongs here", name)
    refuse(doc.keys() >= HEADER.keys(), "missing_field", "the header is not complete", name)
    header = shaper({key: doc[key] for key in HEADER}, HEADER, name)
    refuse(header.format == WRITER_FORMAT, "bad_format", f"the format is not {WRITER_FORMAT}", f"{name}.format")
    refuse((header.writer, header.unit, header.attempt, header.session) == (writer, manifest.unit, manifest.attempt,
                                                                           manifest.session),
           "foreign_evidence", "the file belongs to another writer, unit, attempt or session", name)


def read_rows(items: Any, schema: Rows, timed: bool, place: str, shaper: Shaper) -> tuple[Row, ...]:
    refuse(type(items) is list, "bad_type", "a list belongs here", place)
    full = {"seq": "id", **({"at": "count"} if timed else {}), **schema.row}
    rows, seen, last = [], set(), 0
    for n, item in enumerate(items, 1):
        row = shaper(item, full, f"{place}[{n}]")
        row.where = f"{place}[{n}]"
        refuse(row.seq == n, "sequence", "the rows are not numbered from 1 without a gap", row.where)
        if timed:
            refuse(row.at >= last, "sequence", "the clock goes back", row.where)
            last = row.at
        if schema.key:
            key = key_of(row, schema.key.split())
            refuse(key not in seen, "doubled", "a second row with the same key", row.where)
            seen.add(key)
        rows.append(row)
    return tuple(rows)


def read_evidence(root: Path, manifest: Row) -> Evidence:
    """All records, checked. What is missing is reported only after everything that is there was found to be well formed."""
    ev, gaps = Evidence(manifest), []
    shaper = Shaper(ev.sessions, ev.unit)
    for writer in WRITERS:
        if writer not in manifest.files:
            gaps.append(Unproven(f"there is no file of writer {writer}", "manifest.json.files"))
            continue
        name = manifest.files[writer].file
        try:
            doc = read_file(root, manifest.files[writer])
        except Unproven as gap:
            gaps.append(gap)
            continue
        read_header(doc, writer, name, manifest, shaper)
        refuse(doc.keys() <= {*HEADER, "counts", *SECTIONS[writer]}, "unknown_field", "an unknown section", name)
        refuse("counts" in doc, "missing_field", "missing: counts", name)
        counts = shaper(doc["counts"], ("map", "count"), f"{name}.counts")
        lists = {section for section, schema in SECTIONS[writer].items() if type(schema) is Rows}
        refuse(counts.keys() <= lists, "unknown_field", "a count of an unknown list", f"{name}.counts")
        for section, schema in SECTIONS[writer].items():
            place = f"{name}:{section}"
            if section not in doc:
                if section in counts:
                    gaps.append(Unproven("the writer counted this list, and it is missing", place))
                continue
            if type(schema) is not Rows:
                row = shaper(doc[section], {"at": "count", **schema}, place)
                row.where = place
                ev.sections[writer, section] = row
                continue
            rows = read_rows(doc[section], schema, writer in TIMED, place, shaper)
            ev.sections[writer, section] = rows
            if section not in counts:
                gaps.append(Unproven("the writer did not say how many rows it wrote", place))
            elif len(rows) < counts[section]:
                gaps.append(Unproven(f"the writer wrote {counts[section]} rows, and {len(rows)} are here", place))
            else:
                refuse(len(rows) == counts[section], "contradiction", "more rows than the writer wrote", place)
    if gaps:
        raise gaps[0]
    return ev


# --- The chain ---


@cache
def undo_classes() -> dict[str, str]:
    return {row["id"]: row["undo"] for row in json.loads(TABLE_PATH.read_bytes())["commands"]}


def history_of(action: Row) -> str | None:
    """The history that a new action enters. A workspace row goes by its undo class; a row that the table does not have, as
    the draft and tool rows, counts as `workspace`; and one that wrote no record enters neither."""
    if action.kind != "workspace":
        return "move"
    found = undo_classes().get(action.row, "workspace")
    return {"workspace": "move", "layout": "layout"}.get(found) if action.records else None


class Histories:
    """The undo and the redo stack of both histories, followed action by action as the command layer keeps them
    (`follow_history` in rust/c600-command/src/layer.rs)."""

    def __init__(self) -> None:
        self.stacks: dict[str, tuple[list[Row], list[Row]]] = {"move": ([], []), "layout": ([], [])}

    def take(self, action: Row) -> None:
        action.step = None
        if action.kind in STEPS:
            action.history = "layout" if action.row in LAYOUT_STEPS else "move"
            undo, redo = self.stacks[action.history]
            source, goal = (undo, redo) if action.kind == "undo" else (redo, undo)
            refuse(source and source[-1].order == action.target, "contradiction",
                   "the target is not the next step of its history", action.where)
            action.step = source.pop()
            goal.append(action.step)
            return
        refuse(action.target is None, "contradiction", "only an undo or a redo has a target", action.where)
        action.history = history_of(action)
        for name, stacks in self.stacks.items():
            if name != action.history:
                for stack in stacks:
                    self.cut(stack, set(action.records))
        if action.history:
            undo, redo = self.stacks[action.history]
            undo.append(action)
            redo.clear()

    @staticmethod
    def cut(stack: list[Row], names: set[str]) -> None:
        """A write takes out of the other history, from the top, each action that wrote one of the same records, and what
        that action wrote joins the cut for those beneath it (`cut_stack`, same file)."""
        kept = []
        for action in reversed(stack):
            wrote = set(action.records) if action.kind in RECORD_KINDS else set()
            if wrote & names:
                names |= wrote
            else:
                kept.append(action)
        stack[:] = reversed(kept)

    def position(self, name: str) -> Row:
        undo, redo = self.stacks[name]
        return Row(cursor=len(undo), length=len(undo) + len(redo), undo=undo[-1].order if undo else None,
                   redo=redo[-1].order if redo else None)


def snap(full: Row) -> Row:
    return Row(**{name: getattr(full, name) for name in SNAP})


class Chain:
    """The one timeline of a unit. Every link is checked here, and the conditions only read it.

    - `sessions[id]` has `openings`, `actions`, `prepared` (how many actions the start state holds) and `snapshots`, the
      state, the locks and both histories after each number of actions.
    - An action has `history`, `domain`, `step` (the action that an undo or redo takes), `new` and `receipt`.
    - A receipt has `press` (its input), `actions` and `drawn` (the preview it commits).
    - An input has `decision`, and a screen has `frame`, `usable` and `deliveries`.
    """

    def __init__(self, ev: Evidence) -> None:
        self.ev, self.unit, self.fixture = ev, ev.unit, ev.fixture
        self.faults: list[tuple[str, str]] = []  # Where the journal disagrees with a replay, for G2.
        self.join_launches()
        self.join_sessions()
        for session in self.sessions.values():
            self.follow_journal(session)
            self.join_openings(session)
        self.join_inputs()
        self.join_previews()
        self.join_receipts()
        self.join_screens()
        self.join_adoptions()
        self.main = self.sessions[ev.session]

    # Launches, sessions and openings.

    def join_launches(self) -> None:
        ends, self.launches = dict(self.ev.table("O", "process_exits")), self.ev.rows("R", "launches")
        prove(self.launches, "no launch is recorded", self.ev.place("R", "launches"))
        last = self.ev.rows("O", "preflight").at
        for n, launch in enumerate(self.launches, 1):
            refuse(launch.launch == n, "sequence", "the launches are not numbered in their order", launch.where)
            launch.end = ends.pop(n, None)
            prove(launch.end, "this launch has no process end", launch.where)
            refuse(last <= launch.at <= launch.end.at, "sequence", "a launch lies outside its time", launch.where)
            last = launch.end.at
        refuse(not ends, "dangling", "a process end of no launch", self.ev.place("O", "process_exits"))
        for writer, section in (("R", "openings"), ("R", "closings"), ("R", "receipts"), ("R", "previews"),
                                ("R", "adoptions"), ("R", "frames"), ("R", "presented"), ("V", "presentations"),
                                ("I", "events")):
            for row in self.ev.rows(writer, section):
                refuse(row.launch <= len(self.launches), "dangling", "a launch that is not recorded", row.where)
                launch = self.launches[row.launch - 1]
                refuse(launch.at <= row.at <= launch.end.at, "sequence", "a record lies outside its launch", row.where)

    def join_sessions(self) -> None:
        self.sessions, journal = {}, self.ev.table("J", "sessions")
        openings, actions = defaultdict(list), defaultdict(list)
        for opening in self.ev.rows("R", "openings"):
            openings[opening.session].append(opening)
        for action in self.ev.rows("J", "actions"):
            actions[action.session].append(action)
        for name in self.ev.sessions:
            prove(name in journal, "a declared session is not in the journal", self.ev.place("J", "sessions"))
            session = self.sessions[name] = journal[name]
            session.openings, session.actions = openings[name], actions[name]
            prove(session.openings, "a declared session was never opened", session.where)
            refuse((session.parent is None) == (name == self.ev.session) and session.parent != name, "contradiction",
                   "the unit's own session has no parent, and every other one has", session.where)
        refuse(self.sessions[self.ev.session].profile == "solving", "contradiction",
               "the unit's own session is a solve", self.sessions[self.ev.session].where)

    def follow_journal(self, session: Row) -> None:
        """Replays the journal from its first state: the order, the states, both histories and the puzzle's domain."""
        replay, actions = self.ev.find("C", "replay", session.session), session.actions
        prove(len(replay.actions) >= len(actions), "the replay ends before the journal", replay.where)
        refuse(len(replay.actions) == len(actions), "contradiction", "the replay has more actions than the journal", replay.where)
        if replay.genesis != session.genesis:
            self.faults.append(("the replay starts at another state", replay.where))
        first = session.openings[0]
        histories, state, domain = Histories(), session.genesis, "labels"
        session.snapshots = [Row(digest=state, locks=() if first.entries else first.snapshot.locks,
                                 move_history=histories.position("move"), layout_history=histories.position("layout"))]
        for order, (action, again) in enumerate(zip(actions, replay.actions), 1):
            refuse(action.order == again.order == order, "sequence", "the journal's order has a gap", action.where)
            refuse(action.pre == state, "discontinuity", "it does not start where the action before it ended", action.where)
            prove(action.partial is not None or action.row != PARTIAL, "the entry that this partial undo enters is missing",
                  action.where)
            refuse(action.partial is None or action.row == PARTIAL and action.partial < order, "contradiction",
                   "only a partial undo enters an entry, and an earlier one", action.where)
            action.receipt, action.before = None, domain
            histories.take(action)
            state, step = action.post, action.step
            domain = {"crossing": "poses", "exit": "labels", "jumble_move": "poses", "jumble_word": "poses",
                      "undo": step and step.before, "redo": step and step.domain}.get(action.kind, domain)
            action.domain = domain
            if (again.pre, again.post, again.literal, again.domain) != (action.pre, action.post, action.literal, domain):
                self.faults.append(("an independent replay gives another state, word or domain", action.where))
            moved = step.pre != step.post if step else action.kind not in STILL_KINDS
            back = step and (step.pre if action.kind == "undo" else step.post)
            if not moved and action.pre != action.post or moved and step and action.post != back:
                self.faults.append(("the action does not lead to the state that its kind leads to", action.where))
            session.snapshots.append(Row(digest=state, locks=action.orbits, move_history=histories.position("move"),
                                         layout_history=histories.position("layout")))
        if replay.head != state:
            self.faults.append(("the replay ends at another state", replay.where))

    def join_openings(self, session: Row) -> None:
        """Every opening shows the journal's state, and the actions up to the next one belong to its epoch."""
        name, first = session.session, session.openings[0]
        session.prepared = first.entries
        known = self.ev.find("C", "prepared", name).count
        if name == self.ev.session:
            refuse((self.fixture.prepared, self.fixture.start_digest, self.fixture.locks)
                   == (first.entries, first.snapshot.digest, first.snapshot.locks), "contradiction",
                   "the program did not open the sealed start state", first.where)
        refuse(known == first.entries, "contradiction", "the checker counts other prepared actions", first.where)
        closings, last = self.ev.table("R", "closings"), None
        for n, opening in enumerate(session.openings):
            closing = opening.closing = closings.get((name, opening.epoch))
            prove(closing, "this opening has no closing", opening.where)
            refuse(closing.launch == opening.launch and closing.at >= opening.at, "contradiction",
                   "a closing before its opening, or in another launch", closing.where)
            refuse(last is None or opening.epoch > last.epoch and opening.at >= last.closing.at
                   and opening.entries >= last.entries, "sequence", "the openings of a session overlap or go back", opening.where)
            following = session.openings[n + 1:n + 2]
            opening.until = following[0].entries if following else len(session.actions)
            prove(opening.entries <= opening.until <= len(session.actions), "the journal ends before this opening", opening.where)
            for snapshot, count, place in ((opening.snapshot, opening.entries, opening.where),
                                           (closing.snapshot, opening.until, closing.where)):
                refuse(snap(snapshot) == session.snapshots[count], "contradiction",
                       "the state, the locks or a history is not the journal's", place)
            for action in session.actions[opening.entries:opening.until]:
                refuse(action.epoch == opening.epoch, "contradiction", "an action of another epoch", action.where)
            opening.done, last = opening.entries, opening
        for action in session.actions:
            action.new = action.order > session.prepared
            refuse(action.new or action.epoch <= first.epoch, "contradiction", "a prepared action of a later epoch", action.where)
        refuse(sum(row.session == name for row in self.ev.rows("R", "closings")) == len(session.openings), "dangling",
               "a closing of no opening", first.where)

    def window(self, row: Row) -> Row:
        """The opening within which a record of the host lies."""
        for opening in self.sessions[row.session].openings:
            if (opening.launch, opening.epoch) == (row.launch, getattr(row, "epoch", opening.epoch)) \
                    and opening.at <= row.at <= opening.closing.at:
                return opening
        raise EvidenceRefusal("dangling", "this session was not open then", row.where)

    # Inputs, previews and receipts.

    def join_inputs(self) -> None:
        """Each input belongs to exactly one decision of the driver, which came before it."""
        events, deliveries = self.ev.rows("I", "events"), self.ev.rows("O", "deliveries")
        for event in events:
            self.window(event)
            event.decision, event.used = None, []
        last_input = last_delivery = 0
        for decision in self.ev.rows("O", "decisions"):
            seen = decision.delivery or 0
            refuse(last_delivery <= seen <= len(deliveries) and (not seen or deliveries[seen - 1].at <= decision.at),
                   "contradiction", "a decision after a delivery that had not come", decision.where)
            last_delivery = seen
            for n in decision.inputs:
                refuse(last_input < n <= len(events), "sequence", "an input that is unknown, doubled or out of order",
                       decision.where)
                refuse(events[n - 1].at >= decision.at, "sequence", "an input before its decision", events[n - 1].where)
                events[n - 1].decision, last_input = decision, n
        for event in events:
            prove(event.decision, "an input that no decision of the driver holds", event.where)

    def join_previews(self) -> None:
        self.previews = self.ev.table("R", "previews")
        for preview in self.previews.values():
            self.window(preview)
            preview.screens = []

    def instance(self, row: Row, ref: Row) -> Row:
        """The one preview that a record names, of its own launch, session and epoch."""
        preview = self.previews.get((row.launch, row.session, row.epoch, ref.preview, ref.generation))
        refuse(preview is not None, "dangling", "a preview that the host did not make here", row.where)
        refuse(preview.at <= row.at, "sequence", "a preview is named before it was made", row.where)
        return preview

    def join_receipts(self) -> None:
        """Each journal action after the start state has one receipt, in the journal's order, with its command; each receipt
        starts where the last one ended; and one that names an input names one with the same command."""
        events, self.receipts = self.ev.rows("I", "events"), self.ev.rows("R", "receipts")
        openers = {opening.receipt: opening for opening in self.ev.rows("R", "openings") if opening.receipt is not None}
        commands = set()
        for receipt in self.receipts:
            opening, session = self.window(receipt), self.sessions[receipt.session]
            receipt.opening, receipt.press, receipt.actions = opening, None, []
            receipt.drawn = self.instance(receipt, receipt.preview) if receipt.preview else None
            if receipt.command is not None:
                refuse((receipt.session, receipt.command) not in commands, "doubled", "a second receipt of one command",
                       receipt.where)
                commands.add((receipt.session, receipt.command))
            prove(receipt.outcome != "unknown", "the host does not know this command's outcome", receipt.where)
            prove(receipt.outcome != "refused" or receipt.code, "a refusal without its reason", receipt.where)
            refuse(receipt.outcome != "committed" or not receipt.code, "contradiction", "a commit with a reason against it",
                   receipt.where)
            if receipt.input is not None:
                refuse(receipt.input <= len(events), "dangling", "an input that is not recorded", receipt.where)
                receipt.press = press = events[receipt.input - 1]
                refuse((press.launch, press.session, press.row) == (receipt.launch, receipt.session, receipt.row)
                       and press.at <= receipt.at, "contradiction", "its input is another command, or came later", receipt.where)
                press.used.append(receipt)
            if receipt.before != session.snapshots[opening.done]:
                prove(receipt.before not in session.snapshots[opening.done:opening.until + 1], "a journal action has no receipt",
                      receipt.where)
                raise EvidenceRefusal("contradiction", "it does not start where the receipt before it ended", receipt.where)
            opened = openers.pop(receipt.seq, None)
            refuse((opened is not None) == (receipt.row in OPENERS and receipt.outcome == "committed"), "contradiction",
                   "a session opens by the receipt of its own command", receipt.where)
            if opened or receipt.outcome != "committed":
                refuse(not receipt.entries, "contradiction", "this receipt has no journal entry", receipt.where)
                receipt.changed = receipt.after != receipt.before
                refuse(not receipt.changed or receipt.outcome in ("refused", "cancelled"), "contradiction",
                       "a change without a journal entry", receipt.where)
                refuse(opened is None or opened.at >= receipt.at and opened.launch == receipt.launch, "sequence",
                       "a session opened before its command", receipt.where)
                continue
            receipt.changed = True
            first, count = opening.done + 1, len(receipt.entries)
            refuse(count, "contradiction", "a committed command without a journal entry", receipt.where)
            prove(receipt.entries[0] <= first, "a journal action has no receipt", receipt.where)
            refuse(receipt.entries == tuple(range(first, first + count)) and first + count - 1 <= opening.until, "contradiction",
                   "its entries are not the next ones of the journal", receipt.where)
            receipt.actions = session.actions[first - 1:first - 1 + count]
            for step, action in enumerate(receipt.actions, 1):
                name = receipt.command if count == 1 and action.command == receipt.command else f"{receipt.command}#{step}/{count}"
                refuse((action.command, action.row) == (name, receipt.row), "contradiction",
                       "the journal has another command for this entry", receipt.where)
                action.receipt = receipt
            opening.done += count
            refuse(receipt.after == session.snapshots[opening.done], "contradiction",
                   "it does not end at the journal's state", receipt.where)
        refuse(not openers, "dangling", "an opening by a receipt that is not there", self.ev.place("R", "openings"))
        for session in self.sessions.values():
            for action in session.actions:
                prove(action.receipt or not action.new, "a journal action has no receipt", action.where)
        for event in events:
            prove(event.used or event.row is None, "the command of this input has no receipt", event.where)

    def receipt(self, row: Row, command: str | None = None) -> Row:
        """The receipt that a record names, of its own session and before it, and of `command` where only that one makes such a
        record."""
        refuse(row.receipt is not None and row.receipt <= len(self.receipts), "dangling", "a receipt that is not recorded",
               row.where)
        found = self.receipts[row.receipt - 1]
        refuse(getattr(row, "session", found.session) == found.session and command in (None, found.row) and found.at <= row.at,
               "contradiction", "a receipt of another session or command, or a later one", row.where)
        return found

    # Frames, screens and adopted states.

    def join_screens(self) -> None:
        frames, presented, names = self.ev.table("R", "frames"), self.ev.table("R", "presented"), list(FRAME)
        for key, row in presented.items():
            refuse(key in frames and frames[key].at <= row.at, "dangling", "a presented frame that was not drawn before",
                   row.where)
        for frame in frames.values():
            self.window(frame)
            frame.presented, frame.screen = presented.get(key_of(frame, names)), None
        self.screens = self.ev.rows("V", "presentations")
        for screen in self.screens:
            frame = screen.frame_row = frames.get(key_of(screen, names))
            refuse(frame, "dangling", "a presentation of a frame that the host did not draw", screen.where)
            frame.screen, screen.deliveries = screen, []
            screen.session, screen.epoch = frame.session, frame.epoch
            screen.usable = bool(frame.presented) and screen.visible and not screen.clipped and not screen.occluded
            refuse(screen.at >= (frame.presented or frame).at, "sequence", "a presentation before its frame", screen.where)
            screen.drawn = None
            if screen.preview:
                screen.drawn = self.instance(screen, screen.preview)
                refuse(all(getattr(screen.preview, name) == getattr(screen.drawn, name) for name in WORD), "contradiction",
                       "the screen shows another word than the host's preview of this number", screen.where)
                screen.drawn.screens.append(screen)
        for delivery in self.ev.rows("O", "deliveries"):
            for n in delivery.presentations:
                refuse(1 <= n <= len(self.screens) and self.screens[n - 1].at <= delivery.at, "dangling",
                       "a delivery of a presentation that was not there", delivery.where)
                self.screens[n - 1].deliveries.append(delivery.seq)

    def join_adoptions(self) -> None:
        """The display adopts the state of each opening and of each receipt that changed it; a frame shows the state of its
        engine revision."""
        due = {("opening", o.session, o.epoch): o for session in self.sessions.values() for o in session.openings}
        due |= {("receipt", r.seq): r for r in self.receipts if r.actions and r.before.digest != r.after.digest}
        self.adoptions, revisions, last = self.ev.rows("R", "adoptions"), {}, (0, 0)
        for adoption in self.adoptions:
            opening = self.window(adoption)
            refuse((adoption.launch, adoption.engine_revision) > last, "sequence", "the engine revisions go back", adoption.where)
            last = adoption.launch, adoption.engine_revision
            if adoption.receipt is None:
                key, state, since = ("opening", adoption.session, adoption.epoch), opening.snapshot.digest, opening.at
            else:
                receipt = self.receipt(adoption)
                refuse(receipt.opening is opening, "contradiction", "a receipt of another epoch", adoption.where)
                key, state, since = ("receipt", receipt.seq), receipt.after.digest, receipt.at
            refuse(due.pop(key, None), "doubled", "a second adoption, or one of nothing new", adoption.where)
            refuse((adoption.state_digest, since <= adoption.at) == (state, True), "contradiction",
                   "the display adopts another state than the host answered, or adopts it before", adoption.where)
            adoption.frames, revisions[last] = [], adoption
        for row in due.values():
            raise Unproven("the display's adoption of this state is not recorded", row.where)
        for frame in self.ev.rows("R", "frames"):
            adoption = frame.adoption = revisions.get((frame.launch, frame.engine_revision))
            refuse(adoption and (adoption.session, adoption.epoch) == (frame.session, frame.epoch) and adoption.at <= frame.at,
                   "dangling", "a frame of a state that was not adopted before", frame.where)
            adoption.frames.append(frame)
            if frame.screen:
                frame.screen.state = adoption.state_digest

    # What the conditions ask.

    def action(self, row: Row) -> Row:
        """The journal action that wrote a macro or a filter."""
        actions = self.sessions[row.session].actions
        refuse(row.order <= len(actions), "dangling", "an action that is not in the journal", row.where)
        return actions[row.order - 1]

    def new(self, session: Row | None = None) -> list[Row]:
        return [action for action in (session or self.main).actions if action.new]

    def turns(self, session: Row | None = None) -> list[Row]:
        """The new actions that changed the puzzle's state, undo and redo included."""
        return [action for action in self.new(session) if action.pre != action.post]

    def survives(self, action: Row) -> bool:
        """Whether an action still stands at the end of its history."""
        standing = set()
        for other in self.sessions[action.session].actions:
            if other.history == action.history:
                if other.kind == "undo":
                    standing.discard(other.target)
                else:
                    standing.add(other.target or other.order)
        return action.order in standing

    def seen(self, screen: Row, until: Row | None = None) -> bool:
        """Whether the solver was given a readable screen, and with `until`, a decision or the finish, before that."""
        return screen.usable and any(until is None or n <= (until.delivery or 0) for n in screen.deliveries)

    def shown(self, session: Row | None = None) -> list[Row]:
        """The screens that the solver was given, of one session or of all."""
        return [screen for screen in self.screens
                if self.seen(screen) and (session is None or screen.session == session.session)]

    def seen_preview(self, receipt: Row) -> str | None:
        """What is wrong with the preview behind a commit; None if the solver saw this very word and its whole effect first."""
        preview, action = receipt.drawn, receipt.actions[-1]
        if preview is None:
            return "the commit is bound to no preview"
        if preview.base != receipt.before.digest or preview.literal != action.literal:
            return "the preview is of another state or another word than the commit"
        if preview.effect != self.ev.find("C", "words", preview.literal).effect:
            return "the preview's effect is not the kernel's"
        if preview.replaced_at is not None and preview.replaced_at < receipt.at:
            return "the preview had been replaced"
        if not any(screen.preview.omitted == 0 and self.seen(screen, receipt.press.decision) for screen in preview.screens):
            return "the preview's whole effect was not before the solver when they decided"
        return None


# --- The result ---


FEEL_NOTE = "The notes are an estimate of a person's; the numbers are measured."
NO_FEEL = {"complete": False, "missing": "no report on the feel was handed in"}


def feel_form(form: Any, place: str) -> dict[str, Any]:
    """The part on how the program feels to somebody who has just opened it. Every unit owes it, and it changes no verdict:
    what is missing or wrong in it leaves the report incomplete (k2-first-feel.md, sections 4 and 5)."""
    try:
        report = Shaper((), "")(form, FEEL_FORM, place)
        prove(sorted(row.measure for row in report.measures) == sorted(FEEL_MEASURES), "each measure stands there once", place)
        prove({row.moment for row in report.notes} >= {"entry", "task", "end"}, "notes after the entry, the task and the end", place)
        prove(report.keep, "what feels right already and must not change", place)
        prove(max(len(report.suggestions), len(report.second_reader)) <= 10, "at most ten suggestions of each reader", place)
    except (EvidenceRefusal, Unproven) as gap:
        return {"complete": False, "missing": f"{gap.message} ({gap.place})"}
    return {"complete": True, "note": FEEL_NOTE, "report": form}


def feel_report(root: Path, manifest: Row, chain: Chain | None) -> dict[str, Any]:
    measured = {"measured_by_the_judge": chain and feel_numbers(chain)}
    if FEEL not in manifest.files:
        return NO_FEEL | measured
    spec = manifest.files[FEEL]
    try:
        doc = read_file(root, spec)
        read_header(doc, FEEL, spec.file, manifest, Shaper((), manifest.unit))
    except (EvidenceRefusal, Unproven) as gap:
        return {"complete": False, "missing": f"{gap.message} ({gap.place})"} | measured
    return feel_form({key: value for key, value in doc.items() if key not in HEADER}, spec.file) | measured


def feel_numbers(chain: Chain) -> dict[str, Any]:
    """The measures of k2-first-feel.md, section 3, that the chain itself holds, in milliseconds and cut down."""
    turns = [r for r in chain.receipts if r.press and r.before.digest != r.after.digest and r.actions]
    waits = []
    for adoption in chain.adoptions:
        receipt = adoption.receipt and chain.receipt(adoption)
        first = min((frame.presented.at for frame in adoption.frames if frame.presented), default=None)
        if receipt and receipt.press and first is not None:
            waits.append((first - receipt.press.at) // 1_000_000)
    return {"ms_to_first_own_turn": (turns[0].at - chain.launches[0].at) // 1_000_000 if turns else None,
            "ms_from_input_to_first_answer": {"longest": max(waits), "middle": sorted(waits)[len(waits) // 2]} if waits else None,
            "refused": sum(r.outcome == "refused" for r in chain.receipts),
            "ways_back": sum(any(a.kind == "undo" for a in r.actions) for r in chain.receipts),
            "inputs": len(chain.ev.rows("I", "events"))}


def score_unit(folder: Path | str, manifest_sha256: str) -> dict[str, Any]:
    """Reads one unit's evidence, builds its chain, asks every condition, and returns one structured result."""
    import played_tasks

    root, result = Path(folder), {"format": RESULT_FORMAT, "manifest_sha256": manifest_sha256}
    refused = {"verdict": "refused", "passed": False, "rows": [], "observed": []}
    try:
        manifest = read_manifest(root, manifest_sha256)
    except EvidenceRefusal as refusal:
        return result | refused | {"refusal": vars(refusal), "first_feel": None, "complete": False}
    result |= {"unit": manifest.unit, "attempt": manifest.attempt}
    chain = None
    try:
        chain = Chain(read_evidence(root, manifest))
        rows = [row.answer(chain) for row in played_tasks.rows_for_unit(manifest.unit)]
        observed = played_tasks.observations(chain)
    except EvidenceRefusal as refusal:
        return result | refused | {"refusal": vars(refusal), "first_feel": feel_report(root, manifest, None), "complete": False}
    except Unproven as gap:
        rows = [row.without_chain(gap) for row in played_tasks.rows_for_unit(manifest.unit)]
        observed = []
    statuses = {row["status"] for row in rows}
    verdict = "failed" if FAILS in statuses else "passed" if statuses == {HOLDS} else NOT_PROVABLE
    feel = feel_report(root, manifest, chain)
    return result | {"verdict": verdict, "passed": verdict == "passed", "rows": rows, "observed": observed,
                     "first_feel": feel, "complete": feel["complete"]}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Score one played unit. Exit 0: passed, and its report is complete; "
                                                 "1: not passed; 3: passed, and the part on the feel is missing.")
    parser.add_argument("evidence", type=Path)
    parser.add_argument("--manifest-sha256", required=True, help="the digest that the driver printed when it sealed the folder")
    args = parser.parse_args(argv)
    result = score_unit(args.evidence, args.manifest_sha256)
    print(json.dumps(result, indent=2))
    return 1 if not result["passed"] else 0 if result["complete"] else 3


if __name__ == "__main__":
    raise SystemExit(main())
