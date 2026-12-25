"""Strict evidence reader and runner for K2 played short tasks (K2-J03, K2-J04, K2-J05).

Reads one unit's closed evidence folder without writing to it, verifies manifest, file digests,
strict schemas, contiguous numbering, unit/session scope and cross-writer consistency, then runs
the unit's mandatory rows (common G1..G8 plus M{n}.*) and separate observations from played_tasks.

Any structural damage (missing file, wrong digest, unknown field, sequence gap/repeat/reorder,
foreign unit/session, or writer contradiction) is a refusal, never a pass. Any writer that the
program does not produce yet yields "not provable", never a guess. A unit passes only if every
mandatory row holds. Standard library only.
"""
from __future__ import annotations

import dataclasses
import hashlib
import json
import re
import sys
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
TASKS_PATH = HERE / "tasks.json"

EVIDENCE_FORMAT = "m600-k2-evidence/1"
WRITER_FORMAT = "m600-k2-writer/1"
WRITERS = ("J", "R", "V", "I", "O", "C")
UNITS = tuple(f"M{n}" for n in range(1, 12))
HEX64 = re.compile(r"^[0-9a-f]{64}$")
EVENT_RE = re.compile(r"^e(0|[1-9][0-9]*)$")

STATUS_HOLDS = "holds"
STATUS_FAILS = "fails"
STATUS_NOT_PROVABLE = "not provable"
VALID_STATUSES = (STATUS_HOLDS, STATUS_FAILS, STATUS_NOT_PROVABLE)

ACTION_KINDS = frozenset({
    "commit", "undo", "redo", "partial_undo", "protection", "workspace",
    "record", "policy", "crossing", "jumble_move", "jumble_word", "exit",
})
HISTORIES = frozenset({"move", "layout", "workspace"})
OUTCOMES = frozenset({"committed", "no_effect", "refused", "cancelled", "unknown"})
CHOICE_ORIGINS = frozenset({"solver", "program_auto", "preselected", "unsolicited"})
INPUT_KINDS = frozenset({"key", "click", "text", "pick", "confirm", "named", "display", "camera"})
MANIFEST_EXPECTED_KEYS = frozenset({
    "build", "model", "kernel", "policy", "menu", "overlay", "display", "gpu", "sample_mode",
})
FIXTURE_KEYS = frozenset({
    "start_digest", "prepared_orders", "practice_prepared_orders", "named", "target_digest",
    "locks", "expected_facts", "sealed_files", "expected_export_head", "expected_import_head",
    "expected_start_labels", "expected_control",
})
HEADER_KEYS = frozenset({"format", "writer", "unit", "attempt", "session"})

# Compact declarative schemas: key -> (type_spec, required).
# Type specs: "str", "str*", "str?", "int1", "int0", "int1?", "int0?", "bool", "bool?",
# "list", "list?", "ints0", "ints1", "dict", "dict?", "strdict", "session", "session?",
# "snap", "snap?", "stack", "nums", "any", or a frozenset of allowed strings (optional with None).
ID_FIELDS: dict[str, tuple[Any, bool]] = {
    **{k: ("str", True) for k in sorted(MANIFEST_EXPECTED_KEYS - {"sample_mode"})},
    "sample_mode": ("bool", True),
}
STACK_FIELDS: dict[str, tuple[Any, bool]] = {
    "cursor": ("int0", True), "length": ("int0", True),
    "undo_target": ("int0?", True), "redo_target": ("int0?", True),
}
SNAP_FIELDS: dict[str, tuple[Any, bool]] = {
    "digest": ("str", True), "locks": ("ints0", True),
    "move_history": ("stack", True), "layout_history": ("stack", True),
    "layout": ("dict?", False), "dirty_documents": ("strdict", False), "preferences": ("dict?", False),
}

# Per-writer section schemas: (kind, seq_key_or_None, fields_or_None).
# kind is "list" (list of typed dicts), "obj" (single typed dict), "map" (session->obj), or "raw" (checked by custom).
SECTIONS: dict[str, dict[str, tuple[str, str | None, dict[str, tuple[Any, bool]] | None]]] = {
    "J": {
        "sessions": ("list", None, {
            "session": ("session", True), "profile": ("str", True), "start_digest": ("str", True),
            "epochs": ("ints1", True), "locks": ("ints0", True), "parent_session": ("session?", False),
        }),
        "actions": ("list", "seq", {
            "seq": ("int1", True), "session": ("session", True), "order": ("int1", True),
            "event": ("str", True), "epoch": ("int1", True), "kind": (ACTION_KINDS, True),
            "history": (HISTORIES, True), "row": ("str", True), "pre": ("str", True), "post": ("str", True),
            "target": ("int1?", True), "literal": ("str*", True), "orbits": ("ints0", True),
            "command": ("str", True), "rotations": ("list?", False), "crossing": ("dict?", False),
            "exit_witness": ("str?", False), "import_digest": ("str?", False),
        }),
        "macros": ("list", None, {
            "revision": ("str", True), "letters": ("list", True), "digest": ("str", True),
            "origin": ("str", True), "order": ("int1", True),
        }),
        "saved_filters": ("list", None, {
            "name": ("str", True), "digest": ("str", True), "predicate": ("dict", True), "order": ("int1", True),
        }),
        "workspace_records": ("list", None, {
            "id": ("str", True), "kind": ("str", True), "digest": ("str", True), "letters": ("list", True),
        }),
    },
    "R": {
        "launches": ("list", "seq", {
            "seq": ("int1", True), "launch": ("int1", True), "session": ("session", True),
            "session_epoch": ("int1", True), "resume_snapshot": ("snap?", False), **ID_FIELDS,
        }),
        "receipts": ("list", "seq", {
            "seq": ("int1", True), "session": ("session", True), "launch": ("int1", True),
            "command": ("str", True), "row": ("str", True), "outcome": (OUTCOMES, True),
            "code": ("str?", True), "input_seq": ("int1?", True), "journal_order": ("int1?", True),
            "preview_id": ("int1?", True), "before": ("snap", True), "after": ("snap", True),
            "choice_origin": (CHOICE_ORIGINS | {None}, False), "chosen_ref": ("any", False),
            "args": ("dict?", False), "partial_target": ("int1?", False), "rollback_steps": ("ints1", False),
            "resolved_macro_revision": ("str?", False), "list_generation": ("int1?", False), "is_list_live": ("bool?", False),
        }),
        "previews": ("list", "seq", {
            "seq": ("int1", True), "preview_id": ("int1", True), "generation": ("int1", True),
            "session": ("session", True), "launch": ("int1", True), "epoch": ("int1", True),
            "base_digest": ("str", True), "literal": ("str*", True), "turns": ("int0", True),
            "setup_bytes": ("str?", False), "macro_revision": ("str?", False), "macro_bytes": ("str?", False),
            "proposal_run_id": ("str?", False), "replaced_by": ("int1?", False),
        }),
        "adoptions": ("list", "seq", {
            "seq": ("int1", True), "unit": ("str", True), "attempt": ("str", True), "launch": ("int1", True),
            "session": ("session", True), "device_epoch": ("int1", True), "surface": ("int1", True),
            "surface_generation": ("int1", True), "engine_revision": ("int1", True), "state_digest": ("str", True),
        }),
        "frames": ("list", "seq", {
            "seq": ("int1", True), "launch": ("int1", True), "device_epoch": ("int1", True),
            "surface": ("int1", True), "surface_generation": ("int1", True), "frame_id": ("int1", True),
            "engine_revision": ("int1", True), "publication_revision": ("int1", True),
        }),
        "presented": ("list", "seq", {
            "seq": ("int1", True), "launch": ("int1", True), "device_epoch": ("int1", True),
            "surface": ("int1", True), "surface_generation": ("int1", True),
            "frame_id": ("int1", True), "display_qpc": ("int1", True),
        }),
        "lists": ("list", "seq", {
            "seq": ("int1", True), "generation": ("int1", True), "kind": ("str", True),
            "session": ("session", True), "live": ("bool", True), "rows": ("list", True),
            "cap": ("int0?", False), "target": ("str?", False),
        }),
        "target_transitions": ("list", "seq", {
            "seq": ("int1", True), "session": ("session", True), "target": ("str?", True),
            "input_seq": ("int1?", True), "origin": (frozenset({"solver", "program"}), True),
        }),
        "recordings": ("list", "seq", {
            "seq": ("int1", True), "recording_id": ("str", True),
            "event": (frozenset({"start", "turn", "stop", "convert"}), True),
            "turn": ("str?", True), "before_digest": ("str", True), "after_digest": ("str", True),
        }),
        "library_loads": ("list", "seq", {
            "seq": ("int1", True), "launch": ("int1", True), "epoch": ("int1", True),
            "macro_revision": ("str", True), "digest": ("str", True),
        }),
        "filters": ("list", "seq", {
            "seq": ("int1", True), "event": (frozenset({"define", "save", "load"}), True),
            "predicate": ("dict", True), "digest": ("str", True), "journal_order": ("int1?", True), "revision": ("int1", True),
        }),
        "practice": ("obj", None, {
            "practice_session": ("session", True), "parent_session": ("session", True),
            "profile": ("str", True), "opening_order": ("int1", True),
            "original_before": ("snap", True), "original_after": ("snap", True),
        }),
        "documents": ("list", "seq", {
            "seq": ("int1", True), "doc_id": ("str", True),
            "event": (frozenset({"edit", "save", "reopen", "close"}), True),
            "digest": ("str", True), "fresh_read": ("bool", True), "dirty": ("bool", True),
        }),
        "compiles": ("list", "seq", {
            "seq": ("int1", True), "doc_id": ("str", True), "source_digest": ("str", True),
            "edition": ("str", True), "passed": ("bool", True), "module_digest": ("str", True),
        }),
        "runs": ("list", "seq", {
            "seq": ("int1", True), "run_id": ("str", True), "kind": (frozenset({"program", "research"}), True),
            "genuine_run": ("bool", True), "module_digest": ("str?", False), "entry": ("str?", False),
            "author_class": ("str?", False), "output_digest": ("str?", False), "claim": ("str?", False),
            "inputs": ("dict?", False), "verdict": ("str?", False), "parent_run_id": ("str?", False),
            "seed": ("int0?", False), "reproduction_answer": ("str?", False),
        }),
        "imports": ("list", "seq", {
            "seq": ("int1", True), "session": ("session", True), "name": ("str", True), "digest": ("str", True),
        }),
        "isolation": ("obj", None, {
            "active_session": ("session", True), "research_grants": ("int0", True),
            "research_preview_slots": ("int0", True), "research_outputs": ("int0", True),
        }),
        "exports": ("list", "seq", {"seq": ("int1", True), "file": ("str", True), "digest": ("str", True)}),
        "log_checks": ("list", "seq", {
            "seq": ("int1", True), "file": ("str", True), "checked_digest": ("str", True),
            "passed": ("bool", True), "error_code": ("str?", True), "receipt_seq": ("int1", True),
        }),
        "checkpoints": ("list", "seq", {
            "seq": ("int1", True), "checkpoint_id": ("str", True), "digest": ("str", True),
            "before_journal_order": ("int1", True), "written_before_import": ("bool", True),
        }),
        "preferences": ("obj", None, {"before": ("dict", True), "after": ("dict", True)}),
        "dirty_documents": ("obj", None, {"before": ("strdict", True), "after": ("strdict", True)}),
        "pre_exit_snapshot": ("obj", None, SNAP_FIELDS),
    },
    "V": {
        "presentations": ("list", "seq", {
            "seq": ("int1", True), "unit": ("str", True), "attempt": ("str", True), "launch": ("int1", True),
            "session": ("session", True), "device_epoch": ("int1", True), "surface": ("int1", True),
            "surface_generation": ("int1", True), "frame_id": ("int1", True), "engine_revision": ("int1", True),
            "confirmed": ("bool", True), "visible": ("bool", True), "clipped": ("bool", True), "occluded": ("bool", True),
            "preview": ("dict?", False), "views": ("list?", False), "facts": ("dict?", False),
            "refusal_reason": ("str?", False), "filter_count": ("dict?", False), "repair_list": ("dict?", False),
            "repair_delta": ("any", False), "report": ("dict?", False), "surface_research_leaks": ("int0?", False),
            "help": ("dict?", False), "density_applied": ("int0?", False), "density_selected": ("int0?", False),
        }),
        "camera_transforms": ("list", "seq", {"seq": ("int1", True), "presentation_seq": ("int1", True), "matrix": ("nums", True)}),
        "selections": ("list", "seq", {
            "seq": ("int1", True), "presentation_seq": ("int1", True), "kind": ("str", True),
            "value": ("any", True), "preselected": ("bool", True), "input_seq": ("int1?", True),
        }),
    },
    "I": {
        "events": ("list", "seq", {
            "seq": ("int1", True), "launch": ("int1", True), "session": ("session", True),
            "kind": (INPUT_KINDS, True), "action": ("str", True), "value": ("any", False),
            "focus": ("str?", False), "journal_order_delta": ("int0?", False),
        }),
        "editor_edits": ("list", "seq", {
            "seq": ("int1", True), "doc_id": ("str", True),
            "op": (frozenset({"insert", "delete"}), True), "pos": ("int0", True), "text": ("str*", True),
        }),
    },
    "O": {
        "preflight": ("obj", None, ID_FIELDS),
        "deliveries": ("list", "seq", {
            "seq": ("int1", True), "unit": ("str", True), "attempt": ("str", True), "launch": ("int1", True),
            "presentation_seq": ("int1", True), "frame_id": ("int1", True), "image_digest": ("str", True),
        }),
        "decisions": ("list", "seq", {"seq": ("int1", True), "after_delivery_seq": ("int0", True), "input_seqs": ("ints1", True)}),
        "process_exits": ("list", "seq", {"seq": ("int1", True), "launch": ("int1", True), "clean_exit": ("bool", True), "after_receipt_seq": ("int0", True)}),
        "finish": ("obj", None, {"seq": ("int1", True), "delivery_seq": ("int0", True), "claims": ("dict", True)}),
    },
    "C": {
        "replay": ("raw", None, None),
        "prepared": ("raw", None, None),
        "refusal_checks": ("list", None, {"receipt_seq": ("int1", True), "unchanged": ("bool", True)}),
        **{k: ("raw", None, None) for k in (
            "expected_facts", "preview_literals", "history_classification", "phase_expansion",
            "positions", "head_digest", "recorded_word", "piece_positions", "layer_members",
            "reconstructed_source", "proposal_expansion", "exact_poses", "expected_repairs",
            "blockers", "reproduction_check", "export_replay", "checkpoint_decode", "history_sources",
        )},
    },
}


class EvidenceRefusal(ValueError):
    """Raised when an evidence folder fails strict validation."""

    def __init__(self, code: str, reason: str, place: str) -> None:
        super().__init__(f"{code} at {place}: {reason}")
        self.code, self.reason, self.place = code, reason, place

    def to_dict(self) -> dict[str, str]:
        return {"code": self.code, "reason": self.reason, "place": self.place}


@dataclasses.dataclass(frozen=True)
class RowResult:
    id: str
    sentence: str
    writers: tuple[str, ...]
    status: str
    reason: str
    place: str

    def to_dict(self) -> dict[str, Any]:
        return {
            "id": self.id, "sentence": self.sentence, "writers": list(self.writers),
            "status": self.status, "reason": self.reason, "place": self.place,
        }


@dataclasses.dataclass(frozen=True)
class Evidence:
    folder: Path
    unit: str
    attempt: str
    session: str
    allowed_sessions: frozenset[str]
    expected: dict[str, Any]
    fixture: dict[str, Any]
    writers: frozenset[str]
    data: dict[str, dict[str, Any]]
    file_names: dict[str, str]

    def get(self, writer: str) -> dict[str, Any] | None:
        return self.data.get(writer)

    def place(self, writer: str, detail: str = "") -> str:
        name = self.file_names.get(writer, f"writer:{writer}")
        return f"{name}:{detail}" if detail else name


def _is_int(v: Any) -> bool:
    return isinstance(v, int) and not isinstance(v, bool)


def _req_dict(v: Any, place: str, allowed: frozenset[str], required: frozenset[str] = frozenset()) -> dict[str, Any]:
    if not isinstance(v, dict):
        raise EvidenceRefusal("bad_type", "expected JSON object", place)
    if extra := sorted(set(v) - allowed):
        raise EvidenceRefusal("unknown_field", f"unknown field(s): {', '.join(extra)}", place)
    if missing := sorted(required - set(v)):
        raise EvidenceRefusal("missing_field", f"missing field(s): {', '.join(missing)}", place)
    return v


def _check_seq(items: list[dict[str, Any]], place: str, key: str = "seq", start: int = 1) -> None:
    nums: list[int] = []
    seen: set[int] = set()
    for idx, row in enumerate(items):
        p = f"{place}[{idx}].{key}"
        num = row.get(key)
        if not _is_int(num) or num < start:
            raise EvidenceRefusal("bad_type", f"expected integer >= {start}", p)
        if num in seen:
            raise EvidenceRefusal("sequence_repeat", f"repeated {key} {num}", p)
        seen.add(num)
        nums.append(num)
    for idx in range(1, len(nums)):
        if nums[idx] < nums[idx - 1]:
            raise EvidenceRefusal("sequence_reorder", f"{key} {nums[idx]} follows {nums[idx - 1]}", f"{place}[{idx}].{key}")
    for idx, num in enumerate(nums):
        expected = start + idx
        if num != expected:
            raise EvidenceRefusal("sequence_gap", f"expected {key} {expected}, got {num}", f"{place}[{idx}].{key}")


def _check_val(val: Any, spec: Any, place: str, allowed_sessions: frozenset[str]) -> None:
    if isinstance(spec, frozenset):
        if val not in spec:
            raise EvidenceRefusal("bad_value", f"unexpected value {val!r}", place)
        return
    if spec == "any":
        return
    if spec.endswith("?") and val is None:
        return
    base = spec.rstrip("?")
    if base == "str":
        if not isinstance(val, str) or not val:
            raise EvidenceRefusal("bad_type", "expected non-empty string", place)
    elif base == "str*":
        if not isinstance(val, str):
            raise EvidenceRefusal("bad_type", "expected string", place)
    elif base in ("int0", "int1"):
        lo = 1 if base == "int1" else 0
        if not _is_int(val) or val < lo:
            raise EvidenceRefusal("bad_type", f"expected integer >= {lo}", place)
    elif base == "bool":
        if not isinstance(val, bool):
            raise EvidenceRefusal("bad_type", "expected boolean", place)
    elif base == "list":
        if not isinstance(val, list):
            raise EvidenceRefusal("bad_type", "expected list", place)
    elif base in ("ints0", "ints1"):
        lo = 1 if base == "ints1" else 0
        if not isinstance(val, list) or not all(_is_int(x) and x >= lo for x in val):
            raise EvidenceRefusal("bad_type", f"expected list of integers >= {lo}", place)
    elif base == "nums":
        if not isinstance(val, list) or not val or not all(isinstance(x, (int, float)) and not isinstance(x, bool) for x in val):
            raise EvidenceRefusal("bad_type", "expected non-empty list of numbers", place)
    elif base == "dict":
        if not isinstance(val, dict):
            raise EvidenceRefusal("bad_type", "expected object", place)
    elif base == "strdict":
        if not isinstance(val, dict) or not all(isinstance(k, str) and isinstance(v, str) for k, v in val.items()):
            raise EvidenceRefusal("bad_type", "expected object mapping str to str", place)
    elif base == "session":
        if not isinstance(val, str) or val not in allowed_sessions:
            raise EvidenceRefusal("foreign_evidence", f"session {val!r} is not part of this unit", place)
    elif base == "stack":
        _check_obj(val, STACK_FIELDS, place, allowed_sessions)
    elif base == "snap":
        _check_obj(val, SNAP_FIELDS, place, allowed_sessions)


def _check_obj(val: Any, schema: dict[str, tuple[Any, bool]], place: str, allowed_sessions: frozenset[str]) -> dict[str, Any]:
    req = frozenset(k for k, (_, r) in schema.items() if r)
    obj = _req_dict(val, place, frozenset(schema), req)
    for k, v in obj.items():
        _check_val(v, schema[k][0], f"{place}.{k}", allowed_sessions)
    return obj


def _validate_writer(writer: str, doc: dict[str, Any], unit: str, attempt: str, allowed: frozenset[str], fname: str) -> None:
    specs = SECTIONS[writer]
    for sec, (kind, seq_key, schema) in specs.items():
        if sec not in doc or doc[sec] is None:
            continue
        p = f"{fname}:{sec}"
        if kind == "obj" and schema is not None:
            _check_obj(doc[sec], schema, p, allowed)
        elif kind == "list" and schema is not None:
            if not isinstance(doc[sec], list):
                raise EvidenceRefusal("bad_type", "expected list", p)
            for idx, row in enumerate(doc[sec]):
                obj = _check_obj(row, schema, f"{p}[{idx}]", allowed)
                if "unit" in schema and obj["unit"] != unit:
                    raise EvidenceRefusal("foreign_evidence", f"record unit {obj['unit']!r} != {unit!r}", f"{p}[{idx}].unit")
                if "attempt" in schema and obj["attempt"] != attempt:
                    raise EvidenceRefusal("foreign_evidence", f"record attempt {obj['attempt']!r} != {attempt!r}", f"{p}[{idx}].attempt")
            if seq_key:
                _check_seq(doc[sec], p, seq_key, 1)

    if writer == "J":
        s_epochs: dict[str, set[int]] = {}
        for idx, s in enumerate(doc.get("sessions", [])):
            sid = s["session"]
            if sid in s_epochs:
                raise EvidenceRefusal("sequence_repeat", f"duplicate session {sid!r}", f"{fname}:sessions[{idx}]")
            if not s["epochs"] or s["epochs"] != sorted(set(s["epochs"])):
                raise EvidenceRefusal("sequence_reorder", "epochs must be strictly increasing", f"{fname}:sessions[{idx}].epochs")
            s_epochs[sid] = set(s["epochs"])
        per_sess: dict[str, list[dict[str, Any]]] = {}
        for idx, act in enumerate(doc.get("actions", [])):
            p = f"{fname}:actions[{idx}]"
            if not EVENT_RE.fullmatch(act["event"]) or act["event"] != f"e{act['order']}":
                raise EvidenceRefusal("bad_value", f"event {act['event']!r} != e{act['order']}", f"{p}.event")
            if act["session"] in s_epochs and act["epoch"] not in s_epochs[act["session"]]:
                raise EvidenceRefusal("bad_value", f"undeclared epoch {act['epoch']}", f"{p}.epoch")
            per_sess.setdefault(act["session"], []).append(act)
        for sid, rows in per_sess.items():
            _check_seq(rows, f"{fname}:actions({sid})", "order", 1)

    if writer == "C":
        if "replay" in doc:
            rep = doc["replay"]
            if not isinstance(rep, dict):
                raise EvidenceRefusal("bad_type", "replay must be an object", f"{fname}:replay")
            act_schema = {
                "order": ("int1", True), "domain": (frozenset({"labels_259800", "jumble_poses"}), True),
                "expected_pre": ("str", True), "expected_post": ("str", True), "surviving": ("bool", True),
            }
            for sid, entry in rep.items():
                _check_val(sid, "session", f"{fname}:replay.{sid}", allowed)
                obj = _req_dict(entry, f"{fname}:replay.{sid}", frozenset({"genesis_digest", "actions", "head_digest"}), frozenset({"genesis_digest", "actions", "head_digest"}))
                _check_val(obj["genesis_digest"], "str", f"{fname}:replay.{sid}.genesis_digest", allowed)
                _check_val(obj["head_digest"], "str", f"{fname}:replay.{sid}.head_digest", allowed)
                _check_val(obj["actions"], "list", f"{fname}:replay.{sid}.actions", allowed)
                for idx, a in enumerate(obj["actions"]):
                    _check_obj(a, act_schema, f"{fname}:replay.{sid}.actions[{idx}]", allowed)
                _check_seq(obj["actions"], f"{fname}:replay.{sid}.actions", "order", 1)
        if "prepared" in doc:
            prep = doc["prepared"]
            if not isinstance(prep, dict):
                raise EvidenceRefusal("bad_type", "prepared must be an object", f"{fname}:prepared")
            for sid, orders in prep.items():
                _check_val(sid, "session", f"{fname}:prepared.{sid}", allowed)
                _check_val(orders, "ints1", f"{fname}:prepared.{sid}", allowed)


def _cross_check(ev: Evidence) -> None:
    """Reject evidence folders where two writers contradict each other."""
    j, r, v, i, o = (ev.get(w) for w in ("J", "R", "V", "I", "O"))
    j_acts = {(a["session"], a["order"]): a for a in (j or {}).get("actions", [])}
    j_cmds = {(a["session"], a["command"]): a for a in (j or {}).get("actions", [])}
    j_epochs = {s["session"]: set(s["epochs"]) for s in (j or {}).get("sessions", [])}

    if j and r:
        for row in r.get("launches", []):
            if row["session"] in j_epochs and row["session_epoch"] not in j_epochs[row["session"]]:
                raise EvidenceRefusal("contradiction", f"R launch epoch {row['session_epoch']} absent from J", f"{ev.place('R', 'launches')} vs {ev.place('J', 'sessions')}")
        for rec in r.get("receipts", []):
            sid, order = rec["session"], rec["journal_order"]
            rp = ev.place("R", f"receipts[{rec['seq']}]")
            if order is not None:
                act = j_acts.get((sid, order))
                if act is None or rec["outcome"] != "committed":
                    raise EvidenceRefusal("contradiction", f"R receipt {rec['seq']} disagrees with J order {order}", f"{rp} vs {ev.place('J', 'actions')}")
                if rec["before"]["digest"] != act["pre"] or rec["after"]["digest"] != act["post"] or rec["row"] != act["row"]:
                    raise EvidenceRefusal("contradiction", f"R receipt {rec['seq']} state/row disagrees with J order {order}", f"{rp} vs {ev.place('J', f'actions({sid}:{order})')}")
            elif rec["outcome"] in ("refused", "cancelled") and (sid, rec["command"]) in j_cmds:
                raise EvidenceRefusal("contradiction", f"R says {rec['outcome']} for {rec['command']!r}, but J committed it", f"{rp} vs {ev.place('J', 'actions')}")

    if i and r:
        i_seq = {e["seq"]: e for e in i.get("events", [])}
        for rec in r.get("receipts", []):
            if (iseq := rec["input_seq"]) is not None:
                iev = i_seq.get(iseq)
                if iev is None or iev["launch"] != rec["launch"] or iev["session"] != rec["session"]:
                    raise EvidenceRefusal("contradiction", f"R receipt {rec['seq']} disagrees with I.events[{iseq}]", f"{ev.place('R', 'receipts')} vs {ev.place('I', 'events')}")

    if r and v:
        r_frm = {(f["launch"], f["frame_id"]): f for f in r.get("frames", [])}
        for pres in v.get("presentations", []):
            if (rf := r_frm.get((pres["launch"], pres["frame_id"]))) is not None:
                if any(rf[k] != pres[k] for k in ("device_epoch", "surface", "surface_generation", "engine_revision")):
                    raise EvidenceRefusal("contradiction", f"V presentation {pres['seq']} disagrees with R.frames", f"{ev.place('V', 'presentations')} vs {ev.place('R', 'frames')}")

    if o and v:
        v_seq = {p["seq"]: p for p in v.get("presentations", [])}
        for dlv in o.get("deliveries", []):
            pres = v_seq.get(dlv["presentation_seq"])
            if pres is None or pres["launch"] != dlv["launch"] or pres["frame_id"] != dlv["frame_id"]:
                raise EvidenceRefusal("contradiction", f"O delivery {dlv['seq']} disagrees with V presentation {dlv['presentation_seq']}", f"{ev.place('O', 'deliveries')} vs {ev.place('V', 'presentations')}")


def _load_json(path: Path, place: str) -> Any:
    try:
        raw = path.read_bytes()
    except OSError as exc:
        raise EvidenceRefusal("missing_file", f"cannot read file: {exc.strerror or exc}", place) from None
    try:
        return json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise EvidenceRefusal("malformed_json", f"invalid JSON: {exc}", place) from None


def load_evidence(folder: Path | str) -> Evidence:
    """Strictly read and validate one unit's closed evidence folder without modifying it."""
    root = Path(folder)
    if not root.is_dir() or not (root / "manifest.json").is_file():
        raise EvidenceRefusal("missing_file", "evidence folder or manifest.json is missing", "manifest.json")

    manifest_keys = frozenset({"format", "unit", "attempt", "session", "extra_sessions", "expected", "fixture", "files", "absent_writers"})
    manifest = _req_dict(_load_json(root / "manifest.json", "manifest.json"), "manifest.json", manifest_keys, manifest_keys - {"extra_sessions", "absent_writers"})
    if manifest["format"] != EVIDENCE_FORMAT:
        raise EvidenceRefusal("bad_format", f"expected format {EVIDENCE_FORMAT!r}", "manifest.json:format")
    unit = manifest["unit"]
    if unit not in UNITS:
        raise EvidenceRefusal("bad_value", f"unknown unit {unit!r}", "manifest.json:unit")
    _check_val(manifest["attempt"], "str", "manifest.json:attempt", frozenset())
    _check_val(manifest["session"], "str", "manifest.json:session", frozenset())
    attempt, session = manifest["attempt"], manifest["session"]

    extra = manifest.get("extra_sessions", [])
    if not isinstance(extra, list) or not all(isinstance(s, str) and s for s in extra) or session in extra or len(set(extra)) != len(extra):
        raise EvidenceRefusal("bad_value", "invalid extra_sessions", "manifest.json:extra_sessions")
    allowed = frozenset({session, *extra})

    _check_obj(manifest["expected"], ID_FIELDS, "manifest.json:expected", allowed)
    fixture = _req_dict(manifest["fixture"], "manifest.json:fixture", FIXTURE_KEYS)
    files_obj = manifest["files"]
    if not isinstance(files_obj, dict):
        raise EvidenceRefusal("bad_type", "files must be an object", "manifest.json:files")
    if bad_w := sorted(set(files_obj) - set(WRITERS)):
        raise EvidenceRefusal("unknown_field", f"unknown writer(s): {', '.join(bad_w)}", "manifest.json:files")
    absent = manifest.get("absent_writers", [])
    if not isinstance(absent, list) or any(w not in WRITERS for w in absent):
        raise EvidenceRefusal("bad_value", "invalid absent_writers", "manifest.json:absent_writers")
    if overlap := sorted(set(absent) & set(files_obj)):
        raise EvidenceRefusal("contradiction", f"writer(s) in both files and absent_writers: {', '.join(overlap)}", "manifest.json:absent_writers")

    expected_names = {"manifest.json"}
    file_names: dict[str, str] = {}
    data: dict[str, dict[str, Any]] = {}
    for writer, entry in files_obj.items():
        p = f"manifest.json:files.{writer}"
        spec = _req_dict(entry, p, frozenset({"file", "sha256"}), frozenset({"file", "sha256"}))
        fname, digest = spec["file"], spec["sha256"]
        if not isinstance(fname, str) or not fname or "/" in fname or "\\" in fname or fname in (".", "..") or Path(fname).name != fname:
            raise EvidenceRefusal("bad_value", f"invalid single-segment filename {fname!r}", f"{p}.file")
        if not isinstance(digest, str) or not HEX64.fullmatch(digest):
            raise EvidenceRefusal("bad_value", "sha256 must be 64 lowercase hex chars", f"{p}.sha256")
        if fname in expected_names:
            raise EvidenceRefusal("sequence_repeat", f"duplicate file name {fname!r}", f"{p}.file")
        expected_names.add(fname)
        file_names[writer] = fname

        fpath = root / fname
        if not fpath.is_file():
            raise EvidenceRefusal("missing_file", f"declared file {fname!r} is missing", fname)
        actual = hashlib.sha256(fpath.read_bytes()).hexdigest()
        if actual != digest:
            raise EvidenceRefusal("digest_mismatch", f"sha256 mismatch: expected {digest}, got {actual}", fname)

        doc = _req_dict(_load_json(fpath, fname), fname, HEADER_KEYS | frozenset(SECTIONS[writer]), HEADER_KEYS)
        if doc["format"] != WRITER_FORMAT:
            raise EvidenceRefusal("bad_format", f"expected format {WRITER_FORMAT!r}", f"{fname}:format")
        if doc["writer"] != writer:
            raise EvidenceRefusal("contradiction", f"writer header {doc['writer']!r} != {writer!r}", f"{fname}:writer")
        if doc["unit"] != unit or doc["attempt"] != attempt or doc["session"] != session:
            raise EvidenceRefusal("foreign_evidence", "writer header unit/attempt/session mismatch", fname)
        _validate_writer(writer, doc, unit, attempt, allowed, fname)
        data[writer] = doc

    if extra_files := sorted({p.name for p in root.iterdir()} - expected_names):
        raise EvidenceRefusal("unknown_file", f"undeclared file(s): {', '.join(extra_files)}", extra_files[0])

    ev = Evidence(root, unit, attempt, session, allowed, manifest["expected"], fixture, frozenset(data), data, file_names)
    _cross_check(ev)
    return ev


def score_unit(folder: Path | str) -> dict[str, Any]:
    """Read one unit's evidence folder strictly, run its rows, and return one structured result."""
    import played_tasks

    try:
        ev = load_evidence(folder)
    except EvidenceRefusal as refusal:
        return {
            "format": "m600-k2-played-result/1", "verdict": "refused", "passed": False,
            "refusal": refusal.to_dict(), "rows": [], "observed": [],
        }

    results: list[RowResult] = []
    for row in played_tasks.rows_for_unit(ev.unit):
        missing = [w for w in row.writers_for(ev.unit) if w not in ev.writers]
        if missing:
            status, reason, place = STATUS_NOT_PROVABLE, f"missing writer(s): {', '.join(missing)}", "manifest.json:files"
        else:
            status, reason, place = row.check(ev)
            if status not in VALID_STATUSES:
                raise RuntimeError(f"row {row.id} returned invalid status {status!r}")
        results.append(RowResult(row.id, row.sentence, row.writers, status, reason, place))

    statuses = [r.status for r in results]
    verdict = "passed" if all(s == STATUS_HOLDS for s in statuses) else ("failed" if any(s == STATUS_FAILS for s in statuses) else "not provable")
    return {
        "format": "m600-k2-played-result/1", "unit": ev.unit, "attempt": ev.attempt, "session": ev.session,
        "verdict": verdict, "passed": verdict == "passed", "writers_present": sorted(ev.writers),
        "rows": [r.to_dict() for r in results], "observed": played_tasks.evaluate_observations(ev),
    }


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if len(args) != 1:
        print("usage: python -B renderer/shell/k2_reference/played.py EVIDENCE_DIR", file=sys.stderr)
        return 2
    result = score_unit(Path(args[0]))
    print(json.dumps(result, indent=2))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
