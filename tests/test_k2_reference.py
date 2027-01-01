"""K2's solver-agent benchmark as files (renderer/shell/k2_reference): the tasks, their reference scripts, what may leak,
and the spending guard. No model, no window, no network. Standard library only.
"""
import ast
import base64
import copy
import hashlib
import itertools
import json
import math
import os
import re
import struct
import subprocess
import sys
import tempfile
import traceback
import unittest
import zlib
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "renderer" / "shell" / "k2_reference"
sys.path.insert(0, str(FOLDER))

import check  # noqa: E402
import spend  # noqa: E402

TASKS, SCRIPTS = check.load_all()
TABLE = check.Table()
BY_ID = {script["id"]: script for script in SCRIPTS}
PUBLIC_FILES = ("tasks.json", "long_units.json", "packet.md", "solver_prompt.md", "tools.json")


def text(name):
    return (FOLDER / name).read_text(encoding="utf-8")


def step(script, name):
    return next(row for row in script["steps"] if row["id"] == name)


def broken(script_id, change):
    """The errors of all files after `change` has edited a copy of one script."""
    script = copy.deepcopy(BY_ID[script_id])
    change(script)
    return check.check_all(TASKS, [script if row["id"] == script_id else row for row in SCRIPTS], TABLE)


def argument(name, **arguments):
    """An edit that gives a step other arguments."""
    return lambda script: step(script, name)["arguments"].update(arguments)


def put(script, after, name, model, **fields):
    """Adds a copy of the step `model` behind the step `after`; `expect` changes only the fields that it names."""
    added = copy.deepcopy(step(script, model)) | {"id": name}
    added["expect"] |= fields.pop("expect", {})
    script["steps"].insert(script["steps"].index(step(script, after)) + 1, added | fields)


def appended(name, command, state, moves, arguments=None, **fields):
    """An edit that adds one completed step to a script."""
    def change(script):
        layout = script["steps"][-1]["expect"]["layout"]
        script["steps"].append({"id": name, "command": command, "mark": "ok", "arguments": arguments or {"hint": {"program": "hint"}},
                                "expect": {"outcome": "done", "state": state, "moves": moves, "layout": layout, "check": ["x"]},
                                **fields})
    return change


# The canonical form of ej_words.json, as c600-k2-fixtures pins it.
EJ_MANIFEST_SHA256 = "0dcea4208b8b6a4f3ba97c12b35caf0eac1ed3e84f67cb3de07670f3da5ecf4e"


class Files(unittest.TestCase):
    def test_the_files_pass_their_own_check(self):
        self.assertEqual(check.check_all(TASKS, SCRIPTS, TABLE), [])
        self.assertEqual(check.check_leaks(TASKS, SCRIPTS), [])

    def test_the_start_words_are_the_pinned_ones(self):
        """The generator pins them too, but its own tests do not run for a pull request that changes this file alone."""
        words = json.loads((FOLDER / "ej_words.json").read_text(encoding="utf-8"))
        canonical = json.dumps(words, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
        self.assertEqual(hashlib.sha256(canonical).hexdigest(), EJ_MANIFEST_SHA256)

    def test_every_task_has_exactly_one_script(self):
        self.assertEqual([task["id"] for task in TASKS["tasks"]], [f"M{n}" for n in range(1, 12)])
        self.assertEqual([(s["id"], s["task"]) for s in SCRIPTS], [(f"B{n}", f"M{n}") for n in range(1, 12)])
        self.assertTrue(check.check_all(TASKS, SCRIPTS[:-1], TABLE))
        self.assertTrue(check.check_all(TASKS, [*SCRIPTS, SCRIPTS[0]], TABLE))

    def test_every_command_is_in_the_table_or_is_a_marked_draft_row(self):
        used = {(row["command"], row["mark"]) for script in SCRIPTS for row in script["steps"] if "command" in row}
        drafts = {command for command, mark in used if mark == "D"}
        for command, mark in used:
            self.assertEqual(command in TABLE.rows, mark != "D", command)
        # The five rows of the owner's third decision, and the one that has a way round (benchmark, section F).
        # Two of the five, setup.search and setup.row.use, are rows of the table now and wait for their code.
        self.assertEqual(drafts, {"jumble.cap.name", "jumble.repair.focus", "jumble.repair.stage", "view.committed"})
        self.assertLessEqual({("setup.search", "R"), ("setup.row.use", "R")}, used)
        self.assertLessEqual(drafts, TABLE.drafts)

    def test_every_script_starts_on_the_given_session_folder(self):
        for script in SCRIPTS:
            first = script["steps"][0]
            self.assertEqual((first["id"], first["mark"], first["needs"]), ("0", "0", "P2"), script["id"])

    def test_the_steps_keep_the_texts_numbers(self):
        last = {"B1": 7, "B2": 17, "B3": 8, "B4": 6, "B5": 6, "B6": 6, "B7": 5, "B8": 5, "B9": 5, "B10": 6, "B11": 3}
        for script in SCRIPTS:
            numbers = {int(re.match(r"\d+", row["id"])[0]) for row in script["steps"]}
            self.assertEqual(numbers, set(range(last[script["id"]] + 1)), script["id"])

    def test_b2_leaves_the_histories_of_the_texts_table(self):
        table = {"0": ("S", "- -", "- -"), "1": ("a", "a -", "- -"), "2b": ("a", "a -", "- -"), "3": ("a", "a -", "- -"),
                 "4": ("a", "a -", "L1 -"), "5": ("ab", "b -", "L1 -"), "6b": ("ab", "b -", "L1 -"), "7": ("ab", "b -", "L1 -"),
                 "8b": ("ab", "b -", "L1 -"), "9": ("a", "a b", "L1 -"), "10": ("a", "a b", "- L1"), "11": ("a", "a b", "- L1"),
                 "12c": ("a", "a b", "- L1"), "13": ("a", "a b", "L1 -"), "14": ("ab", "b -", "L1 -"), "15b": ("S", "- a", "L1 -"),
                 "16": ("S", "- a", "- L1"), "17": ("S", "- a", "- L1")}
        for name, (state, moves, layout) in table.items():
            expect = step(BY_ID["B2"], name)["expect"]
            found = (expect["state"], *(" ".join(target or "-" for target in expect[history]) for history in ("moves", "layout")))
            self.assertEqual(found, (state, moves, layout), name)

    def test_the_files_hold_no_private_path_and_only_ascii(self):
        for path in [*FOLDER.glob("*.*"), *(FOLDER / "scripts").glob("*.json")]:
            raw = path.read_bytes()
            self.assertTrue(raw.isascii(), path.name)
            self.assertNotIn(b"\r", raw, path.name)
            self.assertIsNone(re.search(rb"\b[A-Za-z]:[\\/](?!/)|\\Users\\|/home/", raw), path.name)

    def test_the_command_line_prints_the_waiting_list(self):
        done = subprocess.run([sys.executable, "-B", str(FOLDER / "check.py")], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("0 errors", done.stdout)
        self.assertIn("  B9  P2: 0; P8: 1b, 2a, 2b, 3a, 3b, 4a, 4b, 5\n", done.stdout)


class Checker(unittest.TestCase):
    """Each rule of the checker refuses a copy that breaks it."""

    def refuses(self, script, change, words):
        errors = broken(script, change)
        self.assertTrue(any(words in error for error in errors), errors)

    def test_commands_and_arguments(self):
        def edit(name, **fields):
            return lambda script: step(script, name).update(fields)
        self.refuses("B1", edit("6a", command="session.unwind"), "unknown command")
        self.refuses("B1", argument("5", draft={"from": "3.draft"}), "has no argument 'draft'")
        self.refuses("B1", argument("5", preview={"from": "3.draft"}), "3.draft is a ResolvedDraftRef, not a PreviewId")
        self.refuses("B1", argument("5", preview={"from": "7b.preview"}), "no earlier step gives")
        self.refuses("B1", argument("3", phase={"value": "Middle"}), "is no word of PhaseId")
        self.refuses("B1", argument("3", cap={"value": 0}), "belongs in the operands")
        self.refuses("B1", lambda script: step(script, "5")["arguments"].clear(), "missing arguments ['preview']")
        self.refuses("B1", lambda script: script["operands"]["T1.cap"].update(value=600), "600 is not a CapId")
        self.refuses("B1", edit("5", needs=None), "needs one package")
        self.refuses("B1", edit("6a", key="Ctrl+U"), "the frozen key map does not give Ctrl+U")
        self.refuses("B4", lambda script: step(script, "5").pop("answer"), "a confirmation is due")
        self.refuses("B8", lambda script: step(script, "3a")["arguments"].pop("step"), "missing arguments ['step']")
        self.refuses("B8", argument("3a", step={"value": 4}), "4 is no word of RepairStep")
        self.refuses("B8", edit("2a", mark="R"), "unknown command 'jumble.cap.name'")
        self.refuses("B2", edit("9", mark="D"), "is in the command table now")

    def test_expectations(self):
        self.refuses("B1", lambda script: step(script, "4").pop("expect"), "missing expectation")
        self.refuses("B1", lambda script: step(script, "4")["expect"].pop("layout"), "missing expectation: layout")
        self.refuses("B1", lambda script: step(script, "4")["expect"].update(check=[]), "missing expectation: check")
        # The table says that a preview writes nothing, that a draft is an entry, and that a layout step is no move.
        self.refuses("B1", lambda script: step(script, "4")["expect"].update(state="d1"), "expects state d1")
        self.refuses("B1", lambda script: step(script, "3")["expect"].update(moves=[None, None]), "names none")
        self.refuses("B2", lambda script: step(script, "10")["expect"].update(moves=[None, "a"]), "expects moves")
        self.refuses("B2", lambda script: step(script, "7")["expect"].update(state="aba"), "expects state aba")

    def test_an_undo_of_the_prepared_commit_is_refused(self):
        # M3's negative twin: the state is solved and no work was done (G3).
        def twin(script):
            script["steps"] = [script["steps"][0], {
                "id": "1", "command": "session.undo", "mark": "ok", "arguments": {"hint": {"program": "hint"}},
                "expect": {"outcome": "done", "state": "solved", "moves": [None, "prepared"], "layout": [None, None], "check": ["x"]}}]
            script["must_fail"] = []
        self.refuses("B3", twin, "takes back a prepared action (G3)")

    def test_a_target_or_a_choice_that_the_solver_did_not_make(self):
        self.refuses("B3", argument("3d", piece={"program": "focus"}), "a target that the solver did not choose")
        self.refuses("B3", argument("2b", orbit={"operand": "P"}), "a target that the solver did not choose")
        self.refuses("B3", lambda script: script["operands"]["X"].update(given_by="fixture"), "a target that the solver did not choose")
        self.refuses("B8", lambda script: script["operands"]["cap"].update(given_by="script"), "a target that the solver did not choose")
        self.refuses("B3", lambda script: script["operands"]["S"].update(given_by="fixture"), "a choice that the solver did not make")
        self.refuses("B3", argument("5c", row={"from": "4.rows"}), "4.rows is a List<SetupRow>, not a SetupRow")
        self.refuses("B3", argument("5c", row={"from": "4.rows", "pick": "best"}), "a row is picked by the script")

    def test_an_operand_of_the_brief_is_what_the_brief_says(self):
        def second_cap(script):
            script["operands"]["other"] = {"type": "CapId", "given_by": "brief", "value": 86}
            step(script, "2b")["arguments"]["cap"] = {"operand": "other"}

        def value(name, value):
            return lambda script: script["operands"][name].update(value=value)
        self.refuses("B8", second_cap, "B8 other: the brief of M8 does not say 'cap C87'")
        self.refuses("B8", value("cap", 86), "does not say 'cap C87'")
        self.refuses("B5", value("filter.cell", 1), "does not say 'cell 2'")
        self.refuses("B3", value("orbit", 32), "does not say 'orbit 32'")
        self.refuses("B5", value("filter.layer", 3), "does not say 'third layer'")
        self.refuses("B9", value("group", "15/macro:certificates/R02.json#"), "does not say 'claim R02'")
        self.refuses("B3", lambda script: script["operands"].update(Y=script["operands"]["X"]),
                     "B3 Y: the brief of M3 does not say 'piece Y'")
        # Piece Z stands in the brief too, but it is not the piece to bring home, and a buffer place is not its home.
        self.refuses("B3", argument("3d", piece={"operand": "Z"}), "the brief of M3 does not say 'bring Z home'")
        self.refuses("B3", argument("3d", destination={"operand": "A"}), "the brief of M3 does not say 'bring A home'")
        self.refuses("B3", argument("3a", position={"operand": "X.home"}),
                     "X.home is not what the brief calls 'these two buffer places'")

    def test_a_result_is_what_its_command_returns(self):
        def chosen(script):
            step(script, "2b")["gives"]["chosen"] = "RepairRow"
            step(script, "3b")["arguments"]["row"] = {"from": "2b.chosen"}

        def gives(name, **results):
            return lambda script: step(script, name).update(gives=results)
        self.refuses("B8", chosen, "jumble.repair.list returns no 'chosen' of type RepairRow")
        self.refuses("B8", gives("2b", rows="RepairRow"), "jumble.repair.list returns no 'rows' of type RepairRow")
        self.refuses("B1", gives("6a", entry="JournalEntry"), "session.undo returns no 'entry'")
        self.refuses("B1", gives("0", preview="PreviewId"), "an act returns no 'preview'")
        self.refuses("B3", lambda script: step(script, "5c")["arguments"].update(row={"from": "4.rows", "pick": "S"}),
                     "S is a MacroRevisionRef and picks no SetupRow")

    def test_a_preview_dies(self):
        def execute(name, preview, *lost):
            """The step `name` uses `preview`, and the steps `lost` are left out."""
            def change(script):
                step(script, name)["arguments"]["preview"] = {"from": preview}
                script["steps"] = [row for row in script["steps"] if row["id"] not in lost]
            return change

        def outcome(name, value):
            return lambda script: step(script, name)["expect"].update(outcome=value)

        def used_twice(script):
            again = copy.deepcopy(step(script, "5"))
            again.update(id="5b")
            again["expect"]["moves"] = ["again", None]
            script["steps"].insert(script["steps"].index(step(script, "5")) + 1, again)

        def refused_first(script):
            refused = copy.deepcopy(step(script, "5"))
            refused.update(id="4b", expect={**copy.deepcopy(step(script, "4")["expect"]), "outcome": "refused"})
            script["steps"].insert(script["steps"].index(step(script, "5")), refused)
        # A refused preview gives nothing. A cancel, a restart, a newer preview, a refusal and a commit each end one.
        self.refuses("B1", outcome("4", "refused"), "only a completed step returns something")
        self.refuses("B1", outcome("4", "refused"), "no earlier step gives '4.preview'")
        self.refuses("B4", execute("6g", "4a.preview"), "4a.preview is dead: it was cancelled")
        self.refuses("B4", execute("6g", "4a.preview", "4b", "6f"), "4a.preview is dead: the program was restarted")
        self.refuses("B4", execute("6g", "4a.preview", "4b", "6a", "6b", "6c"), "4a.preview is dead: a later operation.preview ended it")
        self.refuses("B1", refused_first, "B1 step 5: preview: 4.preview is dead: its use was refused")
        # A press inside the settle interval leaves a live preview as it was (rust/c600-command/tests/settle.rs).
        settling = {"outcome": "refused", "code": "KN5:busy.preview_settling"}
        self.assertEqual(broken("B1", lambda script: put(script, "4", "4b", "5", expect=settling | {
            "state": "d0", "moves": ["draft", None]})), [])

        def cancelled_and_pressed(script):
            put(script, "4b", "4c", "6g", arguments={"preview": {"from": "4a.preview"}}, expect=settling | {
                "state": "s3", "moves": ["converted", None]})
            step(script, "6g")["arguments"]["preview"] = {"from": "4a.preview"}
        self.refuses("B4", cancelled_and_pressed, "4a.preview is dead: it was cancelled")
        self.refuses("B1", used_twice, "B1 step 5b: preview: 4.preview is dead: the state changed")
        # B5 has the refused use of a dead filter preview, which is right; a successful one is an error.
        self.refuses("B5", outcome("4b", "done"), "2b.preview is dead: the state changed")
        self.refuses("B6", lambda script: step(script, "5").pop("in"), "4.preview belongs to the session 'practice'")

        def cancelled_whole(script):
            step(script, "4a")["gives"]["preview"] = "PreviewId"
            cancel = {**copy.deepcopy(step(script, "4a")), "id": "4a2", "command": "operation.preview.cancel",
                      "arguments": {"preview": {"from": "4a.preview"}}}
            del cancel["gives"]
            script["steps"].insert(script["steps"].index(step(script, "4b")), cancel)
        self.refuses("B8", cancelled_whole, "B8 step 4b: post: 4a.post is dead: it was cancelled")

    def test_the_answer_to_a_confirmation_decides_the_outcome(self):
        def answer(name, value):
            return lambda script: step(script, name).update(answer=value)
        for script, name in (("B10", "5"), ("B4", "5"), ("B3", "2b")):
            self.refuses(script, answer(name, "cancel"), "a completed step was not cancelled")
        for script, name in (("B10", "4b"), ("B3", "2a")):
            self.refuses(script, answer(name, "confirm"), "a cancelled step was answered with cancel")
            self.refuses(script, answer(name, None), "a cancelled step was answered with cancel")
        self.refuses("B10", answer("5", "yes"), "an answer is confirm or cancel")

        # No script loses a step whose confirmation the benchmark fixes.
        def another(script):
            step(script, "1").update(command="session.reset", arguments={"session": {"program": "session"}})
        self.refuses("B6", another, "B6 step 1: the text's step with session.practice is missing")

        def renumbered(script):
            step(script, "2b").pop("answer")
            step(script, "2b")["id"] = "2c"
        self.refuses("B3", renumbered, "B3 step 2b: the text's step with orbit.switch is missing")

    def test_a_switch_asks_only_while_it_would_unset_a_role(self):
        # K2F-03 and K2F-11: the product compares the roles of the working orbit with those that the other orbit kept (UnsetBy).
        due, none = "a confirmation is due, and the step has no answer to it", "no confirmation is due, and the step answers one"

        def unnamed(script):
            script["steps"].remove(step(script, "1b"))
        self.refuses("B3", unnamed, f"B3 step 2a: {none}")

        def switched(*orbits, after="3b", last=None):
            """The script with switches to `orbits` after a step; the last one answers `last`, the others confirm if they are asked."""
            def change(script):
                script["operands"]["other"] = {"type": "OrbitId", "given_by": "brief", "value": 6}
                for n, (orbit, answer) in enumerate(orbits):
                    put(script, after if not n else f"3b{n}", f"3b{n + 1}", "2b", expect={"moves": [f"orbit {n}", None]}, answer=answer,
                        arguments={"orbit": {"operand": orbit}})
            return change
        # The same orbit again: nothing to lose, whatever its roles are.
        self.assertFalse([error for error in broken("B3", switched(("orbit", None))) if "confirmation" in error])
        self.refuses("B3", switched(("orbit", "confirm")), f"B3 step 3b1: {none}")
        # Another orbit with no roles: the two buffers would be unset. The way back keeps them, and has none to lose.
        self.refuses("B3", switched(("other", None)), f"B3 step 3b1: {due}")
        self.assertFalse([error for error in broken("B3", switched(("other", "confirm"), ("orbit", None))) if "confirmation" in error])
        self.refuses("B3", switched(("other", "confirm"), ("orbit", "confirm")), f"B3 step 3b2: {none}")
        self.refuses("B3", lambda script: step(script, "2b").update({"in": "nowhere"}), "B3 step 2b: unknown session 'nowhere'")
        # The rail asks; the typed forms of the row do not (OrbitRail.cs).
        self.refuses("B3", lambda script: step(script, "2b").update(on="the palette"), f"B3 step 2b: {none}")
        # Whether the first switch is one to another orbit is a precondition of the start, which the player checks.
        self.assertEqual(BY_ID["B3"]["start"]["sessions"]["solve"]["orbit_not"], BY_ID["B3"]["operands"]["orbit"]["value"])
        self.assertTrue(any("working orbit is not orbit 33" in line for line in step(BY_ID["B3"], "0")["expect"]["check"]))
        self.refuses("B3", lambda script: script["start"]["sessions"]["solve"].pop("orbit_not"),
                     "B3 step 2a: the start does not say that its working orbit is another one")

    def test_a_practice_copy_is_there_from_its_opening_on(self):
        # K2F-01: the opening asks, it is an entry of its own, and all that the copy holds right after it is prepared.
        self.assertEqual(step(BY_ID["B6"], "1")["answer"], "confirm")
        self.refuses("B6", lambda script: step(script, "1").pop("answer"), "B6 step 1: a confirmation is due")

        self.refuses("B6", lambda script: put(script, "1", "1a", "1", command="session.undo", mark="ok", needs=None, answer=None,
                                              arguments={"hint": {"program": "hint"}}, expect={"moves": ["turn 2", "prepared"]}),
                     "B6 step 1a: it takes back a prepared action (G3)")
        self.assertEqual(BY_ID["B6"]["start"]["sessions"]["practice"]["moves"][0], "opening")
        # Nothing happens in the copy before that step, and no other step opens one.
        self.refuses("B6", lambda script: script["steps"].insert(1, script["steps"].pop(2) | {"id": "0b"}),
                     "B6 step 0b: the session 'practice' is not open")
        self.refuses("B6", lambda script: script["start"]["sessions"]["practice"].update(opened_by="2a"),
                     "B6 step 1: session.practice opens a session whose start names this step")

    def test_the_way_back_from_practice_is_a_confirmed_action(self):
        # K2F-10: the same row goes back, bound to the solve that it suspended and to the copy's fixture (`leave` in lifecycle.rs).
        back = step(BY_ID["B6"], "6")
        self.assertEqual((back["command"], back["answer"], back.get("in", "solve")), ("session.practice", "confirm", "solve"))
        self.assertEqual(back["arguments"], {"fixture": {"program": "practice fixture"}, "session": {"program": "suspended solve"}})
        self.refuses("B6", lambda script: step(script, "6").pop("answer"), "B6 step 6: a confirmation is due")
        self.refuses("B6", lambda script: script["steps"].remove(step(script, "6")), "B6 step 6: the text's step with session.practice is missing")
        self.refuses("B6", lambda script: step(script, "6").update(arguments=step(script, "1")["arguments"]),
                     "B6 step 6: the way back names the suspended solve and the practice fixture")
        self.refuses("B6", lambda script: step(script, "1").update(arguments=step(script, "6")["arguments"]),
                     "B6 step 1: an opening names the present state and a new practice session")
        self.refuses("B6", lambda script: step(script, "6").update({"in": "practice"}), "B6 step 6: the way back leads to 'solve'")
        # Both histories of the solve are as they were, the solve rests while the copy is open, and the copy after it.
        for changed in ({"moves": ["own word", None]}, {"moves": ["turn 2", "prepared"]}, {"layout": ["panel", None]}, {"state": "o1"}):
            self.refuses("B6", lambda script, changed=changed: step(script, "6")["expect"].update(changed), "B6 step 6: expects ")
        self.refuses("B6", lambda script: step(script, "2a").pop("in"), "B6 step 2a: the session 'solve' is suspended")
        self.refuses("B6", lambda script: put(script, "6", "7", "2a"), "B6 step 7: the session 'practice' is not open")
        # A return that the solver cancels leaves the copy open.
        self.assertEqual(broken("B6", lambda script: put(script, "5", "5b", "6", **{"in": "practice"}, answer="cancel", expect={
            "outcome": "cancelled", "state": "o1", "moves": ["own word", None]})), [])

    def test_a_rollback_is_undo_and_redo_steps(self):
        def rolled(state, moves, **to):
            return appended("18", "session.rollback", state, moves, **to)
        # All three entries of B11 are prepared, and so is the entry below B10's own import.
        self.refuses("B11", rolled("h0", ["rollback", None]), "a rollback names the entry it goes to")
        self.refuses("B11", rolled("h0", [None, "entry 1"], to=None), "it takes back a prepared action (G3)")
        self.refuses("B11", rolled("h1", ["entry 1", "entry 2"], to="entry 1"), "it takes back a prepared action (G3)")
        self.refuses("B10", rolled("[5]", ["prepared", "import"], to="prepared"), "its target is a prepared action (G3)")
        # B2 ends at the start, with its turns a and b to redo.
        self.refuses("B2", rolled("ab", ["b", None], to="c"), "there is no entry 'c'")
        self.refuses("B2", rolled("S", [None, "a"], to=None), "there is nothing to undo or redo")
        self.refuses("B2", rolled("ab", ["rollback", None], to="b"), "expects moves")
        self.refuses("B2", appended("18", "session.redo", "a", ["a", "b"], to="a"), "only a rollback names an entry")

        def there_and_back(script):
            appended("18", "session.rollback", "ab", ["b", None], to="b")(script)
            appended("19", "session.rollback", "a", ["a", "b"], to="a")(script)
            appended("20", "session.rollback", "S", [None, "a"], to=None)(script)
        self.assertEqual(broken("B2", there_and_back), [])

    def test_a_partial_undo_goes_back_into_the_entry_that_it_names(self):
        def partly(script_id, steps, entry, move, state="S", more=(), **fields):
            """The errors of a script that is cut to `steps` and then goes back into `entry`, so that `move` moves stay."""
            def change(script):
                script["operands"] |= {"kept": {"type": "Nat", "given_by": "script", "value": move},
                                       "entry": {"type": "JournalEntry", "given_by": "fixture", "value": "e1"}}
                script["steps"] = [row for row in script["steps"] if row["id"] in steps]
                script["must_fail"] = []
                arguments = {"entry": entry, "move": {"operand": "kept"}}
                appended("18", "session.undo.partial", state, ["part", None], arguments, **fields)(script)
                for name, command, *left in more:
                    appended(name, command, *left, **({"arguments": arguments} if command.endswith("partial") else {}))(script)
            return broken(script_id, change)
        turn, one, two = {"from": "1.entry"}, ("0", "1"), ("0", "1", "4", "5")
        undone = ("19", "session.undo", "a", ["a", "part"])
        again = ("20", "session.undo.partial", "S", ["part 2", None])
        self.assertEqual(partly("B2", one, turn, 0), [])
        self.assertEqual(partly("B2", one, turn, 0, more=(undone, again)), [])
        prepared = [row["id"] for row in BY_ID["B3"]["steps"] if row["id"] < "8"]

        def replaced(script):
            """Another turn takes the place of the undone one, with its label."""
            script["operands"]["kept"] = {"type": "Nat", "given_by": "script", "value": 0}
            put(script, "17", "17a", "5", expect=step(script, "17")["expect"] | {"state": "b", "moves": ["a", None]})
            appended("18", "session.undo.partial", "S", ["part", None], {"entry": turn, "move": {"operand": "kept"}})(script)
        for found, words in (
                (partly("B2", two, turn, 0), "the head 'b' is not the entry 'a'"),
                (partly("B2", two, turn, 0, to="b"), "only a rollback names an entry"),
                (partly("B2", one, turn, 1), "whether the entry has more than 1 moves is unknown"),
                (partly("B2", one, turn, 999_999_999), "whether the entry has more than 999999999 moves is unknown"),
                (partly("B2", one, turn, 0, state="a part"), "it goes back to 'S'"),
                (partly("B2", one, turn, 0, more=(again,)), "the head 'part' is not the entry 'a'"),
                (broken("B2", replaced), "the head 'a' is not the entry 'a' of that turn"),
                (partly("B3", prepared, {"operand": "entry"}, 0, state="prepared"), "a partial undo of an unknown entry"),
                (partly("B11", ("0",), {"operand": "entry"}, 0, state="h2"), "a partial undo of an unknown entry")):
            self.assertTrue(any(words in error for error in found), (words, found))

    def test_a_typed_operand_has_a_value_of_its_type(self):
        def operand(name, argument, ty, value):
            def change(script):
                script["operands"]["odd"] = {"type": ty, "given_by": "script", "value": value}
                step(script, name)["arguments"][argument] = {"operand": "odd"}
            return change
        self.refuses("B1", operand("3", "phase", "PhaseId", "Middle"), "'Middle' is not a PhaseId")
        self.refuses("B2", operand("8a", "on", "Bool", "false"), "'false' is not a Bool")
        self.refuses("B2", operand("8a", "on", "Bool", 0), "0 is not a Bool")
        self.refuses("B1", operand("7b", "view", "ViewId", "third"), "'third' is not a ViewId")
        self.refuses("B4", operand("3", "target", "draft | source", "file"), "'file' is not a draft | source")
        self.assertEqual(broken("B1", operand("3", "phase", "PhaseId", "Core")), [])
        # The type of a vocabulary is the whole of it, and one of its words is no type.
        for script, name, argument, ty, word in (("B4", "3", "target", "draft | source", "draft"),
                                                 ("B9", "3a", "level", "labels|poses", "poses"), ("B3", "3a", "role", "A|B", "A")):
            self.assertEqual(broken(script, operand(name, argument, ty, word)), [], ty)
            self.refuses(script, operand(name, argument, word, word), f"odd is a {word}, not a {ty}")
            self.refuses(script, operand(name, argument, word, "bogus"), f"odd is a {word}, not a {ty}")
            self.refuses(script, operand(name, argument, ty, "bogus"), f"'bogus' is not a {ty}")
        # The pinned menu has the items 0 to 59, and item 0 is the identity, which the program refuses as a turn.
        for script, name, ty in (("B7", "J1.letter", "PinnedMenuLetter"), ("B1", "T1.rotation", "ExactRotationRef")):
            for value, right in ((60, False), (59, True), (1, True), (0, False), (-1, False), (True, False)):
                errors = broken(script, lambda copied, value=value: copied["operands"][name].update(value=value))
                self.assertEqual(any(f"{value!r} is not a {ty}" in error for error in errors), not right, (name, value, errors))

    def test_a_history_entry_is_named_by_its_order(self):
        # K2F-02: the journal names an entry e<order>; a digest names a state, which several entries can share.
        for value, right in (("e1", True), ("e0", True), ("e12", True), ("e01", False), ("e", False), ("1", False), (1, False),
                             ("e18446744073709551615", True), ("e18446744073709551616", False), ("e99999999999999999999", False),
                             ("e1" + "0" * 20, False), ("e1" + "0" * 5000, False), ("entry 1", False), ("e1 ", False), ("88cc6e660964145096c29d46575f6ab5e78ac5d6ab3f7e5f4e14ad45fde3f9c6", False)):
            errors = broken("B11", lambda script, value=value: script["operands"]["earlier"].update(value=value))
            self.assertEqual(any(f"{value!r} is not a JournalEntry" in error for error in errors), not right, value)

    def test_a_setup_row_is_its_node_orbit_and_setup(self):
        # K2F-05: the operand has one closed form, and it is the live list's row only if all three agree.
        row = {"node": 2, "orbit": 33, "setup": [32]}

        def text_of(**fields):
            return check.canonical(row | fields)
        self.assertEqual(text_of(), '{"node":2,"orbit":33,"setup":[32]}')
        for value, right in ((text_of(), True), (text_of(node=2397), True), (text_of(node=2398), False), (text_of(node=-1), False),
                             (text_of(node=True), False), (text_of(orbit=35), False), (text_of(orbit="33"), False),
                             (text_of(setup=[1200]), True), (text_of(setup=[1201]), False), (text_of(setup=[0]), False),
                             (text_of(setup=[1, 2, 3, 4, 5, 6]), False), (text_of(setup="32"), False), (text_of(setup=[]), True),
                             (text_of(sign=1), False), ('{"node":2,"orbit":33}', False), (json.dumps(row), False), (row, False),
                             ("the second row", False), ("[2,33]", False), ("", False)):
            errors = broken("B3", lambda script, value=value: script["operands"]["K"].update(value=value))
            self.assertEqual(any("is not a SetupRow" in error for error in errors), not right, value)
        live = [{"node": 1, "orbit": 33, "setup": [8]}, row, {"node": 5, "orbit": 33, "setup": [32, 4]}]
        self.assertEqual(check.live_row(text_of(), live), row)
        for wrong in (text_of(node=5), text_of(orbit=32), text_of(setup=[-32]), text_of(setup=[32, 4]), text_of(sign=1)):
            with self.assertRaises(ValueError):
                check.live_row(wrong, live)
        for stale in ([], live[:1], [*live, row], [row | {"sign": 1}], [text_of()]):
            with self.assertRaises(ValueError):
                check.live_row(text_of(), stale)

    def test_exploration_pauses_the_commits(self):
        def still_on(script):
            script["operands"]["on"] = {"type": "Bool", "given_by": "script", "value": True}
            step(script, "8a")["arguments"]["on"] = {"operand": "on"}
        self.refuses("B2", lambda script: step(script, "8a")["arguments"].update(on={"value": True}),
                     "B2 step 9: commits are paused while exploration is on")
        self.refuses("B2", lambda script: step(script, "7")["expect"].update(outcome="done", state="aba", moves=["c", None]),
                     "B2 step 7: commits are paused while exploration is on")
        # The layout rows still run and a restart clears the state, so of the steps 9, 10, 13, 14 and 15 only 9 is wrong.
        self.assertEqual([error.split(":")[0] for error in broken("B2", still_on) if "paused" in error], ["B2 step 9"])

    def test_an_operand_is_one_named_object_of_its_task(self):
        def twin(script):
            script["operands"]["X"]["value"] = 43
            script["operands"] |= {"x": {"type": "PieceId", "given_by": "brief", "value": 42},
                                   "x.home": {"type": "PositionId", "given_by": "brief", "value": 7}}
            step(script, "3d")["arguments"] = {"piece": {"operand": "x"}, "destination": {"operand": "x.home"}}

        def places(script):
            for name in "AB":
                script["operands"][name].update(value=5)
        self.refuses("B3", twin, "B3 x: M3 names no 'x'")
        self.refuses("B3", twin, "B3 x.home: M3 names no 'x'")
        self.refuses("B3", twin, "B3: two operands are named 'x'")
        self.refuses("B3", places, "B3: A and B are one PositionId")
        self.refuses("B3", argument("3b", position={"operand": "A"}), "B3 step 3b: position: A is not the place of the role 'B'")
        self.refuses("B3", lambda script: script["operands"].pop("Z"), "B3: no operand stands for 'Z', which M3 names")

    def test_a_row_is_picked_from_a_live_list(self):
        def typed(script, name, ty, value, owner="script"):
            script["operands"][name] = {"type": ty, "given_by": owner, "value": value} | ({} if value else {"until": "P10"})

        def invented(owner):
            def change(script):
                step(script, "2b")["expect"]["outcome"] = "refused"
                del step(script, "2b")["gives"]
                typed(script, "row", "RepairRow", "invented", owner)
                for name in ("3a", "3b"):
                    step(script, name)["arguments"]["row"] = {"operand": "row"}
            return change

        def chosen(script):
            typed(script, "row", "RepairRow", None)
            for name in ("3a", "3b"):
                step(script, name)["arguments"]["row"]["pick"] = "row"

        def setup(script):
            step(script, "5c")["arguments"]["row"] = {"operand": "K"}
        for owner in ("script", "fixture"):
            self.refuses("B8", invented(owner), "B8 step 3a: row: a RepairRow comes only from a step that returns it")
            self.refuses("B8", invented(owner), "B8 step 3b: row: a RepairRow comes only from a step that returns it")
        self.refuses("B3", setup, "B3 step 5c: row: a SetupRow comes only from a step that returns it")
        self.assertEqual(broken("B8", chosen), [])
        self.assertEqual(broken("B8", lambda script: put(script, "2b", "2c", "3a", expect={"outcome": "refused"})), [])
        # A list is of one state, one cap and one set of roles.
        after = {"state": "j2-repaired", "moves": ["repair", None]}
        self.refuses("B8", lambda script: put(script, "5b", "5c", "3a", expect=after), "2b.rows is dead: the state changed")
        self.refuses("B8", lambda script: put(script, "2b", "2c", "2a"), "2b.rows is dead: a later jumble.cap.name ended it")
        self.refuses("B3", lambda script: put(script, "4", "4b", "3b", expect={"moves": ["buffer B again", None]}),
                     "4.rows is dead: a later buffer.assign ended it")

    def test_a_result_is_never_made_up(self):
        def made_up(name, argument, ty, owner="fixture"):
            def change(script):
                script["operands"]["unmade"] = {"type": ty, "given_by": owner, "value": "unmade"}
                step(script, name)["arguments"][argument] = {"operand": "unmade"}
            return change

        def without_a_preview(script):
            step(script, "4")["expect"]["outcome"] = "refused"
            del step(script, "4")["gives"]
            made_up("5", "preview", "PreviewId")(script)
        self.refuses("B1", without_a_preview, "B1 step 5: preview: a PreviewId comes only from a step that returns it")
        for script, name, argument, ty in (("B5", "5c", "preview", "FilterPreviewRef"), ("B1", "4", "draft", "ResolvedDraftRef"),
                                           ("B4", "5", "word", "WordRef"), ("B4", "6d", "macro", "MacroRevisionRef"),
                                           ("B2", "6a", "source", "JournalEntry"), ("B10", "5", "checked", "CheckedFileRef")):
            for owner in ("script", "fixture"):
                self.refuses(script, made_up(name, argument, ty, owner), f"{argument}: a {ty} comes only from a step that returns it")
        self.refuses("B9", made_up("4a", "run", "Text", "script"), "unmade is a Text, not a ResearchRun")
        # The program that a draft comes from was typed before.
        self.refuses("B6", lambda script: script["steps"].remove(step(script, "2b")), "no typed text exports the command 'tryword'")

    def test_a_disagreement_excuses_only_the_field_that_it_names(self):
        def unanswered(name, **disagrees):
            def change(script):
                step(script, name).pop("answer", None)
                step(script, name).update(disagrees=disagrees or step(script, name).get("disagrees"))
            return change
        key = {"key": "This row has a different key."}
        for script, name in (("B10", "5"), ("B3", "2b"), ("B4", "5"), ("B6", "1")):
            for change in (unanswered(name, **key), unanswered(name, answer="It asks for none.")):
                self.refuses(script, change, f"{script} step {name}: a confirmation is due, and the step has no answer to it")
        self.refuses("B3", unanswered("2b"), "a confirmation is due, and the step has no answer to it")
        self.refuses("B3", lambda script: step(script, "2b").pop("disagrees"), "the table's confirm gate and the text differ")
        self.refuses("B2", appended("18", "session.practice", "S", ["practice", None], {
            "fixture": {"program": "present state"}, "session": {"program": "practice session"}},
            disagrees={"answer": "It asks for none."}), "a confirmation is due, and the step has no answer to it")
        self.refuses("B6", lambda script: step(script, "1").update(undo="none"), "a step states an undo class")
        self.refuses("B6", lambda script: step(script, "3a").update(disagrees={"undo": "x"}), "does not give Ctrl+B")
        for odd in ("The key differs.", {"mark": "x"}, {"key": ""}, {}):
            self.refuses("B6", lambda script, odd=odd: step(script, "3a").update(disagrees=odd), "a disagreement names its field")

    def test_a_conversion_to_source_returns_no_draft(self):
        def operand(script):
            script["operands"]["target"] = {"type": "draft | source", "given_by": "script", "value": "source"}
            step(script, "3")["arguments"]["target"] = {"operand": "target"}
        for change in (argument("3", target={"value": "source"}), operand):
            self.refuses("B4", change, "recording.convert returns no 'draft' of type ResolvedDraftRef")
            self.refuses("B4", change, "recording.convert returns no 'word' of type WordRef")

    def test_only_a_step_that_waits_for_p4_returns_poses(self):
        def poses(**fields):
            def change(script):
                step(script, "4").update(fields)
                step(script, "4")["gives"].update(post="Digest<poses>", orbits="OrbitIds")
            return change
        self.refuses("B1", poses(), "operation.preview returns no 'post' of type Digest<poses>")
        self.refuses("B1", poses(awaits="P4 brings them."), "only a preview with Jumble on awaits P4")
        # The present engine refuses the row while Jumble is on, so B8's step has to say what it waits for.
        self.refuses("B8", lambda script: step(script, "4a").update(gives={"preview": "PreviewId"}),
                     "operation.preview returns no 'preview' of type PreviewId")

        def ordinary(script):
            put(script, "1", "1b", "4a", arguments={"draft": {"operand": "d"}}, gives={"preview": "PreviewId"})
            del step(script, "1b")["awaits"]
        self.refuses("B8", ordinary, "B8 step 1b: operation.preview returns no 'preview' of type PreviewId")

        def looked(script):
            for after in ("1", "2", "4a", "4b"):  # Jumble is on up to step 4b
                step(script, after)["arguments"].pop("revision", None)
                put(script, after, f"{after}x", after, command="operation.preview", arguments={}, gives={"preview": "PreviewId"})
        found = [error.split(":")[0] for error in broken("B7", looked) if "returns no 'preview'" in error]
        self.assertEqual(found, ["B7 step 1x", "B7 step 2x", "B7 step 4ax"])
        self.refuses("B8", lambda script: step(script, "4a").pop("awaits"), "operation.preview returns no 'post' of type Digest<poses>")
        self.refuses("B8", lambda script: step(script, "4a").update(needs="P1"), "only a preview with Jumble on awaits P4")
        self.refuses("B8", lambda script: script["start"]["sessions"]["solve"].pop("jumble"), "only a preview with Jumble on awaits P4")
        self.refuses("B8", lambda script: step(script, "3b").update(awaits="x"), "only a preview with Jumble on awaits P4")

    def test_a_predicate_that_is_made_again_ends_the_old_one(self):
        def rerun(script):
            put(script, "2b", "2c", "2a", expect={"moves": ["layer again", None]})
            put(script, "2c", "2d", "5c", arguments={"preview": {"from": "2b.preview"}}, expect={
                "state": "q0", "moves": ["applied early", None]})
        self.refuses("B5", rerun, "B5 step 2d: preview: 2b.preview is dead: a later structure.layer ended it")
        self.refuses("B5", rerun, "B5 step 3: predicate: 2a.filter is dead: a later structure.layer ended it")

        def undone(script):
            put(script, "2b", "2c", "2b", command="session.undo", arguments={"hint": {"program": "hint"}}, gives={}, needs=None,
                mark="ok", expect={"moves": ["prepared", "layer"]})
        self.refuses("B5", undone, "2a.filter is dead: a later session.undo ended it")
        # A filter that is saved is another record, and the preview stays fresh.
        self.assertEqual(broken("B5", lambda script: put(script, "3", "3b", "5c", arguments={"preview": {"from": "2b.preview"}}, expect={
            "state": "q0", "moves": ["applied early", None]})), [])
        # A commit ends the preview and not the predicate, so a new preview of it is right.
        self.assertEqual(broken("B5", lambda script: put(script, "4a", "4a2", "2b", expect={"state": "q1", "moves": ["T", None]})), [])

    def test_a_note_cites_the_test_that_shows_it(self):
        # filter_apply.rs runs structure.layer a second time: B5 cites it for that and for nothing else.
        rust = (ROOT / "rust" / "c600-command" / "tests" / "filter_apply.rs").read_text(encoding="utf-8")
        self.assertGreaterEqual(rust.count("structure.layer"), 2)
        citing = [row["command"] for row in BY_ID["B5"]["steps"] if "filter_apply.rs" in row.get("note", "")]
        self.assertEqual(citing, ["structure.layer"])

    def test_k2_14_m10_fixed_neutral_log_names_and_distinct_checks(self):
        self.assertEqual({BY_ID["B10"]["operands"][n]["value"] for n in ("good", "damaged")},
                         {"files/log-1.c600log", "files/log-2.c600log"})

        def collapsed(script):
            del script["operands"]["damaged"]
            for s in script["steps"]:
                if s.get("arguments", {}).get("file") == {"operand": "damaged"}:
                    s["arguments"]["file"] = {"operand": "good"}
        self.refuses("B10", collapsed, "two distinct log operands")

        def same_check(script):
            step(script, "2c")["arguments"]["file"] = {"operand": "good"}
        self.refuses("B10", same_check, "file.log.check")

        for good_name, damaged_name in (("ValidLog.c600log", "DamagedLog.c600log"),
                                        ("log_a.c600log", "log_b.c600log"),
                                        ("files/log-1.c600log", "files/log-1.c600log"),
                                        # The program refuses a name without its folder.
                                        ("log-1.c600log", "log-2.c600log"),
                                        (None, None)):
            def renamed(script, g=good_name, d=damaged_name):
                script["operands"]["good"] = {"type": "FileRef", "given_by": "fixture", "value": g} | ({"until": "P10"} if g is None else {})
                script["operands"]["damaged"] = {"type": "FileRef", "given_by": "fixture", "value": d} | ({"until": "P10"} if d is None else {})
            self.assertTrue(broken("B10", renamed), (good_name, damaged_name))

        def swapped(script):
            script["operands"]["good"]["value"], script["operands"]["damaged"]["value"] = (
                script["operands"]["damaged"]["value"], script["operands"]["good"]["value"])
        self.assertEqual(broken("B10", swapped), [])

    def test_k2_21_m9_binds_run_to_imported_files(self):
        m9 = next(task for task in TASKS["tasks"] if task["id"] == "M9")
        joined = " ".join(m9["passed"]).lower()
        self.assertIn("manifest", joined)
        self.assertIn("claim files", joined)
        self.assertIn("digest", joined)
        self.assertIn("import", joined)
        self.refuses("B9", lambda script: script["steps"].remove(step(script, "2a")), "research.archive.import")
        self.refuses("B9", lambda script: step(script, "2a")["expect"].update(outcome="refused"), "research.archive.import")

    def test_tasks(self):
        for change, words in ((lambda doc: doc["order"].reverse(), "the order is"),
                              (lambda doc: doc["tasks"][0]["limits"].pop("minutes"), "M1: limits"),
                              (lambda doc: doc["tasks"][2].update(level="master"), "M3: unknown level"),
                              (lambda doc: doc["tasks"][4].update(passed=[]), "M5: passed is missing"),
                              (lambda doc: doc["checks"][0].update(on="M12"), "names its task")):
            doc = copy.deepcopy(TASKS)
            change(doc)
            self.assertTrue(any(words in error for error in check.check_tasks(doc)), words)


class Leaks(unittest.TestCase):
    """No reference solution stands in a file that leaves the private side, and a solver sees only its own task's part."""

    def test_no_solution_operand_in_the_public_files(self):
        public = check.public_forms(SCRIPTS)
        for script in SCRIPTS:
            for name in PUBLIC_FILES:
                self.assertEqual(check.leaks(script, text(name), public), [], name)

    def test_every_solution_operand_would_be_found(self):
        # The test above says something only if a planted operand is found, in words and as JSON.
        planted = 0
        for script in SCRIPTS:
            for name, spec in script["operands"].items():
                if spec["given_by"] == "script" and spec["value"] is not None and spec["value"] not in check.PLAIN:
                    field, value = name.rsplit(".", 1)[-1], spec["value"]
                    for form in (f"{field} {value}" if isinstance(value, int) else str(value), json.dumps({field: value}, indent=1)):
                        found = check.leaks(script, form.replace("\\n", "\n").replace('\\"', '"'))
                        self.assertIn(f"{script['id']} {name}", found)
                    planted += 1
        self.assertGreaterEqual(planted, 20)

    def test_a_solution_in_numbers_is_found(self):
        def found(text, name, ty, value):
            script = {"id": "X", "operands": {name: {"type": ty, "given_by": "script", "value": value}}, "steps": []}
            return bool(check.leaks(script, text))
        cap, item, piece = ("J1.cap", "CapId", 57), ("J1.letter", "PinnedMenuLetter", 17), ("X", "PieceId", 12)
        for operand, texts in (
                (cap, ("Turn cap #57 with menu item 17.", "turn cap 57 by 72 degrees", "Cap number 57", "cap no. 57", "the cap is 57",
                       "caps: 57", "cap-57", "the 57th cap", '"cap": 57')),
                (item, ("menu item 17", "item no. 17", "letter #17", "rotation = 17", "turn cap 57 by 72 degrees", "a 72-degree turn",
                        "by 72\u00b0", "the 17th item")),
                (piece, ("piece number 12", "Piece #12", "piece id 12", "the 12th piece")),
                (("A", "PositionId", 12), ("position number 12", "place 12")),
                (("word", "WordRef", [1, 3]), ("word 1, 3", "the letters 1 and 3", "[1,3]"))):
            for words in texts:
                self.assertTrue(found(words, *operand), words)
        # Another number, or the same one beside another thing, is no hit.
        for operand, texts in ((cap, ("cap 570", "cap 157", "57 steps")), (piece, ("piece number 120", "12 pieces")),
                               (item, ("by 172 degrees", "item 170"))):
            for words in texts:
                self.assertFalse(found(words, *operand), words)

    def test_the_angles_are_the_menus(self):
        # The journal of the fixture says the angle beside the menu item; the checker computes it from the item's matrix.
        records = check.load(ROOT / "research" / "jumbling" / "fixtures" / "wj-I_a.json")["journal"]["records"]
        labels = [(re.fullmatch(r"I_a\[(\d+)\]", row["params"].get("label") or ""), row["angle_deg"]) for row in records]
        self.assertTrue(any(label for label, _ in labels))
        for label, angle in labels:
            if label:
                self.assertEqual(check.angles()[int(label[1])], round(angle), label[0])

    def test_a_brief_that_tells_the_turn_is_refused(self):
        for told, words in (("Turn cap #57 with menu item 17.", "the solver of M7 sees B7 J1.letter"),
                            ("Turn cap 57 by 72 degrees.", "the solver of M7 sees B7 J1.letter"),
                            ("Then try grip 57.", "the solver of M7 sees the number 57")):
            doc = copy.deepcopy(TASKS)
            doc["tasks"][6]["brief"] += " " + told
            errors = check.check_leaks(doc, SCRIPTS)
            self.assertTrue(any(words in error for error in errors), (told, errors))

    def test_a_changed_text_fails_until_its_digest_is_renewed(self):
        def errors(change=lambda doc: None, prompt=lambda words: words):
            doc = copy.deepcopy(TASKS)
            change(doc)
            with tempfile.TemporaryDirectory() as folder:
                for name in PUBLIC_FILES:
                    (Path(folder) / name).write_text(prompt(text(name)) if name == "solver_prompt.md" else text(name), encoding="utf-8")
                return check.check_leaks(doc, SCRIPTS, Path(folder))
        self.assertEqual(errors(), [])
        for number, told in ((6, " Turn cap fifty-seven using menu item seventeen."), (7, " Choose the row at the bottom.")):
            found = errors(lambda doc, number=number, told=told: doc["tasks"][number].update(brief=doc["tasks"][number]["brief"] + told))
            self.assertTrue(any(f"what the solver of M{number + 1} sees has changed" in error for error in found), found)
        for change in (lambda task: task["limits"].update(minutes=9), lambda task: task["named"].update(X="the piece at the top")):
            self.assertTrue(any("what the solver of M3 sees has changed" in error for error in errors(lambda doc: change(doc["tasks"][2]))))
        self.assertIn("the prompt has changed", "".join(errors(prompt=lambda words: words.replace("{brief}.", "{brief}. Think twice."))))
        self.assertIn("the reminder has changed", "".join(errors(prompt=lambda words: words.replace("Use `act` or", "Use `act` now or"))))
        # What no solver sees is not pinned.
        self.assertEqual(errors(prompt=lambda words: words + "\nA line behind the marked texts.\n"), [])

    def test_the_one_public_form_is_a_brief_of_another_task(self):
        # M7's first menu turn is at the cap that M8's brief names, so tasks.json holds that number; M7's solver does not see it.
        self.assertEqual(check.leaks(BY_ID["B7"], text("tasks.json")), ["B7 J1.cap"])
        self.assertEqual(check.leaks(BY_ID["B7"], json.dumps(check.solver_view(TASKS["tasks"][6]))), [])

    def test_a_solver_sees_brief_level_names_and_limits(self):
        for task in TASKS["tasks"]:
            seen = check.solver_view(task)
            self.assertLessEqual(set(seen), {"level", "brief", "named", "limits"})
            flat = json.dumps(seen)
            for line in [*task["passed"], *task["may_use"]]:
                self.assertFalse(len(line) > 12 and line in flat, line)
            for command in [*TABLE.rows, *TABLE.drafts]:
                self.assertNotIn(command, flat + text("solver_prompt.md"))

    def test_packet_and_prompt_name_no_target_of_a_task(self):
        for name in ("packet.md", "solver_prompt.md"):
            for form in check.public_forms(SCRIPTS):
                self.assertIsNone(re.search(form, text(name)), (name, form))
            self.assertIsNone(re.search(r"(?i)\borbit (O?\d|with)|\bcap \d|\bR\d\d\b|\bcell \d|\bword\[|\bletter \d", text(name)), name)
            for task in TASKS["tasks"]:
                self.assertNotIn(task["brief"], text(name))

    def test_a_brief_names_every_boundary_of_its_sessions(self):
        # K2F-12: {n} counts the start state's entries only; a copy that the program opens later has more of them.
        said = "In the practice copy, every move history entry that is there right after it opens stays."
        opened = {script["task"] for script in SCRIPTS for start in script["start"]["sessions"].values()
                  if start["moves"] and "opened_by" in start}
        self.assertEqual(opened, {"M6"})
        for task in TASKS["tasks"]:
            self.assertEqual(said in task["brief"], task["id"] in opened, task["id"])
        # Every other session with prepared entries is the one that {n} counts.
        for script in SCRIPTS:
            others = [start for start in list(script["start"]["sessions"].values())[1:] if start["moves"]]
            self.assertEqual(bool(others), script["task"] in opened, script["id"])

    def test_the_prompt_is_one_marked_text_with_three_gaps(self):
        prompt = check.marked(text("solver_prompt.md"), "prompt")
        self.assertEqual(re.findall(r"\{[^}]*\}", prompt), ["{brief}", "{cards of your level}", "{n}"])
        self.assertTrue(prompt.startswith("You are using a desktop program for a twisty puzzle. Your goal: {brief}."))
        self.assertTrue(prompt.endswith("use `finish` and state what you see."))
        self.assertEqual(check.marked(text("solver_prompt.md"), "reminder"), "Use `act` or `finish`.")

    def test_the_longest_times_are_the_sum_of_the_limits(self):
        one, two = (sum(task["limits"]["minutes"] for task in check.of_run(TASKS, run)["tasks"]) for run in check.LONG_RUNS)
        self.assertEqual((one, 2 * two), (5 * 60 + 20, 16 * 60 + 6))
        self.assertIn("| 5 h 20 min | 5 h 20 min | 16 h 6 min |", text("packet.md"))


HOME_LEDGER = spend.LEDGER
NUMBERS = itertools.count(1)


def usage(new=0, written=0, read=0, output=0, hour=0):
    """A returned usage: `written` tokens to the five-minute cache and `hour` tokens to the one-hour cache."""
    return {"input_tokens": new, "cache_creation_input_tokens": written + hour, "cache_read_input_tokens": read,
            "output_tokens": output, "cache_creation": {"ephemeral_5m_input_tokens": written, "ephemeral_1h_input_tokens": hour}}


def body(prompt=10_000, output=16_000, unit="run1/M3/1", **fields):
    """A request whose prompt is bound to exactly `prompt` tokens when it is its unit's first one."""
    made = {"model": spend.MODEL, "max_tokens": output, "inference_geo": "global", "service_tier": "standard_only",
            "metadata": {"user_id": unit}, "messages": [{"role": "user", "content": ""}]} | fields
    made["messages"][0]["content"] = "x" * (prompt - spend.HIDDEN - len(json.dumps(made, separators=(",", ":"))))
    return made


class Api:
    """A fake transport. It sends nothing: it keeps the bytes it was given and answers with `counts`."""

    def __init__(self, counts=None, model=spend.MODEL, tag=None, name=None, stop_reason="end_turn"):
        self.counts, self.model, self.tag, self.name, self.stop_reason, self.sent = (
            counts or usage(), model, tag, name, stop_reason, [])

    def __call__(self, payload):
        self.sent.append(payload)
        reply = {"id": self.name or f"msg_{next(NUMBERS)}", "type": "message", "model": self.model,
                 "stop_reason": self.stop_reason, "usage": self.counts}
        return self.tag or hashlib.sha256(payload).hexdigest(), reply


def lost(payload):
    """A transport whose reply never comes."""
    raise spend.NoReply("no reply")


def summed(booked):
    """What most tests compare of a booking, in dollars."""
    return {"usd": booked["nano"] / spend.USD, "stop": booked["stop"], "scope": booked["scope"]}


def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


def png(width=1280, height=720, layout=(8, 2, 0, 0, 0), more=(), end=b""):
    """A PNG as raw bytes. `more` are chunks between its pixels and its end, and `end` follows it."""
    pixels = zlib.compress(b"\0" * ((3 * width + 1) * height if width * height < 10**7 else 1))
    chunks = [(b"IHDR", struct.pack(">II", width, height) + bytes(layout)), (b"IDAT", pixels), *more, (b"IEND", b"")]
    return b"\x89PNG\r\n\x1a\n" + b"".join(chunk(*one) for one in chunks) + end


def image(raw, **source):
    return {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": base64.b64encode(raw).decode()} | source}


class Spending(unittest.TestCase):
    def setUp(self):
        self.addCleanup(setattr, spend, "LEDGER", spend.LEDGER)
        self.fresh()

    def fresh(self):
        """A new ledger in a new temporary folder."""
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name).resolve()
        self.path, self.head = self.folder / "ledger.jsonl", self.folder / "head.json"
        spend.LEDGER = self.path
        self.ledger = spend.Ledger()
        self.ledger.create()

    def fill(self, units=19):
        """Settles `units` requests of exactly USD 5 each: the first sixteen take the second run's share whole, the rest the other."""
        for n in range(units):
            unit = f"{'run2' if n < 16 else 'fill'}/M3/{n + 1}"
            spend.send(unit, body(585_000, unit=unit), Api(usage(hour=585_000, output=16_000)))

    def lose(self, unit, request, **more):
        """A request without an answer: it stays reserved."""
        with self.assertRaises(spend.NoReply):
            spend.send(unit, request, lost, **more)

    def refuses(self, words, unit, request, **more):
        """The request is refused, and the transport is never called."""
        api = Api()
        with self.assertRaisesRegex(spend.Refused, words):
            spend.send(unit, request, api, **more)
        self.assertEqual(api.sent, [])

    def child(self, code):
        """A process of its own that works on this test's ledger."""
        head = f"import os, sys, time\nsys.path[:0] = [{str(FOLDER)!r}, {str(ROOT / 'tests')!r}]\nimport spend\n" \
               f"from pathlib import Path\nfrom test_k2_reference import body, lost\nspend.LEDGER = Path({str(self.path)!r})\n"
        return subprocess.Popen([sys.executable, "-B", "-c", head + code], stdout=subprocess.PIPE, text=True)

    def test_the_planned_cases(self):
        cases = {name: (spend.planned("M3", times, cached), spend.planned("M6", times, cached))
                 for name, times, cached in spend.CASES}
        self.assertEqual({name: tuple(f"{value:.2f}" for value in (*pair, sum(pair))) for name, pair in cases.items()},
                         {"expected": ("3.57", "2.56", "6.13"), "twice the tokens": ("6.89", "4.86", "11.75"),
                          "three times": ("10.20", "7.16", "17.36"), "the cache never hits": ("22.18", "11.16", "33.34")})
        self.assertEqual([f"{7 * sum(cases[name]):.1f}" for name in ("expected", "twice the tokens", "three times")],
                         ["42.9", "82.2", "121.5"])
        self.assertEqual(spend.estimate(100, 1, 10, 5), {"write": 110, "read": 0, "output": 5, "usd": 0.00065})

    def test_the_formula_counts_the_growing_prompts(self):
        # Each prompt is the one before with its reply and the next observation, and the cache holds the one before.
        for prefix, observation, reply in ((100, 10, 5), (12_000, 1_000, 1_500)):
            for decisions in (1, 2, 40):
                prompt = written = read = held = 0
                for number in range(decisions):
                    prompt = prefix + observation if not number else prompt + reply + observation
                    written, read, held = written + prompt - held, read + held, prompt
                for cached, counts in ((True, (written, read)), (False, (written + read, 0))):
                    found = spend.estimate(prefix, decisions, observation, reply, cached)
                    self.assertEqual((found["write"], found["read"]), counts, (prefix, decisions, cached))

    def test_a_name_that_only_looks_like_a_formal_run_draws_on_no_share(self):
        """Its rows would look like that run's, and the money would come out of another one's."""
        for run in ("run", "run3", "run-1", "run01", "run1c"):
            with self.subTest(run):
                self.refuses("no name of a run", f"{run}/M3/1", body(100, unit=f"{run}/M3/1"))
        self.assertEqual([spend.run_of(name) for name in ("run1", "run1b/ES/1", "run2/M3/1", "trial/M3/1")], ["run1", "run1b", "run2", "trial"])
        self.assertNotIn("run1b", spend.RUN_CAPS)  # the later part of run 1 draws on run 1's share and has none of its own

    def test_the_caps_are_the_texts(self):
        self.assertEqual((spend.CAP, spend.UNIT_CAPS, spend.OUTPUT_LIMIT),
                         (100 * spend.USD, {"M3": 8 * spend.USD, "M6": 4 * spend.USD, "ES": 55 * spend.USD, "EJ": 25 * spend.USD}, 16_000))
        self.assertEqual(7 * (spend.UNIT_CAPS["M3"] + spend.UNIT_CAPS["M6"]), 84 * spend.USD)
        # The benchmark names one model: "a second model would measure something else".
        self.assertEqual(list(spend.PRICES), [spend.MODEL])
        # The reservation is (prompt x 8 + output limit x 20) / 1,000,000 dollars: 8 is the one-hour cache write.
        self.assertEqual(spend.worst_case(110_000, 16_000, spend.MODEL), 1_200_000_000)

    def test_only_a_request_with_a_known_price_is_sent(self):
        self.fill()  # USD 5 are left of the total.
        ephemeral = {"type": "ephemeral", "ttl": "1d"}
        linked = [{"type": "image", "source": {"type": "url", "url": "x"}}]
        filed = [{"type": "image", "source": {"type": "file", "file_id": "f"}}]
        inside = [{"type": "tool_result", "tool_use_id": "t", "content": linked}]
        for unit, size in (("run1/M3/1", 585_000), ("run1/M6/1", 460_000)):
            for fields, words in (
                    ({"speed": "fast"}, r"body\.speed"), ({"speed": "standard"}, r"body\.speed"),
                    ({"inference_geo": "us"}, r"body\.inference_geo"), ({"inference_geo": None}, r"body\.inference_geo"),
                    ({"service_tier": "auto"}, r"body\.service_tier"), ({"container": "c"}, r"body\.container"),
                    ({"fallbacks": "default"}, r"body\.fallbacks"), ({"context_management": {}}, r"body\.context_management"),
                    ({"mcp_servers": []}, r"body\.mcp_servers"), ({"thread": {}}, r"body\.thread"),
                    ({"tools": [{"type": "web_search_20260318", "name": "web_search"}]}, r"body\.tools\[0\]\.type"),
                    ({"tools": [{"name": "act", "input_schema": {}, "allowed_callers": ["direct"]}]}, "allowed_callers"),
                    ({"tool_choice": {"type": "any"}}, r"body\.tool_choice\.type"), ({"cache_control": ephemeral}, r"cache_control\.ttl"),
                    ({"system": [{"type": "text", "text": "x", "cache_control": ephemeral}]}, r"system\[0\]\.cache_control\.ttl"),
                    ({"output_config": {"task_budget": {"total": 1}}}, "task_budget"),
                    ({"thinking": {"type": "enabled", "budget_tokens": 2_000}}, r"body\.thinking\.type"),
                    ({"messages": [{"role": "user", "content": linked}]}, r"messages\[0\]\.content\[0\]\.source\.type"),
                    ({"messages": [{"role": "user", "content": filed}]}, r"messages\[0\]\.content\[0\]\.source\.type"),
                    ({"messages": [{"role": "user", "content": inside}]}, r"content\[0\]\.content\[0\]\.source\.type"),
                    ({"max_tokens": 16_001}, "at most 16000"), ({"max_tokens": 0}, "at most 16000"),
                    ({"max_tokens": True}, r"body\.max_tokens"),
                    ({"model": "claude-opus-9"}, "no price is known"), ({"odd": {1, 2}}, "no JSON"), ({"system": "\ud800"}, "no JSON")):
                with self.subTest(unit=unit, fields=fields):
                    self.refuses(words, unit, body(5_000, unit=unit) | fields)
            for missing in ("inference_geo", "service_tier", "messages", "max_tokens", "model", "metadata"):
                self.refuses(f"no {missing}", unit, {name: value for name, value in body(5_000, unit=unit).items() if name != missing})
            self.lose(unit, body(size, unit=unit))  # exactly the USD 5 of the total, and exactly the USD 4 of a unit of M6
            self.refuses("under the cap", unit, body(3_000, 1, unit=unit))
            self.fresh()

    def test_the_drivers_request_is_sent_as_it_was_reserved(self):
        # First turn settles output so the second turn may carry a thinking block (K2-12).
        cache = {"type": "ephemeral"}
        request = {
            "model": spend.MODEL, "max_tokens": 16_000, "inference_geo": "global", "service_tier": "standard_only", "stream": True,
            "metadata": {"user_id": "run1/M3/1"}, "thinking": {"type": "adaptive"}, "output_config": {"effort": "medium"}, "cache_control": cache,
            "system": [{"type": "text", "text": "You \u00e9", "cache_control": {**cache, "ttl": "5m"}}],
            "tools": [{"name": "act", "description": "d", "input_schema": {"type": "object"}, "strict": True,
                       "eager_input_streaming": True}],
            "tool_choice": {"type": "auto", "disable_parallel_tool_use": True},
            "messages": [{"role": "user", "content": "go"},
                         {"role": "assistant", "content": [
                             {"type": "thinking", "thinking": "", "signature": "s"}, {"type": "text", "text": "a", "citations": None},
                             {"type": "tool_use", "id": "t", "name": "act", "input": {"keys": [1]}, "caller": {"type": "direct"}}]},
                         {"role": "user", "content": [
                             {"type": "tool_result", "tool_use_id": "t", "content": [{"type": "text", "text": "r"}]}]}]}
        spend.send("run1/M3/1", request | {"messages": request["messages"][:1]}, Api(usage(written=50, output=10)))
        api = Api(usage(written=100, read=50, output=10))
        reply, booked = spend.send("run1/M3/1", request, api)
        self.assertEqual((json.loads(api.sent[0]), len(api.sent), booked["stop"]), (request, 1, None))
        self.assertEqual(reply["usage"], usage(written=100, read=50, output=10))
        # The ledger holds the digest of the bytes and not the text.
        rows = [json.loads(line) for line in self.path.read_text(encoding="utf-8").splitlines()]
        self.assertEqual((rows[3]["body"], rows[4]["reply"]), (hashlib.sha256(api.sent[0]).hexdigest(), reply["id"]))
        self.assertNotIn("You", self.path.read_text(encoding="utf-8"))

    def test_no_request_can_cost_more_than_its_reservation(self):
        self.fill()
        # One more byte of prompt does not fit any more, and what was reserved is what is sent, whatever changes meanwhile.
        self.refuses("under the cap", "run1/M3/1", body(585_001))
        request = body(585_000)

        api = Api(usage(hour=585_000, output=16_000))

        def transport(payload):
            request["max_tokens"] = 16_001
            request["messages"][0]["content"] += "x"
            return api(payload)
        self.assertEqual(summed(spend.send("run1/M3/1", request, transport)[1]), {"usd": 5, "stop": None, "scope": None})
        self.assertEqual((len(api.sent[0]), json.loads(api.sent[0])["max_tokens"]), (585_000 - spend.HIDDEN, 16_000))
        self.assertEqual(self.ledger.status()["left"], 0)
        self.refuses("under the cap", "run1/M3/2", body(3_000, 1, unit="run1/M3/2"))

    def test_every_dispatch_has_its_own_reservation(self):
        self.fill()
        self.lose("run1/M3/1", body(500_000))
        self.refuses("under the cap", "run1/M3/1", body(500_000))
        self.refuses("under the cap", "run1/M3/2", body(500_000, unit="run1/M3/2"))
        # Another unit cannot reuse run1/M3/1's body because metadata.user_id must match the unit.
        self.refuses("metadata.user_id must equal the unit", "run1/M3/2", body(500_000))
        self.assertEqual(self.ledger.status()["reserved"], 4.32)

    def test_the_bound_of_the_prompt(self):
        def bound():
            return json.loads(self.path.read_text(encoding="utf-8").splitlines()[-1])["prompt_tokens"]
        self.lose("a/M3/1", body(50_000, unit="a/M3/1"))
        self.assertEqual(bound(), 50_000)
        # Every character counts with its bytes. The thinking of earlier replies may stand in a signature, so their output counts too.
        self.lose("b/M3/1", body(50_000, unit="b/M3/1") | {"system": "\u00e9" * 10})
        self.assertEqual(bound(), 50_000 + len(',"system":""') + 20)
        spend.send("b/M3/2", body(50_000, unit="b/M3/2"), Api(usage(written=40_000, output=700)))
        self.lose("b/M3/2", body(50_000, unit="b/M3/2"))
        self.assertEqual(bound(), 50_700)

    def test_a_settled_request_costs_what_its_usage_says(self):
        seen = []

        def transport(payload):
            seen.append(self.ledger.status()["reserved"])
            return Api(usage(new=1_000, written=9_000, read=90_000, output=1_000))(payload)
        self.assertEqual(spend.send("run1/M3/1", body(100_000), transport)[1],
                         {"id": "r1", "nano": 87_000_000, "known": 87_000_000, "stop": None, "scope": None})
        status = self.ledger.status()
        self.assertEqual((seen, status["settled"], status["reserved"], status["open"]), ([1.12], 0.087, 0, []))

    def test_one_hour_cache_writes_cost_more(self):
        self.assertEqual(spend.send("run1/M3/1", body(10_000), Api(usage(hour=5_000)))[1]["nano"], 40_000_000)
        # A write without its breakdown may have been a one-hour write, so it is booked as one.
        self.assertEqual(spend.send("run1/M6/1", body(10_000, unit="run1/M6/1"), Api(usage(written=5_000) | {"cache_creation": None}))[1]["nano"], 40_000_000)

    def unknown(self, counts, **odd):
        """A reply that cannot be booked: its request stays reserved, and nothing more is sent."""
        self.fresh()
        with self.assertRaisesRegex(spend.Refused, "stays reserved"):
            spend.send("run1/M3/1", body(100_000), Api(counts, **odd))
        status = self.ledger.status()
        self.assertEqual((status["open"], status["reserved"], status["settled"]), (["r1"], 1.12, 0))
        self.refuses("stopped: r1", "run1/M6/1", body(3_000, unit="run1/M6/1"))

    def test_an_unknown_usage_stays_reserved_and_stops_everything(self):
        five, hour = "ephemeral_5m_input_tokens", "ephemeral_1h_input_tokens"
        for total, parts in ((0, {five: 80_000, hour: 0}), (0, {hour: 1}), (80_000, {five: 1, hour: 0}), (10, {five: 5, hour: 4}),
                             (10, {five: 10, hour: 0, "ephemeral_1d_input_tokens": 7}), (10, {five: 10, hour: None}),
                             (10, {five: 11, hour: -1}), (10, {five: 10, hour: 0, "more": {"tokens": 7}}), (10, {}), (10, [10])):
            with self.subTest(total=total, parts=parts):
                self.unknown(usage() | {"cache_creation_input_tokens": total, "cache_creation": parts})
        once = {"type": "message", "input_tokens": 0, "output_tokens": 5, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 10}
        split = {"cache_creation": {five: 0, hour: 10}}
        for odd in ({"iterations": [once | split]}, {"iterations": [once | {"speed": "fast"}]}, {"iterations": []},
                    {"iterations": [once | {"server_tool_use": {"web_search_requests": 1}}]}, {"iterations": [{"type": "message"}]},
                    {"iterations": [once | dict.fromkeys(spend.COUNTS)]}, {"iterations": [once | {"output_tokens": 5.0}]},
                    {"iterations": [once | {"input_tokens": False}]},
                    {"output_tokens": None}, {"input_tokens": -1}, {"input_tokens": 1.5}, {"speed": "fast"}, {"inference_geo": "us"},
                    {"service_tier": "priority"}, {"server_tool_use": {"web_search_requests": 1}}, {"new_tokens": 3}, {"new": [{"n": 1}]},
                    {"output_tokens_details": {"thinking_tokens": 6}}, {"iterations": [once, once]},
                    {"iterations": [once | {"type": "compaction"}]}, {"iterations": [once | {"input_tokens": 1}]}):
            with self.subTest(odd=odd):
                self.unknown(usage(written=10, output=5) | odd)
        for counts in ({"none": 0}, "10"):
            self.unknown(counts)

    def test_what_a_usage_may_say_beside_its_counts(self):
        # The fields of the API reference: an empty count, or a second look at a count that has its price already.
        once = {"type": "message", "input_tokens": 0, "output_tokens": 5, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 10}
        more = {"service_tier": "standard", "inference_geo": "global", "speed": "standard", "output_tokens_details": {"thinking_tokens": 4},
                "server_tool_use": {"web_search_requests": 0, "web_fetch_requests": 0}, "iterations": [once]}
        nullable = {"service_tier": None, "inference_geo": None, "speed": None,
                    "output_tokens_details": None, "server_tool_use": None, "iterations": None}
        same = once | {"cache_creation": usage(written=10)["cache_creation"], "speed": "standard", "server_tool_use": None}
        for unit, fields in (("run1/M3/1", more), ("run1/M3/2", nullable), ("run1/M3/3", {"iterations": [same]})):
            self.assertIsNone(spend.send(unit, body(100_000, unit=unit), Api(usage(written=10, output=5) | fields))[1]["stop"])

    def test_a2_take_checks_settled_amount_and_whole_counts(self):
        self.lose("run1/M3/1", body(100_000))
        prev = json.loads(self.path.read_text(encoding="utf-8").splitlines()[-1])["chain"]
        good_raw, good_head = self.path.read_bytes(), self.head.read_bytes()
        bad_settles = (
            {"kind": "settle", "id": "r1", "at": 1.0, "reply": "f1", "nano": 0,
             "usage": {"input_tokens": 100, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0, "output_tokens": 10},
             "unit_stopped": None, "run_stopped": None},
            {"kind": "settle", "id": "r1", "at": 1.0, "reply": "f2", "nano": 0,
             "usage": {"input_tokens": 0, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0, "output_tokens": -500_000},
             "unit_stopped": None, "run_stopped": None},
        )
        for rec in bad_settles:
            self.path.write_bytes(good_raw)
            self.head.write_bytes(good_head)
            with open(self.path, "ab") as file:
                file.write((json.dumps(rec | {"chain": spend.chained(rec, prev)}, separators=(",", ":")) + "\n").encode("utf-8"))
            with self.assertRaisesRegex(spend.Damaged, "amount|whole|usage"):
                self.ledger.status()

    def test_a3_service_tier_standard_only_is_required(self):
        req = {k: v for k, v in body(10_000).items() if k != "service_tier"}
        self.refuses("no service_tier", "run1/M3/1", req)

    def test_a4_unknown_field_and_unknown_string_in_usage_are_refused(self):
        once = {"type": "message", "input_tokens": 0, "output_tokens": 5, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 10}
        for odd in ({"pricing_tier": "long_context_2x"}, {"new": {"n": 0, "word": "x"}},
                    {"server_tool_use": {"web_search_requests": "50"}},
                    {"iterations": [once | {"billing_tier": "priority"}]}):
            with self.subTest(odd=odd):
                self.unknown(usage(written=10, output=5) | odd)

    def test_a5_transport_no_retry_rule_is_documented(self):
        doc = " ".join((spend.send.__doc__ or "").split())
        packet = " ".join(text("packet.md").split())
        self.assertIn("cannot observe retries inside `transport`", doc)
        self.assertIn("cannot detect retries inside `transport`", packet)

    def test_a6_output_details_exceeding_total_are_refused(self):
        for odd in ({"output_tokens_details": {"thinking_tokens": 4, "text_tokens": 4}},
                    {"output_tokens_details": {"audio_tokens": 1}}):
            with self.subTest(odd=odd):
                self.unknown(usage(written=10, output=5) | odd)

    def test_a8_non_plain_string_body_keys_are_refused(self):
        class DupKey(str):
            def __hash__(self):
                return id(self)

            def __eq__(self, other):
                return self is other
        req = {DupKey("max_tokens"): 100_000, DupKey("inference_geo"): "us"} | body(10_000, 1)
        self.refuses("only plain dict, list, str, int, float, bool and None", "run1/M3/1", req)

    def test_a9_non_finite_or_negative_credit_left_is_refused(self):
        for bad in ("NaN", float("nan"), "Infinity", float("inf"), "-1", "notanumber", True):
            with self.subTest(bad=bad):
                self.fresh()
                self.refuses("finite number of zero or more", "run1/M3/1", body(10_000), credit_left=bad)

    def test_a10_iterations_cache_creation_mismatch_and_type_coercion_are_refused(self):
        five, hour = "ephemeral_5m_input_tokens", "ephemeral_1h_input_tokens"
        omit = {"input_tokens": 0, "cache_creation_input_tokens": 1_000, "cache_read_input_tokens": 0, "output_tokens": 5,
                "iterations": [{"type": "message", "input_tokens": 0, "cache_creation_input_tokens": 1_000,
                                "cache_read_input_tokens": 0, "output_tokens": 5, "cache_creation": {five: 0, hour: 0}}]}
        coerced = usage(written=1, output=5) | {
            "iterations": [{"type": "message", "input_tokens": 0, "cache_creation_input_tokens": 1,
                            "cache_read_input_tokens": 0, "output_tokens": 5, "cache_creation": {five: 1.0, hour: False}}]}
        for odd in (omit, coerced):
            self.unknown(odd)

    def test_a11_huge_usage_count_is_refused_without_overflow(self):
        self.unknown(usage(new=10**350))
        self.assertEqual(self.ledger.status()["open"], ["r1"])

    def test_k2_02_unfinished_stop_reason_stops_run_and_keeps_reservation(self):
        for bad in (None, "", "streaming"):
            with self.subTest(stop_reason=bad):
                self.unknown(usage(new=100, output=3), stop_reason=bad)

    def test_k2_03_metadata_user_id_must_match_unit(self):
        self.refuses("metadata.user_id must equal the unit", "run1/M3/1", body(10_000, unit="run1/M6/1"))
        self.refuses("no metadata.user_id", "run1/M3/1", body(10_000, metadata={}))

    def test_k2_04_nullable_standard_fields_and_null_cache_counts(self):
        null_std = usage(written=100, output=10) | {"service_tier": None, "inference_geo": None, "speed": None}
        self.assertIsNone(spend.send("run1/M3/1", body(10_000), Api(null_std))[1]["stop"])
        # Null cache count books the whole reservation ($0.40) and lets the run go on.
        null_cache = {"input_tokens": 100, "cache_creation_input_tokens": None, "cache_read_input_tokens": 0,
                      "output_tokens": 10, "cache_creation": None}
        _, booked = spend.send("run1/M3/2", body(10_000, unit="run1/M3/2"), Api(null_cache))
        self.assertEqual(booked, {"id": "r2", "nano": 400_000_000, "known": 600_000, "stop": None, "scope": None})
        status = self.ledger.status()
        self.assertEqual((status["settled"], status["confirmed"]), (0.4007, 0.0013))
        row = json.loads(self.path.read_text(encoding="utf-8").splitlines()[-1])
        self.assertTrue(row["booked_reservation"])
        self.assertIsNone(self.ledger.status()["stopped"])
        # Next request still runs cleanly.
        self.assertIsNone(spend.send("run1/M3/3", body(10_000, unit="run1/M3/3"), Api(usage(written=100, output=10)))[1]["stop"])

    def test_k2_12_thinking_blocks_own_unit_only_and_refuse_before_output(self):
        def thinking_req(unit, first="hi"):
            return {"model": spend.MODEL, "max_tokens": 1_000, "inference_geo": "global", "service_tier": "standard_only",
                    "metadata": {"user_id": unit},
                    "messages": [{"role": "user", "content": first},
                                 {"role": "assistant", "content": [{"type": "thinking", "thinking": "", "signature": "sig"}]},
                                 {"role": "user", "content": "next"}]}
        # Refused before this conversation has settled output.
        self.refuses("before this conversation has settled output", "run1/M6/1", thinking_req("run1/M6/1"))
        # Another unit settles huge output (500,000); M6 settles 1,000.
        for n in range(5):
            unit = f"fill/M3/{n + 1}"
            spend.send(unit, body(10_000, unit=unit), Api(usage(written=1_000, output=16_000)))
        begun = thinking_req("run1/M6/1")
        spend.send("run1/M6/1", begun | {"messages": begun["messages"][:1]}, Api(usage(written=100, output=1_000)))
        # Another conversation of the same unit has none of its own yet: its thinking cannot be this one's.
        self.refuses("before this conversation has settled output", "run1/M6/1", thinking_req("run1/M6/1", "anew"))
        # The bound includes only the 1,000 output of this conversation, not fill's 80,000.
        self.lose("run1/M6/1", thinking_req("run1/M6/1"))
        row = json.loads(self.path.read_text(encoding="utf-8").splitlines()[-1])
        self.assertLess(row["prompt_tokens"], 5_000)
        self.assertGreaterEqual(row["prompt_tokens"], 1_000 + spend.HIDDEN)

    def test_k2_16_tuples_and_subclasses_in_body_are_refused(self):
        class DupKey(str):
            def __hash__(self):
                return id(self)

            def __eq__(self, other):
                return self is other
        req = body(10_000, 1) | {"tools": ({DupKey("type"): "web_search_20250305", "type": "custom",
                                             "name": "act", "input_schema": {}},)}
        self.refuses("only plain dict, list, str, int, float, bool and None", "run1/M3/1", req)

    def test_k2_17_older_ledger_format_is_refused_with_reason(self):
        rec = {"kind": "open", "format": "m600-k2-spend/4"}
        chain = spend.chained(rec, "")
        self.path.write_bytes((json.dumps(rec | {"chain": chain}, separators=(",", ":")) + "\n").encode("utf-8"))
        self.head.write_bytes(json.dumps({"records": 1, "chain": chain}, separators=(",", ":")).encode("utf-8"))
        with self.assertRaisesRegex(spend.Damaged, "older ledger format 'm600-k2-spend/4'; expected 'm600-k2-spend/5'"):
            self.ledger.status()

    def test_k2_19_null_cache_overrun_books_known_charges_and_stops(self):
        self.fill(19)  # $95 settled
        spend.send("fill/M3/20", body(460_000, 16_000, unit="fill/M3/20"), Api(usage(hour=460_000, output=16_000)))  # +$4 = $99
        overrun = {"input_tokens": 30_000, "cache_creation_input_tokens": 0, "cache_read_input_tokens": None,
                   "output_tokens": 16_000, "cache_creation": {"ephemeral_5m_input_tokens": 0, "ephemeral_1h_input_tokens": 0}}
        _, booked = spend.send("run1/M3/1", body(10_000, 16_000, unit="run1/M3/1"), Api(overrun))
        self.assertEqual(summed(booked), {"usd": 0.44, "stop": "r21 used more than its reservation", "scope": "run"})
        st = self.ledger.status()
        self.assertEqual((st["settled"], st["stopped"]), (99.44, "r21 used more than its reservation"))
        row = json.loads(self.path.read_text(encoding="utf-8").splitlines()[-1])
        self.assertNotIn("booked_reservation", row)
        self.refuses("stopped: r21 used more than its reservation", "run1/M3/2", body(35_000, 16_000, unit="run1/M3/2"))
        # Known charges within cap_nano still book cap_nano, but known prompt above bound still stops everything.
        self.fresh()
        prompt_over = {"input_tokens": 20_000, "cache_creation_input_tokens": 0, "cache_read_input_tokens": None,
                       "output_tokens": 0, "cache_creation": {"ephemeral_5m_input_tokens": 0, "ephemeral_1h_input_tokens": 0}}
        _, booked2 = spend.send("run1/M3/1", body(10_000, 16_000, unit="run1/M3/1"), Api(prompt_over))
        self.assertEqual(summed(booked2), {"usd": 0.4, "stop": "r1 used more than its reservation", "scope": "run"})
        self.assertTrue(json.loads(self.path.read_text(encoding="utf-8").splitlines()[-1])["booked_reservation"])

    def test_k2_20_schema_enforcement_failed_settles_and_is_documented(self):
        strict_req = body(10_000, 16_000) | {"tools": [{"type": "custom", "name": "act", "description": "d",
                                                        "input_schema": {"type": "object"}, "strict": True}]}
        _, booked = spend.send("run1/M3/1", strict_req, Api(usage(new=2_200, output=45), stop_reason="schema_enforcement_failed"))
        self.assertEqual(summed(booked), {"usd": (2_200 * 4_000 + 45 * 20_000) / spend.USD, "stop": None, "scope": None})
        st = self.ledger.status()
        self.assertEqual((st["open"], st["stopped"]), ([], None))
        # A resend is a new request with its own reservation.
        _, resent = spend.send("run1/M3/1", strict_req, Api(usage(new=100, read=2_100, output=50)))
        self.assertIsNone(resent["stop"])
        packet = " ".join(text("packet.md").split())
        for reason in spend.STOP_REASONS:
            self.assertIn(reason, packet)
        self.assertIn("throws such a reply away", packet)
        self.assertIn("new request with its own reservation", packet)

    def test_k2_04_null_write_sum_with_parts_and_consecutive_null_reads(self):
        # Null creation aggregate with populated breakdown counts the parts.
        zero_parts = {"input_tokens": 100, "cache_creation_input_tokens": None, "cache_read_input_tokens": 0,
                      "output_tokens": 10, "cache_creation": {"ephemeral_5m_input_tokens": 0, "ephemeral_1h_input_tokens": 0}}
        _, b1 = spend.send("run1/M3/1", body(10_000), Api(zero_parts))
        self.assertEqual(summed(b1), {"usd": (100 * 4_000 + 10 * 20_000) / spend.USD, "stop": None, "scope": None})
        self.assertNotIn("booked_reservation", json.loads(self.path.read_text(encoding="utf-8").splitlines()[-1]))
        nonzero_parts = {"input_tokens": 100, "cache_creation_input_tokens": None, "cache_read_input_tokens": 500,
                         "output_tokens": 10, "cache_creation": {"ephemeral_5m_input_tokens": 200, "ephemeral_1h_input_tokens": 50}}
        _, b2 = spend.send("run1/M3/1", body(10_000), Api(nonzero_parts))
        expected = (100 * 4_000 + 200 * 5_000 + 50 * 8_000 + 500 * 200 + 10 * 20_000) / spend.USD
        self.assertEqual(summed(b2), {"usd": expected, "stop": None, "scope": None})
        self.assertIsNone(self.ledger.status()["stopped"])
        # Empty breakdown with null aggregate is still refused; disagreeing sum and parts are still refused.
        self.unknown({"input_tokens": 100, "cache_creation_input_tokens": None, "cache_read_input_tokens": 0,
                      "output_tokens": 10, "cache_creation": {}})
        self.unknown(usage(written=100, output=10) | {"cache_creation": {"ephemeral_5m_input_tokens": 50, "ephemeral_1h_input_tokens": 0}})
        # A breakdown that lacks a part is unknown, not zero: the reservation stays and nothing more is sent (K2-22).
        for part in spend.WRITES:
            self.unknown({"input_tokens": 100, "cache_creation_input_tokens": None, "cache_read_input_tokens": 0,
                          "output_tokens": 10, "cache_creation": {part: 0}})
        # A null read count is no proof of a cache miss: it books the whole reservation and never stops the unit.
        self.fresh()
        null_read = {"input_tokens": 100, "cache_creation_input_tokens": 0, "cache_read_input_tokens": None,
                     "output_tokens": 10, "cache_creation": {"ephemeral_5m_input_tokens": 0, "ephemeral_1h_input_tokens": 0}}
        self.assertIsNone(spend.send("run1/M3/1", body(10_000), Api(usage(written=1_000, read=0, output=10)))[1]["stop"])
        self.assertEqual(spend.send("run1/M3/1", body(10_000), Api(null_read))[1]["nano"], 400_080_000)
        self.assertIsNone(spend.send("run1/M3/1", body(10_000), Api(usage(written=100, read=500, output=10)))[1]["stop"])
        self.assertEqual(spend.send("run1/M3/1", body(10_000), Api(null_read))[1]["nano"], 400_240_000)
        self.assertEqual(spend.send("run1/M3/1", body(10_000), Api(null_read))[1]["nano"], 400_320_000)
        self.assertIsNone(spend.send("run1/M3/1", body(10_000), Api(usage(written=100, read=500, output=10)))[1]["stop"])
        self.assertIsNone(spend.send("run1/M6/1", body(10_000, unit="run1/M6/1"), Api(usage(written=100, output=10)))[1]["stop"])

    def test_k2_18_readonly_status_changes_no_file(self):
        self.fill()
        mark = self.head.read_bytes()
        child = self.child("os.replace = lambda *names: os._exit(3)\n"
                           "spend.send('run1/M3/1', body(585_000), lambda payload: print('sent', flush=True))\n")
        child.communicate(timeout=60)
        lock = self.path.with_suffix(".lock")
        lock.unlink(missing_ok=True)
        new_head = self.head.with_suffix(".new")
        new_head.unlink(missing_ok=True)
        before_files = sorted(p.name for p in self.folder.iterdir())
        status = self.ledger.status(readonly=True)
        self.assertEqual((status["open"], status["left"]), (["r20"], 0))
        self.assertEqual(self.head.read_bytes(), mark)
        self.assertEqual(sorted(p.name for p in self.folder.iterdir()), before_files)
        self.assertFalse(lock.exists())

    def test_a_reply_settles_only_its_own_reservation(self):
        self.fill()
        self.assertIsNone(spend.send("run1/M6/1", body(3_000, 300, unit="run1/M6/1"), Api(usage(new=100, output=100), name="msg_same"))[1]["stop"])
        # The same reply comes again, for an expensive request: that one stays reserved, so no third request fits.
        with self.assertRaisesRegex(spend.Refused, "msg_same was booked before.*stays reserved"):
            spend.send("run1/M3/1", body(580_000), Api(usage(new=100, output=100), name="msg_same"))
        self.assertEqual((self.ledger.status()["open"], self.ledger.status()["reserved"]), (["r21"], 4.96))
        self.refuses("stopped", "run1/M3/2", body(3_000, unit="run1/M3/2"))

    def test_two_exchanged_replies_settle_nothing(self):
        api, found = Api(usage(new=1_000, output=100)), []

        def first(payload):
            """While this request is on its way a second one goes out, and each gets the other's reply."""
            def second(other):
                found.append(api(other))
                return api(payload)
            with self.assertRaisesRegex(spend.Refused, "belongs to another request"):
                spend.send("run1/M6/1", body(20_000, unit="run1/M6/1"), second)
            return found[0]
        with self.assertRaisesRegex(spend.Refused, "belongs to another request"):
            spend.send("run1/M3/1", body(100_000), first)
        status = self.ledger.status()
        self.assertEqual((status["open"], status["settled"], status["reserved"]), (["r1", "r2"], 0, 1.6))
        for odd in ({"tag": "0" * 64}, {"model": "claude-haiku-5-5"}):
            self.unknown(usage(new=1), **odd)
        for answer in (None, {"id": "msg_1"}, ("x",), ("x", {}), 5):
            self.fresh()
            with self.assertRaisesRegex(spend.Refused, "stays reserved"):
                spend.send("run1/M3/1", body(100_000), lambda payload, answer=answer: answer)
        for reply in (None, {}, {"id": ""}, {"id": 5, "model": spend.MODEL, "usage": usage()}):
            self.fresh()
            with self.assertRaisesRegex(spend.Refused, "has no id.*stays reserved"):
                spend.send("run1/M3/1", body(100_000), lambda payload, reply=reply: (hashlib.sha256(payload).hexdigest(), reply))

    def test_a_changed_price_table_never_reprices_an_open_reservation(self):
        old = spend.PRICES
        self.addCleanup(setattr, spend, "PRICES", old)
        cheaper = {spend.MODEL: {name: rate // 2 for name, rate in old[spend.MODEL].items()}}

        def repriced(table):
            def transport(payload):
                spend.PRICES = table
                return Api(usage(written=80_000, output=1_000))(payload)
            return transport
        self.assertEqual(spend.send("run1/M3/1", body(100_000), repriced(cheaper))[1]["nano"], 420_000_000)
        self.assertEqual(spend.send("run1/M3/2", body(100_000, unit="run1/M3/2"), repriced({}))[1]["nano"], 210_000_000)

    def test_the_cap_holds_under_concurrent_reservations(self):
        self.fill()  # USD 95 are settled; one more request of USD 4.32 fits, two do not.
        go = self.folder / "go"
        code = f"while not Path({str(go)!r}).exists(): time.sleep(0.001)\n" \
               "try: spend.send(UNIT, body(500_000, metadata={'user_id': UNIT}), lost)\n" \
               "except spend.NoReply: print('sent')\n" \
               "except spend.Refused as error: print('refused:', error)\n"
        children = [self.child(f"UNIT = 'run1/M3/{n}'\n" + code) for n in range(1, 5)]
        go.touch()
        said = [child.communicate(timeout=60)[0].strip() for child in children]
        self.assertEqual(sorted(line.split(":")[0] for line in said), ["refused", "refused", "refused", "sent"], said)
        self.assertTrue(all("under the cap" in line for line in said if line.startswith("refused")), said)
        status = self.ledger.status()
        self.assertEqual((status["settled"], status["reserved"], status["open"]), (95, 4.32, ["r20"]))

    def test_the_cap_holds_after_a_crash_between_reservation_and_settlement(self):
        self.fill()
        child = self.child("spend.send('run1/M3/1', body(500_000), lambda payload: os._exit(3))\n")
        child.communicate(timeout=60)
        self.assertEqual(child.returncode, 3)
        self.assertEqual(spend.Ledger().status()["open"], ["r20"])
        self.refuses("under the cap", "run1/M3/2", body(500_000, unit="run1/M3/2"))

    def test_a_process_that_dies_with_the_lock_frees_it(self):
        child = self.child("with spend.locked(spend.LEDGER): os._exit(3)\n")
        child.communicate(timeout=60)
        self.assertEqual((child.returncode, self.ledger.status()["left"]), (3, 100))

    def test_the_unit_caps(self):
        for n in range(3):
            self.lose("run1/M6/1", body(100_000, unit="run1/M6/1"))
        self.refuses("a unit of M6", "run1/M6/1", body(100_000, unit="run1/M6/1"))  # 4 x 1.12 is more than 4
        self.lose("run1/M6/2", body(100_000, unit="run1/M6/2"))
        for unit in ("run1/M1/1", "run1/M30/1", "M3", "run1/M3/0", "../M3/1"):
            self.refuses("no paid unit", unit, body(3_000, unit=unit))

    def test_only_the_cap_of_a_unit_ends_no_more_than_the_unit(self):
        self.fill(19)
        spend.send("run1/M6/1", body(100_000, unit="run1/M6/1"), Api(usage(hour=100_000, output=16_000)))  # USD 1.12 of its 4
        with self.assertRaises(spend.UnitCap) as caught:
            spend.send("run1/M6/1", body(350_000, unit="run1/M6/1"), lost)  # 3.12 more: too much for the unit alone
        self.assertIsNone(caught.exception.sent)
        for request, more in ((body(500_000, unit="run1/M6/1"), {}),  # too much for the unit and for what is left of the total
                              (body(350_000, unit="run1/M6/1"), {"credit_left": 1})):
            with self.assertRaises(spend.Refused) as caught:
                spend.send("run1/M6/1", request, lost, **more)
            self.assertNotIsInstance(caught.exception, spend.UnitCap)

    def test_a_stop_of_the_run_covers_a_stop_of_the_unit(self):
        spend.send("run1/M3/1", body(10_000), Api(usage(written=1_000, output=10)))
        booked = spend.send("run1/M3/1", body(10_000), Api(usage(written=20_000, output=10)))[1]  # no cache read, and too much
        self.assertEqual((booked["stop"], booked["scope"]), ("r2 used more than its reservation", "run"))

    def test_an_open_request_gets_a_stop_that_came_before_its_reply(self):
        miss, hit = usage(written=100, output=10), usage(written=100, read=100, output=10)
        for unit, counts, own, stop, scope in (
                ("run1/M6/1", usage(written=20_000, output=10), hit, "r3 used more than its reservation", "run"),
                ("run1/M3/1", miss, hit, "no cache read within its lifetime", "unit"),
                ("run1/M6/1", miss, hit, None, None),  # what happens in another unit stays there
                ("run1/M6/1", usage(written=20_000, output=10), miss, "r3 used more than its reservation", "run")):
            with self.subTest(unit=unit, scope=scope):
                self.fresh()
                spend.send("run1/M3/1", body(10_000), Api(miss))

                def transport(payload):  # the other request is sent and settled while this one is open
                    spend.send(unit, body(10_000, unit=unit), Api(counts))
                    return Api(own)(payload)
                booked = spend.send("run1/M3/1", body(10_000), transport)[1]
                self.assertEqual((booked["stop"], booked["scope"]), (stop, scope))
                status = self.ledger.status()
                self.assertEqual((status["open"], len(self.path.read_bytes().splitlines())), ([], 7))  # the head and three pairs

    def test_a_failure_of_the_ledgers_files_is_never_a_lost_request(self):
        def failing(real, late):
            def call(*given, **named):
                if late:
                    real(*given, **named)
                raise OSError("the disk")
            return call
        for place, names in ((spend.Ledger, ("_read", "_append", "_mark")), (os, ("fsync", "replace"))):
            for name in names:
                for late in (False, True):
                    with self.subTest(name=name, late=late, when="before the request"):
                        self.fresh()
                        api = Api(usage(written=100, output=10))
                        with mock.patch.object(place, name, failing(getattr(place, name), late)):
                            with self.assertRaises(spend.Damaged) as caught:
                                spend.send("run1/M3/1", body(10_000), api)
                        self.assertEqual((api.sent, caught.exception.sent), ([], None))
                        self.assertEqual(self.ledger.status()["settled"], 0)
                    with self.subTest(name=name, late=late, when="after the reply"):
                        self.fresh()
                        api, patch = Api(usage(written=100, output=10)), mock.patch.object(place, name, failing(getattr(place, name), late))

                        def transport(payload):
                            patch.start()
                            return api(payload)
                        with self.assertRaises(spend.Damaged) as caught:
                            spend.send("run1/M3/1", body(10_000), transport)
                        patch.stop()
                        self.assertEqual((len(api.sent), caught.exception.sent), (1, "r1"))
                        # The books hold the reply's price, or the whole reservation: nothing is lost.
                        status = self.ledger.status()
                        self.assertIn((status["settled"], status["reserved"]), ((0.0007, 0), (0, 0.4)))

    def test_what_a_transport_raises_says_what_was_sent(self):
        # R3-02: the type of a failure never says that nothing was sent when a request had left.
        for error, kind in ((spend.NoReply("429"), spend.NoReply), (TimeoutError(), spend.Refused), (ValueError("x"), spend.Refused),
                            (spend.UnitCap("mine"), spend.Refused), (spend.Damaged("mine"), spend.Refused),
                            (spend.Refused("mine", "r7"), spend.Refused)):
            self.fresh()

            def transport(payload, error=error):
                raise error
            with self.subTest(error=error), self.assertRaises(spend.Failure) as caught:
                spend.send("run1/M3/1", body(10_000), transport)
            found = caught.exception
            self.assertIs(type(found), kind)
            self.assertIsNot(found, error)
            self.assertEqual((found.sent, self.ledger.status()["open"]), ("r1", ["r1"]))
            with self.assertRaises(AttributeError):
                found.sent = None
        self.fresh()

        def interrupted(payload):
            raise KeyboardInterrupt
        self.assertRaises(KeyboardInterrupt, spend.send, "run1/M3/1", body(10_000), interrupted)
        self.assertEqual(self.ledger.status()["open"], ["r1"])  # the ledger knows what an interrupted process does not

    def test_r5_1_a_transports_exception_is_named_and_not_quoted(self):
        for error in (ValueError("Invalid header value b'sk-fake'"), OSError(5, "sk-fake"), UnicodeEncodeError("latin-1", "sk-fake", 0, 1, "sk-fake")):
            self.fresh()

            def transport(payload, error=error):
                raise error
            with self.assertRaises(spend.Refused) as caught:
                spend.send("run1/M3/1", body(10_000), transport)
            self.assertTrue(str(caught.exception).endswith(f"r1 stays reserved: {type(error).__name__}"), caught.exception)
            self.assertNotIn("sk-fake", "".join(traceback.format_exception(caught.exception)))
            self.assertNotIn("sk-fake", self.path.read_text())

    def test_r5_1_a_request_that_stays_here_costs_nothing(self):
        """`late` is asked between the reservation and the transport: only then is it certain that nothing left."""
        api = Api(usage(written=100, output=10))
        with self.assertRaisesRegex(spend.NoReply, "^not sent: too late$") as caught:
            spend.send("run1/M3/1", body(10_000), api, late=lambda: "too late")
        status = self.ledger.status()
        self.assertEqual((api.sent, caught.exception.sent, status["open"], status["reserved"], status["settled"]), ([], None, [], 0, 0))
        self.assertEqual(status["units"]["run1/M3/1"]["requests"], 1)
        self.assertEqual(spend.send("run1/M3/1", body(10_000), api, late=lambda: None)[1]["id"], "r2")
        # If the ledger cannot write that down, the reservation stays, and everything stops.
        append = spend.Ledger._append

        def fails(ledger, record, books):
            if record["kind"] == "unsent":
                raise OSError("the disk")
            append(ledger, record, books)
        with mock.patch.object(spend.Ledger, "_append", fails), self.assertRaises(spend.Damaged) as caught:
            spend.send("run1/M3/1", body(10_000), api, late=lambda: "too late")
        self.assertEqual((caught.exception.sent, self.ledger.status()["open"], len(api.sent)), ("r3", ["r3"], 1))
        # Nothing but an open reservation can be given back.
        for name in ("r1", "r2", "r9"):
            self.assertRaises(KeyError, self.ledger._read().take, {"kind": "unsent", "id": name, "at": 5})

    def test_r4_01_both_caps_are_hard(self):
        # What is settled, every open bound and the new bound fit under the unit's cap before anything leaves. A reply without a
        # cache count books its bound, and a lost one keeps it.
        missing = {"input_tokens": 100, "cache_creation_input_tokens": 0, "cache_read_input_tokens": None, "output_tokens": 10}

        def null(unit, size):
            self.assertEqual(spend.send(unit, body(size, unit=unit), Api(missing))[1]["nano"], size * 8_000 + 320_000_000)
        def gone(unit, size):
            self.lose(unit, body(size, unit=unit))
        for first in (null, gone):
            for task, size in (("M6", 210_000), ("M3", 460_000)):  # twice this is exactly the unit's cap
                with self.subTest(task=task, first=first):  # the second request begins another conversation, so the output of the first is no prompt of it
                    self.fresh()
                    unit = f"run1/{task}/1"
                    self.refuses(f"the cap of a unit of {task}", unit, body(2 * size + 40_001, unit=unit))
                    first(unit, size)
                    self.refuses(f"the cap of a unit of {task}", unit, body(size + 1, unit=unit))
                    self.lose(unit, body(size, unit=unit, system=[{"type": "text", "text": "anew"}]))
                    self.refuses(f"the cap of a unit of {task}", unit, body(3_000, 1, unit=unit))
                    self.lose(f"run1/{task}/2", body(3_000, unit=f"run1/{task}/2"))  # the run goes on
        # The same for the cap of all runs, whose rest is USD 5 here.
        for first in (null, gone):
            self.fresh()
            self.fill()
            first("run1/M3/1", 272_500)
            self.refuses("under the cap", "run1/M3/2", body(272_501, unit="run1/M3/2"))
            self.lose("run1/M3/2", body(272_500, unit="run1/M3/2"))
            self.assertEqual(self.ledger.status()["left"], 0)

    def test_r4_01_no_process_that_stops_anywhere_passes_a_cap(self):
        """The first request comes from a process that ends at one point: before, in the middle of and after each write, and
        before and after the request itself. Then others ask until nothing fits any more, and each loses its reply. The bill
        says what had really left, and each of these requests costs its whole bound of USD 1.9."""
        size, bills = 197_500, []
        request = "body(197_500, metadata={'user_id': UNIT})"
        code = f"""
spend.CAP = 6 * spend.USD
UNIT = 'run1/M6/1'
steps, real_open, real_sync, real_replace = iter(range(1, 10**6)), open, os.fsync, os.replace
def point():
    if next(steps) == STOP:
        os._exit(9)
class Slow:
    def __init__(self, file):
        self.file = file
    def __enter__(self):
        return self
    def __exit__(self, *rest):
        self.file.close()
    def __getattr__(self, name):
        return getattr(self.file, name)
    def write(self, data):
        for part in (data[:len(data) // 2], data[len(data) // 2:]):
            point()
            self.file.write(part)
            self.file.flush()
def slow_open(path, mode='r', *rest):
    return (Slow if mode in ('ab', 'wb') else lambda file: file)(real_open(path, mode, *rest))
def sync(number):
    point()
    real_sync(number)
def replace(*names):
    point()
    real_replace(*names)
    point()
spend.open, os.fsync, os.replace = slow_open, sync, replace
def transport(payload):
    point()
    with real_open(spend.LEDGER.with_name('bill'), 'ab') as bill:
        bill.write(b'x')
    point()
    return Api(usage(hour=197_500, output=16_000))(payload)
from test_k2_reference import Api, usage
spend.send(UNIT, {request}, transport)
"""
        def pay(payload):
            with open(self.path.with_name("bill"), "ab") as bill:
                bill.write(b"x")
            raise spend.NoReply("lost")
        ends = []
        for start in range(1, 40, 6):  # six at once
            running = []
            for stop in range(start, start + 6):
                self.fresh()
                running.append((self.path, self.child(f"STOP = {stop}\n" + code)))
            for path, child in running:
                child.communicate(timeout=120)
                ends.append(child.returncode)
                self.path = spend.LEDGER = path
                with mock.patch.object(spend, "CAP", 6 * spend.USD):
                    for unit in ("run1/M6/1", "run1/M6/2", "run1/M6/3"):
                        words = ""
                        while not words:
                            try:
                                spend.send(unit, body(size, unit=unit), pay)
                            except spend.NoReply:
                                continue
                            except spend.Refused as error:
                                words = str(error)
                        self.assertRegex(words, "under the cap|cut off")
                        if unit == "run1/M6/1":  # two fit under its own cap of USD 4
                            self.assertLessEqual(len(path.with_name("bill").read_bytes()) if path.with_name("bill").exists() else 0, 2)
                bills.append(len(path.with_name("bill").read_bytes()) if path.with_name("bill").exists() else 0)
            if 0 in ends:
                break
        stopped = ends.index(0)  # the first process that came to its end had passed all points
        self.assertEqual((set(ends[:stopped]), set(ends[stopped:])), ({9}, {0}))
        self.assertGreater(stopped, 15)
        self.assertEqual((max(bills), bills[-1]), (3, 3))  # three times USD 1.9 fit under USD 6

    def test_r4_01_a_miss_is_expected_only_after_the_lifetime(self):
        now = [1_000_000.0]
        five, hour = {"type": "ephemeral", "ttl": "5m"}, {"type": "ephemeral", "ttl": "1h"}

        def asked(kind, **more):
            return body(20_000) | {"cache_control": kind} | more
        hit, miss = usage(written=100, read=9_000, output=10), usage(written=9_100, output=10)
        unknown = {"input_tokens": 100, "cache_creation_input_tokens": 0, "cache_read_input_tokens": None, "output_tokens": 10}
        sumless = miss | {"cache_creation_input_tokens": None}  # the two parts alone say as well that the cache was written
        with mock.patch.object(spend.time, "time", lambda: now[0]):
            for before, kind, wait, stop in (
                    ([miss], five, 299, True), ([miss], five, 300, True), ([miss], five, 301, False), ([miss], hour, 3_599, True),
                    ([sumless], five, 299, True), ([sumless], five, 301, False),
                    ([miss], hour, 3_601, False), ([miss, hit], five, 299, True), ([miss], five, -10_000, True),
                    ([miss, unknown], five, 9_000, True), ([usage(new=100, output=10)], five, 9_000, True), ([], five, 0, False)):
                with self.subTest(before=len(before), kind=kind["ttl"], wait=wait):
                    self.fresh()
                    for counts in before:
                        self.assertIsNone(spend.send("run1/M3/1", asked(kind), Api(counts))[1]["stop"])
                    now[0] += wait
                    booked = spend.send("run1/M3/1", asked(kind), Api(miss))[1]
                    self.assertEqual((booked["stop"], booked["scope"], booked["nano"]),
                                     ("no cache read within its lifetime", "unit", 45_700_000) if stop else (None, None, 45_700_000))
                    if stop:
                        with self.assertRaisesRegex(spend.UnitStopped, "stopped: no cache read"):
                            spend.send("run1/M3/1", asked(kind), lost)
                        self.lose("run1/M6/1", body(12_000, unit="run1/M6/1"))  # another unit goes on
            # A lost request says nothing of the cache; and a second conversation of the unit begins without one.
            self.fresh()
            self.assertIsNone(spend.send("run1/M3/1", asked(five), Api(miss))[1]["stop"])
            now[0] += 200
            self.lose("run1/M3/1", asked(five))
            now[0] += 101
            self.assertIsNone(spend.send("run1/M3/1", asked(five), Api(miss))[1]["stop"])
            self.assertIsNone(spend.send("run1/M3/1", asked(five, system="another"), Api(miss))[1]["stop"])
            self.assertEqual(spend.send("run1/M3/1", asked(five, system="another"), Api(miss))[1]["scope"], "unit")

    def test_each_line_takes_up_the_marks_of_the_evidence(self):
        units = self.folder / "units"
        units.mkdir()

        def mark(name, rows, head):
            (units / f"{name}.json").write_text(json.dumps({"rows": rows, "head": head}), encoding="utf-8")

        def last():
            return json.loads(self.path.read_text(encoding="utf-8").splitlines()[-1]).get("marks")
        mark("a", 3, "x")
        spend.send("run1/M3/1", body(10_000), Api(usage(written=100, output=10)))
        self.assertEqual((last(), self.ledger.marked("a"), self.ledger.marked("b")), (None, [3, "x"], [0, ""]))  # the first line had it
        mark("a", 4, "y")
        mark("b", 1, "z")
        self.ledger.carry()
        lines = len(self.path.read_bytes().splitlines())
        self.ledger.carry()  # nothing is new
        self.assertEqual((last(), len(self.path.read_bytes().splitlines())), ({"a": [4, "y"], "b": [1, "z"]}, lines))
        for change in (lambda: mark("a", 3, "x"), lambda: mark("a", 4, "other"), lambda: (units / "a.json").unlink(),
                       lambda: (units / "a.json").write_text("{", encoding="utf-8"), lambda: mark("a", -1, "x"), lambda: mark("a", 5, None)):
            change()
            self.refuses("a mark is damaged", "run1/M3/1", body(10_000))
            mark("a", 4, "y")
        self.lose("run1/M3/1", body(10_000))

    def test_a_picture_has_one_form_and_a_bound(self):
        def asked(*blocks, **more):
            return body(3_000) | {"messages": [{"role": "user", "content": list(blocks)}]} | more

        def row():
            return json.loads(self.path.read_text(encoding="utf-8").splitlines()[-1])
        plain = asked({"type": "text", "text": "x"})
        self.lose("run1/M3/1", plain)
        words = row()["prompt_tokens"]
        frame = len(json.dumps(image(b""), separators=(",", ":"))) + 1
        # Each picture weighs the API's maximum, wherever it stands and however many bytes it has.
        shown = [image(png()), image(png(60, 40))]
        self.lose("run1/M3/1", asked({"type": "text", "text": "x"}, *shown))
        self.assertEqual(row()["prompt_tokens"], words + 2 * (frame + spend.IMAGE_TOKENS))
        result = {"type": "tool_result", "tool_use_id": "t", "content": shown}
        self.lose("run1/M3/1", asked(result))
        empty = len(json.dumps(result | {"content": []}, separators=(",", ":"))) - len('{"type":"text","text":"x"}')
        self.assertEqual(row()["prompt_tokens"], words + empty + 2 * (frame + spend.IMAGE_TOKENS) - 1)
        self.assertEqual(row()["pictures"], [2, 1_202])
        self.assertEqual(self.ledger.status()["units"]["run1/M3/1"]["pictures"], [2, 1_202])
        self.assertEqual((spend.image_tokens(1280, 720), spend.image_tokens(60, 40), spend.image_tokens(1920, 1080)), (1_196, 6, 2_691))
        # Only the form of our own encoder: no text beside the pixels, no other layout, no byte behind the end, no other way to
        # write it.
        raw, good = png(60, 40), image(png(60, 40))["source"]["data"]
        for bad in (raw[:-1], raw + b"x", raw[:-4] + b"1234", raw[8:], b"", b"GIF89a", png(60, 40, more=[(b"tEXt", b"Author\0me")]),
                    png(60, 40, more=[(b"eXIf", b"x")]), png(60, 40, layout=(8, 6, 0, 0, 0)), png(60, 40, layout=(8, 2, 0, 0, 1)),
                    png(0, 40), png(60, 40, end=png(60, 40)), raw[:33] + raw[-12:], raw[:20] + b"\xff" + raw[21:]):
            self.refuses("no PNG in base64 as window.py makes it", "run1/M3/1", asked(image(bad)))
        for data in (good + "=", good + "\n", " " + good, good[:-1], "data:image/png;base64," + good, "\u00e9"):
            self.refuses("no PNG in base64 as window.py makes it", "run1/M3/1", asked(image(b"", data=data)))
        for width, height in ((2_577, 10), (10, 2_577), (2_576, 1_457), (1_960, 1_960)):
            self.refuses("smaller", "run1/M3/1", asked(image(png(width, height))))
        self.lose("run1/M3/1", asked(image(png(2_576, 1_456))))  # exactly the most that one picture costs
        for source in ({"type": "base64"}, {"type": "base64", "data": good}, {}):
            self.refuses("no complete source", "run1/M3/1", asked({"type": "image", "source": source}))
        self.refuses("no complete source", "run1/M3/1", asked({"type": "image"}))
        for source, words in (({"media_type": "image/jpeg"}, "media_type"), ({"url": "x"}, "url"), ({"data": 5}, "data")):
            self.refuses(rf"source\.{words}", "run1/M3/1", asked(image(raw, **source)))
        self.refuses("title", "run1/M3/1", asked(image(raw) | {"title": "x"}))
        self.refuses("transformations", "run1/M3/1", asked(image(raw) | {"transformations": {}}))
        for name, limit, words in (("IMAGES", 1, "at most 1 pictures"), ("IMAGE_BYTES", 50, "more than 50 characters"),
                                   ("PAYLOAD_BYTES", 500, "at most 500 bytes")):
            with mock.patch.object(spend, name, limit):
                self.refuses(words, "run1/M3/1", asked(*shown))

    def test_r4_19_header_and_end_have_their_exact_lengths(self):
        good = png(60, 40)
        self.assertEqual(spend.png_size(base64.b64encode(good).decode()), (60, 40))
        for bad in (png(60, 40, layout=(8, 2, 0, 0, 0, 7)), good[:-12] + chunk(b"IEND", b"me")):
            request = body(3_000) | {"messages": [{"role": "user", "content": [image(bad)]}]}
            self.refuses("no PNG", "run1/M3/1", request)

    def test_a_usage_above_its_reservation_is_booked_and_stops_everything(self):
        done = spend.send("run1/M3/1", body(10_000), Api(usage(written=20_000, output=100)))[1]
        self.assertEqual(summed(done), {"usd": 0.102, "stop": "r1 used more than its reservation", "scope": "run"})
        self.refuses("used more", "run1/M6/1", body(3_000, unit="run1/M6/1"))

    def test_the_credit_that_is_left_only_makes_it_stricter(self):
        self.refuses("credit that is left", "run1/M3/1", body(100_000), credit_left="1.11")
        self.lose("run1/M3/1", body(100_000), credit_left="1.12")
        self.refuses("credit that is left", "run1/M3/1", body(100_000), credit_left="2.23")  # the open one counts too
        self.fill()
        self.refuses("under the cap", "run1/M3/3", body(585_000, unit="run1/M3/3"), credit_left="1000000")

    def test_a_damaged_or_missing_ledger_refuses_everything(self):
        self.lose("run1/M3/1", body(100_000))
        good, mark = self.path.read_bytes(), self.head.read_bytes()
        lines = good.splitlines(keepends=True)
        for what, raw in (("cut off", good[:-20]), ("no line end", good[:-1]), ("empty", b""), ("no first line", lines[1]),
                          ("a changed amount", good.replace(b'"nano":1120000000', b'"nano":1120000')),
                          ("another id", good.replace(b'"r1"', b'"r2"')), ("other bytes", b"\xff\xfe\n")):
            with self.subTest(what):
                self.path.write_bytes(raw)
                self.refuses("damaged", "run1/M3/1", body(3_000))
                self.assertRaises(spend.Damaged, self.ledger.status)
                self.assertEqual((self.path.read_bytes(), self.head.read_bytes()), (raw, mark))
        self.path.unlink()
        self.refuses("there is no ledger", "run1/M3/1", body(3_000))
        with self.assertRaisesRegex(spend.Refused, "exists already"):  # its head shows that there was one
            self.ledger.create()
        self.path.write_bytes(good)
        self.assertEqual(self.ledger.status()["open"], ["r1"])
        with self.assertRaisesRegex(spend.Refused, "exists already"):
            self.ledger.create()

    def test_a_ledger_that_lost_its_end_is_refused(self):
        self.fill(18)
        old, early = self.path.read_bytes(), self.head.read_bytes()
        spend.send("run1/M3/1", body(585_000), Api(usage(hour=585_000, output=16_000)))
        settled = self.path.read_bytes()
        self.lose("run1/M3/2", body(585_000, unit="run1/M3/2"))
        whole, mark = self.path.read_bytes(), self.head.read_bytes()
        # Without its last reservation, with half of a pair, an older copy without the pair, and only the first line.
        lines = whole.splitlines(keepends=True)
        for raw in (settled, b"".join(lines[:-2]), old, lines[0]):
            self.path.write_bytes(raw)
            self.refuses("shorter than its head", "run1/M3/3", body(3_000, unit="run1/M3/3"))
        self.path.write_bytes(whole)
        for raw, words in ((None, "has no head"), (b"", "damaged"), (b"{}", "damaged"), (early, "beyond its head"),
                           (mark.replace(b'"records":40', b'"records":39'), "differs from its head"),
                           (mark.replace(b'"chain":"', b'"chain":"0'), "differs from its head")):
            self.head.unlink(missing_ok=True)
            if raw is not None:
                self.assertNotEqual(raw, mark)
                self.head.write_bytes(raw)
            with self.subTest(raw=raw):
                self.refuses(words, "run1/M3/3", body(3_000, unit="run1/M3/3"))
        self.head.write_bytes(mark)
        self.assertEqual(self.ledger.status()["left"], 0)

    def test_a_crash_between_the_record_and_its_head_loses_nothing(self):
        self.fill()
        mark = self.head.read_bytes()
        child = self.child("os.replace = lambda *names: os._exit(3)\n"
                           "spend.send('run1/M3/1', body(585_000), lambda payload: print('sent', flush=True))\n")
        self.assertEqual((child.communicate(timeout=60)[0], child.returncode, self.head.read_bytes()), ("", 3, mark))
        # The record is there and counts. Reading moves the head on, so this record cannot be lost afterwards either.
        whole = self.path.read_bytes()
        self.assertEqual((self.ledger.status()["open"], self.ledger.status()["left"]), (["r20"], 0))
        self.path.write_bytes(b"".join(whole.splitlines(keepends=True)[:-1]))
        self.refuses("shorter than its head", "run1/M3/2", body(3_000, unit="run1/M3/2"))

    def test_every_checkout_shares_the_one_budget(self):
        self.assertEqual(HOME_LEDGER, Path.home() / ".magic600" / "k2-spend" / "ledger.jsonl")
        home = self.folder / "home"
        home.mkdir()
        for name in ("one", "two"):
            folder = self.folder / name / "renderer" / "shell" / "k2_reference"
            folder.mkdir(parents=True)
            (folder / "spend.py").write_text(text("spend.py"), encoding="utf-8")
            (self.folder / name / ".git").mkdir()

        def start(name, *words):
            """`spend.py` with these words in one of the two checkouts, or a lost request there. The home folder is this test's."""
            folder = self.folder / name / "renderer" / "shell" / "k2_reference"
            code = "import sys\nsys.path.insert(0, sys.argv[1])\nimport spend\nsys.path.append(sys.argv[2])\n" \
                   "from test_k2_reference import body, lost\n" \
                   "try: spend.send(sys.argv[3], body(925_000, metadata={'user_id': sys.argv[3]}), lost)\n" \
                   "except spend.NoReply: print('sent')\n" \
                   "except spend.Refused as error: print('refused:', error)\n"
            call = [str(folder / "spend.py"), *words] if words else ["-c", code, str(folder), str(ROOT / "tests"), f"{name}/M3/1"]
            return subprocess.Popen([sys.executable, "-B", *call], stdout=subprocess.PIPE, text=True, cwd=self.folder,
                                    env={**os.environ, "HOME": str(home), "USERPROFILE": str(home)})

        def said(child):
            return child.communicate(timeout=60)[0].strip()
        self.assertIn("there is no ledger", said(start("one", "status")))
        self.assertEqual(said(start("one", "create")), "the ledger is ready")
        self.assertIn("exists already", said(start("two", "create")))
        self.assertEqual(sorted(path.name for path in home.rglob("*.json*")), ["head.json", "ledger.jsonl"])
        # Twelve requests of USD 7.72 fit under the cap. Both checkouts ask for the last one of them at once.
        spend.LEDGER = home / ".magic600" / "k2-spend" / "ledger.jsonl"
        for n in range(11):
            unit = f"{'run2' if n < 10 else 'fill'}/M3/{n + 1}"
            self.lose(unit, body(925_000, unit=unit))
        both = [start("one"), start("two")]
        self.assertEqual(sorted(said(child).split(":")[0] for child in both), ["refused", "sent"])
        self.assertEqual(len(spend.Ledger().status()["open"]), 12)

    def test_the_texts_say_what_the_guard_promises(self):
        packet, module = " ".join(text("packet.md").split()), " ".join(spend.__doc__.split())
        for words in ("reaches the API only through `spend.send`", "one budget for each user of a machine", "second, independent lock",
                      "The owner sets it before run 1", "platform.claude.com/spending/spend-limits"):
            self.assertTrue(words in packet, words)
        self.assertTrue("edits both files by hand" in module)
        for stale in ("main checkout", "Ledger.reserve", "Ledger.settle", "worktree"):
            self.assertFalse(stale in packet + module, stale)


    def test_long_units_file_and_checker(self):
        long_path = FOLDER / "long_units.json"
        self.assertTrue(long_path.is_file(), "long_units.json must exist beside tasks.json")
        doc = check.load_long(FOLDER)
        self.assertEqual(check.check_long(doc), [])
        self.assertEqual(doc["order"], ["ES", "EJ"])
        by_id = {u["id"]: u for u in doc["tasks"]}
        for uid in ("ES", "EJ"):
            u = by_id[uid]
            for field in ("id", "name", "level", "brief", "limits", "may_use", "passed", "start"):
                self.assertIn(field, u, (uid, field))
            self.assertEqual(u["limits"], {"ES": {"decisions": 1000, "actions": 6000, "minutes": 25 * 60},
                                           "EJ": {"decisions": 600, "actions": 3600, "minutes": 15 * 60}}[uid])  # owner, 28 December 2026
            self.assertIn(uid, check.SEEN)
            seen = check.solver_view(u)
            self.assertLessEqual(set(seen), {"level", "brief", "named", "limits"})
            flat = json.dumps(seen)
            for hidden_field in ("passed", "may_use", "start", "orbits"):
                self.assertNotIn(hidden_field, seen)
            for line in [*u["passed"], *u["may_use"]]:
                self.assertFalse(len(line) > 12 and line in flat, line)
            for command in [*TABLE.rows, *TABLE.drafts]:
                self.assertNotIn(command, flat)
        self.assertEqual((doc["run"], by_id["ES"]["orbits"]), ("run1", [6, 22, 21]))
        census = json.loads((ROOT / "assets" / "census.json").read_text(encoding="utf-8"))["orbits"]
        self.assertEqual([census[orbit]["pieces"] for orbit in by_id["ES"]["orbits"]], [720, 3600, 7200])
        self.assertEqual((by_id["ES"]["start"], by_id["EJ"]["start"]), ("ES", "EJ4"))
        # Changing a long unit's solver view fails check_leaks until SEEN is renewed.
        with tempfile.TemporaryDirectory() as folder:
            for name in PUBLIC_FILES:
                (Path(folder) / name).write_text(text(name), encoding="utf-8")
            for change, names in ((lambda task: task.update(brief=task["brief"] + " Extra."), {"ES", "ES run2"}),
                                  (lambda task: task["run2"]["demands"].append("Extra."), {"ES run2"}), (lambda task: task["run2"]["limits"].update(minutes=9), {"ES run2"})):
                tampered = check.load(long_path)
                change(tampered["tasks"][0])
                (Path(folder) / "long_units.json").write_text(json.dumps(tampered), encoding="utf-8")
                found = check.check_leaks(TASKS, SCRIPTS, Path(folder))
                self.assertEqual({name for name in ("ES", "ES run2", "EJ", "EJ run2") if any(f"what the solver of {name} sees has changed" in e for e in found)}, names, found)
        # Planted hints, non-learner glossary words, heights beyond 4, orbit numbers, files and seeds fail.
        for uid, bad in (
            ("ES", "Start with orbit 6."),
            ("ES", "Use Free mode here."),
            ("ES", "Read packet.md first."),
            ("EJ", "This also works at height 6."),
            ("EJ", "Lower height 4 to height 2."),
            ("EJ", "Compare against EJ4-h1."),
            ("EJ", "Seed 7301 was used."),
        ):
            tampered = copy.deepcopy(doc)
            row = next(u for u in tampered["tasks"] if u["id"] == uid)
            row["brief"] += " " + bad
            errs = check.check_long(tampered)
            self.assertTrue(errs, (uid, bad))

    def test_the_brief_of_es_names_the_orbits_of_run_1_and_no_other(self):
        doc = check.load_long(FOLDER)
        line = "This time I restore three orbits only, in this order: O06, O22, O21."
        self.assertEqual(check.orbits_line(doc["tasks"][0]["orbits"]), line)
        self.assertEqual(doc["tasks"][0]["brief"].count(line), 1)
        self.assertNotRegex(doc["tasks"][1]["brief"], r"\bO\d")

        def errors(run="run1", orbits=(6, 22, 21), brief=lambda words: words):
            changed = copy.deepcopy(doc)
            changed["run"] = run
            changed["tasks"][0] |= {"orbits": None if orbits is None else list(orbits), "brief": brief(doc["tasks"][0]["brief"])}
            return check.check_long(changed)
        without = lambda words: words.replace(f"{line} ", "")
        self.assertEqual((errors(), errors(orbits=None, brief=without), errors(run="run2", orbits=None, brief=without)), ([], [], []))
        for more, why in (({"brief": without}, "has to say once"), ({"orbits": (6, 21, 22)}, "has to say once"), ({"orbits": (6, 22, 20)}, "has to say once"),
                          ({"brief": lambda words: f"{words} {line}"}, "has to say once"),
                          ({"brief": lambda words: f"{words} O28 comes last."}, "orbit number"), ({"orbits": None}, "orbit number"),
                          ({"run": "run2"}, "only run 1"), ({"run": "run3"}, "whose limits"), ({"run": None}, "whose limits"), ({"orbits": (6, 22)}, "three distinct")):
            with self.subTest(more=more):
                self.assertTrue(any(why in error for error in errors(**more)), errors(**more))

    def test_both_runs_stay_describable(self):
        """Run 1's words and limits are those that it was played with. Run 2 has half as many steps again, all orbits, and the demands in the task; its limits of
        the long units are the owner's, and until they stand there none begins (test_k2_driver.py)."""
        for doc in (TASKS, check.load(FOLDER / "long_units.json")):
            one, two = (check.of_run(doc, run)["tasks"] for run in check.LONG_RUNS)
            self.assertEqual([task["id"] for task in one], [task["id"] for task in two])
            for first, second in zip(one, two):
                with self.subTest(first["id"]):
                    self.assertNotIn("run2", {*first, *second})
                    self.assertEqual(len(first["passed"]), len(second["passed"]))
                    changed = {name for name in first if name != "limits" and first[name] != second[name]}
                    self.assertEqual(changed, {"M2": {"brief", "may_use", "passed"}, "ES": {"brief", "orbits"}, "EJ": {"brief"}}.get(first["id"], set()))
                    self.assertEqual({name: second["limits"][name] for name in first["limits"]},
                                     dict.fromkeys(first["limits"]) if first["id"] in check.LONG_IDS else {name: math.ceil(most * 1.5) for name, most in first["limits"].items()})
        long_units = check.load(FOLDER / "long_units.json")["tasks"]
        es, ej = (task["brief"] for task in check.load_long(run="run2")["tasks"])
        self.assertNotRegex(es, r"\bO\d|three orbits only")
        for brief, task in ((es, long_units[0]), (ej, long_units[1])):
            self.assertTrue(brief.endswith(" ".join(task["run2"]["demands"])))
        for number in ("95%", "900 commits", "100 hours", "35 orbits", "10 inputs", "4 inputs", "8 in nine of ten", "2 panels", "20 words", "one tenth", "half the time", "2 minutes"):
            self.assertIn(number, es)
        self.assertEqual(check.check_long(check.load_long(run="run2")), [])
        self.assertEqual(TASKS["run2_limits"], [3, 2])

    def test_spend_unit_accepts_es_ej_refuses_bad_names_and_paid_and_keeps_m_rows(self):
        for good in ("run1/ES/1", "run2/EJ/1", "trial/ES/2", "run1/M1/1", "run2/M6/1"):
            self.assertIsNotNone(spend.UNIT.fullmatch(good), good)
        for bad in ("run1/ES1/1", "run1/MES/1", "run1/EJ4/1", "run1/EJ-h1/1", "run1/ES/0", "ES/1"):
            self.assertIsNone(spend.UNIT.fullmatch(bad), bad)
        # Paid channel refuses ES and EJ before calling transport, while M-unit caps and tasks stay unchanged.
        self.assertEqual(spend.UNIT_CAPS, {"M3": 8 * spend.USD, "M6": 4 * spend.USD, "ES": 55 * spend.USD, "EJ": 25 * spend.USD})
        self.assertEqual(spend.UNIT_CAPS["ES"] + spend.UNIT_CAPS["EJ"], spend.RUN_CAPS["run2"])
        self.assertEqual(spend.LEDGER_FORMAT, "m600-k2-spend/5")
        self.assertEqual([t["id"] for t in TASKS["tasks"]], [f"M{n}" for n in range(1, 12)])
        self.assertEqual(sum(t["limits"]["minutes"] for t in TASKS["tasks"]), 320)
        with tempfile.TemporaryDirectory() as folder:
            old_ledger = spend.LEDGER
            try:
                spend.LEDGER = Path(folder) / "ledger.jsonl"
                spend.Ledger().create()
                for unit in ("run1/ES/1", "run1/EJ/1"):
                    api = Api()
                    with self.assertRaisesRegex(spend.Refused, "on the subscription alone"):
                        spend.send(unit, body(3_000, unit=unit), api)
                    self.assertEqual(api.sent, [])
                # Existing M3 ledger rows still reserve, settle, and share caps as before.
                _, booked = spend.send("run1/M3/1", body(10_000, unit="run1/M3/1"), Api(usage(written=100, output=10)))
                self.assertIsNone(booked["stop"])
                self.assertEqual(list(spend.Ledger().status()["units"]), ["run1/M3/1"])
            finally:
                spend.LEDGER = old_ledger


class Imports(unittest.TestCase):
    def test_the_code_reads_no_environment_and_opens_no_connection(self):
        allowed = {"__future__", "argparse", "base64", "collections.abc", "contextlib", "decimal", "fcntl", "functools", "hashlib",
                   "itertools", "json", "math", "msvcrt", "os", "pathlib", "re", "struct", "sys", "time", "zlib"}
        for name in ("check.py", "spend.py"):
            tree = ast.parse(text(name))
            found = {alias.name for node in ast.walk(tree) if isinstance(node, ast.Import) for alias in node.names} \
                | {node.module for node in ast.walk(tree) if isinstance(node, ast.ImportFrom)}
            self.assertLessEqual(found, allowed, name)
            used = {node.attr for node in ast.walk(tree) if isinstance(node, ast.Attribute)}
            banned = {"environ", "getenv", "putenv", "system", "popen", "expanduser", "expandvars", "home"}
            # The home folder holds the one ledger of all checkouts.
            self.assertFalse(used & (banned - {"home"} if name == "spend.py" else banned), name)


if __name__ == "__main__":
    unittest.main()
