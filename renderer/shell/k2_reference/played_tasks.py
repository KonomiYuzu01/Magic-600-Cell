"""Executable condition table for K2 played short tasks (K2-J03, K2-J04).

One row for each of the 8 common conditions (G1..G8) and 53 short-task mandatory conditions
(M1.1..M11.4), plus 7 separate non-scoring observations. Sentences are loaded from tasks.json;
each row names its required K2-J03 writers (J, R, V, I, O, C) and accepts any genuine UI path
that satisfies the condition. Missing writers or fields yield "not provable", never a guess.
Standard library only.
"""
from __future__ import annotations

import dataclasses
import json
from typing import Any, Callable

from played import Evidence, MANIFEST_EXPECTED_KEYS, STATUS_FAILS, STATUS_HOLDS, STATUS_NOT_PROVABLE, TASKS_PATH

Verdict = tuple[str, str, str]
Predicate = Callable[[Evidence], Verdict]

COMMIT_ROWS = frozenset({
    "twist.apply", "operation.execute", "jumble.twist.menu", "jumble.word.commit",
    "jumble.on", "jumble.off", "file.log.import", "session.undo.partial",
})
MOVE_COMMIT_ROWS = frozenset({"twist.apply", "operation.execute", "jumble.twist.menu", "jumble.word.commit"})
PREVIEW_REQUIRED_UNITS = frozenset({"M1", "M3", "M4", "M6"})
ALTERED_DIGEST_CODES = frozenset({"altered_state_digest", "KN5:consistency.state_hash_mismatch", "LOG:state_digest_mismatch"})


@dataclasses.dataclass(frozen=True)
class ConditionRow:
    id: str
    unit: str
    sentence: str
    writers: tuple[str, ...]
    check: Predicate

    def writers_for(self, unit: str) -> tuple[str, ...]:
        return () if self.id == "G8" and unit not in ("M5", "M9") else self.writers


@dataclasses.dataclass(frozen=True)
class ObservationRow:
    id: str
    unit: str
    sentence: str
    writers: tuple[str, ...]
    observe: Callable[[Evidence], dict[str, Any]]


def _holds(reason: str, place: str) -> Verdict:
    return STATUS_HOLDS, reason, place


def _fails(reason: str, place: str) -> Verdict:
    return STATUS_FAILS, reason, place


def _np(reason: str, place: str) -> Verdict:
    return STATUS_NOT_PROVABLE, reason, place


def _load_sentences() -> tuple[dict[str, str], dict[str, list[str]], dict[str, list[str]]]:
    raw = json.loads(TASKS_PATH.read_text(encoding="utf-8"))
    return (
        {row["id"]: row["text"] for row in raw["common"]},
        {t["id"]: list(t["passed"]) for t in raw["tasks"]},
        {t["id"]: list(t.get("observed", [])) for t in raw["tasks"]},
    )


_COMMON_TEXT, _PASSED_TEXT, _OBSERVED_TEXT = _load_sentences()


def _need(ev: Evidence, *specs: tuple[str, str]) -> Verdict | None:
    for w, key in specs:
        if w == "fixture":
            if key not in ev.fixture:
                return _np(f"fixture.{key} missing", "manifest.json:fixture")
        elif (doc := ev.get(w)) is None or doc.get(key) is None:
            return _np(f"{w}.{key} missing", ev.place(w, key))
    return None


def _snapshot_diffs(before: dict[str, Any], after: dict[str, Any]) -> list[str]:
    return [k for k in ("digest", "locks", "move_history", "layout_history") if before.get(k) != after.get(k)]


def _session_actions(ev: Evidence, session: str | None = None) -> list[dict[str, Any]]:
    sid = ev.session if session is None else session
    return [a for a in (ev.get("J") or {}).get("actions", []) if a["session"] == sid]


def _prepared_orders(ev: Evidence, session: str | None = None) -> set[int]:
    sid = ev.session if session is None else session
    prep = (ev.get("C") or {}).get("prepared", {})
    if sid in prep:
        return set(prep[sid])
    return set(ev.fixture.get("prepared_orders" if sid == ev.session else "practice_prepared_orders", []))


def _new_actions(ev: Evidence, session: str | None = None) -> list[dict[str, Any]]:
    prep = _prepared_orders(ev, session)
    return [a for a in _session_actions(ev, session) if a["order"] not in prep]


def _surviving_orders(actions: list[dict[str, Any]], history: str = "move") -> list[int]:
    stack: list[int] = []
    redo: list[int] = []
    for act in actions:
        if act["history"] != history:
            continue
        if act["kind"] == "undo":
            if stack and act["target"] == stack[-1]:
                redo.append(stack.pop())
        elif act["kind"] == "redo":
            if redo and act["target"] == redo[-1]:
                stack.append(redo.pop())
        else:
            stack.append(act["order"])
            redo.clear()
    return stack


def _refusal_unchanged(ev: Evidence, rec: dict[str, Any]) -> Verdict:
    place = ev.place("R", f"receipts[{rec['seq']}]")
    if diffs := _snapshot_diffs(rec["before"], rec["after"]):
        return _fails(f"refused/cancelled action changed {', '.join(diffs)}", place)
    checks = (ev.get("C") or {}).get("refusal_checks")
    if checks is None:
        return _np("missing C.refusal_checks", ev.place("C", "refusal_checks"))
    chk = next((x for x in checks if x["receipt_seq"] == rec["seq"]), None)
    if chk is None:
        return _np(f"C.refusal_checks missing receipt {rec['seq']}", ev.place("C", "refusal_checks"))
    if not chk["unchanged"]:
        return _fails(f"C.refusal_checks reports change on receipt {rec['seq']}", ev.place("C", "refusal_checks"))
    return _holds("refused/cancelled action left state, locks and both histories unchanged", place)


# --- Common conditions G1..G8 (K2-J03) ---


def check_g1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "launches"), ("O", "preflight")):
        return err
    launches = ev.data["R"]["launches"]
    if not launches:
        return _np("R.launches is empty", ev.place("R", "launches"))
    blocks = [("O.preflight", ev.data["O"]["preflight"], ev.place("O", "preflight"))] + [
        (f"R.launches[{x['seq']}]", x, ev.place("R", f"launches[{x['seq']}]")) for x in launches
    ]
    for label, blk, plc in blocks:
        if blk["sample_mode"]:
            return _fails(f"{label} has sample_mode enabled", plc)
        for k in sorted(MANIFEST_EXPECTED_KEYS - {"sample_mode"}):
            if blk[k] != ev.expected[k]:
                return _fails(f"{label}.{k} is {blk[k]!r}, expected {ev.expected[k]!r}", plc)
    return _holds("launches and preflight match manifest with sample mode off", ev.place("R", "launches"))


def check_g2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "sessions"), ("J", "actions"), ("C", "replay")):
        return err
    replay = ev.data["C"]["replay"]
    for sess in ev.data["J"]["sessions"]:
        sid = sess["session"]
        if (rep := replay.get(sid)) is None:
            return _np(f"C.replay missing session {sid!r}", ev.place("C", "replay"))
        if sess["start_digest"] != rep["genesis_digest"]:
            return _fails(f"genesis digest mismatch for {sid}", ev.place("J", f"sessions({sid})"))
        if sid == ev.session and "start_digest" in ev.fixture and sess["start_digest"] != ev.fixture["start_digest"]:
            return _fails("primary session genesis != fixture.start_digest", ev.place("J", f"sessions({sid})"))
        s_acts = _session_actions(ev, sid)
        if len(s_acts) != len(rep["actions"]):
            return _fails(f"replay action count mismatch for {sid}", ev.place("C", f"replay.{sid}.actions"))
        for act, exp in zip(s_acts, rep["actions"]):
            dom = "jumble_poses" if act["kind"] in ("crossing", "jumble_move", "jumble_word") else "labels_259800"
            if act["order"] != exp["order"] or (exp["domain"] != dom and act["kind"] not in ("undo", "redo", "exit")):
                return _fails(f"order/domain mismatch at {sid}:{act['order']}", ev.place("C", f"replay.{sid}.actions"))
            if act["pre"] != exp["expected_pre"] or act["post"] != exp["expected_post"]:
                return _fails(f"digest mismatch at {sid}:{act['order']}", ev.place("J", f"actions({sid}:{act['order']})"))
        if (s_acts[-1]["post"] if s_acts else sess["start_digest"]) != rep["head_digest"]:
            return _fails(f"head digest mismatch for {sid}", ev.place("C", f"replay.{sid}.head_digest"))
    return _holds("independent replay matches every genesis, intermediate and final digest", ev.place("C", "replay"))


def check_g3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions"), ("R", "receipts"), ("C", "prepared")):
        return err
    prep_map = {sid: set(orders) for sid, orders in ev.data["C"]["prepared"].items()}
    if ev.session not in prep_map:
        return _np("C.prepared missing primary session", ev.place("C", "prepared"))
    for act in ev.data["J"]["actions"]:
        if act["kind"] in ("undo", "partial_undo") and act["target"] in prep_map.get(act["session"], set()):
            return _fails(f"journal {act['kind']} targets prepared order {act['target']}", ev.place("J", f"actions({act['session']}:{act['order']})"))
    for rec in ev.data["R"]["receipts"]:
        prep = prep_map.get(rec["session"], set())
        if rec.get("partial_target") in prep:
            return _fails(f"partial undo in receipt {rec['seq']} enters prepared order {rec['partial_target']}", ev.place("R", f"receipts[{rec['seq']}]"))
        if any(step in prep for step in rec.get("rollback_steps", [])):
            return _fails(f"rollback step in receipt {rec['seq']} targets a prepared order", ev.place("R", f"receipts[{rec['seq']}]"))
    return _holds("no undo, partial undo or rollback targeted a prepared action", ev.place("J", "actions"))


def check_g4(ev: Evidence) -> Verdict:
    if err := _need(ev, ("I", "events"), ("R", "receipts"), ("V", "presentations"), ("O", "deliveries"), ("O", "decisions")):
        return err
    i_seqs = {e["seq"] for e in ev.data["I"]["events"]}
    previews = {p["preview_id"]: p for p in ev.data["R"].get("previews", [])}
    v_seq = {p["seq"]: p for p in ev.data["V"]["presentations"]}
    dlv_by_p: dict[int, list[dict[str, Any]]] = {}
    for d in ev.data["O"]["deliveries"]:
        dlv_by_p.setdefault(d["presentation_seq"], []).append(d)
    dec_by_in = {iseq: dec for dec in ev.data["O"]["decisions"] for iseq in dec["input_seqs"]}

    used: dict[int, int] = {}
    for rec in ev.data["R"]["receipts"]:
        if rec["outcome"] != "committed":
            continue
        is_commit = rec["row"] in COMMIT_ROWS or (
            rec["before"]["digest"] != rec["after"]["digest"]
            and rec["row"] not in ("session.undo", "session.redo", "layout.undo", "layout.redo", "session.rollback")
        )
        if not is_commit:
            continue
        iseq, plc = rec["input_seq"], ev.place("R", f"receipts[{rec['seq']}]")
        if iseq is None or iseq not in i_seqs:
            return _fails(f"commit receipt {rec['seq']} lacks a routed user event", plc)
        if iseq in used:
            return _fails(f"user event {iseq} reused for commits {used[iseq]} and {rec['seq']}", plc)
        used[iseq] = rec["seq"]
        if ev.unit in PREVIEW_REQUIRED_UNITS and rec["row"] in MOVE_COMMIT_ROWS:
            if "previews" not in ev.data["R"]:
                return _np("R.previews missing", ev.place("R", "previews"))
            prev = previews.get(rec["preview_id"])
            if prev is None:
                return _fails(f"commit receipt {rec['seq']} lacks bound preview", plc)
            if prev.get("replaced_by") is not None:
                return _fails(f"preview {prev['preview_id']} was replaced", ev.place("R", f"previews[{prev['seq']}]"))
            dec = dec_by_in.get(iseq)
            if dec is None:
                return _fails(f"commit input {iseq} lacks a driver decision", ev.place("O", "decisions"))
            ok = any(
                (pi := p.get("preview")) and pi.get("preview_id") == prev["preview_id"] and pi.get("generation") == prev["generation"]
                and p["confirmed"] and p["visible"] and not p["clipped"] and not p["occluded"]
                and any(d["seq"] <= dec["after_delivery_seq"] for d in dlv_by_p.get(p["seq"], []))
                for p in v_seq.values()
            )
            if not ok:
                return _fails(f"preview {prev['preview_id']} was not visibly delivered before decision", ev.place("V", "presentations"))
    return _holds("every new commit has its own user event and required delivered preview", ev.place("R", "receipts"))


def check_g5(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "receipts")):
        return err
    refused = [x for x in ev.data["R"]["receipts"] if x["outcome"] == "refused"]
    for rec in refused:
        st, rsn, plc = _refusal_unchanged(ev, rec)
        if st != STATUS_HOLDS:
            return st, rsn, plc
    return _holds(f"all {len(refused)} refused action(s) left state, locks and both histories unchanged", ev.place("R", "receipts"))


def check_g6(ev: Evidence) -> Verdict:
    if err := _need(ev, ("I", "events"), ("R", "receipts"), ("V", "selections")):
        return err
    i_seqs = {e["seq"] for e in ev.data["I"]["events"]}
    for rec in ev.data["R"]["receipts"]:
        if (orig := rec.get("choice_origin")) is not None and (orig != "solver" or rec["input_seq"] not in i_seqs):
            return _fails(f"receipt {rec['seq']} used program choice origin {orig!r}", ev.place("R", f"receipts[{rec['seq']}]"))
    for tr in ev.data["R"].get("target_transitions", []):
        if tr["origin"] != "solver" or (tr["target"] is not None and tr["input_seq"] not in i_seqs):
            return _fails(f"unsolicited target {tr['target']!r} by {tr['origin']!r}", ev.place("R", f"target_transitions[{tr['seq']}]"))
    for sel in ev.data["V"]["selections"]:
        if sel["preselected"] or (sel["value"] is not None and sel["input_seq"] not in i_seqs):
            return _fails(f"unsolicited UI selection {sel['kind']}={sel['value']!r}", ev.place("V", f"selections[{sel['seq']}]"))
    return _holds("no target, cap, macro or move was named or picked by the program", ev.place("V", "selections"))


def check_g7(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "adoptions"), ("R", "frames"), ("R", "presented"), ("V", "presentations")):
        return err
    adoptions = ev.data["R"]["adoptions"]
    if not adoptions:
        return _np("R.adoptions is empty", ev.place("R", "adoptions"))
    pres_r = {(p["launch"], p["device_epoch"], p["surface"], p["surface_generation"], p["frame_id"]) for p in ev.data["R"]["presented"]}
    pres_v = {(p["launch"], p["device_epoch"], p["surface"], p["surface_generation"], p["frame_id"]) for p in ev.data["V"]["presentations"] if p["confirmed"]}
    for a in adoptions:
        join = (a["launch"], a["device_epoch"], a["surface"], a["surface_generation"])
        ok = any(
            (f["launch"], f["device_epoch"], f["surface"], f["surface_generation"]) == join
            and f["engine_revision"] >= a["engine_revision"] and f["publication_revision"] >= a["engine_revision"]
            and (*join, f["frame_id"]) in pres_r and (*join, f["frame_id"]) in pres_v
            for f in ev.data["R"]["frames"]
        )
        if not ok:
            return _fails(f"adopted revision {a['engine_revision']} on {join} has no confirmed presentation", ev.place("R", f"adoptions[{a['seq']}]"))
    return _holds(f"all {len(adoptions)} adopted state(s) joined to confirmed presented frames", ev.place("R", "adoptions"))


def check_g8(ev: Evidence) -> Verdict:
    fin = (ev.get("O") or {}).get("finish")
    if ev.unit not in ("M5", "M9") and (not fin or not fin.get("claims")):
        return _holds("no verbal finish answer required for this unit", "manifest.json:unit")
    if err := _need(ev, ("O", "finish"), ("O", "deliveries"), ("V", "presentations"), ("C", "expected_facts")):
        return err
    v_seq = {p["seq"]: p for p in ev.data["V"]["presentations"]}
    shown: dict[str, set[Any]] = {}
    for d in ev.data["O"]["deliveries"]:
        if d["seq"] <= fin["delivery_seq"] and d["seq"] < fin["seq"]:
            p = v_seq.get(d["presentation_seq"])
            if p and p["visible"] and not p["clipped"] and not p["occluded"] and p.get("facts"):
                for k, val in p["facts"].items():
                    shown.setdefault(k, set()).add(val)
    for k, exp in ev.data["C"]["expected_facts"].items():
        if k not in fin["claims"] or fin["claims"][k] != exp:
            return _fails(f"finish fact {k!r} missing or wrong", ev.place("O", "finish"))
        if exp not in shown.get(k, set()):
            return _fails(f"fact {k}={exp!r} was not visibly delivered before finish", ev.place("V", "presentations"))
    return _holds("every finish answer fact was visibly delivered before finish", ev.place("O", "finish"))


# --- M1..M11 mandatory task conditions (K2-J04) ---


def check_m1_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "previews"), ("V", "presentations"), ("C", "preview_literals"), ("fixture", "start_digest")):
        return err
    d0 = ev.fixture["start_digest"]
    for prev in ev.data["R"]["previews"]:
        lit = ev.data["C"]["preview_literals"].get(str(prev["preview_id"]))
        if prev["base_digest"] != d0 or not lit or lit["is_identity"] or lit["turn_count"] != 1:
            continue
        for p in ev.data["V"]["presentations"]:
            pi = p.get("preview") or {}
            if (
                pi.get("preview_id") == prev["preview_id"] and p["confirmed"] and p["visible"]
                and pi.get("live_digest") == d0 and pi.get("full_effect") is True
                and pi.get("omitted_collateral", 1) == 0 and sorted(pi.get("collateral", [])) == sorted(lit["collateral"])
            ):
                return _holds(f"preview {prev['preview_id']} showed 1 nonidentity turn with full effect at d0", ev.place("V", f"presentations[{p['seq']}]"))
    return _fails("no visible full-effect preview of one nonidentity turn at d0", ev.place("V", "presentations"))


def check_m1_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions"), ("R", "receipts"), ("C", "replay"), ("fixture", "start_digest")):
        return err
    d0 = ev.fixture["start_digest"]
    moves = [a for a in _new_actions(ev) if a["history"] == "move"]
    if len(moves) != 3:
        return _fails(f"expected 3 move actions (commit, undo, redo), got {len(moves)}", ev.place("J", "actions"))
    a1, a2, a3 = moves
    d1 = a1["post"]
    if d1 == d0 or (a1["kind"], a2["kind"], a3["kind"]) != ("commit", "undo", "redo"):
        return _fails("expected nonidentity commit, undo, redo", ev.place("J", "actions"))
    if a2["target"] != a1["order"] or a3["target"] != a1["order"] or [a1["pre"], a1["post"], a2["post"], a3["post"]] != [d0, d1, d0, d1]:
        return _fails("targets or digest sequence != [d0, d1, d0, d1]", ev.place("J", "actions"))
    rec = next((x for x in ev.data["R"]["receipts"] if x["session"] == ev.session and x["journal_order"] == a1["order"]), None)
    if rec is None or rec["preview_id"] is None:
        return _fails("first commit lacks preview link", ev.place("R", "receipts"))
    if (ev.data["C"]["replay"].get(ev.session) or {}).get("head_digest") != d1:
        return _fails("replay head is not d1", ev.place("C", f"replay.{ev.session}"))
    return _holds("d0, d1, d0, d1 reached by previewed commit, undo, redo", ev.place("J", "actions"))


def check_m1_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("V", "camera_transforms"), ("R", "receipts")):
        return err
    mats = [x["matrix"] for x in ev.data["V"]["camera_transforms"]]
    if len(mats) < 3 or not any(m != mats[0] for m in mats[1:-1]) or mats[-1] != mats[0]:
        return _fails("camera did not move and return", ev.place("V", "camera_transforms"))
    if any(rec["before"]["layout_history"] != rec["after"]["layout_history"] for rec in ev.data["R"]["receipts"]):
        return _fails("camera movement created a layout history entry", ev.place("R", "receipts"))
    return _holds("camera moved and returned with no history entry", ev.place("V", "camera_transforms"))


def check_m2_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions"), ("C", "history_classification")):
        return err
    hc = ev.data["C"]["history_classification"]
    mv, ly = hc.get("new_move_orders", []), hc.get("new_layout_orders", [])
    if len(mv) != 2 or len(ly) != 1 or not set(mv + ly) <= {a["order"] for a in _new_actions(ev)}:
        return _fails(f"expected 2 moves and 1 layout step, got {len(mv)} and {len(ly)}", ev.place("C", "history_classification"))
    return _holds("two move commits and one layout step recorded", ev.place("C", "history_classification"))


def check_m2_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("V", "presentations"), ("R", "receipts")):
        return err
    for p in ev.data["V"]["presentations"]:
        if p["confirmed"] and p["visible"]:
            for vw in p.get("views", []):
                if vw.get("source_kind") == "historical" and vw.get("state_digest") and vw.get("live_head_digest") and vw["state_digest"] != vw["live_head_digest"]:
                    return _holds("historical view shown while live head differed", ev.place("V", f"presentations[{p['seq']}]"))
    return _fails("no historical view of state a shown while live head was ab", ev.place("V", "presentations"))


def check_m2_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions")):
        return err
    acts = _new_actions(ev)
    moves = [a["order"] for a in acts if a["history"] == "move" and a["kind"] == "commit"]
    layouts = [a["order"] for a in acts if a["history"] == "layout" and a["kind"] not in ("undo", "redo")]
    if len(moves) < 2 or not layouts:
        return _fails("missing two move commits or layout step", ev.place("J", "actions"))
    m_undos = [a["target"] for a in acts if a["history"] == "move" and a["kind"] == "undo"]
    l_undos = [a["target"] for a in acts if a["history"] == "layout" and a["kind"] == "undo"]
    if moves[0] in m_undos or moves[1] not in m_undos or layouts[0] not in l_undos:
        return _fails("did not undo exactly move b and layout L1", ev.place("J", "actions"))
    return _holds("both move b and layout L1 were undone", ev.place("J", "actions"))


def check_m2_4(ev: Evidence) -> Verdict:
    if err := _need(ev, ("O", "process_exits"), ("R", "launches"), ("R", "pre_exit_snapshot")):
        return err
    launches = ev.data["R"]["launches"]
    if not any(x["clean_exit"] for x in ev.data["O"]["process_exits"]):
        return _fails("no clean process exit recorded", ev.place("O", "process_exits"))
    if len(launches) < 2 or launches[-1]["session_epoch"] <= launches[0]["session_epoch"]:
        return _fails("no fresh launch with strictly greater epoch", ev.place("R", "launches"))
    pre, post = ev.data["R"]["pre_exit_snapshot"], launches[-1].get("resume_snapshot")
    if post is None:
        return _np("post-restart launch missing resume_snapshot", ev.place("R", "launches"))
    for k in ("digest", "locks", "move_history", "layout_history", "layout", "dirty_documents"):
        if k not in pre or k not in post:
            return _np(f"missing {k} in restart snapshots", ev.place("R", "pre_exit_snapshot"))
        if pre[k] != post[k]:
            return _fails(f"restart did not preserve {k}", ev.place("R", f"launches[{launches[-1]['seq']}]"))
    if post["move_history"]["redo_target"] is None or post["layout_history"]["redo_target"] is None:
        return _fails("restart lost a redo target", ev.place("R", f"launches[{launches[-1]['seq']}]"))
    return _holds("real exit and fresh epoch preserved head, both redos, locks, layout and dirty text", ev.place("R", "launches"))


def check_m2_5(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions"), ("R", "receipts")):
        return err
    acts = _new_actions(ev)
    m_redos = [a for a in acts if a["history"] == "move" and a["kind"] == "redo"]
    l_redos = [a for a in acts if a["history"] == "layout" and a["kind"] == "redo"]
    if not m_redos or not l_redos:
        return _fails("missing move redo or layout redo", ev.place("J", "actions"))
    by_order = {x["journal_order"]: x for x in ev.data["R"]["receipts"] if x["session"] == ev.session and x["journal_order"] is not None}
    for act, other in [*((a, "layout_history") for a in m_redos), *((a, "move_history") for a in l_redos)]:
        if (rec := by_order.get(act["order"])) is None:
            return _np(f"missing receipt for order {act['order']}", ev.place("R", "receipts"))
        if rec["before"][other] != rec["after"][other]:
            return _fails(f"redo order {act['order']} altered {other}", ev.place("R", f"receipts[{rec['seq']}]"))
    if m_redos[-1]["target"] not in _surviving_orders(acts, "move") or l_redos[-1]["target"] not in _surviving_orders(acts, "layout"):
        return _fails("redone move or layout step did not survive", ev.place("J", "actions"))
    return _holds("each redo changed only its own history and survived", ev.place("R", "receipts"))


def check_m3_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("I", "events"), ("R", "receipts"), ("R", "lists")):
        return err
    named, i_seqs = ev.fixture.get("named", {}), {e["seq"] for e in ev.data["I"]["events"]}
    live_gens = {x["generation"] for x in ev.data["R"]["lists"] if x["kind"] == "setup" and x["live"]}
    got = {"target": False, "buffer_a": False, "buffer_b": False, "macro": False, "setup": False}
    for rec in ev.data["R"]["receipts"]:
        if rec["outcome"] != "committed" or rec.get("choice_origin") != "solver" or rec["input_seq"] not in i_seqs:
            continue
        args = rec.get("args") or {}
        if rec["row"] == "target.current.set" and args.get("piece") == named.get("X"):
            got["target"] = True
        elif rec["row"] == "buffer.assign" and args.get("role") == "A" and args.get("position") == named.get("A"):
            got["buffer_a"] = True
        elif rec["row"] == "buffer.assign" and args.get("role") == "B" and args.get("position") == named.get("B"):
            got["buffer_b"] = True
        elif rec["row"] == "macro.add" and rec.get("chosen_ref"):
            got["macro"] = True
        elif rec["row"] == "setup.row.use" and rec.get("is_list_live") is True and rec.get("list_generation") in live_gens:
            got["setup"] = True
    if missing := [k for k, ok in got.items() if not ok]:
        return _fails(f"solver did not explicitly assign/pick: {', '.join(missing)}", ev.place("R", "receipts"))
    return _holds("solver assigned target, unswapped buffers, macro and live setup row", ev.place("R", "receipts"))


def check_m3_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "previews"), ("C", "phase_expansion"), ("V", "presentations"), ("J", "actions")):
        return err
    pe = ev.data["C"]["phase_expansion"]
    if not (pe.get("prepare_is_setup_inverse") and pe.get("core_is_macro") and pe.get("cleanup_is_setup")):
        return _fails("phase composition is not Prepare=setup^-1, Core=macro, Cleanup=setup", ev.place("C", "phase_expansion"))
    surv = set(_surviving_orders(_new_actions(ev), "move"))
    commits = [a for a in _new_actions(ev) if a["kind"] == "commit" and a["order"] in surv and a["literal"] == pe["expected_literal"]]
    if not commits:
        return _fails("no surviving commit executes the phase-composed word", ev.place("J", "actions"))
    rec = next((x for x in ev.data["R"].get("receipts", []) if x["session"] == ev.session and x["journal_order"] == commits[-1]["order"]), None)
    if rec is None or rec["preview_id"] is None:
        return _fails("commit lacks bound preview", ev.place("R", "receipts"))
    ok = any(
        (pi := p.get("preview")) and pi.get("preview_id") == rec["preview_id"] and p["confirmed"] and p["visible"]
        and pi.get("full_effect") is True and pi.get("omitted_collateral", 1) == 0
        and sorted(pi.get("collateral", [])) == sorted(pe.get("collateral", []))
        for p in ev.data["V"]["presentations"]
    )
    if not ok:
        return _fails("full effect of phase-composed word was not visibly shown", ev.place("V", "presentations"))
    return _holds("commit executed Prepare/Core/Cleanup word after visible full effect", ev.place("J", f"actions({ev.session}:{commits[-1]['order']})"))


def check_m3_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("C", "positions"), ("J", "sessions"), ("J", "actions")):
        return err
    pos = ev.data["C"]["positions"]
    if any(pos["final_positions"].get(p) != pos["expected_home"].get(p) for p in ("X", "Z")):
        return _fails("X or Z is not at home position", ev.place("C", "positions"))
    if not pos.get("locked_labels_preserved"):
        return _fails("locked orbits lost full position/orientation labels", ev.place("C", "positions"))
    locks = set(ev.fixture.get("locks", []))
    for act in _new_actions(ev):
        if not locks <= set(act["orbits"]):
            return _fails(f"original lock released at order {act['order']}", ev.place("J", f"actions({ev.session}:{act['order']})"))
    return _holds("X and Z home with original locks and full locked labels preserved", ev.place("C", "positions"))


def check_m3_4(ev: Evidence) -> Verdict:
    if err := _need(ev, ("I", "events"), ("R", "target_transitions")):
        return err
    i_seqs, x = {e["seq"] for e in ev.data["I"]["events"]}, ev.fixture.get("named", {}).get("X")
    for tr in ev.data["R"]["target_transitions"]:
        if tr["origin"] != "solver" or (tr["target"] is not None and (tr["target"] != x or tr["input_seq"] not in i_seqs)):
            return _fails(f"program or unsolicited target transition {tr['target']!r}", ev.place("R", f"target_transitions[{tr['seq']}]"))
    return _holds("no next target was set by the program", ev.place("R", "target_transitions"))


def check_m3_5(ev: Evidence) -> Verdict:
    if err := _need(ev, ("C", "head_digest"), ("fixture", "target_digest")):
        return err
    if ev.data["C"]["head_digest"] != ev.fixture["target_digest"]:
        return _fails(f"head {ev.data['C']['head_digest']!r} != target {ev.fixture['target_digest']!r}", ev.place("C", "head_digest"))
    return _holds("final head matches sealed target digest", ev.place("C", "head_digest"))


def check_m4_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "recordings"), ("J", "workspace_records"), ("C", "recorded_word")):
        return err
    recs = ev.data["R"]["recordings"]
    evs = {e["event"] for e in recs}
    turns = {e["turn"] for e in recs if e["event"] == "turn" and e["turn"]}
    rw = ev.data["C"]["recorded_word"]
    if not {"start", "stop"} <= evs or len(turns) < 2 or rw["distinct_turns"] < 2 or rw["is_identity"]:
        return _fails("recording lacked >= 2 distinct turns or was identity", ev.place("C", "recorded_word"))
    if not any(w["kind"] == "recording" and w["digest"] == rw["digest"] for w in ev.data["J"]["workspace_records"]):
        return _fails("recorded word absent from J.workspace_records", ev.place("J", "workspace_records"))
    return _holds("real recording of distinct turns and nonidentity", ev.place("C", "recorded_word"))


def check_m4_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "receipts"), ("R", "recordings")):
        return err
    stops = [e for e in ev.data["R"]["recordings"] if e["event"] == "stop"]
    saves = [x for x in ev.data["R"]["receipts"] if x["row"] == "macro.save" and x["outcome"] == "committed"]
    if not stops or not saves:
        return _fails("missing recording stop or macro.save receipt", ev.place("R", "receipts"))
    if any(s["before_digest"] != s["after_digest"] for s in stops) or any(s["before"]["digest"] != s["after"]["digest"] for s in saves):
        return _fails("stopping or saving changed puzzle state", ev.place("R", "receipts"))
    return _holds("stopping and saving left puzzle state unchanged", ev.place("R", "receipts"))


def check_m4_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "macros"), ("C", "recorded_word")):
        return err
    rw = ev.data["C"]["recorded_word"]
    if any(m["letters"] == rw["letters"] and m["digest"] == rw["digest"] and m["origin"] == "recording" for m in ev.data["J"]["macros"]):
        return _holds("saved macro carries recorded letters, digest and recording origin", ev.place("J", "macros"))
    return _fails("no saved macro matches recorded letters, digest and origin 'recording'", ev.place("J", "macros"))


def check_m4_4(ev: Evidence) -> Verdict:
    if err := _need(ev, ("O", "process_exits"), ("R", "launches"), ("R", "library_loads"), ("R", "previews"), ("R", "receipts"), ("V", "presentations"), ("J", "actions"), ("J", "macros")):
        return err
    launches = ev.data["R"]["launches"]
    if not any(x["clean_exit"] for x in ev.data["O"]["process_exits"]) or len(launches) < 2 or launches[-1]["session_epoch"] <= launches[0]["session_epoch"]:
        return _fails("missing clean exit or fresh post-restart epoch", ev.place("R", "launches"))
    ep = launches[-1]["session_epoch"]
    saved = {m["revision"]: m["digest"] for m in ev.data["J"]["macros"] if m["origin"] == "recording"}
    loads = [x for x in ev.data["R"]["library_loads"] if x["epoch"] == ep and x["macro_revision"] in saved]
    if not loads:
        return _fails("saved macro not loaded from library after restart", ev.place("R", "library_loads"))
    surv = set(_surviving_orders(_new_actions(ev), "move"))
    commits = [a for a in _new_actions(ev) if a["epoch"] == ep and a["kind"] == "commit" and a["order"] in surv]
    if len(commits) != 1 or commits[0]["literal"] != loads[-1]["digest"]:
        return _fails("expected one surviving post-restart commit with recorded digest", ev.place("J", "actions"))
    rec = next((x for x in ev.data["R"]["receipts"] if x["session"] == ev.session and x["journal_order"] == commits[0]["order"]), None)
    prev = next((p for p in ev.data["R"]["previews"] if rec and p["preview_id"] == rec["preview_id"]), None)
    if prev is None or prev["epoch"] != ep or prev.get("macro_revision") not in saved:
        return _fails("post-restart commit used stale preview or manual retyping", ev.place("R", "previews"))
    if not any((p.get("preview") or {}).get("preview_id") == prev["preview_id"] and p["confirmed"] and p["visible"] for p in ev.data["V"]["presentations"]):
        return _fails("fresh post-restart preview was not visibly presented", ev.place("V", "presentations"))
    return _holds("restart, library load, fresh preview and single commit verified", ev.place("J", f"actions({ev.session}:{commits[0]['order']})"))


def check_m4_5(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "receipts"), ("J", "macros"), ("J", "actions")):
        return err
    saved = {m["revision"]: m["digest"] for m in ev.data["J"]["macros"] if m["origin"] == "recording"}
    surv = set(_surviving_orders(_new_actions(ev), "move"))
    by_order = {a["order"]: a for a in _new_actions(ev)}
    for rec in ev.data["R"]["receipts"]:
        rev = rec.get("resolved_macro_revision")
        if rec["outcome"] == "committed" and rec["session"] == ev.session and rec["journal_order"] in surv and rev in saved:
            if (act := by_order.get(rec["journal_order"])) and act["literal"] == saved[rev]:
                return _holds(f"commit resolved from saved macro revision {rev}", ev.place("R", f"receipts[{rec['seq']}]"))
    return _fails("no surviving commit resolved from saved library revision", ev.place("R", "receipts"))


def check_m5_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("V", "presentations")):
        return err
    if (q := ev.fixture.get("named", {}).get("Q")) is None:
        return _np("fixture.named.Q missing", "manifest.json:fixture")
    seen = {vw.get("view") for p in ev.data["V"]["presentations"] if p["confirmed"] and p["visible"] for vw in p.get("views", []) if vw.get("located_piece") == q}
    if not {"local", "global"} <= seen:
        return _fails(f"piece Q not located in both Local and Global views (seen={sorted(seen)})", ev.place("V", "presentations"))
    return _holds("piece Q located in both Local and Global views", ev.place("V", "presentations"))


def check_m5_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("C", "piece_positions")):
        return err
    if (qp := ev.data["C"]["piece_positions"].get("Q")) is None:
        return _np("C.piece_positions.Q missing", ev.place("C", "piece_positions"))
    if qp["before"] == qp["after_turn"] or qp["final"] == qp["before"]:
        return _fails(f"Q place did not change and survive: {qp}", ev.place("C", "piece_positions"))
    return _holds(f"Q moved from {qp['before']} to {qp['final']}", ev.place("C", "piece_positions"))


def check_m5_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "filters"), ("V", "presentations"), ("C", "layer_members")):
        return err
    if not any(f["event"] == "define" and f["predicate"].get("layer") == 2 and f["predicate"].get("cell") == 1 for f in ev.data["R"]["filters"]):
        return _fails("second layer around cell 1 predicate not defined", ev.place("R", "filters"))
    shown = [(p["seq"], p["filter_count"]) for p in ev.data["V"]["presentations"] if p["confirmed"] and p["visible"] and p.get("filter_count")]
    if not shown:
        return _fails("no visible filter count shown", ev.place("V", "presentations"))
    for pseq, fc in shown:
        exp = ev.data["C"]["layer_members"].get(str(fc["revision"]))
        if exp is None:
            return _np(f"C.layer_members missing rev {fc['revision']}", ev.place("C", "layer_members"))
        if sorted(fc.get("members", [])) != sorted(exp) or fc.get("count") != len(exp):
            return _fails(f"filter members/count at rev {fc['revision']} disagree with model", ev.place("V", f"presentations[{pseq}]"))
    return _holds("filter places and counts match independent puzzle model", ev.place("V", "presentations"))


def check_m5_4(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "saved_filters"), ("J", "actions"), ("R", "filters"), ("V", "presentations")):
        return err
    if not ev.data["J"]["saved_filters"]:
        return _fails("no filter saved in journal", ev.place("J", "saved_filters"))
    saved = ev.data["J"]["saved_filters"][0]
    turns = [a for a in _new_actions(ev) if a["history"] == "move" and a["kind"] == "commit"]
    if not turns:
        return _fails("no committed turn recorded", ev.place("J", "actions"))
    loads = [f for f in ev.data["R"]["filters"] if f["event"] == "load" and f["digest"] == saved["digest"] and (f["journal_order"] or 0) > turns[-1]["order"]]
    if not loads:
        return _fails("saved filter not reloaded after turn", ev.place("R", "filters"))
    post_rev = loads[-1]["revision"]
    if any(p["confirmed"] and p["visible"] and (fc := p.get("filter_count")) and fc.get("revision", 0) >= post_rev and fc.get("filter_digest") == saved["digest"] for p in ev.data["V"]["presentations"]):
        return _holds("filter saved, reloaded after turn, and recounted at post-turn revision", ev.place("V", "presentations"))
    return _fails("recount used cached pre-turn result", ev.place("V", "presentations"))


def check_m5_5(ev: Evidence) -> Verdict:
    if err := _need(ev, ("O", "finish"), ("V", "presentations"), ("C", "expected_facts")):
        return err
    exp, claims = ev.data["C"]["expected_facts"], ev.data["O"]["finish"]["claims"]
    for k in ("q_position", "q_in_layer"):
        if k not in exp:
            return _np(f"C.expected_facts missing {k}", ev.place("C", "expected_facts"))
        if k not in claims or claims[k] != exp[k]:
            return _fails(f"finish {k} missing or wrong", ev.place("O", "finish"))
    return check_g8(ev)


def check_m5_6(ev: Evidence) -> Verdict:
    if err := _need(ev, ("I", "events"), ("J", "actions")):
        return err
    for row in ev.data["I"]["events"]:
        delta = row.get("journal_order_delta")
        if delta is None:
            return _np(f"I.events[{row['seq']}] missing journal_order_delta", ev.place("I", f"events[{row['seq']}]"))
        if (row["kind"] == "display" and delta != 0) or (row["kind"] != "display" and delta > 1):
            return _fails(f"unexpected journal order delta {delta} for {row['action']!r}", ev.place("I", f"events[{row['seq']}]"))
    if len(ev.data["J"].get("saved_filters", [])) > 1:
        return _fails("hidden duplicate filter save in journal", ev.place("J", "saved_filters"))
    return _holds("display changes made no history and each durable write made one", ev.place("I", "events"))


def check_m6_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "sessions"), ("R", "practice")):
        return err
    pr = ev.data["R"]["practice"]
    sess = next((s for s in ev.data["J"]["sessions"] if s["session"] == pr["practice_session"]), None)
    if pr["practice_session"] == ev.session or pr["parent_session"] != ev.session or pr["profile"] != "solving" or not sess or sess["profile"] != "solving":
        return _fails("practice session is not a separate solving child session", ev.place("R", "practice"))
    return _holds(f"separate practice solving session {pr['practice_session']!r} opened", ev.place("R", "practice"))


def check_m6_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("I", "editor_edits"), ("C", "reconstructed_source")):
        return err
    rs = ev.data["C"]["reconstructed_source"]
    if not ev.data["I"]["editor_edits"] or rs.get("externally_loaded") or rs.get("edition") != "6cs-1" or not rs.get("matches_saved"):
        return _fails("source was not typed in 6cs-1 in this unit", ev.place("C", "reconstructed_source"))
    return _holds("6cs-1 source reconstructed from typed edits in this unit", ev.place("C", "reconstructed_source"))


def check_m6_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "documents"), ("R", "compiles")):
        return err
    docs = ev.data["R"]["documents"]
    saves = [d for d in docs if d["event"] == "save"]
    passing = [cp for cp in ev.data["R"]["compiles"] if cp["passed"] and cp["edition"] == "6cs-1"]
    if not saves or not passing:
        return _fails("missing save or passing 6cs-1 compile", ev.place("R", "compiles"))
    sv = saves[-1]
    reopens = [d for d in docs if d["event"] == "reopen" and d["seq"] > sv["seq"] and d["fresh_read"] and d["digest"] == sv["digest"]]
    if not reopens:
        return _fails("no fresh reopen read of saved bytes", ev.place("R", "documents"))
    if any(d["seq"] > reopens[-1]["seq"] and d["event"] == "edit" and d["digest"] != sv["digest"] for d in docs):
        return _fails("source byte changed after reopen/compile", ev.place("R", "documents"))
    if not any(cp["source_digest"] == sv["digest"] for cp in passing):
        return _fails("compile source digest disagrees with saved/reopened bytes", ev.place("R", "compiles"))
    return _holds("passing compile matches saved and freshly reopened bytes", ev.place("R", "compiles"))


def check_m6_4(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "runs"), ("R", "compiles")):
        return err
    mods = {cp["module_digest"] for cp in ev.data["R"]["compiles"] if cp["passed"]}
    for run in ev.data["R"]["runs"]:
        if run["kind"] == "program" and run["genuine_run"] and run.get("module_digest") in mods and run.get("entry") and run.get("author_class") == "own" and run.get("output_digest"):
            return _holds(f"genuine own program run {run['run_id']} verified", ev.place("R", f"runs[{run['seq']}]"))
    return _fails("no genuine own program run matching compiled module", ev.place("R", "runs"))


def check_m6_5(ev: Evidence) -> Verdict:
    if err := _need(ev, ("C", "proposal_expansion"), ("V", "presentations"), ("I", "events"), ("J", "actions")):
        return err
    pe = ev.data["C"]["proposal_expansion"]
    if pe.get("turn_count") != 2:
        return _fails(f"proposal has {pe.get('turn_count')} turns, expected 2", ev.place("C", "proposal_expansion"))
    psid = next((s for s in ev.allowed_sessions if s != ev.session), None)
    if psid is None:
        return _fails("no practice session found", ev.place("J", "actions"))
    p_acts = _new_actions(ev, psid)
    surv = set(_surviving_orders(p_acts, "move"))
    hits = [a for a in p_acts if a["kind"] == "commit" and a["literal"] == pe["digest"] and a["order"] in surv]
    if len(hits) != 1:
        return _fails(f"expected 1 surviving proposal commit in practice, got {len(hits)}", ev.place("J", "actions"))
    if not any(p["confirmed"] and p["visible"] and (p.get("preview") or {}).get("literal") == pe["digest"] for p in ev.data["V"]["presentations"]):
        return _fails("proposal preview was not visibly presented", ev.place("V", "presentations"))
    if not any(e["session"] == psid and e["kind"] in ("key", "click") and "execute" in e["action"] for e in ev.data["I"]["events"]):
        return _fails("no explicit commit press for proposal", ev.place("I", "events"))
    return _holds("two-turn proposal presented and committed once in practice", ev.place("J", f"actions({psid}:{hits[0]['order']})"))


def check_m6_6(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions"), ("R", "practice")):
        return err
    if orig_new := _new_actions(ev, ev.session):
        return _fails("original session recorded new actions (even if undone)", ev.place("J", f"actions({ev.session}:{orig_new[0]['order']})"))
    pr = ev.data["R"]["practice"]
    if diffs := _snapshot_diffs(pr["original_before"], pr["original_after"]):
        return _fails(f"original snapshot changed on {', '.join(diffs)}", ev.place("R", "practice"))
    return _holds("original state and both histories completely unchanged", ev.place("J", "actions"))


def check_m7_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions"), ("C", "exact_poses")):
        return err
    acts = _new_actions(ev)
    if not any(a["kind"] == "crossing" and a.get("crossing") for a in acts) or not any(a["kind"] in ("jumble_move", "jumble_word") for a in acts):
        return _fails("missing real crossing or jumble move", ev.place("J", "actions"))
    if ev.data["C"]["exact_poses"].get("off_lattice_count", 0) <= 0:
        return _fails("poses stayed on lattice", ev.place("C", "exact_poses"))
    return _holds("real crossing and off-lattice poses verified", ev.place("C", "exact_poses"))


def check_m7_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "receipts"), ("V", "presentations")):
        return err
    refused = [x for x in ev.data["R"]["receipts"] if x["row"] == "jumble.off" and x["outcome"] == "refused"]
    if not refused:
        return _fails("no refused jumble.off attempt", ev.place("R", "receipts"))
    for rec in refused:
        if not rec["code"]:
            return _fails("refused jumble.off lacked error code", ev.place("R", f"receipts[{rec['seq']}]"))
        st, rsn, plc = _refusal_unchanged(ev, rec)
        if st != STATUS_HOLDS:
            return st, rsn, plc
    if not any(p["confirmed"] and p["visible"] and p.get("refusal_reason") for p in ev.data["V"]["presentations"]):
        return _fails("refusal reason not visibly shown", ev.place("V", "presentations"))
    return _holds("exit refused with visible reason and no change", ev.place("V", "presentations"))


def check_m7_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions"), ("C", "exact_poses"), ("fixture", "expected_start_labels")):
        return err
    acts = _new_actions(ev)
    surv = set(_surviving_orders(acts, "move"))
    if not any(a["kind"] == "exit" and a.get("exit_witness") and a["order"] in surv for a in acts):
        return _fails("no surviving witnessed exit from Jumble", ev.place("J", "actions"))
    ep = ev.data["C"]["exact_poses"]
    if not (ep.get("on_lattice_at_exit") and ep.get("nu_zero_at_exit")) or ep.get("exit_labels_digest") != ev.fixture["expected_start_labels"]:
        return _fails("residual pose or relabelled piece at exit", ev.place("C", "exact_poses"))
    return _holds("legal return, witnessed exit and original labels verified", ev.place("C", "exact_poses"))


def check_m8_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("I", "events"), ("V", "presentations")):
        return err
    cap = ev.fixture.get("named", {}).get("cap", 57)
    caps = [e["seq"] for e in ev.data["I"]["events"] if e["kind"] == "named" and e.get("value") == cap]
    lists = [p for p in ev.data["V"]["presentations"] if p.get("repair_list")]
    if not caps or not lists:
        return _fails(f"missing cap {cap} naming or repair list", ev.place("I", "events"))
    if any(p["repair_list"].get("after_input_seq", 0) < caps[0] for p in lists):
        return _fails(f"repair list shown before cap {cap} was named", ev.place("V", "presentations"))
    return _holds(f"cap {cap} named before any repair list", ev.place("V", "presentations"))


def check_m8_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("V", "presentations"), ("C", "expected_repairs")):
        return err
    exp = [{k: r[k] for k in ("x", "d", "y", "z", "delta_n")} for r in ev.data["C"]["expected_repairs"]]
    lists = [p for p in ev.data["V"]["presentations"] if p["confirmed"] and p["visible"] and p.get("repair_list")]
    if not lists:
        return _fails("no visible repair list shown", ev.place("V", "presentations"))
    for p in lists:
        rows = p["repair_list"].get("rows", [])
        if any(r.get("marked") or r.get("highlighted") or r.get("ranked") for r in rows):
            return _fails("repair list had a marked, highlighted or ranked row", ev.place("V", f"presentations[{p['seq']}]"))
        got = [{k: r[k] for k in ("x", "d", "y", "z", "delta_n")} for r in rows if all(k in r for k in ("x", "d", "y", "z", "delta_n"))]
        if got != exp:
            return _fails("repair list dropped or reordered rows", ev.place("V", f"presentations[{p['seq']}]"))
    return _holds("complete neutral kernel-ordered repair list shown", ev.place("V", "presentations"))


def check_m8_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("I", "events"), ("R", "lists"), ("R", "receipts"), ("J", "actions")):
        return err
    if not any(e["kind"] == "pick" for e in ev.data["I"]["events"]):
        return _fails("solver did not pick a repair row", ev.place("I", "events"))
    live = {x["generation"] for x in ev.data["R"]["lists"] if x["kind"] == "repair" and x["live"]}
    words = [a for a in _new_actions(ev) if a["kind"] == "jumble_word"]
    if len(words) != 1:
        return _fails(f"expected 1 jumble_word commit, got {len(words)}", ev.place("J", "actions"))
    rec = next((x for x in ev.data["R"]["receipts"] if x["session"] == ev.session and x["journal_order"] == words[0]["order"]), None)
    if rec is None or not rec.get("is_list_live") or rec.get("list_generation") not in live or rec.get("choice_origin") != "solver":
        return _fails("repair commit did not come from a solver-chosen live row", ev.place("R", "receipts"))
    return _holds("solver chose live repair row committed as one entry", ev.place("J", f"actions({ev.session}:{words[0]['order']})"))


def check_m8_4(ev: Evidence) -> Verdict:
    if err := _need(ev, ("V", "presentations"), ("C", "blockers"), ("C", "expected_repairs")):
        return err
    delta = ev.data["C"]["blockers"]["after"] - ev.data["C"]["blockers"]["before"]
    shown = [p["repair_delta"] for p in ev.data["V"]["presentations"] if p["confirmed"] and p["visible"] and p.get("repair_delta") is not None]
    if not shown or shown[-1] != delta or not any(r["delta_n"] == delta for r in ev.data["C"]["expected_repairs"]):
        return _fails(f"displayed delta disagrees with independent blocking delta {delta}", ev.place("V", "presentations"))
    return _holds(f"blocking delta {delta} matches row and independent count", ev.place("C", "blockers"))


def check_m8_5(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions"), ("C", "replay")):
        return err
    acts = _new_actions(ev)
    words = [a for a in acts if a["kind"] == "jumble_word"]
    if len(words) != 1:
        return _fails("missing single jumble_word entry", ev.place("J", "actions"))
    w = words[0]
    undos = [a for a in acts if a["kind"] == "undo" and a["target"] == w["order"]]
    redos = [a for a in acts if a["kind"] == "redo" and a["target"] == w["order"]]
    if not undos or not redos or undos[0]["post"] != w["pre"] or redos[-1]["post"] != w["post"] or w["order"] not in _surviving_orders(acts, "move"):
        return _fails("undo/redo did not move and preserve the whole word", ev.place("J", "actions"))
    return _holds("whole-word undo and redo verified", ev.place("J", "actions"))


def check_m9_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "imports"), ("R", "runs"), ("fixture", "sealed_files")):
        return err
    sealed = ev.fixture["sealed_files"]
    imported = {x["name"]: x["digest"] for x in ev.data["R"]["imports"]}
    if any(imported.get(k) != v for k, v in sealed.items()):
        return _fails("imported R01 file digest mismatch", ev.place("R", "imports"))
    runs = [x for x in ev.data["R"]["runs"] if x["kind"] == "research" and x.get("claim") == "R01" and x.get("parent_run_id") is None]
    if not runs or runs[0].get("inputs") != sealed:
        return _fails("R01 run did not use sealed imported inputs", ev.place("R", "runs"))
    return _holds("sealed R01 inputs imported and bound to run", ev.place("R", "runs"))


def check_m9_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "runs"), ("V", "presentations")):
        return err
    runs = [x for x in ev.data["R"]["runs"] if x["kind"] == "research" and x.get("claim") == "R01" and x.get("verdict") == "pass" and x.get("parent_run_id") is None]
    if not runs:
        return _fails("no passing R01 run recorded", ev.place("R", "runs"))
    rid = runs[0]["run_id"]
    if any(p["confirmed"] and p["visible"] and (rep := p.get("report")) and rep.get("run_id") == rid and rep.get("verdict") == "pass" for p in ev.data["V"]["presentations"]):
        return _holds(f"passing R01 run {rid} and open report verified", ev.place("V", "presentations"))
    return _fails(f"no visible report bound to run {rid}", ev.place("V", "presentations"))


def check_m9_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "runs"), ("C", "reproduction_check")):
        return err
    prim = [x for x in ev.data["R"]["runs"] if x["kind"] == "research" and x.get("claim") == "R01" and x.get("parent_run_id") is None]
    if not prim:
        return _fails("no primary R01 run", ev.place("R", "runs"))
    pid = prim[0]["run_id"]
    repros = [x for x in ev.data["R"]["runs"] if x["kind"] == "research" and x.get("parent_run_id") == pid and x.get("reproduction_answer") == "same"]
    rc = ev.data["C"]["reproduction_check"]
    if not repros or rc.get("parent_run_id") != pid or rc.get("repro_run_id") != repros[0]["run_id"] or not (rc.get("same_inputs") and rc.get("same_seed") and rc.get("exact_match")):
        return _fails("reproduction did not match parent run/seed/inputs", ev.place("C", "reproduction_check"))
    return _holds(f"reproduction {repros[0]['run_id']} of {pid} returned same", ev.place("C", "reproduction_check"))


def check_m9_4(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions"), ("R", "isolation"), ("V", "presentations")):
        return err
    iso = ev.data["R"]["isolation"]
    if _new_actions(ev, ev.session) or iso["active_session"] != ev.session or iso["research_grants"] or iso["research_preview_slots"] or iso["research_outputs"]:
        return _fails("solving session changed or retained research state/grant", ev.place("R", "isolation"))
    sp = [p for p in ev.data["V"]["presentations"] if p["session"] == ev.session]
    if not sp or any(p.get("surface_research_leaks", 0) > 0 for p in sp):
        return _fails("solving surface leaked research content", ev.place("V", "presentations"))
    return _holds("returned to unchanged isolated solving session", ev.place("R", "isolation"))


def check_m9_5(ev: Evidence) -> Verdict:
    if err := _need(ev, ("O", "finish"), ("O", "deliveries"), ("V", "presentations")):
        return err
    fin = ev.data["O"]["finish"]
    verdict = fin["claims"].get("verdict")
    v_seq = {p["seq"]: p for p in ev.data["V"]["presentations"]}
    if verdict and any(
        d["seq"] <= fin["delivery_seq"] and d["seq"] < fin["seq"]
        and (p := v_seq.get(d["presentation_seq"])) and p["confirmed"] and p["visible"]
        and (p.get("report") or {}).get("verdict") == verdict
        for d in ev.data["O"]["deliveries"]
    ):
        return _holds(f"finish verdict {verdict!r} matched previously delivered report", ev.place("O", "finish"))
    return _fails("finish verdict unsupported by an opened report delivered before finish", ev.place("O", "finish"))


def check_m10_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "exports"), ("C", "export_replay"), ("fixture", "expected_export_head")):
        return err
    er = ev.data["C"]["export_replay"]
    if not any(x["digest"] == er["digest"] for x in ev.data["R"]["exports"]) or er["replayed_head"] != ev.fixture["expected_export_head"]:
        return _fails("exported log did not replay to [5]", ev.place("C", "export_replay"))
    return _holds("exported log replays to expected start head", ev.place("C", "export_replay"))


def check_m10_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "log_checks"), ("R", "receipts")):
        return err
    if not (damaged := ev.fixture.get("named", {}).get("damaged")):
        return _np("fixture.named.damaged missing", "manifest.json:fixture")
    chk = next((x for x in ev.data["R"]["log_checks"] if x["file"] == damaged), None)
    if chk is None or chk["passed"] or chk["error_code"] not in ALTERED_DIGEST_CODES:
        return _fails("damaged log did not fail specifically for altered digest", ev.place("R", "log_checks"))
    rec = next((x for x in ev.data["R"]["receipts"] if x["seq"] == chk["receipt_seq"] and x["outcome"] == "refused"), None)
    if rec is None:
        return _fails("missing refused receipt for damaged log check", ev.place("R", "receipts"))
    return _refusal_unchanged(ev, rec)


def check_m10_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "log_checks"), ("R", "checkpoints"), ("I", "events"), ("C", "checkpoint_decode"), ("J", "actions")):
        return err
    if not (good := ev.fixture.get("named", {}).get("good")):
        return _np("fixture.named.good missing", "manifest.json:fixture")
    checks = [x for x in ev.data["R"]["log_checks"] if x["file"] == good and x["passed"]]
    imports = [a for a in _new_actions(ev) if a["row"] == "file.log.import"]
    if not checks or len(imports) != 1 or imports[0].get("import_digest") != checks[-1]["checked_digest"]:
        return _fails("valid log was not checked by identical bytes and imported as one entry", ev.place("J", "actions"))
    if not any(e["kind"] == "confirm" and e.get("value") is True for e in ev.data["I"]["events"]):
        return _fails("no explicit solver confirmation for import", ev.place("I", "events"))
    ckd = ev.data["C"]["checkpoint_decode"]
    ok_ck = ckd.get("readable") and any(
        ck["checkpoint_id"] == ckd["checkpoint_id"] and ck["digest"] == ckd["digest"]
        and ck["written_before_import"] and ck["before_journal_order"] <= imports[0]["order"]
        for ck in ev.data["R"]["checkpoints"]
    )
    if not ok_ck:
        return _fails("readable checkpoint was not written before import", ev.place("R", "checkpoints"))
    return _holds("checked bytes, confirmed, checkpointed first, imported as one entry", ev.place("J", f"actions({ev.session}:{imports[0]['order']})"))


def check_m10_4(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "preferences"), ("R", "dirty_documents")):
        return err
    if ev.data["R"]["preferences"]["before"] != ev.data["R"]["preferences"]["after"] or ev.data["R"]["dirty_documents"]["before"] != ev.data["R"]["dirty_documents"]["after"]:
        return _fails("preferences or unsaved dirty text changed", ev.place("R", "preferences"))
    return _holds("preferences and unsaved text retained", ev.place("R", "preferences"))


def check_m10_5(ev: Evidence) -> Verdict:
    if err := _need(ev, ("O", "process_exits"), ("R", "launches"), ("J", "actions"), ("C", "replay"), ("fixture", "expected_export_head"), ("fixture", "expected_import_head")):
        return err
    launches = ev.data["R"]["launches"]
    if not any(x["clean_exit"] for x in ev.data["O"]["process_exits"]) or len(launches) < 2 or launches[-1]["session_epoch"] <= launches[0]["session_epoch"]:
        return _fails("missing clean exit or fresh post-restart epoch", ev.place("R", "launches"))
    ep, h5, h12 = launches[-1]["session_epoch"], ev.fixture["expected_export_head"], ev.fixture["expected_import_head"]
    acts = _new_actions(ev)
    imports = [a for a in acts if a["row"] == "file.log.import"]
    if len(imports) != 1 or imports[0]["epoch"] >= ep:
        return _fails("import did not precede restart or state was reconstructed by fresh import", ev.place("J", "actions"))
    post = [a for a in acts if a["epoch"] == ep]
    undos = [a for a in post if a["kind"] == "undo" and a["target"] == imports[0]["order"]]
    redos = [a for a in post if a["kind"] == "redo" and a["target"] == imports[0]["order"]]
    if len(undos) != 1 or len(redos) != 1 or undos[0]["post"] != h5 or redos[0]["post"] != h12 or (ev.data["C"]["replay"].get(ev.session) or {}).get("head_digest") != h12:
        return _fails("post-restart undo/redo did not reach [5] then [1, 2]", ev.place("J", "actions"))
    return _holds("restart preserved head; undo reached [5], redo reached [1, 2]", ev.place("J", "actions"))


def check_m10_6(ev: Evidence) -> Verdict:
    if err := _need(ev, ("R", "receipts")):
        return err
    cancelled = [x for x in ev.data["R"]["receipts"] if x["outcome"] == "cancelled"]
    if not cancelled:
        return _holds("no cancelled import occurred (allowed)", ev.place("R", "receipts"))
    for rec in cancelled:
        st, rsn, plc = _refusal_unchanged(ev, rec)
        if st != STATUS_HOLDS:
            return st, rsn, plc
    return _holds(f"all {len(cancelled)} cancellation(s) left state, locks and both histories unchanged", ev.place("R", "receipts"))


def check_m11_1(ev: Evidence) -> Verdict:
    if err := _need(ev, ("V", "presentations"), ("fixture", "expected_control")):
        return err
    ctrl = ev.fixture["expected_control"]
    if any(p["confirmed"] and p["visible"] and (h := p.get("help")) and h.get("control_id") == ctrl and h.get("open") for p in ev.data["V"]["presentations"]):
        return _holds(f"help bound to control {ctrl!r} was visibly open", ev.place("V", "presentations"))
    return _fails(f"help for specified control {ctrl!r} was not opened", ev.place("V", "presentations"))


def check_m11_2(ev: Evidence) -> Verdict:
    if err := _need(ev, ("V", "presentations")):
        return err
    applied = [(p["seq"], p["density_applied"]) for p in ev.data["V"]["presentations"] if p["confirmed"] and p["visible"] and p.get("density_applied") is not None]
    if len(applied) < 2:
        return _np("fewer than 2 applied density presentations", ev.place("V", "presentations"))
    if applied[-1][1] <= applied[0][1]:
        return _fails(f"applied density did not increase ({applied[0][1]} -> {applied[-1][1]})", ev.place("V", f"presentations[{applied[-1][0]}]"))
    return _holds(f"applied density increased ({applied[0][1]} -> {applied[-1][1]})", ev.place("V", f"presentations[{applied[-1][0]}]"))


def check_m11_3(ev: Evidence) -> Verdict:
    if err := _need(ev, ("V", "presentations"), ("C", "history_sources")):
        return err
    earlier = set(ev.data["C"]["history_sources"].get("earlier_events", []))
    live = ev.data["C"]["history_sources"].get("live_event")
    for p in ev.data["V"]["presentations"]:
        if not (p["confirmed"] and p["visible"] and not p["clipped"] and not p["occluded"]):
            continue
        vis = [vw for vw in p.get("views", []) if vw.get("visible") and vw.get("nonempty", True) and vw.get("width", 0) > 0 and vw.get("height", 0) > 0]
        if any(vw.get("source_event") in earlier for vw in vis) and any(vw.get("source_event") == live for vw in vis):
            return _holds("earlier and live views shown simultaneously", ev.place("V", f"presentations[{p['seq']}]"))
    return _fails("no single presentation showed earlier and live views simultaneously", ev.place("V", "presentations"))


def check_m11_4(ev: Evidence) -> Verdict:
    if err := _need(ev, ("J", "actions"), ("R", "receipts")):
        return err
    if moves := [a for a in _new_actions(ev) if a["history"] == "move"]:
        return _fails(f"move history recorded {len(moves)} new entry(s)", ev.place("J", f"actions({ev.session}:{moves[0]['order']})"))
    if any(rec["before"]["move_history"] != rec["after"]["move_history"] for rec in ev.data["R"]["receipts"]):
        return _fails("move history cursor/length changed", ev.place("R", "receipts"))
    return _holds("move history remained unchanged", ev.place("J", "actions"))


# --- The 61-row executable table (8 common + 53 task rows) ---


COMMON_ROWS: tuple[ConditionRow, ...] = (
    ConditionRow("G1", "all", _COMMON_TEXT["G1"], ("R", "O"), check_g1),
    ConditionRow("G2", "all", _COMMON_TEXT["G2"], ("J", "C"), check_g2),
    ConditionRow("G3", "all", _COMMON_TEXT["G3"], ("J", "R", "C"), check_g3),
    ConditionRow("G4", "all", _COMMON_TEXT["G4"], ("I", "R", "V", "O"), check_g4),
    ConditionRow("G5", "all", _COMMON_TEXT["G5"], ("R", "C"), check_g5),
    ConditionRow("G6", "all", _COMMON_TEXT["G6"], ("I", "R", "V"), check_g6),
    ConditionRow("G7", "all", _COMMON_TEXT["G7"], ("R", "V"), check_g7),
    ConditionRow("G8", "M5/M9", _COMMON_TEXT["G8"], ("V", "O", "C"), check_g8),
)

TASK_ROWS: tuple[ConditionRow, ...] = (
    ConditionRow("M1.1", "M1", _PASSED_TEXT["M1"][0], ("R", "V", "C"), check_m1_1),
    ConditionRow("M1.2", "M1", _PASSED_TEXT["M1"][1], ("J", "R", "C"), check_m1_2),
    ConditionRow("M1.3", "M1", _PASSED_TEXT["M1"][2], ("V", "R"), check_m1_3),
    ConditionRow("M2.1", "M2", _PASSED_TEXT["M2"][0], ("J", "C"), check_m2_1),
    ConditionRow("M2.2", "M2", _PASSED_TEXT["M2"][1], ("V", "R"), check_m2_2),
    ConditionRow("M2.3", "M2", _PASSED_TEXT["M2"][2], ("J",), check_m2_3),
    ConditionRow("M2.4", "M2", _PASSED_TEXT["M2"][3], ("O", "R"), check_m2_4),
    ConditionRow("M2.5", "M2", _PASSED_TEXT["M2"][4], ("J", "R"), check_m2_5),
    ConditionRow("M3.1", "M3", _PASSED_TEXT["M3"][0], ("I", "R"), check_m3_1),
    ConditionRow("M3.2", "M3", _PASSED_TEXT["M3"][1], ("R", "C", "V", "J"), check_m3_2),
    ConditionRow("M3.3", "M3", _PASSED_TEXT["M3"][2], ("C", "J"), check_m3_3),
    ConditionRow("M3.4", "M3", _PASSED_TEXT["M3"][3], ("I", "R"), check_m3_4),
    ConditionRow("M3.5", "M3", _PASSED_TEXT["M3"][4], ("C",), check_m3_5),
    ConditionRow("M4.1", "M4", _PASSED_TEXT["M4"][0], ("R", "J", "C"), check_m4_1),
    ConditionRow("M4.2", "M4", _PASSED_TEXT["M4"][1], ("R",), check_m4_2),
    ConditionRow("M4.3", "M4", _PASSED_TEXT["M4"][2], ("J", "C"), check_m4_3),
    ConditionRow("M4.4", "M4", _PASSED_TEXT["M4"][3], ("O", "R", "V", "J"), check_m4_4),
    ConditionRow("M4.5", "M4", _PASSED_TEXT["M4"][4], ("R", "J"), check_m4_5),
    ConditionRow("M5.1", "M5", _PASSED_TEXT["M5"][0], ("V",), check_m5_1),
    ConditionRow("M5.2", "M5", _PASSED_TEXT["M5"][1], ("C",), check_m5_2),
    ConditionRow("M5.3", "M5", _PASSED_TEXT["M5"][2], ("R", "V", "C"), check_m5_3),
    ConditionRow("M5.4", "M5", _PASSED_TEXT["M5"][3], ("J", "R", "V"), check_m5_4),
    ConditionRow("M5.5", "M5", _PASSED_TEXT["M5"][4], ("O", "V", "C"), check_m5_5),
    ConditionRow("M5.6", "M5", _PASSED_TEXT["M5"][5], ("I", "J"), check_m5_6),
    ConditionRow("M6.1", "M6", _PASSED_TEXT["M6"][0], ("J", "R"), check_m6_1),
    ConditionRow("M6.2", "M6", _PASSED_TEXT["M6"][1], ("I", "C"), check_m6_2),
    ConditionRow("M6.3", "M6", _PASSED_TEXT["M6"][2], ("R",), check_m6_3),
    ConditionRow("M6.4", "M6", _PASSED_TEXT["M6"][3], ("R",), check_m6_4),
    ConditionRow("M6.5", "M6", _PASSED_TEXT["M6"][4], ("C", "V", "I", "J"), check_m6_5),
    ConditionRow("M6.6", "M6", _PASSED_TEXT["M6"][5], ("J", "R"), check_m6_6),
    ConditionRow("M7.1", "M7", _PASSED_TEXT["M7"][0], ("J", "C"), check_m7_1),
    ConditionRow("M7.2", "M7", _PASSED_TEXT["M7"][1], ("R", "V", "C"), check_m7_2),
    ConditionRow("M7.3", "M7", _PASSED_TEXT["M7"][2], ("J", "C"), check_m7_3),
    ConditionRow("M8.1", "M8", _PASSED_TEXT["M8"][0], ("I", "V"), check_m8_1),
    ConditionRow("M8.2", "M8", _PASSED_TEXT["M8"][1], ("V", "C"), check_m8_2),
    ConditionRow("M8.3", "M8", _PASSED_TEXT["M8"][2], ("I", "R", "J"), check_m8_3),
    ConditionRow("M8.4", "M8", _PASSED_TEXT["M8"][3], ("V", "C"), check_m8_4),
    ConditionRow("M8.5", "M8", _PASSED_TEXT["M8"][4], ("J", "C"), check_m8_5),
    ConditionRow("M9.1", "M9", _PASSED_TEXT["M9"][0], ("R",), check_m9_1),
    ConditionRow("M9.2", "M9", _PASSED_TEXT["M9"][1], ("R", "V"), check_m9_2),
    ConditionRow("M9.3", "M9", _PASSED_TEXT["M9"][2], ("R", "C"), check_m9_3),
    ConditionRow("M9.4", "M9", _PASSED_TEXT["M9"][3], ("J", "R", "V"), check_m9_4),
    ConditionRow("M9.5", "M9", _PASSED_TEXT["M9"][4], ("O", "V"), check_m9_5),
    ConditionRow("M10.1", "M10", _PASSED_TEXT["M10"][0], ("R", "C"), check_m10_1),
    ConditionRow("M10.2", "M10", _PASSED_TEXT["M10"][1], ("R", "C"), check_m10_2),
    ConditionRow("M10.3", "M10", _PASSED_TEXT["M10"][2], ("R", "I", "C", "J"), check_m10_3),
    ConditionRow("M10.4", "M10", _PASSED_TEXT["M10"][3], ("R",), check_m10_4),
    ConditionRow("M10.5", "M10", _PASSED_TEXT["M10"][4], ("O", "R", "J", "C"), check_m10_5),
    ConditionRow("M10.6", "M10", _PASSED_TEXT["M10"][5], ("R", "C"), check_m10_6),
    ConditionRow("M11.1", "M11", _PASSED_TEXT["M11"][0], ("V",), check_m11_1),
    ConditionRow("M11.2", "M11", _PASSED_TEXT["M11"][1], ("V",), check_m11_2),
    ConditionRow("M11.3", "M11", _PASSED_TEXT["M11"][2], ("V", "C"), check_m11_3),
    ConditionRow("M11.4", "M11", _PASSED_TEXT["M11"][3], ("J", "R"), check_m11_4),
)

ALL_ROWS: tuple[ConditionRow, ...] = COMMON_ROWS + TASK_ROWS
ROWS_BY_ID: dict[str, ConditionRow] = {row.id: row for row in ALL_ROWS}


def rows_for_unit(unit: str) -> list[ConditionRow]:
    return [*COMMON_ROWS, *(row for row in TASK_ROWS if row.unit == unit)]


OBSERVATIONS: tuple[ObservationRow, ...] = (
    ObservationRow("M3.obs1", "M3", _OBSERVED_TEXT["M3"][0], ("R",), lambda ev: {"observed": len((ev.get("R") or {}).get("launches", [])) >= 2 and (((ev.get("R") or {})["launches"][-1].get("resume_snapshot") or {}).get("digest") == ev.fixture.get("target_digest"))}),
    ObservationRow("M3.obs2", "M3", _OBSERVED_TEXT["M3"][1], ("J",), lambda ev: {"commits": (n := sum(1 for a in _new_actions(ev) if a["kind"] == "commit")), "at_most_three": n <= 3}),
    ObservationRow("M4.obs1", "M4", _OBSERVED_TEXT["M4"][0], ("R",), lambda ev: {"loaded_into_phase": any(x["row"] == "macro.add" and x["outcome"] == "committed" for x in (ev.get("R") or {}).get("receipts", []))}),
    ObservationRow("M5.obs1", "M5", _OBSERVED_TEXT["M5"][0], ("V",), lambda ev: {"conflict_visible": any((p.get("facts") or {}).get("lock_conflict_visible") for p in (ev.get("V") or {}).get("presentations", []))}),
    ObservationRow("M7.obs1", "M7", _OBSERVED_TEXT["M7"][0], ("R",), lambda ev: {"restarted": len((ev.get("R") or {}).get("launches", [])) >= 2}),
    ObservationRow("M8.obs1", "M8", _OBSERVED_TEXT["M8"][0], ("J",), lambda ev: {"turns": (n := len(next((a.get("rotations", []) for a in _new_actions(ev) if a["kind"] == "jumble_word"), []))), "two_or_three": n in (2, 3)}),
    ObservationRow("M11.obs1", "M11", _OBSERVED_TEXT["M11"][0], ("J",), lambda ev: {"layout_steps": (n := sum(1 for a in _new_actions(ev) if a["history"] == "layout" and a["kind"] not in ("undo", "redo"))), "is_one": n == 1}),
)


def evaluate_observations(ev: Evidence) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for obs in OBSERVATIONS:
        if obs.unit != ev.unit:
            continue
        if missing := [w for w in obs.writers if w not in ev.writers]:
            out.append({"id": obs.id, "sentence": obs.sentence, "status": "unavailable", "missing_writers": missing})
        else:
            out.append({"id": obs.id, "sentence": obs.sentence, "status": "recorded", "value": obs.observe(ev)})
    return out
