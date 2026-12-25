"""The conditions of K2's played short tasks: 8 common ones (G1 to G8), 53 of M1 to M11, and 6 observations.

The sentences come from tasks.json. Each condition reads the chain of played.py and the tables beside it, follows one thing from
its start to its end, and answers a reason with its place when it holds. It raises `Failed` when the evidence shows that it does
not hold, and `Unproven` when evidence is absent. Observations decide nothing. Standard library only.
"""
from __future__ import annotations

import dataclasses
import hashlib
import json
import struct
from typing import Any, Callable

from played import (FAILS, HOLDS, IDENTITY, IDENTITY_EFFECT, NOT_PROVABLE, PARTIAL, STEPS, TASKS_PATH, Chain, Row, Unproven,
                    key_of, prove, refuse, snap, undo_classes)

Answer = tuple[str, str]

PREVIEWED_UNITS = ("M1", "M3", "M4", "M6")
RETURNS = (PARTIAL, "session.checkpoint.restore", "session.branch.select")  # Commits that take moves back.
# Commands that by their nature name something: the solver has to be the one who named it.
CHOOSING = ("target.current.set", "target.next.set", "buffer.assign", "macro.add", "macro.replace", "setup.row.use",
            "macro.select",
            "jumble.cap.name", "jumble.repair.stage", "twist.apply", "jumble.twist.menu", "operation.phase.append_twist",
            "jumble.twist.append")
OFF_LATTICE = ("KN5:input.jumble_off_pieces_off_lattice", "KN5:input.jumble_off_nu_nonzero",
               "KN5:input.jumble_off_not_shown_reachable")
ALTERED_DIGEST = ("altered_state_digest", "KN5:consistency.state_hash_mismatch", "LOG:state_digest_mismatch",
                  "PS1:input.digest_mismatch")


class Failed(Exception):
    def __init__(self, reason: str, place: str) -> None:
        super().__init__(reason)
        self.reason, self.place = reason, place


def need(ok: Any, reason: str, place: str) -> None:
    if not ok:
        raise Failed(reason, place)


def only(items: list[Row], reason: str, place: str) -> Row:
    need(len(items) == 1, f"{reason}, not {len(items)}", place)
    return items[0]


@dataclasses.dataclass(frozen=True)
class Condition:
    id: str
    unit: str
    sentence: str
    check: Callable[[Chain], Answer]

    def report(self, status: str, reason: str, place: str) -> dict[str, Any]:
        return {"id": self.id, "sentence": self.sentence, "status": status, "reason": reason, "place": place}

    def answer(self, c: Chain) -> dict[str, Any]:
        try:
            return self.report(HOLDS, *self.check(c))
        except Failed as failure:
            return self.report(FAILS, failure.reason, failure.place)
        except Unproven as gap:
            return self.report(NOT_PROVABLE, gap.message, gap.place)

    def without_chain(self, gap: Unproven) -> dict[str, Any]:
        return self.report(NOT_PROVABLE, f"the chain cannot be built: {gap.message}", gap.place)


# --- What several conditions ask ---


def literal(letters: tuple[int, ...]) -> str:
    """The digest of a word's letters, as the command layer takes it: signed 32-bit numbers, least byte first."""
    return hashlib.sha256(struct.pack(f"<{len(letters)}i", *letters)).hexdigest()


def inverse(letters: tuple[int, ...]) -> tuple[int, ...]:
    return tuple(-letter for letter in reversed(letters))


def head(c: Chain, session: Row | None = None) -> Row:
    return (session or c.main).snapshots[-1]


def start(c: Chain, session: Row | None = None) -> Row:
    session = session or c.main
    return session.snapshots[session.prepared]


def commits(c: Chain, session: Row | None = None) -> list[Row]:
    """The new actions that changed the state and are no undo or redo."""
    return [action for action in c.turns(session) if action.kind not in STEPS]


def restart(c: Chain) -> tuple[Row, Row]:
    """The two openings of the unit's session around the restart that the unit is about: the last one that the solver went on
    after, or the last one."""
    openings = c.main.openings
    found = [pair for pair in zip(openings, openings[1:]) if pair[0].launch < pair[1].launch]
    need(found, "the program was not started again on this session", openings[-1].where)
    before, after = ([pair for pair in found if pair[1].entries < len(c.main.actions)] or found)[-1]
    end = c.launches[before.launch - 1].end
    need(end.clean, "the process did not end by itself", end.where)
    return before, after


def other_session(c: Chain, profile: str) -> Row:
    found = [s for s in c.sessions.values() if s is not c.main and s.profile == profile]
    return only(found, f"one more session of the profile {profile} belongs to this unit", c.main.where)


def chosen(c: Chain, before: Row, *rows: str) -> list[Row]:
    """The solver's own choices by these commands that stood when the receipt `before` came, the newest last."""
    return [r for r in c.receipts if r.row in rows and r.choice and r.press and r.session == before.session
            and r.outcome in ("committed", "no_effect") and r.seq < before.seq]


def first(items: Any, reason: str, place: str) -> Row:
    found = next(iter(items), None)
    need(found, reason, place)
    return found


# --- The common conditions ---


def check_g1(c: Chain) -> Answer:
    for block in (c.ev.rows("O", "preflight"), *c.launches):
        need(not block.sample_mode, "sample mode is on", block.where)
        for name in IDENTITY:
            need(getattr(block, name) == getattr(c.ev.expected, name), f"{name} is not the manifest's", block.where)
    return f"the preflight and all {len(c.launches)} launches match the manifest", c.launches[0].where


def check_g2(c: Chain) -> Answer:
    for reason, place in c.faults:
        raise Failed(reason, place)
    count = sum(len(session.actions) for session in c.sessions.values())
    return f"the replay gives every state of {len(c.sessions)} session(s) and {count} action(s)", c.ev.place("C", "replay")


def check_g3(c: Chain) -> Answer:
    for session in c.sessions.values():
        for action in c.new(session):
            if action.kind == "undo":
                need(action.target > session.prepared, "an undo takes back a prepared action", action.where)
            need(action.partial is None or action.partial > session.prepared, "a partial undo enters a prepared action",
                 action.where)
        for receipt in c.receipts:
            if receipt.session == session.session and receipt.row == "session.rollback" and receipt.actions \
                    and receipt.actions[0].kind == "undo":
                target = receipt.after.move_history.undo
                need(target is None or target > session.prepared, "a rollback goes back to a prepared action", receipt.where)
    return "no undo, partial undo or rollback has a prepared action as its target", c.ev.place("J", "actions")


def check_g4(c: Chain) -> Answer:
    captured = {row.receipt for row in c.ev.rows("R", "recordings") if row.event == "turn"} if c.unit == "M4" else set()
    count = 0
    for receipt in c.receipts:
        if not receipt.actions:
            continue
        count += 1
        need(receipt.press, "a journal entry without an input of the solver", receipt.where)
        need(sum(bool(other.actions) for other in receipt.press.used) == 1, "one input made two commits", receipt.where)
        moves = receipt.before.digest != receipt.after.digest and receipt.actions[0].kind not in STEPS
        if c.unit in PREVIEWED_UNITS and moves and receipt.row not in RETURNS and receipt.seq not in captured:
            wrong = c.seen_preview(receipt)
            need(wrong is None, wrong, receipt.where)
    return (f"each of {count} commit(s) has an input of its own, and a preview where the task asks for one",
            c.ev.place("R", "receipts"))


def check_g5(c: Chain) -> Answer:
    refusals = [r for r in c.receipts if r.outcome in ("refused", "cancelled")]
    for receipt in refusals:
        need(not receipt.changed, "a refused action changed the state, the locks or a history", receipt.where)
    return f"none of {len(refusals)} refused or cancelled action(s) changed anything", c.ev.place("R", "receipts")


def solver_targets(c: Chain) -> None:
    recorded = {row.receipt for row in c.ev.rows("R", "targets")}
    for receipt in c.receipts:
        prove(receipt.seq in recorded or not receipt.actions or receipt.row not in ("target.current.set", "target.next.set"),
              "the target after this command is not recorded", receipt.where)
    for row in c.ev.rows("R", "targets"):
        named = row.receipt is not None and c.receipt(row)
        need(row.target is None or named and named.press and named.choice and named.choice.value == row.target,
             "the program set a target by itself", row.where)


def check_g6(c: Chain) -> Answer:
    for receipt in c.receipts:
        if receipt.choice is None:
            prove(receipt.row not in CHOOSING or receipt.outcome == "refused", "what this command names is not recorded",
                  receipt.where)
            continue
        need(receipt.press and receipt.press.value == receipt.choice.value, "a command names what the solver did not name",
             receipt.where)
    solver_targets(c)
    events = c.ev.rows("I", "events")
    for row in c.ev.rows("V", "selections"):
        refuse(row.presentation <= len(c.screens) and (row.input or 0) <= len(events), "dangling",
               "a selection of an unknown screen or input", row.where)
        need(not row.preselected, "the program selected something by itself", row.where)
        press = row.input and events[row.input - 1]
        need(row.value is None or press and press.value == row.value and press.at <= c.screens[row.presentation - 1].at,
             "a selection that the solver did not make", row.where)
    return "the solver named every target, cap, macro and move", c.ev.place("V", "selections")


def check_g7(c: Chain) -> Answer:
    for adoption in c.adoptions:
        need(any(f.presented and f.screen and f.screen.visible for f in adoption.frames),
             "an adopted state that no presented frame shows", adoption.where)
    for screen in c.screens:
        actions = c.sessions[screen.session].actions
        for view in screen.views:
            refuse(view.order is None or view.order <= len(actions), "dangling", "a view of an action that is not recorded",
                   screen.where)
            need(view.state_digest == (screen.state if view.order is None else actions[view.order - 1].post),
                 "a view shows another state than the one that it names", screen.where)
    return f"each of {len(c.adoptions)} adopted state(s) has a presented frame of its own", c.ev.place("R", "adoptions")


def check_g8(c: Chain) -> Answer:
    if c.unit == "M5":
        return finish_m5(c)
    if c.unit == "M9":
        return finish_m9(c)
    return "this unit has no answer in words", "manifest.json.unit"


# --- M1: one turn, seen first ---


def first_commit_m1(c: Chain) -> tuple[Row, Row]:
    action = first(commits(c), "no turn was committed", c.main.where)
    need(action.receipt.drawn, "the first commit is bound to no preview", action.where)
    return action, action.receipt.drawn


def check_m1_1(c: Chain) -> Answer:
    action, preview = first_commit_m1(c)
    word = c.ev.find("C", "words", preview.literal)
    need(word.turns == 1 and word.effect != IDENTITY_EFFECT, "the preview is not of exactly one turn that moves something",
         preview.where)
    need(preview.base == start(c).digest and preview.effect == word.effect, "the preview is not the turn's effect on d0",
         preview.where)
    screen = first((s for s in preview.screens if s.preview.omitted == 0 and s.state == start(c).digest and c.seen(s)
                    and s.at < action.receipt.at), "its full effect was not presented while the state was d0", preview.where)
    return "one turn was shown with its full effect at d0", screen.where


def check_m1_2(c: Chain) -> Answer:
    action, _ = first_commit_m1(c)
    turns, d0 = c.turns(), start(c).digest
    need([a.kind for a in turns] == ["commit", "undo", "redo"] and [a.target for a in turns[1:]] == [action.order] * 2,
         "the turns are not one commit, its undo and its redo", action.where)
    need([a.post for a in turns] == [action.post, d0, action.post] and action.post != d0, "the states are not d0, d1, d0, d1",
         action.where)
    wrong = c.seen_preview(action.receipt)
    need(wrong is None and action.receipt.press, wrong or "no input of the solver committed it", action.receipt.where)
    return "d0, d1, d0, d1 by the commit of the preview, its undo and its redo", action.where


def check_m1_3(c: Chain) -> Answer:
    screens = [s for s in c.screens if s.usable and s.camera]
    need(screens and screens[-1].camera == screens[0].camera, "the camera did not come back", c.ev.place("V", "presentations"))
    entries = [r for r in c.receipts if r.actions]
    for receipt in entries:
        need(undo_classes().get(receipt.row) != "none", "a view command made a history entry", receipt.where)
    home, away = screens[0], False
    for screen in screens:
        if screen.camera != home.camera:
            away = True
        elif away and not any(home.at < r.at < screen.at for r in entries):
            return "the camera moved and came back between two entries of the journal", screen.where
        else:
            home, away = screen, False
    raise Failed("the camera did not move and come back without a history entry", screens[-1].where)


# --- M2: two histories and the second day ---


def pieces_m2(c: Chain) -> tuple[Row, Row, Row]:
    """Turn a, turn b and the layout step."""
    made = commits(c)
    need(len(made) == 2, f"two commits belong here, not {len(made)}", c.main.where)
    steps = [a for a in c.new() if a.history == "layout" and a.kind not in STEPS]
    return made[0], made[1], only(steps, "one layout step belongs here", c.main.where)


def check_m2_1(c: Chain) -> Answer:
    _, b, step = pieces_m2(c)
    return "two commits and one layout step", (b if b.order > step.order else step).where


def check_m2_2(c: Chain) -> Answer:
    a, b, _ = pieces_m2(c)
    for screen in c.shown(c.main):
        if screen.state == b.post and any(v.visible and v.order == a.order and v.state_digest == a.post for v in screen.views):
            return "a view of the state after a, while the live state was ab", screen.where
    raise Failed("no view was bound to the state after a while the live state was ab", c.ev.place("V", "presentations"))


def check_m2_3(c: Chain) -> Answer:
    a, b, step = pieces_m2(c)
    before, _ = restart(c)
    undone = {action.target for action in c.main.actions[:before.until] if action.new and action.kind == "undo"}
    need({b.order, step.order} <= undone, "the second turn and the layout step were not both undone before the end",
         before.closing.where)
    closing = before.closing.snapshot
    need((closing.move_history.undo, closing.move_history.redo, closing.layout_history.redo) == (a.order, b.order, step.order),
         "at the end a does not stand with b and the layout step next to be redone", before.closing.where)
    return "both were undone, and a stayed", before.closing.where


def check_m2_4(c: Chain) -> Answer:
    before, after = restart(c)
    old, new = before.closing.snapshot, after.snapshot
    for name in ("digest", "locks", "move_history", "layout_history", "layout", "documents"):
        need(getattr(old, name) == getattr(new, name), f"the restart did not keep {name}", after.where)
    need(new.move_history.redo and new.layout_history.redo, "a redo target is lost", after.where)
    need(new.documents, "there is no unsaved text to keep", after.where)
    return f"epoch {after.epoch} starts with everything that epoch {before.epoch} ended with", after.where


def check_m2_5(c: Chain) -> Answer:
    _, b, step = pieces_m2(c)
    _, after = restart(c)
    for target, own, other in ((b, "move_history", "layout_history"), (step, "layout_history", "move_history")):
        redo = first((a for a in c.new() if a.kind == "redo" and a.target == target.order and a.epoch >= after.epoch),
                     f"no redo of entry {target.order} after the restart", after.where)
        receipt = redo.receipt
        need(getattr(receipt.before, other) == getattr(receipt.after, other)
             and getattr(receipt.before, own) != getattr(receipt.after, own), "a redo changed the other history", receipt.where)
        need(redo.post == (target.post if target is b else redo.pre), "a redo gives another state", redo.where)
    return "each redo changed only its own history", after.where


# --- M3: a protected Home block with a guarded star ---


def star(c: Chain) -> tuple[Row, Row]:
    """The commit that brings X home, and its preview."""
    x, home = c.fixture.piece_x, c.ev.find("C", "homes", c.fixture.piece_x).place
    action = first((a for a in reversed(commits(c)) if c.ev.find("C", "places", a.post, x).place == home
                    and c.ev.find("C", "places", a.pre, x).place != home and c.survives(a)),
                   "no standing commit brings X home", c.main.where)
    need(action.receipt.drawn, "the commit is bound to no preview", action.receipt.where)
    return action, action.receipt.drawn


def setup_row(c: Chain, preview: Row) -> tuple[Row, Row]:
    """The list and the row that the preview's setup comes from."""
    need(preview.setup, "the word holds no row of a setup list", preview.where)
    found = c.ev.find("R", "setup_lists", preview.session, preview.setup.list)
    row = first((r for r in found.rows if r.row == preview.setup.row), "the setup row is not in its list", found.where)
    return found, row


def check_m3_1(c: Chain) -> Answer:
    action, preview = star(c)
    receipt, fixture = action.receipt, c.fixture
    listed, row = setup_row(c, preview)
    need(preview.macro, "the word holds no saved macro", preview.where)
    pick = [r for r in chosen(c, receipt, "setup.row.use")][-1:]
    pick = only(pick, "one setup row stands", receipt.where)
    need((pick.choice.list, pick.choice.value) == (listed.list, row.row), "the solver picked another setup row", pick.where)
    newest = [r for r in c.ev.rows("R", "setup_lists") if r.session == pick.session and r.at <= pick.at][-1:]
    need(newest == [listed] and (listed.base, listed.target) == (pick.before.digest, fixture.piece_x),
         "the row is not of the live list for X", listed.where)
    targets = chosen(c, pick, "target.current.set")
    need(targets and targets[-1].choice.value == fixture.piece_x, "the solver did not set X as the target", pick.where)
    for role, place in (("A", fixture.place_a), ("B", fixture.place_b)):
        roles = [r for r in chosen(c, pick, "buffer.assign") if r.choice.role == role]
        need(roles and roles[-1].choice.value == place, f"the solver did not give buffer {role} its place", pick.where)
    macros = chosen(c, receipt, "macro.add", "macro.replace")
    need(macros and macros[-1].choice.value == preview.macro.macro, "the solver picked another macro", receipt.where)
    return "the solver set X, both buffers, the macro and a row of the live list", pick.where


def check_m3_2(c: Chain) -> Answer:
    action, preview = star(c)
    _, row = setup_row(c, preview)
    need(preview.macro, "the word holds no saved macro", preview.where)
    macro = c.ev.find("J", "macros", action.session, preview.macro.macro, preview.macro.version)
    need(macro.literal == literal(macro.letters), "the macro's digest is not that of its letters", macro.where)
    word = inverse(row.path) + macro.letters + row.path
    need(literal(word) == action.literal, "the committed word is not the setup's inverse, the macro and the setup", action.where)
    wrong = c.seen_preview(action.receipt)
    need(wrong is None, wrong, action.receipt.where)
    return "the word of the chosen macro and row, with its full effect on screen first", action.where


def check_m3_3(c: Chain) -> Answer:
    end, begin = head(c), start(c)
    for piece in (c.fixture.piece_x, c.fixture.piece_z):
        found = c.ev.find("C", "places", end.digest, piece)
        need(found.place == c.ev.find("C", "homes", piece).place, "X or Z is not at home", found.where)
    locks = set(c.fixture.locks)
    need(locks, "the start state holds no lock", "manifest.json.fixture")
    for action in c.new():
        need(locks <= set(action.orbits), "a lock of the start state was released", action.where)
    old, new = (c.ev.find("C", "locked_labels", state.digest) for state in (begin, end))
    need(old.labels == new.labels, "a locked orbit is not as it was", new.where)
    return "X and Z are home, and every locked orbit is unchanged and still locked", new.where


def check_m3_4(c: Chain) -> Answer:
    solver_targets(c)
    return "no target was set but by the solver", c.ev.place("R", "targets")


def check_m3_5(c: Chain) -> Answer:
    need(head(c).digest == c.fixture.target_digest, "the head is not the solved target state", c.main.where)
    return "the head is the target state", c.main.where


# --- M4: record, keep and use again ---


def use_m4(c: Chain) -> tuple[Row, Row, Row]:
    """The commit after the restart, its preview and the saved macro that the preview was made of."""
    _, after = restart(c)
    action = only([a for a in commits(c) if a.epoch >= after.epoch], "one commit belongs after the restart", after.where)
    preview = action.receipt.drawn
    need(preview and preview.macro, "the commit after the restart uses no saved macro", action.where)
    return action, preview, c.ev.find("J", "macros", action.session, preview.macro.macro, preview.macro.version)


def recorded(c: Chain, macro: Row) -> tuple[Row, list[Row], Row]:
    """The one recording behind the saved macro: its start, its turns in order, its stop."""
    rows = [r for r in c.ev.rows("R", "recordings") if (r.session, r.recording) == (macro.session, macro.recording)]
    place = c.ev.place("R", "recordings")
    need(rows, "the saved macro comes from no recording", macro.where)
    need([r.event for r in rows] == ["start", *["turn"] * (len(rows) - 2), "stop"],
         "the recording is not a start, turns and a stop",
         rows[0].where)
    begin, end = rows[0], rows[-1]
    refuse([r.receipt for r in rows] == sorted(r.receipt for r in rows), "sequence", "the recording's events go back", place)
    c.receipt(begin, "recording.start")
    c.receipt(end, "recording.stop")
    turns = [c.receipt(r) for r in rows[1:-1]]
    made = [a.receipt for a in c.turns() if begin.receipt < a.receipt.seq < end.receipt]
    need(turns == made, "the recording does not hold every turn between its start and its stop", begin.where)
    for row, receipt in zip(rows[1:-1], turns):
        prove(row.letter is not None, "the letter of a recorded turn is missing", row.where)
        need(receipt.actions[-1].literal == literal((row.letter,)), "a recorded letter is not the turn that was made", row.where)
    return begin, rows[1:-1], end


def check_m4_1(c: Chain) -> Answer:
    _, _, macro = use_m4(c)
    begin, turns, _ = recorded(c, macro)
    letters = tuple(r.letter for r in turns)
    need(len(set(letters)) >= 2, "the recording has fewer than two different turns", begin.where)
    need(c.ev.find("C", "words", literal(letters)).effect != IDENTITY_EFFECT, "the recorded word is the identity", begin.where)
    return f"a recording of {len(letters)} turns that moves something", begin.where


def check_m4_2(c: Chain) -> Answer:
    _, _, macro = use_m4(c)
    _, _, stop = recorded(c, macro)
    saved = c.action(macro).receipt
    need(saved and saved.seq > stop.receipt, "the macro was not saved after the stop", macro.where)
    for receipt in (c.receipt(stop), saved):
        need(receipt.before.digest == receipt.after.digest, "stopping or saving changed the puzzle", receipt.where)
    return "stopping and saving left the state alone", saved.where


def check_m4_3(c: Chain) -> Answer:
    _, _, macro = use_m4(c)
    _, turns, _ = recorded(c, macro)
    need(macro.letters == tuple(r.letter for r in turns), "the macro has other letters than the recording", macro.where)
    need(macro.literal == literal(macro.letters), "the macro's digest is not that of its letters", macro.where)
    return "the macro has the recording's letters, their digest and its name as its origin", macro.where


def check_m4_4(c: Chain) -> Answer:
    action, preview, macro = use_m4(c)
    _, after = restart(c)
    saved = c.action(macro)
    need(saved.epoch < after.epoch, "the macro was saved only after the restart", macro.where)
    loads = [r for r in chosen(c, action.receipt, "macro.add", "macro.replace", "macro.select")
             if r.epoch >= after.epoch and r.choice.value == macro.macro and r.at < preview.at]
    need(loads, "the macro was not loaded from the library after the restart", after.where)
    need(action.literal == literal(macro.letters), "the commit has other letters than the macro", action.where)
    wrong = c.seen_preview(action.receipt)
    need(wrong is None, wrong, action.receipt.where)
    return "restart, load, fresh preview, one commit", action.where


def check_m4_5(c: Chain) -> Answer:
    action, preview, macro = use_m4(c)
    need(preview.literal == macro.literal == action.literal, "the library record is not the committed word", preview.where)
    return f"the commit's preview names version {macro.version} of the saved macro", preview.where


# --- M5: follow a piece, keep a filter ---


def named_layer(c: Chain, rule: Row) -> bool:
    """Whether a written filter selects the layer that the task names."""
    return rule.layer is not None and (rule.layer.cell, rule.layer.layer) == (c.fixture.cell, c.fixture.layer)


def place_q(c: Chain, state: str) -> int:
    return c.ev.find("C", "places", state, c.fixture.piece_q).place


def turn_m5(c: Chain) -> Row:
    """The last standing turn that moved Q."""
    found = [a for a in commits(c) if c.survives(a) and place_q(c, a.pre) != place_q(c, a.post)]
    need(found, "no standing turn moved Q", c.main.where)
    return found[-1]


def check_m5_1(c: Chain) -> Answer:
    seen = {}
    for screen in c.shown(c.main):
        for view in screen.views:
            if view.visible and view.piece and view.piece.piece == c.fixture.piece_q:
                need(view.piece.place == place_q(c, screen.state), "a view shows Q at another place", screen.where)
                seen.setdefault(view.kind, screen)
    need(len(seen) == 2, "Q was not located in both the Local and the Global view", c.ev.place("V", "presentations"))
    return "Q was shown at its place in both views", seen["local"].where


def check_m5_2(c: Chain) -> Answer:
    action = turn_m5(c)
    need(place_q(c, start(c).digest) != place_q(c, head(c).digest), "Q is back at its first place", action.where)
    return "the turn moved Q to another place", action.where


def check_m5_3(c: Chain) -> Answer:
    written = {row.digest: row for row in c.ev.rows("J", "filters")}
    right = None
    for screen in c.shown(c.main):
        if screen.filter:
            shown = screen.filter
            prove(shown.digest in written, "what this filter selects is not recorded", screen.where)
            rule = written[shown.digest].layer
            if rule is None:  # Another filter that the solver looked at.
                continue
            members = c.ev.find("C", "layers", shown.state_digest, rule.cell, rule.layer).members
            need((shown.members, shown.count) == (members, len(members)), "the filter's places or count are not the model's",
                 screen.where)
            right = screen if named_layer(c, written[shown.digest]) else right
    need(right, "the second layer around the named cell was not shown", c.ev.place("V", "presentations"))
    return "every layer shown has the model's places and count", right.where


def check_m5_4(c: Chain) -> Answer:
    turn, end = turn_m5(c), head(c).digest
    right = [r for r in c.ev.rows("J", "filters") if r.session == c.main.session and named_layer(c, r)]
    saved = [r for r in right if c.action(r).row == "filter.save" and r.order < turn.order]
    need(saved, "the filter was not saved before the turn", turn.where)
    loads = [r for r in right if c.action(r).row == "filter.load" and r.order > turn.order
             and r.digest in {s.digest for s in saved}]
    need(loads, "the saved filter was not loaded after the turn", turn.where)
    loaded = c.action(loads[-1]).receipt
    screen = first((s for s in c.shown(c.main) if s.filter and s.at > loaded.at and s.filter.digest == loads[-1].digest
                    and s.filter.state_digest == s.state == end), "it was not counted again at the new state", loaded.where)
    return "saved, loaded after the turn and counted at the new state", screen.where


def answer_m5(c: Chain) -> tuple[int, bool]:
    """Where Q is at the end and whether that place is in the layer, from the final state of the model."""
    end = head(c).digest
    place = place_q(c, end)
    return place, place in c.ev.find("C", "layers", end, c.fixture.cell, c.fixture.layer).members


def check_m5_5(c: Chain) -> Answer:
    finish = c.ev.rows("O", "finish")
    need((finish.claims.place, finish.claims.in_layer) == answer_m5(c), "the finish statement is not the model's answer",
         finish.where)
    return "the finish statement gives Q's place and whether it is in the layer", finish.where


def statement(c: Chain) -> Row:
    """The finish statement, and the last delivery that it answers."""
    finish, deliveries = c.ev.rows("O", "finish"), c.ev.rows("O", "deliveries")
    seen = finish.delivery or 0
    refuse(seen <= len(deliveries) and (not seen or deliveries[seen - 1].at <= finish.at), "dangling",
           "a statement after a delivery that had not come", finish.where)
    return finish


def finish_m5(c: Chain) -> Answer:
    finish, end = statement(c), head(c).digest
    place, inside = answer_m5(c)
    before = [s for s in c.shown(c.main) if s.state == end and c.seen(s, finish) and s.at <= finish.at]
    need(any(v.visible and v.piece and (v.piece.piece, v.piece.place) == (c.fixture.piece_q,
                                                                          place) for s in before for v in s.views),
         "Q's new place was not on this unit's screen before the statement", finish.where)
    rules = {r.digest for r in c.ev.rows("J", "filters") if named_layer(c, r)}
    need(any(s.filter and s.filter.digest in rules and s.filter.state_digest == end and (place in s.filter.members) == inside
             for s in before), "whether it is in the layer was not on this unit's screen before the statement", finish.where)
    return "both facts were on this unit's screen before the statement", finish.where


def check_m5_6(c: Chain) -> Answer:
    classes, durable = undo_classes(), 0
    for receipt in c.receipts:
        if receipt.outcome in ("refused", "cancelled"):
            continue
        kind, count = classes.get(receipt.row, "none"), len(receipt.actions)
        if kind == "none":
            need(count == 0, "a display change made a history entry", receipt.where)
        elif kind != "journal" or count:  # A turn that turns nothing writes nothing.
            need(count == 1, f"a durable write made {count} entries", receipt.where)
            durable += 1
    return f"each of {durable} durable write(s) made one entry, and nothing else made any", c.ev.place("R", "receipts")


# --- M6: a tool of my own, tried in practice ---


def practice(c: Chain) -> Row:
    session = other_session(c, "solving")
    need(session.parent == c.main.session, "the practice session is not of this solve", session.where)
    need(session.prepared == c.fixture.practice_prepared, "the practice copy did not open with the start state's entries",
         session.where)
    return session


def proposal(c: Chain) -> tuple[Row, Row, Row]:
    """The one commit in the practice copy, its preview and the program run that proposed it."""
    session = practice(c)
    action = only(c.turns(session), "one commit belongs into the practice copy", session.where)
    preview = action.receipt.drawn
    need(preview and preview.run, "the commit applies no proposal of a program", action.where)
    return action, preview, c.ev.find("R", "program_runs", preview.run)


def compiled(c: Chain, run: Row) -> Row:
    return first((r for r in c.ev.rows("R", "compiles")
                  if r.passed and (r.session, r.module) == (run.session, run.module) and r.at <= run.at),
                 "no passing compile made the module that ran", run.where)


def check_m6_1(c: Chain) -> Answer:
    session = practice(c)
    opening = session.openings[0]
    need(opening.receipt is not None, "no command of the solver opened the practice copy", opening.where)
    receipt = c.receipts[opening.receipt - 1]
    need(receipt.row == "session.practice" and receipt.session == c.main.session and receipt.press,
         "the practice copy was not opened from the solve", receipt.where)
    return "a practice session of its own, in the solving profile", opening.where


def typed(c: Chain, source: str) -> Row:
    """The save of the document whose typed text has this digest."""
    documents = c.ev.rows("R", "documents")
    for save in documents:
        if save.event != "save" or save.digest != source:
            continue
        begin = [r for r in documents if (r.session, r.document) == (save.session, save.document)][0]
        if begin.event != "new" or begin.digest != IDENTITY_EFFECT:  # Opened from a file, or not empty at first.
            continue
        text = ""
        for edit in c.ev.rows("I", "edits"):
            if (edit.session, edit.document) == (save.session, save.document) and begin.at <= edit.at <= save.at:
                refuse(edit.position + edit.removed <= len(text), "contradiction", "an edit outside the text", edit.where)
                events = c.ev.rows("I", "events")
                refuse(edit.input <= len(events) and events[edit.input - 1].session == edit.session
                       and events[edit.input - 1].at <= edit.at, "dangling", "an edit of no input before it", edit.where)
                text = text[:edit.position] + edit.text + text[edit.position + edit.removed:]
        if hashlib.sha256(text.encode()).hexdigest() == source:
            return save
    raise Failed("the source that ran was not typed and saved in this unit", c.ev.place("I", "edits"))


def check_m6_2(c: Chain) -> Answer:
    _, _, run = proposal(c)
    made = compiled(c, run)
    save = typed(c, made.source)
    need(made.edition == "6cs-1", "the source is not in edition 6cs-1", made.where)
    return "the source that ran is the text typed in this unit", save.where


def check_m6_3(c: Chain) -> Answer:
    _, _, run = proposal(c)
    made = compiled(c, run)
    documents = c.ev.rows("R", "documents")
    for save in (r for r in documents if r.event == "save" and r.digest == made.source):
        closed = [r for r in documents if (r.event, r.session, r.document) == ("close", save.session,
                                                                               save.document) and r.at > save.at]
        for again in documents:
            if closed and again.event == "open" and again.at > closed[0].at \
                    and (again.session, again.digest) == (save.session, save.digest):
                return "the compiled bytes were saved, closed and opened again", again.where
    raise Failed("the compiled bytes are not those that were saved and opened again", made.where)


def check_m6_4(c: Chain) -> Answer:
    _, preview, run = proposal(c)
    need(run.entry in compiled(c, run).entries, "the module has no entry of this name", run.where)
    need(run.genuine and run.author == "own" and run.session == preview.session and run.at <= preview.at,
         "the proposal is not of a real run of the solver's own program", run.where)
    need(literal(run.letters) == preview.literal, "the preview is not the word that the run proposed", run.where)
    return "a real run of the compiled module by its entry, of the author class own", run.where


def check_m6_5(c: Chain) -> Answer:
    action, preview, run = proposal(c)
    word = c.ev.find("C", "words", preview.literal)
    need(len(run.letters) == word.turns == 2, "the proposal is not of exactly two turns", preview.where)
    wrong = c.seen_preview(action.receipt)
    need(wrong is None and action.receipt.press and c.survives(action), wrong or "the commit does not stand",
         action.receipt.where)
    return "the proposal was presented and committed once by the solver", action.where


def check_m6_6(c: Chain) -> Answer:
    need(not c.new(), "the solve has a new entry", c.main.where)
    old, last = c.main.openings[0], c.main.openings[-1].closing
    need(snap(old.snapshot) == snap(last.snapshot), "the solve is not as it was", last.where)
    return "the solve's state and both histories are as they were", last.where


# --- M7: into Jumble and back ---


def crossing(c: Chain) -> Row:
    return first((a for a in c.new() if a.kind == "crossing"), "no crossing into Jumble is recorded", c.main.where)


def refused_exit(c: Chain) -> Row:
    after = crossing(c)
    found = [r for r in c.receipts if r.row == "jumble.off" and r.outcome == "refused" and r.seq > after.receipt.seq]
    return first((r for r in found if r.code in OFF_LATTICE), "no exit was refused because of the poses", after.where)


def check_m7_1(c: Chain) -> Answer:
    begin = crossing(c)
    turns = [a for a in c.turns() if a.kind in ("jumble_move", "jumble_word") and a.order > begin.order]
    turn = first((a for a in turns if c.ev.find("C", "poses", a.post).off_lattice > 0), "no turn left the lattice", begin.where)
    return "a crossing, and a turn that leaves the lattice", turn.where


def check_m7_2(c: Chain) -> Answer:
    receipt = refused_exit(c)
    need(c.ev.find("C", "poses", receipt.before.digest).off_lattice > 0, "the poses were on the lattice", receipt.where)
    need(not receipt.changed, "the refused exit changed something", receipt.where)
    screen = first((s for s in c.shown(c.main) if s.refusal and (s.refusal.receipt, s.refusal.code) == (receipt.seq, receipt.code)
                    and s.at >= receipt.at), "the reason of this refusal was not shown", receipt.where)
    return "the exit was refused with its reason and changed nothing", screen.where


def check_m7_3(c: Chain) -> Answer:
    begin, refusal = crossing(c), refused_exit(c)
    exits = [a for a in c.new() if a.kind == "exit" and a.receipt.seq > refusal.seq and c.survives(a)]
    out = first(exits, "no exit stands after the refused one", refusal.where)
    need(any(a.receipt.seq > refusal.seq and a.order < out.order for a in c.turns()), "no legal step led back", out.where)
    poses = c.ev.find("C", "poses", out.pre)
    need((poses.off_lattice, poses.nu) == (0, 0), "a piece was still off the lattice", poses.where)
    need(out.post == begin.pre and out.domain == "labels", "the exit has other labels than the crossing", out.where)
    need(head(c).digest == out.post, "the unit does not end at the exit", c.main.where)
    return "a legal step led back, and the exit has the original labels", out.where


# --- M8: choose a repair ---


def repair(c: Chain) -> tuple[Row, Row, Row, Row]:
    """The committed word, the solver's pick, its list and the row that they picked."""
    words = [a for a in c.new() if a.kind == "jumble_word"]
    word = first([a for a in words if c.survives(a)][-1:] or words[-1:], "no repair was committed", c.main.where)
    picks = [r for r in chosen(c, word.receipt, "jumble.repair.stage") if r.choice.list]
    need(picks, "the solver picked no row of a repair list", word.where)
    pick = picks[-1]
    listed = c.ev.find("R", "repair_lists", pick.session, pick.choice.list)
    need(type(pick.choice.value) is int and 1 <= pick.choice.value <= len(listed.rows), "the pick is no row of its list",
         pick.where)
    return word, pick, listed, listed.rows[pick.choice.value - 1]


def check_m8_1(c: Chain) -> Answer:
    lists = c.ev.rows("R", "repair_lists")
    need(any(row.cap == c.fixture.cap for row in lists), "there was no repair list of the named cap",
         c.ev.place("R", "repair_lists"))
    named = [r for r in c.receipts if r.row == "jumble.cap.name" and r.press and r.choice and r.outcome != "refused"]
    for row in lists:
        caps = [r.choice.value for r in named if r.session == row.session and r.at < row.at]
        need(caps and caps[-1] == row.cap, "a list of a cap that the solver had not named", row.where)
    for screen in c.screens:
        need(not screen.repairs or any(r.at < screen.at for r in named), "a list before the solver named a cap", screen.where)
    return "every list is of the cap that the solver had named", named[0].where


def check_m8_2(c: Chain) -> Answer:
    last = None
    for screen in c.shown(c.main):
        if screen.repairs:
            listed = c.ev.find("R", "repair_lists", screen.session, screen.repairs.list)
            rows = tuple(key_of(r, ["x", "d", "y", "z", "delta"]) for r in screen.repairs.rows)
            kernel = tuple(key_of(r, ["x", "d", "y", "z", "delta"]) for r in c.ev.find("C", "repairs", listed.base,
                                                                                       listed.cap).rows)
            need(rows == kernel, "the list on screen is not the kernel's whole list in its order", screen.where)
            need(all(a[:2] < b[:2] for a, b in zip(rows, rows[1:])), "the list is not ordered by x and then d", screen.where)
            need(not any(r.marked for r in screen.repairs.rows), "a row of the list is marked", screen.where)
            last = screen if listed.cap == c.fixture.cap else last
    need(last, "the named cap's list was not shown", c.ev.place("V", "presentations"))
    return "the kernel's whole list in its own order, with nothing marked", last.where


def check_m8_3(c: Chain) -> Answer:
    word, pick, listed, row = repair(c)
    newest = [r for r in c.ev.rows("R", "repair_lists") if r.session == pick.session and r.at <= pick.at][-1:]
    need(newest == [listed] and (listed.base, listed.cap) == (word.pre, c.fixture.cap) and pick.before.digest == word.pre,
         "the row is not of the live list of the named cap", pick.where)
    need(any(s.repairs and s.repairs.list == listed.list and c.seen(s, pick.press.decision) for s in c.shown(c.main)),
         "the solver picked before the list was on screen", pick.where)
    turns = [(listed.cap, row.x), (row.d, row.y), *([(listed.cap, row.z)] if row.z is not None else [])]
    need([(r.cap, r.item) for r in word.rotations] == turns, "the committed word is not the picked row", word.where)
    need(len(word.receipt.actions) == 1, "the word is not one entry", word.receipt.where)
    return "the picked row of the live list, committed as one entry", word.where


def check_m8_4(c: Chain) -> Answer:
    word, _, _, row = repair(c)
    old, new = (c.ev.find("C", "blockers", state, c.fixture.cap).blocking for state in (word.pre, word.post))
    need(new - old == row.delta, "the blocking count did not change by the row's number", word.where)
    shown = [s for s in c.shown(c.main) if s.repair_delta is not None and s.state == word.post]
    need(shown, "the change was not shown after the repair", word.where)
    need(all(s.repair_delta == row.delta for s in shown), "the screen shows another change", shown[0].where)
    return f"the blocking count changed by {row.delta}, as the row and the checker say", shown[0].where


def check_m8_5(c: Chain) -> Answer:
    word, *_ = repair(c)
    steps = [a for a in c.new() if a.kind in STEPS and a.target == word.order]
    need([a.kind for a in steps[:2]] == ["undo", "redo"], "the word was not undone and then redone", word.where)
    need(all(a.post == (word.pre if a.kind == "undo" else word.post) for a in steps), "a step moved only a part of the word",
         steps[0].where)
    need(c.survives(word) and head(c).digest == word.post, "the word does not stand at the end", word.where)
    return "undo and redo moved the whole word", steps[1].where


# --- M9: a small research check, twice ---


def research_run(c: Chain) -> tuple[Row, Row, Row | None]:
    """The research session, the unit's one run of the claim and its reproduction."""
    session = other_session(c, "research")
    for row in c.ev.rows("R", "research_runs"):
        refuse((row.answer is None) == (row.reproduces is None), "contradiction", "only a reproduction has an answer", row.where)
    runs = [r for r in c.ev.rows("R", "research_runs") if r.session == session.session and r.claim == c.fixture.claim]
    again = {r.reproduces: r for r in runs if r.reproduces is not None}
    own = [r for r in runs if r.reproduces is None and r.genuine]
    need(own, "the research session has no real run of the claim", session.where)
    run = next((r for r in own if r.run in again), own[0])
    return session, run, again.get(run.run)


def check_m9_1(c: Chain) -> Answer:
    session, run, _ = research_run(c)
    imported = {(r.name, r.digest) for r in c.ev.rows("R", "research_imports") if r.session == session.session and r.at < run.at}
    need(set(c.fixture.files.items()) <= imported, "a named file was not imported into the research session before the run",
         run.where)
    need(run.inputs == c.fixture.files, "the run does not read the imported files", run.where)
    return f"{len(run.inputs)} file(s) imported, and the run is bound to them", run.where


def report_m9(c: Chain, until: Row | None = None) -> Row:
    session, run, _ = research_run(c)
    screens = [s for s in c.shown(session) if s.report and s.report.run == run.run and s.at >= run.at and c.seen(s, until)]
    return first(screens, "the report of this run was not opened", run.where)


def check_m9_2(c: Chain) -> Answer:
    _, run, _ = research_run(c)
    screen = report_m9(c)
    need(run.verdict == screen.report.verdict == "pass", "the run or its report does not say pass", screen.where)
    need(c.ev.find("C", "research_runs", run.run).verdict == "pass", "the checker's own run does not pass", run.where)
    return "the run passed, and its report was opened", screen.where


def check_m9_3(c: Chain) -> Answer:
    _, run, again = research_run(c)
    need(again and again.genuine and again.at > run.at, "there is no real reproduction of this run", run.where)
    need((again.inputs, again.seed, again.result, again.verdict) == (run.inputs, run.seed, run.result, run.verdict)
         and again.answer == "same", "the reproduction is not the same run", again.where)
    for row in (run, again):
        checked = c.ev.find("C", "research_runs", row.run)
        need((checked.result, checked.verdict) == (row.result, row.verdict), "the checker has another result", row.where)
    return "a real reproduction with the same inputs, seed and result", again.where


def check_m9_4(c: Chain) -> Answer:
    _, run, again = research_run(c)
    done = again or run
    need(not c.new(), "the solve has a new entry", c.main.where)
    need(snap(c.main.openings[0].snapshot) == snap(c.main.openings[-1].closing.snapshot), "the solve is not as it was",
         c.main.where)
    back = first((s for s in c.shown(c.main) if s.at > done.at), "the solver did not go back to the solve", done.where)
    states = [r for r in c.ev.rows("R", "isolation") if r.session == c.main.session and r.at > done.at]
    prove(states, "what the solve holds of the research session is not recorded", c.ev.place("R", "isolation"))
    for row in states:
        c.window(row)
        need((row.grants, row.previews, row.outputs) == (0, 0, 0), "the solve holds something of the research session", row.where)
    for screen in (s for s in c.screens if s.session == c.main.session):
        prove(screen.research_leaks is not None, "whether this screen shows research content is not recorded", screen.where)
        need(screen.research_leaks == 0 and not screen.report, "a screen of the solve shows research content", screen.where)
    return "back in the solve, which is unchanged and holds nothing of the research session", back.where


def check_m9_5(c: Chain) -> Answer:
    _, run, _ = research_run(c)
    finish = c.ev.rows("O", "finish")
    need(finish.claims.verdict == run.verdict == report_m9(c).report.verdict, "the stated verdict is not the report's",
         finish.where)
    return "the stated verdict is the report's", finish.where


def finish_m9(c: Chain) -> Answer:
    finish = statement(c)
    screen = report_m9(c, finish)
    need(screen.at <= finish.at and screen.report.verdict == finish.claims.verdict,
         "the verdict was not on this unit's screen before the statement", finish.where)
    return "the verdict was on this unit's screen before the statement", screen.where


# --- M10: look into a log before taking it over ---


def imported(c: Chain) -> Row:
    return only([a for a in commits(c) if a.row == "file.log.import"], "one imported log belongs here", c.main.where)


def check_m10_1(c: Chain) -> Answer:
    for export in c.ev.rows("R", "exports"):
        receipt = c.receipt(export, "file.log.export")
        if receipt.session == c.main.session and receipt.before.digest == start(c).digest \
                and c.ev.find("C", "decoded", export.digest).state_digest == start(c).digest:
            return "the exported log replays to the start state", export.where
    raise Failed("no exported log replays to the start state", c.ev.place("R", "exports"))


def check_m10_2(c: Chain) -> Answer:
    for row in c.ev.rows("R", "log_checks"):
        refuse(row.passed == (row.code is None), "contradiction", "a check passes, or it has a reason", row.where)
    checks = [r for r in c.ev.rows("R", "log_checks") if r.digest == c.fixture.damaged]
    check = first(checks, "the damaged log was not checked", c.ev.place("R", "log_checks"))
    for check in checks:
        receipt = c.receipt(check, "file.log.check")
        need(not check.passed and check.code in ALTERED_DIGEST, "it did not fail because of the altered digest", check.where)
        need(receipt.outcome in ("no_effect", "refused") and receipt.before == receipt.after, "the check changed something",
             receipt.where)
    return "the damaged log failed because of its digest and changed nothing", check.where


def check_m10_3(c: Chain) -> Answer:
    action = imported(c)
    receipt = action.receipt
    need(receipt.checked == c.fixture.good, "the imported bytes are not those of the good log", receipt.where)
    passed = [r for r in c.ev.rows("R", "log_checks") if r.digest == receipt.checked and r.passed
              and c.receipt(r, "file.log.check").seq < receipt.seq and c.receipt(r).session == receipt.session]
    need(passed, "these bytes had not passed a check", receipt.where)
    need(receipt.press and receipt.press.confirm is True, "the solver did not confirm this import", receipt.where)
    need(len(receipt.actions) == 1, "the import is not one entry", receipt.where)
    need(c.ev.find("C", "decoded", receipt.checked).state_digest == action.post, "the import does not end at the log's state",
         action.where)
    saved = [r for r in c.ev.rows("R", "checkpoints") if r.receipt == receipt.seq]
    saved = first(saved, "no checkpoint was written for this import", receipt.where)
    need(receipt.press.at < saved.at < receipt.at, "the checkpoint was not written before the import", saved.where)
    need(c.ev.find("C", "decoded", saved.digest).state_digest == action.pre, "the checkpoint is not of the state before",
         saved.where)
    return "checked by its bytes, confirmed, with a checkpoint first, and one entry", action.where


def check_m10_4(c: Chain) -> Answer:
    imported(c)
    begin = c.main.openings[0].snapshot
    need(begin.documents, "there is no unsaved text to keep", c.main.openings[0].where)
    for opening in c.main.openings:
        for snapshot, place in ((opening.snapshot, opening.where), (opening.closing.snapshot, opening.closing.where)):
            need((snapshot.preferences, snapshot.documents) == (begin.preferences, begin.documents),
                 "the preferences or the unsaved text changed", place)
    return "the preferences and the unsaved text are as before", c.main.openings[-1].closing.where


def check_m10_5(c: Chain) -> Answer:
    action = imported(c)
    before, after = restart(c)
    need(action.epoch <= before.epoch and action.post == c.fixture.import_head,
         "the import did not reach [1, 2] before the end", action.where)
    need(before.closing.snapshot.digest == after.snapshot.digest == action.post, "the head did not survive the restart",
         after.where)
    later = [a for a in c.turns() if a.epoch >= after.epoch]
    need([(a.kind, a.target) for a in later] == [("undo", action.order), ("redo", action.order)],
         "after the restart there is not one undo and one redo of the import", after.where)
    need([a.post for a in later] == [start(c).digest, c.fixture.import_head], "the undo and the redo do not reach [5] and [1, 2]",
         later[0].where)
    return "the head survived; the undo reached [5] and the redo [1, 2]", later[1].where


def check_m10_6(c: Chain) -> Answer:
    given_up = [r for r in c.receipts if r.outcome == "cancelled"]
    for receipt in given_up:
        need(not receipt.changed, "a cancelled action changed the state, the locks or a history", receipt.where)
    return f"none of {len(given_up)} cancelled action(s) changed anything", c.ev.place("R", "receipts")


# --- M11: find the tools ---


def check_m11_1(c: Chain) -> Answer:
    screen = first((s for s in c.shown(c.main) if s.help == c.fixture.control), "the help of that control was not open",
                   c.ev.place("V", "presentations"))
    return "the help of that very control was open", screen.where


def check_m11_2(c: Chain) -> Answer:
    screens = [s for s in c.screens if s.usable and s.density is not None]
    prove(len(screens) >= 2, "the panels' density is recorded on fewer than two screens", c.ev.place("V", "presentations"))
    need(screens[-1].density > screens[0].density, "the panels did not become denser", screens[-1].where)
    return f"the panels went from density {screens[0].density} to {screens[-1].density}", screens[-1].where


def check_m11_3(c: Chain) -> Answer:
    earlier = {a.order: a.post for a in c.main.actions if a.history == "move" and c.survives(a)}
    for screen in c.shown(c.main):
        views = [v for v in screen.views if v.visible]
        old = {v.view for v in views if v.order in earlier and v.state_digest == earlier[v.order] != screen.state}
        live = {v.view for v in views if v.order is None and v.state_digest == screen.state}
        if old and live and len(old | live) >= 2:
            return "one view showed an earlier state while another showed the present one", screen.where
    raise Failed("no screen showed an earlier and the present state in two views", c.ev.place("V", "presentations"))


def check_m11_4(c: Chain) -> Answer:
    for action in c.new():
        need(action.history != "move", "the move history has a new entry", action.where)
    need(start(c).move_history == head(c).move_history, "the move history is not as it was", c.main.where)
    return "the move history is unchanged", c.main.where


# --- The tables ---

_TASKS = json.loads(TASKS_PATH.read_bytes())
_COMMON = {row["id"]: row["text"] for row in _TASKS["common"]}
_PASSED = {task["id"]: task["passed"] for task in _TASKS["tasks"]}
_OBSERVED = {task["id"]: task.get("observed", []) for task in _TASKS["tasks"]}
_ALL = " ".join(_PASSED)

COMMON_ROWS = tuple(Condition(name, _ALL, _COMMON[name], check) for name, check in (
    ("G1", check_g1), ("G2", check_g2), ("G3", check_g3), ("G4", check_g4), ("G5", check_g5), ("G6", check_g6), ("G7", check_g7),
    ("G8", check_g8)))
_CHECKS: dict[str, tuple[Callable[[Chain], Answer], ...]] = {
    "M1": (check_m1_1, check_m1_2, check_m1_3),
    "M2": (check_m2_1, check_m2_2, check_m2_3, check_m2_4, check_m2_5),
    "M3": (check_m3_1, check_m3_2, check_m3_3, check_m3_4, check_m3_5),
    "M4": (check_m4_1, check_m4_2, check_m4_3, check_m4_4, check_m4_5),
    "M5": (check_m5_1, check_m5_2, check_m5_3, check_m5_4, check_m5_5, check_m5_6),
    "M6": (check_m6_1, check_m6_2, check_m6_3, check_m6_4, check_m6_5, check_m6_6),
    "M7": (check_m7_1, check_m7_2, check_m7_3),
    "M8": (check_m8_1, check_m8_2, check_m8_3, check_m8_4, check_m8_5),
    "M9": (check_m9_1, check_m9_2, check_m9_3, check_m9_4, check_m9_5),
    "M10": (check_m10_1, check_m10_2, check_m10_3, check_m10_4, check_m10_5, check_m10_6),
    "M11": (check_m11_1, check_m11_2, check_m11_3, check_m11_4),
}
TASK_ROWS = tuple(Condition(f"{unit}.{n}", unit, sentence, check) for unit, checks in _CHECKS.items()
                  for n, (sentence, check) in enumerate(zip(_PASSED[unit], checks, strict=True), 1))
ALL_ROWS = COMMON_ROWS + TASK_ROWS


def rows_for_unit(unit: str) -> list[Condition]:
    return [*COMMON_ROWS, *(row for row in TASK_ROWS if row.unit == unit)]


def _survived_m3(c: Chain) -> Any:
    return any(o.launch > 1 and o.snapshot.digest == c.fixture.target_digest for o in c.main.openings)


def _into_phase(c: Chain) -> Any:
    return any(r.row == "macro.add" and r.actions and r.launch > 1 for r in c.receipts)


def _crossing_after_restart(c: Chain) -> Any:
    crossed = any(a.kind == "crossing" and a.epoch < c.main.openings[-1].epoch for a in c.new())
    return crossed and len(c.launches) > 1 and not c.faults


_OBSERVE: dict[str, tuple[Callable[[Chain], Any], ...]] = {
    "M3": (_survived_m3, lambda c: len(commits(c)) <= 3),
    "M4": (_into_phase,),
    "M7": (_crossing_after_restart,),
    "M8": (lambda c: any(a.kind == "jumble_word" and len(a.rotations) in (2, 3) for a in c.new()),),
    "M11": (lambda c: sum(a.history == "layout" and a.kind not in STEPS for a in c.new()) == 1,),
}
OBSERVATIONS = tuple((f"{unit}.obs{n}", unit, sentence, observe) for unit, sentences in _OBSERVED.items()
                     for n, (sentence, observe) in enumerate(zip(sentences, _OBSERVE.get(unit, ()), strict=True), 1))


def observations(c: Chain) -> list[dict[str, Any]]:
    """What is recorded beside the conditions. It decides nothing."""
    return [{"id": name, "sentence": sentence, "observed": bool(observe(c))}
            for name, unit, sentence, observe in OBSERVATIONS if unit == c.unit]
