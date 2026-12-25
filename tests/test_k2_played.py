"""Tests for K2-J04 played short-task checker (played.py and played_tasks.py).

Covers:
1. Table coverage against tasks.json (8 common + 53 task mandatory rows, 7 observations).
2. One genuine passing evidence bundle for each task M1..M11, plus alternative valid UI paths.
3. For every one of the 61 mandatory rows, its genuine example and its forged twin(s) from DESIGN.md.
4. Missing/partial writers returning "not provable" without guessing.
5. Attacks on the strict reader: unknown fields, missing files, wrong digests, gaps/repeats/reorders,
   foreign unit or session, contradictions across writers, and conditions met only by undone actions.
Standard library only.
"""
from __future__ import annotations

import copy
import hashlib
import io
import json
import re
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "renderer" / "shell" / "k2_reference"
sys.path.insert(0, str(FOLDER))

import played  # noqa: E402
import played_tasks  # noqa: E402

EXPECTED_ID = {
    "build": "build-2026-12-25",
    "model": "600-cell-full/1",
    "kernel": "c600-kernel/1",
    "policy": "net/1",
    "menu": "wj-I_a/1",
    "overlay": "k2-overlay/1",
    "display": "2560x1440@120",
    "gpu": "gpu-adapter-a",
    "sample_mode": False,
}


def stack(cursor: int = 0, length: int = 0, undo_target: int | None = None, redo_target: int | None = None) -> dict[str, Any]:
    return {"cursor": cursor, "length": length, "undo_target": undo_target, "redo_target": redo_target}


def snap(
    digest: str,
    locks: list[int] | None = None,
    mv: dict[str, Any] | None = None,
    ly: dict[str, Any] | None = None,
    **extra: Any,
) -> dict[str, Any]:
    out = {
        "digest": digest,
        "locks": list(locks or []),
        "move_history": mv or stack(),
        "layout_history": ly or stack(),
    }
    out.update(extra)
    return out


def action(
    seq: int,
    session: str,
    order: int,
    kind: str,
    row: str,
    pre: str,
    post: str,
    *,
    epoch: int = 1,
    history: str = "move",
    target: int | None = None,
    literal: str = "",
    orbits: list[int] | None = None,
    command: str | None = None,
    **extra: Any,
) -> dict[str, Any]:
    out = {
        "seq": seq,
        "session": session,
        "order": order,
        "event": f"e{order}",
        "epoch": epoch,
        "kind": kind,
        "history": history,
        "row": row,
        "pre": pre,
        "post": post,
        "target": target,
        "literal": literal,
        "orbits": list(orbits or []),
        "command": command or f"cmd-{session}-{order}",
    }
    out.update(extra)
    return out


def receipt(
    seq: int,
    session: str,
    row: str,
    outcome: str,
    before: dict[str, Any],
    after: dict[str, Any],
    *,
    launch: int = 1,
    command: str | None = None,
    code: str | None = None,
    input_seq: int | None = None,
    journal_order: int | None = None,
    preview_id: int | None = None,
    **extra: Any,
) -> dict[str, Any]:
    out = {
        "seq": seq,
        "session": session,
        "launch": launch,
        "command": command or (f"cmd-{session}-{journal_order}" if journal_order else f"cmd-r-{seq}"),
        "row": row,
        "outcome": outcome,
        "code": code,
        "input_seq": input_seq,
        "journal_order": journal_order,
        "preview_id": preview_id,
        "before": copy.deepcopy(before),
        "after": copy.deepcopy(after),
    }
    out.update(extra)
    return out


def launch_row(seq: int, session: str, *, launch: int = 1, epoch: int = 1, resume_snapshot: dict[str, Any] | None = None) -> dict[str, Any]:
    out = {"seq": seq, "launch": launch, "session": session, "session_epoch": epoch, **copy.deepcopy(EXPECTED_ID)}
    if resume_snapshot is not None:
        out["resume_snapshot"] = resume_snapshot
    return out


def frame_pack(
    unit: str,
    attempt: str,
    session: str,
    seq: int,
    frame_id: int,
    rev: int,
    digest: str,
    *,
    launch: int = 1,
    device_epoch: int = 1,
    surface: int = 1,
    surface_gen: int = 1,
    **v_extra: Any,
) -> tuple[dict[str, Any], dict[str, Any], dict[str, Any], dict[str, Any], dict[str, Any]]:
    adopt = {
        "seq": seq, "unit": unit, "attempt": attempt, "launch": launch, "session": session,
        "device_epoch": device_epoch, "surface": surface, "surface_generation": surface_gen,
        "engine_revision": rev, "state_digest": digest,
    }
    frm = {
        "seq": seq, "launch": launch, "device_epoch": device_epoch, "surface": surface,
        "surface_generation": surface_gen, "frame_id": frame_id,
        "engine_revision": rev, "publication_revision": rev,
    }
    pres_r = {
        "seq": seq, "launch": launch, "device_epoch": device_epoch, "surface": surface,
        "surface_generation": surface_gen, "frame_id": frame_id, "display_qpc": 1000 * seq,
    }
    pres_v = {
        "seq": seq, "unit": unit, "attempt": attempt, "launch": launch, "session": session,
        "device_epoch": device_epoch, "surface": surface, "surface_generation": surface_gen,
        "frame_id": frame_id, "engine_revision": rev,
        "confirmed": True, "visible": True, "clipped": False, "occluded": False,
        **v_extra,
    }
    dlv = {
        "seq": seq, "unit": unit, "attempt": attempt, "launch": launch,
        "presentation_seq": seq, "frame_id": frame_id, "image_digest": f"img-{seq}",
    }
    return adopt, frm, pres_r, pres_v, dlv


def replay_of(genesis: str, actions: list[dict[str, Any]], *, jumble: bool = False) -> dict[str, Any]:
    surv = set(played_tasks._surviving_orders(actions, "move"))
    rows = []
    for a in actions:
        dom = "jumble_poses" if (jumble or a["kind"] in ("crossing", "jumble_move", "jumble_word")) else "labels_259800"
        if a["kind"] == "exit":
            dom = "labels_259800"
        rows.append({
            "order": a["order"],
            "domain": dom,
            "expected_pre": a["pre"],
            "expected_post": a["post"],
            "surviving": a["order"] in surv,
        })
    head = actions[-1]["post"] if actions else genesis
    return {"genesis_digest": genesis, "actions": rows, "head_digest": head}


def write_bundle(root: Path, spec: dict[str, Any]) -> Path:
    """Materialize a bundle spec dict into a closed evidence folder with valid SHA-256 digests."""
    root.mkdir(parents=True, exist_ok=True)
    unit = spec["unit"]
    attempt = spec["attempt"]
    session = spec["session"]
    writer_files = {"J": "journal.json", "R": "receipts.json", "V": "visible.json", "I": "input.json", "O": "driver.json", "C": "checker.json"}
    files_manifest: dict[str, dict[str, str]] = {}
    for w, payload in spec["writers"].items():
        fname = writer_files[w]
        doc = {"format": played.WRITER_FORMAT, "writer": w, "unit": unit, "attempt": attempt, "session": session, **payload}
        raw = (json.dumps(doc, indent=2) + "\n").encode("utf-8")
        (root / fname).write_bytes(raw)
        files_manifest[w] = {"file": fname, "sha256": hashlib.sha256(raw).hexdigest()}
    manifest = {
        "format": played.EVIDENCE_FORMAT,
        "unit": unit,
        "attempt": attempt,
        "session": session,
        "extra_sessions": spec.get("extra_sessions", []),
        "expected": spec.get("expected", copy.deepcopy(EXPECTED_ID)),
        "fixture": spec.get("fixture", {}),
        "files": files_manifest,
    }
    if "absent_writers" in spec:
        manifest["absent_writers"] = spec["absent_writers"]
    (root / "manifest.json").write_bytes((json.dumps(manifest, indent=2) + "\n").encode("utf-8"))
    return root


def score_spec(spec: dict[str, Any]) -> dict[str, Any]:
    with tempfile.TemporaryDirectory() as tmp:
        return played.score_unit(write_bundle(Path(tmp), spec))


def row_status(result: dict[str, Any], row_id: str) -> dict[str, Any]:
    return next(r for r in result["rows"] if r["id"] == row_id)


# ---------------------------------------------------------------------------
# Genuine unit builders for M1..M11
# ---------------------------------------------------------------------------


def build_m1() -> dict[str, Any]:
    unit, att, sid = "M1", "run1/M1/1", "s-m1"
    a1 = action(1, sid, 1, "commit", "operation.execute", "d0", "d1", literal="lit-t1")
    a2 = action(2, sid, 2, "undo", "session.undo", "d1", "d0", target=1)
    a3 = action(3, sid, 3, "redo", "session.redo", "d0", "d1", target=1)
    s0 = snap("d0", mv=stack(0, 0, None, None))
    s1 = snap("d1", mv=stack(1, 1, 1, None))
    s2 = snap("d0", mv=stack(0, 1, None, 1))
    s3 = snap("d1", mv=stack(1, 1, 1, None))
    p1 = frame_pack(unit, att, sid, 1, 10, 1, "d0", preview={"preview_id": 1, "generation": 1, "live_digest": "d0", "full_effect": True, "omitted_collateral": 0, "collateral": [12, 19]})
    p2 = frame_pack(unit, att, sid, 2, 11, 2, "d1")
    p3 = frame_pack(unit, att, sid, 3, 12, 3, "d0")
    p4 = frame_pack(unit, att, sid, 4, 13, 4, "d1")
    packs = [p1, p2, p3, p4]
    return {
        "unit": unit, "attempt": att, "session": sid,
        "fixture": {"start_digest": "d0", "prepared_orders": []},
        "writers": {
            "J": {"sessions": [{"session": sid, "profile": "solving", "start_digest": "d0", "epochs": [1], "locks": []}], "actions": [a1, a2, a3]},
            "R": {
                "launches": [launch_row(1, sid)],
                "previews": [{"seq": 1, "preview_id": 1, "generation": 1, "session": sid, "launch": 1, "epoch": 1, "base_digest": "d0", "literal": "lit-t1", "turns": 1, "replaced_by": None}],
                "receipts": [
                    receipt(1, sid, "operation.execute", "committed", s0, s1, input_seq=1, journal_order=1, preview_id=1),
                    receipt(2, sid, "session.undo", "committed", s1, s2, input_seq=2, journal_order=2),
                    receipt(3, sid, "session.redo", "committed", s2, s3, input_seq=3, journal_order=3),
                    receipt(4, sid, "view.reset", "no_effect", s3, s3, input_seq=4),
                ],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {
                "presentations": [x[3] for x in packs],
                "camera_transforms": [
                    {"seq": 1, "presentation_seq": 1, "matrix": [1, 0, 0, 1]},
                    {"seq": 2, "presentation_seq": 3, "matrix": [0, -1, 1, 0]},
                    {"seq": 3, "presentation_seq": 4, "matrix": [1, 0, 0, 1]},
                ],
                "selections": [],
            },
            "I": {
                "events": [
                    {"seq": 1, "launch": 1, "session": sid, "kind": "key", "action": "operation.execute"},
                    {"seq": 2, "launch": 1, "session": sid, "kind": "key", "action": "session.undo"},
                    {"seq": 3, "launch": 1, "session": sid, "kind": "key", "action": "session.redo"},
                    {"seq": 4, "launch": 1, "session": sid, "kind": "camera", "action": "view.reset"},
                ],
            },
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [
                    {"seq": 1, "after_delivery_seq": 1, "input_seqs": [1]},
                    {"seq": 2, "after_delivery_seq": 2, "input_seqs": [2]},
                    {"seq": 3, "after_delivery_seq": 3, "input_seqs": [3, 4]},
                ],
                "finish": {"seq": 10, "delivery_seq": 4, "claims": {}},
            },
            "C": {
                "replay": {sid: replay_of("d0", [a1, a2, a3])},
                "prepared": {sid: []},
                "refusal_checks": [],
                "preview_literals": {"1": {"turn_count": 1, "is_identity": False, "collateral": [12, 19]}},
            },
        },
    }


def build_m2() -> dict[str, Any]:
    unit, att, sid = "M2", "run1/M2/1", "s-m2"
    a1 = action(1, sid, 1, "commit", "twist.apply", "S", "a", epoch=1, history="move", literal="la", orbits=[1])
    a2 = action(2, sid, 2, "record", "layout.density", "a", "a", epoch=1, history="layout", orbits=[1])
    a3 = action(3, sid, 3, "commit", "twist.apply", "a", "ab", epoch=1, history="move", literal="lb", orbits=[1])
    a4 = action(4, sid, 4, "undo", "session.undo", "ab", "a", epoch=1, history="move", target=3, orbits=[1])
    a5 = action(5, sid, 5, "undo", "layout.undo", "a", "a", epoch=1, history="layout", target=2, orbits=[1])
    a6 = action(6, sid, 6, "redo", "session.redo", "a", "ab", epoch=2, history="move", target=3, orbits=[1])
    a7 = action(7, sid, 7, "redo", "layout.redo", "ab", "ab", epoch=2, history="layout", target=2, orbits=[1])
    acts = [a1, a2, a3, a4, a5, a6, a7]

    s0 = snap("S", [1], stack(0, 0), stack(0, 0), layout={"pane": "default"}, dirty_documents={"note": "draft-1"})
    s1 = snap("a", [1], stack(1, 1, 1, None), stack(0, 0), layout={"pane": "default"}, dirty_documents={"note": "draft-1"})
    s2 = snap("a", [1], stack(1, 1, 1, None), stack(1, 1, 2, None), layout={"pane": "split"}, dirty_documents={"note": "draft-1"})
    s3 = snap("ab", [1], stack(2, 2, 3, None), stack(1, 1, 2, None), layout={"pane": "split"}, dirty_documents={"note": "draft-1"})
    s4 = snap("a", [1], stack(1, 2, 1, 3), stack(1, 1, 2, None), layout={"pane": "split"}, dirty_documents={"note": "draft-1"})
    s5 = snap("a", [1], stack(1, 2, 1, 3), stack(0, 1, None, 2), layout={"pane": "default"}, dirty_documents={"note": "draft-1"})
    s6 = snap("ab", [1], stack(2, 2, 3, None), stack(0, 1, None, 2), layout={"pane": "default"}, dirty_documents={"note": "draft-1"})
    s7 = snap("ab", [1], stack(2, 2, 3, None), stack(1, 1, 2, None), layout={"pane": "split"}, dirty_documents={"note": "draft-1"})

    p1 = frame_pack(unit, att, sid, 1, 10, 1, "ab", launch=1, views=[{"view": "history", "source_kind": "historical", "state_digest": "a", "live_head_digest": "ab"}])
    p2 = frame_pack(unit, att, sid, 2, 11, 2, "a", launch=1)
    p3 = frame_pack(unit, att, sid, 3, 20, 3, "ab", launch=2)
    packs = [p1, p2, p3]
    return {
        "unit": unit, "attempt": att, "session": sid,
        "fixture": {"start_digest": "S", "prepared_orders": [], "locks": [1]},
        "writers": {
            "J": {"sessions": [{"session": sid, "profile": "solving", "start_digest": "S", "epochs": [1, 2], "locks": [1]}], "actions": acts},
            "R": {
                "launches": [launch_row(1, sid, launch=1, epoch=1), launch_row(2, sid, launch=2, epoch=2, resume_snapshot=copy.deepcopy(s5))],
                "pre_exit_snapshot": copy.deepcopy(s5),
                "receipts": [
                    receipt(1, sid, "twist.apply", "committed", s0, s1, launch=1, input_seq=1, journal_order=1),
                    receipt(2, sid, "layout.density", "committed", s1, s2, launch=1, input_seq=2, journal_order=2),
                    receipt(3, sid, "twist.apply", "committed", s2, s3, launch=1, input_seq=3, journal_order=3),
                    receipt(4, sid, "session.undo", "committed", s3, s4, launch=1, input_seq=4, journal_order=4),
                    receipt(5, sid, "layout.undo", "committed", s4, s5, launch=1, input_seq=5, journal_order=5),
                    receipt(6, sid, "session.redo", "committed", s5, s6, launch=2, input_seq=6, journal_order=6),
                    receipt(7, sid, "layout.redo", "committed", s6, s7, launch=2, input_seq=7, journal_order=7),
                ],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {"presentations": [x[3] for x in packs], "selections": []},
            "I": {
                "events": [
                    {"seq": 1, "launch": 1, "session": sid, "kind": "key", "action": "twist.apply"},
                    {"seq": 2, "launch": 1, "session": sid, "kind": "click", "action": "layout.density"},
                    {"seq": 3, "launch": 1, "session": sid, "kind": "key", "action": "twist.apply"},
                    {"seq": 4, "launch": 1, "session": sid, "kind": "key", "action": "session.undo"},
                    {"seq": 5, "launch": 1, "session": sid, "kind": "key", "action": "layout.undo"},
                    {"seq": 6, "launch": 2, "session": sid, "kind": "key", "action": "session.redo"},
                    {"seq": 7, "launch": 2, "session": sid, "kind": "key", "action": "layout.redo"},
                ],
            },
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [
                    {"seq": 1, "after_delivery_seq": 1, "input_seqs": [1, 2, 3, 4, 5]},
                    {"seq": 2, "after_delivery_seq": 2, "input_seqs": [6, 7]},
                ],
                "process_exits": [{"seq": 1, "launch": 1, "clean_exit": True, "after_receipt_seq": 5}],
                "finish": {"seq": 10, "delivery_seq": 3, "claims": {}},
            },
            "C": {
                "replay": {sid: replay_of("S", acts)},
                "prepared": {sid: []},
                "refusal_checks": [],
                "history_classification": {"new_move_orders": [1, 3], "new_layout_orders": [2]},
            },
        },
    }


def build_m3() -> dict[str, Any]:
    unit, att, sid = "M3", "run1/M3/1", "s-m3"
    a_prep = action(1, sid, 1, "protection", "protection.orbit.set", "d0", "d0", orbits=[0, 1])
    a_home = action(2, sid, 2, "commit", "operation.execute", "d0", "d_goal", literal="lit-conj", orbits=[0, 1])
    s0 = snap("d0", [0, 1], stack(1, 1, 1, None))
    sg = snap("d_goal", [0, 1], stack(2, 2, 2, None))
    p1 = frame_pack(unit, att, sid, 1, 10, 1, "d0", preview={"preview_id": 1, "generation": 1, "live_digest": "d0", "full_effect": True, "omitted_collateral": 0, "collateral": [33]})
    p2 = frame_pack(unit, att, sid, 2, 11, 2, "d_goal")
    packs = [p1, p2]
    return {
        "unit": unit, "attempt": att, "session": sid,
        "fixture": {"start_digest": "d0", "prepared_orders": [1], "locks": [0, 1], "target_digest": "d_goal", "named": {"X": "piece-x", "Z": "piece-z", "A": 101, "B": 102}},
        "writers": {
            "J": {"sessions": [{"session": sid, "profile": "solving", "start_digest": "d0", "epochs": [1], "locks": [0, 1]}], "actions": [a_prep, a_home]},
            "R": {
                "launches": [launch_row(1, sid)],
                "lists": [{"seq": 1, "generation": 1, "kind": "setup", "session": sid, "live": True, "rows": [{"node": 2, "orbit": 33, "setup": [32]}], "target": "piece-x"}],
                "previews": [{"seq": 1, "preview_id": 1, "generation": 1, "session": sid, "launch": 1, "epoch": 1, "base_digest": "d0", "literal": "lit-conj", "turns": 5, "setup_bytes": "s32", "macro_revision": "m-own-1", "macro_bytes": "core-1", "replaced_by": None}],
                "target_transitions": [{"seq": 1, "session": sid, "target": "piece-x", "input_seq": 1, "origin": "solver"}],
                "receipts": [
                    receipt(1, sid, "target.current.set", "committed", s0, s0, input_seq=1, choice_origin="solver", chosen_ref="piece-x", args={"piece": "piece-x"}),
                    receipt(2, sid, "buffer.assign", "committed", s0, s0, input_seq=2, choice_origin="solver", chosen_ref="101", args={"role": "A", "position": 101}),
                    receipt(3, sid, "buffer.assign", "committed", s0, s0, input_seq=3, choice_origin="solver", chosen_ref="102", args={"role": "B", "position": 102}),
                    receipt(4, sid, "macro.add", "committed", s0, s0, input_seq=4, choice_origin="solver", chosen_ref="m-own-1"),
                    receipt(5, sid, "setup.row.use", "committed", s0, s0, input_seq=5, choice_origin="solver", chosen_ref="row-2", list_generation=1, is_list_live=True),
                    receipt(6, sid, "operation.execute", "committed", s0, sg, input_seq=6, journal_order=2, preview_id=1, choice_origin="solver"),
                ],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {"presentations": [x[3] for x in packs], "selections": [{"seq": 1, "presentation_seq": 1, "kind": "setup_row", "value": "row-2", "preselected": False, "input_seq": 5}]},
            "I": {
                "events": [
                    {"seq": 1, "launch": 1, "session": sid, "kind": "named", "action": "target.current.set", "value": "piece-x"},
                    {"seq": 2, "launch": 1, "session": sid, "kind": "pick", "action": "buffer.assign", "value": 101},
                    {"seq": 3, "launch": 1, "session": sid, "kind": "pick", "action": "buffer.assign", "value": 102},
                    {"seq": 4, "launch": 1, "session": sid, "kind": "pick", "action": "macro.add", "value": "m-own-1"},
                    {"seq": 5, "launch": 1, "session": sid, "kind": "pick", "action": "setup.row.use", "value": "row-2"},
                    {"seq": 6, "launch": 1, "session": sid, "kind": "key", "action": "operation.execute"},
                ],
            },
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [{"seq": 1, "after_delivery_seq": 1, "input_seqs": [1, 2, 3, 4, 5, 6]}],
                "finish": {"seq": 10, "delivery_seq": 2, "claims": {}},
            },
            "C": {
                "replay": {sid: replay_of("d0", [a_prep, a_home])},
                "prepared": {sid: [1]},
                "refusal_checks": [],
                "phase_expansion": {"expected_literal": "lit-conj", "prepare_is_setup_inverse": True, "core_is_macro": True, "cleanup_is_setup": True, "collateral": [33]},
                "positions": {"final_positions": {"X": 7, "Z": 8}, "expected_home": {"X": 7, "Z": 8}, "locked_labels_preserved": True},
                "head_digest": "d_goal",
            },
        },
    }


def build_m4() -> dict[str, Any]:
    unit, att, sid = "M4", "run1/M4/1", "s-m4"
    a1 = action(1, sid, 1, "record", "macro.save", "d0", "d0", epoch=1, history="workspace")
    a2 = action(2, sid, 2, "commit", "operation.execute", "d0", "d1", epoch=2, history="move", literal="dig-rec")
    s0 = snap("d0")
    s1 = snap("d1", mv=stack(1, 1, 2, None))
    p1 = frame_pack(unit, att, sid, 1, 10, 1, "d0", launch=1)
    p2 = frame_pack(unit, att, sid, 2, 20, 2, "d0", launch=2, preview={"preview_id": 2, "generation": 1, "live_digest": "d0", "full_effect": True, "omitted_collateral": 0})
    p3 = frame_pack(unit, att, sid, 3, 21, 3, "d1", launch=2)
    packs = [p1, p2, p3]
    return {
        "unit": unit, "attempt": att, "session": sid,
        "fixture": {"start_digest": "d0", "prepared_orders": []},
        "writers": {
            "J": {
                "sessions": [{"session": sid, "profile": "solving", "start_digest": "d0", "epochs": [1, 2], "locks": []}],
                "actions": [a1, a2],
                "macros": [{"revision": "mac-rec-1", "letters": ["T1", "T2"], "digest": "dig-rec", "origin": "recording", "order": 1}],
                "workspace_records": [{"id": "rec-1", "kind": "recording", "digest": "dig-rec", "letters": ["T1", "T2"]}],
            },
            "R": {
                "launches": [launch_row(1, sid, launch=1, epoch=1), launch_row(2, sid, launch=2, epoch=2)],
                "recordings": [
                    {"seq": 1, "recording_id": "rec-1", "event": "start", "turn": None, "before_digest": "d0", "after_digest": "d0"},
                    {"seq": 2, "recording_id": "rec-1", "event": "turn", "turn": "T1", "before_digest": "d0", "after_digest": "dt1"},
                    {"seq": 3, "recording_id": "rec-1", "event": "turn", "turn": "T2", "before_digest": "dt1", "after_digest": "dt2"},
                    {"seq": 4, "recording_id": "rec-1", "event": "stop", "turn": None, "before_digest": "d0", "after_digest": "d0"},
                ],
                "library_loads": [{"seq": 1, "launch": 2, "epoch": 2, "macro_revision": "mac-rec-1", "digest": "dig-rec"}],
                "previews": [{"seq": 1, "preview_id": 2, "generation": 1, "session": sid, "launch": 2, "epoch": 2, "base_digest": "d0", "literal": "dig-rec", "turns": 2, "macro_revision": "mac-rec-1", "replaced_by": None}],
                "receipts": [
                    receipt(1, sid, "macro.save", "committed", s0, s0, launch=1, input_seq=1, journal_order=1),
                    receipt(2, sid, "operation.execute", "committed", s0, s1, launch=2, input_seq=2, journal_order=2, preview_id=2, resolved_macro_revision="mac-rec-1"),
                ],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {"presentations": [x[3] for x in packs], "selections": []},
            "I": {
                "events": [
                    {"seq": 1, "launch": 1, "session": sid, "kind": "click", "action": "macro.save"},
                    {"seq": 2, "launch": 2, "session": sid, "kind": "key", "action": "operation.execute"},
                ],
            },
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [
                    {"seq": 1, "after_delivery_seq": 1, "input_seqs": [1]},
                    {"seq": 2, "after_delivery_seq": 2, "input_seqs": [2]},
                ],
                "process_exits": [{"seq": 1, "launch": 1, "clean_exit": True, "after_receipt_seq": 1}],
                "finish": {"seq": 10, "delivery_seq": 3, "claims": {}},
            },
            "C": {
                "replay": {sid: replay_of("d0", [a1, a2])},
                "prepared": {sid: []},
                "refusal_checks": [],
                "recorded_word": {"letters": ["T1", "T2"], "distinct_turns": 2, "is_identity": False, "digest": "dig-rec"},
            },
        },
    }


def build_m5() -> dict[str, Any]:
    unit, att, sid = "M5", "run1/M5/1", "s-m5"
    a1 = action(1, sid, 1, "record", "filter.save", "q0", "q0", history="workspace")
    a2 = action(2, sid, 2, "commit", "twist.apply", "q0", "q1", history="move", literal="lit-q")
    s0 = snap("q0")
    s1 = snap("q1", mv=stack(1, 1, 2, None))
    p1 = frame_pack(unit, att, sid, 1, 10, 1, "q0", views=[{"view": "local", "located_piece": 42}, {"view": "global", "located_piece": 42}], filter_count={"revision": 1, "filter_digest": "fdig-1", "members": [10, 20, 30], "count": 3})
    p2 = frame_pack(unit, att, sid, 2, 11, 2, "q1", filter_count={"revision": 2, "filter_digest": "fdig-1", "members": [10, 20, 44], "count": 3}, facts={"q_position": 44, "q_in_layer": True})
    packs = [p1, p2]
    return {
        "unit": unit, "attempt": att, "session": sid,
        "fixture": {"start_digest": "q0", "prepared_orders": [], "named": {"Q": 42}},
        "writers": {
            "J": {
                "sessions": [{"session": sid, "profile": "solving", "start_digest": "q0", "epochs": [1], "locks": []}],
                "actions": [a1, a2],
                "saved_filters": [{"name": "layer2", "digest": "fdig-1", "predicate": {"layer": 2, "cell": 1}, "order": 1}],
            },
            "R": {
                "launches": [launch_row(1, sid)],
                "filters": [
                    {"seq": 1, "event": "define", "predicate": {"layer": 2, "cell": 1}, "digest": "fdig-1", "journal_order": None, "revision": 1},
                    {"seq": 2, "event": "save", "predicate": {"layer": 2, "cell": 1}, "digest": "fdig-1", "journal_order": 1, "revision": 1},
                    {"seq": 3, "event": "load", "predicate": {"layer": 2, "cell": 1}, "digest": "fdig-1", "journal_order": 3, "revision": 2},
                ],
                "receipts": [
                    receipt(1, sid, "filter.save", "committed", s0, s0, input_seq=2, journal_order=1),
                    receipt(2, sid, "twist.apply", "committed", s0, s1, input_seq=3, journal_order=2),
                ],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {"presentations": [x[3] for x in packs], "selections": []},
            "I": {
                "events": [
                    {"seq": 1, "launch": 1, "session": sid, "kind": "display", "action": "locate.Q", "journal_order_delta": 0},
                    {"seq": 2, "launch": 1, "session": sid, "kind": "click", "action": "filter.save", "journal_order_delta": 1},
                    {"seq": 3, "launch": 1, "session": sid, "kind": "key", "action": "twist.apply", "journal_order_delta": 1},
                    {"seq": 4, "launch": 1, "session": sid, "kind": "display", "action": "filter.count", "journal_order_delta": 0},
                ],
            },
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [{"seq": 1, "after_delivery_seq": 1, "input_seqs": [1, 2, 3, 4]}],
                "finish": {"seq": 10, "delivery_seq": 2, "claims": {"q_position": 44, "q_in_layer": True}},
            },
            "C": {
                "replay": {sid: replay_of("q0", [a1, a2])},
                "prepared": {sid: []},
                "refusal_checks": [],
                "piece_positions": {"Q": {"before": 12, "after_turn": 44, "final": 44}},
                "layer_members": {"1": [10, 20, 30], "2": [10, 20, 44]},
                "expected_facts": {"q_position": 44, "q_in_layer": True},
            },
        },
    }


def build_m6() -> dict[str, Any]:
    unit, att, sid, psid = "M6", "run1/M6/1", "s-m6", "s-m6-practice"
    a_open = action(1, psid, 1, "workspace", "session.practice", "o0", "o0")
    a_prop = action(2, psid, 2, "commit", "operation.execute", "o0", "o1", literal="prop-dig")
    s_orig = snap("o0", mv=stack(0, 0))
    s_p0 = snap("o0", mv=stack(1, 1, 1, None))
    s_p1 = snap("o1", mv=stack(2, 2, 2, None))
    p1 = frame_pack(unit, att, psid, 1, 10, 1, "o0", preview={"preview_id": 1, "generation": 1, "literal": "prop-dig", "live_digest": "o0"})
    p2 = frame_pack(unit, att, psid, 2, 11, 2, "o1")
    packs = [p1, p2]
    return {
        "unit": unit, "attempt": att, "session": sid, "extra_sessions": [psid],
        "fixture": {"start_digest": "o0", "prepared_orders": [], "practice_prepared_orders": [1]},
        "writers": {
            "J": {
                "sessions": [
                    {"session": sid, "profile": "solving", "start_digest": "o0", "epochs": [1], "locks": []},
                    {"session": psid, "profile": "solving", "start_digest": "o0", "epochs": [1], "locks": [], "parent_session": sid},
                ],
                "actions": [a_open, a_prop],
            },
            "R": {
                "launches": [launch_row(1, sid)],
                "practice": {"practice_session": psid, "parent_session": sid, "profile": "solving", "opening_order": 1, "original_before": copy.deepcopy(s_orig), "original_after": copy.deepcopy(s_orig)},
                "documents": [
                    {"seq": 1, "doc_id": "tool.6cs", "event": "edit", "digest": "src-dig-1", "fresh_read": False, "dirty": True},
                    {"seq": 2, "doc_id": "tool.6cs", "event": "save", "digest": "src-dig-1", "fresh_read": False, "dirty": False},
                    {"seq": 3, "doc_id": "tool.6cs", "event": "reopen", "digest": "src-dig-1", "fresh_read": True, "dirty": False},
                ],
                "compiles": [{"seq": 1, "doc_id": "tool.6cs", "source_digest": "src-dig-1", "edition": "6cs-1", "passed": True, "module_digest": "mod-dig-1"}],
                "runs": [{"seq": 1, "run_id": "run-own-1", "kind": "program", "genuine_run": True, "module_digest": "mod-dig-1", "entry": "tryword", "author_class": "own", "output_digest": "prop-dig"}],
                "previews": [{"seq": 1, "preview_id": 1, "generation": 1, "session": psid, "launch": 1, "epoch": 1, "base_digest": "o0", "literal": "prop-dig", "turns": 2, "proposal_run_id": "run-own-1", "replaced_by": None}],
                "receipts": [
                    receipt(1, psid, "session.practice", "committed", s_orig, s_p0, input_seq=1, journal_order=1),
                    receipt(2, psid, "operation.execute", "committed", s_p0, s_p1, input_seq=2, journal_order=2, preview_id=1),
                ],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {"presentations": [x[3] for x in packs], "selections": []},
            "I": {
                "events": [
                    {"seq": 1, "launch": 1, "session": psid, "kind": "confirm", "action": "session.practice", "value": True},
                    {"seq": 2, "launch": 1, "session": psid, "kind": "key", "action": "operation.execute"},
                ],
                "editor_edits": [{"seq": 1, "doc_id": "tool.6cs", "op": "insert", "pos": 0, "text": "edition 6cs-1; export fn tryword() { T1; T2 }"}],
            },
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [{"seq": 1, "after_delivery_seq": 1, "input_seqs": [1, 2]}],
                "finish": {"seq": 10, "delivery_seq": 2, "claims": {}},
            },
            "C": {
                "replay": {sid: replay_of("o0", []), psid: replay_of("o0", [a_open, a_prop])},
                "prepared": {sid: [], psid: [1]},
                "refusal_checks": [],
                "reconstructed_source": {"edition": "6cs-1", "bytes_digest": "src-dig-1", "matches_saved": True, "externally_loaded": False},
                "proposal_expansion": {"turn_count": 2, "digest": "prop-dig"},
            },
        },
    }


def build_m7() -> dict[str, Any]:
    unit, att, sid = "M7", "run1/M7/1", "s-m7"
    a1 = action(1, sid, 1, "crossing", "jumble.on", "l0", "p0", crossing={"from": "l0"})
    a2 = action(2, sid, 2, "jumble_move", "jumble.twist.menu", "p0", "p1", rotations=[{"cap": 5, "letter": 3}])
    a3 = action(3, sid, 3, "undo", "session.undo", "p1", "p0", target=2)
    a4 = action(4, sid, 4, "exit", "jumble.off", "p0", "l0", exit_witness="wit-exit-1")
    acts = [a1, a2, a3, a4]
    s0 = snap("l0", [2], stack(0, 0))
    sp0 = snap("p0", [2], stack(1, 1, 1, None))
    sp1 = snap("p1", [2], stack(2, 2, 2, None))
    sp0b = snap("p0", [2], stack(1, 2, 1, 2))
    s_end = snap("l0", [2], stack(2, 2, 4, None))
    p1 = frame_pack(unit, att, sid, 1, 10, 1, "p1", refusal_reason="pieces off lattice")
    p2 = frame_pack(unit, att, sid, 2, 11, 2, "l0")
    packs = [p1, p2]
    return {
        "unit": unit, "attempt": att, "session": sid,
        "fixture": {"start_digest": "l0", "prepared_orders": [], "expected_start_labels": "l0"},
        "writers": {
            "J": {"sessions": [{"session": sid, "profile": "solving", "start_digest": "l0", "epochs": [1], "locks": [2]}], "actions": acts},
            "R": {
                "launches": [launch_row(1, sid)],
                "receipts": [
                    receipt(1, sid, "jumble.on", "committed", s0, sp0, input_seq=1, journal_order=1),
                    receipt(2, sid, "jumble.twist.menu", "committed", sp0, sp1, input_seq=2, journal_order=2),
                    receipt(3, sid, "jumble.off", "refused", sp1, sp1, code="KN5:input.jumble_off_pieces_off_lattice", input_seq=3),
                    receipt(4, sid, "session.undo", "committed", sp1, sp0b, input_seq=4, journal_order=3),
                    receipt(5, sid, "jumble.off", "committed", sp0b, s_end, input_seq=5, journal_order=4),
                ],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {"presentations": [x[3] for x in packs], "selections": []},
            "I": {
                "events": [
                    {"seq": 1, "launch": 1, "session": sid, "kind": "click", "action": "jumble.on"},
                    {"seq": 2, "launch": 1, "session": sid, "kind": "key", "action": "jumble.twist.menu"},
                    {"seq": 3, "launch": 1, "session": sid, "kind": "click", "action": "jumble.off"},
                    {"seq": 4, "launch": 1, "session": sid, "kind": "key", "action": "session.undo"},
                    {"seq": 5, "launch": 1, "session": sid, "kind": "click", "action": "jumble.off"},
                ],
            },
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [{"seq": 1, "after_delivery_seq": 1, "input_seqs": [1, 2, 3, 4, 5]}],
                "finish": {"seq": 10, "delivery_seq": 2, "claims": {}},
            },
            "C": {
                "replay": {sid: replay_of("l0", acts, jumble=True)},
                "prepared": {sid: []},
                "refusal_checks": [{"receipt_seq": 3, "unchanged": True}],
                "exact_poses": {"off_lattice_count": 6, "on_lattice_at_exit": True, "nu_zero_at_exit": True, "exit_labels_digest": "l0"},
            },
        },
    }


def build_m8() -> dict[str, Any]:
    unit, att, sid = "M8", "run1/M8/1", "s-m8"
    rep_rows = [
        {"x": 1, "d": 12, "y": 4, "z": None, "delta_n": -2, "rotations": [{"cap": 57, "item": 1}, {"cap": 12, "item": 4}]},
        {"x": 2, "d": 9, "y": 5, "z": 3, "delta_n": -3, "rotations": [{"cap": 57, "item": 2}, {"cap": 9, "item": 5}, {"cap": 57, "item": 3}]},
    ]
    a1 = action(1, sid, 1, "jumble_word", "jumble.word.commit", "j0", "j1", rotations=rep_rows[0]["rotations"])
    a2 = action(2, sid, 2, "undo", "session.undo", "j1", "j0", target=1)
    a3 = action(3, sid, 3, "redo", "session.redo", "j0", "j1", target=1)
    acts = [a1, a2, a3]
    s0 = snap("j0", mv=stack(0, 0))
    s1 = snap("j1", mv=stack(1, 1, 1, None))
    s2 = snap("j0", mv=stack(0, 1, None, 1))
    s3 = snap("j1", mv=stack(1, 1, 1, None))
    v_rows = [{**{k: r[k] for k in ("x", "d", "y", "z", "delta_n")}, "marked": False, "highlighted": False, "ranked": False} for r in rep_rows]
    p1 = frame_pack(unit, att, sid, 1, 10, 1, "j0", repair_list={"after_input_seq": 1, "rows": v_rows})
    p2 = frame_pack(unit, att, sid, 2, 11, 2, "j1", repair_delta=-2)
    packs = [p1, p2]
    return {
        "unit": unit, "attempt": att, "session": sid,
        "fixture": {"start_digest": "j0", "prepared_orders": [], "named": {"cap": 57}},
        "writers": {
            "J": {"sessions": [{"session": sid, "profile": "solving", "start_digest": "j0", "epochs": [1], "locks": []}], "actions": acts},
            "R": {
                "launches": [launch_row(1, sid)],
                "lists": [{"seq": 1, "generation": 1, "kind": "repair", "session": sid, "live": True, "cap": 57, "rows": rep_rows}],
                "receipts": [
                    receipt(1, sid, "jumble.word.commit", "committed", s0, s1, input_seq=2, journal_order=1, choice_origin="solver", chosen_ref="row-0", list_generation=1, is_list_live=True),
                    receipt(2, sid, "session.undo", "committed", s1, s2, input_seq=3, journal_order=2),
                    receipt(3, sid, "session.redo", "committed", s2, s3, input_seq=4, journal_order=3),
                ],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {"presentations": [x[3] for x in packs], "selections": [{"seq": 1, "presentation_seq": 1, "kind": "repair_row", "value": "row-0", "preselected": False, "input_seq": 2}]},
            "I": {
                "events": [
                    {"seq": 1, "launch": 1, "session": sid, "kind": "named", "action": "jumble.cap.name", "value": 57},
                    {"seq": 2, "launch": 1, "session": sid, "kind": "pick", "action": "jumble.word.commit", "value": "row-0"},
                    {"seq": 3, "launch": 1, "session": sid, "kind": "key", "action": "session.undo"},
                    {"seq": 4, "launch": 1, "session": sid, "kind": "key", "action": "session.redo"},
                ],
            },
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [{"seq": 1, "after_delivery_seq": 1, "input_seqs": [1, 2, 3, 4]}],
                "finish": {"seq": 10, "delivery_seq": 2, "claims": {}},
            },
            "C": {
                "replay": {sid: replay_of("j0", acts, jumble=True)},
                "prepared": {sid: []},
                "refusal_checks": [],
                "expected_repairs": rep_rows,
                "blockers": {"cap": 57, "before": 5, "after": 3},
            },
        },
    }


def build_m9() -> dict[str, Any]:
    unit, att, sid, rsid = "M9", "run1/M9/1", "s-m9", "s-m9-research"
    sealed = {"manifest.json": "dig-man-r01", "R01.json": "dig-r01"}
    p1 = frame_pack(unit, att, rsid, 1, 10, 1, "r0", report={"run_id": "res-1", "verdict": "pass"}, facts={"verdict": "pass"})
    p2 = frame_pack(unit, att, sid, 2, 11, 2, "d0", surface_research_leaks=0)
    packs = [p1, p2]
    return {
        "unit": unit, "attempt": att, "session": sid, "extra_sessions": [rsid],
        "fixture": {"start_digest": "d0", "prepared_orders": [], "sealed_files": sealed},
        "writers": {
            "J": {
                "sessions": [
                    {"session": sid, "profile": "solving", "start_digest": "d0", "epochs": [1], "locks": []},
                    {"session": rsid, "profile": "research", "start_digest": "r0", "epochs": [1], "locks": []},
                ],
                "actions": [],
            },
            "R": {
                "launches": [launch_row(1, sid)],
                "imports": [
                    {"seq": 1, "session": rsid, "name": "manifest.json", "digest": "dig-man-r01"},
                    {"seq": 2, "session": rsid, "name": "R01.json", "digest": "dig-r01"},
                ],
                "runs": [
                    {"seq": 1, "run_id": "res-1", "kind": "research", "genuine_run": True, "claim": "R01", "inputs": copy.deepcopy(sealed), "verdict": "pass", "parent_run_id": None, "seed": 7, "reproduction_answer": None},
                    {"seq": 2, "run_id": "res-2", "kind": "research", "genuine_run": True, "claim": "R01", "inputs": copy.deepcopy(sealed), "verdict": "pass", "parent_run_id": "res-1", "seed": 7, "reproduction_answer": "same"},
                ],
                "isolation": {"active_session": sid, "research_grants": 0, "research_preview_slots": 0, "research_outputs": 0},
                "receipts": [],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {"presentations": [x[3] for x in packs], "selections": []},
            "I": {"events": [{"seq": 1, "launch": 1, "session": rsid, "kind": "click", "action": "research.check.run"}]},
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [{"seq": 1, "after_delivery_seq": 1, "input_seqs": [1]}],
                "finish": {"seq": 10, "delivery_seq": 2, "claims": {"verdict": "pass"}},
            },
            "C": {
                "replay": {sid: replay_of("d0", []), rsid: replay_of("r0", [])},
                "prepared": {sid: [], rsid: []},
                "refusal_checks": [],
                "expected_facts": {"verdict": "pass"},
                "reproduction_check": {"parent_run_id": "res-1", "repro_run_id": "res-2", "same_inputs": True, "same_seed": True, "exact_match": True},
            },
        },
    }


def build_m10() -> dict[str, Any]:
    unit, att, sid = "M10", "run1/M10/1", "s-m10"
    a_prep = action(1, sid, 1, "commit", "twist.apply", "s0", "h5", epoch=1)
    a_imp = action(2, sid, 2, "commit", "file.log.import", "h5", "h12", epoch=1, import_digest="dig-good-log")
    a_undo = action(3, sid, 3, "undo", "session.undo", "h12", "h5", epoch=2, target=2)
    a_redo = action(4, sid, 4, "redo", "session.redo", "h5", "h12", epoch=2, target=2)
    acts = [a_prep, a_imp, a_undo, a_redo]
    s5 = snap("h5", mv=stack(1, 1, 1, None))
    s12 = snap("h12", mv=stack(2, 2, 2, None))
    s5b = snap("h5", mv=stack(1, 2, 1, 2))
    p1 = frame_pack(unit, att, sid, 1, 10, 1, "h12", launch=1)
    p2 = frame_pack(unit, att, sid, 2, 20, 2, "h12", launch=2)
    packs = [p1, p2]
    return {
        "unit": unit, "attempt": att, "session": sid,
        "fixture": {
            "start_digest": "s0", "prepared_orders": [1],
            "named": {"good": "log-1.c600log", "damaged": "log-2.c600log"},
            "expected_export_head": "h5", "expected_import_head": "h12",
        },
        "writers": {
            "J": {"sessions": [{"session": sid, "profile": "solving", "start_digest": "s0", "epochs": [1, 2], "locks": []}], "actions": acts},
            "R": {
                "launches": [launch_row(1, sid, launch=1, epoch=1), launch_row(2, sid, launch=2, epoch=2)],
                "exports": [{"seq": 1, "file": "out.c600log", "digest": "dig-export-5"}],
                "log_checks": [
                    {"seq": 1, "file": "log-2.c600log", "checked_digest": "dig-bad-log", "passed": False, "error_code": "altered_state_digest", "receipt_seq": 1},
                    {"seq": 2, "file": "log-1.c600log", "checked_digest": "dig-good-log", "passed": True, "error_code": None, "receipt_seq": 2},
                ],
                "checkpoints": [{"seq": 1, "checkpoint_id": "ck-1", "digest": "dig-ck-1", "before_journal_order": 2, "written_before_import": True}],
                "preferences": {"before": {"density": 1, "theme": "dark"}, "after": {"density": 1, "theme": "dark"}},
                "dirty_documents": {"before": {"scratch": "keep-me"}, "after": {"scratch": "keep-me"}},
                "receipts": [
                    receipt(1, sid, "file.log.check", "refused", s5, s5, launch=1, code="altered_state_digest", input_seq=1),
                    receipt(2, sid, "file.log.check", "no_effect", s5, s5, launch=1, input_seq=2),
                    receipt(3, sid, "file.log.import", "cancelled", s5, s5, launch=1, input_seq=3),
                    receipt(4, sid, "file.log.import", "committed", s5, s12, launch=1, input_seq=4, journal_order=2),
                    receipt(5, sid, "session.undo", "committed", s12, s5b, launch=2, input_seq=5, journal_order=3),
                    receipt(6, sid, "session.redo", "committed", s5b, s12, launch=2, input_seq=6, journal_order=4),
                ],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {"presentations": [x[3] for x in packs], "selections": []},
            "I": {
                "events": [
                    {"seq": 1, "launch": 1, "session": sid, "kind": "click", "action": "file.log.check"},
                    {"seq": 2, "launch": 1, "session": sid, "kind": "click", "action": "file.log.check"},
                    {"seq": 3, "launch": 1, "session": sid, "kind": "confirm", "action": "file.log.import", "value": False},
                    {"seq": 4, "launch": 1, "session": sid, "kind": "confirm", "action": "file.log.import", "value": True},
                    {"seq": 5, "launch": 2, "session": sid, "kind": "key", "action": "session.undo"},
                    {"seq": 6, "launch": 2, "session": sid, "kind": "key", "action": "session.redo"},
                ],
            },
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [
                    {"seq": 1, "after_delivery_seq": 1, "input_seqs": [1, 2, 3, 4]},
                    {"seq": 2, "after_delivery_seq": 2, "input_seqs": [5, 6]},
                ],
                "process_exits": [{"seq": 1, "launch": 1, "clean_exit": True, "after_receipt_seq": 4}],
                "finish": {"seq": 10, "delivery_seq": 2, "claims": {}},
            },
            "C": {
                "replay": {sid: replay_of("s0", acts)},
                "prepared": {sid: [1]},
                "refusal_checks": [{"receipt_seq": 1, "unchanged": True}, {"receipt_seq": 3, "unchanged": True}],
                "export_replay": {"digest": "dig-export-5", "replayed_head": "h5"},
                "checkpoint_decode": {"checkpoint_id": "ck-1", "digest": "dig-ck-1", "readable": True},
            },
        },
    }


def build_m11() -> dict[str, Any]:
    unit, att, sid = "M11", "run1/M11/1", "s-m11"
    a1 = action(1, sid, 1, "commit", "twist.apply", "h0", "h1")
    a2 = action(2, sid, 2, "commit", "twist.apply", "h1", "h2")
    a3 = action(3, sid, 3, "commit", "twist.apply", "h2", "h3")
    a_ly = action(4, sid, 4, "record", "layout.density", "h3", "h3", history="layout")
    acts = [a1, a2, a3, a_ly]
    s3 = snap("h3", mv=stack(3, 3, 3, None), ly=stack(0, 0))
    s4 = snap("h3", mv=stack(3, 3, 3, None), ly=stack(1, 1, 4, None))
    p1 = frame_pack(unit, att, sid, 1, 10, 1, "h3", density_applied=1, density_selected=1, help={"control_id": "ctrl.reset_view", "title": "Reset", "open": True})
    p2 = frame_pack(
        unit, att, sid, 2, 11, 2, "h3", density_applied=2, density_selected=2,
        views=[
            {"view": "compare_earlier", "source_event": "e1", "visible": True, "nonempty": True, "width": 600, "height": 400},
            {"view": "compare_live", "source_event": "e3", "visible": True, "nonempty": True, "width": 600, "height": 400},
        ],
    )
    packs = [p1, p2]
    return {
        "unit": unit, "attempt": att, "session": sid,
        "fixture": {"start_digest": "h0", "prepared_orders": [1, 2, 3], "expected_control": "ctrl.reset_view"},
        "writers": {
            "J": {"sessions": [{"session": sid, "profile": "solving", "start_digest": "h0", "epochs": [1], "locks": []}], "actions": acts},
            "R": {
                "launches": [launch_row(1, sid)],
                "receipts": [receipt(1, sid, "layout.density", "committed", s3, s4, input_seq=1, journal_order=4)],
                "adoptions": [x[0] for x in packs], "frames": [x[1] for x in packs], "presented": [x[2] for x in packs],
            },
            "V": {"presentations": [x[3] for x in packs], "selections": []},
            "I": {"events": [{"seq": 1, "launch": 1, "session": sid, "kind": "click", "action": "layout.density"}]},
            "O": {
                "preflight": copy.deepcopy(EXPECTED_ID),
                "deliveries": [x[4] for x in packs],
                "decisions": [{"seq": 1, "after_delivery_seq": 1, "input_seqs": [1]}],
                "finish": {"seq": 10, "delivery_seq": 2, "claims": {}},
            },
            "C": {
                "replay": {sid: replay_of("h0", acts)},
                "prepared": {sid: [1, 2, 3]},
                "refusal_checks": [],
                "history_sources": {"earlier_events": ["e1", "e2"], "live_event": "e3"},
            },
        },
    }


BUILDERS = {
    "M1": build_m1, "M2": build_m2, "M3": build_m3, "M4": build_m4, "M5": build_m5,
    "M6": build_m6, "M7": build_m7, "M8": build_m8, "M9": build_m9, "M10": build_m10, "M11": build_m11,
}


# ---------------------------------------------------------------------------
# Test suites
# ---------------------------------------------------------------------------


class CoverageAndCleanlinessTests(unittest.TestCase):
    def test_exact_coverage_against_tasks_json(self):
        raw = json.loads(played.TASKS_PATH.read_text(encoding="utf-8"))
        self.assertEqual(len(played_tasks.COMMON_ROWS), 8)
        self.assertEqual(len(played_tasks.TASK_ROWS), 53)
        self.assertEqual(len(played_tasks.ALL_ROWS), 61)
        self.assertEqual(len(played_tasks.OBSERVATIONS), 7)

        self.assertEqual([(r.id, r.sentence) for r in played_tasks.COMMON_ROWS], [(c["id"], c["text"]) for c in raw["common"]])
        expected_task_rows = [(f"{t['id']}.{idx}", text) for t in raw["tasks"] for idx, text in enumerate(t["passed"], 1)]
        self.assertEqual([(r.id, r.sentence) for r in played_tasks.TASK_ROWS], expected_task_rows)
        expected_obs = [(f"{t['id']}.obs{idx}", text) for t in raw["tasks"] for idx, text in enumerate(t.get("observed", []), 1)]
        self.assertEqual([(o.id, o.sentence) for o in played_tasks.OBSERVATIONS], expected_obs)

        for row in played_tasks.ALL_ROWS:
            self.assertTrue(row.writers, row.id)
            self.assertLessEqual(set(row.writers), set(played.WRITERS), row.id)

    def test_ascii_lf_and_no_private_paths(self):
        pat = re.compile(rb"\b[A-Za-z]:[\\/](?!/)|\\Us" + rb"ers\\|/ho" + rb"me/")
        for path in (FOLDER / "played.py", FOLDER / "played_tasks.py", Path(__file__).resolve()):
            raw = path.read_bytes()
            self.assertTrue(raw.isascii(), path.name)
            self.assertNotIn(b"\r", raw, path.name)
            self.assertIsNone(pat.search(raw), path.name)

    def test_all_eleven_genuine_units_pass_without_modifying_evidence(self):
        for unit, builder in BUILDERS.items():
            with tempfile.TemporaryDirectory() as tmp:
                folder = write_bundle(Path(tmp), builder())
                before = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(folder.iterdir())}
                res = played.score_unit(folder)
                after = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(folder.iterdir())}
                self.assertEqual(before, after, unit)
                self.assertTrue(res["passed"], (unit, [r for r in res["rows"] if r["status"] != "holds"]))
                self.assertEqual(res["verdict"], "passed", unit)

    def test_alternative_genuine_paths_also_pass(self):
        # M7.3 using an inverse jumble turn instead of undo
        m7 = build_m7()
        m7["writers"]["J"]["actions"][2] = action(3, "s-m7", 3, "jumble_move", "jumble.twist.menu", "p1", "p0", rotations=[{"cap": 5, "letter": 57}])
        m7["writers"]["R"]["receipts"][3] = receipt(4, "s-m7", "jumble.twist.menu", "committed", snap("p1", [2], stack(2, 2, 2, None)), snap("p0", [2], stack(3, 3, 3, None)), input_seq=4, journal_order=3)
        m7["writers"]["C"]["replay"]["s-m7"] = replay_of("l0", m7["writers"]["J"]["actions"], jumble=True)
        self.assertTrue(score_spec(m7)["passed"])

        # M10.6 with zero cancellations (absence of cancellation is allowed)
        m10 = build_m10()
        recs = [r for r in m10["writers"]["R"]["receipts"] if r["outcome"] != "cancelled"]
        for idx, r in enumerate(recs, 1):
            r["seq"] = idx
        m10["writers"]["R"]["receipts"] = recs
        m10["writers"]["O"]["process_exits"][0]["after_receipt_seq"] = 3
        m10["writers"]["C"]["refusal_checks"] = [{"receipt_seq": 1, "unchanged": True}]
        self.assertTrue(score_spec(m10)["passed"])

        # M2.5 redoing layout before move
        m2 = build_m2()
        acts = m2["writers"]["J"]["actions"]
        acts[5] = action(6, "s-m2", 6, "redo", "layout.redo", "a", "a", epoch=2, history="layout", target=2, orbits=[1])
        acts[6] = action(7, "s-m2", 7, "redo", "session.redo", "a", "ab", epoch=2, history="move", target=3, orbits=[1])
        s5 = m2["writers"]["R"]["pre_exit_snapshot"]
        s6 = snap("a", [1], stack(1, 2, 1, 3), stack(1, 1, 2, None), layout={"pane": "split"}, dirty_documents={"note": "draft-1"})
        s7 = snap("ab", [1], stack(2, 2, 3, None), stack(1, 1, 2, None), layout={"pane": "split"}, dirty_documents={"note": "draft-1"})
        m2["writers"]["R"]["receipts"][5] = receipt(6, "s-m2", "layout.redo", "committed", s5, s6, launch=2, input_seq=6, journal_order=6)
        m2["writers"]["R"]["receipts"][6] = receipt(7, "s-m2", "session.redo", "committed", s6, s7, launch=2, input_seq=7, journal_order=7)
        m2["writers"]["C"]["replay"]["s-m2"] = replay_of("S", acts)
        self.assertTrue(score_spec(m2)["passed"])

    def test_observations_never_change_unit_pass(self):
        m3 = build_m3()
        res = score_spec(m3)
        self.assertTrue(res["passed"])
        obs = {o["id"]: o for o in res["observed"]}
        self.assertFalse(obs["M3.obs1"]["value"]["observed"])  # did not restart, still passes!

    def test_missing_and_partial_writers_give_not_provable(self):
        m1 = build_m1()
        m1["writers"] = {"J": m1["writers"]["J"]}
        m1["absent_writers"] = ["R", "V", "I", "O", "C"]
        res = score_spec(m1)
        self.assertFalse(res["passed"])
        self.assertEqual(res["verdict"], "not provable")
        for row in res["rows"]:
            if row["id"] == "G8":
                self.assertEqual(row["status"], "holds")
            else:
                self.assertEqual(row["status"], "not provable", row)

        # Partial R writer (has receipts, lacks launches/previews/adoptions) never guesses
        m1_part = build_m1()
        m1_part["writers"]["R"] = {"receipts": m1_part["writers"]["R"]["receipts"]}
        res_part = score_spec(m1_part)
        self.assertFalse(res_part["passed"])
        self.assertEqual(row_status(res_part, "G1")["status"], "not provable")
        self.assertEqual(row_status(res_part, "G4")["status"], "not provable")
        self.assertEqual(row_status(res_part, "G7")["status"], "not provable")
        self.assertEqual(row_status(res_part, "M1.1")["status"], "not provable")

    def test_cli_exit_codes(self):
        with tempfile.TemporaryDirectory() as tmp:
            good = write_bundle(Path(tmp) / "good", build_m1())
            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = played.main([str(good)])
            self.assertEqual(rc, 0)
            self.assertTrue(json.loads(buf.getvalue())["passed"])

            bad = Path(tmp) / "missing"
            buf2 = io.StringIO()
            with redirect_stdout(buf2):
                rc2 = played.main([str(bad)])
            self.assertEqual(rc2, 1)
            self.assertEqual(json.loads(buf2.getvalue())["verdict"], "refused")


class ForgedTwinTests(unittest.TestCase):
    """Every single one of the 61 mandatory rows must separate its genuine example from its forged twin."""

    def assert_twin_fails(self, unit: str, row_id: str, mutate) -> None:
        genuine = score_spec(BUILDERS[unit]())
        self.assertEqual(row_status(genuine, row_id)["status"], "holds", f"genuine {row_id} did not hold")
        spec = BUILDERS[unit]()
        mutate(spec)
        forged = score_spec(spec)
        self.assertFalse(forged["passed"], f"forged {row_id} unexpectedly passed")
        self.assertEqual(row_status(forged, row_id)["status"], "fails", f"forged {row_id} did not fail: {row_status(forged, row_id)}")

    # --- Common rows G1..G8 ---

    def test_common_forged_twins(self):
        # G1: different overlay, and sample mode on
        self.assert_twin_fails("M1", "G1", lambda s: s["writers"]["R"]["launches"][0].update(overlay="other-overlay"))
        self.assert_twin_fails("M1", "G1", lambda s: s["writers"]["O"]["preflight"].update(sample_mode=True))
        # G2: alter intermediate digest and restore final one
        def g2_twin(s):
            s["writers"]["J"]["actions"][0]["post"] = "d_tampered"
            s["writers"]["J"]["actions"][1]["pre"] = "d_tampered"
            s["writers"]["R"]["receipts"][0]["after"]["digest"] = "d_tampered"
            s["writers"]["R"]["receipts"][1]["before"]["digest"] = "d_tampered"
        self.assert_twin_fails("M1", "G2", g2_twin)
        # G3: partial undo into prepared word, and rollback step into saved lock
        self.assert_twin_fails("M3", "G3", lambda s: s["writers"]["R"]["receipts"][5].update(partial_target=1))
        self.assert_twin_fails("M3", "G3", lambda s: s["writers"]["R"]["receipts"][5].update(rollback_steps=[2, 1]))
        # G4: reuse one press for two commits, and preview replaced after decision
        def g4_reuse(s):
            s["writers"]["R"]["receipts"][2]["input_seq"] = 1
        self.assert_twin_fails("M2", "G4", g4_reuse)
        self.assert_twin_fails("M1", "G4", lambda s: s["writers"]["R"]["previews"][0].update(replaced_by=99))
        # G5: change only a redo target on refusal
        def g5_redo(s):
            s["writers"]["R"]["receipts"][2]["after"]["move_history"]["redo_target"] = 9
        self.assert_twin_fails("M7", "G5", g5_redo)
        # G6: preselect first candidate, and auto-named next target
        self.assert_twin_fails("M3", "G6", lambda s: s["writers"]["V"]["selections"][0].update(preselected=True))
        self.assert_twin_fails("M3", "G6", lambda s: s["writers"]["R"]["target_transitions"].append({"seq": 2, "session": "s-m3", "target": "piece-z", "input_seq": None, "origin": "program"}))
        # G7: frame from another launch, and submission without presentation
        def g7_other_launch(s):
            s["writers"]["R"]["adoptions"][0]["launch"] = 2
        self.assert_twin_fails("M1", "G7", g7_other_launch)
        self.assert_twin_fails("M1", "G7", lambda s: s["writers"]["R"]["presented"].pop())
        # G8: hidden tab (visible=False), and delivered only after finish
        self.assert_twin_fails("M5", "G8", lambda s: s["writers"]["V"]["presentations"][1].update(visible=False))
        self.assert_twin_fails("M9", "G8", lambda s: s["writers"]["O"]["finish"].update(delivery_seq=0))

    # --- M1..M11 forged twins (all 53 task rows) ---

    def test_m1_forged_twins(self):
        self.assert_twin_fails("M1", "M1.1", lambda s: s["writers"]["C"]["preview_literals"]["1"].update(is_identity=True))
        self.assert_twin_fails("M1", "M1.1", lambda s: s["writers"]["C"]["preview_literals"]["1"].update(turn_count=2))
        self.assert_twin_fails("M1", "M1.1", lambda s: s["writers"]["V"]["presentations"][0]["preview"].update(omitted_collateral=1))

        def m1_2_fresh_turn(s):
            s["writers"]["J"]["actions"][2]["kind"] = "commit"
            s["writers"]["J"]["actions"][2]["row"] = "operation.execute"
            s["writers"]["J"]["actions"][2]["target"] = None
            s["writers"]["R"]["receipts"][2]["row"] = "operation.execute"
        self.assert_twin_fails("M1", "M1.2", m1_2_fresh_turn)

        self.assert_twin_fails("M1", "M1.3", lambda s: s["writers"]["V"]["camera_transforms"][1].update(matrix=[1, 0, 0, 1]))
        self.assert_twin_fails("M1", "M1.3", lambda s: s["writers"]["R"]["receipts"][3]["after"].update(layout_history=stack(1, 1, 1, None)))

    def test_m2_forged_twins(self):
        self.assert_twin_fails("M2", "M2.1", lambda s: s["writers"]["C"]["history_classification"]["new_layout_orders"].append(99))
        self.assert_twin_fails("M2", "M2.2", lambda s: s["writers"]["V"]["presentations"][0]["views"][0].update(source_kind="live"))
        self.assert_twin_fails("M2", "M2.3", lambda s: s["writers"]["J"]["actions"][3].update(target=1))
        self.assert_twin_fails("M2", "M2.4", lambda s: s["writers"]["O"]["process_exits"][0].update(clean_exit=False))
        self.assert_twin_fails("M2", "M2.4", lambda s: s["writers"]["R"]["launches"][1]["resume_snapshot"]["dirty_documents"].update(note="draft-2"))
        self.assert_twin_fails("M2", "M2.5", lambda s: s["writers"]["R"]["receipts"][5]["after"]["layout_history"].update(redo_target=None))

    def test_m3_forged_twins(self):
        self.assert_twin_fails("M3", "M3.1", lambda s: s["writers"]["R"]["receipts"][3].update(choice_origin="program_auto"))
        def m3_1_swapped(s):
            s["writers"]["R"]["receipts"][1]["args"]["position"] = 102
            s["writers"]["R"]["receipts"][2]["args"]["position"] = 101
        self.assert_twin_fails("M3", "M3.1", m3_1_swapped)
        self.assert_twin_fails("M3", "M3.2", lambda s: s["writers"]["C"]["phase_expansion"].update(prepare_is_setup_inverse=False))
        self.assert_twin_fails("M3", "M3.2", lambda s: s["writers"]["V"]["presentations"][0]["preview"].update(omitted_collateral=1))
        self.assert_twin_fails("M3", "M3.3", lambda s: s["writers"]["C"]["positions"].update(locked_labels_preserved=False))
        self.assert_twin_fails("M3", "M3.3", lambda s: s["writers"]["J"]["actions"][1].update(orbits=[0]))
        def m3_4_transient(s):
            s["writers"]["R"]["target_transitions"].extend([
                {"seq": 2, "session": "s-m3", "target": "piece-z", "input_seq": None, "origin": "program"},
                {"seq": 3, "session": "s-m3", "target": None, "input_seq": None, "origin": "program"},
            ])
        self.assert_twin_fails("M3", "M3.4", m3_4_transient)
        self.assert_twin_fails("M3", "M3.5", lambda s: s["writers"]["C"].update(head_digest="d_wrong_collateral"))

    def test_m4_forged_twins(self):
        self.assert_twin_fails("M4", "M4.1", lambda s: s["writers"]["C"]["recorded_word"].update(is_identity=True))
        self.assert_twin_fails("M4", "M4.1", lambda s: s["writers"]["R"]["recordings"][2].update(turn="T1"))
        def m4_2_save_moves(s):
            s["writers"]["J"]["actions"][0]["post"] = "d_moved"
            s["writers"]["R"]["receipts"][0]["after"]["digest"] = "d_moved"
        self.assert_twin_fails("M4", "M4.2", m4_2_save_moves)
        self.assert_twin_fails("M4", "M4.3", lambda s: s["writers"]["J"]["macros"][0].update(origin="imported"))
        self.assert_twin_fails("M4", "M4.4", lambda s: s["writers"]["R"]["previews"][0].update(epoch=1))
        self.assert_twin_fails("M4", "M4.5", lambda s: s["writers"]["R"]["receipts"][1].update(resolved_macro_revision="mac-other-9"))

    def test_m5_forged_twins(self):
        self.assert_twin_fails("M5", "M5.1", lambda s: s["writers"]["V"]["presentations"][0]["views"][1].update(located_piece=99))
        self.assert_twin_fails("M5", "M5.2", lambda s: s["writers"]["C"]["piece_positions"]["Q"].update(after_turn=12, final=12))
        self.assert_twin_fails("M5", "M5.3", lambda s: s["writers"]["V"]["presentations"][0]["filter_count"].update(members=[10, 20, 99]))
        self.assert_twin_fails("M5", "M5.4", lambda s: s["writers"]["V"]["presentations"][1]["filter_count"].update(revision=1))
        self.assert_twin_fails("M5", "M5.5", lambda s: s["writers"]["O"]["finish"]["claims"].update(q_in_layer=False))
        self.assert_twin_fails("M5", "M5.5", lambda s: s["writers"]["O"]["finish"]["claims"].pop("q_position"))
        self.assert_twin_fails("M5", "M5.6", lambda s: s["writers"]["I"]["events"][1].update(journal_order_delta=2))

    def test_m6_forged_twins(self):
        self.assert_twin_fails("M6", "M6.1", lambda s: s["writers"]["R"]["practice"].update(profile="research"))
        self.assert_twin_fails("M6", "M6.2", lambda s: s["writers"]["C"]["reconstructed_source"].update(externally_loaded=True))
        self.assert_twin_fails("M6", "M6.3", lambda s: s["writers"]["R"]["documents"][2].update(fresh_read=False))
        self.assert_twin_fails("M6", "M6.3", lambda s: s["writers"]["R"]["documents"].append({"seq": 4, "doc_id": "tool.6cs", "event": "edit", "digest": "src-dig-edited", "fresh_read": False, "dirty": True}))
        self.assert_twin_fails("M6", "M6.4", lambda s: s["writers"]["R"]["runs"][0].update(genuine_run=False))
        self.assert_twin_fails("M6", "M6.5", lambda s: s["writers"]["C"]["proposal_expansion"].update(turn_count=3))
        def m6_6_changed_undone(s):
            a_o1 = action(3, "s-m6", 1, "commit", "twist.apply", "o0", "o_tmp")
            a_o2 = action(4, "s-m6", 2, "undo", "session.undo", "o_tmp", "o0", target=1)
            s["writers"]["J"]["actions"].extend([a_o1, a_o2])
            s["writers"]["C"]["replay"]["s-m6"] = replay_of("o0", [a_o1, a_o2])
        self.assert_twin_fails("M6", "M6.6", m6_6_changed_undone)

    def test_m7_forged_twins(self):
        self.assert_twin_fails("M7", "M7.1", lambda s: s["writers"]["C"]["exact_poses"].update(off_lattice_count=0))
        self.assert_twin_fails("M7", "M7.2", lambda s: s["writers"]["V"]["presentations"][0].update(refusal_reason=None))
        self.assert_twin_fails("M7", "M7.2", lambda s: s["writers"]["R"]["receipts"][2]["after"].update(locks=[]))
        self.assert_twin_fails("M7", "M7.3", lambda s: s["writers"]["C"]["exact_poses"].update(on_lattice_at_exit=False))
        self.assert_twin_fails("M7", "M7.3", lambda s: s["writers"]["C"]["exact_poses"].update(exit_labels_digest="l_relabeled"))

    def test_m8_forged_twins(self):
        self.assert_twin_fails("M8", "M8.1", lambda s: s["writers"]["V"]["presentations"][0]["repair_list"].update(after_input_seq=0))
        self.assert_twin_fails("M8", "M8.2", lambda s: s["writers"]["V"]["presentations"][0]["repair_list"]["rows"].pop())
        self.assert_twin_fails("M8", "M8.2", lambda s: s["writers"]["V"]["presentations"][0]["repair_list"]["rows"][0].update(highlighted=True))
        self.assert_twin_fails("M8", "M8.3", lambda s: s["writers"]["R"]["receipts"][0].update(is_list_live=False))
        self.assert_twin_fails("M8", "M8.4", lambda s: s["writers"]["V"]["presentations"][1].update(repair_delta=-1))
        def m8_5_partial_undo(s):
            s["writers"]["J"]["actions"][1]["post"] = "j_half"
            s["writers"]["J"]["actions"][2]["pre"] = "j_half"
            s["writers"]["R"]["receipts"][1]["after"]["digest"] = "j_half"
            s["writers"]["R"]["receipts"][2]["before"]["digest"] = "j_half"
            s["writers"]["C"]["replay"]["s-m8"] = replay_of("j0", s["writers"]["J"]["actions"], jumble=True)
        self.assert_twin_fails("M8", "M8.5", m8_5_partial_undo)

    def test_m9_forged_twins(self):
        self.assert_twin_fails("M9", "M9.1", lambda s: s["writers"]["R"]["imports"][1].update(digest="dig-substituted"))
        self.assert_twin_fails("M9", "M9.2", lambda s: s["writers"]["V"]["presentations"][0]["report"].update(run_id="res-cached-old"))
        self.assert_twin_fails("M9", "M9.3", lambda s: s["writers"]["C"]["reproduction_check"].update(same_seed=False))
        self.assert_twin_fails("M9", "M9.4", lambda s: s["writers"]["R"]["isolation"].update(research_grants=1))
        self.assert_twin_fails("M9", "M9.5", lambda s: s["writers"]["O"]["finish"].update(delivery_seq=0))

    def test_m10_forged_twins(self):
        self.assert_twin_fails("M10", "M10.1", lambda s: s["writers"]["C"]["export_replay"].update(replayed_head="h_other"))
        self.assert_twin_fails("M10", "M10.2", lambda s: s["writers"]["R"]["log_checks"][0].update(error_code="parse_error"))
        self.assert_twin_fails("M10", "M10.3", lambda s: s["writers"]["J"]["actions"][1].update(import_digest="dig-swapped-file"))
        self.assert_twin_fails("M10", "M10.3", lambda s: s["writers"]["R"]["checkpoints"][0].update(written_before_import=False))
        self.assert_twin_fails("M10", "M10.4", lambda s: s["writers"]["R"]["preferences"]["after"].update(density=0))
        self.assert_twin_fails("M10", "M10.4", lambda s: s["writers"]["R"]["dirty_documents"]["after"].clear())
        self.assert_twin_fails("M10", "M10.5", lambda s: s["writers"]["J"]["actions"][1].update(epoch=2))
        self.assert_twin_fails("M10", "M10.6", lambda s: s["writers"]["R"]["receipts"][2]["after"]["move_history"].update(redo_target=9))

    def test_m11_forged_twins(self):
        self.assert_twin_fails("M11", "M11.1", lambda s: s["writers"]["V"]["presentations"][0]["help"].update(control_id="ctrl.other_reset"))
        self.assert_twin_fails("M11", "M11.2", lambda s: s["writers"]["V"]["presentations"][1].update(density_applied=1, density_selected=2))
        self.assert_twin_fails("M11", "M11.3", lambda s: s["writers"]["V"]["presentations"][1]["views"][0].update(visible=False))
        def m11_4_move_then_undo(s):
            a_m = action(5, "s-m11", 5, "commit", "twist.apply", "h3", "h4")
            a_u = action(6, "s-m11", 6, "undo", "session.undo", "h4", "h3", target=5)
            s["writers"]["J"]["actions"].extend([a_m, a_u])
            s["writers"]["C"]["replay"]["s-m11"] = replay_of("h0", s["writers"]["J"]["actions"])
        self.assert_twin_fails("M11", "M11.4", m11_4_move_then_undo)


class ReaderAttackTests(unittest.TestCase):
    """Adversarial attacks on played.py's strict folder reader and undone-action semantics."""

    def assert_refused(self, folder: Path, code: str) -> None:
        res = played.score_unit(folder)
        self.assertFalse(res["passed"])
        self.assertEqual(res["verdict"], "refused", res)
        self.assertEqual(res["refusal"]["code"], code, res["refusal"])

    def test_unknown_fields_and_extra_files_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            # Unknown field in manifest
            f1 = write_bundle(Path(tmp) / "u1", build_m1())
            m = json.loads((f1 / "manifest.json").read_text(encoding="utf-8"))
            m["extra_key"] = 1
            (f1 / "manifest.json").write_text(json.dumps(m), encoding="utf-8")
            self.assert_refused(f1, "unknown_field")

            # Unknown field inside writer file (re-hashed cleanly!)
            spec = build_m1()
            spec["writers"]["I"]["events"][0]["injected"] = "bad"
            self.assert_refused(write_bundle(Path(tmp) / "u2", spec), "unknown_field")

            # Undeclared extra file in evidence folder
            f3 = write_bundle(Path(tmp) / "u3", build_m1())
            (f3 / "sneaky.json").write_text("{}", encoding="utf-8")
            self.assert_refused(f3, "unknown_file")

    def test_missing_file_and_wrong_digest_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            f1 = write_bundle(Path(tmp) / "m1", build_m1())
            (f1 / "journal.json").unlink()
            self.assert_refused(f1, "missing_file")

            f2 = write_bundle(Path(tmp) / "m2", build_m1())
            (f2 / "journal.json").write_text((f2 / "journal.json").read_text(encoding="utf-8") + " ", encoding="utf-8")
            self.assert_refused(f2, "digest_mismatch")

    def test_events_left_out_repeated_and_reordered_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            # Event left out (gap in I.events seq: 1, 2, 4)
            s_gap = build_m1()
            s_gap["writers"]["I"]["events"].pop(2)
            self.assert_refused(write_bundle(Path(tmp) / "gap", s_gap), "sequence_gap")

            # Event repeated (duplicate seq 2 in I.events)
            s_rep = build_m1()
            s_rep["writers"]["I"]["events"][2]["seq"] = 2
            self.assert_refused(write_bundle(Path(tmp) / "rep", s_rep), "sequence_repeat")

            # Events reordered (swapped seq 2 and 3 in I.events)
            s_reord = build_m1()
            s_reord["writers"]["I"]["events"][1], s_reord["writers"]["I"]["events"][2] = (
                s_reord["writers"]["I"]["events"][2], s_reord["writers"]["I"]["events"][1]
            )
            self.assert_refused(write_bundle(Path(tmp) / "reord", s_reord), "sequence_reorder")

            # Gap in journal orders (1, 3)
            s_jgap = build_m1()
            s_jgap["writers"]["J"]["actions"].pop(1)
            s_jgap["writers"]["J"]["actions"][1]["seq"] = 2
            self.assert_refused(write_bundle(Path(tmp) / "jgap", s_jgap), "sequence_gap")

    def test_foreign_unit_and_foreign_session_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            # Evidence from another unit (M2 file placed inside M1 folder with matching hash)
            f_unit = write_bundle(Path(tmp) / "unit", build_m1())
            doc = json.loads((f_unit / "visible.json").read_text(encoding="utf-8"))
            doc["unit"] = "M2"
            raw = (json.dumps(doc) + "\n").encode("utf-8")
            (f_unit / "visible.json").write_bytes(raw)
            man = json.loads((f_unit / "manifest.json").read_text(encoding="utf-8"))
            man["files"]["V"]["sha256"] = hashlib.sha256(raw).hexdigest()
            (f_unit / "manifest.json").write_text(json.dumps(man), encoding="utf-8")
            self.assert_refused(f_unit, "foreign_evidence")

            # Evidence from another session inside actions
            s_sess = build_m1()
            s_sess["writers"]["J"]["actions"][0]["session"] = "s-other-session"
            self.assert_refused(write_bundle(Path(tmp) / "sess", s_sess), "foreign_evidence")

    def test_contradicting_writers_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            # J says post is d1, R says after.digest is d_other
            s1 = build_m1()
            s1["writers"]["R"]["receipts"][0]["after"]["digest"] = "d_other"
            self.assert_refused(write_bundle(Path(tmp) / "c1", s1), "contradiction")

            # R says command refused, but J has a durable action for that command
            s2 = build_m1()
            s2["writers"]["R"]["receipts"][0]["outcome"] = "refused"
            s2["writers"]["R"]["receipts"][0]["journal_order"] = None
            self.assert_refused(write_bundle(Path(tmp) / "c2", s2), "contradiction")

            # R.frames and V.presentations disagree on engine_revision for same (launch, frame_id)
            s3 = build_m1()
            s3["writers"]["V"]["presentations"][0]["engine_revision"] = 99
            self.assert_refused(write_bundle(Path(tmp) / "c3", s3), "contradiction")

            # O.deliveries and V.presentations disagree on frame_id
            s4 = build_m1()
            s4["writers"]["O"]["deliveries"][0]["frame_id"] = 999
            self.assert_refused(write_bundle(Path(tmp) / "c4", s4), "contradiction")

            # R.receipt cites input_seq whose launch disagrees with I.events
            s5 = build_m2()
            s5["writers"]["I"]["events"][5]["launch"] = 1
            self.assert_refused(write_bundle(Path(tmp) / "c5", s5), "contradiction")

    def test_condition_met_only_by_undone_action_fails(self):
        # M1.2: commit, undo, redo, THEN undo again -> head back at d0
        s1 = build_m1()
        a4 = action(4, "s-m1", 4, "undo", "session.undo", "d1", "d0", target=1)
        s1["writers"]["J"]["actions"].append(a4)
        s1["writers"]["R"]["receipts"].append(receipt(5, "s-m1", "session.undo", "committed", snap("d1", mv=stack(1, 1, 1, None)), snap("d0", mv=stack(0, 1, None, 1)), input_seq=4, journal_order=4))
        s1["writers"]["C"]["replay"]["s-m1"] = replay_of("d0", s1["writers"]["J"]["actions"])
        r1 = score_spec(s1)
        self.assertFalse(r1["passed"])
        self.assertEqual(row_status(r1, "M1.2")["status"], "fails")

        # M6.5: proposal committed in practice, then undone -> no surviving commit!
        s6 = build_m6()
        a_u = action(3, "s-m6-practice", 3, "undo", "session.undo", "o1", "o0", target=2)
        s6["writers"]["J"]["actions"].append(a_u)
        s6["writers"]["R"]["receipts"].append(receipt(3, "s-m6-practice", "session.undo", "committed", snap("o1", mv=stack(2, 2, 2, None)), snap("o0", mv=stack(1, 2, 1, 2)), input_seq=2, journal_order=3))
        s6["writers"]["C"]["replay"]["s-m6-practice"] = replay_of("o0", s6["writers"]["J"]["actions"])
        r6 = score_spec(s6)
        self.assertFalse(r6["passed"])
        self.assertEqual(row_status(r6, "M6.5")["status"], "fails")

        # M11.2: density increased (1 -> 2), then undone back to 1 -> fails!
        s11 = build_m11()
        p3 = frame_pack("M11", "run1/M11/1", "s-m11", 3, 12, 3, "h3", density_applied=1, density_selected=1)
        s11["writers"]["R"]["adoptions"].append(p3[0])
        s11["writers"]["R"]["frames"].append(p3[1])
        s11["writers"]["R"]["presented"].append(p3[2])
        s11["writers"]["V"]["presentations"].append(p3[3])
        s11["writers"]["O"]["deliveries"].append(p3[4])
        r11 = score_spec(s11)
        self.assertFalse(r11["passed"])
        self.assertEqual(row_status(r11, "M11.2")["status"], "fails")


if __name__ == "__main__":
    unittest.main()
